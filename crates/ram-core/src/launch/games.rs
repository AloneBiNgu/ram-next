//! Game names/icons, search, universes, and the recent and favourite game lists (`data/recent.json`, `data/favorites.json`).

use std::{fs, path::Path};

use reqwest::Method;
use serde::{Deserialize, Serialize};

use super::{LaunchError, uri::encode};
use crate::{AppResult, roblox::Client, roblox::RobloxError, servers::Page};

/// Most place pages read for one universe (100 places each).
const MAX_PLACE_PAGES: u32 = 10;
/// What games v1 answers signed out for many games instead of real details (checked live 2026-12-11).
const TITLE_UNAVAILABLE: &str = "[TITLE UNAVAILABLE]";

/// A game search result. `icon` is filled by the caller (a data URL); Roblox gives a CDN URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameCard {
    pub universe_id: u64,
    pub place_id: u64,
    pub name: String,
    pub creator: String,
    pub playing: u64,
    pub icon: Option<String>,
}

/// One place of a universe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub id: u64,
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameDetails {
    pub universe_id: u64,
    pub root_place_id: u64,
    pub name: String,
    pub creator: String,
    pub playing: u64,
    pub visits: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Omni {
    #[serde(default)]
    search_results: Vec<OmniGroup>,
    #[serde(default)]
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OmniGroup {
    #[serde(default)]
    content_group_type: String,
    #[serde(default)]
    contents: Vec<OmniGame>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OmniGame {
    universe_id: Option<u64>,
    root_place_id: Option<u64>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    creator_name: String,
    #[serde(default)]
    player_count: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UniverseOf {
    universe_id: Option<u64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlacePage {
    data: Vec<Place>,
    next_page_cursor: Option<String>,
}

#[derive(Deserialize)]
struct GamesV1 {
    data: Vec<GameV1>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GameV1 {
    id: u64,
    #[serde(default)]
    root_place_id: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    creator: Creator,
    #[serde(default)]
    playing: u64,
    #[serde(default)]
    visits: u64,
}

#[derive(Deserialize, Default)]
struct Creator {
    #[serde(default)]
    name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub place_id: u64,
    /// Empty when Roblox did not tell; the UI shows its own "Place <id>" label.
    #[serde(default)]
    pub name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct AssetDetails {
    name: String,
}

#[derive(Deserialize)]
struct Icons {
    data: Vec<Icon>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Icon {
    state: String,
    image_url: Option<String>,
}

impl Client {
    /// A place is an asset: its name without a cookie (upstream reads the same `v2/assets/{id}/details`;
    /// `games.roblox.com/v1/games` answers "[TITLE UNAVAILABLE]" signed out, checked 2026-12-11).
    pub async fn place_name(&self, place: u64) -> Result<String, LaunchError> {
        let url = format!("{}/v2/assets/{place}/details", self.urls.economy);
        Ok(self.json::<AssetDetails>(None, Method::GET, &url, None).await?.name)
    }

    /// 150x150 icon URL; `None` while Roblox is still rendering it.
    /// Docs: https://thumbnails.roblox.com/docs/json/v1 (`GET /v1/places/gameicons`).
    pub async fn place_icon(&self, place: u64) -> Result<Option<String>, LaunchError> {
        let url = format!(
            "{}/v1/places/gameicons?placeIds={place}&returnPolicy=PlaceHolder&size=150x150&format=Png&isCircular=false",
            self.urls.thumbnails
        );
        let icons: Icons = self.json(None, Method::GET, &url, None).await?;
        Ok(icons
            .data
            .into_iter()
            .find(|i| i.state == "Completed")
            .and_then(|i| i.image_url))
    }

    /// Game search, 40 per page; `cursor` is the previous page's `nextCursor`. No cookie needed. The old
    /// `games.roblox.com/v1/games/list` is gone; the website's search page calls `apis.roblox.com/search-api/omni-search`
    /// (checked live 2026-12-11: without `sessionId` it answers no results; `nextPageToken` pages).
    pub async fn search_games(&self, query: &str, cursor: &str) -> Result<Page<GameCard>, RobloxError> {
        let mut url = format!(
            "{}/search-api/omni-search?searchQuery={}&sessionId={}&pageType=all",
            self.urls.apis,
            encode(query.trim()),
            super::uri::join_attempt_id()
        );
        if !cursor.is_empty() {
            url += &format!("&pageToken={}", encode(cursor));
        }
        let omni: Omni = self.json(None, Method::GET, &url, None).await?;
        let data = omni
            .search_results
            .into_iter()
            .filter(|g| g.content_group_type == "Game")
            .flat_map(|g| g.contents)
            .filter_map(|c| {
                Some(GameCard {
                    universe_id: c.universe_id?,
                    place_id: c.root_place_id?,
                    name: c.name,
                    creator: c.creator_name,
                    playing: c.player_count,
                    icon: None,
                })
            })
            .collect();
        Ok(Page {
            data,
            next_cursor: omni.next_page_token.unwrap_or_default(),
        })
    }

    /// The universe a place belongs to; `None` for an unknown place.
    /// Endpoint `apis.roblox.com/universes/v1/places/{placeId}/universe` (checked live 2026-12-11: 1818 → 13058).
    pub async fn universe_of(&self, place: u64) -> Result<Option<u64>, RobloxError> {
        let url = format!("{}/universes/v1/places/{place}/universe", self.urls.apis);
        Ok(self
            .json::<UniverseOf>(None, Method::GET, &url, None)
            .await?
            .universe_id)
    }

    /// Every place of a universe (up to 1000), root place first as Roblox sorts them. No cookie needed.
    /// Endpoint `develop.roblox.com/v1/universes/{id}/places?sortOrder=Asc&limit=100&cursor=` (upstream; checked live 2026-12-11).
    pub async fn universe_places(&self, universe: u64) -> Result<Vec<Place>, RobloxError> {
        let mut out = Vec::new();
        let mut cursor = String::new();
        for _ in 0..MAX_PLACE_PAGES {
            let url = format!(
                "{}/v1/universes/{universe}/places?sortOrder=Asc&limit=100&cursor={}",
                self.urls.develop,
                encode(&cursor)
            );
            let page: PlacePage = self.json(None, Method::GET, &url, None).await?;
            out.extend(page.data);
            match page.next_page_cursor {
                Some(c) if !c.is_empty() => cursor = c,
                _ => break,
            }
        }
        Ok(out)
    }

    /// Name, creator, playing and visits of a universe; `None` when Roblox withholds them (signed out it answers
    /// `[TITLE UNAVAILABLE]` for many games, checked live 2026-12-11). Docs: https://games.roblox.com/docs/json/v1 (`GET /v1/games`).
    pub async fn game_details(&self, universe: u64) -> Result<Option<GameDetails>, RobloxError> {
        let url = format!("{}/v1/games?universeIds={universe}", self.urls.games);
        let games: GamesV1 = self.json(None, Method::GET, &url, None).await?;
        Ok(games
            .data
            .into_iter()
            .find(|g| g.id == universe && g.name != TITLE_UNAVAILABLE)
            .map(|g| GameDetails {
                universe_id: g.id,
                root_place_id: g.root_place_id,
                name: g.name,
                creator: g.creator.name,
                playing: g.playing,
                visits: g.visits,
            }))
    }
}

/// Moves `game` to the front, dropping its older entry and anything past `max` (upstream `MaxRecentGames`).
pub fn push_recent(list: &mut Vec<Game>, game: Game, max: usize) {
    list.retain(|g| g.place_id != game.place_id);
    list.insert(0, game);
    list.truncate(max.max(1));
}

/// Missing or unreadable file → empty list (these lists are a convenience, never worth an error dialog).
pub fn load(path: &Path) -> Vec<Game> {
    fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn save(path: &Path, list: &[Game]) -> AppResult<()> {
    crate::fsutil::write_atomic(path, &serde_json::to_vec_pretty(list).expect("games serialise"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(id: u64) -> Game {
        Game {
            place_id: id,
            name: format!("g{id}"),
        }
    }

    #[test]
    fn recent_is_newest_first_unique_and_capped() {
        let mut l = vec![];
        for id in [1, 2, 3, 2] {
            push_recent(&mut l, g(id), 3);
        }
        assert_eq!(l, vec![g(2), g(3), g(1)]);
        push_recent(&mut l, g(4), 3);
        assert_eq!(l, vec![g(4), g(2), g(3)]);
    }

    #[test]
    fn lists_round_trip_and_bad_files_are_empty() {
        let dir = std::env::temp_dir().join(format!("ram-core-games-{}", std::process::id()));
        let path = dir.join("recent.json");
        assert!(load(&path).is_empty());
        save(&path, &[g(1), g(2)]).unwrap();
        assert_eq!(load(&path), vec![g(1), g(2)]);
        fs::write(&path, "{broken").unwrap();
        assert!(load(&path).is_empty());
        let _ = fs::remove_dir_all(dir);
    }
}
