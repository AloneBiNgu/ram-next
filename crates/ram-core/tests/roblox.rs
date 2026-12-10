//! `ram_core::roblox` against a local mock server: every service URL points at one wiremock instance.

use ram_core::{
    AppError,
    roblox::{Client, RobloxError, Urls, install_crypto},
};
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{body_json, header, method, path, query_param},
};

const COOKIE: &str = "_|WARNING:-DO-NOT-SHARE-THIS.--Sharing-this-will-allow-someone-to-log-in-as-you-and-to-steal-your-ROBUX-and-items.|SECRETVALUE123";

async fn setup() -> (MockServer, Client) {
    install_crypto();
    let server = MockServer::start().await;
    let client = Client::new(Urls::all(&server.uri()));
    (server, client)
}

#[tokio::test]
async fn authenticated_user_sends_cookie_and_parses() {
    let (server, client) = setup().await;
    Mock::given(method("GET"))
        .and(path("/v1/users/authenticated"))
        .and(header("cookie", format!(".ROBLOSECURITY={COOKIE}").as_str()))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"id": 42, "name": "alt1", "displayName": "Alt One"})),
        )
        .expect(1)
        .mount(&server)
        .await;
    let user = client.authenticated_user(COOKIE).await.unwrap();
    assert_eq!(
        (user.id, user.name.as_str(), user.display_name.as_str()),
        (42, "alt1", "Alt One")
    );
}

#[tokio::test]
async fn unauthorized_is_cookie_invalid_and_never_leaks_the_cookie() {
    let (server, client) = setup().await;
    Mock::given(path("/v1/users/authenticated"))
        .respond_with(ResponseTemplate::new(401).set_body_json(
            serde_json::json!({"errors":[{"code":9002,"subcode":3,"message":"User is not authenticated"}]}),
        ))
        .mount(&server)
        .await;
    let err = client.authenticated_user(COOKIE).await.unwrap_err();
    assert_eq!(err, RobloxError::CookieInvalid);
    let app: AppError = err.clone().into();
    assert_eq!(app.code, "cookie_invalid");
    for text in [
        format!("{err}"),
        format!("{err:?}"),
        format!("{app:?}"),
        format!("{client:?}"),
    ] {
        assert!(!text.contains("SECRETVALUE123"), "cookie leaked: {text}");
    }
}

#[tokio::test]
async fn session_check_reads_the_csrf_token_and_never_sends_one() {
    let (server, client) = setup().await;
    // A request carrying a token would get a launch ticket; this mock fails the test if one is sent.
    Mock::given(header("x-csrf-token", "tok9"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/authentication-ticket/"))
        .and(header("cookie", format!(".ROBLOSECURITY={COOKIE}").as_str()))
        .respond_with(ResponseTemplate::new(403).insert_header("x-csrf-token", "tok9"))
        .expect(2)
        .mount(&server)
        .await;
    assert_eq!(client.csrf_token(COOKIE).await.unwrap(), "tok9");
    assert_eq!(client.cached_csrf(COOKIE).as_deref(), Some("tok9"));
    assert_eq!(
        client.csrf_token(COOKIE).await.unwrap(),
        "tok9",
        "the cached token is not sent"
    );
    assert_eq!(client.cached_csrf("other"), None);
    Mock::given(path("/v1/authentication-ticket/"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;
    assert_eq!(client.csrf_token("dead").await.unwrap_err(), RobloxError::CookieInvalid);
}

#[tokio::test]
async fn csrf_token_is_fetched_once_retried_and_cached() {
    let (server, client) = setup().await;
    // Registered first, so it wins whenever the token is present.
    Mock::given(method("POST"))
        .and(path("/auth-token-service/v1/login/enterCode"))
        .and(header("x-csrf-token", "tok1"))
        .and(body_json(serde_json::json!({"code": "ABC123"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            serde_json::json!({"status": "Entered", "deviceInfo": "Chrome on Windows", "location": "Hanoi, VN"}),
        ))
        .expect(2)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/auth-token-service/v1/login/enterCode"))
        .respond_with(ResponseTemplate::new(403).insert_header("x-csrf-token", "tok1"))
        .expect(1)
        .mount(&server)
        .await;
    let info = client.quick_login_enter(COOKIE, "ABC123").await.unwrap();
    assert_eq!(info.device_info.as_deref(), Some("Chrome on Windows"));
    assert_eq!(info.location.as_deref(), Some("Hanoi, VN"));
    // Second call reuses the cached token: the 403 mock is hit only once in total.
    client.quick_login_enter(COOKIE, "ABC123").await.unwrap();
}

#[tokio::test]
async fn forbidden_without_token_is_a_roblox_error() {
    let (server, client) = setup().await;
    Mock::given(path("/auth-token-service/v1/login/validateCode"))
        .respond_with(ResponseTemplate::new(403))
        .expect(1)
        .mount(&server)
        .await;
    let err = client.quick_login_validate(COOKIE, "ABC123").await.unwrap_err();
    assert_eq!(err, RobloxError::Roblox { status: 403 });
    assert_eq!(AppError::from(err).code, "roblox_error");
}

#[tokio::test]
async fn rate_limit_carries_retry_after() {
    let (server, client) = setup().await;
    Mock::given(path("/v1/user/currency"))
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "30"))
        .mount(&server)
        .await;
    let err = client.robux(COOKIE).await.unwrap_err();
    assert_eq!(err, RobloxError::RateLimited { retry_after: Some(30) });
    assert_eq!(AppError::from(err).code, "rate_limited");
}

#[tokio::test]
async fn rate_limit_waits_for_the_window_reset_when_later() {
    let (server, client) = setup().await;
    Mock::given(path("/v1/user/currency"))
        .respond_with(
            ResponseTemplate::new(429)
                .insert_header("retry-after", "5")
                .insert_header("x-ratelimit-reset", "56"),
        )
        .mount(&server)
        .await;
    let err = client.robux(COOKIE).await.unwrap_err();
    assert_eq!(err, RobloxError::RateLimited { retry_after: Some(56) });
}

#[tokio::test]
async fn robux_parses() {
    let (server, client) = setup().await;
    Mock::given(path("/v1/user/currency"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"robux": 1234})))
        .mount(&server)
        .await;
    assert_eq!(client.robux(COOKIE).await.unwrap(), 1234);
}

#[tokio::test]
async fn headshots_are_batched_by_100_and_skip_pending() {
    let (server, client) = setup().await;
    let ids: Vec<u64> = (1..=150).collect();
    let batch = |from: u64, to: u64| {
        let data: Vec<_> = (from..=to)
            .map(|id| {
                if id == 7 {
                    serde_json::json!({"targetId": id, "state": "Pending", "imageUrl": null})
                } else {
                    serde_json::json!({"targetId": id, "state": "Completed", "imageUrl": format!("https://cdn/{id}.png")})
                }
            })
            .collect();
        serde_json::json!({ "data": data })
    };
    let first: Vec<String> = (1..=100).map(|i: u64| i.to_string()).collect();
    let second: Vec<String> = (101..=150).map(|i: u64| i.to_string()).collect();
    for (csv, body) in [(first.join(","), batch(1, 100)), (second.join(","), batch(101, 150))] {
        Mock::given(path("/v1/users/avatar-headshot"))
            .and(query_param("userIds", csv.as_str()))
            .and(query_param("size", "150x150"))
            .and(query_param("format", "Png"))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .expect(1)
            .mount(&server)
            .await;
    }
    let urls = client.headshots(&ids).await.unwrap();
    assert_eq!(urls.len(), 149);
    assert_eq!(urls[&1], "https://cdn/1.png");
    assert_eq!(urls[&150], "https://cdn/150.png");
    assert!(!urls.contains_key(&7));
}

#[tokio::test]
async fn unreachable_server_is_network_error() {
    install_crypto();
    let client = Client::new(Urls::all("http://127.0.0.1:9"));
    let err = client.authenticated_user(COOKIE).await.unwrap_err();
    assert!(matches!(err, RobloxError::Network(_)), "{err:?}");
    assert!(!format!("{err:?}").contains("SECRETVALUE123"));
}

#[tokio::test]
async fn presence_batches_fifty_ids_per_request() {
    let (server, client) = setup().await;
    let ids: Vec<u64> = (1..=120).collect();
    for chunk in ids.chunks(50) {
        let presences: Vec<_> = chunk
            .iter()
            .map(|&id| {
                serde_json::json!({"userPresenceType": if id == 7 { 2 } else { 1 }, "lastLocation": "Website",
                "placeId": null, "rootPlaceId": null, "gameId": null, "universeId": null, "userId": id})
            })
            .collect();
        Mock::given(method("POST"))
            .and(path("/v1/presence/users"))
            .and(header("cookie", format!(".ROBLOSECURITY={COOKIE}").as_str()))
            .and(body_json(serde_json::json!({ "userIds": chunk })))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "userPresences": presences })))
            .expect(1)
            .mount(&server)
            .await;
    }
    let got = client.presences(Some(COOKIE), &ids).await.unwrap();
    assert_eq!(got.len(), 120);
    assert_eq!(
        got.iter().find(|p| p.user_id == 7).unwrap().user_presence_type,
        ram_core::presence::IN_GAME
    );
    assert!(
        client.presences(None, &[]).await.unwrap().is_empty(),
        "no ids, no request"
    );
    // A refused batch is the caller's error (signed out here).
    Mock::given(method("POST"))
        .and(path("/v1/presence/users"))
        .respond_with(ResponseTemplate::new(429))
        .mount(&server)
        .await;
    let err = client.presences(None, &[999]).await.unwrap_err();
    assert!(matches!(err, RobloxError::RateLimited { .. }), "{err:?}");
}
