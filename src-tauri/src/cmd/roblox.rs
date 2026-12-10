//! Adding and refreshing accounts through the Roblox web API.

use std::{
    collections::HashMap,
    fs,
    sync::Arc,
    time::{Duration, SystemTime},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use ram_core::{
    AppError, AppResult,
    account::{Account, Secret},
    paths,
    roblox::{Client, QuickLoginInfo, RobloxError, Urls, User, cookie},
    store::Store,
};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tokio::{sync::Semaphore, task::JoinSet, time::sleep};

use super::accounts::{AccountsState, blocking, flush_async};

/// At most this many Roblox calls in flight, starts spaced out: a 100-cookie paste must not trip 429.
const CONCURRENCY: usize = 3;
const SPACING: Duration = Duration::from_millis(400);
const RETRY_CAP_S: u64 = 30;
const HEADSHOT_TTL: Duration = Duration::from_secs(24 * 3600);

/// The one Roblox client (shared connection pool and CSRF cache).
pub struct RobloxState(pub Arc<Client>);

impl RobloxState {
    pub fn new() -> Self {
        Self(Arc::new(Client::new(Urls::default())))
    }
}

/// Outcome of adding cookies. `invalid`/`failed` hold `#n` labels (n-th distinct pasted cookie), never cookies.
#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AddReport {
    added: u32,
    updated: u32,
    duplicates: u32,
    invalid: Vec<String>,
    failed: Vec<String>,
}

/// Outcome of a refresh; `invalid`/`failed` hold usernames.
#[derive(Serialize, Default)]
pub struct RefreshReport {
    updated: u32,
    invalid: Vec<String>,
    failed: Vec<String>,
}

/// Runs `f` over `items`, `CONCURRENCY` at a time, each start `spacing` after the previous; results in input order.
pub(crate) async fn limited<T, R, Fut>(items: Vec<T>, spacing: Duration, f: impl Fn(T) -> Fut) -> Vec<R>
where
    R: Send + 'static,
    Fut: Future<Output = R> + Send + 'static,
{
    let sem = Arc::new(Semaphore::new(CONCURRENCY));
    let mut set = JoinSet::new();
    for (i, item) in items.into_iter().enumerate() {
        let permit = sem.clone().acquire_owned().await.expect("semaphore is never closed");
        if i > 0 && !spacing.is_zero() {
            sleep(spacing).await;
        }
        let fut = f(item);
        set.spawn(async move {
            let _permit = permit;
            (i, fut.await)
        });
    }
    let mut out = set.join_all().await;
    out.sort_by_key(|r| r.0);
    out.into_iter().map(|r| r.1).collect()
}

/// `authenticated_user`, waiting out one 429.
pub(crate) async fn identify(client: &Client, cookie: &str) -> Result<User, RobloxError> {
    match client.authenticated_user(cookie).await {
        Err(RobloxError::RateLimited { retry_after }) => {
            sleep(Duration::from_secs(retry_after.unwrap_or(5).min(RETRY_CAP_S))).await;
            client.authenticated_user(cookie).await
        }
        r => r,
    }
}

/// What Roblox says about the account overrides ours; alias, group and fields stay.
fn set_identity(a: &mut Account, u: &User) {
    a.username.clone_from(&u.name);
    a.display_name = Some(u.display_name.clone());
    a.valid = true;
}

/// Adds the user or refreshes the existing account's identity and cookie. True = added.
pub(crate) fn upsert_user(s: &mut Store, u: &User, cookie: Secret) -> bool {
    if let Some(a) = s.get_mut(u.id) {
        a.cookie = cookie;
        set_identity(a, u);
        return false;
    }
    let mut a = Account::new(u.id, u.name.clone(), cookie);
    // Upstream's Account constructor sets LastUse, so a fresh account is not due for a cookie refresh.
    a.last_use = Some(chrono::Utc::now());
    set_identity(&mut a, u);
    s.upsert(a);
    true
}

pub(crate) fn cookie_of(state: &AccountsState, id: u64) -> AppResult<Secret> {
    state.with_open(|s| {
        s.get(id)
            .map(|a| a.cookie.clone())
            .ok_or_else(|| AppError::new("account_not_found", id.to_string()))
    })
}

/// Validates every `.ROBLOSECURITY` found in `text` and upserts the valid ones by user id.
#[tauri::command]
pub async fn accounts_add_cookies(
    app: AppHandle,
    state: State<'_, AccountsState>,
    roblox: State<'_, RobloxState>,
    text: String,
) -> AppResult<AddReport> {
    state.with_open(|_| Ok(()))?;
    let total = cookie::find_all(&text).count();
    let cookies: Vec<Secret> = cookie::extract(&text).into_iter().map(Secret::new).collect();
    let mut report = AddReport {
        duplicates: (total - cookies.len()) as u32,
        ..AddReport::default()
    };
    if cookies.is_empty() {
        return Ok(report);
    }
    let client = roblox.0.clone();
    let results = limited(cookies, SPACING, |c| {
        let client = client.clone();
        async move {
            let r = identify(&client, c.expose()).await;
            (c, r)
        }
    })
    .await;
    state.edit(&app, |s| {
        let mut seen = Vec::new();
        for (i, (c, r)) in results.into_iter().enumerate() {
            match r {
                Ok(u) if seen.contains(&u.id) => report.duplicates += 1,
                Ok(u) => {
                    seen.push(u.id);
                    if upsert_user(s, &u, c) {
                        report.added += 1;
                    } else {
                        report.updated += 1;
                    }
                }
                Err(RobloxError::CookieInvalid) => report.invalid.push(format!("#{}", i + 1)),
                Err(e) => report.failed.push(format!("#{} ({})", i + 1, AppError::from(e).code)),
            }
        }
        Ok(())
    })?;
    flush_async(&app).await;
    Ok(report)
}

/// Web API `ImportCookie`: validates one cookie and adds (or refreshes) its account, saved at once.
pub(crate) async fn add_cookie(app: &AppHandle, cookie: &str) -> AppResult<()> {
    let state = app.state::<AccountsState>();
    state.with_open(|_| Ok(()))?;
    let client = app.state::<RobloxState>().0.clone();
    let user = identify(&client, cookie).await?;
    state.edit(app, |s| {
        upsert_user(s, &user, Secret::new(cookie));
        Ok(())
    })?;
    flush_async(app).await;
    Ok(())
}

/// Re-reads identity, Robux and cookie validity; a 401 marks the account invalid.
#[tauri::command]
pub async fn accounts_refresh(
    app: AppHandle,
    state: State<'_, AccountsState>,
    roblox: State<'_, RobloxState>,
    ids: Vec<u64>,
) -> AppResult<RefreshReport> {
    let jobs: Vec<(u64, String, Secret)> = state.with_open(|s| {
        Ok(ids
            .iter()
            .filter_map(|&id| s.get(id).map(|a| (id, a.username.clone(), a.cookie.clone())))
            .collect())
    })?;
    let client = roblox.0.clone();
    let results = limited(jobs, SPACING, |(id, name, c)| {
        let client = client.clone();
        async move {
            let user = identify(&client, c.expose()).await;
            let robux = match user {
                Ok(_) => client.robux(c.expose()).await.ok(),
                Err(_) => None,
            };
            (id, name, user, robux)
        }
    })
    .await;
    let mut report = RefreshReport::default();
    state.edit(&app, |s| {
        for (id, name, user, robux) in results {
            let Some(a) = s.get_mut(id) else { continue };
            match user {
                Ok(u) => {
                    set_identity(a, &u);
                    a.robux = robux.or(a.robux);
                    report.updated += 1;
                }
                Err(RobloxError::CookieInvalid) => {
                    a.valid = false;
                    report.invalid.push(name);
                }
                Err(e) => report.failed.push(format!("{name} ({})", AppError::from(e).code)),
            }
        }
        Ok(())
    })?;
    Ok(report)
}

pub(crate) fn data_url(png: &[u8]) -> String {
    format!("data:image/png;base64,{}", STANDARD.encode(png))
}

/// Downloads thumbnail PNGs, `CONCURRENCY` at a time; failed downloads are logged and left out.
pub(crate) async fn downloads(client: &Arc<Client>, urls: HashMap<u64, String>) -> Vec<(u64, Vec<u8>)> {
    limited(
        urls.into_iter().collect(),
        Duration::ZERO,
        |(id, url): (u64, String)| {
            let client = client.clone();
            async move { (id, client.download(&url).await) }
        },
    )
    .await
    .into_iter()
    .filter_map(|(id, r)| {
        r.inspect_err(|e| eprintln!("thumbnail {id}: {e}"))
            .ok()
            .map(|png| (id, png))
    })
    .collect()
}

/// Thumbnail URLs → data URLs (the CSP allows no remote images). Failed downloads are left out: images are decoration.
pub(crate) async fn data_urls(client: &Arc<Client>, urls: HashMap<u64, String>) -> HashMap<u64, String> {
    downloads(client, urls)
        .await
        .into_iter()
        .map(|(id, png)| (id, data_url(&png)))
        .collect()
}

fn headshot_file(id: u64) -> std::path::PathBuf {
    paths::headshot_dir().join(format!("{id}.png"))
}

/// Headshots as data URLs. PNGs are cached in `data/cache/headshots/<id>.png` and refetched after 24 h;
/// a failed refetch falls back to the stale file. Ids without any image are left out (the UI shows initials).
#[tauri::command]
pub async fn accounts_headshots(roblox: State<'_, RobloxState>, ids: Vec<u64>) -> AppResult<HashMap<u64, String>> {
    // Fresh files straight from disk; the rest are stale or missing.
    let (mut out, stale) = blocking(move || {
        let mut out = HashMap::new();
        let mut stale = Vec::new();
        for id in ids {
            let path = headshot_file(id);
            let fresh = fs::metadata(&path)
                .and_then(|m| m.modified())
                .is_ok_and(|t| SystemTime::now().duration_since(t).unwrap_or_default() < HEADSHOT_TTL);
            match fresh.then(|| fs::read(&path)) {
                Some(Ok(b)) => {
                    out.insert(id, data_url(&b));
                }
                _ => stale.push(id),
            }
        }
        Ok((out, stale))
    })
    .await?;
    if stale.is_empty() {
        return Ok(out);
    }
    let client = roblox.0.clone();
    let got = match client.headshots(&stale).await {
        Ok(urls) => downloads(&client, urls).await,
        Err(e) => {
            eprintln!("headshots: {e}");
            Vec::new()
        }
    };
    // Cache the new PNGs; ids that got nothing fall back to their stale file.
    let fetched = blocking(move || {
        let mut out = HashMap::new();
        fs::create_dir_all(paths::headshot_dir())?;
        for (id, png) in got {
            if let Err(e) = fs::write(headshot_file(id), &png) {
                eprintln!("headshot cache {id}: {e}");
            }
            out.insert(id, data_url(&png));
        }
        for id in stale {
            if !out.contains_key(&id)
                && let Ok(b) = fs::read(headshot_file(id))
            {
                out.insert(id, data_url(&b));
            }
        }
        Ok(out)
    })
    .await?;
    out.extend(fetched);
    Ok(out)
}

/// Quick Log In. `confirm = false` claims the code and returns the requesting device for the user to check;
/// `confirm = true` approves it (upstream asks the same yes/no in between).
#[tauri::command]
pub async fn accounts_quick_login(
    state: State<'_, AccountsState>,
    roblox: State<'_, RobloxState>,
    id: u64,
    code: String,
    confirm: bool,
) -> AppResult<Option<QuickLoginInfo>> {
    let code = code.trim();
    if code.len() != 6 || !code.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(AppError::new("quick_login_code", "the code is 6 letters or digits"));
    }
    let cookie = cookie_of(&state, id)?;
    let client = &roblox.0;
    if confirm {
        client.quick_login_validate(cookie.expose(), code).await?;
        return Ok(None);
    }
    Ok(Some(client.quick_login_enter(cookie.expose(), code).await?))
}
