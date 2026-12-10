//! Public server lists, small-server scans and server regions (upstream `ServerList.cs`).

use std::{
    collections::HashMap,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{
    AppError, AppResult,
    launch::{LaunchError, uri::encode},
    roblox::{Client, RobloxError},
};

/// Pause between two server pages of one scan (upstream's finder waited 750 ms).
const PAGE_GAP: Duration = Duration::from_millis(750);
/// 429s one scan waits out before giving up. Signed out, Roblox allows 3 server pages a minute
/// (`x-ratelimit-limit: 3;w=60`, checked live 2026-12-11), so a long scan waits up to a minute per 3 pages.
const RATE_WAITS: u32 = 8;
const RATE_WAIT_CAP_S: u64 = 65;

/// Sleeps `d`, returning early with `cancelled` when `cancel` is set.
pub(crate) async fn nap(d: Duration, cancel: &AtomicBool) -> AppResult<()> {
    let tick = Duration::from_millis(200);
    let mut left = d;
    while !left.is_zero() {
        if cancel.load(Ordering::SeqCst) {
            return Err(cancelled());
        }
        let step = left.min(tick);
        tokio::time::sleep(step).await;
        left -= step;
    }
    Ok(())
}

/// One public server. `playerTokens`/`players` still come back but are always empty (checked live 2026-12-11).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    pub id: String,
    #[serde(default)]
    pub playing: u32,
    #[serde(default)]
    pub max_players: u32,
    #[serde(default)]
    pub fps: Option<f64>,
    #[serde(default)]
    pub ping: Option<f64>,
}

impl Server {
    pub fn has_room(&self) -> bool {
        self.playing < self.max_players
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page<T> {
    pub data: Vec<T>,
    /// Empty when this was the last page.
    pub next_cursor: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPage {
    data: Vec<Server>,
    next_page_cursor: Option<String>,
}

/// Roblox sorts public servers by player count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Sort {
    #[default]
    Asc,
    Desc,
}

/// Thrown by scans when the user pressed cancel.
pub fn cancelled() -> AppError {
    AppError::new("cancelled", "cancelled")
}

impl Client {
    /// One page of 100 public servers. No cookie needed.
    /// Docs: https://games.roblox.com/docs/json/v1 (`GET /v1/games/{placeId}/servers/{serverType}`), checked live 2026-12-11:
    /// `id, maxPlayers, playing, playerTokens (empty), players (empty), fps, ping`.
    pub async fn list_servers(
        &self,
        place: u64,
        sort: Sort,
        exclude_full: bool,
        cursor: &str,
    ) -> Result<Page<Server>, crate::roblox::RobloxError> {
        let url = format!(
            "{}/v1/games/{place}/servers/Public?sortOrder={sort:?}&excludeFullGames={exclude_full}&limit=100&cursor={}",
            self.urls.games,
            encode(cursor)
        );
        let raw: RawPage = self.json(None, Method::GET, &url, None).await?;
        Ok(Page {
            data: raw.data,
            next_cursor: raw.next_page_cursor.unwrap_or_default(),
        })
    }

    /// Walks up to `pages` pages (fewest players first), calling `on_page(n, servers)` after each until it returns
    /// false; checks `cancel` before every page.
    pub(crate) async fn scan_servers(
        &self,
        place: u64,
        pages: u32,
        exclude_full: bool,
        cancel: &AtomicBool,
        mut on_page: impl FnMut(u32, Vec<Server>) -> bool,
    ) -> AppResult<()> {
        let mut cursor = String::new();
        let (mut n, mut waits) = (0, 0);
        while n < pages.max(1) {
            if cancel.load(Ordering::SeqCst) {
                return Err(cancelled());
            }
            let page = match self.list_servers(place, Sort::Asc, exclude_full, &cursor).await {
                Ok(p) => p,
                // A long scan waits for the limit window instead of losing what it read.
                Err(RobloxError::RateLimited { retry_after }) if waits < RATE_WAITS => {
                    waits += 1;
                    let s = retry_after.unwrap_or(5).min(RATE_WAIT_CAP_S);
                    nap(Duration::from_secs(s), cancel).await?;
                    continue;
                }
                Err(e) => return Err(e.into()),
            };
            n += 1;
            if !on_page(n, page.data) || page.next_cursor.is_empty() {
                break;
            }
            nap(PAGE_GAP, cancel).await?;
            cursor = page.next_cursor;
        }
        Ok(())
    }

    /// Servers with a free slot and at most `max_players` players, from up to `pages` pages (upstream "Join small servers").
    /// Pages come fewest players first, so the scan stops at the first page that ends above `max_players`.
    pub async fn small_servers(
        &self,
        place: u64,
        max_players: u32,
        pages: u32,
        cancel: &AtomicBool,
        mut progress: impl FnMut(u32),
    ) -> AppResult<Vec<Server>> {
        let mut out = Vec::new();
        // The list shifts between pages (a scan spans minutes under the rate limit), so one server can show up twice.
        let mut seen = std::collections::HashSet::new();
        self.scan_servers(place, pages, true, cancel, |n, data| {
            out.extend(
                data.iter()
                    .filter(|s| s.has_room() && s.playing <= max_players && seen.insert(s.id.clone()))
                    .cloned(),
            );
            progress(n);
            data.last().is_none_or(|s| s.playing <= max_players)
        })
        .await?;
        Ok(out)
    }

    /// Upstream Shuffle JobId (`Utilities.GetRandomJobId`): a public server with a free slot, from up to `pages`
    /// pages of 100, at random or the emptiest one. No cookie needed.
    pub async fn random_job(&self, place: u64, prefer_lowest: bool, pages: u32) -> Result<String, LaunchError> {
        let mut open = Vec::new();
        let mut cursor = String::new();
        for _ in 0..pages.max(1) {
            let page = match self.list_servers(place, Sort::Asc, false, &cursor).await {
                Ok(p) => p,
                // 3 pages a minute signed out: pick from what was read rather than fail the join.
                Err(RobloxError::RateLimited { .. }) if !open.is_empty() => break,
                Err(e) => return Err(e.into()),
            };
            open.extend(page.data.into_iter().filter(Server::has_room));
            if page.next_cursor.is_empty() {
                break;
            }
            cursor = page.next_cursor;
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

/// Where a server runs: everything the IP lookup said, plus `address` and `port` (like upstream).
#[derive(Debug, Clone, PartialEq)]
pub struct Region {
    pub fields: Map<String, Value>,
}

/// Region lookups already done this session, by JobId (a server never moves).
#[derive(Default)]
pub struct RegionCache(Mutex<HashMap<String, Region>>);

impl RegionCache {
    fn get(&self, job: &str) -> Option<Region> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).get(job).cloned()
    }

    fn put(&self, job: &str, r: &Region) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(job.to_owned(), r.clone());
    }
}

/// Upstream `ServerRegionFormat`: each `<key>` becomes that IP-lookup field (`<city>`, `<countryCode>`, `<regionName>`,
/// `<address>`, …); unknown keys become `?`.
pub fn format_region(fmt: &str, region: &Region) -> String {
    let mut out = String::with_capacity(fmt.len());
    let mut rest = fmt;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let tail = &rest[start + 1..];
        match tail.find('>') {
            Some(end) if !tail[..end].is_empty() && tail[..end].chars().all(|c| c.is_alphanumeric() || c == '_') => {
                out.push_str(&match region.fields.get(&tail[..end]) {
                    Some(Value::String(s)) => s.clone(),
                    Some(v @ (Value::Number(_) | Value::Bool(_))) => v.to_string(),
                    _ => "?".into(),
                });
                rest = &tail[end + 1..];
            }
            _ => {
                out.push('<');
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The game server's public address from a gamejoin answer: `joinScript.UdmuxEndpoints[0].Address` (the relay
/// clients connect to), else `joinScript.MachineAddress` (upstream). No join script → Roblox's own reason.
pub fn join_address(reply: &Value) -> AppResult<(String, String)> {
    let js = reply.get("joinScript").filter(|v| v.is_object());
    let addr = js.and_then(|js| {
        js.pointer("/UdmuxEndpoints/0/Address")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                js.get("MachineAddress")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
            })
    });
    let Some(addr) = addr else {
        let msg = reply
            .get("message")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map_or_else(
                || format!("status {}", reply.get("status").unwrap_or(&Value::Null)),
                str::to_owned,
            );
        return Err(AppError::new("region_unavailable", msg));
    };
    let port = js
        .and_then(|js| js.pointer("/UdmuxEndpoints/0/Port").or_else(|| js.get("ServerPort")))
        .map(|p| p.as_str().map_or_else(|| p.to_string(), str::to_owned))
        .unwrap_or_default();
    Ok((addr.to_owned(), port))
}

/// `IPApiLink` with `<ip>` filled in; only http(s) templates that contain `<ip>` are used.
fn ip_url(template: &str, ip: &str) -> AppResult<String> {
    let t = template.trim();
    if !(t.starts_with("http://") || t.starts_with("https://")) || !t.contains("<ip>") {
        return Err(AppError::new(
            "ip_api_url_invalid",
            "the IP lookup URL must start with http and contain <ip>",
        ));
    }
    Ok(t.replace("<ip>", ip))
}

/// A failure of the IP lookup service; HTTP statuses are its own, never read as Roblox's (a 401 is not a cookie).
fn ip_lookup(why: impl std::fmt::Display) -> AppError {
    AppError::new("ip_lookup", format!("IP lookup failed: {why}"))
}

fn ip_lookup_http(e: RobloxError) -> AppError {
    match e {
        RobloxError::Network(m) => ip_lookup(m),
        RobloxError::RateLimited { .. } => ip_lookup("rate limited"),
        RobloxError::CookieInvalid => ip_lookup("HTTP 401"),
        RobloxError::Roblox { status } => ip_lookup(format!("HTTP {status}")),
    }
}

impl Client {
    /// Where job `job` of `place` runs. Asks gamejoin for the join script with the account's cookie (this only returns
    /// connection data, nothing is launched), then geolocates the address with `ip_api` (upstream `IPApiLink`).
    /// Endpoint: POST `gamejoin.roblox.com/v1/join-game-instance {placeId, gameId, gameJoinAttemptId}` (upstream
    /// `Account.SetServer`; the website's current call and the Udmux-first address read follow RoValra
    /// https://github.com/NotValra/RoValra/blob/main/src/content/core/apis/serverApi.js). Unauthenticated → 401 (checked live).
    pub async fn server_region(
        &self,
        cookie: &str,
        place: u64,
        job: &str,
        ip_api: &str,
        cache: &RegionCache,
    ) -> AppResult<Region> {
        if let Some(r) = cache.get(job) {
            return Ok(r);
        }
        let url = format!("{}/v1/join-game-instance", self.urls.gamejoin);
        let body =
            json!({ "placeId": place, "gameId": job, "gameJoinAttemptId": crate::launch::uri::join_attempt_id() });
        let reply: Value = self.json(Some(cookie), Method::POST, &url, Some(&body)).await?;
        let (ip, port) = join_address(&reply)?;
        let lookup = ip_url(ip_api, &ip)?;
        let mut fields: Map<String, Value> = self
            .send(None, Method::GET, &lookup, None)
            .await
            .map_err(ip_lookup_http)?
            .json()
            .await
            .map_err(|_| ip_lookup("no JSON answer"))?;
        // ip-api answers 200 `{status: "fail", message}` for reserved addresses.
        if fields.get("status").and_then(Value::as_str) == Some("fail") {
            return Err(ip_lookup(
                fields.get("message").and_then(Value::as_str).unwrap_or("fail"),
            ));
        }
        fields.insert("address".into(), Value::String(ip));
        fields.insert("port".into(), Value::String(port));
        let r = Region { fields };
        cache.put(job, &r);
        Ok(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(v: Value) -> Region {
        Region {
            fields: v.as_object().unwrap().clone(),
        }
    }

    #[test]
    fn formats_like_upstream() {
        let r = region(json!({ "city": "Dallas", "countryCode": "US", "lat": 32.5, "address": "1.2.3.4" }));
        assert_eq!(format_region("<city>, <countryCode>", &r), "Dallas, US");
        assert_eq!(format_region("<address> (<lat>) <zip>", &r), "1.2.3.4 (32.5) ?");
        assert_eq!(format_region("a < b <> <city", &r), "a < b <> <city");
        assert_eq!(format_region("", &r), "");
    }

    #[test]
    fn reads_the_relay_address_first() {
        let both = json!({ "status": 2, "joinScript": {
            "MachineAddress": "10.0.0.1", "ServerPort": 53640,
            "UdmuxEndpoints": [{ "Address": "128.116.1.2", "Port": 50000 }] } });
        assert_eq!(join_address(&both).unwrap(), ("128.116.1.2".into(), "50000".into()));
        let old = json!({ "status": 2, "joinScript": { "MachineAddress": "128.116.3.4", "ServerPort": 53640 } });
        assert_eq!(join_address(&old).unwrap(), ("128.116.3.4".into(), "53640".into()));
        let full = json!({ "status": 6, "message": "The game you requested is currently full.", "joinScript": null });
        let e = join_address(&full).unwrap_err();
        assert_eq!(
            (e.code.as_str(), e.message.as_str()),
            ("region_unavailable", "The game you requested is currently full.")
        );
        assert_eq!(join_address(&json!({ "status": 12 })).unwrap_err().message, "status 12");
    }

    #[test]
    fn ip_url_needs_http_and_placeholder() {
        assert_eq!(
            ip_url(" http://ip-api.com/json/<ip> ", "1.2.3.4").unwrap(),
            "http://ip-api.com/json/1.2.3.4"
        );
        assert_eq!(ip_url("file:///<ip>", "x").unwrap_err().code, "ip_api_url_invalid");
        assert_eq!(ip_url("https://ipwho.is/", "x").unwrap_err().code, "ip_api_url_invalid");
    }
}
