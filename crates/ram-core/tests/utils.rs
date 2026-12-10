//! `ram_core::{utils, refresh, bulk}` against a local mock server: request shapes, error mapping, cookie
//! replacement, paging, spacing, 429 waits and cancel.

use std::{
    fs,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use chrono::{TimeDelta, Utc};
use ram_core::{
    account::{Account, Secret},
    bulk::{Check, CheckValue, Target},
    refresh,
    roblox::{Client, Urls, install_crypto},
    store::Store,
    utils::{JoinPrivacy, UnblockReport},
};
use serde_json::json;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{body_json, header, method, path, query_param},
};

const COOKIE: &str = "_|WARNING:-DO-NOT-SHARE-THIS.--|SECRETVALUE123";
const NEW: &str = "_|WARNING:-DO-NOT-SHARE-THIS.--|FRESHVALUE456";
const TRACKER: &str = "123456789012";

async fn setup() -> (MockServer, Client) {
    install_crypto();
    let server = MockServer::start().await;
    let client = Client::new(Urls::all(&server.uri()));
    (server, client)
}

fn session() -> String {
    format!(".ROBLOSECURITY={COOKIE}")
}

fn errors(code: i64, message: &str) -> serde_json::Value {
    json!({ "errors": [{ "code": code, "message": message }] })
}

fn sets_cookie(value: &str) -> ResponseTemplate {
    ResponseTemplate::new(200)
        .append_header("set-cookie", "RBXSessionTracker=sessionid=x; path=/")
        .append_header(
            "set-cookie",
            format!(".ROBLOSECURITY={value}; domain=.roblox.com; expires=Fri, 11 Dec 2037 00:00:00 GMT; path=/; secure; HttpOnly"),
        )
        .set_body_json(json!({}))
}

fn no_leak(text: &str) {
    assert!(!text.contains("SECRETVALUE123"), "cookie leaked: {text}");
}

#[tokio::test]
async fn password_change_sends_json_with_csrf_and_returns_the_new_cookie() {
    let (server, client) = setup().await;
    Mock::given(method("POST"))
        .and(path("/v2/user/passwords/change"))
        .and(header("x-csrf-token", "tok"))
        .and(header("cookie", session().as_str()))
        .and(body_json(
            json!({ "currentPassword": "old pass", "newPassword": "new pass" }),
        ))
        .respond_with(sets_cookie(NEW))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v2/user/passwords/change"))
        .respond_with(ResponseTemplate::new(403).insert_header("x-csrf-token", "tok"))
        .expect(1)
        .mount(&server)
        .await;
    let fresh = client.change_password(COOKIE, "old pass", "new pass").await.unwrap();
    assert_eq!(fresh.unwrap().expose(), NEW);
}

#[tokio::test]
async fn password_change_errors_map_to_codes() {
    let (server, client) = setup().await;
    Mock::given(path("/v2/user/passwords/change"))
        .and(body_json(json!({ "currentPassword": "wrong", "newPassword": "n" })))
        .respond_with(ResponseTemplate::new(400).set_body_json(errors(8, "Your password is incorrect.")))
        .mount(&server)
        .await;
    Mock::given(path("/v2/user/passwords/change"))
        .and(body_json(json!({ "currentPassword": "2sv", "newPassword": "n" })))
        .respond_with(
            ResponseTemplate::new(403)
                .insert_header("rblx-challenge-id", "abc")
                .insert_header("rblx-challenge-type", "twostepverification")
                .insert_header("rblx-challenge-metadata", "e30=")
                .set_body_json(errors(0, "Challenge is required to authorize the request")),
        )
        .mount(&server)
        .await;
    let e = client.change_password(COOKIE, "wrong", "n").await.unwrap_err();
    assert_eq!(
        (e.code.as_str(), e.message.as_str()),
        ("password_rejected", "Your password is incorrect.")
    );
    let e = client.change_password(COOKIE, "2sv", "n").await.unwrap_err();
    assert_eq!(e.code, "challenge_required");
    assert!(e.message.contains("twostepverification"), "{}", e.message);
    no_leak(&format!("{e:?}"));
}

#[tokio::test]
async fn password_change_without_new_cookie_is_none() {
    let (server, client) = setup().await;
    Mock::given(path("/v2/user/passwords/change"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(&server)
        .await;
    assert!(client.change_password(COOKIE, "a", "b").await.unwrap().is_none());
}

#[tokio::test]
async fn email_read_and_change_with_wrong_password() {
    let (server, client) = setup().await;
    Mock::given(method("GET"))
        .and(path("/v1/email"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "emailAddress": "a***@x.com", "verified": true })),
        )
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/email"))
        .and(body_json(json!({ "password": "bad", "emailAddress": "n@x.com" })))
        .respond_with(ResponseTemplate::new(400).set_body_json(errors(8, "Password is incorrect.")))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/email"))
        .and(body_json(json!({ "password": "good", "emailAddress": "same@x.com" })))
        .respond_with(ResponseTemplate::new(409).set_body_json(errors(4, "This is already the current email.")))
        .mount(&server)
        .await;
    let e = client.email(COOKIE).await.unwrap();
    assert_eq!((e.email_address.as_deref(), e.verified), (Some("a***@x.com"), true));
    assert_eq!(
        client.change_email(COOKIE, "bad", "n@x.com").await.unwrap_err().code,
        "wrong_password"
    );
    assert_eq!(
        client
            .change_email(COOKIE, "good", "same@x.com")
            .await
            .unwrap_err()
            .code,
        "same_email"
    );
}

#[tokio::test]
async fn display_name_patch_shape_cooldown_and_invalid() {
    let (server, client) = setup().await;
    Mock::given(method("PATCH"))
        .and(path("/v1/users/42/display-names"))
        .and(body_json(json!({ "newDisplayName": "Ok Name" })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("PATCH"))
        .and(path("/v1/users/42/display-names"))
        .and(body_json(json!({ "newDisplayName": "Again" })))
        .respond_with(
            ResponseTemplate::new(429)
                .set_body_json(errors(5, "Display name updates for this user have been throttled")),
        )
        .mount(&server)
        .await;
    Mock::given(method("PATCH"))
        .and(path("/v1/users/42/display-names"))
        .and(body_json(json!({ "newDisplayName": "x" })))
        .respond_with(ResponseTemplate::new(400).set_body_json(errors(1, "Display name is too short")))
        .mount(&server)
        .await;
    client.set_display_name(COOKIE, 42, "Ok Name").await.unwrap();
    let e = client.set_display_name(COOKIE, 42, "Again").await.unwrap_err();
    assert_eq!(
        (e.code.as_str(), e.message.as_str()),
        (
            "display_name_cooldown",
            "Display name updates for this user have been throttled"
        )
    );
    assert_eq!(
        client.set_display_name(COOKIE, 42, "x").await.unwrap_err().code,
        "display_name_invalid"
    );
}

#[tokio::test]
async fn join_privacy_and_pin_shapes() {
    let (server, client) = setup().await;
    let jar = format!("{}; RBXEventTrackerV2=browserid={TRACKER}", session());
    Mock::given(method("POST"))
        .and(path("/user-settings-api/v1/user-settings"))
        .and(header("cookie", jar.as_str()))
        .and(body_json(json!({ "whoCanJoinMeInExperiences": "Friends" })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/user-settings-api/v1/user-settings"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "whoCanJoinMeInExperiences": "NoOne", "themeType": "Dark" })),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/account/pin"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "isEnabled": true, "unlockedUntil": null })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/account/pin/unlock"))
        .and(body_json(json!({ "pin": "1234" })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "unlockedUntil": 300.0 })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/v1/account/pin"))
        .and(body_json(json!({ "pin": "1234" })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .expect(1)
        .mount(&server)
        .await;
    client
        .set_join_privacy(COOKIE, TRACKER, JoinPrivacy::Friends)
        .await
        .unwrap();
    assert_eq!(
        client.join_privacy(COOKIE, TRACKER).await.unwrap(),
        Some(JoinPrivacy::NoOne)
    );
    let st = client.pin_status(COOKIE).await.unwrap();
    assert!(st.is_enabled && st.unlocked_until.is_none());
    assert_eq!(client.pin_unlock(COOKIE, "1234").await.unwrap(), Some(300.0));
    client.pin_remove(COOKIE, "1234").await.unwrap();
    // A malformed PIN never reaches Roblox (the unlock mock expects exactly one call).
    assert_eq!(client.pin_unlock(COOKIE, "12a4").await.unwrap_err().code, "pin_format");
}

#[tokio::test]
async fn blocked_list_pages_and_unblock_everyone_is_spaced() {
    let (server, client) = setup().await;
    Mock::given(method("GET"))
        .and(path("/user-blocking-api/v1/users/get-blocked-users"))
        .and(query_param("cursor", "C2"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "data": { "blockedUserIds": [3], "cursor": null } })),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/user-blocking-api/v1/users/get-blocked-users"))
        .and(query_param("cursor", ""))
        .and(query_param("count", "50"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "data": { "blockedUserIds": [1, 2], "cursor": "C2" } })),
        )
        .expect(1)
        .mount(&server)
        .await;
    for id in [1, 2, 3] {
        Mock::given(method("POST"))
            .and(path(format!("/user-blocking-api/v1/users/{id}/unblock-user")))
            .and(header(
                "cookie",
                format!("{}; RBXEventTrackerV2=browserid={TRACKER}", session()).as_str(),
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
            .expect(1)
            .mount(&server)
            .await;
    }
    let gap = Duration::from_millis(300);
    let t = Instant::now();
    let r = client
        .unblock_everyone(COOKIE, TRACKER, gap, &AtomicBool::new(false))
        .await
        .unwrap();
    assert_eq!(
        r,
        UnblockReport {
            unblocked: 3,
            failed: vec![]
        }
    );
    assert!(t.elapsed() >= gap * 2, "3 unblocks need 2 gaps, took {:?}", t.elapsed());
}

#[tokio::test]
async fn unblock_waits_out_429_and_lists_failures() {
    let (server, client) = setup().await;
    Mock::given(path("/user-blocking-api/v1/users/get-blocked-users"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "data": { "blockedUserIds": [7, 8], "cursor": "" } })),
        )
        .mount(&server)
        .await;
    Mock::given(path("/user-blocking-api/v1/users/7/unblock-user"))
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "1"))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(path("/user-blocking-api/v1/users/7/unblock-user"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(path("/user-blocking-api/v1/users/8/unblock-user"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;
    let t = Instant::now();
    let r = client
        .unblock_everyone(COOKIE, TRACKER, Duration::ZERO, &AtomicBool::new(false))
        .await
        .unwrap();
    assert_eq!(
        r,
        UnblockReport {
            unblocked: 1,
            failed: vec![8]
        }
    );
    assert!(t.elapsed() >= Duration::from_secs(1), "the 429 was not waited out");
}

#[tokio::test]
async fn block_and_join_group_mapping() {
    let (server, client) = setup().await;
    Mock::given(method("POST"))
        .and(path("/user-blocking-api/v1/users/9/block-user"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/groups/100/users"))
        .and(body_json(json!({})))
        .respond_with(
            ResponseTemplate::new(403)
                .insert_header("rblx-challenge-id", "id")
                .insert_header("rblx-challenge-type", "captcha")
                .set_body_json(errors(0, "Challenge is required to authorize the request")),
        )
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/groups/200/users"))
        .respond_with(ResponseTemplate::new(409).set_body_json(errors(8, "You are already a member of this group.")))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/groups/300/users"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;
    client.set_blocked(COOKIE, TRACKER, 9, true).await.unwrap();
    assert_eq!(
        client.join_group(COOKIE, 100).await.unwrap_err().code,
        "challenge_required"
    );
    assert_eq!(client.join_group(COOKIE, 200).await.unwrap_err().code, "group_member");
    assert_eq!(client.join_group(COOKIE, 300).await.unwrap_err().code, "cookie_invalid");
}

#[tokio::test]
async fn sign_out_returns_the_new_cookie() {
    let (server, client) = setup().await;
    Mock::given(method("POST"))
        .and(path("/v2/logoutfromallsessionsandreauthenticate"))
        .and(header("cookie", session().as_str()))
        .and(body_json(json!({})))
        .respond_with(sets_cookie(NEW))
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(
        client.sign_out_other_sessions(COOKIE).await.unwrap().unwrap().expose(),
        NEW
    );
}

/// Per-test store directory under %TEMP%, removed at the end.
struct Tmp(std::path::PathBuf);

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
async fn refresh_persists_new_cookie_and_attempt_time() {
    let (server, client) = setup().await;
    Mock::given(method("POST"))
        .and(path("/v2/logoutfromallsessionsandreauthenticate"))
        .and(header("cookie", session().as_str()))
        .respond_with(sets_cookie(NEW))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v2/logoutfromallsessionsandreauthenticate"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;
    let dir = Tmp(std::env::temp_dir().join(format!("ram-core-refresh-{}", std::process::id())));
    let _ = fs::remove_dir_all(&dir.0);
    fs::create_dir_all(&dir.0).unwrap();
    let file = dir.0.join("accounts.dat");
    let now = Utc::now();
    let mut store = Store::open(&file, None).unwrap();
    let mut ok = Account::new(1, "old", Secret::new(COOKIE));
    ok.last_use = Some(now - TimeDelta::days(30));
    let mut dead = Account::new(2, "dead", Secret::new("EXPIRED"));
    dead.last_use = ok.last_use;
    store.upsert(ok);
    store.upsert(dead);

    for id in [1, 2] {
        let mut a = store.get(id).unwrap().clone();
        assert!(refresh::due_for_refresh(&a, now));
        let r = refresh::refresh_account(&client, &mut a, now).await;
        assert_eq!(r.is_ok(), id == 1, "{r:?}");
        let s = store.get_mut(id).unwrap();
        s.cookie = a.cookie;
        s.last_attempted_refresh = a.last_attempted_refresh;
    }
    store.save().unwrap();

    let back = Store::open(&file, None).unwrap();
    let (a, b) = (back.get(1).unwrap(), back.get(2).unwrap());
    assert_eq!(a.cookie.expose(), NEW);
    assert_eq!(b.cookie.expose(), "EXPIRED", "a failed refresh keeps the old cookie");
    assert_eq!(
        (a.last_attempted_refresh, b.last_attempted_refresh),
        (Some(now), Some(now))
    );
    assert!(!refresh::due_for_refresh(a, now), "attempted just now");
}

fn target(id: u64, cookie: &str) -> Target {
    Target {
        id,
        cookie: Secret::new(cookie),
    }
}

async fn mount_accounts(server: &MockServer) {
    Mock::given(path("/v1/users/authenticated"))
        .and(header("cookie", ".ROBLOSECURITY=GOOD"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "id": 1, "name": "a", "displayName": "a" })))
        .mount(server)
        .await;
    Mock::given(path("/v1/users/authenticated"))
        .respond_with(ResponseTemplate::new(401))
        .mount(server)
        .await;
    Mock::given(path("/v1/users/1/assets/collectibles"))
        .and(query_param("cursor", "N2"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(
                json!({ "nextPageCursor": null, "data": [{ "assetId": 3, "recentAveragePrice": 1000 }] }),
            ),
        )
        .mount(server)
        .await;
    Mock::given(path("/v1/users/1/assets/collectibles"))
        .and(query_param("cursor", ""))
        .and(query_param("limit", "100"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "nextPageCursor": "N2", "data": [
            { "assetId": 1, "recentAveragePrice": 150 }, { "assetId": 2, "recentAveragePrice": null } ] })),
        )
        .mount(server)
        .await;
}

#[tokio::test]
async fn bulk_checks_values_invalid_cookie_and_429_wait() {
    let (server, client) = setup().await;
    mount_accounts(&server).await;
    Mock::given(path("/v1/user/currency"))
        .and(header("cookie", ".ROBLOSECURITY=GOOD"))
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "1"))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(path("/v1/user/currency"))
        .and(header("cookie", ".ROBLOSECURITY=GOOD"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "robux": 77 })))
        .mount(&server)
        .await;
    Mock::given(path("/v1/user/currency"))
        .and(header("cookie", ".ROBLOSECURITY=BAD"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&server)
        .await;
    let mut seen = Vec::new();
    let t = Instant::now();
    let r = client
        .check_accounts(
            &[target(1, "GOOD"), target(2, "BAD")],
            &[Check::Cookie, Check::Robux, Check::Limiteds],
            Duration::from_millis(10),
            &AtomicBool::new(false),
            |done, total, rs| seen.push((done, total, rs.len())),
        )
        .await;
    assert!(t.elapsed() >= Duration::from_secs(1), "429 not waited out");
    assert!(!r.cancelled);
    assert_eq!(seen, vec![(1, 2, 3), (2, 2, 3)]);
    let values: Vec<_> = r
        .results
        .iter()
        .map(|x| (x.account_id, x.check, x.value.clone()))
        .collect();
    assert_eq!(
        values,
        vec![
            (1, Check::Cookie, Some(CheckValue::Cookie { valid: true })),
            (1, Check::Robux, Some(CheckValue::Robux { robux: 77 })),
            (1, Check::Limiteds, Some(CheckValue::Limiteds { count: 3, rap: 1150 })),
            (2, Check::Cookie, Some(CheckValue::Cookie { valid: false })),
            (2, Check::Robux, None),
            (2, Check::Limiteds, None),
        ]
    );
    assert!(
        r.results[4..]
            .iter()
            .all(|x| x.error.as_ref().unwrap().code == "cookie_invalid")
    );
}

#[tokio::test]
async fn bulk_cancel_stops_after_the_current_account() {
    let (server, client) = setup().await;
    mount_accounts(&server).await;
    let cancel = AtomicBool::new(false);
    let r = client
        .check_accounts(
            &[target(1, "GOOD"), target(2, "BAD"), target(3, "BAD")],
            &[Check::Cookie],
            Duration::from_millis(10),
            &cancel,
            |_, _, _| cancel.store(true, Ordering::SeqCst),
        )
        .await;
    assert!(r.cancelled);
    assert_eq!(r.results.len(), 1);
    assert_eq!(r.results[0].account_id, 1);
}
