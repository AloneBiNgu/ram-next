//! Automation page (`ram_core::nexus`): the Nexus server (Account Control), auto-relaunch, auto-minimize and
//! auto-close of controlled accounts' clients, and the group scheduler.
//!
//! One loop task runs every second and does work only when something is on: auto-relaunch while Nexus listens,
//! auto-minimize / auto-close when enabled, the scheduler while a group runs. Launches go through the normal join
//! queue (`launch::join_wait`). Events: `nexus://clients`, `nexus://log`, `nexus://elements`, `nexus://status`,
//! `scheduler://status`. Logs carry account ids, never cookies or script text.

use std::{
    collections::{HashMap, HashSet},
    net::{TcpStream, ToSocketAddrs},
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};

use ram_core::{
    AppError, AppResult,
    account::Account,
    launch::vip::JoinInput,
    nexus::{
        self, Element, ServerCmd, now_ms,
        relaunch::{self, Check, Running, Timers},
        scheduler::{self, Action, Book, GroupRun, Member},
        server::{Change, ClientRow, Hub, LogLine, Server},
    },
    paths,
    procs::{
        self,
        control::{self, Control, WindowCmd},
        scan::{ClientInfo, ClientState},
    },
    settings::{AccountControl, GroupSchedule},
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

use super::{
    accounts::{AccountsState, blocking},
    launch, lock,
    procs::ProcsState,
    roblox::RobloxState,
};
use crate::state::AppState;

const CLIENTS: &str = "nexus://clients";
const LOG: &str = "nexus://log";
const ELEMENTS: &str = "nexus://elements";
const STATUS: &str = "nexus://status";
const SCHEDULER: &str = "scheduler://status";
const TICK: Duration = Duration::from_secs(1);
/// Test and smoke runs only: launches are logged and counted, nothing is started.
const FAKE_LAUNCH_ENV: &str = "RAM_NEXT_FAKE_LAUNCH";

pub struct AutomationState {
    hub: OnceLock<Arc<Hub>>,
    /// The listener with the port and interface it was started for.
    server: Mutex<Option<(Server, u16, bool)>>,
    error: Mutex<Option<AppError>>,
    sched: Mutex<Book>,
    timers: Mutex<Timers>,
    fake_launch: bool,
}

impl AutomationState {
    pub fn new() -> Self {
        let fake_launch = std::env::var_os(FAKE_LAUNCH_ENV).is_some();
        if fake_launch {
            eprintln!("automation: test override, launches are not started");
        }
        Self {
            hub: OnceLock::new(),
            server: Mutex::default(),
            error: Mutex::default(),
            sched: Mutex::default(),
            timers: Mutex::default(),
            fake_launch,
        }
    }

    fn hub(&self) -> &Arc<Hub> {
        self.hub.get().expect("automation::init runs in setup")
    }
}

/// Every account; empty while the store is locked.
fn accounts(app: &AppHandle) -> Vec<Account> {
    app.state::<AccountsState>().list().unwrap_or_default()
}

/// Loads the list, starts Nexus when `start_on_launch` is on, and the automation loop. Called once from setup.
pub fn init(app: &AppHandle) {
    let file = paths::account_control_path();
    let list = nexus::load(&file).unwrap_or_else(|e| {
        eprintln!("nexus: list unreadable ({}); starting empty", e.code);
        Vec::new()
    });
    // A locked store keeps the saved ids as they are; an open one drops accounts that were removed.
    let all = accounts(app);
    let list = if all.is_empty() { list } else { nexus::link(list, &all) };
    let a = app.clone();
    let hub = Arc::new(Hub::new(
        list,
        Some(file),
        Box::new(move |c| {
            let st = a.state::<AutomationState>();
            let hub = st.hub();
            let _ = match c {
                Change::Clients => a.emit(CLIENTS, hub.rows()),
                Change::Elements => a.emit(ELEMENTS, hub.elements()),
                Change::Log(line) => a.emit(LOG, line),
            };
        }),
    ));
    let st = app.state::<AutomationState>();
    let _ = st.hub.set(hub);
    let ac = app.state::<AppState>().settings().account_control.clone();
    if ac.start_on_launch {
        set_running(app, true);
    } else {
        apply(app);
    }
    let a = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            step(&a).await;
            tokio::time::sleep(TICK).await;
        }
    });
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct NexusStatus {
    /// `127.0.0.1:5242` (or `0.0.0.0:…`) while listening.
    listening: Option<String>,
    error: Option<AppError>,
    online: usize,
}

fn status(app: &AppHandle) -> NexusStatus {
    let st = app.state::<AutomationState>();
    NexusStatus {
        listening: lock(&st.server).as_ref().map(|(s, ..)| s.addr().to_string()),
        error: lock(&st.error).clone(),
        online: st.hub().rows().iter().filter(|r| r.online).count(),
    }
}

fn emit_status(app: &AppHandle) -> NexusStatus {
    let s = status(app);
    let _ = app.emit(STATUS, s.clone());
    s
}

/// Starts or stops the listener. Starting uses the current `[account_control]` port and interface.
fn set_running(app: &AppHandle, on: bool) {
    let st = app.state::<AutomationState>();
    {
        let mut slot = lock(&st.server);
        if let Some((s, ..)) = slot.take() {
            s.stop();
            eprintln!("nexus: stopped");
        }
        *lock(&st.error) = None;
        if on {
            let ac = app.state::<AppState>().settings().account_control.clone();
            match Server::start(ac.nexus_port, ac.allow_external_connections, st.hub().clone()) {
                Ok(s) => {
                    eprintln!("nexus: listening on {}", s.addr());
                    *slot = Some((s, ac.nexus_port, ac.allow_external_connections));
                }
                Err(e) => {
                    eprintln!("nexus: not started ({})", e.code);
                    *lock(&st.error) = Some(e);
                }
            }
        }
    }
    apply(app);
}

/// Follows `[account_control]` changes: a running listener moves to the new port/interface, and the output log
/// folder follows `save_output`.
pub fn apply(app: &AppHandle) {
    let st = app.state::<AutomationState>();
    let ac = app.state::<AppState>().settings().account_control.clone();
    st.hub().set_log_dir(ac.save_output.then(paths::nexus_logs_dir));
    let moved = lock(&st.server)
        .as_ref()
        .is_some_and(|(_, port, ext)| (*port, *ext) != (ac.nexus_port, ac.allow_external_connections));
    if moved {
        set_running(app, true);
        return;
    }
    emit_status(app);
}

#[tauri::command]
pub fn nexus_status(app: AppHandle) -> AppResult<NexusStatus> {
    Ok(status(&app))
}

#[tauri::command]
pub async fn nexus_start(app: AppHandle) -> AppResult<NexusStatus> {
    let a = app.clone();
    blocking(move || {
        set_running(&a, true);
        Ok(())
    })
    .await?;
    Ok(status(&app))
}

#[tauri::command]
pub async fn nexus_stop(app: AppHandle) -> AppResult<NexusStatus> {
    let a = app.clone();
    blocking(move || {
        set_running(&a, false);
        Ok(())
    })
    .await?;
    Ok(status(&app))
}

#[tauri::command]
pub fn nexus_accounts(state: State<'_, AutomationState>) -> AppResult<Vec<ClientRow>> {
    Ok(state.hub().rows())
}

/// Puts accounts under Account Control (already controlled ones are skipped). Returns how many were added.
#[tauri::command]
pub async fn nexus_add(app: AppHandle, ids: Vec<u64>) -> AppResult<usize> {
    let picked: Vec<Account> = accounts(&app)
        .into_iter()
        .filter(|a| ids.contains(&a.user_id))
        .collect();
    blocking(move || Ok(app.state::<AutomationState>().hub().add(&picked))).await
}

#[tauri::command]
pub async fn nexus_remove(app: AppHandle, ids: Vec<u64>) -> AppResult<()> {
    blocking(move || {
        app.state::<AutomationState>().hub().remove(&ids);
        Ok(())
    })
    .await
}

/// Fields to change on every account of `ids`; `None` keeps the value.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct NexusPatch {
    auto_execute: Option<String>,
    place_id: Option<u64>,
    job_id: Option<String>,
    relaunch_delay: Option<f64>,
    auto_relaunch: Option<bool>,
    is_checked: Option<bool>,
}

#[tauri::command]
pub async fn nexus_edit(app: AppHandle, ids: Vec<u64>, patch: NexusPatch) -> AppResult<()> {
    if patch.relaunch_delay.is_some_and(|d| !d.is_finite() || d < 0.0) {
        return Err(AppError::new(
            "relaunch_delay_invalid",
            "the relaunch delay must be 0 or more seconds",
        ));
    }
    blocking(move || {
        app.state::<AutomationState>().hub().edit(&ids, |c| {
            if let Some(v) = &patch.auto_execute {
                v.clone_into(&mut c.auto_execute);
            }
            if let Some(v) = patch.place_id {
                c.place_id = v;
            }
            if let Some(v) = &patch.job_id {
                v.trim().clone_into(&mut c.job_id);
            }
            if let Some(v) = patch.relaunch_delay {
                c.relaunch_delay = v;
            }
            if let Some(v) = patch.auto_relaunch {
                c.auto_relaunch = v;
            }
            if let Some(v) = patch.is_checked {
                c.is_checked = v;
            }
        });
        Ok(())
    })
    .await
}

/// A command from the page, as typed objects (never a pre-built string, so a place id stays a number).
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Command {
    Execute { lua: String },
    Teleport { place: u64, job: Option<String> },
    Rejoin,
    Mute,
    Unmute,
    Performance { fps: Option<u32> },
    Raw { text: String },
}

/// Sends to `ids` (or the ticked accounts); returns how many connected clients got it.
#[tauri::command]
pub fn nexus_send(state: State<'_, AutomationState>, ids: Option<Vec<u64>>, command: Command) -> AppResult<usize> {
    let cmd = match command {
        Command::Execute { lua } => ServerCmd::Execute(lua),
        Command::Teleport { place, job } => ServerCmd::Teleport {
            place,
            job: job.map(|j| j.trim().to_owned()).filter(|j| !j.is_empty()),
        },
        Command::Rejoin => ServerCmd::Rejoin,
        Command::Mute => ServerCmd::Mute,
        Command::Unmute => ServerCmd::Unmute,
        Command::Performance { fps } => ServerCmd::Performance(fps),
        Command::Raw { text } => ServerCmd::Raw(text),
    };
    Ok(state.hub().send(ids.as_deref(), &cmd))
}

#[tauri::command]
pub fn nexus_logs(state: State<'_, AutomationState>, id: u64) -> AppResult<Vec<LogLine>> {
    Ok(state.hub().logs(id))
}

#[tauri::command]
pub fn nexus_clear_logs(state: State<'_, AutomationState>, id: u64) -> AppResult<()> {
    state.hub().clear_logs(id);
    Ok(())
}

#[tauri::command]
pub fn nexus_elements(state: State<'_, AutomationState>) -> AppResult<Vec<Element>> {
    Ok(state.hub().elements())
}

/// A script button pressed: `ButtonClicked:<name>` to the ticked accounts. Returns how many got it.
#[tauri::command]
pub fn nexus_click(state: State<'_, AutomationState>, name: String) -> AppResult<usize> {
    Ok(state.hub().click(&name))
}

/// A script text box or numeric edited (what `GetText` returns).
#[tauri::command]
pub fn nexus_set_text(state: State<'_, AutomationState>, name: String, text: String) -> AppResult<()> {
    state.hub().set_text(&name, &text);
    Ok(())
}

#[tauri::command]
pub fn nexus_clear_elements(state: State<'_, AutomationState>) -> AppResult<()> {
    state.hub().clear_elements();
    Ok(())
}

/// Picks upstream's `AccountControlData.json` and merges it in (entries of known accounts; imported settings win).
/// `None` = cancelled.
#[tauri::command]
pub async fn nexus_import(app: AppHandle) -> AppResult<Option<usize>> {
    let Some(picked) = app
        .dialog()
        .file()
        .add_filter("AccountControlData.json", &["json"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|e| AppError::new("dialog", e.to_string()))?;
    let all = accounts(&app);
    blocking(move || {
        let incoming = nexus::import(&std::fs::read_to_string(&path)?, &all)?;
        Ok(Some(app.state::<AutomationState>().hub().merge(incoming)))
    })
    .await
}

/// One group's plan for the panel.
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct GroupStatus {
    group: String,
    on: bool,
    /// Accounts of the group running now (or just launched).
    active: usize,
    /// Accounts in the group.
    size: usize,
    actions: Vec<Action>,
    error: Option<AppError>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SchedulerStatus {
    at: u64,
    paused_until: u64,
    groups: Vec<GroupStatus>,
    /// Launches only logged (test runs).
    fake_launch: bool,
}

/// Running clients mapped to accounts, from the processes loop's shared (at most once a second) scan.
fn running_clients(app: &AppHandle) -> Vec<ClientInfo> {
    app.state::<ProcsState>().clients(app).unwrap_or_else(|e| {
        eprintln!("automation: cannot read processes ({})", e.code);
        Vec::new()
    })
}

fn group_members(all: &[Account], group: &str, running: &HashSet<u64>) -> Vec<Member> {
    all.iter()
        .filter(|a| a.group == group)
        .map(|a| Member {
            id: a.user_id,
            valid: a.valid,
            last_use: a.last_use.and_then(|t| u64::try_from(t.timestamp_millis()).ok()),
            running: running.contains(&a.user_id),
        })
        .collect()
}

/// The scheduler's decision now, with the per-group status; `running` = account ids with a client.
fn plan(app: &AppHandle, running: &HashSet<u64>) -> (Vec<Action>, SchedulerStatus) {
    let (cfg, join_delay) = {
        let s = app.state::<AppState>();
        let s = s.settings();
        (s.scheduler.clone(), s.launch.join_delay_s)
    };
    let all = accounts(app);
    let now = now_ms();
    let st = app.state::<AutomationState>();
    let mut sched = lock(&st.sched);
    let members: Vec<Vec<Member>> = cfg
        .groups
        .iter()
        .map(|g| group_members(&all, &g.group, running))
        .collect();
    for (g, m) in cfg.groups.iter().zip(&members) {
        sched.prune(&g.group, m, now);
    }
    let off = GroupRun::default();
    let state = scheduler::State {
        groups: cfg
            .groups
            .iter()
            .zip(&members)
            .map(|(g, m)| scheduler::Group {
                cfg: g,
                run: sched.runs.get(&g.group).unwrap_or(&off),
                members: m.clone(),
            })
            .collect(),
        launches: &sched.launches,
        // Never closer than the join delay between accounts.
        spacing_ms: u64::from(cfg.spacing_s.max(join_delay)) * 1000,
        per_minute: cfg.per_minute.max(1),
        paused_until: sched.paused_until,
    };
    let actions = scheduler::next_actions(&state, now);
    let groups = cfg
        .groups
        .iter()
        .zip(&members)
        .map(|(g, m)| {
            let run = sched.runs.get(&g.group);
            GroupStatus {
                group: g.group.clone(),
                on: run.is_some_and(|r| r.on),
                active: m
                    .iter()
                    .filter(|x| x.running || run.is_some_and(|r| r.sessions.contains_key(&x.id)))
                    .count(),
                size: m.len(),
                actions: actions.iter().filter(|a| group_of(a) == g.group).cloned().collect(),
                error: sched.errors.get(&g.group).cloned(),
            }
        })
        .collect();
    let status = SchedulerStatus {
        at: now,
        paused_until: sched.paused_until,
        groups,
        fake_launch: st.fake_launch,
    };
    (actions, status)
}

fn group_of(a: &Action) -> &str {
    match a {
        Action::Launch { group, .. } | Action::Close { group, .. } | Action::Wait { group, .. } => group,
    }
}

/// Joins one account through the normal queue (or only logs it in a test run).
async fn launch_one(app: &AppHandle, id: u64, place: u64, job: &str) -> AppResult<()> {
    if app.state::<AutomationState>().fake_launch {
        eprintln!("automation: fake launch of account {id}");
        return app.state::<AccountsState>().edit(app, |s| {
            if let Some(a) = s.get_mut(id) {
                a.last_use = Some(chrono::Utc::now());
            }
            Ok(())
        });
    }
    // No place set: the account's own saved PlaceId/JobId (an empty target means that to the join queue).
    let target = if place == 0 {
        JoinInput::default()
    } else {
        JoinInput {
            place: place.to_string(),
            job: job.to_owned(),
            ..JoinInput::default()
        }
    };
    launch::join_wait(app, vec![id], target).await
}

/// Closes the clients of `id` (rotation), matched by its BrowserTrackerID.
async fn close_account(app: &AppHandle, id: u64) {
    let btid = accounts(app)
        .into_iter()
        .find(|a| a.user_id == id)
        .and_then(|a| a.browser_tracker_id);
    let Some(btid) = btid else { return };
    let exe = app.state::<ProcsState>().exe().to_owned();
    if let Err(e) = blocking(move || procs::close(&exe, &btid)).await {
        eprintln!("scheduler: account {id} not closed ({})", e.code);
    }
}

async fn run_scheduler(app: &AppHandle, running: &HashSet<u64>) {
    let (actions, status) = plan(app, running);
    let _ = app.emit(SCHEDULER, &status);
    let groups = app.state::<AppState>().settings().scheduler.groups.clone();
    for a in actions {
        match a {
            Action::Close { group, id } => {
                eprintln!("scheduler: {group}: session of account {id} is over");
                lock(&app.state::<AutomationState>().sched).record_close(&group, id);
                close_account(app, id).await;
            }
            Action::Launch { group, id } => {
                lock(&app.state::<AutomationState>().sched).record_launch(&group, id, now_ms());
                let Some(g) = groups.iter().find(|g| g.group == group).cloned() else {
                    continue;
                };
                eprintln!("scheduler: {group}: launching account {id}");
                let a = app.clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(e) = launch_one(&a, id, g.place_id, &g.job_id).await {
                        eprintln!("scheduler: {group}: account {id} not launched ({})", e.code);
                        lock(&a.state::<AutomationState>().sched).record_failure(&group, id, e, now_ms());
                    }
                });
            }
            Action::Wait { .. } => {}
        }
    }
}

/// Reachable internet (upstream `IsConnectedToInternet`): a TCP connect to Roblox within 3 s.
fn internet_up() -> bool {
    ("roblox.com", 443)
        .to_socket_addrs()
        .ok()
        .and_then(|mut a| a.next())
        .is_some_and(|a| TcpStream::connect_timeout(&a, Duration::from_secs(3)).is_ok())
}

/// Auto-relaunch: at most one account per check (upstream), only while Nexus listens.
async fn relaunch_check(app: &AppHandle, ac: &AccountControl) {
    let st = app.state::<AutomationState>();
    let list: Vec<_> = st.hub().list().into_iter().filter(|(c, _)| c.auto_relaunch).collect();
    if list.is_empty() {
        return;
    }
    let online = if ac.internet_check {
        blocking(|| Ok(internet_up())).await.unwrap_or(false)
    } else {
        true
    };
    let mut presence: HashMap<u64, u8> = HashMap::new();
    if ac.use_presence {
        let ids: Vec<u64> = list.iter().map(|(c, _)| c.user_id).collect();
        let cookie = accounts(app)
            .into_iter()
            .find(|a| a.valid && ids.contains(&a.user_id))
            .map(|a| a.cookie);
        let client = app.state::<RobloxState>().0.clone();
        match client.presences(cookie.as_ref().map(|c| c.expose()), &ids).await {
            Ok(p) => presence.extend(p.into_iter().map(|p| (p.user_id, p.user_presence_type))),
            Err(e) => eprintln!("nexus: presence not read ({})", AppError::from(e).code),
        }
    }
    let now = now_ms();
    let Some((c, _)) = list.into_iter().find(|(entry, last_ping)| {
        let check = Check {
            entry,
            last_ping: *last_ping,
            presence: presence.get(&entry.user_id).copied(),
            online,
        };
        relaunch::due_for_relaunch(&check, now, ac)
    }) else {
        return;
    };
    eprintln!("nexus: relaunching account {}", c.user_id);
    st.hub().relaunched(c.user_id, now, ac.relaunch_delay);
    if let Err(e) = launch_one(app, c.user_id, c.place_id, &c.job_id).await {
        eprintln!("nexus: relaunch of account {} failed ({})", c.user_id, e.code);
    }
}

/// Clients of controlled accounts.
fn controlled_clients(app: &AppHandle, clients: &[ClientInfo]) -> Vec<ClientInfo> {
    let ids: HashSet<u64> = app
        .state::<AutomationState>()
        .hub()
        .list()
        .into_iter()
        .map(|(c, _)| c.user_id)
        .collect();
    clients
        .iter()
        .filter(|c| c.account_id.is_some_and(|id| ids.contains(&id)))
        .cloned()
        .collect()
}

async fn control_all(app: &AppHandle, pids: Vec<u32>, c: Control, what: &str) {
    if pids.is_empty() {
        return;
    }
    let exe = app.state::<ProcsState>().exe().to_owned();
    eprintln!("nexus: {what} {} client(s)", pids.len());
    let _ = blocking(move || {
        for pid in pids {
            if let Err(e) = control::apply(pid, &exe, c) {
                eprintln!("nexus: pid {pid}: {}", e.code);
            }
        }
        Ok(())
    })
    .await;
}

/// One pass of the loop.
async fn step(app: &AppHandle) {
    let (ac, scheduling) = {
        let s = app.state::<AppState>();
        let s = s.settings();
        (s.account_control.clone(), !s.scheduler.groups.is_empty())
    };
    let st = app.state::<AutomationState>();
    let listening = lock(&st.server).is_some();
    let any_on = lock(&st.sched).runs.values().any(|r| r.on);
    let now = now_ms();
    let due = lock(&st.timers).due(&ac, listening, now);
    if due.relaunch {
        relaunch_check(app, &ac).await;
    }
    if !(due.minimize || due.close || (scheduling && any_on)) {
        return;
    }
    let a = app.clone();
    let clients = blocking(move || Ok(running_clients(&a))).await.unwrap_or_default();
    if due.minimize {
        let pids = controlled_clients(app, &clients)
            .iter()
            .filter(|c| c.hwnd != 0 && c.state == ClientState::Running)
            .map(|c| c.pid)
            .collect();
        control_all(
            app,
            pids,
            Control::Window {
                cmd: WindowCmd::Minimize,
            },
            "minimizing",
        )
        .await;
    }
    if due.close {
        let running: Vec<Running> = controlled_clients(app, &clients)
            .iter()
            .map(|c| Running {
                pid: c.pid,
                started_at: c.started_at,
                has_window: c.hwnd != 0,
            })
            .collect();
        let pids = relaunch::auto_close(&running, &ac, now / 1000);
        control_all(app, pids, Control::Close, "auto-closing").await;
    }
    if scheduling && any_on {
        let running: HashSet<u64> = clients.iter().filter_map(|c| c.account_id).collect();
        run_scheduler(app, &running).await;
    }
}

/// The plan of every configured group (running or not).
#[tauri::command]
pub async fn scheduler_status(app: AppHandle) -> AppResult<SchedulerStatus> {
    blocking(move || {
        let running: HashSet<u64> = running_clients(&app).iter().filter_map(|c| c.account_id).collect();
        Ok(plan(&app, &running).1)
    })
    .await
}

async fn status_now(app: AppHandle) -> AppResult<SchedulerStatus> {
    let s = scheduler_status(app.clone()).await?;
    let _ = app.emit(SCHEDULER, &s);
    Ok(s)
}

/// Adds or changes a group's schedule (one per group).
#[tauri::command]
pub async fn scheduler_save(app: AppHandle, schedule: GroupSchedule) -> AppResult<SchedulerStatus> {
    if schedule.group.trim().is_empty() {
        return Err(AppError::new("scheduler_group_missing", "pick a group"));
    }
    app.state::<AppState>().update(&app, |s| {
        let groups = &mut s.scheduler.groups;
        match groups.iter_mut().find(|g| g.group == schedule.group) {
            Some(g) => *g = schedule,
            None => groups.push(schedule),
        }
    })?;
    status_now(app).await
}

#[tauri::command]
pub async fn scheduler_remove(app: AppHandle, group: String) -> AppResult<SchedulerStatus> {
    lock(&app.state::<AutomationState>().sched).forget(&group);
    app.state::<AppState>()
        .update(&app, |s| s.scheduler.groups.retain(|g| g.group != group))?;
    status_now(app).await
}

#[tauri::command]
pub async fn scheduler_start(app: AppHandle, group: String) -> AppResult<SchedulerStatus> {
    if !app
        .state::<AppState>()
        .settings()
        .scheduler
        .groups
        .iter()
        .any(|g| g.group == group)
    {
        return Err(AppError::new(
            "scheduler_group_missing",
            "save the group's schedule first",
        ));
    }
    lock(&app.state::<AutomationState>().sched).start(&group);
    status_now(app).await
}

/// Stops new launches for the group; with `close`, also closes the clients its sessions started.
#[tauri::command]
pub async fn scheduler_stop(app: AppHandle, group: String, close: bool) -> AppResult<SchedulerStatus> {
    let ended = lock(&app.state::<AutomationState>().sched).stop(&group);
    if close {
        for id in ended {
            close_account(&app, id).await;
        }
    }
    status_now(app).await
}
