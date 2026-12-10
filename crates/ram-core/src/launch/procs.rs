//! Starting the `roblox-player:` URI and closing an account's previous client (upstream `AutoCloseLastProcess`).
//! The full process manager is S6.

use std::time::Duration;

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        UI::{
            Shell::ShellExecuteW,
            WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, PostMessageW, SW_SHOWNORMAL, WM_CLOSE},
        },
    },
    core::{BOOL, HSTRING, w},
};

use crate::{AppError, AppResult};

pub const PLAYER_EXE: &str = "RobloxPlayerBeta.exe";
const CLOSE_GRACE: Duration = Duration::from_millis(500);

/// True when `cmdline` was started for `btid`: `-b <id>` (upstream's match) or the URI's `browsertrackerid:<id>`.
pub fn has_btid(cmdline: &str, btid: &str) -> bool {
    let lower = cmdline.to_ascii_lowercase();
    ["-b ", "browsertrackerid:"].iter().any(|key| {
        lower.match_indices(key).any(|(i, _)| {
            let rest = &lower[i + key.len()..];
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            &rest[..digits] == btid
        })
    })
}

fn system() -> AppResult<System> {
    System::new().map_err(|e| AppError::new("process_list", e.to_string()))
}

/// `exe` processes among `which` whose command line carries `btid`, with the refreshed process table.
fn matching(which: ProcessesToUpdate<'_>, exe: &str, btid: &str) -> AppResult<(System, Vec<Pid>)> {
    let mut sys = system()?;
    sys.refresh_processes_specifics(which, true, ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always));
    let pids = sys
        .processes()
        .values()
        .filter(|p| {
            let cmd: Vec<_> = p.cmd().iter().map(|a| a.to_string_lossy()).collect();
            p.name().eq_ignore_ascii_case(exe) && has_btid(&cmd.join(" "), btid)
        })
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

unsafe extern "system" fn post_close(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: `lparam` is the `&[u32]` passed by `close`, alive for the whole `EnumWindows` call.
    let pids = unsafe { &*(lparam.0 as *const &[u32]) };
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pids.contains(&pid) {
        let _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
    true.into()
}

/// Closes the `exe` clients started for `btid`: asks their windows to close, waits a moment, then kills those that
/// still run, after checking again that each pid is still that exe with that tracker id (pids get reused).
pub fn close(exe: &str, btid: &str) -> AppResult<()> {
    let pids = find(exe, btid)?;
    if pids.is_empty() {
        return Ok(());
    }
    let list: &[u32] = &pids;
    // SAFETY: the callback only reads `list` through the pointer, during this call.
    let _ = unsafe { EnumWindows(Some(post_close), LPARAM(&list as *const &[u32] as isize)) };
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
