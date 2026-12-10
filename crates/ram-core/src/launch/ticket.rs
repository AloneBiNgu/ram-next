use reqwest::Method;
use serde_json::{Value, json};

use super::LaunchError;
use crate::{
    account::Secret,
    roblox::{Client, RobloxError},
};

/// Any www page works as Referer; without one the endpoint refuses (upstream sent a game page).
const REFERER: &str = "https://www.roblox.com/";

impl Client {
    /// One-time launch ticket for `cookie`.
    ///
    /// Same calls as the website's `GameLaunch.js` (2026-10, fixture cited in `uri.rs`): GET
    /// `auth.roblox.com/v1/client-assertion/`, then POST `/v1/authentication-ticket/` with that reply as the body
    /// (`{}` if the GET failed); the ticket is the `rbx-authentication-ticket` response header. The POST is
    /// CSRF-protected: the first 403 hands out `x-csrf-token` (handled by `send_from`).
    pub async fn auth_ticket(&self, cookie: &str) -> Result<Secret, LaunchError> {
        let assertion = format!("{}/v1/client-assertion/", self.urls.auth);
        let body = match self.json::<Value>(Some(cookie), Method::GET, &assertion, None).await {
            Ok(v) => v,
            Err(RobloxError::CookieInvalid) => return Err(RobloxError::CookieInvalid.into()),
            Err(_) => json!({}),
        };
        let url = format!("{}/v1/authentication-ticket/", self.urls.auth);
        let res = self
            .send_from(Some(cookie), Method::POST, &url, Some(&body), Some(REFERER))
            .await?;
        res.headers()
            .get("rbx-authentication-ticket")
            .and_then(|v| v.to_str().ok())
            .filter(|t| !t.is_empty())
            .map(Secret::new)
            .ok_or(LaunchError::NoTicket)
    }
}
