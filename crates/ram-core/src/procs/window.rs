//! Client windows: enumeration, the main window of a client, and window position memory in the account's Fields
//! under upstream's keys (`Window_Position_X/Y`, `Window_Width/Height`, see upstream `Account.AdjustWindowPosition`
//! and `RobloxWatcher.CheckProcesses`), so imported accounts keep their positions.

use std::collections::{BTreeMap, HashMap};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        UI::WindowsAndMessaging::{
            EnumWindows, GW_OWNER, GetClassNameW, GetWindow, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
            IsHungAppWindow, IsIconic, IsWindowVisible, MoveWindow,
        },
    },
    core::BOOL,
};

pub const FIELD_X: &str = "Window_Position_X";
pub const FIELD_Y: &str = "Window_Position_Y";
pub const FIELD_W: &str = "Window_Width";
pub const FIELD_H: &str = "Window_Height";

/// Helper windows every GUI process owns; never a client's main window.
const HELPER_CLASSES: [&str; 2] = ["IME", "MSCTFIME UI"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    /// The saved position, when all four upstream Fields hold integers (upstream's `int.TryParse` on each).
    pub fn from_fields(fields: &BTreeMap<String, String>) -> Option<Self> {
        let get = |k: &str| fields.get(k)?.trim().parse::<i32>().ok();
        Some(Self {
            x: get(FIELD_X)?,
            y: get(FIELD_Y)?,
            w: get(FIELD_W)?,
            h: get(FIELD_H)?,
        })
    }

    /// Writes the four Fields; returns whether anything changed (so an unchanged window costs no save).
    pub fn write_fields(&self, fields: &mut BTreeMap<String, String>) -> bool {
        let mut changed = false;
        for (k, v) in [
            (FIELD_X, self.x),
            (FIELD_Y, self.y),
            (FIELD_W, self.w),
            (FIELD_H, self.h),
        ] {
            let v = v.to_string();
            if fields.get(k) != Some(&v) {
                fields.insert(k.into(), v);
                changed = true;
            }
        }
        changed
    }
}

/// A client's main window as seen on one scan.
#[derive(Debug, Clone)]
pub struct Win {
    pub hwnd: HWND,
    pub title: String,
    pub visible: bool,
    pub iconic: bool,
    pub hung: bool,
}

unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: `lparam` is the `&mut (&[u32], Vec<..>)` passed by `top_windows`, alive for the whole `EnumWindows` call.
    let (pids, out) = unsafe { &mut *(lparam.0 as *mut (&[u32], Vec<(u32, HWND)>)) };
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pids.contains(&pid) {
        out.push((pid, hwnd));
    }
    true.into()
}

/// Every top-level window of `pids`, with its pid.
pub(crate) fn top_windows(pids: &[u32]) -> Vec<(u32, HWND)> {
    let mut acc: (&[u32], Vec<(u32, HWND)>) = (pids, Vec::new());
    // SAFETY: the callback only touches `acc` through the pointer, during this call.
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&mut acc as *mut _ as isize)) };
    acc.1
}

fn text(buf: &[u16], n: i32) -> String {
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// Unowned, titled, not an IME helper: a candidate main window.
fn describe(hwnd: HWND) -> Option<Win> {
    // SAFETY: read-only queries on a handle just enumerated; a stale handle returns empty values.
    unsafe {
        if GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid()) {
            return None;
        }
        let mut buf = [0u16; 256];
        let n = GetClassNameW(hwnd, &mut buf);
        if HELPER_CLASSES.contains(&text(&buf, n).as_str()) {
            return None;
        }
        let n = GetWindowTextW(hwnd, &mut buf);
        let title = text(&buf, n);
        if title.is_empty() {
            return None;
        }
        Some(Win {
            hwnd,
            title,
            visible: IsWindowVisible(hwnd).as_bool(),
            iconic: IsIconic(hwnd).as_bool(),
            hung: IsHungAppWindow(hwnd).as_bool(),
        })
    }
}

/// The main window of each pid that has one: a visible candidate first, else a hidden one (hidden by the user).
pub fn main_windows(pids: &[u32]) -> HashMap<u32, Win> {
    let mut out: HashMap<u32, Win> = HashMap::new();
    for (pid, hwnd) in top_windows(pids) {
        let Some(w) = describe(hwnd) else { continue };
        if out.get(&pid).is_none_or(|old| !old.visible && w.visible) {
            out.insert(pid, w);
        }
    }
    out
}

/// The window's screen rectangle (`hwnd` as in [`super::scan::ClientInfo::hwnd`]).
pub fn rect_of(hwnd: isize) -> Option<Rect> {
    let mut r = RECT::default();
    // SAFETY: plain query into a local; a stale handle only fails.
    unsafe { GetWindowRect(HWND(hwnd as *mut _), &mut r) }.ok()?;
    Some(Rect {
        x: r.left,
        y: r.top,
        w: r.right - r.left,
        h: r.bottom - r.top,
    })
}

/// Moves and sizes the window (upstream `MoveWindow(..., true)`).
pub fn move_to(hwnd: isize, r: Rect) -> bool {
    // SAFETY: plain call on a window handle; a stale handle only fails.
    unsafe { MoveWindow(HWND(hwnd as *mut _), r.x, r.y, r.w, r.h, true) }.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_fields_round_trip() {
        let mut fields = BTreeMap::from([("Other".to_owned(), "x".to_owned())]);
        assert_eq!(Rect::from_fields(&fields), None);
        let r = Rect {
            x: -8,
            y: 20,
            w: 816,
            h: 639,
        };
        assert!(r.write_fields(&mut fields));
        assert!(!r.write_fields(&mut fields), "same rect writes nothing");
        assert_eq!(fields[FIELD_X], "-8");
        assert_eq!(fields[FIELD_H], "639");
        assert_eq!(Rect::from_fields(&fields), Some(r));
        assert_eq!(fields["Other"], "x");
        // Upstream needs all four integers.
        fields.insert(FIELD_W.into(), "wide".into());
        assert_eq!(Rect::from_fields(&fields), None);
    }
}
