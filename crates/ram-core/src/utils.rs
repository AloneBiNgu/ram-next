//! Account utilities (upstream `Forms/AccountUtils.cs` and the matching `Account.cs` methods): password, email,
//! join privacy, PIN, display name, blocking, sign-out of other sessions, join group.
//!
//! Endpoints were checked on 2026-12-11 against Roblox's legacy API docs
//! (`https://prod.docsiteassets.roblox.com/assets/en-us/cloud/legacy/{auth,accountsettings,users,groups}/v*.json`)
//! and unauthenticated live calls (401 / CSRF 403 = route exists, 404 = removed). Every refused call maps Roblox's
//! `{errors:[{code,message}]}` body to an app error code; Roblox's own message is kept as the text.
//! Challenges (captcha, 2-step, reauthentication) are never solved here: a 403 with `rblx-challenge-type`
//! (headers per https://github.com/Cramber25/roblox2fapayout) becomes `challenge_required`.

use std::{sync::atomic::AtomicBool, time::Duration};

use reqwest::{Method, Response, StatusCode, header::SET_COOKIE};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    AppError, AppResult,
    account::Secret,
    roblox::{Client, RobloxError, network, retry_after},
    run::{Patience, nap, patient},
};

/// Pause between two unblocks. Upstream retried a failed unblock after 20 s; the devforum mass-unblock script
/// (https://devforum.roblox.com/t/4908205, 2026-10) waits 1.2 s between calls.
pub const UNBLOCK_GAP: Duration = Duration::from_millis(1200);
/// 429s an unblock-everyone run waits out before giving up, and the longest single wait.
const RATE_WAITS: u32 = 5;
const RATE_WAIT_CAP_S: u64 = 60;

/// `(status, Roblox error code or any, app code)`: the refusals one endpoint names.
type Named = &'static [(u16, Option<i64>, &'static str)];

#[derive(Deserialize, Default)]
struct Errors {
    #[serde(default)]
    errors: Vec<ErrorItem>,
}

#[derive(Deserialize)]
struct ErrorItem {
    #[serde(default)]
    code: i64,
    #[serde(default)]
    message: String,
}

/// Turns a refused response into an app error. Never includes the cookie: only status, headers Roblox sets and
/// Roblox's error text.
async fn refused(res: Response, named: Named) -> AppError {
    let status = res.status();
    if status == StatusCode::UNAUTHORIZED {
        return RobloxError::CookieInvalid.into();
    }
    let challenge = res
        .headers()
        .get("rblx-challenge-type")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    if let Some(kind) = challenge {
        return AppError::new(
            "challenge_required",
            format!("Roblox asks for a {kind} check before this change; finish it on roblox.com"),
        );
    }
    let wait = retry_after(&res);
    let body: Errors = res.json().await.unwrap_or_default();
    let first = body.errors.into_iter().next();
    let code = first.as_ref().map(|e| e.code);
    let message = first.map(|e| e.message).filter(|m| !m.is_empty());
    let hit = named
        .iter()
        .find(|(s, c, _)| *s == status.as_u16() && c.is_none_or(|c| Some(c) == code));
    match (hit, message) {
        (Some((_, _, name)), m) => AppError::new(*name, m.unwrap_or_else(|| format!("Roblox answered HTTP {status}"))),
        (None, _) if status == StatusCode::TOO_MANY_REQUESTS => RobloxError::RateLimited { retry_after: wait }.into(),
        (None, Some(m)) => AppError::new("roblox_rejected", m),
        (None, None) => RobloxError::Roblox {
            status: status.as_u16(),
        }
        .into(),
    }
}

/// The new `.ROBLOSECURITY` a response sets, if any (an empty value is Roblox clearing it).
fn new_session(res: &Response) -> Option<Secret> {
    res.headers()
        .get_all(SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find_map(|v| {
            let value = v.strip_prefix(".ROBLOSECURITY=")?.split(';').next()?;
            (!value.is_empty()).then(|| Secret::new(value))
        })
}

/// What `GET accountsettings v1/email` returns.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Email {
    #[serde(default)]
    pub email_address: Option<String>,
    #[serde(default)]
    pub verified: bool,
}

/// Who may join the account in experiences (upstream "follow privacy").
/// Upstream POSTed www `account/settings/follow-me-privacy` (gone); the website now writes
/// `whoCanJoinMeInExperiences` through `apis.roblox.com/user-settings-api/v1/user-settings`
/// (enum per https://github.com/ayuka/roblox-apis `apis-roblox-com.yml`; route live: 401 / CSRF 403).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum JoinPrivacy {
    AllUsers,
    Followers,
    Following,
    Friends,
    NoOne,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UserSettings {
    who_can_join_me_in_experiences: Option<JoinPrivacy>,
}

/// `GET auth v1/account/pin` (`AccountPinStatusResponse`). `unlocked_until` = seconds left.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinStatus {
    #[serde(default)]
    pub is_enabled: bool,
    #[serde(default)]
    pub unlocked_until: Option<f64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PinUnlocked {
    #[serde(default)]
    unlocked_until: Option<f64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BlockedPage {
    data: BlockedData,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BlockedData {
    #[serde(default)]
    blocked_user_ids: Vec<u64>,
    #[serde(default)]
    cursor: Option<String>,
}

/// A user id with its name (blocked list).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedUser {
    pub id: u64,
    pub name: String,
}

#[derive(Deserialize)]
struct UserList {
    data: Vec<NamedUser>,
}

/// Outcome of unblocking everyone.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnblockReport {
    pub unblocked: u32,
    pub failed: Vec<u64>,
}

/// 4 digits, as upstream (`UnlockPin`: `Pin.Length != 4`) and Roblox's PIN form.
fn check_pin(pin: &str) -> AppResult<()> {
    if pin.len() == 4 && pin.bytes().all(|b| b.is_ascii_digit()) {
        Ok(())
    } else {
        Err(AppError::new("pin_format", "the PIN is 4 digits"))
    }
}

impl Client {
    /// Sends with the cookie (and the BrowserTrackerID cookie when given); a refused answer becomes an app error.
    async fn call(
        &self,
        cookie: &str,
        tracker: Option<&str>,
        method: Method,
        url: &str,
        body: Option<&Value>,
        named: Named,
    ) -> AppResult<Response> {
        let res = self.send_raw(Some(cookie), tracker, method, url, body, None).await?;
        if res.status().is_success() {
            Ok(res)
        } else {
            Err(refused(res, named).await)
        }
    }

    async fn call_json<T: serde::de::DeserializeOwned>(
        &self,
        cookie: &str,
        tracker: Option<&str>,
        method: Method,
        url: &str,
        body: Option<&Value>,
        named: Named,
    ) -> AppResult<T> {
        let res = self.call(cookie, tracker, method, url, body, named).await?;
        Ok(res.json().await.map_err(network)?)
    }

    /// Changes the password. Returns the new `.ROBLOSECURITY` when Roblox sets one (upstream stored it; without it
    /// the account has to log in again). Accounts with 2-step verification get a challenge (403 first, per
    /// https://devforum.roblox.com/t/3684392) → `challenge_required`.
    /// Docs: auth v2 `POST /v2/user/passwords/change` `{currentPassword, newPassword}`; 400 = wrong current password /
    /// invalid / too simple / too close to the username (no numeric codes documented), 403 PinLocked, 429 Flooded.
    pub async fn change_password(&self, cookie: &str, current: &str, new: &str) -> AppResult<Option<Secret>> {
        const NAMED: Named = &[
            (400, None, "password_rejected"),
            (403, None, "pin_locked"),
            (429, None, "too_many_attempts"),
        ];
        let url = format!("{}/v2/user/passwords/change", self.urls.auth);
        let body = json!({ "currentPassword": current, "newPassword": new });
        let res = self.call(cookie, None, Method::POST, &url, Some(&body), NAMED).await?;
        Ok(new_session(&res))
    }

    /// Docs: accountsettings v1 `GET /v1/email` → `{emailAddress, verified}`.
    pub async fn email(&self, cookie: &str) -> AppResult<Email> {
        let url = format!("{}/v1/email", self.urls.accountsettings);
        self.call_json(cookie, None, Method::GET, &url, None, &[]).await
    }

    /// Docs: accountsettings v1 `POST /v1/email` `{password, emailAddress}`: 400 8 wrong password, 400 9 invalid
    /// email, 409 4 same email, 403 3 too many accounts on the address, 429 6/7 too many attempts.
    pub async fn change_email(&self, cookie: &str, password: &str, email: &str) -> AppResult<()> {
        const NAMED: Named = &[
            (400, Some(8), "wrong_password"),
            (400, Some(9), "invalid_email"),
            (409, Some(4), "same_email"),
            (429, None, "too_many_attempts"),
        ];
        let url = format!("{}/v1/email", self.urls.accountsettings);
        let body = json!({ "password": password, "emailAddress": email });
        self.call(cookie, None, Method::POST, &url, Some(&body), NAMED).await?;
        Ok(())
    }

    /// Current join privacy; `None` when Roblox leaves the setting out.
    pub async fn join_privacy(&self, cookie: &str, tracker: &str) -> AppResult<Option<JoinPrivacy>> {
        let url = format!("{}/user-settings-api/v1/user-settings", self.urls.apis);
        let s: UserSettings = self
            .call_json(cookie, Some(tracker), Method::GET, &url, None, &[])
            .await?;
        Ok(s.who_can_join_me_in_experiences)
    }

    /// Sets who may join the account (partial settings body, as the website sends).
    pub async fn set_join_privacy(&self, cookie: &str, tracker: &str, value: JoinPrivacy) -> AppResult<()> {
        let url = format!("{}/user-settings-api/v1/user-settings", self.urls.apis);
        let body = json!({ "whoCanJoinMeInExperiences": value });
        self.call(cookie, Some(tracker), Method::POST, &url, Some(&body), &[])
            .await?;
        Ok(())
    }

    /// Docs: auth v1 `GET /v1/account/pin` → `{isEnabled, unlockedUntil}`.
    pub async fn pin_status(&self, cookie: &str) -> AppResult<PinStatus> {
        let url = format!("{}/v1/account/pin", self.urls.auth);
        self.call_json(cookie, None, Method::GET, &url, None, &[]).await
    }

    /// Unlocks the PIN; returns the seconds it stays unlocked. Docs: auth v1 `POST /v1/account/pin/unlock` `{pin}`
    /// → `{unlockedUntil}`.
    pub async fn pin_unlock(&self, cookie: &str, pin: &str) -> AppResult<Option<f64>> {
        check_pin(pin)?;
        let url = format!("{}/v1/account/pin/unlock", self.urls.auth);
        let r: PinUnlocked = self
            .call_json(cookie, None, Method::POST, &url, Some(&json!({ "pin": pin })), &[])
            .await?;
        Ok(r.unlocked_until)
    }

    /// Docs: auth v1 `POST /v1/account/pin/lock`.
    pub async fn pin_lock(&self, cookie: &str) -> AppResult<()> {
        let url = format!("{}/v1/account/pin/lock", self.urls.auth);
        self.call(cookie, None, Method::POST, &url, None, &[]).await?;
        Ok(())
    }

    /// Sets a PIN on an account without one. Docs: auth v1 `POST /v1/account/pin` `{pin}`.
    pub async fn pin_set(&self, cookie: &str, pin: &str) -> AppResult<()> {
        check_pin(pin)?;
        let url = format!("{}/v1/account/pin", self.urls.auth);
        self.call(cookie, None, Method::POST, &url, Some(&json!({ "pin": pin })), &[])
            .await?;
        Ok(())
    }

    /// Removes the PIN. Docs: auth v1 `DELETE /v1/account/pin` `{pin}`.
    pub async fn pin_remove(&self, cookie: &str, pin: &str) -> AppResult<()> {
        check_pin(pin)?;
        let url = format!("{}/v1/account/pin", self.urls.auth);
        self.call(cookie, None, Method::DELETE, &url, Some(&json!({ "pin": pin })), &[])
            .await?;
        Ok(())
    }

    /// Docs: users v1 `PATCH /v1/users/{userId}/display-names` `{newDisplayName}`: 400 1/2/3/4/8 too short / too long /
    /// invalid characters / moderated / mixed scripts, 429 5 = "Display name updates for this user have been throttled".
    pub async fn set_display_name(&self, cookie: &str, user_id: u64, name: &str) -> AppResult<()> {
        const NAMED: Named = &[
            (400, None, "display_name_invalid"),
            (429, Some(5), "display_name_cooldown"),
        ];
        let url = format!("{}/v1/users/{user_id}/display-names", self.urls.users);
        let body = json!({ "newDisplayName": name });
        self.call(cookie, None, Method::PATCH, &url, Some(&body), NAMED).await?;
        Ok(())
    }

    /// One page of blocked user ids and the next cursor (`None` at the end).
    /// `accountsettings v1/users/get-detailed-blocked-users` is gone (404 live; devforum
    /// https://devforum.roblox.com/t/62889/100, 2025-06-13); the replacement is
    /// `GET apis.roblox.com/user-blocking-api/v1/users/get-blocked-users?cursor&count` →
    /// `{data: {blockedUserIds, cursor}}` (shape per https://devforum.roblox.com/t/4908205).
    pub async fn blocked_page(
        &self,
        cookie: &str,
        tracker: &str,
        cursor: &str,
    ) -> AppResult<(Vec<u64>, Option<String>)> {
        let url = format!(
            "{}/user-blocking-api/v1/users/get-blocked-users?count=50&cursor={}",
            self.urls.apis,
            crate::launch::uri::encode(cursor)
        );
        let p: BlockedPage = self
            .call_json(cookie, Some(tracker), Method::GET, &url, None, &[])
            .await?;
        Ok((p.data.blocked_user_ids, p.data.cursor.filter(|c| !c.is_empty())))
    }

    /// Every blocked user id, all pages.
    pub async fn blocked_users(&self, cookie: &str, tracker: &str) -> AppResult<Vec<u64>> {
        let (mut out, mut cursor) = (Vec::new(), String::new());
        loop {
            let (ids, next) = self.blocked_page(cookie, tracker, &cursor).await?;
            out.extend(ids);
            match next {
                Some(c) if c != cursor => cursor = c,
                _ => return Ok(out),
            }
        }
    }

    /// Usernames of `ids` (batches of 100; unknown ids left out). Docs: users v1 `POST /v1/users`
    /// `{userIds, excludeBannedUsers}` → `{data: [{id, name, displayName}]}`. No cookie needed.
    pub async fn user_names(&self, ids: &[u64]) -> AppResult<Vec<NamedUser>> {
        let url = format!("{}/v1/users", self.urls.users);
        let mut out = Vec::with_capacity(ids.len());
        for chunk in ids.chunks(100) {
            let body = json!({ "userIds": chunk, "excludeBannedUsers": false });
            let page: UserList = self.json(None, Method::POST, &url, Some(&body)).await?;
            out.extend(page.data);
        }
        Ok(out)
    }

    /// Blocks (`block = true`) or unblocks a user. Replaces accountsettings `v1/users/{id}/block|unblock`
    /// (devforum 62889/100): `POST apis.roblox.com/user-blocking-api/v1/users/{targetUserId}/block-user|unblock-user`.
    pub async fn set_blocked(&self, cookie: &str, tracker: &str, user_id: u64, block: bool) -> AppResult<()> {
        self.call(
            cookie,
            Some(tracker),
            Method::POST,
            &self.block_url(user_id, block),
            None,
            &[],
        )
        .await?;
        Ok(())
    }

    fn block_url(&self, user_id: u64, block: bool) -> String {
        let verb = if block { "block-user" } else { "unblock-user" };
        format!("{}/user-blocking-api/v1/users/{user_id}/{verb}", self.urls.apis)
    }

    /// Upstream `UnblockEveryone`: reads the whole list, then unblocks one id every `gap`; a 429 is waited out
    /// (`retry-after`, capped) and retried. Other failures are listed and skipped; `cancel` stops between calls.
    pub async fn unblock_everyone(
        &self,
        cookie: &str,
        tracker: &str,
        gap: Duration,
        cancel: &AtomicBool,
    ) -> AppResult<UnblockReport> {
        let ids = self.blocked_users(cookie, tracker).await?;
        let mut report = UnblockReport::default();
        let mut waits = Patience::new(RATE_WAITS, RATE_WAIT_CAP_S);
        for (i, id) in ids.into_iter().enumerate() {
            if i > 0 {
                nap(gap, cancel).await?;
            }
            let url = self.block_url(id, false);
            let sent = patient(&mut waits, cancel, || async {
                let res = self
                    .send_raw(Some(cookie), Some(tracker), Method::POST, &url, None, None)
                    .await?;
                match res.status() {
                    StatusCode::TOO_MANY_REQUESTS => Err(RobloxError::RateLimited {
                        retry_after: retry_after(&res),
                    }),
                    _ => Ok(res),
                }
            })
            .await?;
            match sent {
                Ok(res) if res.status().is_success() => report.unblocked += 1,
                Ok(res) if res.status() == StatusCode::UNAUTHORIZED => return Err(RobloxError::CookieInvalid.into()),
                // Still rate limited after every wait, or refused: listed and skipped.
                Ok(_) | Err(RobloxError::RateLimited { .. }) => report.failed.push(id),
                Err(e) => return Err(e.into()),
            }
        }
        Ok(report)
    }

    /// Signs every other session out and returns the new `.ROBLOSECURITY` Roblox sets for this one (`None` = the
    /// account must log in again). Upstream used www `authentication/signoutfromallsessionsandreauthenticate`;
    /// current: auth v2 `POST /v2/logoutfromallsessionsandreauthenticate` (docs; body
    /// `LogoutFromAllSessionsAndReauthenticateRequest`, all fields optional).
    pub async fn sign_out_other_sessions(&self, cookie: &str) -> AppResult<Option<Secret>> {
        let url = format!("{}/v2/logoutfromallsessionsandreauthenticate", self.urls.auth);
        let res = self
            .call(cookie, None, Method::POST, &url, Some(&json!({})), &[])
            .await?;
        Ok(new_session(&res))
    }

    /// Joins a group (community). Docs: groups v1 `POST /v1/groups/{groupId}/users` (`JoinGroupRequest` carries
    /// captcha fields, so Roblox usually answers with a challenge → `challenge_required`; the caller then opens the
    /// group page in the account's browser window, as upstream clicked `#group-join-button` there).
    /// Named refusals: 400 1 invalid group, 403 6 group limit, 403 14 closed, 409 7 request pending, 409 8 member.
    pub async fn join_group(&self, cookie: &str, group_id: u64) -> AppResult<()> {
        const NAMED: Named = &[
            (400, Some(1), "group_invalid"),
            (403, Some(6), "group_limit"),
            (403, Some(14), "group_closed"),
            (409, Some(7), "group_pending"),
            (409, Some(8), "group_member"),
            (429, None, "too_many_attempts"),
        ];
        let url = format!("{}/v1/groups/{group_id}/users", self.urls.groups);
        self.call(cookie, None, Method::POST, &url, Some(&json!({})), NAMED)
            .await?;
        Ok(())
    }
}
