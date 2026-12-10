//! Local Web API (`ram_core::webapi`): the listener starts, moves or stops as `[webserver]` changes (no restart),
//! its status (`webapi://status`) and a request log (`webapi://request`, last 200) feed the Settings page, and
//! [`Host`] maps each method onto the store, launch, servers and utilities. Logs carry method, account id and status
//! only, never the query (password, cookie) or the body.

use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicU64, Ordering},
    },
};

use chrono::{TimeDelta, Utc};
use ram_core::{
    AppError, AppResult,
    account::{Account, Secret},
    launch::vip::JoinInput,
    paths,
    servers::Sort,
    utils::NamedUser,
    webapi::{
        self, Config, PASSWORD_MIN, Response, WebApiHost, password,
        server::{Handler, Server},
    },
};
use serde::Serialize;
use serde_json::{Map, Value};
use tauri::{AppHandle, Emitter, Manager, State, async_runtime::block_on};

use super::{
    accounts::{AccountsState, blocking},
    launch,
    roblox::{self, RobloxState, cookie_of},
    utils,
};
use crate::state::AppState;

const STATUS: &str = "webapi://status";
const REQUEST: &str = "webapi://request";
const LOG_MAX: usize = 200;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// One answered request, for the Settings page.
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    /// Increases by one per request since the app started (a stable key for the UI list).
    id: u64,
    at: i64,
    method: Option<&'static str>,
    account_id: Option<u64>,
    status: u16,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// `127.0.0.1:7963` (or `0.0.0.0:…`) while listening.
    listening: Option<String>,
    /// Why it is not listening although enabled (port in use…).
    error: Option<AppError>,
    has_password: bool,
    password_min: usize,
}

pub struct WebApiState {
    /// The listener with the port and interface it was started for.
    server: Mutex<Option<(Server, u16, bool)>>,
    error: Mutex<Option<AppError>>,
    password: Mutex<Option<Secret>>,
    log: Mutex<VecDeque<LogEntry>>,
    next_id: AtomicU64,
    attempted: Mutex<VecDeque<String>>,
}

impl WebApiState {
    pub fn load() -> Self {
        let password = password::load(&paths::webapi_password_path()).unwrap_or_else(|e| {
            eprintln!("webapi: password unreadable ({}); none set", e.code);
            None
        });
        Self {
            server: Mutex::default(),
            error: Mutex::default(),
            password: Mutex::new(password),
            log: Mutex::default(),
            attempted: Mutex::default(),
            next_id: AtomicU64::new(1),
        }
    }
}

fn status(st: &WebApiState) -> Status {
    Status {
        listening: lock(&st.server).as_ref().map(|(s, ..)| s.addr().to_string()),
        error: lock(&st.error).clone(),
        has_password: lock(&st.password).is_some(),
        password_min: PASSWORD_MIN,
    }
}

fn record(app: &AppHandle, res: &Response) {
    eprintln!("{}", res.log_line());
    let st = app.state::<WebApiState>();
    let entry = LogEntry {
        id: st.next_id.fetch_add(1, Ordering::Relaxed),
        at: Utc::now().timestamp(),
        method: res.method,
        account_id: res.account_id,
        status: res.status,
    };
    let mut log = lock(&st.log);
    log.push_front(entry.clone());
    log.truncate(LOG_MAX);
    drop(log);
    let _ = app.emit(REQUEST, entry);
}

/// Starts, restarts or stops the listener to match `[webserver]`, then tells the UI (`webapi://status`).
pub fn apply(app: &AppHandle) {
    let ws = app.state::<AppState>().settings().webserver.clone();
    let st = app.state::<WebApiState>();
    let want = ws.enabled.then_some((ws.port, ws.allow_external_connections));
    {
        let mut slot = lock(&st.server);
        if slot.as_ref().map(|(_, port, ext)| (*port, *ext)) == want {
            return;
        }
        if let Some((s, ..)) = slot.take() {
            s.stop();
            eprintln!("webapi: stopped");
        }
        *lock(&st.error) = None;
        if let Some((port, external)) = want {
            let a = app.clone();
            let handler: Arc<Handler> = Arc::new(move |req| {
                let res = webapi::handle(&req, &Host(a.clone()));
                record(&a, &res);
                res
            });
            match Server::start(port, external, handler) {
                Ok(s) => {
                    eprintln!("webapi: listening on {}", s.addr());
                    *slot = Some((s, port, external));
                }
                Err(e) => {
                    eprintln!("webapi: not started ({})", e.code);
                    *lock(&st.error) = Some(e);
                }
            }
        }
    }
    let _ = app.emit(STATUS, status(&st));
}

#[tauri::command]
pub fn webapi_status(state: State<'_, WebApiState>) -> AppResult<Status> {
    Ok(status(&state))
}

/// The last requests, newest first.
#[tauri::command]
pub fn webapi_log(state: State<'_, WebApiState>) -> AppResult<Vec<LogEntry>> {
    Ok(lock(&state.log).iter().cloned().collect())
}

/// Sets (at least [`PASSWORD_MIN`] characters) or removes (`None`) the password. It is never sent back.
#[tauri::command]
pub async fn webapi_set_password(app: AppHandle, password: Option<String>) -> AppResult<Status> {
    let saved = password.clone();
    blocking(move || password::save(&paths::webapi_password_path(), saved.as_deref())).await?;
    let st = app.state::<WebApiState>();
    *lock(&st.password) = password.map(Secret::new);
    let s = status(&st);
    let _ = app.emit(STATUS, s.clone());
    Ok(s)
}

/// The app as the Web API sees it. Runs on the listener's connection threads, so async work is blocked on.
struct Host(AppHandle);

impl Host {
    fn accounts_state(&self) -> State<'_, AccountsState> {
        self.0.state::<AccountsState>()
    }

    fn client(&self) -> Arc<ram_core::roblox::Client> {
        self.0.state::<RobloxState>().0.clone()
    }
}

impl WebApiHost for Host {
    fn config(&self) -> Config {
        Config {
            settings: self.0.state::<AppState>().settings().webserver.clone(),
            password: lock(&self.0.state::<WebApiState>().password).clone(),
        }
    }

    fn accounts(&self) -> AppResult<Vec<Account>> {
        self.accounts_state().with_open(|s| Ok(s.list().to_vec()))
    }

    fn csrf_token(&self, id: u64) -> AppResult<String> {
        let accounts = self.accounts_state();
        let cookie = cookie_of(&accounts, id)?;
        let token = block_on(self.client().csrf_token(cookie.expose()))?;
        // A live session counts as a use (upstream set LastUse here); at most once a minute, so polling scripts do
        // not repaint the accounts table on every call.
        let stale = accounts.with_open(|s| {
            Ok(s.get(id)
                .is_some_and(|a| a.last_use.is_none_or(|t| Utc::now() - t > TimeDelta::minutes(1))))
        })?;
        if stale {
            accounts.edit(&self.0, |s| {
                if let Some(a) = s.get_mut(id) {
                    a.last_use = Some(Utc::now());
                }
                Ok(())
            })?;
        }
        Ok(token)
    }

    fn cached_csrf(&self, cookie: &str) -> Option<String> {
        self.client().cached_csrf(cookie)
    }

    fn import_cookie(&self, cookie: &str) -> AppResult<()> {
        block_on(roblox::add_cookie(&self.0, cookie))
    }

    fn launch(&self, id: u64, target: JoinInput) -> AppResult<()> {
        block_on(launch::join(&self.0, vec![id], target))
    }

    fn user_id(&self, name: &str) -> AppResult<u64> {
        Ok(block_on(self.client().user_id_by_name(name))?)
    }

    fn edit(&self, id: u64, f: &mut dyn FnMut(&mut Account)) -> AppResult<()> {
        self.accounts_state().edit(&self.0, |s| {
            f(s.get_mut(id)
                .ok_or_else(|| AppError::new("account_not_found", id.to_string()))?);
            Ok(())
        })
    }

    fn set_blocked(&self, id: u64, user: u64, block: bool) -> AppResult<()> {
        let (cookie, tracker) = utils::session(&self.0, id)?;
        block_on(self.client().set_blocked(cookie.expose(), &tracker, user, block))
    }

    fn blocked(&self, id: u64) -> AppResult<Vec<NamedUser>> {
        Ok(block_on(utils::blocked(&self.0, id))?.users)
    }

    fn unblock_everyone(&self, id: u64) -> AppResult<()> {
        utils::unblock_all_background(&self.0, id)
    }

    fn set_server(&self, id: u64, place: u64, job: &str) -> AppResult<String> {
        let cookie = cookie_of(&self.accounts_state(), id)?;
        block_on(self.client().set_server(cookie.expose(), place, job))
    }

    fn servers(&self, place: u64) -> AppResult<Vec<String>> {
        let page = block_on(self.client().list_servers(place, Sort::Desc, true, ""))?;
        Ok(page.data.into_iter().filter(|s| s.has_room()).map(|s| s.id).collect())
    }

    fn set_avatar(&self, id: u64, avatar: &Map<String, Value>) -> AppResult<Vec<u64>> {
        let cookie = cookie_of(&self.accounts_state(), id)?;
        block_on(self.client().set_avatar(cookie.expose(), avatar))
    }

    fn attempted_joins(&self) -> &Mutex<VecDeque<String>> {
        &self.0.state::<WebApiState>().inner().attempted
    }
}
