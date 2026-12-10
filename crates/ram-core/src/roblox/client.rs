use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    sync::{Mutex, MutexGuard},
    time::Duration,
};

use reqwest::{
    Method, Response, StatusCode,
    header::{COOKIE, HeaderValue, REFERER, RETRY_AFTER},
};
use serde::de::DeserializeOwned;

use crate::AppError;

/// Current desktop Chrome on Windows; Roblox serves some endpoints differently to unknown agents.
pub const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36";
const TIMEOUT: Duration = Duration::from_secs(15);
const CSRF: &str = "x-csrf-token";

/// Service base URLs (no trailing slash); tests point every one at a mock server.
#[derive(Debug, Clone)]
pub struct Urls {
    pub users: String,
    pub economy: String,
    pub thumbnails: String,
    pub apis: String,
    pub auth: String,
    pub games: String,
    pub gamejoin: String,
    pub develop: String,
    pub avatar: String,
    pub presence: String,
    pub accountsettings: String,
    pub groups: String,
    pub inventory: String,
}

impl Default for Urls {
    fn default() -> Self {
        Self {
            users: "https://users.roblox.com".into(),
            economy: "https://economy.roblox.com".into(),
            thumbnails: "https://thumbnails.roblox.com".into(),
            apis: "https://apis.roblox.com".into(),
            auth: "https://auth.roblox.com".into(),
            games: "https://games.roblox.com".into(),
            gamejoin: "https://gamejoin.roblox.com".into(),
            develop: "https://develop.roblox.com".into(),
            avatar: "https://avatar.roblox.com".into(),
            presence: "https://presence.roblox.com".into(),
            accountsettings: "https://accountsettings.roblox.com".into(),
            groups: "https://groups.roblox.com".into(),
            inventory: "https://inventory.roblox.com".into(),
        }
    }
}

impl Urls {
    /// Every service on one base URL.
    pub fn all(base: &str) -> Self {
        let b = base.trim_end_matches('/').to_owned();
        Self {
            users: b.clone(),
            economy: b.clone(),
            thumbnails: b.clone(),
            apis: b.clone(),
            auth: b.clone(),
            games: b.clone(),
            gamejoin: b.clone(),
            develop: b.clone(),
            avatar: b.clone(),
            presence: b.clone(),
            accountsettings: b.clone(),
            groups: b.clone(),
            inventory: b,
        }
    }
}

/// Typed failures; none of them ever carries the cookie.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RobloxError {
    #[error("the cookie is invalid or expired")]
    CookieInvalid,
    #[error("rate limited by Roblox")]
    RateLimited { retry_after: Option<u64> },
    #[error("network error: {0}")]
    Network(String),
    #[error("Roblox answered HTTP {status}")]
    Roblox { status: u16 },
}

impl From<RobloxError> for AppError {
    fn from(e: RobloxError) -> Self {
        let code = match e {
            RobloxError::CookieInvalid => "cookie_invalid",
            RobloxError::RateLimited { .. } => "rate_limited",
            RobloxError::Network(_) => "network",
            RobloxError::Roblox { .. } => "roblox_error",
        };
        AppError::new(code, e.to_string())
    }
}

pub(crate) fn network(e: reqwest::Error) -> RobloxError {
    // Without the URL: it never holds a cookie, but query strings are noise in a toast.
    RobloxError::Network(e.without_url().to_string())
}

pub struct Client {
    http: reqwest::Client,
    pub(crate) urls: Urls,
    /// CSRF token per cookie (keyed by a hash, so the map never holds a cookie). Memory only.
    csrf: Mutex<HashMap<u64, String>>,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field("urls", &self.urls)
            .finish_non_exhaustive()
    }
}

fn key(cookie: &str) -> u64 {
    let mut h = DefaultHasher::new();
    cookie.hash(&mut h);
    h.finish()
}

/// The `Cookie` header for a session; `tracker` adds the BrowserTrackerID cookie (`RBXEventTrackerV2`) some
/// apis.roblox.com services want with the session. Marked sensitive so it never shows in debug output.
fn session_cookie(cookie: &str, tracker: Option<&str>) -> Result<HeaderValue, RobloxError> {
    let jar = match tracker {
        Some(t) => format!(".ROBLOSECURITY={cookie}; RBXEventTrackerV2=browserid={t}"),
        None => format!(".ROBLOSECURITY={cookie}"),
    };
    let mut v = HeaderValue::from_str(&jar).map_err(|_| RobloxError::CookieInvalid)?;
    v.set_sensitive(true);
    Ok(v)
}

/// Installs the process-wide TLS provider. Call once at startup, before the first `Client::new`
/// (which panics without it). Later calls are no-ops.
pub fn install_crypto() {
    // ring is deprecated only for lacking post-quantum key exchange; aws-lc would need cmake/NASM to build.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
}

impl Client {
    pub fn new(urls: Urls) -> Self {
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .gzip(true)
            .timeout(TIMEOUT)
            .build()
            .expect("static reqwest config");
        Self {
            http,
            urls,
            csrf: Mutex::default(),
        }
    }

    fn csrf(&self) -> MutexGuard<'_, HashMap<u64, String>> {
        self.csrf.lock().unwrap_or_else(|e| e.into_inner())
    }

    async fn once(
        &self,
        cookie: Option<&str>,
        tracker: Option<&str>,
        method: &Method,
        url: &str,
        body: Option<&serde_json::Value>,
        referer: Option<&str>,
    ) -> Result<Response, RobloxError> {
        let mut req = self.http.request(method.clone(), url);
        if let Some(c) = cookie {
            req = req.header(COOKIE, session_cookie(c, tracker)?);
            if let Some(t) = self.csrf().get(&key(c)) {
                req = req.header(CSRF, t);
            }
        }
        if let Some(r) = referer {
            req = req.header(REFERER, r);
        }
        if let Some(b) = body {
            req = req.json(b);
        }
        req.send().await.map_err(network)
    }

    /// Sends a request. A 403 carrying `x-csrf-token` is retried once with that token, which is then cached.
    pub(crate) async fn send(
        &self,
        cookie: Option<&str>,
        method: Method,
        url: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<Response, RobloxError> {
        self.send_from(cookie, method, url, body, None).await
    }

    /// [`Self::send`] with a `Referer` (the auth ticket endpoint refuses requests without one).
    pub(crate) async fn send_from(
        &self,
        cookie: Option<&str>,
        method: Method,
        url: &str,
        body: Option<&serde_json::Value>,
        referer: Option<&str>,
    ) -> Result<Response, RobloxError> {
        check(self.send_raw(cookie, None, method, url, body, referer).await?)
    }

    /// Sends with the CSRF retry but without the status check, for callers that read Roblox's error body.
    /// `tracker` adds the account's BrowserTrackerID cookie.
    pub(crate) async fn send_raw(
        &self,
        cookie: Option<&str>,
        tracker: Option<&str>,
        method: Method,
        url: &str,
        body: Option<&serde_json::Value>,
        referer: Option<&str>,
    ) -> Result<Response, RobloxError> {
        let res = self.once(cookie, tracker, &method, url, body, referer).await?;
        if res.status() == StatusCode::FORBIDDEN
            && let Some(c) = cookie
            && let Some(token) = res.headers().get(CSRF).and_then(|v| v.to_str().ok())
        {
            self.csrf().insert(key(c), token.to_owned());
            return self.once(cookie, tracker, &method, url, body, referer).await;
        }
        Ok(res)
    }

    pub(crate) async fn json<T: DeserializeOwned>(
        &self,
        cookie: Option<&str>,
        method: Method,
        url: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<T, RobloxError> {
        self.send(cookie, method, url, body)
            .await?
            .json()
            .await
            .map_err(network)
    }

    /// Plain GET of a public URL (thumbnail images).
    pub async fn download(&self, url: &str) -> Result<Vec<u8>, RobloxError> {
        let res = self.send(None, Method::GET, url, None).await?;
        Ok(res.bytes().await.map_err(network)?.to_vec())
    }

    /// A fresh CSRF token for the cookie (upstream `Account.GetCSRFToken`, its "is this session alive" check): POST
    /// `auth.roblox.com/v1/authentication-ticket/` without a token; Roblox answers 403 + `x-csrf-token`. Any other
    /// answer means no session (upstream's rule). The token is cached for later calls.
    pub async fn csrf_token(&self, cookie: &str) -> Result<String, RobloxError> {
        let url = format!("{}/v1/authentication-ticket/", self.urls.auth);
        // Not `once`: it sends the cached token, and with a valid token Roblox would issue a launch ticket.
        let res = self
            .http
            .post(&url)
            .header(COOKIE, session_cookie(cookie, None)?)
            .header(REFERER, "https://www.roblox.com/")
            .send()
            .await
            .map_err(network)?;
        let token = res
            .headers()
            .get(CSRF)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default();
        match res.status() {
            StatusCode::FORBIDDEN if !token.is_empty() => {
                self.csrf().insert(key(cookie), token.to_owned());
                Ok(token.to_owned())
            }
            StatusCode::TOO_MANY_REQUESTS => Err(RobloxError::RateLimited {
                retry_after: retry_after(&res),
            }),
            _ => Err(RobloxError::CookieInvalid),
        }
    }

    /// The last CSRF token seen for the cookie, without asking Roblox.
    pub fn cached_csrf(&self, cookie: &str) -> Option<String> {
        self.csrf().get(&key(cookie)).cloned()
    }
}

/// Seconds in a numeric header.
fn secs(res: &Response, name: impl reqwest::header::AsHeaderName) -> Option<u64> {
    res.headers().get(name)?.to_str().ok()?.trim().parse().ok()
}

/// How long a 429 asks to wait. Roblox sends `retry-after: 5` even when the window (`x-ratelimit-reset`) has a minute
/// left (servers list, checked live 2026-12-11: `x-ratelimit-limit: 3;w=60`): wait for the later one.
pub(crate) fn retry_after(res: &Response) -> Option<u64> {
    secs(res, RETRY_AFTER).max(secs(res, "x-ratelimit-reset"))
}

fn check(res: Response) -> Result<Response, RobloxError> {
    match res.status() {
        s if s.is_success() => Ok(res),
        StatusCode::UNAUTHORIZED => Err(RobloxError::CookieInvalid),
        StatusCode::TOO_MANY_REQUESTS => Err(RobloxError::RateLimited {
            retry_after: retry_after(&res),
        }),
        s => Err(RobloxError::Roblox { status: s.as_u16() }),
    }
}
