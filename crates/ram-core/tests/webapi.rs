//! `ram_core::webapi::handle` against a fake host: the gate matrix, every method's reply, output formats.

use std::{
    collections::{BTreeMap, VecDeque},
    sync::Mutex,
};

use chrono::{TimeZone, Utc};
use ram_core::{
    AppError, AppResult,
    account::{Account, Secret},
    launch::vip::JoinInput,
    settings::WebServer,
    utils::NamedUser,
    webapi::{Config, METHODS, Request, Response, WebApiHost, handle, roblox_tick},
};
use serde_json::{Map, Value};

const PASSWORD: &str = "hunter22";
const ALICE_COOKIE: &str = "_|WARNING|FAKE-ALICE-COOKIE";

struct Fake {
    settings: WebServer,
    password: Option<String>,
    accounts: Mutex<Vec<Account>>,
    calls: Mutex<Vec<String>>,
    attempted: Mutex<VecDeque<String>>,
    servers_served: Mutex<u32>,
}

fn account(id: u64, name: &str, cookie: &str) -> Account {
    let mut a = Account::new(id, name, Secret::new(cookie));
    a.last_use = None;
    a
}

impl Fake {
    fn new(settings: WebServer, password: Option<&str>) -> Self {
        let mut alice = account(1, "alice", ALICE_COOKIE);
        alice.alias = "Al".into();
        alice.description = "d".into();
        alice.group = "Farm".into();
        alice.fields = BTreeMap::from([("k".into(), "v".into())]);
        alice.last_use = Some(Utc.with_ymd_and_hms(2024, 1, 2, 3, 4, 5).unwrap());
        Self {
            settings,
            password: password.map(Into::into),
            accounts: Mutex::new(vec![
                alice,
                account(2, "bob", "_|WARNING|FAKE-BOB"),
                account(3, "expired", "_|WARNING|FAKE-DEAD"),
            ]),
            calls: Mutex::default(),
            attempted: Mutex::default(),
            servers_served: Mutex::new(0),
        }
    }

    fn call(&self, c: String) {
        self.calls.lock().unwrap().push(c);
    }

    fn alice(&self) -> Account {
        self.accounts.lock().unwrap()[0].clone()
    }
}

fn err(m: &str) -> AppError {
    AppError::new("x", m)
}

impl WebApiHost for Fake {
    fn config(&self) -> Config {
        Config {
            settings: self.settings.clone(),
            password: self.password.as_deref().map(Secret::new),
        }
    }
    fn accounts(&self) -> AppResult<Vec<Account>> {
        Ok(self.accounts.lock().unwrap().clone())
    }
    fn csrf_token(&self, id: u64) -> AppResult<String> {
        if id == 3 {
            Err(err("expired"))
        } else {
            Ok(format!("tok-{id}"))
        }
    }
    fn cached_csrf(&self, cookie: &str) -> Option<String> {
        (cookie == ALICE_COOKIE).then(|| "cached".into())
    }
    fn import_cookie(&self, cookie: &str) -> AppResult<()> {
        self.call("import".into());
        if cookie == "GOOD" {
            Ok(())
        } else {
            Err(err("bad cookie"))
        }
    }
    fn launch(&self, id: u64, t: JoinInput) -> AppResult<()> {
        self.call(format!(
            "launch {id} place={} job={} vip={} follow={}",
            t.place, t.job, t.vip, t.follow
        ));
        Ok(())
    }
    fn user_id(&self, name: &str) -> AppResult<u64> {
        if name == "bob" { Ok(2) } else { Err(err("no such user")) }
    }
    fn edit(&self, id: u64, f: &mut dyn FnMut(&mut Account)) -> AppResult<()> {
        let mut list = self.accounts.lock().unwrap();
        f(list.iter_mut().find(|a| a.user_id == id).unwrap());
        Ok(())
    }
    fn set_blocked(&self, id: u64, user: u64, block: bool) -> AppResult<()> {
        self.call(format!("block {id} {user} {block}"));
        Ok(())
    }
    fn blocked(&self, _: u64) -> AppResult<Vec<NamedUser>> {
        Ok(vec![NamedUser {
            id: 5,
            name: "eve".into(),
        }])
    }
    fn unblock_everyone(&self, id: u64) -> AppResult<()> {
        self.call(format!("unblock_all {id}"));
        Ok(())
    }
    fn set_server(&self, id: u64, place: u64, job: &str) -> AppResult<String> {
        self.call(format!("set_server {id} {place} {job}"));
        if job == "full" {
            Err(err("The game is full"))
        } else {
            Ok("Success".into())
        }
    }
    fn servers(&self, _: u64) -> AppResult<Vec<String>> {
        let mut n = self.servers_served.lock().unwrap();
        *n += 1;
        Ok(vec!["full".into(), format!("s{n}"), format!("t{n}")])
    }
    fn set_avatar(&self, id: u64, avatar: &Map<String, Value>) -> AppResult<Vec<u64>> {
        self.call(format!("avatar {id} {}", Value::Object(avatar.clone())));
        Ok(Vec::new())
    }
    fn attempted_joins(&self) -> &Mutex<VecDeque<String>> {
        &self.attempted
    }
}

fn get(host: &Fake, path: &str, query: &str) -> Response {
    send(host, path, query, "", true)
}

fn send(host: &Fake, path: &str, query: &str, body: &str, local: bool) -> Response {
    send_as(host, "localhost:7963", path, query, body, local)
}

fn send_as(host: &Fake, host_header: &str, path: &str, query: &str, body: &str, local: bool) -> Response {
    handle(
        &Request {
            path: path.into(),
            query: query.into(),
            body: body.into(),
            host: host_header.into(),
            local,
        },
        host,
    )
}

fn all_on() -> WebServer {
    WebServer {
        enabled: true,
        allow_get_cookie: true,
        allow_get_accounts: true,
        allow_launch_account: true,
        allow_account_editing: true,
        ..WebServer::default()
    }
}

/// Parameters every method needs to succeed against the fake.
const GOOD: &str = "Account=alice&PlaceId=1&JobId=j&Username=bob&UserId=5&Field=k&Value=v&Cookie=GOOD";

#[derive(Debug, Clone, Copy, PartialEq)]
enum Pw {
    NotConfigured,
    Wrong,
    Missing,
    Right,
}

#[test]
fn gate_matrix_every_method_password_and_flag_in_both_modes() {
    for &(method, _, flag) in METHODS {
        for pw in [Pw::NotConfigured, Pw::Wrong, Pw::Missing, Pw::Right] {
            for flag_on in [false, true] {
                for v2 in [false, true] {
                    let settings = if flag_on {
                        all_on()
                    } else {
                        WebServer {
                            enabled: true,
                            ..WebServer::default()
                        }
                    };
                    let host = Fake::new(settings, (pw != Pw::NotConfigured).then_some(PASSWORD));
                    let password = match pw {
                        Pw::Wrong => "&Password=hunter23",
                        Pw::Missing => "",
                        _ => "&Password=hunter22",
                    };
                    let body = if method == "SetAvatar" {
                        r#"{"assets":[]}"#
                    } else {
                        "text"
                    };
                    let path = format!("{}/{method}", if v2 { "/v2" } else { "" });
                    let res = send(&host, &path, &format!("{GOOD}{password}"), body, true);
                    let open = flag.is_none() || (pw == Pw::Right && flag_on);
                    let case = format!("{method} {pw:?} flag={flag_on} v2={v2}: {}", res.body);
                    assert_eq!(res.status, if open { 200 } else { 401 }, "{case}");
                    assert_eq!(res.method, Some(method), "{case}");
                    if v2 {
                        let j: Value = serde_json::from_str(&res.body).expect(&case);
                        assert_eq!(j["Success"], Value::Bool(open), "{case}");
                    } else if !open {
                        let want = if pw == Pw::Right {
                            "Method not allowed"
                        } else {
                            "Invalid Password"
                        };
                        assert_eq!(res.body, want, "{case}");
                    }
                    if !open {
                        assert!(host.calls.lock().unwrap().is_empty(), "{case}: nothing ran");
                        assert_eq!(res.account_id, None, "{case}: refused before the account lookup");
                    }
                }
            }
        }
    }
}

#[test]
fn running_and_favicon_are_ungated() {
    let host = Fake::new(
        WebServer {
            every_request_requires_password: true,
            ..WebServer::default()
        },
        None,
    );
    let r = get(&host, "/Running", "");
    assert_eq!((r.status, r.body.as_str()), (200, "true"));
    let r = get(&host, "/v2/Running", "");
    assert_eq!(
        r.body,
        r#"{"Success":true,"Message":"Roblox Account Manager is running"}"#
    );
    let r = get(&host, "/favicon.ico", "");
    assert_eq!((r.status, r.body.as_str()), (200, ""));
    assert_eq!(get(&host, "/GetAlias", "Account=alice").status, 401);
}

#[test]
fn foreign_host_header_from_a_local_peer_is_refused() {
    let host = Fake::new(all_on(), Some(PASSWORD));
    let q = "Password=hunter22";
    for ok in [
        "localhost",
        "LOCALHOST:7963",
        "127.0.0.1:7963",
        "[::1]",
        "[::1]:7963",
        "",
    ] {
        assert_eq!(send_as(&host, ok, "/GetAccounts", q, "", true).status, 200, "{ok}");
    }
    // DNS rebinding: a page on evil.example resolved to 127.0.0.1 still sends its own Host.
    for bad in [
        "evil.example",
        "evil.example:7963",
        "localhost.evil.example",
        "127.0.0.1.nip.io",
        "[::1]x",
        "localhost:abc",
    ] {
        let r = send_as(&host, bad, "/GetAccounts", q, "", true);
        assert_eq!((r.status, r.body.as_str()), (403, "Host not allowed"), "{bad}");
        assert_eq!(send_as(&host, bad, "/Running", "", "", true).status, 403, "{bad}");
    }
    let v2 = send_as(&host, "evil.example", "/v2/Running", "", "", true);
    assert_eq!(v2.body, r#"{"Success":false,"Message":"Host not allowed"}"#);
    let ext = Fake::new(
        WebServer {
            allow_external_connections: true,
            ..all_on()
        },
        Some(PASSWORD),
    );
    assert_eq!(
        send_as(&ext, "192.168.1.5:7963", "/GetAccounts", q, "", false).status,
        200
    );
    assert_eq!(
        send_as(&ext, "192.168.1.5:7963", "/GetAccounts", "", "", false).status,
        401
    );
    // A rebinding page resolves to 127.0.0.1, so it arrives as a local peer: still refused.
    assert_eq!(send_as(&ext, "evil.example", "/GetAccounts", "", "", true).status, 403);
}

#[test]
fn every_request_requires_password() {
    let on = WebServer {
        every_request_requires_password: true,
        ..WebServer::default()
    };
    let host = Fake::new(on.clone(), Some(PASSWORD));
    assert_eq!(get(&host, "/GetAlias", "Account=alice").status, 401);
    assert_eq!(get(&host, "/GetAlias", "Account=alice&Password=nope").status, 401);
    let r = get(&host, "/GetAlias", "Account=alice&Password=hunter22");
    assert_eq!((r.status, r.body.as_str()), (200, "Al"));
    // Turned on without a password (or a short one): nothing but /Running answers.
    let short = Fake::new(on, Some("12345"));
    assert_eq!(get(&short, "/GetAlias", "Account=alice&Password=12345").status, 401);
}

#[test]
fn other_machines_need_external_connections_and_the_password() {
    let host = Fake::new(all_on(), Some(PASSWORD));
    let r = send(&host, "/Running", "", "", false);
    assert_eq!((r.status, r.body.as_str()), (401, ""), "external connections off");
    let ext = Fake::new(
        WebServer {
            allow_external_connections: true,
            ..all_on()
        },
        Some(PASSWORD),
    );
    assert_eq!(send(&ext, "/Running", "", "", false).body, "true");
    assert_eq!(send(&ext, "/GetAlias", "Account=alice", "", false).status, 401);
    assert_eq!(
        send(&ext, "/GetAlias", "Account=alice&Password=hunter22", "", false).status,
        200
    );
}

#[test]
fn password_is_decoded_like_a_query_value() {
    let host = Fake::new(all_on(), Some("p@ss word&1"));
    let r = get(&host, "/GetAccounts", "password=p%40ss+word%261");
    assert_eq!(r.status, 200, "{}", r.body);
}

#[test]
fn include_cookies_needs_get_cookie_flag() {
    let no_cookie_flag = Fake::new(
        WebServer {
            allow_get_cookie: false,
            ..all_on()
        },
        Some(PASSWORD),
    );
    let q = "IncludeCookies=true&Password=hunter22";
    let r = get(&no_cookie_flag, "/GetAccountsJson", q);
    let j: Value = serde_json::from_str(&r.body).unwrap();
    assert_eq!(
        j[0]["Cookie"],
        Value::Null,
        "upstream showed cookies here (inverted check)"
    );
    let host = Fake::new(all_on(), Some(PASSWORD));
    let j: Value = serde_json::from_str(&get(&host, "/GetAccountsJson", q).body).unwrap();
    assert_eq!(j[0]["Cookie"], ALICE_COOKIE);
    let j: Value = serde_json::from_str(&get(&host, "/GetAccountsJson", "Password=hunter22").body).unwrap();
    assert_eq!(j[0]["Cookie"], Value::Null, "only when asked");
}

#[test]
fn set_description_respects_its_flag() {
    let host = Fake::new(
        WebServer {
            allow_account_editing: false,
            ..all_on()
        },
        Some(PASSWORD),
    );
    let r = send(&host, "/SetDescription", "Account=alice&Password=hunter22", "new", true);
    assert_eq!((r.status, r.body.as_str()), (401, "Method not allowed"));
    assert_eq!(host.alice().description, "d", "upstream changed it anyway");
}

#[test]
fn account_by_name_or_id_and_bad_accounts() {
    let host = Fake::new(all_on(), Some(PASSWORD));
    assert_eq!(get(&host, "/GetAlias", "Account=alice").body, "Al");
    let r = get(&host, "/GetAlias", "Account=1");
    assert_eq!((r.status, r.body.as_str(), r.account_id), (200, "Al", Some(1)));
    let r = get(&host, "/GetAlias", "");
    assert_eq!((r.status, r.body.as_str()), (400, "Empty Account"));
    for who in ["nobody", "expired"] {
        let r = get(&host, "/GetAlias", &format!("Account={who}"));
        assert_eq!((r.status, r.body.as_str()), (400, "Invalid Account"), "{who}");
        let r = get(&host, "/v2/GetAlias", &format!("Account={who}"));
        assert!(r.body.contains("the account's cookie may have expired"), "{who}");
    }
    assert_eq!(get(&host, "/GetCSRFToken", "Account=bob").body, "tok-2");
}

#[test]
fn unknown_method_is_404() {
    let host = Fake::new(all_on(), Some(PASSWORD));
    let r = get(&host, "/Nope", "Account=alice");
    assert_eq!((r.status, r.body.as_str(), r.method), (404, "404 not found", None));
    let r = get(&host, "/v2/getaccounts", "Password=hunter22");
    assert_eq!(r.status, 404, "method names are case-sensitive, as upstream");
    assert_eq!(r.body, r#"{"Success":false,"Message":"404 not found"}"#);
    // A method missing its parameters is unknown too (upstream fell through to 404).
    assert_eq!(get(&host, "/GetField", "Account=alice").status, 404);
}

#[test]
fn get_accounts_csv_and_json_goldens() {
    let host = Fake::new(all_on(), Some(PASSWORD));
    let pw = "Password=hunter22";
    assert_eq!(get(&host, "/GetAccounts", pw).body, "alice,bob,expired");
    assert_eq!(get(&host, "/GetAccounts", &format!("{pw}&Group=Farm")).body, "alice");
    assert_eq!(
        get(&host, "/v2/GetAccounts", pw).body,
        r#"{"Success":true,"Message":"alice,bob,expired"}"#
    );
    let json = get(&host, "/GetAccountsJson", pw).body;
    let tick = roblox_tick(Some(Utc.with_ymd_and_hms(2024, 1, 2, 3, 4, 5).unwrap()));
    let alice = format!(
        r#"{{"Username":"alice","UserID":1,"Alias":"Al","Description":"d","Group":"Farm","CSRFToken":"cached","LastUsed":{},"Cookie":null,"Fields":{{"k":"v"}}}}"#,
        serde_json::to_string(&tick).unwrap()
    );
    let bob = r#"{"Username":"bob","UserID":2,"Alias":"","Description":"","Group":"Default","CSRFToken":null,"LastUsed":-62135596800.0,"Cookie":null,"Fields":{}}"#;
    assert!(json.starts_with(&format!("[{alice},{bob},")), "{json}");
    // v2 wraps the JSON text as a string, like upstream.
    let v2: Value = serde_json::from_str(&get(&host, "/v2/GetAccountsJson", pw).body).unwrap();
    assert_eq!(v2["Message"].as_str().unwrap(), json);
    let default = get(&host, "/GetAccountsJson", &format!("{pw}&Group=Default")).body;
    assert!(
        default.starts_with(&format!("[{bob},")) && !default.contains("alice"),
        "{default}"
    );
}

#[test]
fn account_methods_do_what_upstream_did() {
    let host = Fake::new(all_on(), Some(PASSWORD));
    let q = |extra: &str| format!("Account=alice&Password=hunter22{extra}");
    assert_eq!(get(&host, "/GetCookie", &q("")).body, ALICE_COOKIE);
    assert_eq!(get(&host, "/GetField", &q("&Field=k")).body, "v");
    assert_eq!(get(&host, "/GetField", &q("&Field=none")).body, "");
    assert_eq!(
        get(&host, "/SetField", &q("&Field=a&Value=b")).body,
        "Set Field a to b for alice"
    );
    get(&host, "/RemoveField", &q("&Field=k"));
    assert_eq!(host.alice().fields, BTreeMap::from([("a".into(), "b".into())]));
    send(&host, "/SetAlias", &q(""), " Main ", true);
    send(&host, "/AppendDescription", &q(""), "+more", true);
    assert_eq!(
        (host.alice().alias, host.alice().description),
        ("Main".into(), "d+more".into())
    );
    let r = send(&host, "/SetAlias", &q(""), &"x".repeat(51), true);
    assert_eq!(r.status, 400, "the app's alias limit applies");
    assert_eq!(send(&host, "/SetAlias", &q(""), "", true).status, 404, "empty body");
    assert_eq!(send(&host, "/SetAvatar", &q(""), "not json", true).status, 404);
    assert_eq!(
        get(&host, "/GetBlockedList", "Account=alice").body,
        r#"{"blockedUsers":[{"name":"eve","userId":5}]}"#
    );
    assert_eq!(get(&host, "/BlockUser", &q("&UserId=x")).status, 400);
    assert_eq!(get(&host, "/BlockUser", &q("&UserId=5")).body, "Blocked 5");
    assert_eq!(get(&host, "/UnblockEveryone", &q("")).body, "Unblocking Everyone");
    assert_eq!(get(&host, "/LaunchAccount", &q("&PlaceId=abc")).body, "Invalid PlaceId");
    assert_eq!(
        get(&host, "/LaunchAccount", &q("&PlaceId=7&JobId=j")).body,
        "Launched alice to 7"
    );
    get(&host, "/LaunchAccount", &q("&PlaceId=99&FollowUser=true"));
    get(&host, "/LaunchAccount", &q("&PlaceId=7&JobId=123&JoinVIP=true"));
    let r = get(
        &host,
        "/LaunchAccount",
        &q("&PlaceId=7&JobId=aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee&JoinVIP=true"),
    );
    assert_eq!(
        r.status, 400,
        "access codes cannot be joined through the link-code flow"
    );
    assert_eq!(
        get(&host, "/FollowUser", &q("&Username=bob")).body,
        "Joining bob's game on alice"
    );
    assert_eq!(get(&host, "/FollowUser", &q("")).body, "Invalid Username Parameter");
    assert_eq!(get(&host, "/SetServer", &q("&PlaceId=7&JobId=j")).body, "Success");
    assert_eq!(
        get(&host, "/ImportCookie", "Password=hunter22&Cookie=BAD").body,
        "false"
    );
    assert_eq!(
        get(&host, "/ImportCookie", "Password=hunter22&Cookie=GOOD").body,
        "true"
    );
    let calls = host.calls.lock().unwrap().clone();
    for want in [
        "block 1 5 true",
        "unblock_all 1",
        "launch 1 place=7 job=j vip= follow=",
        "launch 1 place= job= vip= follow=99",
        "launch 1 place=7 job= vip=privateServerLinkCode=123 follow=",
        "launch 1 place= job= vip= follow=2",
        "set_server 1 7 j",
    ] {
        assert!(calls.iter().any(|c| c == want), "missing {want}: {calls:?}");
    }
}

#[test]
fn set_recommended_server_skips_failed_and_used_servers() {
    let host = Fake::new(all_on(), Some(PASSWORD));
    let q = "Account=alice&Password=hunter22&PlaceId=7";
    assert_eq!(get(&host, "/SetRecommendedServer", q).body, "Success");
    assert_eq!(get(&host, "/SetRecommendedServer", q).body, "Success");
    let calls = host.calls.lock().unwrap().clone();
    assert_eq!(
        calls,
        ["set_server 1 7 full", "set_server 1 7 s1", "set_server 1 7 s2"],
        "a server tried once is not tried again"
    );
    let no_place = get(&host, "/SetRecommendedServer", "Account=alice&Password=hunter22");
    assert_eq!((no_place.status, no_place.body.as_str()), (400, "Invalid PlaceId"));
}

#[test]
fn password_and_cookies_never_in_the_log() {
    let host = Fake::new(all_on(), Some(PASSWORD));
    let pw = "Password=hunter22";
    for (path, query) in [
        ("/GetCookie", format!("Account=alice&{pw}")),
        ("/GetAccountsJson", format!("IncludeCookies=true&{pw}")),
        ("/ImportCookie", format!("Cookie=GOOD&{pw}")),
        ("/GetCookie", "Account=alice&Password=wrong-hunter22".into()),
        ("/Nope", pw.to_string()),
    ] {
        let line = get(&host, path, &query).log_line();
        assert!(line.starts_with("webapi: "), "{line}");
        for secret in [PASSWORD, ALICE_COOKIE, "GOOD", "Password"] {
            assert!(!line.contains(secret), "{line} holds {secret}");
        }
    }
    assert_eq!(
        get(&host, "/GetCookie", &format!("Account=alice&{pw}")).log_line(),
        "webapi: GetCookie account 1 -> 200"
    );
}
