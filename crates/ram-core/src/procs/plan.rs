//! What the processes loop does to one client on one scan, as a pure function: per-account rules (priority and
//! affinity once, minimize once, trim every few minutes), moving a new client's window to its remembered place, and
//! the watcher's verdict. The app only scans, carries the plan out and reports.

use super::{
    control::{Control, WindowCmd},
    rules::Rules,
    scan::ClientInfo,
    watcher::{self, Action, LogState, LogTail, Observation, Reason},
    window::Rect,
};
use crate::settings::Watcher;

/// Auto-trim repeats this often: Windows pages the memory back in as the game touches it.
pub const TRIM_EVERY_S: u64 = 300;

/// What the loop remembers of one client between scans.
#[derive(Default)]
pub struct Tracked {
    /// Unix s the loop first saw this pid.
    pub first_seen: u64,
    /// The client's account as of the last plan (`None` = unknown).
    pub account_id: Option<u64>,
    ruled: bool,
    placed: bool,
    minimized: bool,
    trimmed_at: Option<u64>,
    /// The client's log once found (the app reads it; reading is I/O).
    pub log: Option<LogTail>,
    pub log_state: LogState,
}

impl Tracked {
    pub fn new(now: u64) -> Self {
        Self {
            first_seen: now,
            ..Self::default()
        }
    }

    /// The account's rules changed: they apply again on the next scan.
    pub fn rules_changed(&mut self) {
        (self.ruled, self.minimized, self.trimmed_at) = (false, false, None);
    }
}

/// The rules of accounts `ids` changed: only their clients get them again.
pub fn rules_changed<'a>(tracked: impl IntoIterator<Item = &'a mut Tracked>, ids: &[u64]) {
    for t in tracked {
        if t.account_id.is_some_and(|id| ids.contains(&id)) {
            t.rules_changed();
        }
    }
}

/// The scan this plan is for.
pub struct Scan<'a> {
    pub watcher: &'a Watcher,
    /// Unix s the watcher was turned on (only read when it is on).
    pub since: u64,
    /// The watcher's `scan_interval` has passed: its rules run on this scan.
    pub watch_due: bool,
    /// Unix s the app started: only clients started after it are moved (upstream moved only what it launched).
    pub app_started: u64,
    pub now: u64,
}

#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    /// Rule actions, in order.
    pub controls: Vec<Control>,
    /// Move the main window here.
    pub place: Option<Rect>,
    /// The watcher closes the client.
    pub kill: Option<Reason>,
    /// The watcher remembers the window's current place for the account.
    pub save_window: bool,
}

/// The plan for client `c`; `rules` and `rect` are its account's (both `None` for an unknown account).
pub fn plan(s: &Scan, c: &ClientInfo, t: &mut Tracked, rules: Option<&Rules>, rect: Option<Rect>) -> Plan {
    let mut p = Plan::default();
    t.account_id = c.account_id;
    if let Some(r) = rules {
        if !t.ruled {
            p.controls
                .extend(r.priority.map(|priority| Control::Priority { priority }));
            p.controls.extend(r.affinity.map(|mask| Control::Affinity { mask }));
            t.ruled = true;
        }
        if c.hwnd != 0 {
            if r.auto_minimize && !t.minimized {
                p.controls.push(Control::Window {
                    cmd: WindowCmd::Minimize,
                });
                t.minimized = true;
            }
            if r.auto_trim && t.trimmed_at.is_none_or(|at| s.now >= at + TRIM_EVERY_S) {
                p.controls.push(Control::Trim);
                t.trimmed_at = Some(s.now);
            }
        }
    }
    if s.watcher.save_window_positions && !t.placed && c.hwnd != 0 && c.account_id.is_some() {
        p.place = rect.filter(|_| c.started_at >= s.app_started);
        t.placed = true;
    }
    if s.watch_due {
        let o = Observation {
            client: c,
            first_seen: t.first_seen,
            log: t.log.as_ref().map(|_| &t.log_state),
        };
        for a in watcher::observe(s.watcher, s.since, &o, s.now) {
            match a {
                Action::Kill(r) => p.kill = Some(r),
                Action::SaveWindow => p.save_window = true,
            }
        }
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::procs::{control::Priority, scan::ClientState};

    const T0: u64 = 1_000_000;

    fn client(hwnd: isize) -> ClientInfo {
        ClientInfo {
            pid: 42,
            account_id: Some(7),
            btid: Some("1".into()),
            cpu_pct: 1.0,
            ram_bytes: 900 << 20,
            title: "Roblox".into(),
            started_at: T0,
            state: ClientState::Running,
            hwnd,
            focused: false,
            cmdline: "RobloxPlayerBeta.exe --app -t T -j J -b 1".into(),
        }
    }

    fn scan(w: &Watcher, now: u64, watch_due: bool) -> Scan<'_> {
        Scan {
            watcher: w,
            since: T0 - 100,
            watch_due,
            app_started: T0 - 10,
            now,
        }
    }

    const RECT: Rect = Rect {
        x: 1,
        y: 2,
        w: 300,
        h: 200,
    };

    #[test]
    fn rules_run_once_and_trim_repeats() {
        let w = Watcher::default();
        let r = Rules {
            priority: Some(Priority::BelowNormal),
            affinity: Some(3),
            auto_minimize: true,
            auto_trim: true,
            max_fps: None,
        };
        let mut t = Tracked::new(T0);
        // No window yet: priority and affinity now, minimize and trim wait for the window.
        let p = plan(&scan(&w, T0, false), &client(0), &mut t, Some(&r), None);
        assert_eq!(
            p.controls,
            [
                Control::Priority {
                    priority: Priority::BelowNormal
                },
                Control::Affinity { mask: 3 }
            ]
        );
        let p = plan(&scan(&w, T0 + 5, false), &client(9), &mut t, Some(&r), None);
        assert_eq!(
            p.controls,
            [
                Control::Window {
                    cmd: WindowCmd::Minimize
                },
                Control::Trim
            ]
        );
        let at = T0 + 5;
        assert!(
            plan(
                &scan(&w, at + TRIM_EVERY_S - 1, false),
                &client(9),
                &mut t,
                Some(&r),
                None
            )
            .controls
            .is_empty()
        );
        assert_eq!(
            plan(&scan(&w, at + TRIM_EVERY_S, false), &client(9), &mut t, Some(&r), None).controls,
            [Control::Trim],
            "trim again after the period; minimize never repeats"
        );
    }

    #[test]
    fn no_rules_no_controls() {
        let w = Watcher::default();
        let mut t = Tracked::new(T0);
        assert_eq!(
            plan(&scan(&w, T0, true), &client(9), &mut t, None, None),
            Plan::default()
        );
    }

    #[test]
    fn rules_change_resets_only_that_accounts_clients() {
        let w = Watcher::default();
        let r = Rules {
            priority: Some(Priority::BelowNormal),
            ..Rules::default()
        };
        let mut other = client(9);
        other.account_id = Some(8);
        let (mut a, mut b) = (Tracked::new(T0), Tracked::new(T0));
        plan(&scan(&w, T0, false), &client(9), &mut a, Some(&r), None);
        plan(&scan(&w, T0, false), &other, &mut b, Some(&r), None);
        rules_changed([&mut a, &mut b], &[7]);
        assert_eq!(
            plan(&scan(&w, T0, false), &client(9), &mut a, Some(&r), None)
                .controls
                .len(),
            1
        );
        assert!(
            plan(&scan(&w, T0, false), &other, &mut b, Some(&r), None)
                .controls
                .is_empty(),
            "account 8's client keeps its applied rules"
        );
    }

    #[test]
    fn window_placed_once_and_only_for_clients_started_after_the_app() {
        let w = Watcher {
            save_window_positions: true,
            ..Watcher::default()
        };
        let mut t = Tracked::new(T0);
        assert_eq!(
            plan(&scan(&w, T0, false), &client(0), &mut t, None, Some(RECT)).place,
            None,
            "no window yet"
        );
        assert_eq!(
            plan(&scan(&w, T0, false), &client(9), &mut t, None, Some(RECT)).place,
            Some(RECT)
        );
        assert_eq!(
            plan(&scan(&w, T0, false), &client(9), &mut t, None, Some(RECT)).place,
            None,
            "only once"
        );

        let mut old = client(9);
        old.started_at = T0 - 60;
        let mut t = Tracked::new(T0);
        assert_eq!(plan(&scan(&w, T0, false), &old, &mut t, None, Some(RECT)).place, None);

        let off = Watcher::default();
        let mut t = Tracked::new(T0);
        assert_eq!(
            plan(&scan(&off, T0, false), &client(9), &mut t, None, Some(RECT)).place,
            None
        );
    }

    #[test]
    fn watcher_verdict_only_on_its_scans() {
        let w = Watcher {
            enabled: true,
            close_rbx_memory: true,
            ..Watcher::default()
        };
        let mut low = client(9);
        low.ram_bytes = 12 << 20;
        let mut t = Tracked::new(T0);
        let now = T0 + 60;
        assert_eq!(plan(&scan(&w, now, false), &low, &mut t, None, None).kill, None);
        assert_eq!(
            plan(&scan(&w, now, true), &low, &mut t, None, None).kill,
            Some(Reason::LowMemory { mb: 12 })
        );

        let save = Watcher {
            enabled: true,
            save_window_positions: true,
            ..Watcher::default()
        };
        let p = plan(&scan(&save, now, true), &client(9), &mut Tracked::new(T0), None, None);
        assert!(p.save_window && p.kill.is_none());
    }
}
