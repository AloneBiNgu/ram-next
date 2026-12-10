//! Controls on one client process by pid: priority class, CPU affinity, window minimize/hide/show, working-set trim,
//! close. Each re-checks right before acting that the pid is still `exe` (pids get reused), so a control never lands
//! on another program.

use serde::{Deserialize, Serialize};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE},
    System::{
        ProcessStatus::EmptyWorkingSet,
        Threading::{
            ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, GetPriorityClass, GetProcessAffinityMask,
            HIGH_PRIORITY_CLASS, IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, OpenProcess, PROCESS_ACCESS_RIGHTS,
            PROCESS_CREATION_FLAGS, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION, PROCESS_SET_QUOTA,
            SetPriorityClass, SetProcessAffinityMask,
        },
    },
    UI::WindowsAndMessaging::{SHOW_WINDOW_CMD, SW_HIDE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, ShowWindowAsync},
};

use super::{CLOSE_GRACE, post_close, system, window};
use crate::{AppError, AppResult};

/// Windows priority classes offered (Realtime is left out: it can starve the whole machine).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Priority {
    Idle,
    BelowNormal,
    Normal,
    AboveNormal,
    High,
}

impl Priority {
    fn class(self) -> PROCESS_CREATION_FLAGS {
        match self {
            Self::Idle => IDLE_PRIORITY_CLASS,
            Self::BelowNormal => BELOW_NORMAL_PRIORITY_CLASS,
            Self::Normal => NORMAL_PRIORITY_CLASS,
            Self::AboveNormal => ABOVE_NORMAL_PRIORITY_CLASS,
            Self::High => HIGH_PRIORITY_CLASS,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WindowCmd {
    Minimize,
    Hide,
    /// Shows a hidden window and restores a minimized one.
    Show,
}

/// One action on a client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Control {
    Priority {
        priority: Priority,
    },
    /// Bit n = logical CPU n; must keep at least one CPU the machine has.
    Affinity {
        mask: u64,
    },
    Window {
        cmd: WindowCmd,
    },
    Trim,
    /// Asks the windows to close, then kills the process if it is still there (as auto-close does).
    Close,
}

fn gone(pid: u32) -> AppError {
    AppError::new("process_gone", format!("process {pid} is no longer a Roblox client"))
}

/// The pid's start time, when it is a running `exe` process; `process_gone` otherwise.
pub fn identity(pid: u32, exe: &str) -> AppResult<u64> {
    let mut sys = system()?;
    let id = Pid::from_u32(pid);
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[id]), true, ProcessRefreshKind::nothing());
    sys.process(id)
        .filter(|p| p.name().eq_ignore_ascii_case(exe))
        .map(|p| p.start_time())
        .ok_or_else(|| gone(pid))
}

/// An open process handle, closed on drop.
struct Handle(HANDLE);

impl Handle {
    fn open(pid: u32, access: PROCESS_ACCESS_RIGHTS) -> AppResult<Self> {
        // SAFETY: plain call; the handle is closed by `Drop`.
        unsafe { OpenProcess(access, false, pid) }
            .map(Self)
            .map_err(|e| win_err(pid, e))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle came from `OpenProcess` and is closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn win_err(pid: u32, e: windows::core::Error) -> AppError {
    AppError::new("process_access", format!("process {pid}: {}", e.message()))
}

/// The process's affinity mask and the machine's (bit n = logical CPU n).
pub fn affinity(pid: u32) -> AppResult<(u64, u64)> {
    let h = Handle::open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let (mut proc_mask, mut sys_mask) = (0usize, 0usize);
    // SAFETY: plain query into locals.
    unsafe { GetProcessAffinityMask(h.0, &mut proc_mask, &mut sys_mask) }.map_err(|e| win_err(pid, e))?;
    Ok((proc_mask as u64, sys_mask as u64))
}

/// The process's priority class, when it is one of [`Priority`].
pub fn priority(pid: u32) -> AppResult<Option<Priority>> {
    let h = Handle::open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    // SAFETY: plain query.
    let class = unsafe { GetPriorityClass(h.0) };
    Ok([
        Priority::Idle,
        Priority::BelowNormal,
        Priority::Normal,
        Priority::AboveNormal,
        Priority::High,
    ]
    .into_iter()
    .find(|p| p.class().0 == class))
}

fn show(pid: u32, cmd: SHOW_WINDOW_CMD) -> AppResult<()> {
    let wins = window::main_windows(&[pid]);
    let w = wins
        .get(&pid)
        .ok_or_else(|| AppError::new("no_window", format!("process {pid} has no window yet")))?;
    // SAFETY: async show on a window handle just enumerated; never blocks on a hung window.
    let _ = unsafe { ShowWindowAsync(w.hwnd, cmd) };
    Ok(())
}

/// Applies `c` to `pid` after checking it is still `exe`.
pub fn apply(pid: u32, exe: &str, c: Control) -> AppResult<()> {
    let started = identity(pid, exe)?;
    match c {
        Control::Priority { priority } => {
            let h = Handle::open(pid, PROCESS_SET_INFORMATION)?;
            // SAFETY: plain call on an open handle.
            unsafe { SetPriorityClass(h.0, priority.class()) }.map_err(|e| win_err(pid, e))
        }
        Control::Affinity { mask } => {
            let all = affinity(pid)?.1;
            if mask & all == 0 {
                return Err(AppError::new("affinity_invalid", "pick at least one CPU"));
            }
            let h = Handle::open(pid, PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION)?;
            // SAFETY: plain call on an open handle.
            unsafe { SetProcessAffinityMask(h.0, (mask & all) as usize) }.map_err(|e| win_err(pid, e))
        }
        Control::Window { cmd } => match cmd {
            WindowCmd::Minimize => show(pid, SW_MINIMIZE),
            WindowCmd::Hide => show(pid, SW_HIDE),
            WindowCmd::Show => show(pid, SW_SHOW).and_then(|()| show(pid, SW_RESTORE)),
        },
        Control::Trim => {
            let h = Handle::open(pid, PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION)?;
            // SAFETY: plain call on an open handle; Windows pages the memory back in as the game touches it.
            unsafe { EmptyWorkingSet(h.0) }.map_err(|e| win_err(pid, e))
        }
        Control::Close => {
            post_close(&[pid]);
            std::thread::sleep(CLOSE_GRACE);
            kill(pid, exe, started)
        }
    }
}

/// Kills `pid` if it is still `exe` started at `started` (the same process, not a reused pid). Already gone = done.
pub fn kill(pid: u32, exe: &str, started: u64) -> AppResult<()> {
    let mut sys = system()?;
    let id = Pid::from_u32(pid);
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[id]), true, ProcessRefreshKind::nothing());
    if let Some(p) = sys
        .process(id)
        .filter(|p| p.name().eq_ignore_ascii_case(exe) && p.start_time() == started)
    {
        p.kill();
    }
    Ok(())
}
