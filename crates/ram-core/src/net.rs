//! What the local listeners (Web API, Nexus) share: the accept loop with its connection cap ([`Listener`]), binding
//! with clean errors, the DNS-rebinding `Host` check and query-string parameters.

use std::{
    io::ErrorKind,
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::JoinHandle,
    time::Duration,
};

use crate::{AppError, AppResult, launch::vip};

/// A running accept loop: each connection is served by `serve` on its own thread, at most `max` at once (one more
/// goes to `full` on the accept thread). [`Listener::shutdown`] (or drop) closes the port before returning.
pub(crate) struct Listener {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Listener {
    /// Binds (errors as [`bind`]) and starts accepting. `what` names the threads and the error codes.
    pub(crate) fn start(
        port: u16,
        external: bool,
        what: &'static str,
        max: usize,
        full: fn(TcpStream),
        serve: impl Fn(TcpStream) + Send + Sync + 'static,
    ) -> AppResult<Self> {
        let listener = bind(port, external, what)?;
        // Polled, not blocking: stop never depends on waking a blocked `accept`.
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let serve = Arc::new(serve);
        let thread = std::thread::Builder::new()
            .name(what.into())
            .spawn(move || accept_loop(&listener, &flag, what, max, full, &serve))?;
        Ok(Self {
            addr,
            stop,
            thread: Some(thread),
        })
    }

    pub(crate) fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Stops accepting and closes the port (connections already served finish on their own threads). Returns within
    /// one [`ACCEPT_POLL`]; the port is closed when it returns. Idempotent.
    pub(crate) fn shutdown(&mut self) {
        let Some(t) = self.thread.take() else { return };
        self.stop.store(true, Ordering::SeqCst);
        let _ = t.join();
    }
}

impl Drop for Listener {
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

fn accept_loop<F: Fn(TcpStream) + Send + Sync + 'static>(
    listener: &TcpListener,
    stop: &AtomicBool,
    what: &str,
    max: usize,
    full: fn(TcpStream),
    serve: &Arc<F>,
) {
    let busy = Arc::new(AtomicUsize::new(0));
    while !stop.load(Ordering::SeqCst) {
        let stream = match listener.accept() {
            Ok((s, _)) => s,
            // WouldBlock is the idle case; other errors (e.g. out of handles) must not spin either.
            Err(_) => {
                std::thread::sleep(ACCEPT_POLL);
                continue;
            }
        };
        // Windows hands out accepted sockets in the listener's non-blocking mode.
        if stream.set_nonblocking(false).is_err() {
            continue;
        }
        if busy.fetch_add(1, Ordering::SeqCst) >= max {
            busy.fetch_sub(1, Ordering::SeqCst);
            full(stream);
            continue;
        }
        let (slot, serve) = (Slot(busy.clone()), serve.clone());
        let spawned = std::thread::Builder::new().name(format!("{what}-conn")).spawn(move || {
            let _slot = slot;
            serve(stream);
        });
        if let Err(e) = spawned {
            eprintln!("{what}: connection dropped ({e})");
        }
    }
}

/// A query-string parameter, percent- and `+`-decoded; names match case-insensitively (.NET `QueryString`).
pub(crate) fn query_param(query: &str, name: &str) -> Option<String> {
    let dec = |s: &str| vip::decode(&s.replace('+', " "));
    query.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
        dec(k).eq_ignore_ascii_case(name).then(|| dec(v))
    })
}

/// Binds `127.0.0.1:port` (`0.0.0.0` with `external`). Errors are `<what>_port_in_use`, `<what>_port_blocked`
/// (reserved by Windows) or `<what>_bind`.
pub(crate) fn bind(port: u16, external: bool, what: &str) -> AppResult<TcpListener> {
    let ip = if external {
        Ipv4Addr::UNSPECIFIED
    } else {
        Ipv4Addr::LOCALHOST
    };
    TcpListener::bind((ip, port)).map_err(|e| match e.kind() {
        ErrorKind::AddrInUse => AppError::new(format!("{what}_port_in_use"), format!("port {port} is already in use")),
        ErrorKind::PermissionDenied => AppError::new(
            format!("{what}_port_blocked"),
            format!("Windows does not allow listening on port {port}"),
        ),
        _ => AppError::new(format!("{what}_bind"), e.to_string()),
    })
}

/// Port 0 would bind a random port nobody knows: `<what>_port_invalid`.
pub(crate) fn check_port(port: u16, what: &str) -> AppResult<()> {
    if port == 0 {
        return Err(AppError::new(
            format!("{what}_port_invalid"),
            "the port must be 1-65535",
        ));
    }
    Ok(())
}

/// How often an idle accept loop looks for a connection or its stop flag.
const ACCEPT_POLL: Duration = Duration::from_millis(50);

/// A `Host` header naming this machine: `localhost`, `127.0.0.1` or `[::1]`, with or without a port. A missing one
/// passes: browsers always send it, so a DNS-rebinding page cannot leave it out.
pub(crate) fn loopback_host(host: &str) -> bool {
    let h = host.trim().to_ascii_lowercase();
    let (name, port) = match h.strip_prefix('[') {
        Some(v6) => v6.split_once(']').unwrap_or((v6, "?")),
        None => h.split_once(':').map_or((h.as_str(), ""), |(n, p)| (n, p)),
    };
    let port_ok = port.is_empty() || port.trim_start_matches(':').bytes().all(|b| b.is_ascii_digit());
    h.is_empty() || (port_ok && matches!(name, "localhost" | "127.0.0.1" | "::1"))
}

#[cfg(test)]
mod tests {
    use std::{
        io::{Read, Write},
        net::TcpStream,
        sync::atomic::{AtomicBool, AtomicUsize, Ordering},
        time::{Duration, Instant},
    };

    use super::{Listener, loopback_host, query_param};

    #[test]
    fn connections_over_the_cap_go_to_full_and_stop_closes_the_port() {
        static RELEASE: AtomicBool = AtomicBool::new(false);
        static FULL: AtomicUsize = AtomicUsize::new(0);
        let full = |mut s: TcpStream| {
            FULL.fetch_add(1, Ordering::SeqCst);
            let _ = s.write_all(b"full");
        };
        // Each served connection answers "ok" and is held open until released.
        let serve = |mut s: TcpStream| {
            let _ = s.write_all(b"ok");
            while !RELEASE.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        let mut l = Listener::start(0, false, "captest", 1, full, serve).unwrap();
        let addr = l.addr();
        let reply = |s: &mut TcpStream| {
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut buf = [0u8; 4];
            let n = s.read(&mut buf).unwrap();
            String::from_utf8_lossy(&buf[..n]).into_owned()
        };
        let mut first = TcpStream::connect(addr).unwrap();
        assert_eq!(reply(&mut first), "ok");
        let mut second = TcpStream::connect(addr).unwrap();
        assert_eq!(reply(&mut second), "full", "over the cap of 1");
        assert_eq!(FULL.load(Ordering::SeqCst), 1);

        RELEASE.store(true, Ordering::SeqCst);
        drop(first);
        // The slot frees once the first connection's thread ends.
        let t0 = Instant::now();
        let third = loop {
            let mut s = TcpStream::connect(addr).unwrap();
            let r = reply(&mut s);
            if r == "ok" || t0.elapsed() > Duration::from_secs(5) {
                break r;
            }
        };
        assert_eq!(third, "ok", "a freed slot serves again");

        let t0 = Instant::now();
        l.shutdown();
        assert!(t0.elapsed() < Duration::from_secs(1), "stop returns promptly");
        assert!(TcpStream::connect(addr).is_err(), "port closed when stop returns");
    }

    #[test]
    fn query_params_decode_names_and_values() {
        let q = "Na%6De=bob+the%20alt&ID=5&empty=&flag";
        assert_eq!(query_param(q, "name").as_deref(), Some("bob the alt"));
        assert_eq!(query_param(q, "id").as_deref(), Some("5"));
        assert_eq!(query_param(q, "empty").as_deref(), Some(""));
        assert_eq!(query_param(q, "flag").as_deref(), Some(""));
        assert_eq!(query_param(q, "jobId"), None);
    }

    #[test]
    fn loopback_hosts_only() {
        for ok in [
            "",
            "localhost",
            "LOCALHOST:5242",
            "127.0.0.1:7963",
            "[::1]",
            "[::1]:5242",
        ] {
            assert!(loopback_host(ok), "{ok}");
        }
        for bad in [
            "evil.example",
            "evil.example:5242",
            "127.0.0.1.evil",
            "localhost:x",
            "[::2]:1",
            "0.0.0.0",
        ] {
            assert!(!loopback_host(bad), "{bad}");
        }
    }
}
