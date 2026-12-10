//! Joining games: the per-account launch queue, recent/favourite games, saved targets, multi-instance.

use std::{
    collections::HashMap,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use chrono::Utc;
use ram_core::{
    AppError, AppResult,
    account::Secret,
    launch::{
        LaunchError, Target, btid, client_settings,
        games::{self, Game},
        multi, uri,
        vip::{self, JoinInput},
    },
    paths,
    procs::{self, rules::Rules},
    roblox::{Client, RobloxError},
    settings::Launch,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tokio::{task::JoinSet, time::sleep};

use super::{
    accounts::{AccountsState, blocking, flush_async},
    procs::ProcsState,
    roblox::{RobloxState, data_urls},
};
use crate::state::AppState;

const PROGRESS: &str = "launch://progress";
/// Recent games changed (after a batch); the UI reloads them.
const RECENT: &str = "games://recent";
/// A non-blocking problem before a join (e.g. one unreadable ClientAppSettings.json), shown as a toast.
const WARNING: &str = "launch://warning";
/// Upstream per-account Fields holding the saved target.
const SAVED_PLACE: &str = "SavedPlaceId";
const SAVED_JOB: &str = "SavedJobId";
const TICK: Duration = Duration::from_millis(100);
const RETRY_CAP_S: u64 = 30;

#[derive(Default)]
pub struct LaunchState {
    running: AtomicBool,
    cancel: AtomicBool,
    /// Held while `[launch] multi_instance` is on.
    multi: Mutex<Option<multi::Hold>>,
    /// Serialises read-modify-write of `favorites.json`.
    favorites: Mutex<()>,
}

#[derive(Serialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Step {
    Queued,
    Ticket,
    Launching,
    Done,
    Error,
    Cancelled,
}

#[derive(Serialize, Clone)]
struct Progress {
    id: u64,
    step: Step,
    error: Option<AppError>,
}

fn emit(app: &AppHandle, id: u64, step: Step, error: Option<AppError>) {
    let _ = app.emit(PROGRESS, Progress { id, step, error });
}

/// Takes or drops the singleton mutex to match `on`. Errors leave the previous state.
pub fn apply_multi(app: &AppHandle, on: bool) -> AppResult<()> {
    let state = app.state::<LaunchState>();
    let mut slot = state.multi.lock().unwrap_or_else(|e| e.into_inner());
    match (on, slot.is_some()) {
        (true, false) => *slot = Some(multi::Hold::acquire(multi::ROBLOX_MUTEX)?),
        (false, true) => *slot = None,
        _ => {}
    }
    Ok(())
}

/// FPS unlock / custom flags into every player install found. Never removes the FPS flag when off.
/// Never blocks a join: each problem (a corrupt file in one folder, an unreadable custom file) comes back as a warning.
/// Also returns the FPS flag value this patch leaves (FPS unlock, else the custom file's; `None` = no flag), restored
/// between launches when some account of the batch has its own cap.
fn patch_client_settings(cfg: &Launch) -> (Vec<AppError>, Option<u32>) {
    let custom_path = cfg.custom_client_settings.trim();
    if !cfg.unlock_fps && custom_path.is_empty() {
        return (Vec::new(), None);
    }
    let custom = match custom_path {
        "" => None,
        p => match client_settings::read_custom(Path::new(p)) {
            Ok(flags) => Some(flags),
            Err(e) => return (vec![e], None),
        },
    };
    let fps = cfg.unlock_fps.then_some(cfg.max_fps);
    let base = fps.or_else(|| custom.as_ref().and_then(client_settings::fps_of));
    let local = match paths::local_app_data() {
        Ok(l) => l,
        Err(e) => return (vec![e], base),
    };
    let warnings = client_settings::targets(&local)
        .iter()
        .filter_map(|dir| client_settings::apply(dir, custom.as_ref(), fps).err())
        .collect();
    (warnings, base)
}

/// Writes one account's FPS (its own cap or the batch value) before it launches. Problems are warnings, as above.
fn patch_account_fps(fps: Option<u32>) -> Vec<AppError> {
    match paths::local_app_data() {
        Ok(local) => client_settings::targets(&local)
            .iter()
            .filter_map(|dir| client_settings::set_fps(dir, fps).err())
            .collect(),
        Err(e) => vec![e],
    }
}

struct Job {
    id: u64,
    cookie: Secret,
    btid: String,
    input: JoinInput,
    /// The account's own FPS cap (`procs::rules`).
    fps: Option<u32>,
}

/// Loads what each account needs, giving accounts without a BrowserTrackerID a new one (persisted).
fn jobs(app: &AppHandle, ids: &[u64], target: &JoinInput) -> AppResult<Vec<Job>> {
    app.state::<AccountsState>().edit(app, |s| {
        let mut out = Vec::with_capacity(ids.len());
        for &id in ids {
            let Some(a) = s.get_mut(id) else { continue };
            let btid = a.browser_tracker_id.get_or_insert_with(btid::new_btid).clone();
            // An empty Join panel uses the account's own saved PlaceId/JobId (upstream Fields).
            let input = if target.is_empty() {
                let field = |k| a.fields.get(k).cloned().unwrap_or_default();
                JoinInput {
                    place: field(SAVED_PLACE),
                    job: field(SAVED_JOB),
                    ..JoinInput::default()
                }
            } else {
                target.clone()
            };
            out.push(Job {
                id,
                cookie: a.cookie.clone(),
                btid,
                input,
                fps: Rules::from_fields(&a.fields).max_fps,
            });
        }
        Ok(out)
    })
}

async fn ticket(client: &Client, cookie: &str) -> Result<Secret, LaunchError> {
    match client.auth_ticket(cookie).await {
        Err(LaunchError::Roblox(RobloxError::RateLimited { retry_after })) => {
            sleep(Duration::from_secs(retry_after.unwrap_or(5).min(RETRY_CAP_S))).await;
            client.auth_ticket(cookie).await
        }
        r => r,
    }
}

/// What `job` joins, shuffling an empty JobId when asked.
async fn resolve(client: &Client, cfg: &Launch, job: &Job) -> AppResult<Target> {
    let mut target = vip::resolve(client, job.cookie.expose(), &job.input).await?;
    if cfg.shuffle_job
        && let Target::Normal { place } = target
    {
        // No free public server: join normally and let Roblox pick.
        if let Ok(job) = client.random_job(place, cfg.shuffle_lowest, cfg.shuffle_pages).await {
            target = Target::Job { place, job };
        }
    }
    Ok(target)
}

/// Gets a ticket and builds the `roblox-player:` URI for `target`.
async fn player_uri(client: &Client, cfg: &Launch, job: &Job, target: &Target) -> AppResult<String> {
    let ticket = ticket(client, job.cookie.expose()).await?;
    let pl = uri::place_launcher_url(target, &job.btid, &uri::join_attempt_id());
    let now = u64::try_from(Utc::now().timestamp_millis()).unwrap_or_default();
    Ok(uri::build_launch_uri(ticket.expose(), &pl, &job.btid, now, &cfg.locale))
}

/// Launches one account; returns the place it aimed at (for recent games, like upstream, even if the launch failed)
/// and the failure, if any. `fps` = the FPS flag to write first, when the batch has per-account caps.
async fn join_one(
    app: AppHandle,
    client: Arc<Client>,
    cfg: Launch,
    job: Job,
    fps: Option<Option<u32>>,
) -> (Option<u64>, Option<AppError>) {
    emit(&app, job.id, Step::Ticket, None);
    let mut place = None;
    let result = async {
        let target = resolve(&client, &cfg, &job).await?;
        place = target.place();
        let uri = player_uri(&client, &cfg, &job, &target).await?;
        let _ = app.state::<AccountsState>().edit(&app, |s| {
            if let Some(a) = s.get_mut(job.id) {
                a.last_use = Some(Utc::now());
            }
            Ok(())
        });
        emit(&app, job.id, Step::Launching, None);
        if let Some(f) = fps {
            for w in blocking(move || Ok(patch_account_fps(f))).await? {
                let _ = app.emit(WARNING, &w);
            }
        }
        let (close, btid) = (cfg.auto_close_last, job.btid.clone());
        blocking(move || {
            if close {
                procs::close(procs::PLAYER_EXE, &btid)?;
            }
            procs::open_uri(&uri)
        })
        .await?;
        // The processes loop applies the account's rules and window position as soon as the client shows up.
        app.state::<ProcsState>().wake();
        AppResult::Ok(())
    }
    .await;
    let failed = match result {
        Ok(()) => {
            emit(&app, job.id, Step::Done, None);
            None
        }
        Err(e) => {
            // Same as a refresh: a 401 puts the account in the "needs attention" queue.
            if e.code == "cookie_invalid" {
                let _ = app.state::<AccountsState>().edit(&app, |s| {
                    if let Some(a) = s.get_mut(job.id) {
                        a.valid = false;
                    }
                    Ok(())
                });
            }
            emit(&app, job.id, Step::Error, Some(e.clone()));
            Some(e)
        }
    };
    (place, failed)
}

/// Sleeps `d`, returning early (true) when the batch is cancelled.
async fn wait_or_cancel(state: &LaunchState, d: Duration) -> bool {
    let mut left = d;
    while !left.is_zero() {
        if state.cancel.load(Ordering::SeqCst) {
            return true;
        }
        let step = left.min(TICK);
        sleep(step).await;
        left -= step;
    }
    state.cancel.load(Ordering::SeqCst)
}

/// Upstream adds the game to recent games; an unknown name is stored empty (the UI labels it).
async fn record_recent(client: &Client, place: u64, max: u32) {
    let name = client.place_name(place).await.unwrap_or_default();
    let _ = blocking(move || {
        let path = paths::recent_path();
        let mut list = games::load(&path);
        games::push_recent(&mut list, Game { place_id: place, name }, max as usize);
        games::save(&path, &list)
    })
    .await;
}

/// Runs the batch; returns the last account failure (for callers that wait: auto-relaunch, the scheduler).
async fn run_queue(app: AppHandle, cfg: Launch, jobs: Vec<Job>, base_fps: Option<u32>) -> Option<AppError> {
    let state = app.state::<LaunchState>();
    let client = app.state::<RobloxState>().0.clone();
    let mut set = JoinSet::new();
    let (mut place, mut failed) = (None, None);
    let mut cancelled = false;
    let delay = Duration::from_secs(u64::from(cfg.join_delay_s));
    let n = jobs.len();
    // shortcut: async joins may race on the shared ClientAppSettings.json, so with async_join on an account can start
    // with a neighbour's cap; make per-account caps exact by launching such batches one at a time if that matters.
    let has_caps = jobs.iter().any(|j| j.fps.is_some());
    for (i, job) in jobs.into_iter().enumerate() {
        if cancelled || state.cancel.load(Ordering::SeqCst) {
            cancelled = true;
            emit(&app, job.id, Step::Cancelled, None);
            continue;
        }
        let fps = client_settings::account_fps(base_fps, has_caps, job.fps);
        let fut = join_one(app.clone(), client.clone(), cfg.clone(), job, fps);
        if cfg.async_join {
            set.spawn(fut);
        } else {
            let (p, e) = fut.await;
            place = place.or(p);
            failed = e.or(failed);
        }
        if i + 1 < n {
            cancelled = wait_or_cancel(&state, delay).await;
        }
    }
    for (p, e) in set.join_all().await {
        place = place.or(p);
        failed = e.or(failed);
    }
    if let Some(p) = place {
        record_recent(&client, p, cfg.max_recent).await;
        let _ = app.emit(RECENT, ());
    }
    flush_async(&app).await;
    state.running.store(false, Ordering::SeqCst);
    failed
}

/// Starts joining `ids` in the background, `join_delay_s` apart; progress arrives as `launch://progress`.
/// An empty `target` makes each account use its saved PlaceId/JobId.
#[tauri::command]
pub async fn launch_join(app: AppHandle, ids: Vec<u64>, target: JoinInput) -> AppResult<()> {
    join(&app, ids, target).await
}

/// [`launch_join`] for other callers (the Web API).
pub async fn join(app: &AppHandle, ids: Vec<u64>, target: JoinInput) -> AppResult<()> {
    let (cfg, jobs, base_fps) = prepare(app, &ids, &target).await?;
    tauri::async_runtime::spawn(run_queue(app.clone(), cfg, jobs, base_fps));
    Ok(())
}

/// [`join`] that waits until the batch is done and returns its last failure (auto-relaunch, the scheduler).
pub async fn join_wait(app: &AppHandle, ids: Vec<u64>, target: JoinInput) -> AppResult<()> {
    let (cfg, jobs, base_fps) = prepare(app, &ids, &target).await?;
    run_queue(app.clone(), cfg, jobs, base_fps).await.map_or(Ok(()), Err)
}

/// Takes the one-batch slot (`launch_busy` when taken) and gets the batch ready.
async fn prepare(app: &AppHandle, ids: &[u64], target: &JoinInput) -> AppResult<(Launch, Vec<Job>, Option<u32>)> {
    let launch = app.state::<LaunchState>();
    if launch.running.swap(true, Ordering::SeqCst) {
        return Err(AppError::new("launch_busy", "a join is already running"));
    }
    let started = async {
        let cfg = app.state::<AppState>().settings().launch.clone();
        // Retry a mutex refused at startup (a client was running); still refused → join without it.
        if let Err(e) = apply_multi(app, cfg.multi_instance) {
            eprintln!("multi-instance: {e}");
        }
        let c = cfg.clone();
        let (warnings, base_fps) = blocking(move || Ok(patch_client_settings(&c))).await?;
        for w in warnings {
            let _ = app.emit(WARNING, &w);
        }
        let jobs = jobs(app, ids, target)?;
        AppResult::Ok((cfg, jobs, base_fps))
    }
    .await;
    let (cfg, jobs, base_fps) = match started {
        Ok(v) => v,
        Err(e) => {
            launch.running.store(false, Ordering::SeqCst);
            return Err(e);
        }
    };
    launch.cancel.store(false, Ordering::SeqCst);
    for j in &jobs {
        emit(app, j.id, Step::Queued, None);
    }
    Ok((cfg, jobs, base_fps))
}

#[tauri::command]
pub fn launch_cancel(launch: State<'_, LaunchState>) -> AppResult<()> {
    launch.cancel.store(true, Ordering::SeqCst);
    Ok(())
}

/// Saves PlaceId/JobId on the accounts (upstream Fields `SavedPlaceId`/`SavedJobId`); empty values clear them.
#[tauri::command]
pub fn launch_save_target(
    app: AppHandle,
    state: State<'_, AccountsState>,
    ids: Vec<u64>,
    place: String,
    job: String,
) -> AppResult<()> {
    state.edit(&app, |s| {
        for id in ids {
            let Some(a) = s.get_mut(id) else { continue };
            for (k, v) in [(SAVED_PLACE, place.trim()), (SAVED_JOB, job.trim())] {
                if v.is_empty() {
                    a.fields.remove(k);
                } else {
                    a.fields.insert(k.into(), v.into());
                }
            }
        }
        Ok(())
    })
}

/// Developer mode only: copies the account's `roblox-player:` link. It holds a login ticket.
#[tauri::command]
pub async fn launch_copy_link(app: AppHandle, id: u64, target: JoinInput) -> AppResult<()> {
    let settings = app.state::<AppState>().settings().clone();
    if !settings.general.dev_mode {
        return Err(AppError::new("dev_mode_off", "turn on developer mode first"));
    }
    let cfg = settings.launch;
    let job = jobs(&app, &[id], &target)?
        .pop()
        .ok_or_else(|| AppError::new("account_not_found", id.to_string()))?;
    let client = app.state::<RobloxState>().0.clone();
    let target = resolve(&client, &cfg, &job).await?;
    let link = player_uri(&client, &cfg, &job, &target).await?;
    app.clipboard()
        .write_text(link)
        .map_err(|e| AppError::new("clipboard", e.to_string()))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameInfo {
    place_id: u64,
    name: String,
    icon: Option<String>,
}

/// Name and icon (data URL) of a place for the Join panel.
#[tauri::command]
pub async fn games_info(roblox: State<'_, RobloxState>, place_id: u64) -> AppResult<GameInfo> {
    let client = roblox.0.clone();
    let name = client.place_name(place_id).await?;
    let icon = match client.place_icon(place_id).await {
        Ok(Some(url)) => data_urls(&client, HashMap::from([(place_id, url)]))
            .await
            .remove(&place_id),
        _ => None,
    };
    Ok(GameInfo { place_id, name, icon })
}

#[tauri::command]
pub async fn games_recent() -> AppResult<Vec<Game>> {
    blocking(|| Ok(games::load(&paths::recent_path()))).await
}

#[tauri::command]
pub async fn games_favorites() -> AppResult<Vec<Game>> {
    blocking(|| Ok(games::load(&paths::favorites_path()))).await
}

/// Adds or renames a favourite; returns the new list.
#[tauri::command]
pub async fn games_favorite_add(app: AppHandle, game: Game) -> AppResult<Vec<Game>> {
    edit_favorites(app, move |list| {
        match list.iter_mut().find(|g| g.place_id == game.place_id) {
            Some(g) => g.name = game.name,
            None => list.push(game),
        }
    })
    .await
}

#[tauri::command]
pub async fn games_favorite_remove(app: AppHandle, place_id: u64) -> AppResult<Vec<Game>> {
    edit_favorites(app, move |list| list.retain(|g| g.place_id != place_id)).await
}

/// Load, change, save `favorites.json` under one lock, so two quick clicks cannot lose a change.
async fn edit_favorites(app: AppHandle, f: impl FnOnce(&mut Vec<Game>) + Send + 'static) -> AppResult<Vec<Game>> {
    blocking(move || {
        let state = app.state::<LaunchState>();
        let _guard = state.favorites.lock().unwrap_or_else(|e| e.into_inner());
        let path = paths::favorites_path();
        let mut list = games::load(&path);
        f(&mut list);
        games::save(&path, &list)?;
        Ok(list)
    })
    .await
}
