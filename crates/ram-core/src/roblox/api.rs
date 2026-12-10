//! Endpoints, checked on 2026-12-11 against Roblox's API docs and live unauthenticated responses.

use std::collections::HashMap;

use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{Client, RobloxError};

/// Most ids the thumbnails API takes per request (upstream batches by 100 as well).
const HEADSHOT_BATCH: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub id: u64,
    pub name: String,
    pub display_name: String,
}

/// What `enterCode` says about the device asking to log in; shown to the user before `validateCode`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickLoginInfo {
    #[serde(default)]
    pub device_info: Option<String>,
    #[serde(default)]
    pub location: Option<String>,
}

#[derive(Deserialize)]
struct Robux {
    robux: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Thumb {
    target_id: u64,
    state: String,
    image_url: Option<String>,
}

#[derive(Deserialize)]
struct Data<T> {
    data: Vec<T>,
}

impl Client {
    /// Who the cookie belongs to; 401 = `CookieInvalid`. This is the cookie validity check.
    /// Docs: https://users.roblox.com/docs/json/v1 (`AuthenticatedGetUserResponse` = `{id, name, displayName}`).
    pub async fn authenticated_user(&self, cookie: &str) -> Result<User, RobloxError> {
        let url = format!("{}/v1/users/authenticated", self.urls.users);
        self.json(Some(cookie), Method::GET, &url, None).await
    }

    /// Robux of the cookie's user.
    /// Docs: https://economy.roblox.com/docs/json/v1 (`GET /v1/user/currency` → `{robux}`).
    pub async fn robux(&self, cookie: &str) -> Result<i64, RobloxError> {
        let url = format!("{}/v1/user/currency", self.urls.economy);
        Ok(self.json::<Robux>(Some(cookie), Method::GET, &url, None).await?.robux)
    }

    /// 150x150 PNG headshot URLs by user id, in batches of 100; ids still rendering are left out. No cookie needed.
    /// Docs: https://thumbnails.roblox.com/docs/json/v1 (`GET /v1/users/avatar-headshot` → `{data: [{targetId, state, imageUrl}]}`).
    pub async fn headshots(&self, ids: &[u64]) -> Result<HashMap<u64, String>, RobloxError> {
        self.thumbnails("v1/users/avatar-headshot", "userIds", ids).await
    }

    /// 150x150 PNG URLs from a thumbnails list endpoint (`path` + `?{param}=1,2,…`), batches of 100; still-rendering ids
    /// are left out. Also `v1/games/icons?universeIds=` and `v1/users/outfits?userOutfitIds=` (both checked live 2026-12-11).
    pub async fn thumbnails(&self, path: &str, param: &str, ids: &[u64]) -> Result<HashMap<u64, String>, RobloxError> {
        let mut out = HashMap::with_capacity(ids.len());
        for chunk in ids.chunks(HEADSHOT_BATCH) {
            let csv = chunk.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
            let url = format!(
                "{}/{path}?{param}={csv}&size=150x150&format=Png&isCircular=false",
                self.urls.thumbnails
            );
            let page: Data<Thumb> = self.json(None, Method::GET, &url, None).await?;
            out.extend(
                page.data
                    .into_iter()
                    .filter(|t| t.state == "Completed")
                    .filter_map(|t| Some((t.target_id, t.image_url?))),
            );
        }
        Ok(out)
    }

    /// Quick Log In step 1: claims the 6-character code shown on the other device.
    /// Path from upstream `Account.QuickLogIn`; live POST answers 403 + `x-csrf-token`, then 401 without a cookie.
    pub async fn quick_login_enter(&self, cookie: &str, code: &str) -> Result<QuickLoginInfo, RobloxError> {
        let url = format!("{}/auth-token-service/v1/login/enterCode", self.urls.apis);
        self.json(Some(cookie), Method::POST, &url, Some(&json!({ "code": code })))
            .await
    }

    /// Quick Log In step 2: approves the code, logging the other device in as this account.
    pub async fn quick_login_validate(&self, cookie: &str, code: &str) -> Result<(), RobloxError> {
        let url = format!("{}/auth-token-service/v1/login/validateCode", self.urls.apis);
        self.send(Some(cookie), Method::POST, &url, Some(&json!({ "code": code })))
            .await?;
        Ok(())
    }
}
