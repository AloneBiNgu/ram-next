//! The live client list: every running player process, mapped to its account by BrowserTrackerID, with CPU, RAM,
//! main window title, start time and state.

use std::collections::HashMap;

use serde::Serialize;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

use super::{btid_of, cmdline, system, window};
use crate::AppResult;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ClientState {
    /// No main window yet (loading, or Roblox's second process).
    Starting,
    Running,
    Minimized,
    Hidden,
    /// Windows reports the window as hung.
    NotResponding,
}

/// One running client.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientInfo {
    pub pid: u32,
    /// The account whose BrowserTrackerID is on the command line.
    pub account_id: Option<u64>,
    pub btid: Option<String>,
    /// Share of the whole machine (0–100).
    pub cpu_pct: f32,
    /// Working set.
    pub ram_bytes: u64,
    pub title: String,
    /// Unix seconds.
    pub started_at: u64,
    pub state: ClientState,
    /// Main window handle (0 = none). Never sent to the UI.
    #[serde(skip)]
    pub hwnd: isize,
    /// The main window has the keyboard focus.
    #[serde(skip)]
    pub focused: bool,
    #[serde(skip)]
    pub cmdline: String,
}

/// The BrowserTrackerID on `cmdline` and the account it belongs to (`by_btid`: tracker id → account id).
pub fn account_of(cmdline: &str, by_btid: &HashMap<String, u64>) -> (Option<String>, Option<u64>) {
    let btid = btid_of(cmdline);
    let account = btid.as_ref().and_then(|b| by_btid.get(b).copied());
    (btid, account)
}

/// Keeps the process table between scans (CPU % is a difference between two reads).
pub struct Scanner {
    sys: System,
    exe: String,
    cpus: f32,
}

impl Scanner {
    pub fn new(exe: impl Into<String>) -> AppResult<Self> {
        let cpus = super::cpus() as f32;
        Ok(Self {
            sys: system()?,
            exe: exe.into(),
            cpus,
        })
    }

    pub fn exe(&self) -> &str {
        &self.exe
    }

    /// Every running client, oldest first.
    pub fn scan(&mut self, by_btid: &HashMap<String, u64>) -> Vec<ClientInfo> {
        // Names of every process (cheap), then CPU/RAM for the clients only; the command line is read once per pid.
        self.sys
            .refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
        let pids: Vec<Pid> = self
            .sys
            .processes()
            .values()
            .filter(|p| p.name().eq_ignore_ascii_case(&self.exe))
            .map(|p| p.pid())
            .collect();
        if pids.is_empty() {
            return Vec::new();
        }
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::Some(&pids),
            false,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .with_cmd(UpdateKind::OnlyIfNotSet),
        );
        let raw: Vec<u32> = pids.iter().map(|p| p.as_u32()).collect();
        let wins = window::main_windows(&raw);
        // SAFETY: plain query.
        let fg = unsafe { GetForegroundWindow() };
        let mut out: Vec<ClientInfo> = pids
            .iter()
            .filter_map(|pid| self.sys.process(*pid))
            .map(|p| {
                let pid = p.pid().as_u32();
                let cmdline = cmdline(p);
                let (btid, account_id) = account_of(&cmdline, by_btid);
                let win = wins.get(&pid);
                let state = match win {
                    None => ClientState::Starting,
                    Some(w) if w.hung => ClientState::NotResponding,
                    Some(w) if !w.visible => ClientState::Hidden,
                    Some(w) if w.iconic => ClientState::Minimized,
                    Some(_) => ClientState::Running,
                };
                ClientInfo {
                    pid,
                    account_id,
                    btid,
                    cpu_pct: p.cpu_usage() / self.cpus,
                    ram_bytes: p.memory(),
                    title: win.map(|w| w.title.clone()).unwrap_or_default(),
                    started_at: p.start_time(),
                    state,
                    hwnd: win.map_or(0, |w| w.hwnd.0 as isize),
                    focused: win.is_some_and(|w| w.hwnd == fg),
                    cmdline,
                }
            })
            .collect();
        out.sort_by_key(|c| (c.started_at, c.pid));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_command_lines_to_accounts() {
        let by = HashMap::from([("111111111111".to_owned(), 7u64), ("222222222222".to_owned(), 8u64)]);
        // Roblox's launcher starts the player with `-b <id>` (upstream's match).
        let dash_b = r#""C:\R\RobloxPlayerBeta.exe" --app -t T -j "https://x" -b 111111111111 --launchtime=1"#;
        assert_eq!(account_of(dash_b, &by), (Some("111111111111".into()), Some(7)));
        // Bootstrappers may pass the URI itself.
        let uri =
            "RobloxPlayerBeta.exe roblox-player:1+launchmode:play+browsertrackerid:222222222222+robloxLocale:en_us";
        assert_eq!(account_of(uri, &by), (Some("222222222222".into()), Some(8)));
        // A tracker id of no stored account, and no tracker id at all.
        assert_eq!(account_of("x -b 999", &by), (Some("999".into()), None));
        assert_eq!(account_of("RobloxPlayerBeta.exe", &by), (None, None));
        // Two clients of one account both map to it.
        let second = "RobloxPlayerBeta.exe --app -t U -b 111111111111";
        assert_eq!(account_of(second, &by).1, account_of(dash_b, &by).1);
    }
}
