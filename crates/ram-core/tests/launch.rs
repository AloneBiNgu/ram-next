//! `ram_core::launch` network calls against a local mock server.

use ram_core::{
    AppError,
    launch::{
        LaunchError, Target,
        vip::{JoinInput, resolve},
    },
    roblox::{Client, RobloxError, Urls, install_crypto},
};
use serde_json::json;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{body_json, header, header_exists, method, path, query_param},
};

const COOKIE: &str = "_|WARNING:-DO-NOT-SHARE-THIS.--Sharing-this-will-allow-someone-to-log-in-as-you-and-to-steal-your-ROBUX-and-items.|SECRETVALUE123";
const GUID: &str = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee";

async fn setup() -> (MockServer, Client) {
    install_crypto();
    let server = MockServer::start().await;
    let client = Client::new(Urls::all(&server.uri()));
    (server, client)
}

async fn mount_assertion(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/v1/client-assertion/"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "clientAssertion": "A1" })))
        .mount(server)
        .await;
}

#[tokio::test]
async fn ticket_fetches_csrf_then_reads_header_with_referer_and_assertion() {
    let (server, client) = setup().await;
    mount_assertion(&server).await;
    Mock::given(method("POST"))
        .and(path("/v1/authentication-ticket/"))
        .and(header("x-csrf-token", "TOK"))
        .and(header("referer", "https://www.roblox.com/"))
        .and(body_json(json!({ "clientAssertion": "A1" })))
        .respond_with(ResponseTemplate::new(200).insert_header("rbx-authentication-ticket", "TICKET-1"))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/authentication-ticket/"))
        .respond_with(ResponseTemplate::new(403).insert_header("x-csrf-token", "TOK"))
        .expect(1)
        .mount(&server)
        .await;
    let t = client.auth_ticket(COOKIE).await.unwrap();
    assert_eq!(t.expose(), "TICKET-1");
}

#[tokio::test]
async fn ticket_401_is_cookie_invalid_and_the_message_never_holds_the_cookie() {
    let (server, client) = setup().await;
    Mock::given(method("GET"))
        .and(path("/v1/client-assertion/"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/authentication-ticket/"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;
    let e = client.auth_ticket(COOKIE).await.unwrap_err();
    assert_eq!(e, LaunchError::Roblox(RobloxError::CookieInvalid));
    let app = AppError::from(e);
    assert_eq!(app.code, "cookie_invalid");
    assert!(!app.message.contains("SECRETVALUE"));
}

#[tokio::test]
async fn ticket_without_header_is_no_ticket() {
    let (server, client) = setup().await;
    mount_assertion(&server).await;
    Mock::given(method("POST"))
        .and(path("/v1/authentication-ticket/"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    assert_eq!(client.auth_ticket(COOKIE).await.unwrap_err(), LaunchError::NoTicket);
}

fn page(ids: &[(&str, u32, u32)], next: Option<&str>) -> serde_json::Value {
    let data: Vec<_> = ids
        .iter()
        .map(|(id, p, m)| json!({ "id": id, "playing": p, "maxPlayers": m }))
        .collect();
    json!({ "previousPageCursor": null, "nextPageCursor": next, "data": data })
}

async fn mount_servers(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/v1/games/1818/servers/Public"))
        .and(query_param("cursor", "C2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(page(&[("low", 1, 10), ("full2", 10, 10)], None)))
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/games/1818/servers/Public"))
        .and(query_param("sortOrder", "Asc"))
        .and(query_param("limit", "100"))
        .and(query_param("cursor", ""))
        .respond_with(ResponseTemplate::new(200).set_body_json(page(&[("full", 8, 8), ("mid", 5, 10)], Some("C2"))))
        .mount(server)
        .await;
}

#[tokio::test]
async fn shuffle_walks_pages_skips_full_and_can_prefer_lowest() {
    let (server, client) = setup().await;
    mount_servers(&server).await;
    assert_eq!(client.random_job(1818, true, 5).await.unwrap(), "low");
    // One page only: the lowest there is `mid`, and `full` is never picked.
    assert_eq!(client.random_job(1818, true, 1).await.unwrap(), "mid");
    for _ in 0..10 {
        let j = client.random_job(1818, false, 5).await.unwrap();
        assert!(j == "low" || j == "mid", "{j}");
    }
}

#[tokio::test]
async fn shuffle_with_no_free_server_is_no_servers() {
    let (server, client) = setup().await;
    Mock::given(method("GET"))
        .and(path("/v1/games/7/servers/Public"))
        .respond_with(ResponseTemplate::new(200).set_body_json(page(&[("full", 8, 8)], None)))
        .mount(&server)
        .await;
    assert_eq!(
        client.random_job(7, false, 5).await.unwrap_err(),
        LaunchError::NoServers
    );
}

fn input(place: &str, job: &str, vip: &str, follow: &str) -> JoinInput {
    JoinInput {
        place: place.into(),
        job: job.into(),
        vip: vip.into(),
        follow: follow.into(),
    }
}

#[tokio::test]
async fn resolve_offline_targets() {
    let (_server, client) = setup().await;
    let client = &client;
    let r = |i| async move { resolve(client, COOKIE, &i).await };
    assert_eq!(
        r(input("1818", "", "", "")).await.unwrap(),
        Target::Normal { place: 1818 }
    );
    assert_eq!(
        r(input("1818", GUID, "", "")).await.unwrap(),
        Target::Job {
            place: 1818,
            job: GUID.into()
        }
    );
    assert_eq!(
        r(input(
            "1818",
            "",
            "https://www.roblox.com/games/1818/x?privateServerLinkCode=99",
            ""
        ))
        .await
        .unwrap(),
        Target::Private {
            place: 1818,
            access_code: None,
            link_code: Some("99".into())
        }
    );
    // Upstream put VIP links in the JobId field; the place comes from the PlaceId field.
    assert_eq!(
        r(input("5", "privateServerLinkCode=99", "", "")).await.unwrap(),
        Target::Private {
            place: 5,
            access_code: None,
            link_code: Some("99".into())
        }
    );
    assert_eq!(
        r(input("", "", "", "156")).await.unwrap(),
        Target::Follow { user_id: 156 }
    );
    assert!(matches!(
        r(input("", GUID, "", "")).await,
        Err(LaunchError::BadTarget(_))
    ));
    assert!(matches!(r(input("", "", "", "")).await, Err(LaunchError::BadTarget(_))));
}

#[tokio::test]
async fn share_link_resolves_to_place_and_link_code() {
    let (server, client) = setup().await;
    Mock::given(method("POST"))
        .and(path("/sharelinks/v1/resolve-link"))
        .and(header_exists("cookie"))
        .and(body_json(json!({ "linkId": "abc", "linkType": "Server" })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "privateServerInviteData": { "status": "Valid", "placeId": 1818, "linkCode": "4242", "universeId": 13058 }
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/sharelinks/v1/resolve-link"))
        .and(body_json(json!({ "linkId": "old", "linkType": "Server" })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "privateServerInviteData": { "status": "Expired", "placeId": 1818, "linkCode": null }
        })))
        .mount(&server)
        .await;
    let t = resolve(
        &client,
        COOKIE,
        &input("", "", "https://www.roblox.com/share?code=abc&type=Server", ""),
    )
    .await;
    assert_eq!(
        t.unwrap(),
        Target::Private {
            place: 1818,
            access_code: None,
            link_code: Some("4242".into())
        }
    );
    let t = resolve(
        &client,
        COOKIE,
        &input("", "", "https://www.roblox.com/share?code=old&type=Server", ""),
    )
    .await;
    assert_eq!(t.unwrap_err(), LaunchError::LinkInvalid);
}

#[tokio::test]
async fn follow_by_username_looks_up_the_id() {
    let (server, client) = setup().await;
    Mock::given(method("POST"))
        .and(path("/v1/usernames/users"))
        .and(body_json(
            json!({ "usernames": ["Builderman"], "excludeBannedUsers": true }),
        ))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "data": [{ "id": 156, "name": "builderman" }] })),
        )
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/usernames/users"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": [] })))
        .mount(&server)
        .await;
    assert_eq!(
        resolve(&client, COOKIE, &input("", "", "", " Builderman "))
            .await
            .unwrap(),
        Target::Follow { user_id: 156 }
    );
    assert_eq!(
        resolve(&client, COOKIE, &input("", "", "", "nobody_here"))
            .await
            .unwrap_err(),
        LaunchError::UserNotFound("nobody_here".into())
    );
}

#[tokio::test]
async fn place_name_and_icon() {
    let (server, client) = setup().await;
    Mock::given(method("GET"))
        .and(path("/v2/assets/1818/details"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "AssetId": 1818, "Name": "Crossroads" })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/places/gameicons"))
        .and(query_param("placeIds", "1818"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": [{ "targetId": 1818, "state": "Completed", "imageUrl": "https://tr.rbxcdn.com/x.png" }]
        })))
        .mount(&server)
        .await;
    assert_eq!(client.place_name(1818).await.unwrap(), "Crossroads");
    assert_eq!(
        client.place_icon(1818).await.unwrap().as_deref(),
        Some("https://tr.rbxcdn.com/x.png")
    );
}
