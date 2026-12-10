//! Roblox presence: online, in game, in Studio (upstream `Classes/Presence.cs`).
//!
//! `POST presence.roblox.com/v1/presence/users {userIds}` → `{userPresences: [{userPresenceType, lastLocation,
//! placeId, rootPlaceId, gameId, universeId, userId}]}` (legacy docs `presence/v1.json`, checked live 2026-12-11).
//! Live limits: at most 50 ids per request (51 → 400 `{"errors":[{"code":3,"message":"Too many User Ids..."}]}`),
//! `x-ratelimit-limit: 60;w=60`. It answers signed out, but then hides where a user plays; with a cookie it shows
//! what that account may see (its own presence, friends, users whose privacy allows it).

use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::roblox::{Client, RobloxError};

/// Most user ids one presence request takes (checked live 2026-12-11).
pub const BATCH: usize = 50;

/// 0 offline, 1 online (website/app), 2 in game, 3 in Studio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Presence {
    pub user_id: u64,
    pub user_presence_type: u8,
    #[serde(default)]
    pub last_location: Option<String>,
    #[serde(default)]
    pub place_id: Option<u64>,
    #[serde(default)]
    pub game_id: Option<String>,
}

pub const IN_GAME: u8 = 2;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Presences {
    #[serde(default)]
    user_presences: Vec<Presence>,
}

impl Client {
    /// Presence of `ids`, [`BATCH`] per request, as the account owning `cookie` sees it (`None` = signed out).
    pub async fn presences(&self, cookie: Option<&str>, ids: &[u64]) -> Result<Vec<Presence>, RobloxError> {
        let url = format!("{}/v1/presence/users", self.urls.presence);
        let mut out = Vec::with_capacity(ids.len());
        for chunk in ids.chunks(BATCH) {
            let body = json!({ "userIds": chunk });
            let reply: Presences = self.json(cookie, Method::POST, &url, Some(&body)).await?;
            out.extend(reply.user_presences);
        }
        Ok(out)
    }
}
