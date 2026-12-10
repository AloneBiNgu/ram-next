//! Group scheduler (new in RAM Next, not upstream): keeps `target` accounts of a group in game and, with a session
//! length, rotates through the group. Launches are spread out so a group run never bursts: at most one launch per
//! check, `spacing` apart, at most `per_minute` in any 60 s over all groups, and none while a 429 wait runs.
//!
//! [`next_actions`] is the whole decision; the app's loop gathers the state (accounts, running clients), carries out
//! the actions through the normal launch path and records them in its [`Book`].

use std::collections::HashMap;

use serde::Serialize;

use crate::{AppError, settings::GroupSchedule};

/// A launch counts as running this long before its client shows up in the process list.
pub const LAUNCH_GRACE_MS: u64 = 120_000;
/// After a join failed with 429 (it already waited out one `retry-after`), every scheduler launch holds this long.
pub const RATE_LIMIT_WAIT_MS: u64 = 60_000;
/// Launch times kept in [`Book::launches`] (the spacing and per-minute cap only look at the last 60 s).
const LAUNCHES_KEEP: usize = 64;
const MINUTE_MS: u64 = 60_000;

/// One account of the group as the scheduler sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub id: u64,
    /// Cookie still good (an invalid one is skipped).
    pub valid: bool,
    /// Unix ms of the last use; `None` = never used (goes first).
    pub last_use: Option<u64>,
    /// A client of the account is running (launched by anyone).
    pub running: bool,
}

/// What the app remembers of one group's run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupRun {
    pub on: bool,
    /// Sessions this scheduler started: account → launch time (unix ms).
    pub sessions: HashMap<u64, u64>,
}

impl GroupRun {
    /// Forgets sessions whose client is gone (past the launch grace).
    pub fn prune(&mut self, members: &[Member], now: u64) {
        self.sessions.retain(|id, start| {
            now.saturating_sub(*start) < LAUNCH_GRACE_MS || members.iter().any(|m| m.id == *id && m.running)
        });
    }
}

/// What the app remembers between checks: each group's run, recent launches, the 429 pause and the last launch
/// problem per group (for the panel).
#[derive(Debug, Default)]
pub struct Book {
    pub runs: HashMap<String, GroupRun>,
    /// Unix ms of recent launches, all groups, oldest first.
    pub launches: Vec<u64>,
    pub paused_until: u64,
    pub errors: HashMap<String, AppError>,
}

impl Book {
    /// A [`Action::Launch`] is being carried out: counts towards spacing and the cap, opens the account's session and
    /// clears the group's last error.
    pub fn record_launch(&mut self, group: &str, id: u64, now: u64) {
        self.launches.push(now);
        let extra = self.launches.len().saturating_sub(LAUNCHES_KEEP);
        self.launches.drain(..extra);
        self.runs.entry(group.to_owned()).or_default().sessions.insert(id, now);
        self.errors.remove(group);
    }

    /// The launch failed: the session closes (the account is a candidate again), the error shows on the group and
    /// a 429 (`rate_limited`) pauses every launch for [`RATE_LIMIT_WAIT_MS`].
    pub fn record_failure(&mut self, group: &str, id: u64, error: AppError, now: u64) {
        if error.code == "rate_limited" {
            self.paused_until = now + RATE_LIMIT_WAIT_MS;
        }
        if let Some(run) = self.runs.get_mut(group) {
            run.sessions.remove(&id);
        }
        self.errors.insert(group.to_owned(), error);
    }

    /// Starts the group: launches may begin on the next check; an old error is cleared.
    pub fn start(&mut self, group: &str) {
        self.errors.remove(group);
        self.runs.entry(group.to_owned()).or_default().on = true;
    }

    /// Stops new launches for the group and ends its sessions; returns the accounts those sessions started (for
    /// "stop and close").
    pub fn stop(&mut self, group: &str) -> Vec<u64> {
        let run = self.runs.entry(group.to_owned()).or_default();
        run.on = false;
        run.sessions.drain().map(|(id, _)| id).collect()
    }

    /// The group's schedule was removed: nothing about it is kept.
    pub fn forget(&mut self, group: &str) {
        self.runs.remove(group);
        self.errors.remove(group);
    }

    /// A [`Action::Close`] is being carried out: the account's session is over.
    pub fn record_close(&mut self, group: &str, id: u64) {
        if let Some(run) = self.runs.get_mut(group) {
            run.sessions.remove(&id);
        }
    }

    /// [`GroupRun::prune`] for one group, when it has a run.
    pub fn prune(&mut self, group: &str, members: &[Member], now: u64) {
        if let Some(run) = self.runs.get_mut(group) {
            run.prune(members, now);
        }
    }
}

pub struct Group<'a> {
    pub cfg: &'a GroupSchedule,
    pub run: &'a GroupRun,
    pub members: Vec<Member>,
}

pub struct State<'a> {
    pub groups: Vec<Group<'a>>,
    /// Unix ms of recent scheduler launches, all groups.
    pub launches: &'a [u64],
    pub spacing_ms: u64,
    pub per_minute: u32,
    /// No launch before this (a 429 wait), unix ms.
    pub paused_until: u64,
}

/// Why a group launches nothing now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    /// Not started (the plan still shows who would go next).
    Stopped,
    /// `target` accounts are in game.
    Full,
    /// Every other account is running or has an invalid cookie.
    NoCandidate,
    /// Waiting for the spacing since the last launch.
    Spacing,
    /// `per_minute` launches in the last minute.
    Cap,
    /// Roblox answered 429; waiting it out.
    RateLimited,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Action {
    Launch {
        group: String,
        id: u64,
    },
    /// The account's session is over: close its client (rotation).
    Close {
        group: String,
        id: u64,
    },
    /// Nothing to launch for the group now: why, who goes next, and until when (unix ms) when that is known.
    Wait {
        group: String,
        reason: Reason,
        next: Option<u64>,
        until: Option<u64>,
    },
}

/// The global gate on launching now, if any.
fn gate(st: &State, now: u64) -> Option<(Reason, u64)> {
    if st.paused_until > now {
        return Some((Reason::RateLimited, st.paused_until));
    }
    if let Some(last) = st.launches.iter().copied().max()
        && last + st.spacing_ms > now
    {
        return Some((Reason::Spacing, last + st.spacing_ms));
    }
    let mut recent: Vec<u64> = st
        .launches
        .iter()
        .copied()
        .filter(|t| now.saturating_sub(*t) < MINUTE_MS)
        .collect();
    if recent.len() >= st.per_minute as usize {
        recent.sort_unstable();
        let free_at = recent[recent.len() - st.per_minute.max(1) as usize] + MINUTE_MS;
        return Some((Reason::Cap, free_at));
    }
    None
}

/// What to do now: rotation closes, at most one launch over all groups, and a `Wait` for every group that launches
/// nothing. Candidates go least recently used first (never used first, then by id), skipping invalid cookies and
/// accounts already running; accounts already running count towards `target`.
pub fn next_actions(st: &State, now: u64) -> Vec<Action> {
    let gate = gate(st, now);
    let mut launched = false;
    let mut out = Vec::new();
    for g in &st.groups {
        let group = || g.cfg.group.clone();
        let started = |id: u64| g.run.sessions.get(&id).copied();
        let running = |m: &Member| m.running || started(m.id).is_some_and(|t| now.saturating_sub(t) < LAUNCH_GRACE_MS);
        let mut closing: Vec<(u64, u64)> = Vec::new();
        if g.run.on && g.cfg.session_min > 0 {
            let session = u64::from(g.cfg.session_min) * MINUTE_MS;
            closing = g
                .members
                .iter()
                .filter(|m| m.running)
                .filter_map(|m| {
                    started(m.id)
                        .filter(|t| now.saturating_sub(*t) >= session)
                        .map(|t| (t, m.id))
                })
                .collect();
            closing.sort_unstable();
            out.extend(closing.iter().map(|&(_, id)| Action::Close { group: group(), id }));
        }
        let active = g
            .members
            .iter()
            .filter(|m| running(m) && !closing.iter().any(|c| c.1 == m.id))
            .count();
        let mut candidates: Vec<&Member> = g.members.iter().filter(|m| m.valid && !running(m)).collect();
        candidates.sort_by_key(|m| (m.last_use.is_some(), m.last_use, m.id));
        let next = candidates.first().map(|m| m.id);
        let wait = |reason, until| Action::Wait {
            group: group(),
            reason,
            next,
            until,
        };
        out.push(match (next, gate) {
            _ if active >= g.cfg.target as usize => wait(Reason::Full, None),
            (None, _) => wait(Reason::NoCandidate, None),
            _ if !g.run.on => wait(Reason::Stopped, None),
            _ if launched => wait(Reason::Spacing, Some(now + st.spacing_ms)),
            (_, Some((reason, until))) => wait(reason, Some(until)),
            (Some(id), None) => {
                launched = true;
                Action::Launch { group: group(), id }
            }
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 10_000_000;

    fn cfg(target: u32, session_min: u32) -> GroupSchedule {
        GroupSchedule {
            group: "Farm".into(),
            target,
            session_min,
            place_id: 1,
            job_id: String::new(),
        }
    }

    fn m(id: u64, last_use: Option<u64>, running: bool) -> Member {
        Member {
            id,
            valid: true,
            last_use,
            running,
        }
    }

    fn on() -> GroupRun {
        GroupRun {
            on: true,
            sessions: HashMap::new(),
        }
    }

    fn state<'a>(groups: Vec<Group<'a>>, launches: &'a [u64]) -> State<'a> {
        State {
            groups,
            launches,
            spacing_ms: 15_000,
            per_minute: 3,
            paused_until: 0,
        }
    }

    fn launch(id: u64) -> Action {
        Action::Launch {
            group: "Farm".into(),
            id,
        }
    }

    fn wait(reason: Reason, next: Option<u64>, until: Option<u64>) -> Action {
        Action::Wait {
            group: "Farm".into(),
            reason,
            next,
            until,
        }
    }

    #[test]
    fn rotation_order_is_least_recently_used_first() {
        let (c, run) = (cfg(1, 0), on());
        let members = vec![
            m(3, Some(500), false),
            m(1, Some(900), false),
            m(2, None, false),
            m(4, Some(100), false),
        ];
        let st = state(
            vec![Group {
                cfg: &c,
                run: &run,
                members: members.clone(),
            }],
            &[],
        );
        assert_eq!(next_actions(&st, NOW), vec![launch(2)], "never used goes first");
        let members: Vec<Member> = members.into_iter().filter(|m| m.id != 2).collect();
        let st = state(
            vec![Group {
                cfg: &c,
                run: &run,
                members,
            }],
            &[],
        );
        assert_eq!(next_actions(&st, NOW), vec![launch(4)], "then the oldest use");
    }

    #[test]
    fn keeps_n_running_and_skips_running_and_invalid() {
        let (c, run) = (cfg(2, 0), on());
        let mut bad = m(1, None, false);
        bad.valid = false;
        let members = vec![bad, m(2, Some(1), true), m(3, Some(5), false)];
        let st = state(
            vec![Group {
                cfg: &c,
                run: &run,
                members: members.clone(),
            }],
            &[],
        );
        assert_eq!(
            next_actions(&st, NOW),
            vec![launch(3)],
            "invalid cookie and running account skipped"
        );
        let mut members = members;
        members[2].running = true;
        let st = state(
            vec![Group {
                cfg: &c,
                run: &run,
                members,
            }],
            &[],
        );
        assert_eq!(
            next_actions(&st, NOW),
            vec![wait(Reason::Full, None, None)],
            "2 of 2 in game"
        );
        // Only invalid or running accounts left while below target.
        let c3 = cfg(3, 0);
        let mut bad = m(1, None, false);
        bad.valid = false;
        let st = state(
            vec![Group {
                cfg: &c3,
                run: &run,
                members: vec![bad, m(2, None, true)],
            }],
            &[],
        );
        assert_eq!(next_actions(&st, NOW), vec![wait(Reason::NoCandidate, None, None)]);
    }

    #[test]
    fn a_fresh_launch_counts_as_running_until_its_client_shows_up() {
        let c = cfg(1, 0);
        let mut run = on();
        run.sessions.insert(1, NOW - 10_000);
        let members = vec![m(1, Some(1), false), m(2, None, false)];
        let st = state(
            vec![Group {
                cfg: &c,
                run: &run,
                members: members.clone(),
            }],
            &[],
        );
        assert_eq!(
            next_actions(&st, NOW),
            vec![wait(Reason::Full, Some(2), None)],
            "full, 2 goes next"
        );
        // Past the grace with no client: the slot is free again.
        let st = state(
            vec![Group {
                cfg: &c,
                run: &run,
                members,
            }],
            &[],
        );
        assert_eq!(
            next_actions(&st, NOW + LAUNCH_GRACE_MS)[0],
            Action::Launch {
                group: "Farm".into(),
                id: 2
            }
        );
    }

    #[test]
    fn spacing_and_per_minute_cap() {
        let (c, run) = (cfg(5, 0), on());
        let members = vec![m(1, None, false), m(2, Some(1), false)];
        let launches = [NOW - 5_000];
        let st = state(
            vec![Group {
                cfg: &c,
                run: &run,
                members: members.clone(),
            }],
            &launches,
        );
        assert_eq!(
            next_actions(&st, NOW),
            vec![wait(Reason::Spacing, Some(1), Some(NOW + 10_000))]
        );
        let launches = [NOW - 50_000, NOW - 40_000, NOW - 20_000];
        let st = state(
            vec![Group {
                cfg: &c,
                run: &run,
                members: members.clone(),
            }],
            &launches,
        );
        assert_eq!(
            next_actions(&st, NOW),
            vec![wait(Reason::Cap, Some(1), Some(NOW + 10_000))],
            "3 in the last minute"
        );
        let launches = [NOW - 61_000, NOW - 40_000, NOW - 20_000];
        let st = state(
            vec![Group {
                cfg: &c,
                run: &run,
                members,
            }],
            &launches,
        );
        assert_eq!(next_actions(&st, NOW), vec![launch(1)], "the oldest left the window");
    }

    #[test]
    fn one_launch_per_check_over_all_groups() {
        let (a, b, run) = (
            cfg(1, 0),
            GroupSchedule {
                group: "Alt".into(),
                ..cfg(1, 0)
            },
            on(),
        );
        let st = state(
            vec![
                Group {
                    cfg: &a,
                    run: &run,
                    members: vec![m(1, None, false)],
                },
                Group {
                    cfg: &b,
                    run: &run,
                    members: vec![m(2, None, false)],
                },
            ],
            &[],
        );
        let acts = next_actions(&st, NOW);
        assert_eq!(acts[0], launch(1));
        assert_eq!(
            acts[1],
            Action::Wait {
                group: "Alt".into(),
                reason: Reason::Spacing,
                next: Some(2),
                until: Some(NOW + 15_000)
            }
        );
    }

    #[test]
    fn rate_limit_pauses_every_launch() {
        let (c, run) = (cfg(1, 0), on());
        let mut st = state(
            vec![Group {
                cfg: &c,
                run: &run,
                members: vec![m(1, None, false)],
            }],
            &[],
        );
        st.paused_until = NOW + RATE_LIMIT_WAIT_MS;
        assert_eq!(
            next_actions(&st, NOW),
            vec![wait(Reason::RateLimited, Some(1), Some(NOW + RATE_LIMIT_WAIT_MS))]
        );
        assert_eq!(next_actions(&st, NOW + RATE_LIMIT_WAIT_MS), vec![launch(1)]);
    }

    #[test]
    fn rotation_closes_ended_sessions_and_starts_the_next() {
        let c = cfg(1, 30);
        let mut run = on();
        run.sessions.insert(1, NOW - 30 * MINUTE_MS);
        let members = vec![m(1, Some(NOW - 30 * MINUTE_MS), true), m(2, Some(1), false)];
        let st = state(
            vec![Group {
                cfg: &c,
                run: &run,
                members,
            }],
            &[],
        );
        assert_eq!(
            next_actions(&st, NOW),
            vec![
                Action::Close {
                    group: "Farm".into(),
                    id: 1
                },
                launch(2)
            ]
        );
        // A client someone else started has no session: never rotated out.
        let run = on();
        let members = vec![m(1, Some(1), true), m(2, Some(2), false)];
        let st = state(
            vec![Group {
                cfg: &c,
                run: &run,
                members,
            }],
            &[],
        );
        assert_eq!(next_actions(&st, NOW), vec![wait(Reason::Full, Some(2), None)]);
    }

    #[test]
    fn stopped_launches_and_closes_nothing_but_shows_the_plan() {
        let c = cfg(2, 1);
        let mut run = GroupRun::default();
        run.sessions.insert(1, NOW - 10 * MINUTE_MS);
        let members = vec![m(1, Some(1), true), m(2, None, false)];
        let st = state(
            vec![Group {
                cfg: &c,
                run: &run,
                members,
            }],
            &[],
        );
        assert_eq!(next_actions(&st, NOW), vec![wait(Reason::Stopped, Some(2), None)]);
    }

    #[test]
    fn prune_forgets_sessions_whose_client_is_gone() {
        let mut run = on();
        run.sessions.insert(1, NOW - LAUNCH_GRACE_MS);
        run.sessions.insert(2, NOW - 1_000);
        run.sessions.insert(3, NOW - LAUNCH_GRACE_MS);
        run.prune(&[m(1, None, false), m(2, None, false), m(3, None, true)], NOW);
        let mut kept: Vec<u64> = run.sessions.keys().copied().collect();
        kept.sort_unstable();
        assert_eq!(kept, vec![2, 3]);
    }

    #[test]
    fn book_records_launches_and_failures() {
        let mut b = Book::default();
        b.errors.insert("Farm".into(), AppError::new("network", "x"));
        for i in 0..70 {
            b.record_launch("Farm", 1, NOW + i);
        }
        assert_eq!(b.launches.len(), LAUNCHES_KEEP, "trimmed");
        assert_eq!(b.launches[0], NOW + 70 - LAUNCHES_KEEP as u64, "oldest dropped first");
        assert_eq!(b.runs["Farm"].sessions[&1], NOW + 69);
        assert!(b.errors.is_empty(), "a launch clears the group's error");

        b.record_failure("Farm", 1, AppError::new("network", "down"), NOW + 100);
        assert!(b.runs["Farm"].sessions.is_empty(), "the account is a candidate again");
        assert_eq!(b.errors["Farm"].code, "network");
        assert_eq!(b.paused_until, 0, "only a 429 pauses");

        b.record_launch("Farm", 2, NOW + 200);
        b.record_failure("Farm", 2, AppError::new("rate_limited", "429"), NOW + 300);
        assert_eq!(b.paused_until, NOW + 300 + RATE_LIMIT_WAIT_MS);
        // A failure for a group never started does not invent a run.
        b.record_failure("Other", 3, AppError::new("network", "x"), NOW);
        assert!(!b.runs.contains_key("Other"));
    }

    #[test]
    fn book_start_stop_close_prune_forget() {
        let mut b = Book::default();
        b.errors.insert("Farm".into(), AppError::new("network", "x"));
        b.start("Farm");
        assert!(
            b.runs["Farm"].on && b.errors.is_empty(),
            "start turns on and clears the error"
        );
        b.record_launch("Farm", 1, NOW - LAUNCH_GRACE_MS);
        b.record_launch("Farm", 2, NOW - 1_000);
        b.record_launch("Farm", 3, NOW);

        b.record_close("Farm", 3);
        assert!(!b.runs["Farm"].sessions.contains_key(&3), "closed session ends");
        b.record_close("Other", 3); // no run: nothing happens
        assert!(!b.runs.contains_key("Other"));

        b.prune("Farm", &[m(1, None, false), m(2, None, false)], NOW);
        assert_eq!(
            b.runs["Farm"].sessions.keys().copied().collect::<Vec<_>>(),
            vec![2],
            "1 is gone past the grace"
        );
        b.prune("Other", &[], NOW);
        assert!(!b.runs.contains_key("Other"), "prune never invents a run");

        b.record_launch("Farm", 4, NOW);
        let mut ended = b.stop("Farm");
        ended.sort_unstable();
        assert_eq!(ended, vec![2, 4], "stop hands back the sessions to close");
        assert!(!b.runs["Farm"].on && b.runs["Farm"].sessions.is_empty());
        assert!(b.stop("Never").is_empty());

        b.errors.insert("Farm".into(), AppError::new("network", "x"));
        b.forget("Farm");
        assert!(!b.runs.contains_key("Farm") && !b.errors.contains_key("Farm"));
    }
}
