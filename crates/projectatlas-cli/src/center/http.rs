//! Single-use HTTP connections. Only the embedded shell is publicly readable on loopback.

use super::{Checkout, graph, live};
use crate::{CliError, runtime::standalone_index_work_control};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

/// Maximum lifetime even if a browser remains connected.
const LIFETIME: Duration = Duration::from_secs(3600);
/// Includes reading the request, opening the index and rendering the response.
const TIMEOUT: Duration = Duration::from_secs(2);
/// Header limit independent of the continuation size.
const HEAD: usize = 8192;
/// A service continuation can occupy much of a full response.
const BODY: usize = 256 * 1024;

/// Origin and credentials belong to this listener only.
struct Session {
    /// Fallback for an unconfigured user on the control workspace.
    initial_theme: &'static str,
    /// Per-parent issue reads shared across this listener's worktrees and tabs.
    subscriptions: Mutex<super::tracker::Subscriptions>,
    /// Bound IPv4 address and ephemeral port.
    host: String,
    /// Per-session bearer value, kept out of requests for static assets.
    authorization: String,
    /// Optional parent authority from an inherited pipe. Never sent to a browser.
    parent: Option<String>,
    /// Separate operator permission required for architect direction.
    steering: String,
    /// Independent, session-local key for opaque public handoff identities.
    handoff_key: [u8; 32],
    /// Absolute monotonic shutdown deadline.
    expires: Instant,
}

/// Serialize only the readiness wait and nonblocking accept. Workers release
/// the lock before reading any client data. Always try accept before waiting
/// so a burst is drained even on edge-triggered platforms.
struct Listener {
    /// Registered loopback socket.
    socket: mio::net::TcpListener,
    /// Shared readiness wait, never a request queue.
    poll: mio::Poll,
    /// One registered source.
    events: mio::Events,
}

impl Listener {
    /// Bind one system-assigned port and subscribe before printing the URL.
    fn bind() -> io::Result<Self> {
        let mut socket = mio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0).into())?;
        let poll = mio::Poll::new()?;
        poll.registry()
            .register(&mut socket, mio::Token(0), mio::Interest::READABLE)?;
        Ok(Self {
            socket,
            poll,
            events: mio::Events::with_capacity(1),
        })
    }

    /// Do not admit queued clients after the absolute session deadline.
    fn accept(&mut self, expires: Instant) -> io::Result<Option<TcpStream>> {
        while Instant::now() < expires {
            match self.socket.accept() {
                Ok((stream, _)) => return Ok(Some(stream.into())),
                Err(e)
                    if e.kind() == io::ErrorKind::Interrupted
                        || e.kind() == io::ErrorKind::ConnectionAborted =>
                {
                    continue;
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(error) => return Err(error),
            }
            let remaining = expires.saturating_duration_since(Instant::now());
            if let Err(error) = self.poll.poll(&mut self.events, Some(remaining))
                && error.kind() != io::ErrorKind::Interrupted
            {
                return Err(error);
            }
        }
        Ok(None)
    }
}

/// A fixed pair of workers shares a listener. No per-tab accept queue or detached worker.
pub(super) fn serve(
    checkouts: &[Checkout],
    graph_only: bool,
    host_stdin: bool,
    initial_theme: &'static str,
) -> io::Result<()> {
    let listener = Listener::bind()?;
    let host = listener.socket.local_addr()?.to_string();
    let listener = Mutex::new(listener);
    let mut random = [0u8; 32];
    getrandom::fill(&mut random)
        .map_err(|_error| io::Error::other("Session randomness unavailable"))?;
    let secret = blake3::Hash::from_bytes(random).to_hex();
    getrandom::fill(&mut random)
        .map_err(|_error| io::Error::other("Session randomness unavailable"))?;
    let mut handoff_key = [0; 32];
    getrandom::fill(&mut handoff_key)
        .map_err(|_error| io::Error::other("Session randomness unavailable"))?;
    let session = Session {
        initial_theme,
        subscriptions: Mutex::default(),
        handoff_key,
        steering: blake3::Hash::from_bytes(random).to_hex().to_string(),
        host,
        parent: if host_stdin {
            let mut key = [0u8; 32];
            io::stdin().read_exact(&mut key)?;
            Some(format!("Bearer {}", blake3::Hash::from_bytes(key).to_hex()))
        } else {
            None
        },
        authorization: format!("Bearer {secret}"),
        expires: Instant::now() + LIFETIME,
    };
    writeln!(io::stdout(), "http://{}/#{secret}", session.host)?;
    io::stdout().flush()?;
    thread::scope(|scope| {
        if !graph_only {
            let available = thread::available_parallelism().map_or(1, usize::from);
            let (size, workers) = live::observer_budget(available, checkouts.len());
            let cadence = Instant::now();
            for group in checkouts.chunks(size) {
                let expires = session.expires;
                let admission = std::sync::Arc::new(std::sync::Mutex::new(()));
                for checkout in group {
                    let admission = std::sync::Arc::clone(&admission);
                    scope.spawn(move || {
                        live::observe(checkout, cadence, expires, workers, &admission);
                    });
                }
            }
        }
        // Long polls never occupy the two request workers. Each rendezvous
        // channel admits one socket to an idle waiter and queues nothing.
        let mut waiters = Vec::new();
        if !graph_only {
            for _ in 0..2 {
                let (tx, rx) = std::sync::mpsc::sync_channel::<live::Heartbeat>(0);
                waiters.push(tx);
                let expires = session.expires;
                scope.spawn(move || {
                    while let Ok(heartbeat) = rx.recv() {
                        drop(heartbeat.respond(checkouts, expires));
                    }
                });
            }
        }
        for _ in 0..2 {
            let waiters = waiters.clone();
            let listener = &listener;
            let session = &session;
            scope.spawn(move || {
                loop {
                    let stream = listener
                        .lock()
                        .ok()
                        .and_then(|mut incoming| incoming.accept(session.expires).ok().flatten());
                    let Some(mut stream) = stream else { break };
                    drop(handle(
                        &mut stream,
                        session,
                        checkouts,
                        graph_only,
                        &waiters,
                    ));
                }
            });
        }
    });
    Ok(())
}

/// Resolve one unambiguous header.
fn header<'a>(request: &httparse::Request<'_, 'a>, name: &str) -> Option<&'a [u8]> {
    let mut matches = request
        .headers
        .iter()
        .filter(|h| h.name.eq_ignore_ascii_case(name));
    let value = matches.next()?.value;
    matches.next().is_none().then_some(value)
}

/// Only exact same-origin requests can use the credential from the URL fragment.
fn authorized(request: &httparse::Request<'_, '_>, session: &Session) -> bool {
    Instant::now() < session.expires
        && header(request, "Origin") == Some(format!("http://{}", session.host).as_bytes())
        && header(request, "Authorization") == Some(session.authorization.as_bytes())
        && header(request, "Content-Type") == Some(b"application/json")
}

/// Send a single non-cacheable response without any repository-supplied headers.
pub(super) fn reply(
    stream: &mut TcpStream,
    status: &str,
    mime: &str,
    body: &str,
) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {mime}; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nCross-Origin-Resource-Policy: same-origin\r\nContent-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; img-src data:; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body.as_bytes())
}

/// Read a bounded HTTP/1.1 request and close the connection on any framing error.
fn handle(
    stream: &mut TcpStream,
    session: &Session,
    checkouts: &[Checkout],
    graph_only: bool,
    waiters: &[std::sync::mpsc::SyncSender<live::Heartbeat>],
) -> io::Result<()> {
    let deadline = (Instant::now() + TIMEOUT).min(session.expires);
    stream.set_nonblocking(false)?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    let mut data = [0u8; HEAD];
    let mut used = 0;
    let (offset, length, actor) = loop {
        if used == HEAD || Instant::now() >= deadline {
            return Ok(());
        }
        stream.set_read_timeout(Some(deadline.saturating_duration_since(Instant::now())))?;
        let n = stream.read(&mut data[used..])?;
        if n == 0 {
            return Ok(());
        }
        used += n;
        let mut headers = [httparse::EMPTY_HEADER; 48];
        let mut request = httparse::Request::new(&mut headers);
        let offset = match request.parse(&data[..used]) {
            Ok(httparse::Status::Partial) => continue,
            Ok(httparse::Status::Complete(n)) => n,
            Err(_) => return Ok(()),
        };
        if request.version != Some(1)
            || header(&request, "Host") != Some(session.host.as_bytes())
            || request
                .headers
                .iter()
                .any(|h| h.name.eq_ignore_ascii_case("Transfer-Encoding"))
        {
            return reply(stream, "403 Forbidden", "text/plain", "Invalid session");
        }
        let mut actor = None;
        match (request.method, request.path) {
            (Some("GET"), Some("/")) => {
                return reply(stream, "200 OK", "text/html", include_str!("index.html"));
            }
            (Some("GET"), Some("/center.js")) => {
                return reply(
                    stream,
                    "200 OK",
                    "text/javascript",
                    include_str!("center.js"),
                );
            }
            (Some("GET"), Some("/network.js")) => {
                return reply(
                    stream,
                    "200 OK",
                    "text/javascript",
                    include_str!("network.js"),
                );
            }
            (Some("GET"), Some("/appearance.js")) => {
                return reply(
                    stream,
                    "200 OK",
                    "text/javascript",
                    include_str!("appearance.js"),
                );
            }
            (Some("GET"), Some("/agents.js")) => {
                return reply(
                    stream,
                    "200 OK",
                    "text/javascript",
                    include_str!("agents.js"),
                );
            }
            (Some("GET"), Some("/monitor.js")) => {
                return reply(
                    stream,
                    "200 OK",
                    "text/javascript",
                    include_str!("monitor.js"),
                );
            }
            (Some("GET"), Some("/workspace.js")) => {
                return reply(
                    stream,
                    "200 OK",
                    "text/javascript",
                    include_str!("workspace.js"),
                );
            }
            (Some("GET"), Some("/workspace.css")) => {
                return reply(stream, "200 OK", "text/css", include_str!("workspace.css"));
            }
            (Some("GET"), Some("/center.css")) => {
                return reply(stream, "200 OK", "text/css", include_str!("center.css"));
            }
            (Some("POST"), Some("/host"))
                if session.parent.is_some()
                    && !request.headers.iter().any(|h| {
                        h.name.eq_ignore_ascii_case("Origin")
                            || h.name.eq_ignore_ascii_case("Sec-Fetch-Site")
                    })
                    && header(&request, "Content-Type") == Some(b"application/json") =>
            {
                let Some(value) = header(&request, "Authorization")
                    .and_then(|v| std::str::from_utf8(v).ok())
                    .filter(|v| v.len() == 71)
                else {
                    return Ok(());
                };
                actor = Some(value.to_string());
            }
            (Some("POST"), Some("/api")) if authorized(&request, session) => {}
            _ => return reply(stream, "403 Forbidden", "text/plain", "Invalid session"),
        }
        let length = header(&request, "Content-Length")
            .and_then(|b| std::str::from_utf8(b).ok())
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or_default();
        if !(1..=BODY).contains(&length) || used - offset > length {
            return reply(stream, "400 Bad Request", "text/plain", "Invalid length");
        }
        break (offset, length, actor);
    };
    let mut body = vec![0u8; length];
    let mut read = used - offset;
    body[..read].copy_from_slice(&data[offset..used]);
    while read < length {
        stream.set_read_timeout(Some(deadline.saturating_duration_since(Instant::now())))?;
        let n = stream.read(&mut body[read..])?;
        if n == 0 {
            return Ok(());
        }
        read += n;
    }
    let Ok(mut input) = serde_json::from_slice::<serde_json::Value>(&body) else {
        return reply(stream, "400 Bad Request", "text/plain", "Invalid request");
    };
    let Some(fields) = input.as_object_mut() else {
        return Ok(());
    };
    if actor.is_none() && fields.get("op").is_some_and(|op| op == "appearance") {
        return match super::appearance::preferences(fields.remove("save"), session.initial_theme) {
            Ok(data) => reply(stream, "200 OK", "application/json", &data),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                reply(stream, "409 Conflict", "text/plain", "Appearance changed")
            }
            Err(_) => reply(
                stream,
                "400 Bad Request",
                "text/plain",
                "Appearance unavailable",
            ),
        };
    }
    let slot = fields.get("slot").map_or(Some(0), |n| {
        n.as_u64().and_then(|n| usize::try_from(n).ok())
    });
    let Some(checkout) = slot.and_then(|n| checkouts.get(n)) else {
        return Ok(());
    };
    if !graph_only && fields.get("op").is_some_and(|op| op == "tasks") {
        let parent = actor.is_some();
        let delivery = parent
            && fields
                .get("action")
                .is_some_and(|action| action == "deliver");
        if (parent && actor != session.parent) || (!delivery && body.len() > 8192) {
            return reply(
                stream,
                "403 Forbidden",
                "text/plain",
                "Invalid tracker access",
            );
        }
        fields.remove("slot");
        fields.remove("op");
        return super::tracker::respond(
            stream,
            checkout,
            input,
            &session.subscriptions,
            parent,
            session.parent.is_some(),
            deadline,
        );
    }
    if !graph_only
        && fields.get("op").is_some_and(|op| op == "apply")
        && let Some(parent) = session.parent.as_deref()
    {
        use super::host::apply::{self, Actor};
        let role = match actor.as_deref() {
            Some(key) if key == parent => Actor::Verifier,
            Some(key) => Actor::Recipient(key),
            None if fields
                .remove("key")
                .is_some_and(|key| key == session.steering) =>
            {
                Actor::Operator
            }
            None => {
                return reply(
                    stream,
                    "403 Forbidden",
                    "text/plain",
                    "Steering permission required",
                );
            }
        };
        fields.remove("slot");
        fields.remove("op");
        return apply::respond(stream, checkout, input, role, deadline);
    }
    if let Some(bearer) = actor {
        fields.remove("slot");
        if session.parent.as_ref() == Some(&bearer)
            && fields.get("op").is_some_and(|op| op == "steering")
        {
            return reply(
                stream,
                "200 OK",
                "application/json",
                &serde_json::json!({"key":session.steering}).to_string(),
            );
        }
        return super::host::respond(
            stream,
            checkout,
            &input,
            &bearer,
            session.parent.as_ref() == Some(&bearer),
            deadline,
        );
    }
    if !graph_only && session.parent.is_some() && fields.get("op").is_some_and(|op| op == "reviews")
    {
        fields.remove("slot");
        return super::host::reviews::respond(stream, checkout, &input, None, deadline);
    }
    if fields.get("op").is_some_and(|op| op == "direction") && session.parent.is_some() {
        let authorized = fields
            .remove("key")
            .is_some_and(|key| key == session.steering);
        fields.remove("slot");
        fields.remove("op");
        if !authorized {
            return reply(
                stream,
                "403 Forbidden",
                "text/plain",
                "Steering permission required",
            );
        }
        return super::host::steer(stream, checkout, input, deadline);
    }
    if !graph_only && fields.get("op").and_then(serde_json::Value::as_str) == Some("workspacePage")
    {
        return live::page(stream, checkout, &input, deadline);
    }
    if fields.get("op").and_then(serde_json::Value::as_str) == Some("workspace") {
        let mut heartbeat = live::Heartbeat::new(stream.try_clone()?, input, deadline);
        if heartbeat.can_wait() {
            for waiter in waiters {
                heartbeat = match waiter.try_send(heartbeat) {
                    Ok(()) => return Ok(()),
                    Err(
                        std::sync::mpsc::TrySendError::Full(returned)
                        | std::sync::mpsc::TrySendError::Disconnected(returned),
                    ) => returned,
                };
            }
        }
        return heartbeat.reply(checkouts, graph_only, session.expires, 0);
    }
    if !graph_only
        && matches!(
            fields.get("op").and_then(serde_json::Value::as_str),
            Some(
                "tokens"
                    | "handoff"
                    | "review"
                    | "reviewPage"
                    | "reviewOutline"
                    | "reviewHistory"
                    | "monitor"
            )
        )
    {
        return live::detail(
            stream,
            checkout,
            &input,
            deadline,
            session.expires,
            &session.handoff_key,
            session.parent.is_some(),
        );
    }
    fields.remove("slot");
    let Ok(request) = serde_json::from_value(input) else {
        return reply(stream, "400 Bad Request", "text/plain", "Invalid selector");
    };
    if graph_only && matches!(request, graph::Request::Usage { .. }) {
        return reply(stream, "403 Forbidden", "text/plain", "Monitor unavailable");
    }
    respond(stream, checkout, &request, deadline, session.expires)
}

/// Join the bounded reader before reusing this worker, including on disconnect.
pub(super) fn while_connected<T: Send>(
    stream: &mut TcpStream,
    deadline: Instant,
    expires: Instant,
    read: impl FnOnce(&crate::IndexWorkControl) -> T + Send,
) -> io::Result<Option<T>> {
    let control = standalone_index_work_control()
        .with_timeout_ceiling(deadline.saturating_duration_since(Instant::now()))
        .with_worker_ceiling(2);
    stream.set_read_timeout(Some(Duration::from_millis(20)))?;
    thread::scope(|scope| -> io::Result<_> {
        let worker = scope.spawn(|| read(&control));
        while !worker.is_finished() {
            if Instant::now() + Duration::from_millis(25) >= deadline {
                control.cancel();
                // Report the deadline before the scoped join. A blocking filesystem
                // read can finish after cancellation, but its result is never sent.
                if Instant::now() < expires {
                    reply(
                        stream,
                        "408 Request Timeout",
                        "text/plain",
                        "Read deadline reached",
                    )?;
                }
                return Ok(None);
            }
            match stream.peek(&mut [0u8; 1]) {
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) => {}
                _ => {
                    control.cancel();
                    return Ok(None);
                }
            }
        }
        worker
            .join()
            .map(Some)
            .map_err(|_error| io::Error::other("Read failed"))
    })
}

/// Stop service traversal when a browser aborts a superseded request.
fn respond(
    stream: &mut TcpStream,
    checkout: &Checkout,
    request: &graph::Request,
    deadline: Instant,
    expires: Instant,
) -> io::Result<()> {
    let result = while_connected(stream, deadline, expires, |control| {
        checkout.verify_route()?;
        let graph = graph::read(checkout, request, control)?;
        checkout.verify_route()?;
        Ok(graph)
    })?;
    let Some(result) = result else {
        return Ok(());
    };
    if Instant::now() >= expires {
        return Ok(());
    }
    if Instant::now() >= deadline {
        return reply(
            stream,
            "408 Request Timeout",
            "text/plain",
            "Read deadline reached",
        );
    }
    match result {
        Ok(output) => reply(stream, "200 OK", "application/json", &output),
        Err(CliError::RefreshRequired(_)) => reply(
            stream,
            "409 Conflict",
            "text/plain",
            "Saved files changed. Run atlas watch --once and refresh.",
        ),
        Err(CliError::InvalidInput(reason)) if reason == "wrong_checkout" => reply(
            stream,
            "409 Conflict",
            "text/plain",
            "Checkout identity changed. Reopen the Center.",
        ),
        Err(CliError::InvalidInput(reason)) if reason == "stale_snapshot" => reply(
            stream,
            "409 Conflict",
            "text/plain",
            "Snapshot changed. Select the file again.",
        ),
        Err(_) => reply(
            stream,
            "422 Unprocessable Content",
            "text/plain",
            "Evidence unavailable. Narrow the selection or verify the index.",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::{Duration, Instant, Ipv4Addr, TcpStream, io, thread, while_connected};
    use rusqlite::Connection;
    use std::error::Error;
    use std::io::Read;
    use std::net::TcpListener;

    #[test]
    fn idle_listener_expires_and_drains_a_burst() -> Result<(), Box<dyn Error>> {
        let mut listener = super::Listener::bind()?;
        let addr = listener.socket.local_addr()?;
        let start = Instant::now();
        let deadline = start + Duration::from_millis(40);
        if listener.accept(deadline)?.is_some() || Instant::now() < deadline {
            return Err(io::Error::other("idle accept returned early").into());
        }
        let one = TcpStream::connect(addr)?;
        let two = TcpStream::connect(addr)?;
        if listener.accept(deadline)?.is_some() {
            return Err(io::Error::other("expired session accepted queued connection").into());
        }
        let expires = Instant::now() + Duration::from_secs(2);
        for client in [one, two] {
            let accepted = listener
                .accept(expires)?
                .ok_or_else(|| io::Error::other("missed queued client"))?;
            if accepted.peer_addr()? != client.local_addr()? {
                return Err(io::Error::other("unexpected connection order").into());
            }
        }
        Ok(())
    }

    #[test]
    fn expired_session_refuses_previously_valid_request() -> Result<(), Box<dyn Error>> {
        let mut session = super::Session {
            initial_theme: super::super::appearance::initial_theme(None),
            subscriptions: std::sync::Mutex::default(),
            handoff_key: [0; 32],
            host: "127.0.0.1:8080".into(),
            authorization: "Bearer test-only".into(),
            parent: None,
            steering: String::new(),
            expires: Instant::now() + Duration::from_secs(30),
        };
        let mut headers = [httparse::EMPTY_HEADER; 8];
        let mut request = httparse::Request::new(&mut headers);
        request.parse(b"POST /api HTTP/1.1\r\nHost: 127.0.0.1:8080\r\nOrigin: http://127.0.0.1:8080\r\nContent-Type: application/json\r\nAuthorization: Bearer test-only\r\n\r\n")?;
        if !super::authorized(&request, &session) {
            return Err(io::Error::other("active session refused").into());
        }
        session.expires = Instant::now();
        if super::authorized(&request, &session) {
            return Err(io::Error::other("expired session accepted").into());
        }
        Ok(())
    }

    #[test]
    fn cancelled_read_releases_snapshot_before_worker_reuse() -> Result<(), Box<dyn Error>> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("navigation.db");
        let writer = Connection::open(&path)?;
        writer.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE items (id INTEGER);")?;
        writer.busy_timeout(Duration::from_millis(100))?;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        for disconnect in [true, false] {
            let client = TcpStream::connect(listener.local_addr()?)?;
            let (mut stream, _) = listener.accept()?;
            client.set_read_timeout(Some(Duration::from_secs(3)))?;
            let mut client = Some(client);
            let expires = Instant::now() + Duration::from_secs(5);
            let deadline = Instant::now() + Duration::from_millis(300);
            let (ready, admitted) = std::sync::mpsc::sync_channel(1);
            let (release, stalled) = std::sync::mpsc::sync_channel(1);
            let result = thread::scope(|scope| -> Result<_, Box<dyn Error>> {
                let path = &path;
                let reader = scope.spawn(move || {
                    while_connected(
                        &mut stream,
                        deadline,
                        expires,
                        move |control| -> Result<(), String> {
                            let db = Connection::open(path.as_path()).map_err(|e| e.to_string())?;
                            db.execute_batch("BEGIN; SELECT * FROM items;")
                                .map_err(|e| e.to_string())?;
                            ready.send(()).map_err(|e| e.to_string())?;
                            stalled
                                .recv_timeout(Duration::from_secs(2))
                                .map_err(|e| e.to_string())?;
                            while !control.cancellation().is_cancelled() && Instant::now() < expires
                            {
                                thread::sleep(Duration::from_millis(1));
                            }
                            Ok(())
                        },
                    )
                });
                admitted.recv_timeout(Duration::from_secs(2))?;
                writer.execute("INSERT INTO items VALUES (1)", [])?;
                if disconnect {
                    drop(client.take());
                }
                release.send(())?;
                Ok(reader
                    .join()
                    .map_err(|_panic| io::Error::other("reader panicked"))??)
            })?;
            if result.is_some() {
                return Err(io::Error::other("cancelled read returned data").into());
            }
            if let Some(mut waiting) = client {
                let mut status = [0; 12];
                waiting.read_exact(&mut status)?;
                if &status != b"HTTP/1.1 408" {
                    return Err(io::Error::other("missing timeout response").into());
                }
            }
            let busy: i64 =
                writer.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))?;
            if busy != 0 {
                return Err(io::Error::other("cancelled reader retained WAL").into());
            }
            let _next_client = TcpStream::connect(listener.local_addr()?)?;
            let (mut next, _) = listener.accept()?;
            if while_connected(&mut next, expires, expires, |_| true)? != Some(true) {
                return Err(io::Error::other("subsequent read was blocked").into());
            }
        }
        Ok(())
    }
}
