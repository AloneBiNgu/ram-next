//! An account's saved outfits and wearing one (upstream Outfits tab + `Account.SetAvatar`).

use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{AppError, AppResult, roblox::Client};

/// Most outfit pages read (25 outfits each).
const MAX_PAGES: u32 = 8;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Outfit {
    pub id: u64,
    #[serde(default)]
    pub name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutfitPage {
    data: Vec<Outfit>,
    #[serde(default)]
    pagination_token: Option<String>,
}

/// What wearing an outfit sets, as `v4/outfits/{id}/details` returns it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutfitDetails {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub assets: Vec<Asset>,
    /// `{headColor: "FFCC99", torsoColor, …}` (hex, no `#`, checked live 2026-12-11).
    #[serde(default)]
    pub body_colors: Option<Map<String, Value>>,
    #[serde(default)]
    pub scale: Option<Value>,
    /// `"R6"`/`"R15"` live (the docs say 1/3); passed back as received.
    #[serde(default)]
    pub player_avatar_type: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Asset {
    pub id: u64,
    #[serde(default)]
    pub meta: Option<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DetailsReply {
    outfit_model: OutfitDetails,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WearReply {
    #[serde(default)]
    invalid_asset_ids: Vec<u64>,
}

impl Client {
    /// The user's own (editable) avatar outfits, newest first. No cookie needed.
    /// Endpoint `avatar.roblox.com/v2/avatar/users/{id}/outfits` (v1 is deprecated; Creator Hub avatar reference,
    /// https://create.roblox.com/docs/cloud/reference/domains/avatar; checked live 2026-12-11).
    pub async fn list_outfits(&self, user: u64) -> AppResult<Vec<Outfit>> {
        let mut out = Vec::new();
        let mut token = String::new();
        for _ in 0..MAX_PAGES {
            let url = format!(
                "{}/v2/avatar/users/{user}/outfits?outfitType=Avatar&itemsPerPage=25&isEditable=true&paginationToken={}",
                self.urls.avatar,
                crate::launch::uri::encode(&token)
            );
            let page: OutfitPage = self.json(None, Method::GET, &url, None).await?;
            out.extend(page.data);
            match page.pagination_token {
                Some(t) if !t.is_empty() => token = t,
                _ => break,
            }
        }
        Ok(out)
    }

    /// Docs: `GET avatar.roblox.com/v4/outfits/{id}/details` (current; v1/v3 deprecated), no cookie needed.
    pub async fn outfit_details(&self, id: u64) -> AppResult<OutfitDetails> {
        let url = format!("{}/v4/outfits/{id}/details", self.urls.avatar);
        Ok(self
            .json::<DetailsReply>(None, Method::GET, &url, None)
            .await?
            .outfit_model)
    }

    /// Wears outfit `id` on the cookie's account through [`Self::set_avatar`]. Returns the asset ids Roblox refused
    /// (not owned, off-sale).
    pub async fn wear_outfit(&self, cookie: &str, id: u64) -> AppResult<Vec<u64>> {
        let d = self.outfit_details(id).await?;
        if d.assets.is_empty() {
            return Err(AppError::new("outfit_empty", "the outfit has no items"));
        }
        let mut avatar = Map::new();
        if let Some(t) = d.player_avatar_type {
            avatar.insert("playerAvatarType".into(), t);
        }
        if let Some(s) = d.scale {
            avatar.insert("scales".into(), s);
        }
        if let Some(c) = &d.body_colors {
            // Details give hex `headColor`…; the v2 setter wants `headColor3`….
            let hex: Map<String, Value> = c.iter().map(|(k, v)| (format!("{k}3"), v.clone())).collect();
            avatar.insert("bodyColor3s".into(), Value::Object(hex));
        }
        let assets: Vec<Value> = d
            .assets
            .iter()
            .map(|a| match &a.meta {
                Some(m) => json!({ "id": a.id, "meta": m }),
                None => json!({ "id": a.id }),
            })
            .collect();
        avatar.insert("assets".into(), Value::Array(assets));
        self.set_avatar(cookie, &avatar).await
    }

    /// Upstream `Account.SetAvatar` (Web API `SetAvatar` body, e.g. an `avatar.roblox.com/v1/users/{id}/avatar`
    /// reply), in upstream's order: `playerAvatarType` → `v1/avatar/set-player-avatar-type`, `scales` (or `scale`) →
    /// `v1/avatar/set-scales`, `bodyColors` (colour ids) → `v1/avatar/set-body-colors`, `bodyColor3s` (hex) →
    /// `v2/avatar/set-body-colors`, `assets` → `v2/avatar/set-wearing-assets`. Keys left out are not changed.
    /// These setters are deprecated in favour of `PATCH v4/avatar`, whose `updateTypes` enum is undocumented (only
    /// numbers 0-8); every one still answers (CSRF 403 unauthenticated, checked live 2026-12-11).
    /// Returns the asset ids Roblox refused.
    pub async fn set_avatar(&self, cookie: &str, avatar: &Map<String, Value>) -> AppResult<Vec<u64>> {
        let url = |path: &str| format!("{}/{path}", self.urls.avatar);
        if let Some(t) = avatar.get("playerAvatarType") {
            let body = json!({ "playerAvatarType": t });
            self.send(
                Some(cookie),
                Method::POST,
                &url("v1/avatar/set-player-avatar-type"),
                Some(&body),
            )
            .await?;
        }
        let calls = [
            (
                avatar.get("scales").or_else(|| avatar.get("scale")),
                "v1/avatar/set-scales",
            ),
            (avatar.get("bodyColors"), "v1/avatar/set-body-colors"),
            (avatar.get("bodyColor3s"), "v2/avatar/set-body-colors"),
        ];
        for (body, path) in calls {
            if let Some(b) = body {
                self.send(Some(cookie), Method::POST, &url(path), Some(b)).await?;
            }
        }
        let Some(assets) = avatar.get("assets") else {
            return Ok(Vec::new());
        };
        let reply: WearReply = self
            .json(
                Some(cookie),
                Method::POST,
                &url("v2/avatar/set-wearing-assets"),
                Some(&json!({ "assets": assets })),
            )
            .await?;
        Ok(reply.invalid_asset_ids)
    }
}
