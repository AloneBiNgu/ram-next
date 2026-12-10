//! Turning what the user typed (place id, game URL, JobId, VIP or share link, username) into a [`Target`].

use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{LaunchError, Target};
use crate::roblox::Client;

/// What one input field says; fields from several inputs are merged, first one wins.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Parsed {
    pub place: Option<u64>,
    pub job: Option<String>,
    pub link_code: Option<String>,
    pub share_code: Option<String>,
}

/// Parses a place id, a JobId GUID, a game URL (`/games/<id>`, `placeId=`, `gameInstanceId=`),
/// a `privateServerLinkCode=` link or a `share?code=…&type=Server` link.
pub fn parse(text: &str) -> Result<Parsed, LaunchError> {
    let t = text.trim();
    let mut out = Parsed::default();
    if t.is_empty() {
        return Ok(out);
    }
    if let Ok(n) = t.parse::<u64>() {
        out.place = Some(n);
        return Ok(out);
    }
    if is_guid(t) {
        out.job = Some(t.into());
        return Ok(out);
    }
    let bad = || LaunchError::BadTarget(t.chars().take(80).collect());
    // A whole URL pasted percent-encoded (copied out of another link).
    let lower = t.to_ascii_lowercase();
    let decoded = if lower.contains("%3f") || lower.contains("%3d") {
        decode(t)
    } else {
        t.to_owned()
    };
    let t = decoded.split('#').next().unwrap_or_default();
    let (path, query) = match t.split_once('?') {
        Some(pq) => pq,
        None if t.contains('=') => ("", t),
        None => (t, ""),
    };
    let segs: Vec<&str> = path.split('/').collect();
    out.place = segs
        .windows(2)
        .find(|w| w[0].eq_ignore_ascii_case("games"))
        .and_then(|w| w[1].parse().ok());
    let share = segs
        .iter()
        .any(|s| s.eq_ignore_ascii_case("share") || s.eq_ignore_ascii_case("share-links"));
    let mut server_type = None;
    for (k, v) in query.split('&').filter_map(|kv| kv.split_once('=')) {
        let v = decode(v).trim().to_owned();
        if v.is_empty() {
            continue;
        }
        match k.to_ascii_lowercase().as_str() {
            "placeid" => out.place = out.place.or(v.parse().ok()),
            "gameinstanceid" | "gameid" if is_guid(&v) => out.job = Some(v),
            "privateserverlinkcode" | "linkcode" => out.link_code = Some(v),
            "code" => out.share_code = Some(v),
            "type" => server_type = Some(v),
            _ => {}
        }
    }
    // Share links name other things too (experiences, profiles); only server links join a server.
    if out.share_code.is_some() && !(share && server_type.is_some_and(|s| s.eq_ignore_ascii_case("server"))) {
        return Err(bad());
    }
    if out == Parsed::default() {
        return Err(bad());
    }
    Ok(out)
}

pub(crate) fn is_guid(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.iter().map(|p| p.len()).eq([8, 4, 4, 4, 12]) && parts.iter().all(|p| p.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Percent-decoding; bytes that do not form valid UTF-8 become U+FFFD.
pub(crate) fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = b
            .get(i + 1..i + 3)
            .and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        match (b[i], hex) {
            (b'%', Some(x)) => {
                out.push(x);
                i += 3;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The Join panel's fields as typed; empty ones are ignored.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct JoinInput {
    pub place: String,
    pub job: String,
    pub vip: String,
    pub follow: String,
}

impl JoinInput {
    pub fn is_empty(&self) -> bool {
        [&self.place, &self.job, &self.vip, &self.follow]
            .iter()
            .all(|s| s.trim().is_empty())
    }
}

/// What to join for `input`. `cookie` is needed only to resolve share links.
pub async fn resolve(client: &Client, cookie: &str, input: &JoinInput) -> Result<Target, LaunchError> {
    let follow = input.follow.trim();
    if !follow.is_empty() {
        let user_id = match follow.parse() {
            Ok(id) => id,
            Err(_) => client.user_id_by_name(follow).await?,
        };
        return Ok(Target::Follow { user_id });
    }
    let mut p = Parsed::default();
    for field in [&input.vip, &input.job, &input.place] {
        let q = parse(field)?;
        p.place = p.place.or(q.place);
        p.job = p.job.or(q.job);
        p.link_code = p.link_code.or(q.link_code);
        p.share_code = p.share_code.or(q.share_code);
    }
    if let Some(code) = &p.share_code {
        let (place, link) = client.resolve_share_link(cookie, code).await?;
        return Ok(Target::Private {
            place,
            access_code: None,
            link_code: Some(link),
        });
    }
    let place = p.place.ok_or_else(|| LaunchError::BadTarget("PlaceId".into()))?;
    Ok(match (p.link_code, p.job) {
        // The website joins private servers by link code alone; no access code scraping (upstream) needed.
        (Some(link), _) => Target::Private {
            place,
            access_code: None,
            link_code: Some(link),
        },
        (None, Some(job)) => Target::Job { place, job },
        (None, None) => Target::Normal { place },
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ShareReply {
    private_server_invite_data: Option<Invite>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Invite {
    #[serde(default)]
    status: String,
    place_id: Option<u64>,
    link_code: Option<String>,
}

#[derive(Deserialize)]
struct Users {
    data: Vec<IdOnly>,
}

#[derive(Deserialize)]
struct IdOnly {
    id: u64,
}

impl Client {
    /// `share?code=…&type=Server` → `(placeId, linkCode)`. Not in Roblox's public docs; the website's share page calls
    /// POST `apis.roblox.com/sharelinks/v1/resolve-link` `{linkId, linkType}` (signed in, CSRF) and reads
    /// `privateServerInviteData`. Sources: https://github.com/luanmacea/MultiAlt/blob/main/src-tauri/src/api/roblox/private_links.rs,
    /// https://github.com/inspectsoftware/RoALT/blob/main/src-tauri/src/roblox_api/endpoints.rs.
    pub async fn resolve_share_link(&self, cookie: &str, code: &str) -> Result<(u64, String), LaunchError> {
        let url = format!("{}/sharelinks/v1/resolve-link", self.urls.apis);
        let body = json!({ "linkId": code, "linkType": "Server" });
        let reply: ShareReply = self.json(Some(cookie), Method::POST, &url, Some(&body)).await?;
        let inv = reply.private_server_invite_data.ok_or(LaunchError::LinkInvalid)?;
        match (inv.status.eq_ignore_ascii_case("valid"), inv.place_id, inv.link_code) {
            (true, Some(place), Some(link)) if !link.is_empty() => Ok((place, link)),
            _ => Err(LaunchError::LinkInvalid),
        }
    }

    /// Docs: https://users.roblox.com/docs/json/v1 (`POST /v1/usernames/users`). No cookie needed.
    pub async fn user_id_by_name(&self, name: &str) -> Result<u64, LaunchError> {
        let url = format!("{}/v1/usernames/users", self.urls.users);
        let body = json!({ "usernames": [name], "excludeBannedUsers": true });
        let users: Users = self.json(None, Method::POST, &url, Some(&body)).await?;
        users
            .data
            .first()
            .map(|u| u.id)
            .ok_or_else(|| LaunchError::UserNotFound(name.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GUID: &str = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee";

    fn p(place: Option<u64>, job: Option<&str>, link: Option<&str>, share: Option<&str>) -> Parsed {
        Parsed {
            place,
            job: job.map(Into::into),
            link_code: link.map(Into::into),
            share_code: share.map(Into::into),
        }
    }

    #[test]
    fn plain_values() {
        assert_eq!(parse("  ").unwrap(), Parsed::default());
        assert_eq!(parse(" 2753915549 ").unwrap(), p(Some(2753915549), None, None, None));
        assert_eq!(parse(GUID).unwrap(), p(None, Some(GUID), None, None));
        assert_eq!(
            parse(&GUID.to_uppercase()).unwrap(),
            p(None, Some(&GUID.to_uppercase()), None, None)
        );
    }

    #[test]
    fn game_urls() {
        assert_eq!(
            parse("https://www.roblox.com/games/1818/Crossroads").unwrap(),
            p(Some(1818), None, None, None)
        );
        assert_eq!(parse("roblox.com/games/1818").unwrap(), p(Some(1818), None, None, None));
        assert_eq!(
            parse(&format!(
                "https://www.roblox.com/games/start?placeId=1818&gameInstanceId={GUID}"
            ))
            .unwrap(),
            p(Some(1818), Some(GUID), None, None)
        );
        assert_eq!(
            parse("https://www.roblox.com/vi/games/1818/x?privateServerLinkCode=0123456789#frag").unwrap(),
            p(Some(1818), None, Some("0123456789"), None)
        );
    }

    #[test]
    fn vip_and_share_links() {
        // Upstream accepted a bare `privateServerLinkCode=` in the JobId field.
        assert_eq!(
            parse("privateServerLinkCode=42").unwrap(),
            p(None, None, Some("42"), None)
        );
        assert_eq!(
            parse("https://www.roblox.com/share?code=abcDEF123&type=Server").unwrap(),
            p(None, None, None, Some("abcDEF123"))
        );
        assert_eq!(
            parse("https://www.roblox.com/share-links?code=abc&type=Server").unwrap(),
            p(None, None, None, Some("abc"))
        );
        assert_eq!(
            parse("https%3A%2F%2Fwww.roblox.com%2Fshare%3Fcode%3Dzz%26type%3DServer").unwrap(),
            p(None, None, None, Some("zz"))
        );
    }

    #[test]
    fn rejects_what_it_cannot_join() {
        for bad in [
            "hello",
            "https://www.roblox.com/share?code=abc&type=ExperienceInvite",
            "12a",
            "https://www.roblox.com/users/1/profile",
        ] {
            assert!(matches!(parse(bad), Err(LaunchError::BadTarget(_))), "{bad}");
        }
    }
}
