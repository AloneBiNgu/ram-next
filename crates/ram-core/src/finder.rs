//! Player finder: which server a player is in.
//!
//! Upstream matched the target's headshot against each server's `playerTokens` through `thumbnails v1/batch`.
//! Roblox now returns `playerTokens: []` for every server (checked live 2026-12-11), so that method finds nobody.
//! What still works is presence (`POST presence.roblox.com/v1/presence/users`): it names the place and JobId when the
//! asking account may see them (friends, or the player's privacy allows joining); signed out it never does
//! (checked live: `gameId: null`). The server page scan then only fills in players/ping for the table.

use std::sync::atomic::AtomicBool;

use serde::Serialize;

use crate::{AppResult, presence::IN_GAME, roblox::Client, servers::Server};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Found {
    /// Joinable by JobId. `server` is set when the public server scan saw that JobId.
    InGame {
        place_id: u64,
        job_id: String,
        server: Option<Server>,
    },
    /// Playing, but Roblox does not tell this account where (privacy, or not friends).
    Hidden,
    /// Offline, on the website or in Studio.
    NotInGame,
}

impl Client {
    /// Finds `user` (name or id) through presence as seen by the account owning `cookie`, then scans up to `pages`
    /// public server pages of that place for the JobId, calling `progress(page)` after each; `cancel` stops it.
    pub async fn find_player(
        &self,
        cookie: &str,
        user: &str,
        pages: u32,
        cancel: &AtomicBool,
        mut progress: impl FnMut(u32),
    ) -> AppResult<Found> {
        let user = user.trim();
        let id = match user.parse() {
            Ok(id) => id,
            Err(_) => self.user_id_by_name(user).await?,
        };
        let Some(p) = self.presences(Some(cookie), &[id]).await?.into_iter().next() else {
            return Ok(Found::NotInGame);
        };
        if p.user_presence_type != IN_GAME {
            return Ok(Found::NotInGame);
        }
        let (Some(place_id), Some(job_id)) = (p.place_id, p.game_id.filter(|g| !g.is_empty())) else {
            return Ok(Found::Hidden);
        };
        let mut server = None;
        self.scan_servers(place_id, pages, false, cancel, |n, data| {
            server = data.into_iter().find(|s| s.id == job_id);
            progress(n);
            server.is_none()
        })
        .await?;
        Ok(Found::InGame {
            place_id,
            job_id,
            server,
        })
    }
}
