//! Processes page and its background work: the live client list (`procs://tick`), controls by pid, per-account
//! rules, window position memory, upstream's watcher, and the presence timer (`presence://tick`).
//!
//! One loop thread scans only when something needs it: the Processes page is open (ticks every
//! `[processes] tick_ms`), the watcher is on (every `[watcher] scan_interval` s), an account has rules or window
//! positions are remembered (every 3 s, no ticks sent), or the window is open (every 5 s, only the status bar's
//! `procs://summary`). Closed to tray with none of these, it does no process work at all.
//! Logs carry account ids and pids, never cookies.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::PathBuf,
    sync::{
        Mutex, MutexGuard, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread::Thread,
    time::{Duration, Instant},
};

use chrono::Utc;
use ram_core::{
    AppError, AppResult,
    presence::Presence,
    procs::{
        self, PLAYER_EXE,
        control::{self, Control},
        plan::{self, Scan, Tracked},
        rules::Rules,
        scan::{ClientInfo, Scanner},
        watcher::{self, LogTail, Reason},
        window::{self, Rect},
    },
    settings::Watcher,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use super::{
    accounts::{AccountsState, blocking},
    roblox::RobloxState,
};
use crate::{shell::MAIN, state::AppState};

const TICK: &str = "procs://tick";
/// A watcher action (`WatcherEntry`), for the watcher panel.
const WATCHER_EVENT: &str = "watcher://action";
const PRESENCE: &str = "presence://tick";
/// Client count and their RAM for the status bar, after every scan.
const SUMMARY: &str = "procs://summary";
/// Test and smoke runs only: the exe name treated as the Roblox player (default `RobloxPlayerBeta.exe`), so the
/// page can be pointed at a dummy process the tester started.
const EXE_ENV: &str = "RAM_NEXT_PLAYER_EXE";
/// Scan period when only rules or window positions need it.
const RULES_SCAN: Duration = Duration::from_secs(3);
/// Window open with nothing else to do: status-bar scan period. Closed to tray: how often the flags are looked at.
const IDLE_CHECK: Duration = Duration::from_secs(5);
const RECENT_MAX: usize = 50;
const PRESENCE_MIN_S: u32 = 15;
/// How long after a client starts the loop keeps looking for its log.
const LOG_SEARCH_S: u64 = 120;
/// A scan this fresh is reused (automation and the loop never read the process table twice a second).
const SCAN_REUSE: Duration = Duration::from_millis(900);

fn now() -> u64 {
    u64::try_from(Utc::now().timestamp()).unwrap_or_default()
}

/// One watcher action.
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct WatcherEntry {
    at: u64,
    pid: u32,
    account_id: Option<u64>,
    reason: Reason,
}

#[derive(Default)]
struct Loop {
    scanner: Option<Scanner>,
    tracked: HashMap<u32, Tracked>,
    /// When the watcher was turned on (unix s); `None` while off.
    since: Option<u64>,
    last_watch: u64,
    recent: VecDeque<WatcherEntry>,
    /// The latest scan and when it ran.
    last: Option<(Instant, Vec<ClientInfo>)>,
}

impl Loop {
    /// Scans with the shared scanner and keeps the result as the latest.
    fn scan(&mut self, exe: &str, by_btid: &HashMap<String, u64>) -> AppResult<Vec<ClientInfo>> {
        let scanner = match self.scanner.take() {
            Some(s) => s,
            None => Scanner::new(exe.to_owned())?,
        };
        let clients = self.scanner.insert(scanner).scan(by_btid);
        self.last = Some((Instant::now(), clients.clone()));
        Ok(clients)
    }
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PresenceTick {
    at: u64,
    presences: Vec<Presence>,
    error: Option<AppError>,
}

#[derive(Serialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    clients: usize,
    ram_bytes: u64,
}

impl Summary {
    fn of(clients: &[ClientInfo]) -> Self {
        Self {
            clients: clients.len(),
            ram_bytes: clients.iter().map(|c| c.ram_bytes).sum(),
        }
    }
}

pub struct ProcsState {
    exe: String,
    /// App start (unix s): only clients started after it are moved to a remembered position, as upstream moved
    /// only the clients it launched.
    started: u64,
    /// The Processes page is on screen.
    visible: AtomicBool,
    inner: Mutex<Loop>,
    thread: OnceLock<Thread>,
    presence: Mutex<Option<PresenceTick>>,
}

impl ProcsState {
    pub fn new() -> Self {
        let exe = std::env::var(EXE_ENV).unwrap_or_else(|_| PLAYER_EXE.into());
        if exe != PLAYER_EXE {
            eprintln!("procs: test override, treating {exe} as the Roblox player");
        }
        Self {
            exe,
            started: now(),
            visible: AtomicBool::new(false),
            inner: Mutex::default(),
            thread: OnceLock::new(),
            presence: Mutex::new(None),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Loop> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn presence(&self) -> MutexGuard<'_, Option<PresenceTick>> {
        self.presence.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Runs the loop now (page shown, settings or rules changed, a client launched).
    pub fn wake(&self) {
        if let Some(t) = self.thread.get() {
            t.unpark();
        }
    }

    /// The exe treated as the Roblox player (the test override, else `RobloxPlayerBeta.exe`).
    pub fn exe(&self) -> &str {
        &self.exe
    }

    /// Running clients mapped to their accounts: the latest scan when it is under a second old, else a new one.
    pub fn clients(&self, app: &AppHandle) -> AppResult<Vec<ClientInfo>> {
        // Read the accounts before taking the loop lock: the loop lock is never held while the accounts lock is taken.
        let by_btid = account_view(app).by_btid;
        let mut g = self.lock();
        if let Some((at, list)) = &g.last
            && at.elapsed() < SCAN_REUSE
        {
            return Ok(list.clone());
        }
        g.scan(&self.exe, &by_btid)
    }

    /// The main window (and with it the Processes page) is gone: stop ticks now, not on the next pass.
    pub fn window_gone(&self) {
        self.visible.store(false, Ordering::SeqCst);
        self.wake();
    }
}

/// The store as the loop needs it: tracker id → account, and the accounts' rules and remembered positions.
#[derive(Default)]
struct AccountView {
    by_btid: HashMap<String, u64>,
    rules: HashMap<u64, Rules>,
    rects: HashMap<u64, Rect>,
}

fn account_view(app: &AppHandle) -> AccountView {
    app.state::<AccountsState>()
        .with_open(|s| {
            let mut v = AccountView::default();
            for a in s.list() {
                if let Some(b) = &a.browser_tracker_id {
                    v.by_btid.insert(b.clone(), a.user_id);
                }
                let r = Rules::from_fields(&a.fields);
                if !r.is_empty() {
                    v.rules.insert(a.user_id, r);
                }
                if let Some(rect) = Rect::from_fields(&a.fields) {
                    v.rects.insert(a.user_id, rect);
                }
            }
            Ok(v)
        })
        .unwrap_or_default() // locked store: clients show unmapped, no rules
}

/// One scan with everything that hangs off it (`procs::plan`): rules, window positions, watcher. Returns the list,
/// or why the process list cannot be read.
fn step(app: &AppHandle, st: &ProcsState, w: &Watcher, v: &AccountView) -> AppResult<Vec<ClientInfo>> {
    let mut g = st.lock();
    let clients = g.scan(&st.exe, &v.by_btid)?;
    let now = now();
    g.tracked.retain(|pid, _| clients.iter().any(|c| c.pid == *pid));
    let since = if w.enabled { *g.since.get_or_insert(now) } else { 0 };
    if !w.enabled {
        g.since = None;
    }
    let watch_due = w.enabled && now >= g.last_watch + u64::from(w.scan_interval.max(1));
    if watch_due {
        g.last_watch = now;
    }
    let scan = Scan {
        watcher: w,
        since,
        watch_due,
        app_started: st.started,
        now,
    };
    let read_logs = watch_due && (w.exit_on_beta || w.exit_if_no_connection);
    let logs_dir = if read_logs { watcher::logs_dir() } else { None };
    let mut claimed: HashSet<PathBuf> = g
        .tracked
        .values()
        .filter_map(|t| t.log.as_ref().map(|l| l.path.clone()))
        .collect();
    let (mut kills, mut saves) = (Vec::new(), Vec::new());
    for c in &clients {
        let t = g.tracked.entry(c.pid).or_insert_with(|| Tracked::new(now));
        if read_logs {
            if t.log.is_none()
                && now <= c.started_at + LOG_SEARCH_S
                && let Some(dir) = &logs_dir
                && let Some(p) = watcher::find_log(dir, c.started_at, &claimed)
            {
                claimed.insert(p.clone());
                t.log = Some(LogTail::new(p));
            }
            if let Some(tail) = &mut t.log {
                let _ = tail.read(&mut t.log_state, now, w.verify_data_model);
            }
        }
        let rules = c.account_id.and_then(|id| v.rules.get(&id));
        let rect = c.account_id.and_then(|id| v.rects.get(&id).copied());
        let p = plan::plan(&scan, c, t, rules, rect);
        for what in p.controls {
            if let Err(e) = control::apply(c.pid, &st.exe, what) {
                eprintln!(
                    "rules: account {:?} pid {}: {what:?} failed ({})",
                    c.account_id, c.pid, e.code
                );
            }
        }
        if let Some(r) = p.place {
            window::move_to(c.hwnd, r);
        }
        if let Some(reason) = p.kill {
            kills.push((c, reason));
        } else if p.save_window
            && let (Some(id), Some(r)) = (c.account_id, window::rect_of(c.hwnd))
            && rect != Some(r)
        {
            saves.push((id, r));
        }
    }
    for (c, reason) in kills {
        eprintln!("watcher: closing pid {} account {:?}: {reason:?}", c.pid, c.account_id);
        if let Err(e) = control::kill(c.pid, &st.exe, c.started_at) {
            eprintln!("watcher: pid {} not closed ({})", c.pid, e.code);
            continue;
        }
        let entry = WatcherEntry {
            at: now,
            pid: c.pid,
            account_id: c.account_id,
            reason,
        };
        let _ = app.emit(WATCHER_EVENT, &entry);
        g.recent.push_front(entry);
        g.recent.truncate(RECENT_MAX);
    }
    drop(g);
    if !saves.is_empty() {
        let _ = app.state::<AccountsState>().edit(app, |s| {
            for (id, rect) in &saves {
                if let Some(a) = s.get_mut(*id) {
                    rect.write_fields(&mut a.fields);
                }
            }
            Ok(())
        });
    }
    Ok(clients)
}

fn run_loop(app: &AppHandle) {
    let st = app.state::<ProcsState>();
    loop {
        let (w, tick_ms) = {
            let s = app.state::<AppState>();
            let s = s.settings();
            (s.watcher.clone(), s.processes.tick_ms)
        };
        // The status bar needs a count while the window is open. Closed to tray, the webview (and the page) is gone:
        // no ticks until a reopened page says it is visible again.
        let shown = app.get_webview_window(MAIN).is_some();
        if !shown {
            st.visible.store(false, Ordering::SeqCst);
        }
        let visible = st.visible.load(Ordering::SeqCst);
        let v = account_view(app);
        let ruled = w.save_window_positions || !v.rules.is_empty();
        if !(shown || visible || w.enabled || ruled) {
            let mut g = st.lock();
            g.since = None;
            g.tracked.clear();
            drop(g);
            std::thread::park_timeout(IDLE_CHECK);
            continue;
        }
        let clients = step(app, &st, &w, &v).unwrap_or_else(|e| {
            eprintln!("procs: cannot read processes ({})", e.code);
            Vec::new()
        });
        if visible || w.enabled {
            let _ = app.emit(TICK, &clients);
        }
        let _ = app.emit(SUMMARY, Summary::of(&clients));
        let wait = if visible {
            Duration::from_millis(tick_ms.max(250).into())
        } else if w.enabled {
            Duration::from_secs(w.scan_interval.max(1).into())
        } else if ruled {
            RULES_SCAN
        } else {
            IDLE_CHECK
        };
        std::thread::park_timeout(wait);
    }
}

/// Starts the processes loop and the presence timer.
pub fn start(app: AppHandle) {
    let a = app.clone();
    match std::thread::Builder::new()
        .name("procs".into())
        .spawn(move || run_loop(&a))
    {
        Ok(h) => _ = app.state::<ProcsState>().thread.set(h.thread().clone()),
        Err(e) => eprintln!("procs: loop not started: {e}"),
    }
    start_presence_timer(app);
}

/// The client list now (the page's first paint; later lists arrive as `procs://tick`).
#[tauri::command]
pub async fn procs_list(app: AppHandle) -> AppResult<Vec<ClientInfo>> {
    blocking(move || {
        let v = account_view(&app);
        let w = app.state::<AppState>().settings().watcher.clone();
        step(&app, &app.state::<ProcsState>(), &w, &v)
    })
    .await
}

/// The Processes page tells whether it is on screen; ticks are sent only while it is (or the watcher runs).
#[tauri::command]
pub fn procs_visible(state: State<'_, ProcsState>, visible: bool) -> AppResult<()> {
    state.visible.store(visible, Ordering::SeqCst);
    state.wake();
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlFailure {
    pid: u32,
    error: AppError,
}

/// Applies `control` to each pid (all at once). Each pid is checked again to still be the player before acting.
#[tauri::command]
pub async fn procs_control(app: AppHandle, pids: Vec<u32>, control: Control) -> AppResult<Vec<ControlFailure>> {
    let exe = app.state::<ProcsState>().exe.clone();
    let failed = blocking(move || {
        Ok(std::thread::scope(|s| {
            let runs: Vec<_> = pids
                .iter()
                .map(|&pid| {
                    let exe = &exe;
                    s.spawn(move || (pid, control::apply(pid, exe, control)))
                })
                .collect();
            runs.into_iter()
                .filter_map(|h| h.join().ok())
                .filter_map(|(pid, r)| {
                    let error = r.err()?;
                    eprintln!("procs: {control:?} on pid {pid} failed ({})", error.code);
                    Some(ControlFailure { pid, error })
                })
                .collect()
        }))
    })
    .await?;
    app.state::<ProcsState>().wake();
    Ok(failed)
}

#[tauri::command]
pub fn procs_rules_get(accounts: State<'_, AccountsState>, account_id: u64) -> AppResult<Rules> {
    accounts.with_open(|s| {
        s.get(account_id)
            .map(|a| Rules::from_fields(&a.fields))
            .ok_or_else(|| AppError::new("account_not_found", account_id.to_string()))
    })
}

/// Sets the same rules on every account in `ids`; running clients of those accounts get them on the next scan.
#[tauri::command]
pub fn procs_rules_set(
    app: AppHandle,
    accounts: State<'_, AccountsState>,
    state: State<'_, ProcsState>,
    ids: Vec<u64>,
    rules: Rules,
) -> AppResult<()> {
    rules.validate()?;
    accounts.edit(&app, |s| {
        for id in &ids {
            if let Some(a) = s.get_mut(*id) {
                rules.write_fields(&mut a.fields);
            }
        }
        Ok(())
    })?;
    plan::rules_changed(state.lock().tracked.values_mut(), &ids);
    state.wake();
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatcherStatus {
    enabled: bool,
    /// Unix s the watcher (re)started; clients started before are left alone while `ignore_existing_processes`.
    since: Option<u64>,
    recent: Vec<WatcherEntry>,
    /// Logical CPUs, for the affinity picker.
    cpus: u32,
}

fn status(app: &AppHandle, st: &ProcsState) -> WatcherStatus {
    let enabled = app.state::<AppState>().settings().watcher.enabled;
    let g = st.lock();
    WatcherStatus {
        enabled,
        since: g.since,
        recent: g.recent.iter().cloned().collect(),
        cpus: procs::cpus(),
    }
}

#[tauri::command]
pub fn watcher_status(app: AppHandle, state: State<'_, ProcsState>) -> AppResult<WatcherStatus> {
    Ok(status(&app, &state))
}

fn set_watcher(app: &AppHandle, st: &ProcsState, on: bool) -> AppResult<WatcherStatus> {
    app.state::<AppState>().update(app, |s| s.watcher.enabled = on)?;
    st.wake();
    Ok(status(app, st))
}

#[tauri::command]
pub fn watcher_start(app: AppHandle, state: State<'_, ProcsState>) -> AppResult<WatcherStatus> {
    set_watcher(&app, &state, true)
}

#[tauri::command]
pub fn watcher_stop(app: AppHandle, state: State<'_, ProcsState>) -> AppResult<WatcherStatus> {
    set_watcher(&app, &state, false)
}

/// Reads presence for every account, as the first valid account sees it (signed out when none is valid), and
/// tells the UI (`presence://tick`).
async fn refresh_presence(app: &AppHandle) -> PresenceTick {
    let picked = app.state::<AccountsState>().with_open(|s| {
        let ids: Vec<u64> = s.list().iter().map(|a| a.user_id).collect();
        let cookie = s.list().iter().find(|a| a.valid).map(|a| a.cookie.clone());
        Ok((ids, cookie))
    });
    let mut tick = PresenceTick {
        at: now(),
        presences: Vec::new(),
        error: None,
    };
    match picked {
        Ok((ids, _)) if ids.is_empty() => {}
        Ok((ids, cookie)) => {
            let client = app.state::<RobloxState>().0.clone();
            match client.presences(cookie.as_ref().map(|c| c.expose()), &ids).await {
                Ok(p) => tick.presences = p,
                Err(e) => {
                    let e = AppError::from(e);
                    eprintln!("presence: {} accounts not read ({})", ids.len(), e.code);
                    tick.error = Some(e);
                }
            }
        }
        Err(e) => tick.error = Some(e),
    }
    *app.state::<ProcsState>().presence() = Some(tick.clone());
    let _ = app.emit(PRESENCE, &tick);
    tick
}

/// Every `[accounts] presence_update_rate` s while `show_presence` is on and the window is open (closed to tray,
/// nothing is fetched).
fn start_presence_timer(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            let (on, rate) = {
                let s = app.state::<AppState>();
                let a = &s.settings().accounts;
                (a.show_presence, a.presence_update_rate.max(PRESENCE_MIN_S))
            };
            if on && app.get_webview_window(MAIN).is_some() {
                refresh_presence(&app).await;
            }
            tokio::time::sleep(Duration::from_secs(rate.into())).await;
        }
    });
}

/// The last presence read (the accounts table's first paint).
#[tauri::command]
pub fn presence_last(state: State<'_, ProcsState>) -> AppResult<Option<PresenceTick>> {
    Ok(state.presence().clone())
}

/// Reads presence now (the user turned it on or asked).
#[tauri::command]
pub async fn presence_refresh(app: AppHandle) -> AppResult<PresenceTick> {
    Ok(refresh_presence(&app).await)
}
