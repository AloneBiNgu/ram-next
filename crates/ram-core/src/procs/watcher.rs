//! Upstream's Roblox watcher (`Classes/RobloxWatcher.cs`, `Classes/RobloxProcess.cs`) as a pure decision function,
//! [`observe`], over what one scan saw; the loop that scans and acts lives in the app.
//!
//! What upstream really checks (read 2026-12-11, master):
//! - Every `ScanInterval` s over `RobloxPlayerBeta` processes, skipping the focused window, Roblox's second process
//!   (empty command line or `\??\`) and processes without `-t `/`-j ` on the command line.
//! - After 30 s of process age: `CloseRbxMemory` kills below `MemoryLowValue` MB working set; `CloseRbxWindowTitle`
//!   kills when the main window title is not `ExpectedWindowTitle`; `SaveWindowPositions` stores the window rect in
//!   the account's Fields.
//! - `ExitOnBeta` and `ExitIfNoConnection` read the client's log file (found through Sysinternals handle.exe,
//!   `handle.bin`), every `ReadInterval` ms: `! Joining game` = connected, `Sending disconnect with reason` =
//!   disconnected now; no connection for longer than `NoConnectionTimeout` s kills (a new client gets 90 s first).
//!   "Beta" is not the exe: it is the home menu, `returnToLuaApp ... returning from game`, which kills the client
//!   (with `VerifyDataModel`, only when the line before stopped the current DataModel or it was paused).
//! - `IgnoreExistingProcesses`: upstream's check (`IgnoreExisting || LastPosition > 0`) never skips anything when on.
//!   RAM Next applies the documented meaning instead: clients started before the watcher are never acted on.
//!
//! RAM Next finds the log without handle.exe: the only unclaimed `*_Player_*_last.log` created just after the
//! client started ([`find_log`]); with several candidates it reads none, so the log rules never act on a guess.

use std::{
    collections::HashSet,
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use serde::Serialize;

use super::scan::{ClientInfo, ClientState};
use crate::settings::Watcher;

/// Upstream leaves a client alone for its first 30 s (memory, title, window positions).
pub const STARTUP_GRACE_S: u64 = 30;
/// Upstream's head start before "no connection" counts for a client never seen connecting.
pub const CONNECT_GRACE_S: u64 = 90;
/// A client's log is created within this many seconds after the process starts.
const LOG_WINDOW_S: u64 = 60;

const JOINING: &str = "[FLog::Output] ! Joining game '";
const DISCONNECT: &str = "[FLog::Network] Sending disconnect with reason:";
const DM_INIT: &str = "[FLog::UGCGameController] UGCGameController, initialized DataModel(";
const DM_INIT2: &str = "[FLog::SurfaceController] SurfaceController[_:1]::start dataModel(";
const DM_STOP: &str = "dataModel(";
const DM_STOP_PREFIX: &str = "[FLog::UGCGameController] UGCGameController::leave (blocking:";
const DM_STOP2: &str = "[FLog::SurfaceController] SurfaceController[_:1]::stop";
const DM_PAUSE: &str = "[FLog::SurfaceController] SurfaceController[_:1]::pause dataModel(";
const RETURN_TO_APP: [&str; 2] = [
    "[FLog::SingleSurfaceApp] returnToLuaApp: ... App not yet initialized, returning from game.",
    "[FLog::SingleSurfaceApp] returnToLuaApp: ... App has been initialized, returning from game.",
];

/// Why the watcher closed a client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "rule", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Reason {
    /// Back on the home menu (upstream `ExitOnBeta`, "Beta home menu detected").
    HomeMenu,
    NoConnection {
        secs: u64,
    },
    LowMemory {
        mb: u64,
    },
    WindowTitle {
        title: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Kill(Reason),
    /// Store the window rectangle in the account's Fields.
    SaveWindow,
}

/// What a client's log said so far (upstream `RobloxProcess` fields).
#[derive(Debug, Clone, Default)]
pub struct LogState {
    pub connected: bool,
    /// Unix s of the last disconnect line.
    pub disconnected_at: Option<u64>,
    /// The client returned to the home menu.
    pub home_menu: bool,
    /// Upstream `CurrentDataModel`: 0 none yet, -1 left.
    data_model: i64,
    paused: bool,
    last_line: String,
}

/// The hex id in `(...)` right after `prefix`.
fn hex_after(line: &str, prefix: &str) -> Option<i64> {
    let rest = &line[line.find(prefix)? + prefix.len()..];
    i64::from_str_radix(&rest[..rest.find(')')?], 16).ok()
}

impl LogState {
    /// One log line, read at `now` (unix s). Mirrors `RobloxProcess.ReadLogFile`, including which lines update
    /// "the line before" (those it `continue`s past do not).
    pub fn feed(&mut self, line: &str, now: u64, verify_data_model: bool) {
        if line.contains(JOINING) {
            self.connected = true;
            return;
        }
        if line.contains(DISCONNECT) {
            self.connected = false;
            self.disconnected_at = Some(now);
            return;
        }
        if self.data_model <= 0
            && let Some(dm) = hex_after(line, DM_INIT).or_else(|| hex_after(line, DM_INIT2))
        {
            self.data_model = dm;
            self.paused = false;
            return;
        }
        if hex_after(line, DM_PAUSE).is_some_and(|dm| dm == self.data_model) {
            self.paused = true;
            return;
        }
        if RETURN_TO_APP.iter().any(|r| line.contains(r)) {
            if verify_data_model && !self.last_line.is_empty() {
                let stopped = self.last_line.contains(DM_STOP_PREFIX)
                    && hex_after(&self.last_line, DM_STOP).is_some_and(|dm| dm == self.data_model);
                if self.paused || stopped {
                    self.data_model = -1;
                    self.home_menu = true;
                }
            } else {
                self.home_menu = true;
            }
        }
        if verify_data_model && self.paused && line.contains(DM_STOP2) {
            self.data_model = -1;
        }
        line.clone_into(&mut self.last_line);
    }
}

/// Reads a log file as it grows.
#[derive(Debug)]
pub struct LogTail {
    pub path: PathBuf,
    pos: u64,
    partial: String,
}

impl LogTail {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            pos: 0,
            partial: String::new(),
        }
    }

    /// Feeds the lines written since the last read into `state`.
    pub fn read(&mut self, state: &mut LogState, now: u64, verify_data_model: bool) -> std::io::Result<()> {
        let mut f = File::open(&self.path)?;
        let len = f.metadata()?.len();
        if len < self.pos {
            self.pos = 0; // rewritten
        }
        f.seek(SeekFrom::Start(self.pos))?;
        let mut buf = Vec::new();
        f.take(len - self.pos).read_to_end(&mut buf)?;
        self.pos += buf.len() as u64;
        self.partial.push_str(&String::from_utf8_lossy(&buf));
        // The last piece may be half a line; it waits for the rest.
        let complete = self.partial.rfind('\n').map_or(0, |i| i + 1);
        let text: String = self.partial.drain(..complete).collect();
        for line in text.lines() {
            state.feed(line.trim_end_matches('\r'), now, verify_data_model);
        }
        Ok(())
    }
}

/// Roblox player logs: `%LOCALAPPDATA%\Roblox\logs`.
pub fn logs_dir() -> Option<PathBuf> {
    Some(crate::paths::local_app_data().ok()?.join("Roblox").join("logs"))
}

fn created(path: &Path) -> Option<u64> {
    let t = path.metadata().ok()?.created().ok()?;
    Some(t.duration_since(UNIX_EPOCH).ok()?.as_secs())
}

/// The log of a client started at `started` (unix s): the only unclaimed `*_Player_*_last.log` in `dir` created
/// from 2 s before to [`LOG_WINDOW_S`] after the start. `None` when there is none or more than one.
pub fn find_log(dir: &Path, started: u64, claimed: &HashSet<PathBuf>) -> Option<PathBuf> {
    let mut found = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        name.contains("_Player_")
            && name.ends_with("_last.log")
            && !claimed.contains(p)
            && created(p).is_some_and(|c| c + 2 >= started && c <= started + LOG_WINDOW_S)
    });
    let one = found.next()?;
    found.next().is_none().then_some(one)
}

/// What one scan saw of a client, plus what the watcher remembers of it.
pub struct Observation<'a> {
    pub client: &'a ClientInfo,
    /// Unix s the watcher first saw this pid.
    pub first_seen: u64,
    /// `None` while its log is unknown (the log rules then never act).
    pub log: Option<&'a LogState>,
}

/// A real game client (upstream skips Roblox's second process and anything not started with a ticket/join script;
/// clients started from a `roblox-player:` URI by a bootstrapper count too).
fn is_game_client(cmdline: &str) -> bool {
    !cmdline.is_empty()
        && !cmdline.starts_with(r"\??\")
        && (cmdline.contains("-t ") || cmdline.contains("-j ") || cmdline.contains("roblox-player:"))
}

/// The watcher's decision for one client at `now` (unix s). `since` = when the watcher was turned on.
pub fn observe(cfg: &Watcher, since: u64, o: &Observation, now: u64) -> Vec<Action> {
    let c = o.client;
    if c.focused || !is_game_client(&c.cmdline) || (cfg.ignore_existing_processes && c.started_at < since) {
        return Vec::new();
    }
    let mut out = Vec::new();
    let age = now.saturating_sub(c.started_at);
    let kill = if age > STARTUP_GRACE_S
        && cfg.close_rbx_memory
        && c.ram_bytes / 1024 / 1024 < u64::from(cfg.memory_low_value)
    {
        Some(Reason::LowMemory {
            mb: c.ram_bytes / 1024 / 1024,
        })
    } else if age > STARTUP_GRACE_S && cfg.close_rbx_window_title && c.hwnd != 0 && c.title != cfg.expected_window_title
    {
        Some(Reason::WindowTitle { title: c.title.clone() })
    } else if let Some(log) = o.log {
        let since_disconnect = now.saturating_sub(log.disconnected_at.unwrap_or(o.first_seen + CONNECT_GRACE_S));
        let timeout = u64::from(cfg.no_connection_timeout);
        if cfg.exit_on_beta && log.home_menu {
            Some(Reason::HomeMenu)
        } else if cfg.exit_if_no_connection && timeout > 0 && !log.connected && since_disconnect > timeout {
            Some(Reason::NoConnection { secs: since_disconnect })
        } else {
            None
        }
    } else {
        None
    };
    match kill {
        Some(r) => out.push(Action::Kill(r)),
        None if cfg.save_window_positions
            && age > STARTUP_GRACE_S
            && c.account_id.is_some()
            && c.state == ClientState::Running =>
        {
            out.push(Action::SaveWindow)
        }
        None => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: u64 = 1_000_000;

    fn client() -> ClientInfo {
        ClientInfo {
            pid: 42,
            account_id: Some(7),
            btid: Some("1".into()),
            cpu_pct: 1.0,
            ram_bytes: 900 * 1024 * 1024,
            title: "Roblox".into(),
            started_at: T0,
            state: ClientState::Running,
            hwnd: 1,
            focused: false,
            cmdline: r#"RobloxPlayerBeta.exe --app -t T -j "J" -b 1"#.into(),
        }
    }

    fn on() -> Watcher {
        Watcher {
            enabled: true,
            exit_on_beta: true,
            exit_if_no_connection: true,
            close_rbx_memory: true,
            close_rbx_window_title: true,
            ..Watcher::default()
        }
    }

    fn see(cfg: &Watcher, c: &ClientInfo, log: Option<&LogState>, now: u64) -> Vec<Action> {
        let o = Observation {
            client: c,
            first_seen: T0,
            log,
        };
        observe(cfg, T0 - 100, &o, now)
    }

    #[test]
    fn healthy_client_is_left_alone() {
        let log = LogState {
            connected: true,
            ..LogState::default()
        };
        assert!(see(&on(), &client(), Some(&log), T0 + 600).is_empty());
    }

    #[test]
    fn memory_threshold_after_startup_grace() {
        let mut c = client();
        c.ram_bytes = 199 * 1024 * 1024;
        assert!(
            see(&on(), &c, None, T0 + 30).is_empty(),
            "30 s is still the grace (upstream > 30)"
        );
        assert_eq!(
            see(&on(), &c, None, T0 + 31),
            vec![Action::Kill(Reason::LowMemory { mb: 199 })]
        );
        c.ram_bytes = 200 * 1024 * 1024;
        assert!(
            see(&on(), &c, None, T0 + 31).is_empty(),
            "exactly the limit is not below it"
        );
        let off = Watcher {
            close_rbx_memory: false,
            ..on()
        };
        c.ram_bytes = 10;
        assert!(see(&off, &c, None, T0 + 31).is_empty());
    }

    #[test]
    fn title_mismatch() {
        let mut c = client();
        c.title = "Roblox Crash".into();
        assert_eq!(
            see(&on(), &c, None, T0 + 31),
            vec![Action::Kill(Reason::WindowTitle {
                title: "Roblox Crash".into()
            })]
        );
        let custom = Watcher {
            expected_window_title: "Roblox Crash".into(),
            ..on()
        };
        assert!(see(&custom, &c, None, T0 + 31).is_empty());
        // No window yet (or none found): nothing to compare.
        c.hwnd = 0;
        c.title.clear();
        assert!(see(&on(), &c, None, T0 + 31).is_empty());
    }

    #[test]
    fn no_connection_timeout_boundaries() {
        let c = client();
        let never = LogState::default();
        // Never connected: 90 s head start, then the 60 s timeout (strictly longer).
        assert!(see(&on(), &c, Some(&never), T0 + 90 + 60).is_empty());
        assert_eq!(
            see(&on(), &c, Some(&never), T0 + 90 + 61),
            vec![Action::Kill(Reason::NoConnection { secs: 61 })]
        );
        let dropped = LogState {
            connected: false,
            disconnected_at: Some(T0 + 500),
            ..LogState::default()
        };
        assert!(see(&on(), &c, Some(&dropped), T0 + 560).is_empty());
        assert!(!see(&on(), &c, Some(&dropped), T0 + 561).is_empty());
        let zero = Watcher {
            no_connection_timeout: 0,
            ..on()
        };
        assert!(
            see(&zero, &c, Some(&dropped), T0 + 9999).is_empty(),
            "timeout 0 = off (upstream)"
        );
        // Unknown log: the log rules never act.
        assert!(see(&on(), &c, None, T0 + 9999).is_empty());
    }

    #[test]
    fn home_menu_closes_with_exit_on_beta() {
        let log = LogState {
            connected: true,
            home_menu: true,
            ..LogState::default()
        };
        assert_eq!(
            see(&on(), &client(), Some(&log), T0 + 5),
            vec![Action::Kill(Reason::HomeMenu)]
        );
        let off = Watcher {
            exit_on_beta: false,
            ..on()
        };
        assert!(see(&off, &client(), Some(&log), T0 + 5).is_empty());
    }

    #[test]
    fn ignore_existing_processes() {
        let mut c = client();
        c.ram_bytes = 1;
        let o = Observation {
            client: &c,
            first_seen: T0,
            log: None,
        };
        // Started before the watcher was turned on.
        assert!(observe(&on(), T0 + 1, &o, T0 + 600).is_empty());
        let all = Watcher {
            ignore_existing_processes: false,
            ..on()
        };
        assert!(!observe(&all, T0 + 1, &o, T0 + 600).is_empty());
        // Started after: acted on.
        assert!(!observe(&on(), T0, &o, T0 + 600).is_empty());
    }

    #[test]
    fn skips_focused_and_second_process() {
        let mut c = client();
        c.ram_bytes = 1;
        c.focused = true;
        assert!(see(&on(), &c, None, T0 + 600).is_empty());
        c.focused = false;
        c.cmdline = r"\??\C:\R\RobloxPlayerBeta.exe".into();
        assert!(see(&on(), &c, None, T0 + 600).is_empty());
        c.cmdline = String::new();
        assert!(see(&on(), &c, None, T0 + 600).is_empty());
    }

    #[test]
    fn saves_window_positions_of_mapped_visible_clients() {
        let cfg = Watcher {
            save_window_positions: true,
            ..Watcher::default()
        };
        let mut c = client();
        assert!(see(&cfg, &c, None, T0 + 30).is_empty());
        assert_eq!(see(&cfg, &c, None, T0 + 31), vec![Action::SaveWindow]);
        c.state = ClientState::Minimized; // a minimized rect is off screen
        assert!(see(&cfg, &c, None, T0 + 31).is_empty());
        c.state = ClientState::Running;
        c.account_id = None;
        assert!(see(&cfg, &c, None, T0 + 31).is_empty());
    }

    const TS: &str = "2024-01-02T03:04:05.678Z,12.345678,1a2b,6 ";

    fn feed(lines: &[&str], verify: bool) -> LogState {
        let mut s = LogState::default();
        for (i, l) in lines.iter().enumerate() {
            s.feed(&format!("{TS}{l}"), T0 + i as u64, verify);
        }
        s
    }

    #[test]
    fn log_connection_lines() {
        let s = feed(
            &["[FLog::Output] ! Joining game 'b2a1c3d4-0000-1111-2222-333344445555' place 1818 at 10.0.0.1"],
            true,
        );
        assert!(s.connected && s.disconnected_at.is_none());
        let s = feed(
            &[
                "[FLog::Output] ! Joining game 'b2a1c3d4-0000-1111-2222-333344445555' place 1818 at 10.0.0.1",
                "[FLog::Network] Sending disconnect with reason: 277",
            ],
            true,
        );
        assert!(!s.connected);
        assert_eq!(s.disconnected_at, Some(T0 + 1));
    }

    #[test]
    fn log_home_menu_with_and_without_data_model_check() {
        let init = "[FLog::UGCGameController] UGCGameController, initialized DataModel(1F2E3D4C)";
        let leave = "[FLog::UGCGameController] UGCGameController::leave (blocking:1) dataModel(1F2E3D4C)";
        let other = "[FLog::UGCGameController] UGCGameController::leave (blocking:1) dataModel(AAAA)";
        let back = RETURN_TO_APP[1];
        assert!(feed(&[init, leave, back], true).home_menu);
        assert!(
            !feed(&[init, other, back], true).home_menu,
            "another DataModel stopped: not ours"
        );
        assert!(
            feed(&[init, other, back], false).home_menu,
            "without the check any return counts"
        );
        let pause =
            "[FLog::SurfaceController] SurfaceController[_:1]::pause dataModel(1F2E3D4C), view(5), destroyView:1.";
        assert!(
            feed(&[init, pause, "x", back], true).home_menu,
            "paused DataModel counts"
        );
        assert!(feed(&[back], true).home_menu, "no line before: upstream kills");
    }

    #[test]
    fn tail_reads_appended_lines_only_once() {
        let dir = std::env::temp_dir().join(format!("ram-core-tail-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("0.1_20240101T000000Z_Player_AB_last.log");
        std::fs::write(
            &path,
            format!("{TS}[FLog::Network] Sending disconnect with reason: 1\n{TS}[FLog::Out"),
        )
        .unwrap();
        let mut tail = LogTail::new(path.clone());
        let mut s = LogState::default();
        tail.read(&mut s, T0, true).unwrap();
        assert_eq!(s.disconnected_at, Some(T0));
        let mut f = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        std::io::Write::write_all(&mut f, b"put] ! Joining game 'x' place 1 at 1\n").unwrap();
        tail.read(&mut s, T0 + 1, true).unwrap();
        assert!(s.connected, "the half line was completed, not lost");
        assert_eq!(s.disconnected_at, Some(T0), "old lines are not read twice");

        // Discovery: one fresh player log is found; a second candidate makes it ambiguous.
        let now = std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let mut claimed = HashSet::new();
        assert_eq!(find_log(&dir, now, &claimed), Some(path.clone()));
        assert_eq!(
            find_log(&dir, now + LOG_WINDOW_S + 10, &claimed),
            None,
            "created long before the start"
        );
        std::fs::write(dir.join("0.1_20240101T000001Z_Player_CD_last.log"), "").unwrap();
        assert_eq!(find_log(&dir, now, &claimed), None, "two candidates: no guess");
        claimed.insert(path);
        assert!(
            find_log(&dir, now, &claimed).is_some(),
            "a claimed log is out of the running"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
