//! Roblox client processes. A client is traced to its account by the BrowserTrackerID on its command line.
//! - here: finding and closing an account's clients (upstream `AutoCloseLastProcess`), starting the `roblox-player:` URI;
//! - [`scan`]: the live client list (CPU, RAM, window, state);
//! - [`control`]: per-pid priority, affinity, window show/hide, working-set trim, close;
//! - [`rules`]: per-account resource rules; [`window`]: window position memory;
//! - [`watcher`]: upstream's watcher rules as a pure decision function;
//! - [`plan`]: what one scan does to one client (rules, placement, watcher verdict), pure.
//!
//! Every action re-checks that the pid is still the player exe right before it acts (pids get reused).

pub mod control;
pub mod plan;
pub mod rules;
pub mod scan;
pub mod watcher;
pub mod window;

use std::time::Duration;

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use windows::{
    Win32::{
        Foundation::{LPARAM, WPARAM},
        UI::{
            Shell::ShellExecuteW,
            WindowsAndMessaging::{PostMessageW, SW_SHOWNORMAL, WM_CLOSE},
        },
    },
    core::{HSTRING, w},
};

use crate::{AppError, AppResult};

pub const PLAYER_EXE: &str = "RobloxPlayerBeta.exe";
pub(crate) const CLOSE_GRACE: Duration = Duration::from_millis(500);
const BTID_KEYS: [&str; 2] = ["-b ", "browsertrackerid:"];

/// The digit runs following `-b ` (upstream's match) or the URI's `browsertrackerid:` in `cmdline`.
fn btids(cmdline: &str) -> impl Iterator<Item = String> {
    let lower = cmdline.to_ascii_lowercase();
    let mut out = Vec::new();
    for key in BTID_KEYS {
        for (i, _) in lower.match_indices(key) {
            let rest = &lower[i + key.len()..];
            let n = rest.bytes().take_while(u8::is_ascii_digit).count();
            if n > 0 {
                out.push(rest[..n].to_owned());
            }
        }
    }
    out.into_iter()
}

/// True when `cmdline` was started for `btid`: `-b <id>` (upstream's match) or the URI's `browsertrackerid:<id>`.
pub fn has_btid(cmdline: &str, btid: &str) -> bool {
    btids(cmdline).any(|b| b == btid)
}

/// The BrowserTrackerID a client was started with, if its command line carries one.
pub fn btid_of(cmdline: &str) -> Option<String> {
    btids(cmdline).next()
}

/// Logical CPUs of the machine (CPU % scaling, the affinity picker).
pub fn cpus() -> u32 {
    std::thread::available_parallelism().map_or(1, |n| n.get() as u32)
}

fn system() -> AppResult<System> {
    System::new().map_err(|e| AppError::new("process_list", e.to_string()))
}

pub(crate) fn cmdline(p: &sysinfo::Process) -> String {
    let cmd: Vec<_> = p.cmd().iter().map(|a| a.to_string_lossy()).collect();
    cmd.join(" ")
}

/// `exe` processes among `which` whose command line carries `btid`, with the refreshed process table.
fn matching(which: ProcessesToUpdate<'_>, exe: &str, btid: &str) -> AppResult<(System, Vec<Pid>)> {
    let mut sys = system()?;
    sys.refresh_processes_specifics(which, true, ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always));
    let pids = sys
        .processes()
        .values()
        .filter(|p| p.name().eq_ignore_ascii_case(exe) && has_btid(&cmdline(p), btid))
        .map(|p| p.pid())
        .collect();
    Ok((sys, pids))
}

/// Pids of running `exe` processes started for `btid`.
pub fn find(exe: &str, btid: &str) -> AppResult<Vec<u32>> {
    Ok(matching(ProcessesToUpdate::All, exe, btid)?
        .1
        .iter()
        .map(|p| p.as_u32())
        .collect())
}

/// Asks every top-level window of `pids` to close (`WM_CLOSE`, as upstream's `CloseMainWindow`).
pub(crate) fn post_close(pids: &[u32]) {
    for (_, hwnd) in window::top_windows(pids) {
        // SAFETY: posting a message to a window handle just enumerated; a stale handle only fails the call.
        let _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
}

/// Closes the `exe` clients started for `btid`: asks their windows to close, waits a moment, then kills those that
/// still run, after checking again that each pid is still that exe with that tracker id (pids get reused).
pub fn close(exe: &str, btid: &str) -> AppResult<()> {
    let pids = find(exe, btid)?;
    if pids.is_empty() {
        return Ok(());
    }
    post_close(&pids);
    std::thread::sleep(CLOSE_GRACE);
    let ids: Vec<Pid> = pids.iter().map(|&p| Pid::from_u32(p)).collect();
    let (sys, still) = matching(ProcessesToUpdate::Some(&ids), exe, btid)?;
    for p in still.iter().filter_map(|pid| sys.process(*pid)) {
        p.kill();
    }
    Ok(())
}

/// Hands the URI to its registered handler (Roblox's launcher, or Bloxstrap/Fishstrap).
pub fn open_uri(uri: &str) -> AppResult<()> {
    // SAFETY: plain call with owned wide strings.
    let r = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(uri), None, None, SW_SHOWNORMAL) };
    // ShellExecute's documented contract: values <= 32 are errors (31 = no handler registered).
    if r.0 as isize <= 32 {
        return Err(AppError::new(
            "roblox_not_installed",
            format!("ShellExecute error {}", r.0 as isize),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{os::windows::process::CommandExt, process::Command};

    #[test]
    fn btid_match_is_exact() {
        assert!(has_btid(
            r#""C:\x\RobloxPlayerBeta.exe" --app -t T -j "u" -b 123456789012 --launchtime=1"#,
            "123456789012"
        ));
        assert!(has_btid(
            "RobloxPlayerBeta.exe roblox-player:1+launchmode:play+browsertrackerid:123456789012+robloxLocale:en_us",
            "123456789012"
        ));
        assert!(!has_btid("x -b 1234567890123", "123456789012"));
        assert!(!has_btid("x -b 12345678901", "123456789012"));
        assert!(!has_btid("x", "123456789012"));
    }

    #[test]
    fn btid_of_reads_either_form() {
        assert_eq!(btid_of("x --app -t T -b 42 --rloc").as_deref(), Some("42"));
        assert_eq!(
            btid_of("x roblox-player:1+BrowserTrackerId:77+gameLocale:en").as_deref(),
            Some("77")
        );
        assert_eq!(btid_of("x -b -t T"), None);
        assert_eq!(btid_of(""), None);
    }

    #[test]
    fn finds_and_closes_only_its_own_process() {
        let btid = crate::launch::btid::new_btid();
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        // A process this test starts: its command line carries `-b <btid>` like a Roblox client's.
        let mut child = Command::new("cmd.exe")
            .args(["/c", &format!("ping -n 30 127.0.0.1 >nul & rem -b {btid}")])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .unwrap();
        assert_eq!(find("cmd.exe", &btid).unwrap(), vec![child.id()]);
        // Another tracker id matches nothing, so nothing is closed.
        close("cmd.exe", &crate::launch::btid::new_btid()).unwrap();
        assert!(child.try_wait().unwrap().is_none());
        close("cmd.exe", &btid).unwrap();
        let status = child.wait().unwrap();
        assert!(!status.success());
        assert!(find("cmd.exe", &btid).unwrap().is_empty());
    }
}
