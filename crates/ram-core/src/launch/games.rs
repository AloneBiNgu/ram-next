//! Game names/icons and the recent and favourite game lists (`data/recent.json`, `data/favorites.json`).

use std::{fs, path::Path};

use reqwest::Method;
use serde::{Deserialize, Serialize};

use super::LaunchError;
use crate::{AppResult, roblox::Client};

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
