//! Single-use HTTP connections. Only the embedded shell is publicly readable on loopback.

use super::{Checkout, graph};
use crate::{CliError, runtime::standalone_index_work_control};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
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
    /// Bound IPv4 address and ephemeral port.
    host: String,
    /// Per-session bearer value, kept out of requests for static assets.
    authorization: String,
    /// Absolute monotonic shutdown deadline.
    expires: Instant,
}

/// A fixed pair of workers shares a listener. No per-tab accept queue or detached worker.
pub(super) fn serve(checkout: &Checkout) -> io::Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    listener.set_nonblocking(true)?;
    let host = listener.local_addr()?.to_string();
    let mut random = [0u8; 32];
    getrandom::fill(&mut random)
        .map_err(|_error| io::Error::other("Session randomness unavailable"))?;
    let secret = blake3::Hash::from_bytes(random).to_hex();
    let session = Session {
        host,
        authorization: format!("Bearer {secret}"),
        expires: Instant::now() + LIFETIME,
    };
    writeln!(io::stdout(), "http://{}/#{secret}", session.host)?;
    io::stdout().flush()?;
    thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| {
                while Instant::now() < session.expires {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            drop(handle(&mut stream, &session, checkout));
                        }
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(15));
                        }
                        Err(_) => break,
                    }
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
fn reply(stream: &mut TcpStream, status: &str, mime: &str, body: &str) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {mime}; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nCross-Origin-Resource-Policy: same-origin\r\nContent-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body.as_bytes())
}

/// Read a bounded HTTP/1.1 request and close the connection on any framing error.
fn handle(stream: &mut TcpStream, session: &Session, checkout: &Checkout) -> io::Result<()> {
    let deadline = (Instant::now() + TIMEOUT).min(session.expires);
    stream.set_nonblocking(false)?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    let mut data = [0u8; HEAD];
    let mut used = 0;
    let (offset, length) = loop {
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
            (Some("GET"), Some("/center.css")) => {
                return reply(stream, "200 OK", "text/css", include_str!("center.css"));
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
        break (offset, length);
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
    let Ok(request) = serde_json::from_slice(&body) else {
        return reply(stream, "400 Bad Request", "text/plain", "Invalid selector");
    };
    respond(stream, checkout, &request, deadline, session.expires)
}

/// Join the bounded reader before reusing this worker, including on disconnect.
fn while_connected<T: Send>(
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
        graph::read(checkout, request, control)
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
    use super::{Duration, Instant, Ipv4Addr, TcpListener, TcpStream, io, thread, while_connected};
    use rusqlite::Connection;
    use std::error::Error;
    use std::io::Read;

    #[test]
    fn expired_session_refuses_previously_valid_request() -> Result<(), Box<dyn Error>> {
        let mut session = super::Session {
            host: "127.0.0.1:8080".into(),
            authorization: "Bearer test-only".into(),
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
