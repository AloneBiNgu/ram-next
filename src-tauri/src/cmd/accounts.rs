use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use chrono::{DateTime, Utc};
use ram_core::{
    AppError, AppResult,
    account::{ALIAS_MAX, Account, DEFAULT_GROUP, DESCRIPTION_MAX, group_rank},
    import::{self, ImportReport},
    store::{MASTER_PASSWORD_MIN, MasterKey, Mode, Store},
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State, async_runtime::spawn_blocking};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_dialog::DialogExt;

const SAVE_DEBOUNCE: Duration = Duration::from_secs(2);
const CHANGED: &str = "accounts://changed";

enum Slot {
    Open(Store),
    Locked,
    /// Unreadable store file: never overwritten, every change is refused.
    Failed(AppError),
}

/// Runs slow or blocking work (Argon2, disk, WebView2 calls) off the async runtime's workers.
pub(crate) async fn blocking<T: Send + 'static>(f: impl FnOnce() -> AppResult<T> + Send + 'static) -> AppResult<T> {
    spawn_blocking(f)
        .await
        .map_err(|e| AppError::new("task", e.to_string()))?
}

pub struct AccountsState {
    path: PathBuf,
    slot: Mutex<Slot>,
    dirty: AtomicBool,
    save_gen: AtomicU64,
    /// The last removed batch, for undo.
    removed: Mutex<Vec<Account>>,
}

impl AccountsState {
    pub fn load(path: PathBuf) -> Self {
        let slot = match Store::open(&path, None) {
            Ok(s) => Slot::Open(s),
            Err(e) if e.code == "store_locked" => Slot::Locked,
            Err(e) => Slot::Failed(e),
        };
        Self {
            path,
            slot: Mutex::new(slot),
            dirty: AtomicBool::new(false),
            save_gen: AtomicU64::new(0),
            removed: Mutex::default(),
        }
    }

    fn slot(&self) -> MutexGuard<'_, Slot> {
        self.slot.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn with_open_mut<T>(&self, f: impl FnOnce(&mut Store) -> AppResult<T>) -> AppResult<T> {
        match &mut *self.slot() {
            Slot::Open(s) => f(s),
            Slot::Locked => Err(AppError::new("store_locked", "store is locked")),
            Slot::Failed(e) => Err(e.clone()),
        }
    }

    pub(crate) fn with_open<T>(&self, f: impl FnOnce(&Store) -> AppResult<T>) -> AppResult<T> {
        self.with_open_mut(|s| f(s))
    }

    /// A copy of every account (errors when the store is locked or failed).
    pub(crate) fn list(&self) -> AppResult<Vec<Account>> {
        self.with_open(|s| Ok(s.list().to_vec()))
    }

    /// Applies `f` to the open store, tells every window and schedules a debounced save.
    pub(crate) fn edit<T>(&self, app: &AppHandle, f: impl FnOnce(&mut Store) -> AppResult<T>) -> AppResult<T> {
        let (out, rows) = self.with_open_mut(|s| Ok((f(s)?, rows(s))))?;
        self.dirty.store(true, Ordering::SeqCst);
        let _ = app.emit(CHANGED, &rows);
        let generation = self.save_gen.fetch_add(1, Ordering::SeqCst) + 1;
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(SAVE_DEBOUNCE);
            let state = app.state::<AccountsState>();
            if state.save_gen.load(Ordering::SeqCst) == generation {
                state.flush(&app);
            }
        });
        Ok(out)
    }

    /// Saves now if anything changed; a failure stays dirty and is reported to the UI.
    pub fn flush(&self, app: &AppHandle) {
        if !self.dirty.swap(false, Ordering::SeqCst) {
            return;
        }
        if let Err(e) = self.with_open(|s| s.save()) {
            self.dirty.store(true, Ordering::SeqCst);
            eprintln!("accounts save: {e}");
            let _ = app.emit("accounts://save-failed", &e);
        }
    }
}

/// `flush` (DPAPI/Argon2 + disk) from async code, on a blocking thread.
pub(crate) async fn flush_async(app: &AppHandle) {
    let app = app.clone();
    let _ = blocking(move || {
        app.state::<AccountsState>().flush(&app);
        Ok(())
    })
    .await;
}

/// What the UI sees of an account: never the cookie or password.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountRow {
    user_id: u64,
    username: String,
    display_name: Option<String>,
    alias: String,
    description: String,
    group: String,
    group_title: String,
    group_rank: u32,
    fields: BTreeMap<String, String>,
    last_use: Option<DateTime<Utc>>,
    valid: bool,
    robux: Option<i64>,
    order: u32,
    has_password: bool,
}

fn rows(store: &Store) -> Vec<AccountRow> {
    store
        .list()
        .iter()
        .map(|a| {
            let (rank, title) = group_rank(&a.group);
            AccountRow {
                user_id: a.user_id,
                username: a.username.clone(),
                display_name: a.display_name.clone(),
                alias: a.alias.clone(),
                description: a.description.clone(),
                group: a.group.clone(),
                group_title: title.to_owned(),
                group_rank: rank,
                fields: a.fields.clone(),
                last_use: a.last_use,
                valid: a.valid,
                robux: a.robux,
                order: a.order,
                has_password: a.password.is_some(),
            }
        })
        .collect()
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StoreState {
    Open,
    Locked,
    Failed,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreStatus {
    state: StoreState,
    mode: Option<Mode>,
    error: Option<AppError>,
    path: PathBuf,
    password_min: usize,
}

fn status(state: &AccountsState) -> StoreStatus {
    let (s, mode, error) = match &*state.slot() {
        Slot::Open(store) => (StoreState::Open, Some(store.mode()), None),
        Slot::Locked => (StoreState::Locked, Some(Mode::Password), None),
        Slot::Failed(e) => (StoreState::Failed, None, Some(e.clone())),
    };
    StoreStatus {
        state: s,
        mode,
        error,
        path: state.path.clone(),
        password_min: MASTER_PASSWORD_MIN,
    }
}

fn group_name(group: &str) -> String {
    let g = group.trim();
    if g.is_empty() { DEFAULT_GROUP.into() } else { g.into() }
}

#[tauri::command]
pub fn store_status(state: State<'_, AccountsState>) -> AppResult<StoreStatus> {
    Ok(status(&state))
}

#[tauri::command]
pub async fn store_unlock(app: AppHandle, state: State<'_, AccountsState>, password: String) -> AppResult<StoreStatus> {
    if !matches!(*state.slot(), Slot::Locked) {
        return Ok(status(&state));
    }
    let path = state.path.clone();
    let store = blocking(move || Store::open(&path, Some(&password))).await?;
    let list = rows(&store);
    {
        let mut slot = state.slot();
        // Another unlock may have won the race; keep the store it opened.
        if matches!(*slot, Slot::Locked) {
            *slot = Slot::Open(store);
        }
    }
    let _ = app.emit(CHANGED, &list);
    Ok(status(&state))
}

/// Set, change or remove the master password. In password mode `current` must match.
#[tauri::command]
pub async fn store_set_mode(
    state: State<'_, AccountsState>,
    mode: Mode,
    password: Option<String>,
    current: Option<String>,
) -> AppResult<StoreStatus> {
    // Key work happens outside the lock: clone the current key, check, derive, then swap in.
    let master = state.with_open(|s| Ok(s.master().cloned()))?;
    let next = blocking(move || {
        if let Some(m) = master
            && !current.as_deref().is_some_and(|c| m.matches(c))
        {
            return Err(AppError::new("store_wrong_password", "current password is wrong"));
        }
        match mode {
            Mode::Dpapi => Ok(None),
            Mode::Password => MasterKey::derive(password.as_deref().unwrap_or_default()).map(Some),
        }
    })
    .await?;
    state.with_open_mut(|s| {
        s.set_mode(next);
        // Protection changes are written at once, not debounced.
        s.save()
    })?;
    Ok(status(&state))
}

#[tauri::command]
pub fn accounts_list(state: State<'_, AccountsState>) -> AppResult<Vec<AccountRow>> {
    state.with_open(|s| Ok(rows(s)))
}

#[derive(Deserialize)]
pub struct AccountPatch {
    alias: Option<String>,
    description: Option<String>,
    group: Option<String>,
    fields: Option<BTreeMap<String, String>>,
}

#[tauri::command]
pub fn accounts_update(app: AppHandle, state: State<'_, AccountsState>, id: u64, patch: AccountPatch) -> AppResult<()> {
    if patch.alias.as_ref().is_some_and(|a| a.chars().count() > ALIAS_MAX) {
        return Err(AppError::new(
            "alias_too_long",
            format!("alias is longer than {ALIAS_MAX} characters"),
        ));
    }
    if patch
        .description
        .as_ref()
        .is_some_and(|d| d.chars().count() > DESCRIPTION_MAX)
    {
        return Err(AppError::new(
            "description_too_long",
            format!("description is longer than {DESCRIPTION_MAX} characters"),
        ));
    }
    state.edit(&app, |s| {
        let a = s
            .get_mut(id)
            .ok_or_else(|| AppError::new("account_not_found", id.to_string()))?;
        if let Some(v) = patch.alias {
            a.alias = v.trim().to_owned();
        }
        if let Some(v) = patch.description {
            a.description = v;
        }
        if let Some(v) = patch.group {
            a.group = group_name(&v);
        }
        if let Some(v) = patch.fields {
            a.fields = v;
        }
        Ok(())
    })
}

#[tauri::command]
pub fn accounts_set_group(
    app: AppHandle,
    state: State<'_, AccountsState>,
    ids: Vec<u64>,
    group: String,
) -> AppResult<()> {
    state.edit(&app, |s| {
        s.set_group(&ids, &group_name(&group));
        Ok(())
    })
}

#[tauri::command]
pub fn accounts_reorder(app: AppHandle, state: State<'_, AccountsState>, ids: Vec<u64>) -> AppResult<()> {
    state.edit(&app, |s| {
        s.reorder(&ids);
        Ok(())
    })
}

/// Removes accounts; the batch is kept in memory for `accounts_restore_removed`.
#[tauri::command]
pub fn accounts_remove(app: AppHandle, state: State<'_, AccountsState>, ids: Vec<u64>) -> AppResult<u32> {
    let removed = state.edit(&app, |s| {
        Ok(ids.iter().filter_map(|&id| s.remove(id)).collect::<Vec<_>>())
    })?;
    let n = removed.len() as u32;
    *state.removed.lock().unwrap_or_else(|e| e.into_inner()) = removed;
    Ok(n)
}

/// Puts the last removed batch back at its old positions.
#[tauri::command]
pub fn accounts_restore_removed(app: AppHandle, state: State<'_, AccountsState>) -> AppResult<u32> {
    let removed = std::mem::take(&mut *state.removed.lock().unwrap_or_else(|e| e.into_inner()));
    let n = removed.len() as u32;
    state.edit(&app, |s| {
        let mut ids: Vec<u64> = s.list().iter().map(|a| a.user_id).collect();
        // Ascending old order, so each insert lands where it was.
        let mut back = removed;
        back.sort_by_key(|a| a.order);
        for a in back {
            ids.insert((a.order as usize).min(ids.len()), a.user_id);
            s.upsert(a);
        }
        s.reorder(&ids);
        Ok(())
    })?;
    Ok(n)
}

#[tauri::command]
pub async fn accounts_pick_upstream_file(app: AppHandle) -> AppResult<Option<PathBuf>> {
    let Some(picked) = app
        .dialog()
        .file()
        .add_filter("AccountData.json", &["json"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    picked
        .into_path()
        .map(Some)
        .map_err(|e| AppError::new("dialog", e.to_string()))
}

/// Imports upstream `AccountData.json`. `import_needs_password` means the file has a RAMHeader.
#[tauri::command]
pub async fn accounts_import_upstream(
    app: AppHandle,
    state: State<'_, AccountsState>,
    path: PathBuf,
    password: Option<String>,
) -> AppResult<ImportReport> {
    let incoming = blocking(move || import::decode(&std::fs::read(&path)?, password.as_deref())).await?;
    let report = state.edit(&app, |s| Ok(import::merge(s, incoming)))?;
    flush_async(&app).await;
    Ok(report)
}

#[tauri::command]
pub fn accounts_copy_cookie(app: AppHandle, state: State<'_, AccountsState>, id: u64) -> AppResult<()> {
    let cookie = state.with_open(|s| {
        s.get(id)
            .map(|a| a.cookie.expose().to_owned())
            .ok_or_else(|| AppError::new("account_not_found", id.to_string()))
    })?;
    app.clipboard()
        .write_text(cookie)
        .map_err(|e| AppError::new("clipboard", e.to_string()))
}
