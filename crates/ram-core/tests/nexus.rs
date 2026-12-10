//! Nexus over real sockets: a small websocket client speaks exactly what upstream `Nexus.lua` sends
//! (`HttpService:JSONEncode{Name=..., Payload=...}`, `ping` with no payload, numbers as JSON numbers) and reads the
//! plain-text commands it would act on.

use std::{
    fs,
    net::{SocketAddr, TcpStream},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use ram_core::{
    account::{Account, Secret},
    nexus::{
        self, Controlled, ElementKind, ServerCmd,
        server::{Change, Hub, Server},
    },
};
use serde_json::{Value, json};
use tungstenite::{Message, WebSocket, client::IntoClientRequest};

type Ws = WebSocket<TcpStream>;

fn account(id: u64, name: &str) -> Account {
    Account::new(id, name, Secret::new("_FAKE_COOKIE"))
}

fn controlled(id: u64, name: &str) -> Controlled {
    Controlled::new(&account(id, name))
}

struct Rig {
    server: Server,
    hub: Arc<Hub>,
    changes: Arc<Mutex<Vec<Change>>>,
}

fn rig(list: Vec<Controlled>, file: Option<PathBuf>) -> Rig {
    let changes = Arc::new(Mutex::new(Vec::new()));
    let sink = changes.clone();
    let hub = Arc::new(Hub::new(list, file, Box::new(move |c| sink.lock().unwrap().push(c))));
    let server = Server::listen(0, false, hub.clone()).unwrap();
    Rig { server, hub, changes }
}

impl Rig {
    fn addr(&self) -> SocketAddr {
        self.server.addr()
    }

    /// Connects like `Nexus:Connect` with `?name=&id=&jobId=`.
    fn connect(&self, query: &str) -> Ws {
        let stream = TcpStream::connect(self.addr()).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let url = format!("ws://{}/Nexus?{query}", self.addr());
        tungstenite::client(url.as_str(), stream).unwrap().0
    }

    fn online(&self, id: u64) -> bool {
        self.hub.rows().iter().any(|r| r.user_id == id && r.online)
    }
}

/// `Nexus:Send(Command, Payload)`.
fn send(ws: &mut Ws, name: &str, payload: Option<Value>) {
    let mut msg = json!({ "Name": name });
    if let Some(p) = payload {
        msg["Payload"] = p;
    }
    ws.send(Message::text(msg.to_string())).unwrap();
}

/// The next text message, or `None` when the server closed the socket.
fn recv(ws: &mut Ws) -> Option<String> {
    loop {
        match ws.read() {
            Ok(Message::Text(t)) => return Some(t.as_str().to_owned()),
            Ok(Message::Close(_)) | Err(_) => return None,
            Ok(_) => {}
        }
    }
}

/// Nothing arrives within `ms`.
fn quiet(ws: &mut Ws, ms: u64) -> bool {
    ws.get_mut().set_read_timeout(Some(Duration::from_millis(ms))).unwrap();
    let r = match ws.read() {
        Err(tungstenite::Error::Io(e)) => {
            matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut)
        }
        _ => false,
    };
    ws.get_mut().set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    r
}

fn until(what: &str, f: impl Fn() -> bool) {
    let t0 = Instant::now();
    while !f() {
        assert!(t0.elapsed() < Duration::from_secs(5), "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn connect_params_and_refusals() {
    let r = rig(vec![controlled(1, "alpha_one")], None);
    let _ws = r.connect("name=alpha_one&id=1&jobId=abc-123");
    until("online", || r.online(1));
    let row = r.hub.rows().remove(0);
    assert_eq!(row.in_game_job_id, "abc-123");
    assert!(!row.can_receive, "no ping yet");
    assert!(r.changes.lock().unwrap().contains(&Change::Clients));

    // Missing name or id, or a name not in Account Control: the socket is accepted and then closed (upstream).
    for q in [
        "id=1&jobId=x",
        "name=alpha_one&jobId=x",
        "name=&id=1",
        "name=stranger&id=9&jobId=x",
    ] {
        let mut ws = r.connect(q);
        assert_eq!(recv(&mut ws), None, "{q} closed");
    }
    // No jobId: shown as UNKNOWN (upstream).
    let r2 = rig(vec![controlled(2, "bravo_two")], None);
    let _ws = r2.connect("name=bravo_two&id=2");
    until("online", || r2.online(2));
    assert_eq!(r2.hub.rows()[0].in_game_job_id, "UNKNOWN");
}

#[test]
fn foreign_host_or_browser_origin_is_refused() {
    let r = rig(vec![controlled(1, "alpha_one")], None);
    for (header, value) in [
        ("Host", "evil.example:5242"),
        ("Origin", "https://evil.example"),
        ("Origin", "HTTP://evil.example:80"),
    ] {
        let mut req = format!("ws://{}/Nexus?name=alpha_one&id=1", r.addr())
            .into_client_request()
            .unwrap();
        req.headers_mut().insert(header, value.parse().unwrap());
        let stream = TcpStream::connect(r.addr()).unwrap();
        match tungstenite::client(req, stream) {
            Err(tungstenite::HandshakeError::Failure(tungstenite::Error::Http(res))) => {
                assert_eq!(res.status(), 403, "{header}");
            }
            other => panic!("{header}: expected 403, got {:?}", other.map(|_| ())),
        }
        assert!(!r.online(1));
    }
    // A loopback page origin (the app itself), and any Origin that is not an http(s) web page (executors may send
    // "null", a bare name or another scheme), connect.
    for origin in ["http://localhost:1420", "null", "Synapse", "app://roblox", "file://"] {
        let mut req = format!("ws://localhost:{}/Nexus?name=alpha_one&id=1", r.addr().port())
            .into_client_request()
            .unwrap();
        req.headers_mut().insert("Origin", origin.parse().unwrap());
        let stream = TcpStream::connect(r.addr()).unwrap();
        let _ws = tungstenite::client(req, stream).unwrap_or_else(|e| panic!("{origin}: {e}"));
        until("online", || r.online(1));
    }
}

#[test]
fn second_connection_replaces_the_first() {
    let r = rig(vec![controlled(1, "alpha_one")], None);
    let mut first = r.connect("name=alpha_one&id=1&jobId=old");
    until("online", || r.online(1));
    let mut second = r.connect("name=alpha_one&id=1&jobId=new");
    assert_eq!(recv(&mut first), None, "old connection closed");
    until("new job", || r.hub.rows()[0].in_game_job_id == "new");
    // The old socket's close must not mark the new one offline.
    std::thread::sleep(Duration::from_millis(200));
    assert!(r.online(1));
    assert_eq!(r.hub.send(Some(&[1]), &ServerCmd::Rejoin), 1);
    assert_eq!(recv(&mut second).as_deref(), Some("rejoin"));
}

#[test]
fn ping_sets_last_ping_and_auto_execute_follows_the_first_ping_once() {
    let mut c = controlled(1, "alpha_one");
    c.auto_execute = "print('hello from RAM')".into();
    let r = rig(vec![c], None);
    let mut ws = r.connect("name=alpha_one&id=1&jobId=j");
    until("online", || r.online(1));
    assert!(quiet(&mut ws, 300), "AutoExecute waits for the first ping");
    let before = r.hub.rows()[0].last_ping;
    std::thread::sleep(Duration::from_millis(20));
    send(&mut ws, "ping", None);
    assert_eq!(recv(&mut ws).as_deref(), Some("execute print('hello from RAM')"));
    until("can receive", || r.hub.rows()[0].can_receive);
    assert!(r.hub.rows()[0].last_ping > before, "ping moved LastPing");
    send(&mut ws, "ping", None);
    assert!(quiet(&mut ws, 300), "sent once per connection");
    // Disconnect: offline, LastPing stays (the UI shows it ageing).
    let last = r.hub.rows()[0].last_ping;
    drop(ws);
    until("offline", || !r.online(1));
    assert_eq!(r.hub.rows()[0].last_ping, last);
}

#[test]
fn every_element_with_defaults_and_get_text_round_trip() {
    let r = rig(vec![controlled(1, "alpha_one")], None);
    let mut ws = r.connect("name=alpha_one&id=1&jobId=j");
    until("online", || r.online(1));
    // Nexus:CreateButton('Go', 'Go!'), CreateTextBox with Size {120,30}, CreateLabel with Margins, NewLine,
    // CreateNumeric('Speed', 16, 1, 0.5).
    send(&mut ws, "CreateButton", Some(json!({ "Name": "Go", "Content": "Go!" })));
    send(
        &mut ws,
        "CreateTextBox",
        Some(json!({ "Name": "Box", "Content": "type", "Size": "120,30" })),
    );
    send(
        &mut ws,
        "CreateLabel",
        Some(json!({ "Name": "Lbl", "Content": "Status", "Margin": "1,2,3,4" })),
    );
    send(&mut ws, "NewLine", None);
    send(
        &mut ws,
        "CreateNumeric",
        Some(json!({ "Name": "Speed", "Content": "16", "DecimalPlaces": 1, "Increment": 0.5 })),
    );
    send(
        &mut ws,
        "CreateButton",
        Some(json!({ "Name": "Go", "Content": "duplicate" })),
    );
    until("elements", || r.hub.elements().len() == 5);
    let els = r.hub.elements();
    let kinds: Vec<ElementKind> = els.iter().map(|e| e.kind).collect();
    assert_eq!(
        kinds,
        [
            ElementKind::Button,
            ElementKind::TextBox,
            ElementKind::Label,
            ElementKind::NewLine,
            ElementKind::Numeric
        ]
    );
    assert_eq!(
        (els[0].content.as_str(), els[0].size, els[0].margin),
        ("Go!", [75, 22], [3, 2, 3, 3]),
        "first Go kept"
    );
    assert_eq!((els[1].size, els[1].margin), ([120, 30], [3, 2, 3, 3]));
    assert_eq!((els[2].size, els[2].margin), ([75, 22], [1, 2, 3, 4]));
    assert_eq!(
        (els[4].content.as_str(), els[4].decimals, els[4].increment),
        ("16.0", 1, 0.5)
    );
    assert!(r.changes.lock().unwrap().contains(&Change::Elements));

    // Nexus:GetText('Box') → `ElementText:<text>`; the UI's edit is what it reads.
    send(&mut ws, "GetText", Some(json!({ "Name": "Box" })));
    assert_eq!(recv(&mut ws).as_deref(), Some("ElementText:type"));
    r.hub.set_text("Box", "edited in RAM");
    send(&mut ws, "GetText", Some(json!({ "Name": "Box" })));
    assert_eq!(recv(&mut ws).as_deref(), Some("ElementText:edited in RAM"));
    send(&mut ws, "GetText", Some(json!({ "Name": "Missing" })));
    assert_eq!(recv(&mut ws).as_deref(), Some("ElementText:"));
}

#[test]
fn echo_reaches_every_client_and_commands_go_where_asked() {
    let mut b = controlled(2, "bravo_two");
    b.is_checked = true;
    let r = rig(vec![controlled(1, "alpha_one"), b], None);
    let mut a = r.connect("name=alpha_one&id=1&jobId=j");
    let mut bw = r.connect("name=bravo_two&id=2&jobId=j");
    until("both online", || r.online(1) && r.online(2));
    send(&mut a, "Echo", Some(json!({ "Content": "teleport 1 2" })));
    assert_eq!(recv(&mut a).as_deref(), Some("teleport 1 2"), "sender gets it too");
    assert_eq!(recv(&mut bw).as_deref(), Some("teleport 1 2"));

    // Every built-in, to one account.
    for (cmd, wire) in [
        (ServerCmd::Execute("game:Shutdown()".into()), "execute game:Shutdown()"),
        (
            ServerCmd::Teleport {
                place: 606,
                job: Some("abc".into()),
            },
            "teleport 606 abc",
        ),
        (ServerCmd::Rejoin, "rejoin"),
        (ServerCmd::Mute, "mute"),
        (ServerCmd::Unmute, "unmute"),
        (ServerCmd::Performance(Some(10)), "performance 10"),
    ] {
        assert_eq!(r.hub.send(Some(&[1]), &cmd), 1);
        assert_eq!(recv(&mut a).as_deref(), Some(wire));
    }
    // No target: the ticked accounts (bravo). A button press goes there too (upstream).
    assert_eq!(r.hub.send(None, &ServerCmd::Mute), 1);
    assert_eq!(recv(&mut bw).as_deref(), Some("mute"));
    send(
        &mut a,
        "CreateButton",
        Some(json!({ "Name": "Farm", "Content": "Farm" })),
    );
    until("button", || !r.hub.elements().is_empty());
    assert_eq!(r.hub.click("Farm"), 1);
    assert_eq!(recv(&mut bw).as_deref(), Some("ButtonClicked:Farm"));
    assert!(quiet(&mut a, 200), "unticked account got nothing");
}

#[test]
fn script_settings_log_and_saved_output() {
    let dir = std::env::temp_dir().join(format!("ram-core-nexus-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let file = dir.join("account_control.json");
    let r = rig(vec![controlled(1, "alpha_one")], Some(file.clone()));
    r.hub.set_log_dir(Some(dir.join("nexus-logs")));
    let mut ws = r.connect("name=alpha_one&id=1&jobId=j");
    until("online", || r.online(1));
    send(&mut ws, "SetRelaunch", Some(json!({ "Seconds": 45 })));
    send(&mut ws, "SetAutoRelaunch", Some(json!({ "Content": "true" })));
    send(&mut ws, "SetPlaceId", Some(json!({ "Content": 606_849_621 })));
    send(&mut ws, "SetJobId", Some(json!({ "Content": "job-9" })));
    send(&mut ws, "Log", Some(json!({ "Content": "farmed 10 coins" })));
    until("log", || r.hub.logs(1).len() == 1);
    let row = r.hub.rows().remove(0);
    assert_eq!(
        (row.relaunch_delay, row.auto_relaunch, row.place_id, row.job_id.as_str()),
        (45.0, true, 606_849_621, "job-9")
    );
    assert_eq!(r.hub.logs(1)[0].text, "farmed 10 coins");
    assert!(
        r.changes
            .lock()
            .unwrap()
            .iter()
            .any(|c| matches!(c, Change::Log(l) if l.text == "farmed 10 coins"))
    );
    let saved = nexus::load(&file).unwrap();
    assert_eq!(
        (saved[0].place_id, saved[0].job_id.as_str()),
        (606_849_621, "job-9"),
        "settings persisted"
    );
    let out = fs::read_to_string(dir.join("nexus-logs/alpha_one.txt")).unwrap();
    assert_eq!(out, "farmed 10 coins\n");
    drop(ws);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn stop_closes_clients_and_the_port() {
    let r = rig(vec![controlled(1, "alpha_one")], None);
    let mut ws = r.connect("name=alpha_one&id=1&jobId=j");
    until("online", || r.online(1));
    let (addr, hub) = (r.addr(), r.hub.clone());
    r.server.stop();
    assert_eq!(recv(&mut ws), None, "client closed");
    assert!(!hub.rows()[0].online);
    assert!(TcpStream::connect(addr).is_err(), "port closed");
}

#[test]
fn imports_upstream_account_control_data() {
    let json =
        fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/AccountControlData.json"))
            .unwrap();
    let accounts = [account(1001, "alpha_one"), account(1002, "bravo_two")];
    let list = nexus::import(&json, &accounts).unwrap();
    assert_eq!(list.len(), 2, "unknown account dropped, duplicate kept once");
    let a = &list[0];
    assert_eq!(
        (a.user_id, a.username.as_str(), a.auto_execute.as_str()),
        (1001, "alpha_one", "print('hi')")
    );
    assert_eq!(
        (a.place_id, a.job_id.as_str(), a.relaunch_delay),
        (606_849_621, "job-1", 45.5)
    );
    assert!(a.auto_relaunch && a.is_checked);
    let b = &list[1];
    assert_eq!(
        (b.user_id, b.job_id.as_str(), b.auto_relaunch),
        (1002, "", false),
        "null JobId reads as empty"
    );
    assert_eq!(
        nexus::import("not json", &accounts).err().unwrap().code,
        "nexus_import_invalid"
    );
    // Our own file round-trips through the same format.
    let dir = std::env::temp_dir().join(format!("ram-core-nexus-import-{}", std::process::id()));
    let path = dir.join("account_control.json");
    nexus::save(&path, &list).unwrap();
    assert_eq!(nexus::load(&path).unwrap(), list);
    assert!(nexus::load(&dir.join("missing.json")).unwrap().is_empty());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn merge_keeps_connections_imported_settings_win() {
    let r = rig(vec![controlled(1, "alpha_one")], None);
    let mut ws = r.connect("name=alpha_one&id=1&jobId=j");
    until("online", || r.online(1));
    let mut a = controlled(1, "alpha_one");
    a.place_id = 42;
    a.auto_relaunch = true;
    assert_eq!(r.hub.merge(vec![a, controlled(2, "bravo_two")]), 2);
    let rows = r.hub.rows();
    assert_eq!(rows.len(), 2, "new account appended");
    assert_eq!(
        (rows[0].user_id, rows[0].place_id, rows[0].auto_relaunch),
        (1, 42, true)
    );
    assert!(rows[0].online, "the connected client stays connected");
    assert!(!rows[1].online);
    assert_eq!(r.hub.send(Some(&[1]), &ServerCmd::Rejoin), 1);
    assert_eq!(recv(&mut ws).as_deref(), Some("rejoin"));
}
