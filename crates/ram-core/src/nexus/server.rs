//! The Nexus websocket server: [`Hub`] holds the controlled accounts, who is connected, the script output and the
//! shared elements; [`Server`] accepts `ws://127.0.0.1:{port}/Nexus` (or `0.0.0.0` with external connections), one
//! thread per client, like the Web API listener.
//!
//! Upstream rules kept: a missing `name`/`id` or a name not in Account Control closes the socket after the handshake;
//! a second connection for an account replaces the first; the AutoExecute script goes out once, after the first
//! ping. Added: a local peer whose handshake `Host` (or browser `Origin`) is not loopback is refused with 403, so a
//! web page cannot drive the clients through DNS rebinding or a cross-site websocket.

use std::{
    collections::VecDeque,
    io::{ErrorKind, Write},
    net::{SocketAddr, TcpStream},
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender, TryRecvError},
    },
    time::Duration,
};

use serde::Serialize;
use tungstenite::{
    Message, WebSocket,
    handshake::server::{ErrorResponse, Request as WsRequest, Response as WsResponse},
    http,
    protocol::WebSocketConfig,
};

use super::{ClientMsg, Controlled, Element, ElementKind, ServerCmd, now_ms};
use crate::{AppResult, account::Account, net};

/// Script output lines kept per account.
const LOG_KEEP: usize = 500;
/// Clients connected at once; more are dropped (a flood from outside must not spawn unbounded threads).
const MAX_CONNECTIONS: usize = 128;
/// How often a client thread looks for messages to send while its client is quiet.
const POLL: Duration = Duration::from_millis(50);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
/// Scripts send short JSON; anything bigger is a misbehaving client.
const MESSAGE_MAX: usize = 1024 * 1024;
/// Upstream started a new entry's LastPing 20 s in the past.
const FRESH_PING_AGE_MS: u64 = 20_000;

/// What changed, for the UI.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    /// Connected, disconnected, first ping, or a setting of a controlled account.
    Clients,
    Elements,
    Log(LogLine),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogLine {
    pub at: u64,
    pub user_id: u64,
    pub text: String,
}

/// One controlled account as the UI sees it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientRow {
    pub user_id: u64,
    pub username: String,
    pub auto_execute: String,
    pub place_id: u64,
    pub job_id: String,
    pub relaunch_delay: f64,
    pub auto_relaunch: bool,
    pub is_checked: bool,
    pub online: bool,
    /// Has pinged since it connected (upstream `ClientCanReceive`).
    pub can_receive: bool,
    /// Unix ms of the last ping (or of the last relaunch).
    pub last_ping: u64,
    /// The JobId the client connected from (`UNKNOWN` when it sent none).
    pub in_game_job_id: String,
}

enum Out {
    Text(String),
    Close,
}

struct Live {
    conn: u64,
    tx: Sender<Out>,
    can_receive: bool,
    job: String,
}

struct Entry {
    cfg: Controlled,
    live: Option<Live>,
    last_ping: u64,
    logs: VecDeque<LogLine>,
}

impl Entry {
    fn new(cfg: Controlled) -> Self {
        Self {
            cfg,
            live: None,
            last_ping: now_ms().saturating_sub(FRESH_PING_AGE_MS),
            logs: VecDeque::new(),
        }
    }

    /// Queues `text` for the client; false when it is not connected.
    fn send(&self, text: &str) -> bool {
        self.live
            .as_ref()
            .is_some_and(|l| l.tx.send(Out::Text(text.to_owned())).is_ok())
    }
}

#[derive(Default)]
struct State {
    entries: Vec<Entry>,
    elements: Vec<Element>,
}

pub type Notify = dyn Fn(Change) + Send + Sync;

/// Everything Nexus knows; shared by the server's client threads and the app.
pub struct Hub {
    state: Mutex<State>,
    notify: Box<Notify>,
    /// Where the list is saved (`None` in tests).
    file: Option<PathBuf>,
    /// `[account_control] save_output`: script output appended to `<dir>/<username>.txt`.
    log_dir: Mutex<Option<PathBuf>>,
    next_conn: AtomicU64,
}

impl Hub {
    pub fn new(list: Vec<Controlled>, file: Option<PathBuf>, notify: Box<Notify>) -> Self {
        Self {
            state: Mutex::new(State {
                entries: list.into_iter().map(Entry::new).collect(),
                elements: Vec::new(),
            }),
            notify,
            file,
            log_dir: Mutex::default(),
            next_conn: AtomicU64::new(1),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn save(&self, list: &[Controlled]) {
        if let Some(f) = &self.file
            && let Err(e) = super::save(f, list)
        {
            eprintln!("nexus: list not saved ({})", e.code);
        }
    }

    /// Applies `f` to the list, saves it and tells the UI.
    fn change<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        let (out, list) = {
            let mut s = self.lock();
            let out = f(&mut s);
            (out, s.entries.iter().map(|e| e.cfg.clone()).collect::<Vec<_>>())
        };
        self.save(&list);
        (self.notify)(Change::Clients);
        out
    }

    pub fn set_log_dir(&self, dir: Option<PathBuf>) {
        *self.log_dir.lock().unwrap_or_else(|e| e.into_inner()) = dir;
    }

    pub fn rows(&self) -> Vec<ClientRow> {
        self.lock()
            .entries
            .iter()
            .map(|e| ClientRow {
                user_id: e.cfg.user_id,
                username: e.cfg.username.clone(),
                auto_execute: e.cfg.auto_execute.clone(),
                place_id: e.cfg.place_id,
                job_id: e.cfg.job_id.clone(),
                relaunch_delay: e.cfg.relaunch_delay,
                auto_relaunch: e.cfg.auto_relaunch,
                is_checked: e.cfg.is_checked,
                online: e.live.is_some(),
                can_receive: e.live.as_ref().is_some_and(|l| l.can_receive),
                last_ping: e.last_ping,
                in_game_job_id: e.live.as_ref().map(|l| l.job.clone()).unwrap_or_default(),
            })
            .collect()
    }

    /// Each entry with its last ping (unix ms), for auto-relaunch.
    pub fn list(&self) -> Vec<(Controlled, u64)> {
        self.lock()
            .entries
            .iter()
            .map(|e| (e.cfg.clone(), e.last_ping))
            .collect()
    }

    /// Adds accounts not yet controlled; returns how many were added.
    pub fn add(&self, accounts: &[Account]) -> usize {
        self.change(|s| {
            let before = s.entries.len();
            for a in accounts {
                if !s.entries.iter().any(|e| e.cfg.user_id == a.user_id) {
                    s.entries.push(Entry::new(Controlled::new(a)));
                }
            }
            s.entries.len() - before
        })
    }

    /// Merges an imported list: an entry for an account already controlled replaces its settings (the import wins),
    /// new accounts are appended; connected clients stay connected. Returns how many entries came in.
    pub fn merge(&self, incoming: Vec<Controlled>) -> usize {
        let n = incoming.len();
        self.change(|s| {
            for cfg in incoming {
                match s.entries.iter_mut().find(|e| e.cfg.user_id == cfg.user_id) {
                    Some(e) => e.cfg = cfg,
                    None => s.entries.push(Entry::new(cfg)),
                }
            }
        });
        n
    }

    /// Removes accounts (their clients are disconnected).
    pub fn remove(&self, ids: &[u64]) {
        self.change(|s| {
            let (gone, kept): (Vec<Entry>, Vec<Entry>) = std::mem::take(&mut s.entries)
                .into_iter()
                .partition(|e| ids.contains(&e.cfg.user_id));
            s.entries = kept;
            close_all(&gone);
        });
    }

    /// Changes the settings of `ids`.
    pub fn edit(&self, ids: &[u64], mut f: impl FnMut(&mut Controlled)) {
        self.change(|s| {
            for e in s.entries.iter_mut().filter(|e| ids.contains(&e.cfg.user_id)) {
                f(&mut e.cfg);
            }
        });
    }

    /// After an auto-relaunch: the wait starts again and the account takes the global delay (upstream).
    pub fn relaunched(&self, id: u64, now: u64, delay: f64) {
        self.change(|s| {
            if let Some(e) = s.entries.iter_mut().find(|e| e.cfg.user_id == id) {
                e.last_ping = now;
                e.cfg.relaunch_delay = delay;
            }
        });
    }

    /// Sends `cmd` to `ids`, or to the ticked accounts when `None`. Returns how many connected clients got it.
    pub fn send(&self, ids: Option<&[u64]>, cmd: &ServerCmd) -> usize {
        let text = cmd.text();
        let s = self.lock();
        s.entries
            .iter()
            .filter(|e| ids.map_or(e.cfg.is_checked, |ids| ids.contains(&e.cfg.user_id)))
            .filter(|e| e.send(&text))
            .count()
    }

    pub fn elements(&self) -> Vec<Element> {
        self.lock().elements.clone()
    }

    /// A button press: `ButtonClicked:<name>` to the ticked accounts (upstream).
    pub fn click(&self, name: &str) -> usize {
        self.send(None, &ServerCmd::ButtonClicked(name.to_owned()))
    }

    /// The user edited a text box or numeric; `GetText` returns this from now on.
    pub fn set_text(&self, name: &str, text: &str) {
        if let Some(e) = self
            .lock()
            .elements
            .iter_mut()
            .find(|e| e.kind != ElementKind::NewLine && e.name == name)
        {
            text.clone_into(&mut e.content);
        }
    }

    pub fn clear_elements(&self) {
        self.lock().elements.clear();
        (self.notify)(Change::Elements);
    }

    /// Script output of one account, oldest first.
    pub fn logs(&self, id: u64) -> Vec<LogLine> {
        self.lock()
            .entries
            .iter()
            .find(|e| e.cfg.user_id == id)
            .map(|e| e.logs.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn clear_logs(&self, id: u64) {
        if let Some(e) = self.lock().entries.iter_mut().find(|e| e.cfg.user_id == id) {
            e.logs.clear();
        }
    }

    /// Closes every client (server stopped).
    pub fn disconnect_all(&self) {
        let mut s = self.lock();
        close_all(&s.entries);
        for e in &mut s.entries {
            e.live = None;
        }
        drop(s);
        (self.notify)(Change::Clients);
    }

    /// A client finished the handshake as `name` (exact, as upstream). `None` = not controlled: close it.
    fn connect(&self, name: &str, job: &str) -> Option<(u64, Receiver<Out>)> {
        let conn = self.next_conn.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        let id = {
            let mut s = self.lock();
            let e = s.entries.iter_mut().find(|e| e.cfg.username == name)?;
            if let Some(old) = e.live.take() {
                eprintln!(
                    "nexus: account {} connected again; closing the old connection",
                    e.cfg.user_id
                );
                let _ = old.tx.send(Out::Close);
            }
            e.live = Some(Live {
                conn,
                tx,
                can_receive: false,
                job: if job.is_empty() {
                    "UNKNOWN".into()
                } else {
                    job.to_owned()
                },
            });
            e.last_ping = now_ms();
            e.cfg.user_id
        };
        eprintln!("nexus: account {id} connected");
        (self.notify)(Change::Clients);
        Some((conn, rx))
    }

    fn disconnect(&self, conn: u64) {
        let mut s = self.lock();
        let Some(e) = s
            .entries
            .iter_mut()
            .find(|e| e.live.as_ref().is_some_and(|l| l.conn == conn))
        else {
            return; // replaced or removed already
        };
        e.live = None;
        eprintln!("nexus: account {} disconnected", e.cfg.user_id);
        drop(s);
        (self.notify)(Change::Clients);
    }

    /// One message from connection `conn`.
    fn message(&self, conn: u64, text: &str) {
        let Some(msg) = super::parse(text) else { return };
        let mut s = self.lock();
        let Some(i) = s
            .entries
            .iter()
            .position(|e| e.live.as_ref().is_some_and(|l| l.conn == conn))
        else {
            return;
        };
        let now = now_ms();
        match msg {
            ClientMsg::Ping => {
                let e = &mut s.entries[i];
                e.last_ping = now;
                let Some(live) = e.live.as_mut() else { return };
                if live.can_receive {
                    return;
                }
                live.can_receive = true;
                if !e.cfg.auto_execute.is_empty() {
                    e.send(&ServerCmd::Execute(e.cfg.auto_execute.clone()).text());
                }
                drop(s);
                (self.notify)(Change::Clients);
            }
            ClientMsg::Log(text) => {
                let line = LogLine {
                    at: now,
                    user_id: s.entries[i].cfg.user_id,
                    text,
                };
                let e = &mut s.entries[i];
                if e.logs.len() == LOG_KEEP {
                    e.logs.pop_front();
                }
                e.logs.push_back(line.clone());
                let name = e.cfg.username.clone();
                drop(s);
                self.save_output(&name, &line.text);
                (self.notify)(Change::Log(line));
            }
            ClientMsg::GetText(name) => {
                let text = s
                    .elements
                    .iter()
                    .find(|e| e.kind != ElementKind::NewLine && e.name == name)
                    .map(|e| e.content.clone())
                    .unwrap_or_default();
                s.entries[i].send(&ServerCmd::ElementText(text).text());
            }
            ClientMsg::Echo(text) => {
                for e in &s.entries {
                    e.send(&text);
                }
            }
            ClientMsg::Create(el) => {
                if el.kind != ElementKind::NewLine && s.elements.iter().any(|x| x.name == el.name) {
                    return;
                }
                s.elements.push(el);
                drop(s);
                (self.notify)(Change::Elements);
            }
            ClientMsg::SetRelaunch(v) => self.edit_locked(s, i, |c| c.relaunch_delay = v),
            ClientMsg::SetAutoRelaunch(v) => self.edit_locked(s, i, |c| c.auto_relaunch = v),
            ClientMsg::SetPlaceId(v) => self.edit_locked(s, i, |c| c.place_id = v),
            ClientMsg::SetJobId(v) => self.edit_locked(s, i, |c| c.job_id = v),
        }
    }

    fn edit_locked(&self, mut s: MutexGuard<'_, State>, i: usize, f: impl FnOnce(&mut Controlled)) {
        f(&mut s.entries[i].cfg);
        let list: Vec<Controlled> = s.entries.iter().map(|e| e.cfg.clone()).collect();
        drop(s);
        self.save(&list);
        (self.notify)(Change::Clients);
    }

    fn save_output(&self, username: &str, text: &str) {
        let Some(dir) = self.log_dir.lock().unwrap_or_else(|e| e.into_inner()).clone() else {
            return;
        };
        // Usernames are letters, digits and `_`; anything else never reaches a path.
        if username.is_empty() || !username.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return;
        }
        let written = std::fs::create_dir_all(&dir).and_then(|()| {
            let mut f = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join(format!("{username}.txt")))?;
            writeln!(f, "{text}")
        });
        if let Err(e) = written {
            eprintln!("nexus: output not saved ({e})");
        }
    }
}

fn close_all(entries: &[Entry]) {
    for l in entries.iter().filter_map(|e| e.live.as_ref()) {
        let _ = l.tx.send(Out::Close);
    }
}

/// A running Nexus listener; [`Server::stop`] (or drop) closes the port and every client.
pub struct Server {
    listener: net::Listener,
    hub: Arc<Hub>,
}

impl Server {
    /// Binds and starts accepting. Errors: `nexus_port_invalid` (0), `nexus_port_in_use`, `nexus_port_blocked`.
    pub fn start(port: u16, external: bool, hub: Arc<Hub>) -> AppResult<Self> {
        net::check_port(port, "nexus")?;
        Self::listen(port, external, hub)
    }

    /// [`Self::start`] without the port-0 check (tests bind a free port).
    pub fn listen(port: u16, external: bool, hub: Arc<Hub>) -> AppResult<Self> {
        let h = hub.clone();
        let listener = net::Listener::start(port, external, "nexus", MAX_CONNECTIONS, drop, move |s| serve(s, &h))?;
        Ok(Self { listener, hub })
    }

    pub fn addr(&self) -> SocketAddr {
        self.listener.addr()
    }

    pub fn stop(self) {}
}

impl Drop for Server {
    fn drop(&mut self) {
        self.listener.shutdown();
        self.hub.disconnect_all();
    }
}

fn refuse(status: u16, why: &str) -> ErrorResponse {
    let mut r = ErrorResponse::new(Some(why.to_owned()));
    *r.status_mut() = http::StatusCode::from_u16(status).unwrap_or(http::StatusCode::FORBIDDEN);
    r
}

/// A browser `Origin` naming another site: an `http(s)://` origin whose host is not loopback. Anything else (none,
/// `null`, other schemes, no scheme) is not a web page and passes, so executor websocket clients are never refused.
fn foreign_origin(origin: &str) -> bool {
    let o = origin.trim().to_ascii_lowercase();
    let host = o.strip_prefix("http://").or_else(|| o.strip_prefix("https://"));
    host.is_some_and(|h| !net::loopback_host(h.trim_end_matches('/')))
}

/// The handshake check: `/Nexus` only; a local peer must name a loopback `Host` and must not come from a foreign web
/// page ([`foreign_origin`]). Returns the query string.
fn check(req: &WsRequest, local: bool) -> Result<String, ErrorResponse> {
    if !req.uri().path().trim_end_matches('/').eq_ignore_ascii_case("/Nexus") {
        return Err(refuse(404, "not found"));
    }
    let header = |name: &str| req.headers().get(name).and_then(|h| h.to_str().ok()).unwrap_or("");
    if local && (!net::loopback_host(header("host")) || foreign_origin(header("origin"))) {
        return Err(refuse(403, "Host not allowed"));
    }
    Ok(req.uri().query().unwrap_or("").to_owned())
}

fn param(query: &str, name: &str) -> String {
    net::query_param(query, name).unwrap_or_default()
}

fn serve(stream: TcpStream, hub: &Hub) {
    let local = stream.peer_addr().is_ok_and(|a| a.ip().is_loopback());
    if stream.set_read_timeout(Some(HANDSHAKE_TIMEOUT)).is_err() {
        return;
    }
    let mut query = String::new();
    let config = WebSocketConfig::default()
        .max_message_size(Some(MESSAGE_MAX))
        .max_frame_size(Some(MESSAGE_MAX));
    let callback = |req: &WsRequest, res: WsResponse| {
        query = check(req, local)?;
        Ok(res)
    };
    let Ok(mut ws) = tungstenite::accept_hdr_with_config(stream, callback, Some(config)) else {
        return;
    };
    let (name, id) = (param(&query, "name"), param(&query, "id"));
    let joined = if name.is_empty() || id.is_empty() {
        None
    } else {
        hub.connect(&name, &param(&query, "jobId"))
    };
    let Some((conn, rx)) = joined else {
        let _ = ws.close(None);
        let _ = ws.flush();
        return;
    };
    if ws.get_mut().set_read_timeout(Some(POLL)).is_ok() {
        pump(&mut ws, hub, conn, &rx);
    }
    hub.disconnect(conn);
}

/// Moves messages both ways until either side closes.
fn pump(ws: &mut WebSocket<TcpStream>, hub: &Hub, conn: u64, rx: &Receiver<Out>) {
    loop {
        loop {
            match rx.try_recv() {
                Ok(Out::Text(t)) => {
                    if ws.send(Message::text(t)).is_err() {
                        return;
                    }
                }
                Ok(Out::Close) | Err(TryRecvError::Disconnected) => {
                    let _ = ws.close(None);
                    let _ = ws.flush();
                    return;
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        match ws.read() {
            Ok(Message::Text(t)) => hub.message(conn, t.as_str()),
            Ok(Message::Close(_)) => return,
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                if ws.flush().is_err() {
                    return;
                }
            }
            Err(_) => return,
        }
    }
}
