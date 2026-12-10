//! Roblox login and "open browser as this account" windows.
//!
//! Each window runs remote roblox.com content in its own WebView2 profile under `data/webview/<label>`, which
//! is deleted when the window closes. No capability lists these labels and Tauri rejects IPC from remote
//! origins without a `remote` capability, so the page cannot call any command.

use std::{fs, path::PathBuf, time::Duration};

use ram_core::{AppError, AppResult, account::Secret, paths};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

use super::{
    accounts::{AccountsState, blocking, flush_async},
    roblox::{RobloxState, identify, upsert_user},
};
use crate::state::AppState;

const LOGIN_URL: &str = "https://www.roblox.com/login";
const HOME_URL: &str = "https://www.roblox.com/home";
const COOKIE_URL: &str = "https://www.roblox.com";
const SESSION: &str = ".ROBLOSECURITY";
const POLL: Duration = Duration::from_secs(1);

#[derive(Deserialize)]
pub struct Prefill {
    username: String,
    password: String,
}

/// `login://added`: a login window captured a valid cookie.
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Added {
    label: String,
    user_id: u64,
    username: String,
    added: bool,
}

/// `login://closed`: the window is gone (logged in or cancelled); bulk import opens the next one on this.
#[derive(Serialize, Clone)]
struct Closed {
    label: String,
}

/// Removes a webview profile. WebView2 keeps files locked until its browser process exits, so retry a while.
fn wipe(dir: PathBuf) {
    std::thread::spawn(move || {
        for _ in 0..40 {
            match fs::remove_dir_all(&dir) {
                Ok(()) => return,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
                Err(_) => std::thread::sleep(Duration::from_millis(250)),
            }
        }
        eprintln!("webview profile left behind: {}", dir.display());
    });
}

/// Deletes profiles a crash left behind. Runs at startup, before any window of ours exists.
pub fn sweep() {
    let _ = fs::remove_dir_all(paths::webview_dir());
}

/// Top-level navigations a login/browser window may make: Roblox itself and the captcha providers its login
/// can redirect through. Everything else (other sites, `localhost`, `tauri.localhost`, `file:`) is blocked.
/// Captcha iframes are subframes, which this filter does not see.
fn allowed(url: &Url) -> bool {
    const HOSTS: [&str; 4] = ["roblox.com", "arkoselabs.com", "funcaptcha.com", "hcaptcha.com"];
    if url.as_str() == "about:blank" {
        return true;
    }
    let Some(host) = url.host_str().filter(|_| url.scheme() == "https") else {
        return false;
    };
    HOSTS
        .iter()
        .any(|h| host == *h || host.strip_suffix(h).is_some_and(|sub| sub.ends_with('.')))
}

/// Opens `url` in a new window with a fresh profile that is wiped on close.
fn isolated(app: &AppHandle, kind: &str, title: &str, url: &str, init: Option<String>) -> AppResult<WebviewWindow> {
    let label = format!("{kind}-{}", uuid::Uuid::new_v4().simple());
    let dir = paths::webview_dir().join(&label);
    let url: Url = url.parse().expect("static url");
    let mut b = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
        .title(title)
        .inner_size(520.0, 760.0)
        .center()
        .data_directory(dir.clone())
        .on_navigation(allowed);
    if let Some(js) = init {
        b = b.initialization_script(js);
    }
    let w = b.build().map_err(|e| AppError::new("window", e.to_string()))?;
    let app = app.clone();
    w.on_window_event(move |e| {
        if let WindowEvent::Destroyed = e {
            wipe(dir.clone());
            let _ = app.emit("login://closed", Closed { label: label.clone() });
        }
    });
    Ok(w)
}

/// Fills the Roblox login form (React inputs need the native setter plus an `input` event). Never submits.
/// Selectors `#login-username` / `#login-password` are Roblox's React login form ids. Not re-checked live on
/// 2026-12-11 (www.roblox.com was unreachable from the build host); wrong ids only mean no prefill.
fn prefill_script(p: &Prefill) -> String {
    let user = serde_json::to_string(&p.username).expect("string encodes");
    let pass = serde_json::to_string(&p.password).expect("string encodes");
    format!(
        r##"(() => {{
  if (location.origin !== "https://www.roblox.com" || !location.pathname.toLowerCase().includes("/login")) return;
  const vals = [["#login-username", {user}], ["#login-password", {pass}]];
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
  const fill = () => {{
    const els = vals.map(([sel]) => document.querySelector(sel));
    if (els.some((el) => !el)) return false;
    els.forEach((el, i) => {{
      setter.call(el, vals[i][1]);
      el.dispatchEvent(new Event("input", {{ bubbles: true }}));
    }});
    return true;
  }};
  const start = () => {{
    if (fill()) return;
    const obs = new MutationObserver(() => fill() && obs.disconnect());
    obs.observe(document.documentElement, {{ childList: true, subtree: true }});
  }};
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", start);
  else start();
}})();"##
    )
}

/// Validates a captured cookie and upserts its account; the prefilled password is kept when settings allow
/// and the account has none yet.
async fn capture(app: &AppHandle, label: &str, cookie: Secret, password: Option<&str>) -> AppResult<()> {
    let client = app.state::<RobloxState>().0.clone();
    let user = identify(&client, cookie.expose()).await?;
    let save = app.state::<AppState>().settings().general.save_passwords;
    let state = app.state::<AccountsState>();
    let added = state.edit(app, |s| {
        let added = upsert_user(s, &user, cookie);
        if save
            && let Some(p) = password
            && let Some(a) = s.get_mut(user.id)
            && a.password.is_none()
        {
            a.password = Some(Secret::new(p));
        }
        Ok(added)
    })?;
    flush_async(app).await;
    let _ = app.emit(
        "login://added",
        Added {
            label: label.to_owned(),
            user_id: user.id,
            username: user.name,
            added,
        },
    );
    Ok(())
}

/// Watches the window's cookie jar until Roblox sets a session cookie that validates, then closes the window.
async fn watch(app: AppHandle, label: String, password: Option<String>) {
    let url: Url = COOKIE_URL.parse().expect("static url");
    let mut tried: Option<Secret> = None;
    loop {
        tokio::time::sleep(POLL).await;
        // Window closed by the user: nothing to capture.
        let Some(w) = app.get_webview_window(&label) else {
            return;
        };
        // On a blocking thread: WebView2's cookie call deadlocks on the main thread and blocks a worker.
        let (w2, u) = (w.clone(), url.clone());
        let Ok(cookies) = blocking(move || {
            w2.cookies_for_url(u)
                .map_err(|e| AppError::new("window", e.to_string()))
        })
        .await
        else {
            continue;
        };
        let Some(c) = cookies.iter().find(|c| c.name() == SESSION) else {
            continue;
        };
        if tried.as_ref().is_some_and(|t| t.expose() == c.value()) {
            continue;
        }
        let cookie = Secret::new(c.value());
        tried = Some(cookie.clone());
        match capture(&app, &label, cookie, password.as_deref()).await {
            Ok(()) => {
                let _ = w.close();
                return;
            }
            // A cookie Roblox already rejects (mid-login or stale): keep watching for the next one.
            Err(e) if e.code == "cookie_invalid" => {}
            Err(e) => {
                eprintln!("login capture: {e}");
                let _ = app.emit("login://failed", &e);
                let _ = w.close();
                return;
            }
        }
    }
}

/// Opens the Roblox login page in an isolated window. `id` prefills that account's username and saved password
/// (re-login); otherwise `prefill` (bulk user:pass). Returns the window label.
#[tauri::command]
pub async fn login_open(
    app: AppHandle,
    state: State<'_, AccountsState>,
    id: Option<u64>,
    prefill: Option<Prefill>,
) -> AppResult<String> {
    let prefill = match id {
        Some(id) => state.with_open(|s| {
            let a = s
                .get(id)
                .ok_or_else(|| AppError::new("account_not_found", id.to_string()))?;
            Ok(Some(Prefill {
                username: a.username.clone(),
                password: a.password.as_ref().map(|p| p.expose().to_owned()).unwrap_or_default(),
            }))
        })?,
        None => prefill,
    };
    let title = match &prefill {
        Some(p) => format!("Roblox · {}", p.username),
        None => "Roblox".into(),
    };
    let w = isolated(&app, "login", &title, LOGIN_URL, prefill.as_ref().map(prefill_script))?;
    let label = w.label().to_owned();
    let password = prefill.map(|p| p.password).filter(|p| !p.is_empty());
    tauri::async_runtime::spawn(watch(app.clone(), label.clone(), password));
    Ok(label)
}

/// Sets `.ROBLOSECURITY` for `.roblox.com` (every subdomain, as Roblox does) straight on WebView2's cookie
/// manager. Tauri's `set_cookie` cannot: the cookie crate strips the leading dot, which makes a host-only
/// `roblox.com` cookie that www and the API hosts never receive.
async fn set_session(w: &WebviewWindow, cookie: Secret) -> AppResult<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_2;
    use windows_core::{HSTRING, Interface};

    let (tx, rx) = tokio::sync::oneshot::channel();
    w.with_webview(move |wv| {
        // SAFETY: plain WebView2 COM calls on the UI thread that owns the controller.
        let r = unsafe {
            (|| {
                let mgr = wv
                    .controller()
                    .CoreWebView2()?
                    .cast::<ICoreWebView2_2>()?
                    .CookieManager()?;
                let c = mgr.CreateCookie(
                    &HSTRING::from(SESSION),
                    &HSTRING::from(cookie.expose()),
                    &HSTRING::from(".roblox.com"),
                    &HSTRING::from("/"),
                )?;
                c.SetIsSecure(true)?;
                c.SetIsHttpOnly(true)?;
                mgr.AddOrUpdateCookie(&c)
            })()
        };
        let _ = tx.send(r.map_err(|e| e.message()));
    })
    .map_err(|e| AppError::new("window", e.to_string()))?;
    rx.await
        .map_err(|e| AppError::new("window", e.to_string()))?
        .map_err(|e| AppError::new("window", e))
}

/// Opens roblox.com signed in as the account, in an isolated window.
#[tauri::command]
pub async fn browser_open(app: AppHandle, state: State<'_, AccountsState>, id: u64) -> AppResult<()> {
    open_as(&app, &state, id, HOME_URL).await
}

/// Opens `url` (a roblox.com page) signed in as account `id`, in an isolated window.
pub(crate) async fn open_as(app: &AppHandle, state: &AccountsState, id: u64, url: &str) -> AppResult<()> {
    let (cookie, name) = state.with_open(|s| {
        s.get(id)
            .map(|a| (a.cookie.clone(), a.username.clone()))
            .ok_or_else(|| AppError::new("account_not_found", id.to_string()))
    })?;
    let w = isolated(app, "browser", &format!("Roblox · {name}"), "about:blank", None)?;
    set_session(&w, cookie).await?;
    w.navigate(url.parse().map_err(|_| AppError::new("window", "bad url"))?)
        .map_err(|e| AppError::new("window", e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::allowed;

    #[test]
    fn only_roblox_and_captcha_hosts_over_https() {
        let ok = |u: &str| allowed(&u.parse().unwrap());
        for u in [
            "about:blank",
            "https://www.roblox.com/login",
            "https://roblox.com/",
            "https://auth.roblox.com/x",
            "https://roblox-api.arkoselabs.com/fc",
            "https://client-api.funcaptcha.com/",
        ] {
            assert!(ok(u), "{u}");
        }
        for u in [
            "http://www.roblox.com/",
            "https://evilroblox.com/",
            "https://roblox.com.evil.io/",
            "http://tauri.localhost/",
            "https://tauri.localhost/",
            "http://localhost:1420/",
            "file:///C:/x",
            "https://example.com/",
        ] {
            assert!(!ok(u), "{u}");
        }
    }
}
