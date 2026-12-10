//! Upstream's Account Control timers as pure decisions: when each timer fires ([`Timers`]), auto-relaunch
//! (`AutoRelaunchTimer_Tick`) and auto-close (`CloseTimer_Tick`). The app runs them on its automation loop and does
//! the joining and closing.

use super::Controlled;
use crate::{
    presence::IN_GAME,
    settings::{AccountControl, AutoCloseType},
};

/// Per-instance auto-close checks every 3 s (upstream's timer).
const AUTO_CLOSE_PER_INSTANCE_MS: u64 = 3_000;

/// When upstream's three timers fire next (unix ms).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Timers {
    next_relaunch: u64,
    next_minimize: u64,
    next_close: u64,
}

/// The timers that fired on one [`Timers::due`] call.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Due {
    pub relaunch: bool,
    pub minimize: bool,
    pub close: bool,
}

impl Timers {
    /// Which timers fire at `now`; each one that fires waits its interval again. Relaunch runs every
    /// `launcher_delay` s while Nexus is `listening`; minimize every `auto_minimize_interval` s when on; close every
    /// 3 s per instance or every `auto_close_interval` min globally, and while it is off the next close stays a full
    /// interval away, so a global close never fires the moment it is switched on (upstream's timer).
    pub fn due(&mut self, cfg: &AccountControl, listening: bool, now: u64) -> Due {
        let fire = |next: &mut u64, every_ms: u64, on: bool| {
            let d = on && now >= *next;
            if d {
                *next = now + every_ms;
            }
            d
        };
        let close_every = match cfg.auto_close_type {
            AutoCloseType::PerInstance => AUTO_CLOSE_PER_INSTANCE_MS,
            AutoCloseType::Global => u64::from(cfg.auto_close_interval.max(1)) * 60_000,
        };
        if !cfg.auto_close {
            self.next_close = now + close_every;
        }
        Due {
            relaunch: fire(
                &mut self.next_relaunch,
                u64::from(cfg.launcher_delay.max(1)) * 1000,
                listening,
            ),
            minimize: fire(
                &mut self.next_minimize,
                u64::from(cfg.auto_minimize_interval.max(1)) * 1000,
                cfg.auto_minimize,
            ),
            close: fire(&mut self.next_close, close_every, cfg.auto_close),
        }
    }
}

/// One controlled account as the relaunch check sees it.
pub struct Check<'a> {
    pub entry: &'a Controlled,
    /// Unix ms of the last ping (or the last relaunch).
    pub last_ping: u64,
    /// Roblox presence type, when read (`use_presence`).
    pub presence: Option<u8>,
    /// The machine reaches the internet (only looked at with `internet_check`).
    pub online: bool,
}

/// Whether `c` should be relaunched at `now` (unix ms), as upstream decided:
/// - only with auto-relaunch on, and never while `internet_check` is on and the machine is offline;
/// - with `use_presence`, when Roblox presence is known and not "in game" (an unknown presence never relaunches);
/// - otherwise when the last ping (or the last relaunch) is more than the entry's `relaunch_delay` seconds old.
pub fn due_for_relaunch(c: &Check, now: u64, cfg: &AccountControl) -> bool {
    if !c.entry.auto_relaunch || (cfg.internet_check && !c.online) {
        return false;
    }
    if cfg.use_presence {
        return c.presence.is_some_and(|p| p != IN_GAME);
    }
    now.saturating_sub(c.last_ping) as f64 > c.entry.relaunch_delay * 1000.0
}

/// One running client of a controlled account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Running {
    pub pid: u32,
    /// Unix seconds.
    pub started_at: u64,
    pub has_window: bool,
}

/// The clients one auto-close check closes (upstream): all of them when more than `max_instances` have a window;
/// otherwise, per instance, those running longer than `auto_close_interval` minutes, or, global, all of them (the
/// global check itself runs only every `auto_close_interval` minutes).
pub fn auto_close(clients: &[Running], cfg: &AccountControl, now_s: u64) -> Vec<u32> {
    let windows = clients.iter().filter(|c| c.has_window).count();
    let all = || clients.iter().map(|c| c.pid).collect();
    if windows > cfg.max_instances as usize {
        return all();
    }
    match cfg.auto_close_type {
        AutoCloseType::Global => all(),
        AutoCloseType::PerInstance => clients
            .iter()
            .filter(|c| now_s.saturating_sub(c.started_at) > u64::from(cfg.auto_close_interval) * 60)
            .map(|c| c.pid)
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn due_for_relaunch(
        entry: &Controlled,
        last_ping: u64,
        presence: Option<u8>,
        now: u64,
        cfg: &AccountControl,
        online: bool,
    ) -> bool {
        let c = Check {
            entry,
            last_ping,
            presence,
            online,
        };
        super::due_for_relaunch(&c, now, cfg)
    }

    fn entry(delay: f64) -> Controlled {
        Controlled {
            username: "a".into(),
            user_id: 1,
            auto_execute: String::new(),
            place_id: 1,
            job_id: String::new(),
            relaunch_delay: delay,
            auto_relaunch: true,
            is_checked: false,
        }
    }

    #[test]
    fn ping_age_boundaries() {
        let cfg = AccountControl::default();
        let e = entry(30.0);
        let now = 1_000_000;
        assert!(
            !due_for_relaunch(&e, now - 30_000, None, now, &cfg, true),
            "exactly the delay is not over it"
        );
        assert!(due_for_relaunch(&e, now - 30_001, None, now, &cfg, true));
        assert!(!due_for_relaunch(&e, now - 1_000, None, now, &cfg, true));
        assert!(
            !due_for_relaunch(&e, now + 5_000, None, now, &cfg, true),
            "a ping from the future is fresh"
        );
        let off = Controlled {
            auto_relaunch: false,
            ..e.clone()
        };
        assert!(!due_for_relaunch(&off, 0, None, now, &cfg, true), "auto-relaunch off");
        // Fractional delays (SetRelaunch sends any number).
        let half = entry(0.5);
        assert!(due_for_relaunch(&half, now - 501, None, now, &cfg, true));
        assert!(!due_for_relaunch(&half, now - 500, None, now, &cfg, true));
    }

    #[test]
    fn presence_replaces_the_ping_check() {
        let cfg = AccountControl {
            use_presence: true,
            ..AccountControl::default()
        };
        let e = entry(30.0);
        let now = 1_000_000;
        assert!(
            !due_for_relaunch(&e, 0, Some(IN_GAME), now, &cfg, true),
            "in game, old ping ignored"
        );
        assert!(
            due_for_relaunch(&e, now, Some(1), now, &cfg, true),
            "online but not in game, fresh ping ignored"
        );
        assert!(due_for_relaunch(&e, now, Some(0), now, &cfg, true), "offline");
        assert!(
            !due_for_relaunch(&e, 0, None, now, &cfg, true),
            "unknown presence never relaunches"
        );
    }

    #[test]
    fn internet_check_holds_relaunches_while_offline() {
        let e = entry(30.0);
        let cfg = AccountControl {
            internet_check: true,
            ..AccountControl::default()
        };
        assert!(!due_for_relaunch(&e, 0, None, 1_000_000, &cfg, false));
        assert!(due_for_relaunch(&e, 0, None, 1_000_000, &cfg, true));
        let unchecked = AccountControl::default();
        assert!(
            due_for_relaunch(&e, 0, None, 1_000_000, &unchecked, false),
            "offline ignored without the check"
        );
    }

    #[test]
    fn auto_close_rules() {
        let c = |pid, started_at, has_window| Running {
            pid,
            started_at,
            has_window,
        };
        let now = 100_000;
        let clients = [
            c(1, now - 31 * 60, true),
            c(2, now - 29 * 60, true),
            c(3, now - 40 * 60, false),
        ];
        let mut cfg = AccountControl::default();
        assert_eq!(
            auto_close(&clients, &cfg, now),
            vec![1, 3],
            "per instance: older than 30 min"
        );
        cfg.max_instances = 1;
        assert_eq!(auto_close(&clients, &cfg, now), vec![1, 2, 3], "2 windows > 1: all");
        cfg.max_instances = 10;
        cfg.auto_close_type = AutoCloseType::Global;
        assert_eq!(auto_close(&clients, &cfg, now), vec![1, 2, 3]);
        assert!(auto_close(&[], &cfg, now).is_empty());
    }

    #[test]
    fn timers_fire_on_their_intervals() {
        let mut cfg = AccountControl::default(); // launcher_delay 9 s, everything automatic off
        let mut t = Timers::default();
        let now = 1_000_000;
        assert_eq!(
            t.due(&cfg, false, now),
            Due::default(),
            "relaunch only while Nexus listens"
        );
        assert!(t.due(&cfg, true, now).relaunch);
        assert!(!t.due(&cfg, true, now + 8_999).relaunch);
        assert!(t.due(&cfg, true, now + 9_000).relaunch);

        cfg.auto_minimize = true;
        cfg.auto_minimize_interval = 15;
        assert!(t.due(&cfg, false, now).minimize);
        assert!(!t.due(&cfg, false, now + 14_999).minimize);
        assert!(t.due(&cfg, false, now + 15_000).minimize);

        // Per instance: every 3 s; while off, the next close stays 3 s away.
        let mut t = Timers::default();
        cfg.auto_close = false;
        assert!(!t.due(&cfg, false, now).close);
        cfg.auto_close = true;
        assert!(
            !t.due(&cfg, false, now + 2_999).close,
            "was off until now: next close is 3 s away"
        );
        assert!(t.due(&cfg, false, now + 3_000).close);
        assert!(!t.due(&cfg, false, now + 5_999).close);
        assert!(t.due(&cfg, false, now + 6_000).close);

        // Global: never right after switching on; a full interval first.
        let mut t = Timers::default();
        cfg.auto_close = false;
        cfg.auto_close_type = AutoCloseType::Global;
        cfg.auto_close_interval = 30;
        assert!(!t.due(&cfg, false, now).close);
        cfg.auto_close = true;
        assert!(
            !t.due(&cfg, false, now + 1_000).close,
            "switched on: waits the interval"
        );
        assert!(!t.due(&cfg, false, now + 30 * 60_000 - 1).close);
        assert!(t.due(&cfg, false, now + 30 * 60_000).close);
    }
}
