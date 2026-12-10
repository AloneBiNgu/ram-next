//! Account utilities (one account), bulk checks (many accounts) and the automatic cookie refresh timer.
//! A new `.ROBLOSECURITY` from Roblox always goes back through the account store; logs carry account ids only.

use std::time::Duration;

use chrono::Utc;
use ram_core::{
    AppError, AppResult,
    account::Secret,
    bulk::{BulkReport, Check, CheckResult, CheckValue, Target},
    launch::btid,
    refresh,
    run::{OneRun, RunGuard, cancelled},
    utils::{Email, JoinPrivacy, NamedUser, PinStatus, UNBLOCK_GAP, UnblockReport},
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use super::{
    accounts::{AccountsState, flush_async},
    login::open_as,
    roblox::{RobloxState, cookie_of},
};
use crate::state::AppState;

/// `{done, total, results}` after each account of a bulk check.
const PROGRESS: &str = "utils://progress";
/// Upstream timer period and pause between two refreshed accounts.
const REFRESH_EVERY: Duration = Duration::from_secs(5 * 60);
const REFRESH_GAP: Duration = Duration::from_secs(5);

/// One long run (bulk check or unblock everyone) at a time; `utils_cancel` stops it.
#[derive(Default)]
pub struct UtilsState(OneRun);

impl UtilsState {
    fn begin(&self) -> AppResult<RunGuard<'_>> {
        self.0.begin("utils_busy", "a bulk run is already going")
    }
}

/// The account's cookie and BrowserTrackerID (created and persisted when missing, as a launch does).
pub(crate) fn session(app: &AppHandle, id: u64) -> AppResult<(Secret, String)> {
    let state = app.state::<AccountsState>();
    let missing = || AppError::new("account_not_found", id.to_string());
    let (cookie, tracker) = state.with_open(|s| {
        let a = s.get(id).ok_or_else(missing)?;
        Ok((a.cookie.clone(), a.browser_tracker_id.clone()))
    })?;
    if let Some(t) = tracker {
        return Ok((cookie, t));
    }
    // Only a new id is written: an edit tells every window the list changed.
    state.edit(app, |s| {
        let a = s.get_mut(id).ok_or_else(missing)?;
        let t = a.browser_tracker_id.get_or_insert_with(btid::new_btid).clone();
        Ok((a.cookie.clone(), t))
    })
}

/// `typed` when given, else the account's saved password.
fn password(state: &AccountsState, id: u64, typed: String) -> AppResult<Secret> {
    if !typed.is_empty() {
        return Ok(Secret::new(typed));
    }
    state.with_open(|s| {
        s.get(id)
            .and_then(|a| a.password.clone())
            .ok_or_else(|| AppError::new("password_missing", "type the current password"))
    })
}

/// Stores a cookie Roblox just issued and/or a new password, and saves at once (the old cookie stops working).
async fn store_secrets(app: &AppHandle, id: u64, cookie: Option<Secret>, password: Option<Secret>) -> AppResult<()> {
    app.state::<AccountsState>().edit(app, |s| {
        if let Some(a) = s.get_mut(id) {
            if let Some(c) = cookie {
                a.cookie = c;
                a.valid = true;
            }
            if password.is_some() {
                a.password = password;
            }
        }
        Ok(())
    })?;
    flush_async(app).await;
    Ok(())
}

/// What the utilities dialog shows on open. Each part is `None` when its call failed; `error` is the first failure.
#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    email: Option<Email>,
    pin: Option<PinStatus>,
    privacy: Option<JoinPrivacy>,
    error: Option<AppError>,
}

#[tauri::command]
pub async fn utils_overview(app: AppHandle, roblox: State<'_, RobloxState>, account_id: u64) -> AppResult<Overview> {
    let (cookie, tracker) = session(&app, account_id)?;
    let (c, r) = (cookie.expose(), &roblox.0);
    let mut out = Overview::default();
    match r.email(c).await {
        Ok(v) => out.email = Some(v),
        // A dead cookie fails every call the same way: stop here.
        Err(e) if e.code == "cookie_invalid" => {
            out.error = Some(e);
            return Ok(out);
        }
        Err(e) => out.error = Some(e),
    }
    match r.pin_status(c).await {
        Ok(v) => out.pin = Some(v),
        Err(e) => _ = out.error.get_or_insert(e),
    }
    match r.join_privacy(c, &tracker).await {
        Ok(v) => out.privacy = v,
        Err(e) => _ = out.error.get_or_insert(e),
    }
    Ok(out)
}

/// Changes the password (empty `current` = the saved one). Returns whether Roblox issued a new cookie; the new
/// password is saved when the account keeps passwords and `[general] save_passwords` is on.
#[tauri::command]
pub async fn utils_change_password(
    app: AppHandle,
    state: State<'_, AccountsState>,
    roblox: State<'_, RobloxState>,
    account_id: u64,
    current: String,
    new: String,
) -> AppResult<bool> {
    if new.is_empty() {
        return Err(AppError::new("password_missing", "type the new password"));
    }
    let cookie = cookie_of(&state, account_id)?;
    let current = password(&state, account_id, current)?;
    let fresh = roblox
        .0
        .change_password(cookie.expose(), current.expose(), &new)
        .await?;
    let save = app.state::<AppState>().settings().general.save_passwords;
    let replaced = fresh.is_some();
    store_secrets(&app, account_id, fresh, save.then(|| Secret::new(new))).await?;
    Ok(replaced)
}

#[tauri::command]
pub async fn utils_change_email(
    state: State<'_, AccountsState>,
    roblox: State<'_, RobloxState>,
    account_id: u64,
    password_typed: String,
    email: String,
) -> AppResult<()> {
    let cookie = cookie_of(&state, account_id)?;
    let pw = password(&state, account_id, password_typed)?;
    roblox.0.change_email(cookie.expose(), pw.expose(), email.trim()).await
}

#[tauri::command]
pub async fn utils_set_privacy(
    app: AppHandle,
    roblox: State<'_, RobloxState>,
    account_id: u64,
    value: JoinPrivacy,
) -> AppResult<()> {
    let (cookie, tracker) = session(&app, account_id)?;
    roblox.0.set_join_privacy(cookie.expose(), &tracker, value).await
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub enum PinAction {
    Unlock,
    Lock,
    Set,
    Remove,
}

/// PIN actions; returns the PIN state afterwards.
#[tauri::command]
pub async fn utils_pin(
    state: State<'_, AccountsState>,
    roblox: State<'_, RobloxState>,
    account_id: u64,
    action: PinAction,
    pin: String,
) -> AppResult<PinStatus> {
    let cookie = cookie_of(&state, account_id)?;
    let (c, r) = (cookie.expose(), &roblox.0);
    match action {
        PinAction::Unlock => {
            r.pin_unlock(c, &pin).await?;
        }
        PinAction::Lock => r.pin_lock(c).await?,
        PinAction::Set => r.pin_set(c, &pin).await?,
        PinAction::Remove => r.pin_remove(c, &pin).await?,
    }
    r.pin_status(c).await
}

#[tauri::command]
pub async fn utils_set_display_name(
    app: AppHandle,
    state: State<'_, AccountsState>,
    roblox: State<'_, RobloxState>,
    account_id: u64,
    name: String,
) -> AppResult<()> {
    let name = name.trim().to_owned();
    let cookie = cookie_of(&state, account_id)?;
    roblox.0.set_display_name(cookie.expose(), account_id, &name).await?;
    state.edit(&app, |s| {
        if let Some(a) = s.get_mut(account_id) {
            a.display_name = Some(name);
        }
        Ok(())
    })
}

/// The account's blocked users. Names come from a second call; when it fails the ids still show, unnamed, and
/// `names_error` says why.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Blocked {
    pub(crate) users: Vec<NamedUser>,
    names_error: Option<AppError>,
}

#[tauri::command]
pub async fn utils_blocked(app: AppHandle, account_id: u64) -> AppResult<Blocked> {
    blocked(&app, account_id).await
}

/// [`utils_blocked`] for the Web API too.
pub(crate) async fn blocked(app: &AppHandle, account_id: u64) -> AppResult<Blocked> {
    let (cookie, tracker) = session(app, account_id)?;
    let client = app.state::<RobloxState>().0.clone();
    let ids = client.blocked_users(cookie.expose(), &tracker).await?;
    let (mut users, names_error) = match client.user_names(&ids).await {
        Ok(named) => (named, None),
        Err(e) => (Vec::new(), Some(e)),
    };
    // Ids the users API left out (deleted accounts, or the call failed) still show, unnamed.
    for id in ids {
        if !users.iter().any(|u| u.id == id) {
            users.push(NamedUser {
                id,
                name: String::new(),
            });
        }
    }
    Ok(Blocked { users, names_error })
}

/// Blocks or unblocks `user` (name or id).
#[tauri::command]
pub async fn utils_block(
    app: AppHandle,
    roblox: State<'_, RobloxState>,
    account_id: u64,
    user: String,
    block: bool,
) -> AppResult<()> {
    let (cookie, tracker) = session(&app, account_id)?;
    let user = user.trim();
    let id = match user.parse() {
        Ok(id) => id,
        Err(_) => roblox.0.user_id_by_name(user).await?,
    };
    roblox.0.set_blocked(cookie.expose(), &tracker, id, block).await
}

/// Unblocks everyone, one user every 1.2 s; `utils_cancel` stops it.
#[tauri::command]
pub async fn utils_unblock_all(
    app: AppHandle,
    state: State<'_, UtilsState>,
    roblox: State<'_, RobloxState>,
    account_id: u64,
) -> AppResult<UnblockReport> {
    let (cookie, tracker) = session(&app, account_id)?;
    let _run = state.begin()?;
    roblox
        .0
        .unblock_everyone(cookie.expose(), &tracker, UNBLOCK_GAP, &state.0.cancel)
        .await
}

/// Web API `UnblockEveryone`: answers once the run started (upstream answered at once) and unblocks in the
/// background; another long run going → `utils_busy` now. The outcome is logged with the account id only.
pub(crate) fn unblock_all_background(app: &AppHandle, account_id: u64) -> AppResult<()> {
    let (cookie, tracker) = session(app, account_id)?;
    let (tx, rx) = std::sync::mpsc::channel();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<UtilsState>();
        let run = match state.begin() {
            Ok(r) => r,
            Err(e) => {
                let _ = tx.send(Err(e));
                return;
            }
        };
        let _ = tx.send(Ok(()));
        let client = app.state::<RobloxState>().0.clone();
        match client
            .unblock_everyone(cookie.expose(), &tracker, UNBLOCK_GAP, &state.0.cancel)
            .await
        {
            Ok(r) => eprintln!(
                "webapi: unblock everyone, account {account_id}: {} unblocked, {} failed",
                r.unblocked,
                r.failed.len()
            ),
            Err(e) => eprintln!("webapi: unblock everyone, account {account_id}: stopped ({})", e.code),
        }
        drop(run);
    });
    rx.recv()
        .unwrap_or_else(|_| Err(AppError::new("task", "the unblock run did not start")))
}

/// Signs out every other session; returns whether Roblox issued a new cookie (stored at once).
#[tauri::command]
pub async fn utils_sign_out(
    app: AppHandle,
    state: State<'_, AccountsState>,
    roblox: State<'_, RobloxState>,
    account_id: u64,
) -> AppResult<bool> {
    let cookie = cookie_of(&state, account_id)?;
    let Some(fresh) = roblox.0.sign_out_other_sessions(cookie.expose()).await? else {
        return Ok(false);
    };
    store_secrets(&app, account_id, Some(fresh), None).await?;
    Ok(true)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub enum JoinGroup {
    Joined,
    /// Roblox wants a captcha: the group page is open in the account's browser window.
    Browser,
}

#[tauri::command]
pub async fn utils_join_group(
    app: AppHandle,
    state: State<'_, AccountsState>,
    roblox: State<'_, RobloxState>,
    account_id: u64,
    group_id: u64,
) -> AppResult<JoinGroup> {
    let cookie = cookie_of(&state, account_id)?;
    match roblox.0.join_group(cookie.expose(), group_id).await {
        Ok(()) => Ok(JoinGroup::Joined),
        Err(e) if e.code == "challenge_required" => {
            // Groups were renamed communities (devforum 3268307, 2024-11); the page lives at /communities/{id}.
            open_as(
                &app,
                &state,
                account_id,
                &format!("https://www.roblox.com/communities/{group_id}"),
            )
            .await?;
            Ok(JoinGroup::Browser)
        }
        Err(e) => Err(e),
    }
}

/// Stops a running bulk check or unblock-everyone before its next call.
#[tauri::command]
pub fn utils_cancel(state: State<'_, UtilsState>) -> AppResult<()> {
    state.0.stop();
    Ok(())
}

#[derive(Serialize, Clone)]
struct Progress<'a> {
    done: u32,
    total: u32,
    results: &'a [CheckResult],
}

/// Read-only checks over `ids`, `[accounts] bulk_spacing_ms` apart, with `utils://progress` after each account.
/// Cookie state and Robux are written back to the accounts (as a refresh does).
#[tauri::command]
pub async fn bulk_check(
    app: AppHandle,
    state: State<'_, UtilsState>,
    accounts: State<'_, AccountsState>,
    roblox: State<'_, RobloxState>,
    ids: Vec<u64>,
    checks: Vec<Check>,
) -> AppResult<BulkReport> {
    if checks.is_empty() {
        return Err(AppError::new("bulk_empty", "pick at least one check"));
    }
    let targets: Vec<Target> = accounts.with_open(|s| {
        Ok(ids
            .iter()
            .filter_map(|&id| {
                s.get(id).map(|a| Target {
                    id,
                    cookie: a.cookie.clone(),
                })
            })
            .collect())
    })?;
    let spacing = Duration::from_millis(app.state::<AppState>().settings().accounts.bulk_spacing_ms.into());
    let _run = state.begin()?;
    let report = roblox
        .0
        .check_accounts(&targets, &checks, spacing, &state.0.cancel, |done, total, results| {
            let _ = app.emit(PROGRESS, Progress { done, total, results });
        })
        .await;
    accounts.edit(&app, |s| {
        for r in &report.results {
            let Some(a) = s.get_mut(r.account_id) else { continue };
            match &r.value {
                Some(CheckValue::Cookie { valid }) => a.valid = *valid,
                Some(CheckValue::Robux { robux }) => a.robux = Some(*robux),
                _ => {}
            }
        }
        Ok(())
    })?;
    if report.cancelled && report.results.is_empty() {
        return Err(cancelled());
    }
    Ok(report)
}

/// Upstream's auto cookie refresh: every 5 minutes, while `[accounts] auto_cookie_refresh` is on, each account
/// `refresh::due_for_refresh` gets a new cookie, 5 s apart. The setting is read on every tick.
pub fn start_refresh_timer(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut tick = tokio::time::interval(REFRESH_EVERY);
        tick.tick().await; // the first tick is immediate; upstream's timer first fires after 5 minutes
        loop {
            tick.tick().await;
            if app.state::<AppState>().settings().accounts.auto_cookie_refresh {
                refresh_due(&app).await;
            }
        }
    });
}

async fn refresh_due(app: &AppHandle) {
    let now = Utc::now();
    let accounts = app.state::<AccountsState>();
    let Ok(due) = accounts.with_open(|s| {
        Ok(s.list()
            .iter()
            .filter(|a| refresh::due_for_refresh(a, now))
            .cloned()
            .collect::<Vec<_>>())
    }) else {
        return; // locked or unreadable store: nothing to refresh
    };
    let client = app.state::<RobloxState>().0.clone();
    for (i, mut a) in due.into_iter().enumerate() {
        if i > 0 {
            tokio::time::sleep(REFRESH_GAP).await;
        }
        if !app.state::<AppState>().settings().accounts.auto_cookie_refresh {
            return;
        }
        let id = a.user_id;
        let result = refresh::refresh_account(&client, &mut a, Utc::now()).await;
        match &result {
            Ok(()) => eprintln!("cookie refresh: account {id} ok"),
            Err(e) => eprintln!("cookie refresh: account {id} failed ({})", e.code),
        }
        let saved = accounts.edit(app, |s| {
            if let Some(x) = s.get_mut(id) {
                x.last_attempted_refresh = a.last_attempted_refresh;
                if result.is_ok() {
                    x.cookie = a.cookie.clone();
                    x.valid = true;
                }
            }
            Ok(())
        });
        if saved.is_ok() && result.is_ok() {
            flush_async(app).await;
        }
    }
}
