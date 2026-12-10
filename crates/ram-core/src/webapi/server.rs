//! The Web API listener: plain HTTP/1.1 on `127.0.0.1:{port}` (or `0.0.0.0` with external connections), one request
//! per connection, each on its own thread. Requests are parsed with `httparse` (already in the tree through hyper);
//! the answer comes from a handler closure (normally [`super::handle`]).

use std::{
    io::{self, ErrorKind, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use super::{Request, Response};
use crate::{AppError, AppResult};

pub type Handler = dyn Fn(Request) -> Response + Send + Sync;

/// Request line plus headers.
const HEAD_MAX: usize = 16 * 1024;
/// `SetAvatar`/`SetDescription` bodies are small; anything larger is refused (413).
const BODY_MAX: usize = 1024 * 1024;
/// Requests handled at once; more get 503 (a flood from outside must not spawn unbounded threads).
const MAX_CONNECTIONS: usize = 32;
/// Longest wait for one read or write.
const IO_TIMEOUT: Duration = Duration::from_secs(10);
/// The whole request (head and body) must arrive within this, so slow senders cannot hold the connection slots.
const REQUEST_DEADLINE: Duration = Duration::from_secs(15);

/// A running listener; [`Server::stop`] (or drop) closes the port before returning.
pub struct Server {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Server {
    /// Binds and starts accepting. Port 0 → `webapi_port_invalid`; port taken → `webapi_port_in_use`; reserved by
    /// Windows → `webapi_port_blocked`.
    pub fn start(port: u16, external: bool, handler: Arc<Handler>) -> AppResult<Self> {
        if port == 0 {
            return Err(AppError::new("webapi_port_invalid", "the port must be 1-65535"));
        }
        Self::listen(port, external, handler, REQUEST_DEADLINE)
    }

    /// [`Self::start`] without the port check (tests bind port 0) and with the request deadline given.
    fn listen(port: u16, external: bool, handler: Arc<Handler>, deadline: Duration) -> AppResult<Self> {
        let ip = if external {
            Ipv4Addr::UNSPECIFIED
        } else {
            Ipv4Addr::LOCALHOST
        };
        let listener = TcpListener::bind((ip, port)).map_err(|e| match e.kind() {
            ErrorKind::AddrInUse => AppError::new("webapi_port_in_use", format!("port {port} is already in use")),
            ErrorKind::PermissionDenied => AppError::new(
                "webapi_port_blocked",
                format!("Windows does not allow listening on port {port}"),
            ),
            _ => AppError::new("webapi_bind", e.to_string()),
        })?;
        let addr = listener.local_addr()?;
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let thread = std::thread::Builder::new()
            .name("webapi".into())
            .spawn(move || accept_loop(&listener, &flag, &handler, deadline))?;
        Ok(Self {
            addr,
            stop,
            thread: Some(thread),
        })
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Stops accepting and closes the port (requests already being answered finish on their own threads).
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        let Some(t) = self.thread.take() else { return };
        self.stop.store(true, Ordering::SeqCst);
        // Wakes the blocking accept; it sees the flag and drops the listener.
        let _ = TcpStream::connect_timeout(
            &SocketAddr::from((Ipv4Addr::LOCALHOST, self.addr.port())),
            Duration::from_secs(1),
        );
        let _ = t.join();
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Decrements the in-flight count when a connection thread ends, however it ends.
struct Slot(Arc<AtomicUsize>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn accept_loop(listener: &TcpListener, stop: &AtomicBool, handler: &Arc<Handler>, deadline: Duration) {
    let busy = Arc::new(AtomicUsize::new(0));
    for conn in listener.incoming() {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        let Ok(mut stream) = conn else { continue };
        if busy.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            busy.fetch_sub(1, Ordering::SeqCst);
            let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
            let _ = write_response(&mut stream, 503, "Too many requests at once");
            continue;
        }
        let (slot, handler) = (Slot(busy.clone()), handler.clone());
        let spawned = std::thread::Builder::new().name("webapi-conn".into()).spawn(move || {
            let _slot = slot;
            let _ = serve(stream, &*handler, deadline);
        });
        if let Err(e) = spawned {
            eprintln!("webapi: connection dropped ({e})");
        }
    }
}

/// What the head of a request says.
struct Head {
    len: usize,
    target: String,
    host: String,
    content_length: usize,
    chunked: bool,
    expect_continue: bool,
}

fn parse_head(buf: &[u8]) -> Result<Option<Head>, ()> {
    let mut headers = [httparse::EMPTY_HEADER; 64];
    let mut r = httparse::Request::new(&mut headers);
    let len = match r.parse(buf) {
        Ok(httparse::Status::Complete(n)) => n,
        Ok(httparse::Status::Partial) => return Ok(None),
        Err(_) => return Err(()),
    };
    let mut head = Head {
        len,
        target: r.path.unwrap_or("/").to_owned(),
        host: String::new(),
        content_length: 0,
        chunked: false,
        expect_continue: false,
    };
    for h in r.headers.iter() {
        let value = String::from_utf8_lossy(h.value);
        let value = value.trim();
        if h.name.eq_ignore_ascii_case("content-length") {
            head.content_length = value.parse().map_err(|_| ())?;
        } else if h.name.eq_ignore_ascii_case("transfer-encoding") {
            head.chunked = value.to_ascii_lowercase().contains("chunked");
        } else if h.name.eq_ignore_ascii_case("expect") {
            head.expect_continue = value.eq_ignore_ascii_case("100-continue");
        } else if h.name.eq_ignore_ascii_case("host") {
            head.host = value.to_owned();
        }
    }
    Ok(Some(head))
}

/// One read that fails with `TimedOut` once the whole request's deadline `until` has passed.
fn read_by(s: &mut TcpStream, buf: &mut [u8], until: Instant) -> io::Result<usize> {
    let left = until.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(ErrorKind::TimedOut.into());
    }
    s.set_read_timeout(Some(left.min(IO_TIMEOUT)))?;
    s.read(buf)
}

fn serve(mut s: TcpStream, handler: &Handler, deadline: Duration) -> io::Result<()> {
    s.set_write_timeout(Some(IO_TIMEOUT))?;
    let local = s.peer_addr()?.ip().is_loopback();
    match read_request(&mut s, local, Instant::now() + deadline) {
        Ok(Some(req)) => {
            let res = handler(req);
            write_response(&mut s, res.status, &res.body)
        }
        Ok(None) => Ok(()),
        Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => {
            write_response(&mut s, 408, "Request took too long")
        }
        Err(e) => Err(e),
    }
}

/// Reads one request; a malformed or refused one is answered here and gives `None`.
fn read_request(s: &mut TcpStream, local: bool, until: Instant) -> io::Result<Option<Request>> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 4096];
    let head = loop {
        let n = read_by(s, &mut chunk, until)?;
        if n == 0 {
            return Ok(None);
        }
        buf.extend_from_slice(&chunk[..n]);
        match parse_head(&buf) {
            Ok(Some(h)) => break h,
            Ok(None) if buf.len() < HEAD_MAX => {}
            _ => return write_response(s, 400, "Bad Request").map(|()| None),
        }
    };
    // shortcut: chunked request bodies are refused; scripts and executors send Content-Length. Add a chunk
    // decoder if a client needs it.
    if head.chunked {
        return write_response(s, 411, "Send the body with Content-Length").map(|()| None);
    }
    if head.content_length > BODY_MAX {
        return write_response(s, 413, "Body too large").map(|()| None);
    }
    if head.expect_continue && head.content_length > 0 {
        s.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
    }
    let mut body = buf.split_off(head.len);
    while body.len() < head.content_length {
        let n = read_by(s, &mut chunk, until)?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(head.content_length);
    let (path, query) = head.target.split_once('?').unwrap_or((head.target.as_str(), ""));
    Ok(Some(Request {
        path: path.to_owned(),
        query: query.to_owned(),
        body: String::from_utf8_lossy(&body).into_owned(),
        host: head.host,
        local,
    }))
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        408 => "Request Timeout",
        404 => "Not Found",
        411 => "Length Required",
        413 => "Payload Too Large",
        503 => "Service Unavailable",
        _ => "",
    }
}

/// Upstream's reply: `text/plain; charset=utf-8`, and on an error status the body again in a `ws-error` header
/// (only when it fits in a header).
fn write_response(s: &mut TcpStream, status: u16, body: &str) -> io::Result<()> {
    let mut head = format!(
        "HTTP/1.1 {status} {}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n",
        reason(status),
        body.len()
    );
    if status > 299 && !body.is_empty() && body.len() < 4096 && body.bytes().all(|b| (0x20..0x7f).contains(&b)) {
        head.push_str(&format!("ws-error: {body}\r\n"));
    }
    head.push_str("\r\n");
    s.write_all(head.as_bytes())?;
    s.write_all(body.as_bytes())?;
    s.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn echo() -> Arc<Handler> {
        Arc::new(|r: Request| Response {
            status: if r.local { 200 } else { 401 },
            body: format!("{}|{}|{}|{}", r.host, r.path, r.query, r.body),
            method: None,
            account_id: None,
        })
    }

    fn start(handler: Arc<Handler>) -> Server {
        Server::listen(0, false, handler, REQUEST_DEADLINE).unwrap()
    }

    fn send(addr: SocketAddr, raw: &[u8]) -> String {
        let mut s = TcpStream::connect(addr).unwrap();
        s.write_all(raw).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    }

    #[test]
    fn serves_one_request_per_connection_and_closes_the_port_on_stop() {
        let server = start(echo());
        let addr = server.addr();
        assert!(addr.ip().is_loopback(), "loopback only by default");
        let res = send(
            addr,
            b"POST /v2/SetAlias?Account=a&x=1 HTTP/1.1\r\nHost: x\r\nContent-Length: 5\r\n\r\nhello",
        );
        assert!(res.starts_with("HTTP/1.1 200 OK\r\n"), "{res}");
        assert!(res.contains("Content-Type: text/plain; charset=utf-8"));
        assert!(res.ends_with("\r\n\r\nx|/v2/SetAlias|Account=a&x=1|hello"), "{res}");
        // Body sent after `100 Continue`, as curl does for larger bodies.
        let res = send(
            addr,
            b"POST /a HTTP/1.1\r\nContent-Length: 2\r\nExpect: 100-continue\r\n\r\nhi",
        );
        assert!(res.starts_with("HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK"), "{res}");
        assert!(send(addr, b"GARBAGE\r\n\r\n").starts_with("HTTP/1.1 400"));
        let big = format!("POST /a HTTP/1.1\r\nContent-Length: {}\r\n\r\n", BODY_MAX + 1);
        assert!(send(addr, big.as_bytes()).starts_with("HTTP/1.1 413"));
        server.stop();
        assert!(TcpStream::connect(addr).is_err(), "port closed after stop");
    }

    #[test]
    fn port_in_use_is_a_clean_error() {
        let taken = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = taken.local_addr().unwrap().port();
        let e = Server::start(port, false, echo()).err().unwrap();
        assert_eq!(e.code, "webapi_port_in_use");
        assert_eq!(
            Server::start(0, false, echo()).err().unwrap().code,
            "webapi_port_invalid"
        );
    }

    #[test]
    fn slow_sender_is_cut_off_at_the_request_deadline() {
        let server = Server::listen(0, false, echo(), Duration::from_millis(400)).unwrap();
        let mut s = TcpStream::connect(server.addr()).unwrap();
        let t0 = Instant::now();
        // A byte every 100 ms (each read succeeds), then a stall: only the whole-request deadline (not the 10 s
        // per-read timeout) ends it.
        for b in b"GET" {
            s.write_all(&[*b]).unwrap();
            std::thread::sleep(Duration::from_millis(100));
        }
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        assert!(out.starts_with("HTTP/1.1 408"), "{out}");
        assert!(t0.elapsed() < Duration::from_secs(2), "{:?}", t0.elapsed());
    }

    #[test]
    fn error_status_repeats_the_body_in_ws_error() {
        let server = start(Arc::new(|_| Response {
            status: 401,
            body: "Invalid Password".into(),
            method: None,
            account_id: None,
        }));
        let res = send(server.addr(), b"GET /GetCookie HTTP/1.1\r\n\r\n");
        assert!(res.starts_with("HTTP/1.1 401 Unauthorized"), "{res}");
        assert!(res.contains("ws-error: Invalid Password\r\n"));
    }
}
