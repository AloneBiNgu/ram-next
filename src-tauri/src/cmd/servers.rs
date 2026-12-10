//! Servers page: public server lists, small-server and player scans, regions, game search, universes, outfits.
//! Joining goes through `launch_join` with a JobId target.

use std::sync::atomic::{AtomicBool, Ordering};

use ram_core::{
    AppError, AppResult,
    finder::Found,
    launch::games::{GameCard, GameDetails, Place},
    outfits::Outfit,
    servers::{Page, RegionCache, Server, Sort, format_region},
    settings::Servers,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use super::{
    accounts::AccountsState,
    roblox::{RobloxState, cookie_of, data_urls},
};
use crate::state::AppState;

/// `{page, pages}` while a scan (small servers, player finder) reads server pages.
const PROGRESS: &str = "servers://progress";

#[derive(Default)]
pub struct ServersState {
    scanning: AtomicBool,
    cancel: AtomicBool,
    regions: RegionCache,
}

/// Held while a scan runs; one scan at a time.
struct Scan<'a>(&'a ServersState);

impl ServersState {
    fn begin(&self) -> AppResult<Scan<'_>> {
        if self.scanning.swap(true, Ordering::SeqCst) {
            return Err(AppError::new("scan_busy", "a server scan is already running"));
        }
        self.cancel.store(false, Ordering::SeqCst);
        Ok(Scan(self))
    }
}

impl Drop for Scan<'_> {
    fn drop(&mut self) {
        self.0.scanning.store(false, Ordering::SeqCst);
    }
}

#[derive(Serialize, Clone, Copy)]
struct Progress {
    page: u32,
    pages: u32,
}

fn cfg(app: &AppHandle) -> Servers {
    app.state::<AppState>().settings().servers.clone()
}

/// One page of public servers.
#[tauri::command]
pub async fn servers_list(
    roblox: State<'_, RobloxState>,
    place_id: u64,
    sort: Sort,
    exclude_full: bool,
    cursor: String,
) -> AppResult<Page<Server>> {
    Ok(roblox.0.list_servers(place_id, sort, exclude_full, &cursor).await?)
}

/// Servers with room and at most `[servers] small_server_max` players, from `finder_pages` pages.
#[tauri::command]
pub async fn servers_small(
    app: AppHandle,
    state: State<'_, ServersState>,
    roblox: State<'_, RobloxState>,
    place_id: u64,
) -> AppResult<Vec<Server>> {
    let cfg = cfg(&app);
    let _scan = state.begin()?;
    let pages = cfg.finder_pages;
    roblox
        .0
        .small_servers(place_id, cfg.small_server_max, pages, &state.cancel, |page| {
            let _ = app.emit(PROGRESS, Progress { page, pages });
        })
        .await
}

/// Where `user` (name or id) plays, as account `account_id` may see it.
#[tauri::command]
pub async fn servers_find(
    app: AppHandle,
    state: State<'_, ServersState>,
    accounts: State<'_, AccountsState>,
    roblox: State<'_, RobloxState>,
    account_id: u64,
    user: String,
) -> AppResult<Found> {
    let cookie = cookie_of(&accounts, account_id)?;
    let pages = cfg(&app).finder_pages;
    let _scan = state.begin()?;
    roblox
        .0
        .find_player(cookie.expose(), &user, pages, &state.cancel, |page| {
            let _ = app.emit(PROGRESS, Progress { page, pages });
        })
        .await
}

/// Stops the running scan before its next page.
#[tauri::command]
pub fn servers_cancel(state: State<'_, ServersState>) -> AppResult<()> {
    state.cancel.store(true, Ordering::SeqCst);
    Ok(())
}

/// Region text of one server (`[servers] region_format`), looked up with account `account_id`; cached per JobId.
#[tauri::command]
pub async fn servers_region(
    app: AppHandle,
    state: State<'_, ServersState>,
    accounts: State<'_, AccountsState>,
    roblox: State<'_, RobloxState>,
    account_id: u64,
    place_id: u64,
    job_id: String,
) -> AppResult<String> {
    let cfg = cfg(&app);
    let cookie = cookie_of(&accounts, account_id)?;
    let r = roblox
        .0
        .server_region(cookie.expose(), place_id, &job_id, &cfg.ip_api_url, &state.regions)
        .await?;
    Ok(format_region(&cfg.region_format, &r))
}

/// Game search page with icons.
#[tauri::command]
pub async fn games_search(roblox: State<'_, RobloxState>, query: String, cursor: String) -> AppResult<Page<GameCard>> {
    let client = roblox.0.clone();
    let mut page = client.search_games(&query, &cursor).await?;
    let ids: Vec<u64> = page.data.iter().map(|g| g.universe_id).collect();
    let urls = client
        .thumbnails("v1/games/icons", "universeIds", &ids)
        .await
        .unwrap_or_default();
    let icons = data_urls(&client, urls).await;
    for g in &mut page.data {
        g.icon = icons.get(&g.universe_id).cloned();
    }
    Ok(page)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Universe {
    universe_id: u64,
    /// `None` when Roblox withholds the details signed out.
    details: Option<GameDetails>,
    icon: Option<String>,
    places: Vec<Place>,
}

/// The places of a universe, by universe id or by one of its place ids.
#[tauri::command]
pub async fn games_universe(roblox: State<'_, RobloxState>, id: u64, is_place: bool) -> AppResult<Universe> {
    let client = roblox.0.clone();
    let not_found = || AppError::new("universe_not_found", id.to_string());
    let universe_id = if is_place {
        client.universe_of(id).await?.ok_or_else(not_found)?
    } else {
        id
    };
    let places = client.universe_places(universe_id).await?;
    if places.is_empty() {
        return Err(not_found());
    }
    let details = client.game_details(universe_id).await.ok().flatten();
    let urls = client
        .thumbnails("v1/games/icons", "universeIds", &[universe_id])
        .await
        .unwrap_or_default();
    let icon = data_urls(&client, urls).await.remove(&universe_id);
    Ok(Universe {
        universe_id,
        details,
        icon,
        places,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutfitCard {
    #[serde(flatten)]
    outfit: Outfit,
    thumb: Option<String>,
}

/// The account's saved outfits with thumbnails (public, no cookie used).
#[tauri::command]
pub async fn outfits_list(roblox: State<'_, RobloxState>, account_id: u64) -> AppResult<Vec<OutfitCard>> {
    let client = roblox.0.clone();
    let list = client.list_outfits(account_id).await?;
    let ids: Vec<u64> = list.iter().map(|o| o.id).collect();
    let urls = client
        .thumbnails("v1/users/outfits", "userOutfitIds", &ids)
        .await
        .unwrap_or_default();
    let thumbs = data_urls(&client, urls).await;
    Ok(list
        .into_iter()
        .map(|outfit| OutfitCard {
            thumb: thumbs.get(&outfit.id).cloned(),
            outfit,
        })
        .collect())
}

/// Wears an outfit on the account (changes its avatar). Returns the asset ids Roblox refused.
#[tauri::command]
pub async fn outfits_wear(
    accounts: State<'_, AccountsState>,
    roblox: State<'_, RobloxState>,
    account_id: u64,
    outfit_id: u64,
) -> AppResult<Vec<u64>> {
    let cookie = cookie_of(&accounts, account_id)?;
    roblox.0.wear_outfit(cookie.expose(), outfit_id).await
}
