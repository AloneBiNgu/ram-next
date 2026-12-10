use reqwest::Method;
use serde::Deserialize;

use super::{LaunchError, uri::encode};
use crate::roblox::Client;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Server {
    id: String,
    #[serde(default)]
    playing: u32,
    max_players: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    data: Vec<Server>,
    next_page_cursor: Option<String>,
}

impl Client {
    /// Upstream Shuffle JobId (`Utilities.GetRandomJobId`): a public server with a free slot, from up to `pages`
    /// pages of 100, at random or the emptiest one. No cookie needed.
    /// Docs: https://games.roblox.com/docs/json/v1 (`GET /v1/games/{placeId}/servers/{serverType}`), checked live 2026-12-11.
    pub async fn random_job(&self, place: u64, prefer_lowest: bool, pages: u32) -> Result<String, LaunchError> {
        let mut open = Vec::new();
        let mut cursor = String::new();
        for _ in 0..pages.max(1) {
            let url = format!(
                "{}/v1/games/{place}/servers/Public?sortOrder=Asc&limit=100&cursor={}",
                self.urls.games,
                encode(&cursor)
            );
            let page: Page = self.json(None, Method::GET, &url, None).await?;
            open.extend(page.data.into_iter().filter(|s| s.playing < s.max_players));
            match page.next_page_cursor {
                Some(c) if !c.is_empty() => cursor = c,
                _ => break,
            }
        }
        let pick = if prefer_lowest {
            open.into_iter().min_by_key(|s| s.playing)
        } else {
            let i = u32::from_le_bytes(crate::crypto::random::<4>()) as usize;
            let n = open.len().max(1);
            open.into_iter().nth(i % n)
        };
        pick.map(|s| s.id).ok_or(LaunchError::NoServers)
    }
}
