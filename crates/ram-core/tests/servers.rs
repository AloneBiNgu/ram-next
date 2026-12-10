//! `ram_core::{servers, finder, launch::games, outfits}` network calls against a local mock server.

use std::sync::atomic::{AtomicBool, Ordering};

use ram_core::{
    finder::Found,
    roblox::{Client, Urls, install_crypto},
    servers::{RegionCache, Server, Sort, format_region},
};
use serde_json::{Value, json};
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{body_json, body_partial_json, header_exists, method, path, query_param},
};

const COOKIE: &str = "_|WARNING:-DO-NOT-SHARE-THIS.--|SECRETVALUE123";
const JOB: &str = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee";

async fn setup() -> (MockServer, Client) {
    install_crypto();
    let server = MockServer::start().await;
    let client = Client::new(Urls::all(&server.uri()));
    (server, client)
}

fn page(ids: &[(&str, u32, u32)], next: Option<&str>) -> Value {
    let data: Vec<_> = ids
        .iter()
        .map(|(id, p, m)| json!({ "id": id, "playing": p, "maxPlayers": m, "playerTokens": [], "players": [], "fps": 59.9, "ping": 80 }))
        .collect();
    json!({ "previousPageCursor": null, "nextPageCursor": next, "data": data })
}

/// Two pages, fewest players first like Roblox's `sortOrder=Asc`; s1 moved onto page 2 as well.
async fn mount_pages(server: &MockServer, place: u64) {
    Mock::given(method("GET"))
        .and(path(format!("/v1/games/{place}/servers/Public")))
        .and(query_param("cursor", "P2"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(page(&[("s1", 1, 10), ("s3", 3, 10), (JOB, 9, 10)], None)),
        )
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/v1/games/{place}/servers/Public")))
        .and(query_param("cursor", ""))
        .respond_with(ResponseTemplate::new(200).set_body_json(page(&[("s1", 1, 10), ("s2", 2, 2)], Some("P2"))))
        .mount(server)
        .await;
}

#[tokio::test]
async fn server_page_sends_sort_filter_cursor_and_reads_ping_fps() {
    let (server, client) = setup().await;
    Mock::given(method("GET"))
        .and(path("/v1/games/1818/servers/Public"))
        .and(query_param("sortOrder", "Desc"))
        .and(query_param("excludeFullGames", "true"))
        .and(query_param("limit", "100"))
        .and(query_param("cursor", "a/b"))
        .respond_with(ResponseTemplate::new(200).set_body_json(page(&[("s1", 4, 10)], Some("NEXT"))))
        .mount(&server)
        .await;
    let p = client.list_servers(1818, Sort::Desc, true, "a/b").await.unwrap();
    assert_eq!(p.next_cursor, "NEXT");
    assert_eq!(
        p.data,
        vec![Server {
            id: "s1".into(),
            playing: 4,
            max_players: 10,
            fps: Some(59.9),
            ping: Some(80.0)
        }]
    );
}

#[tokio::test]
async fn small_servers_walk_pages_and_keep_open_small_ones() {
    let (server, client) = setup().await;
    mount_pages(&server, 7).await;
    let cancel = AtomicBool::new(false);
    let mut seen = vec![];
    let small = client.small_servers(7, 3, 5, &cancel, |n| seen.push(n)).await.unwrap();
    let ids: Vec<_> = small.iter().map(|s| s.id.as_str()).collect();
    // s2 is full, the JobId server has 9 players: both left out.
    assert_eq!(ids, ["s1", "s3"]);
    assert_eq!(seen, [1, 2]);
    // One page only.
    let one = client.small_servers(7, 3, 1, &cancel, |_| {}).await.unwrap();
    assert_eq!(one.len(), 1);
    // Page 1 already ends above the limit: page 2 cannot hold smaller servers and is not asked for.
    let mut seen = vec![];
    let tiny = client.small_servers(7, 1, 5, &cancel, |n| seen.push(n)).await.unwrap();
    assert_eq!((tiny.len(), seen), (1, vec![1]));
    cancel.store(true, Ordering::SeqCst);
    assert_eq!(
        client.small_servers(7, 3, 5, &cancel, |_| {}).await.unwrap_err().code,
        "cancelled"
    );
}

#[tokio::test]
async fn a_scan_waits_out_429_instead_of_failing() {
    let (server, client) = setup().await;
    Mock::given(method("GET"))
        .and(path("/v1/games/7/servers/Public"))
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "0"))
        .up_to_n_times(2)
        .mount(&server)
        .await;
    mount_pages(&server, 7).await;
    let cancel = AtomicBool::new(false);
    let small = client.small_servers(7, 3, 5, &cancel, |_| {}).await.unwrap();
    assert_eq!(small.len(), 2);
    // A limit that does not lift is reported, not retried forever.
    let (server, client) = setup().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "0"))
        .expect(9)
        .mount(&server)
        .await;
    let e = client.small_servers(7, 3, 5, &cancel, |_| {}).await.unwrap_err();
    assert_eq!(e.code, "rate_limited");
}

#[tokio::test]
async fn cancel_cuts_a_rate_limit_wait_short() {
    let (server, client) = setup().await;
    Mock::given(method("GET"))
        .respond_with(
            ResponseTemplate::new(429)
                .insert_header("retry-after", "5")
                .insert_header("x-ratelimit-reset", "60"),
        )
        .mount(&server)
        .await;
    let cancel = AtomicBool::new(false);
    let started = std::time::Instant::now();
    let (r, ()) = tokio::join!(client.small_servers(7, 3, 5, &cancel, |_| {}), async {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        cancel.store(true, Ordering::SeqCst);
    });
    assert_eq!(r.unwrap_err().code, "cancelled");
    assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
}

#[tokio::test]
async fn shuffle_picks_from_pages_read_before_a_429() {
    let (server, client) = setup().await;
    Mock::given(method("GET"))
        .and(query_param("cursor", "P2"))
        .respond_with(ResponseTemplate::new(429))
        .mount(&server)
        .await;
    mount_pages(&server, 7).await;
    assert_eq!(client.random_job(7, true, 5).await.unwrap(), "s1");
}

async fn mount_ip_api(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/json/128.116.1.2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success", "country": "United States", "countryCode": "US", "regionName": "Texas", "city": "Dallas"
        })))
        .expect(1)
        .mount(server)
        .await;
}

#[tokio::test]
async fn region_reads_join_script_geolocates_and_caches_by_job() {
    let (server, client) = setup().await;
    Mock::given(method("POST"))
        .and(path("/v1/join-game-instance"))
        .and(header_exists("cookie"))
        .and(body_partial_json(json!({ "placeId": 1818, "gameId": JOB })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": 2, "jobId": JOB,
            "joinScript": { "MachineAddress": "10.1.2.3", "ServerPort": 53640,
                "UdmuxEndpoints": [{ "Address": "128.116.1.2", "Port": 50000 }] }
        })))
        .expect(1)
        .mount(&server)
        .await;
    mount_ip_api(&server).await;
    let ip_api = format!("{}/json/<ip>", server.uri());
    let cache = RegionCache::default();
    let r = client.server_region(COOKIE, 1818, JOB, &ip_api, &cache).await.unwrap();
    assert_eq!(r.fields["address"], "128.116.1.2");
    assert_eq!(format_region("<city>, <countryCode>", &r), "Dallas, US");
    assert_eq!(
        format_region("<address>:<port> <regionName>", &r),
        "128.116.1.2:50000 Texas"
    );
    // Cached: no second gamejoin or IP lookup (both mocks expect exactly one call).
    assert_eq!(
        client.server_region(COOKIE, 1818, JOB, &ip_api, &cache).await.unwrap(),
        r
    );
}

#[tokio::test]
async fn set_server_says_success_or_passes_roblox_reason() {
    let (server, client) = setup().await;
    Mock::given(method("POST"))
        .and(path("/v1/join-game-instance"))
        .and(body_partial_json(json!({ "placeId": 1, "gameId": JOB })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": 2, "joinScriptUrl": "https://x" })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/join-game-instance"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": 6, "joinScriptUrl": null })))
        .mount(&server)
        .await;
    assert_eq!(client.set_server(COOKIE, 1, JOB).await.unwrap(), "Success");
    let full = client.set_server(COOKIE, 2, JOB).await.unwrap();
    assert_eq!(
        full, r#"{"joinScriptUrl":null,"status":6}"#,
        "upstream returned the answer itself"
    );
}

#[tokio::test]
async fn region_errors_are_clean_and_never_hold_the_cookie() {
    let (server, client) = setup().await;
    Mock::given(method("POST"))
        .and(path("/v1/join-game-instance"))
        .and(body_partial_json(json!({ "gameId": "full" })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": 6, "message": "The game you requested is currently full.", "joinScript": null
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/join-game-instance"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/json/10.0.0.1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "fail", "message": "private range" })))
        .mount(&server)
        .await;
    let ip_api = format!("{}/json/<ip>", server.uri());
    let cache = RegionCache::default();
    let e = client
        .server_region(COOKIE, 1, "full", &ip_api, &cache)
        .await
        .unwrap_err();
    assert_eq!(e.code, "region_unavailable");
    let e = client.server_region(COOKIE, 1, JOB, &ip_api, &cache).await.unwrap_err();
    assert_eq!(e.code, "cookie_invalid");
    assert!(!e.message.contains("SECRETVALUE"));
    let bad = client
        .server_region(COOKIE, 1, "x", "ftp://<ip>", &cache)
        .await
        .unwrap_err();
    assert_eq!(bad.code, "cookie_invalid", "the cookie check comes first");
}

#[tokio::test]
async fn region_ip_lookup_failure_is_ip_lookup() {
    let (server, client) = setup().await;
    Mock::given(method("POST"))
        .and(path("/v1/join-game-instance"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "status": 2, "joinScript": { "MachineAddress": "10.0.0.1", "ServerPort": 1 } })),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/json/10.0.0.1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "fail", "message": "private range" })))
        .mount(&server)
        .await;
    let cache = RegionCache::default();
    let e = client
        .server_region(COOKIE, 1, JOB, &format!("{}/json/<ip>", server.uri()), &cache)
        .await
        .unwrap_err();
    assert_eq!(e.code, "ip_lookup");
    assert_eq!(e.message, "IP lookup failed: private range");
    let e = client
        .server_region(COOKIE, 1, JOB, "ftp://<ip>", &cache)
        .await
        .unwrap_err();
    assert_eq!(e.code, "ip_api_url_invalid");
}

async fn mount_presence(server: &MockServer, user: u64, kind: u8, place: Option<u64>, game: Option<&str>) {
    Mock::given(method("POST"))
        .and(path("/v1/presence/users"))
        .and(header_exists("cookie"))
        .and(body_json(json!({ "userIds": [user] })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "userPresences": [{
            "userPresenceType": kind, "lastLocation": "", "placeId": place, "rootPlaceId": place,
            "gameId": game, "universeId": null, "userId": user
        }] })))
        .mount(server)
        .await;
}

#[tokio::test]
async fn finder_follows_presence_and_finds_the_server_row() {
    let (server, client) = setup().await;
    Mock::given(method("POST"))
        .and(path("/v1/usernames/users"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": [{ "id": 156 }] })))
        .mount(&server)
        .await;
    mount_presence(&server, 156, 2, Some(7), Some(JOB)).await;
    mount_pages(&server, 7).await;
    let cancel = AtomicBool::new(false);
    let mut pages = vec![];
    let f = client
        .find_player(COOKIE, " builderman ", 5, &cancel, |n| pages.push(n))
        .await
        .unwrap();
    let Found::InGame {
        place_id,
        job_id,
        server: Some(s),
    } = f
    else {
        panic!("{f:?}")
    };
    assert_eq!((place_id, job_id.as_str(), s.playing), (7, JOB, 9));
    assert_eq!(pages, [1, 2]);
    // Scanned too few pages: still joinable by JobId, without the row.
    let f = client.find_player(COOKIE, "156", 1, &cancel, |_| {}).await.unwrap();
    assert_eq!(
        f,
        Found::InGame {
            place_id: 7,
            job_id: JOB.into(),
            server: None
        }
    );
    let json = serde_json::to_value(&f).unwrap();
    assert_eq!(
        json,
        json!({ "status": "inGame", "placeId": 7, "jobId": JOB, "server": null })
    );
}

#[tokio::test]
async fn finder_not_found_hidden_and_cancel() {
    let (server, client) = setup().await;
    mount_presence(&server, 1, 1, None, None).await;
    mount_presence(&server, 2, 2, None, None).await;
    mount_presence(&server, 3, 2, Some(7), Some(JOB)).await;
    mount_pages(&server, 7).await;
    let cancel = AtomicBool::new(false);
    assert_eq!(
        client.find_player(COOKIE, "1", 5, &cancel, |_| {}).await.unwrap(),
        Found::NotInGame
    );
    assert_eq!(
        client.find_player(COOKIE, "2", 5, &cancel, |_| {}).await.unwrap(),
        Found::Hidden
    );
    assert_eq!(
        serde_json::to_value(Found::Hidden).unwrap(),
        json!({ "status": "hidden" })
    );
    // Cancel pressed while page 1 is read: page 2 is never asked for.
    let e = client
        .find_player(COOKIE, "3", 5, &cancel, |_| cancel.store(true, Ordering::SeqCst))
        .await
        .unwrap_err();
    assert_eq!(e.code, "cancelled");
}

#[tokio::test]
async fn games_search_reads_omni_search_games_only() {
    let (server, client) = setup().await;
    Mock::given(method("GET"))
        .and(path("/search-api/omni-search"))
        .and(query_param("searchQuery", "adopt me"))
        .and(query_param("pageToken", "T1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "searchResults": [
                { "contentGroupType": "Game", "contents": [{ "universeId": 383310974, "rootPlaceId": 920587237,
                  "name": "Adopt Me!", "creatorName": "Uplift Games", "playerCount": 417323 }] },
                { "contentGroupType": "User", "contents": [{ "contentId": 5, "username": "x" }] }
            ],
            "nextPageToken": "T2"
        })))
        .mount(&server)
        .await;
    let p = client.search_games(" adopt me ", "T1").await.unwrap();
    assert_eq!(p.next_cursor, "T2");
    assert_eq!(p.data.len(), 1);
    let g = &p.data[0];
    assert_eq!(
        (
            g.universe_id,
            g.place_id,
            g.name.as_str(),
            g.creator.as_str(),
            g.playing
        ),
        (383310974, 920587237, "Adopt Me!", "Uplift Games", 417323)
    );
    let sent = &server.received_requests().await.unwrap()[0];
    assert!(
        sent.url.query().unwrap().contains("sessionId="),
        "omni-search returns nothing without one"
    );
}

#[tokio::test]
async fn universe_lookup_places_and_details() {
    let (server, client) = setup().await;
    Mock::given(method("GET"))
        .and(path("/universes/v1/places/1818/universe"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "universeId": 13058 })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/universes/13058/places"))
        .and(query_param("cursor", "C2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "nextPageCursor": null, "data": [{ "id": 2, "universeId": 13058, "name": "Arena" }] })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/universes/13058/places"))
        .and(query_param("cursor", ""))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "nextPageCursor": "C2", "data": [{ "id": 1818, "universeId": 13058, "name": "Crossroads" }] })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/games"))
        .and(query_param("universeIds", "13058"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "data": [{ "id": 13058, "rootPlaceId": 1818,
            "name": "Crossroads", "creator": { "id": 1, "name": "Roblox" }, "playing": 3, "visits": 9000 }] })),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/games"))
        .and(query_param("universeIds", "9"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "data": [{ "id": 0, "name": "[TITLE UNAVAILABLE]" }] })),
        )
        .mount(&server)
        .await;
    assert_eq!(client.universe_of(1818).await.unwrap(), Some(13058));
    let places = client.universe_places(13058).await.unwrap();
    let names: Vec<_> = places.iter().map(|p| (p.id, p.name.as_str())).collect();
    assert_eq!(names, [(1818, "Crossroads"), (2, "Arena")]);
    let d = client.game_details(13058).await.unwrap().unwrap();
    assert_eq!(
        (d.name.as_str(), d.creator.as_str(), d.playing, d.visits),
        ("Crossroads", "Roblox", 3, 9000)
    );
    assert_eq!(client.game_details(9).await.unwrap(), None);
}

#[tokio::test]
async fn outfits_list_pages_and_wear_runs_upstream_order() {
    let (server, client) = setup().await;
    Mock::given(method("GET"))
        .and(path("/v2/avatar/users/156/outfits"))
        .and(query_param("paginationToken", "N2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": [{ "id": 2, "name": "B", "isEditable": true, "outfitType": "Avatar" }], "paginationToken": "" })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/avatar/users/156/outfits"))
        .and(query_param("paginationToken", ""))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": [{ "id": 6505210781156933u64, "name": "A", "isEditable": true, "outfitType": "Avatar" }],
            "paginationToken": "N2" })))
        .mount(&server)
        .await;
    let list = client.list_outfits(156).await.unwrap();
    let got: Vec<_> = list.iter().map(|o| (o.id, o.name.as_str())).collect();
    assert_eq!(got, [(6505210781156933, "A"), (2, "B")]);

    Mock::given(method("GET"))
        .and(path("/v4/outfits/2/details"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "outfitModel": {
            "id": "2", "name": "B", "playerAvatarType": "R15",
            "bodyColors": { "headColor": "FFCC99", "torsoColor": "111111" },
            "scale": { "height": 1.0, "width": 1.0, "head": 1.0, "depth": 1.0, "proportion": 0.0, "bodyType": 0.0 },
            "assets": [{ "id": 11, "name": "Hat", "assetType": { "id": 8 } },
                       { "id": 12, "meta": { "order": 3, "version": 1 } }]
        } })))
        .mount(&server)
        .await;
    for p in [
        "/v1/avatar/set-player-avatar-type",
        "/v1/avatar/set-scales",
        "/v2/avatar/set-body-colors",
    ] {
        Mock::given(method("POST"))
            .and(path(p))
            .and(header_exists("cookie"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "success": true })))
            .expect(1)
            .mount(&server)
            .await;
    }
    Mock::given(method("POST"))
        .and(path("/v2/avatar/set-wearing-assets"))
        .and(body_json(
            json!({ "assets": [{ "id": 11 }, { "id": 12, "meta": { "order": 3, "version": 1 } }] }),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "invalidAssetIds": [11], "success": false })))
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(client.wear_outfit(COOKIE, 2).await.unwrap(), vec![11]);
    let posts: Vec<_> = server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .filter(|r| r.method.as_str() == "POST")
        .map(|r| {
            (
                r.url.path().to_owned(),
                serde_json::from_slice::<Value>(&r.body).unwrap(),
            )
        })
        .collect();
    let paths: Vec<_> = posts.iter().map(|p| p.0.as_str()).collect();
    assert_eq!(
        paths,
        [
            "/v1/avatar/set-player-avatar-type",
            "/v1/avatar/set-scales",
            "/v2/avatar/set-body-colors",
            "/v2/avatar/set-wearing-assets"
        ]
    );
    assert_eq!(posts[0].1, json!({ "playerAvatarType": "R15" }));
    assert_eq!(posts[2].1, json!({ "headColor3": "FFCC99", "torsoColor3": "111111" }));
}

#[tokio::test]
async fn wear_with_a_dead_cookie_stops_at_the_first_setter() {
    let (server, client) = setup().await;
    Mock::given(method("GET"))
        .and(path("/v4/outfits/2/details"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "outfitModel": {
            "playerAvatarType": "R6", "assets": [{ "id": 11 }] } })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(401))
        .expect(1)
        .mount(&server)
        .await;
    let e = client.wear_outfit(COOKIE, 2).await.unwrap_err();
    assert_eq!(e.code, "cookie_invalid");
    assert!(!e.message.contains("SECRETVALUE"));
}
