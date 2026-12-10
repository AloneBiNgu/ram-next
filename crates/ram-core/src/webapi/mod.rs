//! Local Web API, compatible with upstream's (`AccountManager.SendResponse`, `Classes/WebServer.cs`): scripts call
//! `http://localhost:7963/<Method>` (raw text) or `/v2/<Method>` (`{"Success":bool,"Message":...}`), with upstream's
//! parameter names, replies and status codes (200 ok, 400 failed, 401 refused, 404 unknown).
//!
//! Gates, in upstream's order, safer where upstream leaked:
//! 1. A request from another machine without `allow_external_connections` → 401. Without it, a `Host` header other
//!    than `localhost`/`127.0.0.1`/`[::1]` (any port) → 403, so a web page cannot reach the API through DNS
//!    rebinding. `/favicon.ico` → empty, `/Running` → `true` (both otherwise ungated, like upstream).
//! 2. `every_request_requires_password`, or any request from another machine → `?Password=` must match a configured
//!    password of at least [`PASSWORD_MIN`] characters.
//! 3. Every method that reads or changes an account or a cookie, or launches ([`METHODS`] with a flag), needs that
//!    password (upstream let a missing one pass, and did not gate `ImportCookie`/`SetAvatar`/blocks/`SetServer`)
//!    and its allow flag, both checked before the account is looked up.
//! 4. `GetAccountsJson?IncludeCookies=true` shows cookies only with `allow_get_cookie` (upstream's check was
//!    inverted); `SetDescription` respects its flag (upstream missed a `return`).
//!
//! [`handle`] holds no socket code; [`server`] is the listener.

pub mod password;
pub mod server;

use std::{
    collections::{BTreeMap, VecDeque},
    sync::Mutex,
};

use chrono::{DateTime, Local, NaiveDateTime, Utc};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::{
    AppResult,
    account::{ALIAS_MAX, Account, DESCRIPTION_MAX, Secret},
    launch::vip::{self, JoinInput},
    net::loopback_host,
    settings::WebServer,
    utils::NamedUser,
};

/// Upstream's minimum password length.
pub const PASSWORD_MIN: usize = 6;
/// `SetRecommendedServer` remembers this many servers it already sent an account to (upstream: 100).
const ATTEMPTED_MAX: usize = 100;
/// `SetRecommendedServer` tries at most this many servers per call (upstream: 10).
const RECOMMENDED_TRIES: usize = 10;
/// `LastUsed` of an account never used: .NET `DateTime.MinValue` as a Roblox tick (upstream's value).
const NEVER_USED_TICK: f64 = -62_135_596_800.0;

/// The allow flag a method needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flag {
    GetCookie,
    GetAccounts,
    LaunchAccount,
    AccountEditing,
}

impl Flag {
    fn on(self, ws: &WebServer) -> bool {
        match self {
            Self::GetCookie => ws.allow_get_cookie,
            Self::GetAccounts => ws.allow_get_accounts,
            Self::LaunchAccount => ws.allow_launch_account,
            Self::AccountEditing => ws.allow_account_editing,
        }
    }
}

/// Every method upstream answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    GetAccounts,
    GetAccountsJson,
    ImportCookie,
    GetCookie,
    LaunchAccount,
    FollowUser,
    GetCsrfToken,
    GetAlias,
    GetDescription,
    BlockUser,
    UnblockUser,
    GetBlockedList,
    UnblockEveryone,
    SetServer,
    SetRecommendedServer,
    GetField,
    SetField,
    RemoveField,
    SetAvatar,
    SetAlias,
    SetDescription,
    AppendDescription,
}

impl Method {
    /// Methods that take no `?Account=`.
    fn account_free(self) -> bool {
        matches!(self, Self::GetAccounts | Self::GetAccountsJson | Self::ImportCookie)
    }
}

/// Each method's URL name (upstream's, case-sensitive) and the flag it needs here. A method with a flag also needs
/// the password.
pub const METHODS: &[(&str, Method, Option<Flag>)] = &[
    ("GetAccounts", Method::GetAccounts, Some(Flag::GetAccounts)),
    ("GetAccountsJson", Method::GetAccountsJson, Some(Flag::GetAccounts)),
    ("ImportCookie", Method::ImportCookie, Some(Flag::AccountEditing)),
    ("GetCookie", Method::GetCookie, Some(Flag::GetCookie)),
    ("LaunchAccount", Method::LaunchAccount, Some(Flag::LaunchAccount)),
    ("FollowUser", Method::FollowUser, Some(Flag::LaunchAccount)),
    ("GetCSRFToken", Method::GetCsrfToken, None),
    ("GetAlias", Method::GetAlias, None),
    ("GetDescription", Method::GetDescription, None),
    ("BlockUser", Method::BlockUser, Some(Flag::AccountEditing)),
    ("UnblockUser", Method::UnblockUser, Some(Flag::AccountEditing)),
    ("GetBlockedList", Method::GetBlockedList, None),
    ("UnblockEveryone", Method::UnblockEveryone, Some(Flag::AccountEditing)),
    ("SetServer", Method::SetServer, Some(Flag::LaunchAccount)),
    (
        "SetRecommendedServer",
        Method::SetRecommendedServer,
        Some(Flag::LaunchAccount),
    ),
    ("GetField", Method::GetField, None),
    ("SetField", Method::SetField, Some(Flag::AccountEditing)),
    ("RemoveField", Method::RemoveField, Some(Flag::AccountEditing)),
    ("SetAvatar", Method::SetAvatar, Some(Flag::AccountEditing)),
    ("SetAlias", Method::SetAlias, Some(Flag::AccountEditing)),
    ("SetDescription", Method::SetDescription, Some(Flag::AccountEditing)),
    (
        "AppendDescription",
        Method::AppendDescription,
        Some(Flag::AccountEditing),
    ),
];

/// What the handler needs from the settings: the flags and the saved password.
pub struct Config {
    pub settings: WebServer,
    pub password: Option<Secret>,
}

/// The app side: store, launch (S3), servers and avatar (S4), utilities (S5). Calls may block (the listener runs
/// each request on its own thread). Account ids are Roblox user ids.
pub trait WebApiHost {
    fn config(&self) -> Config;
    /// Every account, in the app's order.
    fn accounts(&self) -> AppResult<Vec<Account>>;
    /// A fresh CSRF token for the account (upstream's "session alive" check); an error = invalid account.
    fn csrf_token(&self, id: u64) -> AppResult<String>;
    /// The last CSRF token seen for this cookie, without a network call.
    fn cached_csrf(&self, cookie: &str) -> Option<String>;
    /// Validates the cookie with Roblox and adds (or refreshes) its account.
    fn import_cookie(&self, cookie: &str) -> AppResult<()>;
    /// Queues a join, as the Join panel does; returns once queued.
    fn launch(&self, id: u64, target: JoinInput) -> AppResult<()>;
    fn user_id(&self, name: &str) -> AppResult<u64>;
    /// Changes the account in the store (saved shortly after).
    fn edit(&self, id: u64, f: &mut dyn FnMut(&mut Account)) -> AppResult<()>;
    fn set_blocked(&self, id: u64, user: u64, block: bool) -> AppResult<()>;
    fn blocked(&self, id: u64) -> AppResult<Vec<NamedUser>>;
    /// Starts unblocking everyone in the background; an error = it could not start.
    fn unblock_everyone(&self, id: u64) -> AppResult<()>;
    fn set_server(&self, id: u64, place: u64, job: &str) -> AppResult<String>;
    /// JobIds of public servers of `place` with room, fullest first.
    fn servers(&self, place: u64) -> AppResult<Vec<String>>;
    /// Returns the asset ids Roblox refused.
    fn set_avatar(&self, id: u64, avatar: &Map<String, Value>) -> AppResult<Vec<u64>>;
    /// Servers `SetRecommendedServer` already sent an account to, across calls.
    fn attempted_joins(&self) -> &Mutex<VecDeque<String>>;
}

/// One HTTP request as the handler sees it. No `Debug`: the query may hold the password.
pub struct Request {
    /// URL path, e.g. `/v2/GetAccounts`.
    pub path: String,
    /// Raw query string without `?`.
    pub query: String,
    pub body: String,
    /// The `Host` header (empty when the client sent none).
    pub host: String,
    /// From this machine (loopback peer).
    pub local: bool,
}

impl Request {
    /// A query parameter, percent- and `+`-decoded; names match case-insensitively (.NET `QueryString`).
    pub fn param(&self, name: &str) -> Option<String> {
        crate::net::query_param(&self.query, name)
    }

    /// A parameter that is present and not empty (upstream's `string.IsNullOrEmpty` checks).
    fn given(&self, name: &str) -> Option<String> {
        self.param(name).filter(|v| !v.is_empty())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Response {
    pub status: u16,
    pub body: String,
    /// The method, when it is one of [`METHODS`] (for the request log).
    pub method: Option<&'static str>,
    /// The account the request named, once found.
    pub account_id: Option<u64>,
}

impl Response {
    /// The request log line: method, account id, status. Never the query (password, cookie) or the body.
    pub fn log_line(&self) -> String {
        let account = self.account_id.map_or_else(|| "-".into(), |id| id.to_string());
        format!(
            "webapi: {} account {account} -> {}",
            self.method.unwrap_or("(other)"),
            self.status
        )
    }
}

/// Builds replies the way upstream's `Reply` did.
struct Out {
    v2: bool,
    method: Option<&'static str>,
    account_id: Option<u64>,
}

impl Out {
    /// Status `code`, or by default 200 on success and 400 otherwise; v2 wraps `msg`, raw mode sends `raw` or else
    /// `msg`.
    fn reply(&self, msg: &str, success: bool, code: Option<u16>, raw: Option<&str>) -> Response {
        let status = code.unwrap_or(if success { 200 } else { 400 });
        let body = if self.v2 {
            format!(
                "{{\"Success\":{success},\"Message\":{}}}",
                serde_json::to_string(msg).unwrap_or_default()
            )
        } else {
            raw.unwrap_or(msg).to_owned()
        };
        Response {
            status,
            body,
            method: self.method,
            account_id: self.account_id,
        }
    }

    fn ok(&self, msg: &str) -> Response {
        self.reply(msg, true, None, None)
    }

    fn fail(&self, msg: &str) -> Response {
        self.reply(msg, false, None, None)
    }

    fn bad_password(&self) -> Response {
        self.reply(
            "Invalid Password, make sure your password contains 6 or more characters",
            false,
            Some(401),
            Some("Invalid Password"),
        )
    }

    fn not_found(&self) -> Response {
        self.reply("404 not found", false, Some(404), None)
    }

    fn invalid_account(&self) -> Response {
        self.reply(
            "Invalid Account, the account's cookie may have expired and resulted in the account being logged out",
            false,
            None,
            Some("Invalid Account"),
        )
    }

    /// An app call's result as a reply: its text on success, its error message on failure.
    fn done(&self, r: AppResult<String>) -> Response {
        match r {
            Ok(m) => self.ok(&m),
            Err(e) => self.fail(&e.message),
        }
    }
}

/// One request being answered: what was asked, the app, and how replies are shaped.
struct Cx<'a> {
    req: &'a Request,
    host: &'a dyn WebApiHost,
    out: Out,
}

/// Equal strings, compared in time that depends only on the length.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Upstream's `ToRobloxTick`: seconds since 1970 of the *local* wall clock, plus milliseconds as a fraction.
pub fn roblox_tick(t: Option<DateTime<Utc>>) -> f64 {
    t.map_or(NEVER_USED_TICK, |t| tick_of(t.with_timezone(&Local).naive_local()))
}

fn tick_of(local: NaiveDateTime) -> f64 {
    let t = local.and_utc();
    t.timestamp() as f64 + f64::from(t.timestamp_subsec_millis()) / 1000.0
}

/// One `GetAccountsJson` entry, fields in upstream's order and names.
#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct AccountJson<'a> {
    username: &'a str,
    #[serde(rename = "UserID")]
    user_id: u64,
    alias: &'a str,
    description: &'a str,
    group: &'a str,
    #[serde(rename = "CSRFToken")]
    csrf_token: Option<String>,
    last_used: f64,
    cookie: Option<&'a str>,
    fields: &'a BTreeMap<String, String>,
}

/// Answers one request.
pub fn handle(req: &Request, host: &dyn WebApiHost) -> Response {
    let (v2, path) = match req.path.strip_prefix("/v2") {
        Some(p) if p.starts_with('/') => (true, p),
        _ => (false, req.path.as_str()),
    };
    let mut cx = Cx {
        req,
        host,
        out: Out {
            v2,
            method: None,
            account_id: None,
        },
    };
    let cfg = host.config();
    let ws = &cfg.settings;
    if !req.local && !ws.allow_external_connections {
        return cx
            .out
            .reply("External connections are not allowed", false, Some(401), Some(""));
    }
    // Local peers must name a loopback host even with external connections on (DNS rebinding);
    // other machines are covered by the password requirement instead.
    if req.local && !loopback_host(&req.host) {
        return cx.out.reply("Host not allowed", false, Some(403), None);
    }
    if path == "/favicon.ico" {
        return Response {
            status: 200,
            body: String::new(),
            method: None,
            account_id: None,
        };
    }
    if path == "/Running" {
        return cx
            .out
            .reply("Roblox Account Manager is running", true, None, Some("true"));
    }
    let configured = cfg
        .password
        .as_ref()
        .map(Secret::expose)
        .filter(|p| p.chars().count() >= PASSWORD_MIN);
    let password_ok = match (configured, req.param("Password")) {
        (Some(c), Some(p)) => same(c, &p),
        _ => false,
    };
    if (ws.every_request_requires_password || !req.local) && !password_ok {
        return cx.out.bad_password();
    }
    let Some(&(name, method, flag)) = METHODS.iter().find(|(m, ..)| path.strip_prefix('/') == Some(*m)) else {
        return cx.out.not_found();
    };
    cx.out.method = Some(name);
    if let Some(flag) = flag {
        if !password_ok {
            return cx.out.bad_password();
        }
        if !flag.on(ws) {
            return cx.out.reply(
                &format!("Method `{name}` not allowed"),
                false,
                Some(401),
                Some("Method not allowed"),
            );
        }
    }
    if method.account_free() {
        return account_free(&cx, method, ws);
    }
    let Some(key) = req.given("Account") else {
        return cx.out.fail("Empty Account");
    };
    let accounts = match host.accounts() {
        Ok(a) => a,
        Err(e) => return cx.out.fail(&e.message),
    };
    let Some(account) = accounts
        .into_iter()
        .find(|a| a.username == key || a.user_id.to_string() == key)
    else {
        return cx.out.invalid_account();
    };
    cx.out.account_id = Some(account.user_id);
    let Ok(token) = host.csrf_token(account.user_id) else {
        return cx.out.invalid_account();
    };
    account_method(&cx, method, &account, &key, token)
}

fn account_free(cx: &Cx, method: Method, ws: &WebServer) -> Response {
    let (req, host, out) = (cx.req, cx.host, &cx.out);
    if method == Method::ImportCookie {
        let ok = req.given("Cookie").is_some_and(|c| host.import_cookie(&c).is_ok());
        let msg = if ok {
            "Cookie successfully imported"
        } else {
            "[ImportCookie] An error was encountered importing the cookie"
        };
        return out.reply(msg, ok, None, Some(if ok { "true" } else { "false" }));
    }
    let accounts = match host.accounts() {
        Ok(a) => a,
        Err(e) => return out.fail(&e.message),
    };
    let group = req.given("Group");
    let listed = accounts.iter().filter(|a| group.as_ref().is_none_or(|g| &a.group == g));
    if method == Method::GetAccounts {
        let names: Vec<&str> = listed.map(|a| a.username.as_str()).collect();
        return out.ok(&names.join(","));
    }
    // GetAccountsJson. The password was checked by the gate; cookies need their own flag too.
    let cookies = req.param("IncludeCookies").as_deref() == Some("true") && ws.allow_get_cookie;
    let list: Vec<AccountJson> = listed
        .map(|a| AccountJson {
            username: &a.username,
            user_id: a.user_id,
            alias: &a.alias,
            description: &a.description,
            group: &a.group,
            csrf_token: host.cached_csrf(a.cookie.expose()),
            last_used: roblox_tick(a.last_use),
            cookie: cookies.then(|| a.cookie.expose()),
            fields: &a.fields,
        })
        .collect();
    out.ok(&serde_json::to_string(&list).unwrap_or_default())
}

fn account_method(cx: &Cx, method: Method, a: &Account, key: &str, token: String) -> Response {
    let (req, host, out) = (cx.req, cx.host, &cx.out);
    let id = a.user_id;
    let edit = |f: &mut dyn FnMut(&mut Account), msg: String| out.done(host.edit(id, f).map(|()| msg));
    let body = req.body.as_str();
    match method {
        Method::GetCookie => out.ok(a.cookie.expose()),
        Method::LaunchAccount => launch(cx, id, key),
        Method::FollowUser => {
            let Some(user) = req.given("Username") else {
                return out.fail("Invalid Username Parameter");
            };
            let user_id = match host.user_id(&user) {
                Ok(u) => u,
                Err(e) => return out.fail(&format!("Failed to get UserId: {}", e.message)),
            };
            let target = JoinInput {
                follow: user_id.to_string(),
                ..JoinInput::default()
            };
            out.done(
                host.launch(id, target)
                    .map(|()| format!("Joining {user}'s game on {key}")),
            )
        }
        Method::GetCsrfToken => out.ok(&token),
        Method::GetAlias => out.ok(&a.alias),
        Method::GetDescription => out.ok(&a.description),
        Method::BlockUser | Method::UnblockUser => {
            let Some(user) = req.given("UserId") else {
                return out.not_found();
            };
            let Ok(user) = user.trim().parse() else {
                return out.fail("Invalid UserId");
            };
            let block = method == Method::BlockUser;
            let verb = if block { "Blocked" } else { "Unblocked" };
            out.done(host.set_blocked(id, user, block).map(|()| format!("{verb} {user}")))
        }
        Method::GetBlockedList => out.done(host.blocked(id).map(|users| {
            let list: Vec<Value> = users
                .iter()
                .map(|u| serde_json::json!({ "userId": u.id, "name": u.name }))
                .collect();
            serde_json::json!({ "blockedUsers": list }).to_string()
        })),
        Method::UnblockEveryone => out.done(host.unblock_everyone(id).map(|()| "Unblocking Everyone".into())),
        Method::SetServer => {
            let (Some(place), Some(job)) = (req.given("PlaceId"), req.given("JobId")) else {
                return out.not_found();
            };
            let Ok(place) = place.trim().parse() else {
                return out.fail("Invalid PlaceId");
            };
            out.done(host.set_server(id, place, &job))
        }
        Method::SetRecommendedServer => recommended_server(cx, a),
        Method::GetField => match req.given("Field") {
            Some(f) => out.ok(a.fields.get(&f).map_or("", String::as_str)),
            None => out.not_found(),
        },
        Method::SetField => {
            let (Some(f), Some(v)) = (req.given("Field"), req.given("Value")) else {
                return out.not_found();
            };
            let msg = format!("Set Field {f} to {v} for {}", a.username);
            edit(
                &mut |acc: &mut Account| _ = acc.fields.insert(f.clone(), v.clone()),
                msg,
            )
        }
        Method::RemoveField => {
            let Some(f) = req.given("Field") else {
                return out.not_found();
            };
            let msg = format!("Removed Field {f} from {}", a.username);
            edit(&mut |acc: &mut Account| _ = acc.fields.remove(&f), msg)
        }
        Method::SetAvatar => {
            let Ok(Value::Object(avatar)) = serde_json::from_str(body) else {
                return out.not_found();
            };
            out.done(
                host.set_avatar(id, &avatar)
                    .map(|_| format!("Attempting to set avatar of {} to {body}", a.username)),
            )
        }
        Method::SetAlias | Method::SetDescription | Method::AppendDescription => {
            if body.is_empty() {
                return out.not_found();
            }
            let alias = method == Method::SetAlias;
            let (max, value, msg) = match method {
                Method::SetAlias => (
                    ALIAS_MAX,
                    body.trim().to_owned(),
                    format!("Set Alias of {} to {body}", a.username),
                ),
                Method::SetDescription => (
                    DESCRIPTION_MAX,
                    body.to_owned(),
                    format!("Set Description of {} to {body}", a.username),
                ),
                _ => (
                    DESCRIPTION_MAX,
                    format!("{}{body}", a.description),
                    format!("Appended Description of {} with {body}", a.username),
                ),
            };
            if value.chars().count() > max {
                return out.fail(&format!("Longer than {max} characters"));
            }
            edit(
                &mut |acc: &mut Account| {
                    if alias {
                        acc.alias.clone_from(&value);
                    } else {
                        acc.description.clone_from(&value);
                    }
                },
                msg,
            )
        }
        // Answered before the account lookup.
        Method::GetAccounts | Method::GetAccountsJson | Method::ImportCookie => out.not_found(),
    }
}

/// `LaunchAccount?PlaceId=&JobId=&FollowUser=true&JoinVIP=true`: with `FollowUser`, PlaceId is the user to follow;
/// with `JoinVIP`, JobId is a private server link code (or a `privateServerLinkCode=` link).
fn launch(cx: &Cx, id: u64, key: &str) -> Response {
    let (req, out) = (cx.req, &cx.out);
    let Some(place) = req.param("PlaceId").and_then(|p| p.trim().parse::<u64>().ok()) else {
        return out.reply("Invalid PlaceId provided", false, None, Some("Invalid PlaceId"));
    };
    let job = req.param("JobId").unwrap_or_default();
    let target = if req.param("FollowUser").as_deref() == Some("true") {
        JoinInput {
            follow: place.to_string(),
            ..JoinInput::default()
        }
    } else if req.param("JoinVIP").as_deref() == Some("true") {
        if vip::is_guid(job.trim()) {
            return out
                .fail("JoinVIP needs a private server link code (privateServerLinkCode=...), not an access code");
        }
        let vip = if job.contains('=') {
            job
        } else {
            format!("privateServerLinkCode={job}")
        };
        JoinInput {
            place: place.to_string(),
            vip,
            ..JoinInput::default()
        }
    } else {
        JoinInput {
            place: place.to_string(),
            job,
            ..JoinInput::default()
        }
    };
    out.done(
        cx.host
            .launch(id, target)
            .map(|()| format!("Launched {key} to {place}")),
    )
}

/// `SetRecommendedServer[?PlaceId=]`: puts the account in the first public server with room (fullest first) that
/// no earlier call used, trying at most 10. Without PlaceId: the account's saved PlaceId.
fn recommended_server(cx: &Cx, a: &Account) -> Response {
    let (host, out) = (cx.host, &cx.out);
    let place = cx
        .req
        .given("PlaceId")
        .or_else(|| a.fields.get("SavedPlaceId").cloned())
        .and_then(|p| p.trim().parse::<u64>().ok());
    let Some(place) = place else {
        return out.fail("Invalid PlaceId");
    };
    let servers = match host.servers(place) {
        Ok(s) => s,
        Err(e) => return out.fail(&e.message),
    };
    let mut last = None;
    let mut tries = 0;
    for job in servers {
        if tries == RECOMMENDED_TRIES {
            return out.fail("Too many failed attempts");
        }
        {
            let mut seen = host.attempted_joins().lock().unwrap_or_else(|e| e.into_inner());
            if seen.contains(&job) {
                continue;
            }
            if seen.len() >= ATTEMPTED_MAX {
                seen.pop_front();
            }
            seen.push_back(job.clone());
        }
        tries += 1;
        match host.set_server(a.user_id, place, &job) {
            Ok(m) => return out.ok(&m),
            Err(e) => last = Some(e.message),
        }
    }
    out.fail(&last.unwrap_or_else(|| "No server with room".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn tick_is_local_seconds_with_millis() {
        let t = NaiveDate::from_ymd_opt(2024, 1, 2)
            .unwrap()
            .and_hms_milli_opt(3, 4, 5, 678)
            .unwrap();
        assert_eq!(tick_of(t), 1_704_164_645.678);
        assert_eq!(roblox_tick(None), NEVER_USED_TICK);
    }

    #[test]
    fn same_compares_whole_strings() {
        assert!(same("hunter22", "hunter22"));
        assert!(!same("hunter22", "hunter23"));
        assert!(!same("hunter22", "hunter2"));
        assert!(!same("", "x"));
    }
}
