//! One connection to the page's server: a request for one of the page's own
//! files, answered and closed, or the page's socket.
//!
//! Only `GET` is answered, and only the page's files and `/ws`; the files
//! are built into Hydra. Nothing here needs the pairing: the files hold no
//! secret, and the socket asks for it first ([`crate::client`]).

use std::time::Duration;

use crate::Server;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::watch;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};

/// The most a message from the page may be, and a frame of one: above the
/// page's biggest ask (a merge of a megabyte), and far below the library's
/// own default, which would let anyone on the network hold 64 MB of Hydra's
/// memory per connection before the pairing is checked.
const MESSAGE_MOST: usize = 2 * 1024 * 1024;

/// The longest request head read.
const HEAD_MAX: usize = 8 * 1024;
/// How long a request has to arrive.
const HEAD_FOR: Duration = Duration::from_secs(10);

/// The page's own files: path, type, contents.
const FILES: &[(&str, &str, &str)] = &[
    (
        "/",
        "text/html; charset=utf-8",
        include_str!("../assets/index.html"),
    ),
    (
        "/app.js",
        "text/javascript; charset=utf-8",
        include_str!("../assets/app.js"),
    ),
    (
        "/app.css",
        "text/css; charset=utf-8",
        include_str!("../assets/app.css"),
    ),
    (
        "/workspace.css",
        "text/css; charset=utf-8",
        include_str!("../assets/workspace.css"),
    ),
    (
        "/wheel.js",
        "text/javascript; charset=utf-8",
        include_str!("../assets/wheel.js"),
    ),
    (
        "/wheel-core.js",
        "text/javascript; charset=utf-8",
        include_str!("../assets/wheel-core.js"),
    ),
    (
        "/settings.js",
        "text/javascript; charset=utf-8",
        include_str!("../assets/settings.js"),
    ),
    (
        "/highlights.js",
        "text/javascript; charset=utf-8",
        include_str!("../assets/highlights.js"),
    ),
    (
        "/inventory.js",
        "text/javascript; charset=utf-8",
        include_str!("../assets/inventory.js"),
    ),
    (
        "/tasks.js",
        "text/javascript; charset=utf-8",
        include_str!("../assets/tasks.js"),
    ),
    (
        "/notes.js",
        "text/javascript; charset=utf-8",
        include_str!("../assets/notes.js"),
    ),
    (
        "/trainer.js",
        "text/javascript; charset=utf-8",
        include_str!("../assets/trainer.js"),
    ),
    (
        "/store.js",
        "text/javascript; charset=utf-8",
        include_str!("../assets/store.js"),
    ),
    (
        "/buttons.js",
        "text/javascript; charset=utf-8",
        include_str!("../assets/buttons.js"),
    ),
    (
        "/when.js",
        "text/javascript; charset=utf-8",
        include_str!("../assets/when.js"),
    ),
    (
        "/wheel-editor.js",
        "text/javascript; charset=utf-8",
        include_str!("../assets/wheel-editor.js"),
    ),
    (
        "/phone.js",
        "text/javascript; charset=utf-8",
        include_str!("../assets/phone.js"),
    ),
    (
        "/modules.js",
        "text/javascript; charset=utf-8",
        include_str!("../assets/modules.js"),
    ),
    (
        "/layout.js",
        "text/javascript; charset=utf-8",
        include_str!("../assets/layout.js"),
    ),
    (
        "/workspace.js",
        "text/javascript; charset=utf-8",
        include_str!("../assets/workspace.js"),
    ),
    (
        "/workspace-persistence.js",
        "text/javascript; charset=utf-8",
        include_str!("../assets/workspace-persistence.js"),
    ),
    (
        "/manifest.webmanifest",
        "application/manifest+json",
        include_str!("../assets/manifest.webmanifest"),
    ),
];

/// The page's pictures: path, type, bytes. Hydra's badge, round for a
/// tab and an installed page, square on its own ground for a phone's home
/// screen, which rounds its own corners.
const PICTURES: &[(&str, &str, &[u8])] = &[
    (
        "/icon.png",
        "image/png",
        include_bytes!("../assets/icon.png"),
    ),
    (
        "/touch.png",
        "image/png",
        include_bytes!("../assets/touch.png"),
    ),
];

/// A request's head, as far as it is read.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Request {
    /// `GET`.
    pub method: String,
    /// The path, without its query.
    pub path: String,
    /// The socket's key, when it asks to become one.
    pub socket_key: Option<String>,
}

/// `head`, a request's head, read; `None` when it is not one.
#[must_use]
pub fn request(head: &str) -> Option<Request> {
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let method = first.next()?.to_owned();
    let target = first.next()?;
    let path = target.split(['?', '#']).next().unwrap_or("/").to_owned();
    let mut upgrade = false;
    let mut key = None;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match name.trim().to_ascii_lowercase().as_str() {
            "upgrade" => upgrade = value.eq_ignore_ascii_case("websocket"),
            "sec-websocket-key" => key = Some(value.to_owned()),
            _ => {}
        }
    }
    Some(Request {
        method,
        path,
        socket_key: key.filter(|_| upgrade),
    })
}

/// Answer the connection `stream`: a file, or the page's socket.
pub async fn answer(
    mut stream: TcpStream,
    server: Server,
    wanted: (watch::Receiver<Option<u16>>, u16),
) {
    let Ok(Some(head)) = tokio::time::timeout(HEAD_FOR, read_head(&mut stream)).await else {
        return;
    };
    let Some(request) = request(&head) else {
        return;
    };
    if request.method != "GET" {
        let _ = respond(
            &mut stream,
            "405 Method Not Allowed",
            "text/plain",
            b"GET only.",
        )
        .await;
        return;
    }
    if request.path == "/ws" {
        let Some(key) = request.socket_key else {
            let _ = respond(
                &mut stream,
                "400 Bad Request",
                "text/plain",
                b"A socket only.",
            )
            .await;
            return;
        };
        let accepted = format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
            derive_accept_key(key.as_bytes())
        );
        if stream.write_all(accepted.as_bytes()).await.is_err() {
            return;
        }
        // On the device Hydra runs on: it may log a character in.
        let here = stream.peer_addr().is_ok_and(|peer| peer.ip().is_loopback());
        let config = WebSocketConfig::default()
            .max_message_size(Some(MESSAGE_MOST))
            .max_frame_size(Some(MESSAGE_MOST));
        let socket = WebSocketStream::from_raw_socket(stream, Role::Server, Some(config)).await;
        crate::client::run(socket, server, wanted, here).await;
        return;
    }
    let path = if request.path == "/index.html" {
        "/"
    } else {
        request.path.as_str()
    };
    let found = FILES
        .iter()
        .map(|(at, kind, body)| (*at, *kind, body.as_bytes()))
        .chain(PICTURES.iter().copied())
        .find(|(at, _, _)| *at == path);
    match found {
        Some((_, kind, body)) => {
            let _ = respond(&mut stream, "200 OK", kind, body).await;
        }
        None => {
            let _ = respond(&mut stream, "404 Not Found", "text/plain", b"Not here.").await;
        }
    }
}

/// The request's head, up to its blank line; `None` when it never ends.
async fn read_head(stream: &mut TcpStream) -> Option<String> {
    let mut head = Vec::new();
    let mut chunk = [0_u8; 1024];
    loop {
        let read = stream.read(&mut chunk).await.ok()?;
        if read == 0 {
            return None;
        }
        head.extend_from_slice(&chunk[..read]);
        if let Some(end) = head.windows(4).position(|four| four == b"\r\n\r\n") {
            head.truncate(end);
            return String::from_utf8(head).ok();
        }
        if head.len() > HEAD_MAX {
            return None;
        }
    }
}

/// Write a whole answer, and close.
async fn respond(
    stream: &mut TcpStream,
    status: &str,
    kind: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-cache\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body).await?;
    stream.shutdown().await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The page's icons are Hydra's badge, served as PNGs.
    #[test]
    fn the_badge_is_served_as_pictures() {
        for path in ["/icon.png", "/touch.png"] {
            let found = PICTURES.iter().find(|(at, _, _)| *at == path);
            let Some((_, kind, body)) = found else {
                panic!("{path} is not served");
            };
            assert_eq!(*kind, "image/png");
            assert!(
                body.starts_with(&[0x89, b'P', b'N', b'G']),
                "{path} is a PNG"
            );
        }
    }

    /// Every module a served script imports is served: one missing leaves the
    /// page blank.
    #[test]
    fn every_imported_module_is_served() {
        let script = |at: &str| {
            std::path::Path::new(at)
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("js"))
        };
        for (path, _, body) in FILES.iter().filter(|(at, _, _)| script(at)) {
            for line in body.lines() {
                let Some(from) = line.split("from \"./").nth(1) else {
                    continue;
                };
                let module = from.split('"').next().unwrap_or_default();
                let wanted = format!("/{module}");
                assert!(
                    FILES.iter().any(|(at, _, _)| *at == wanted),
                    "{path} imports {wanted}, which is not served"
                );
            }
        }
    }

    #[test]
    fn a_file_and_a_socket_are_asked_for_so() {
        assert_eq!(
            request("GET /app.js?v=2 HTTP/1.1\r\nHost: x"),
            Some(Request {
                method: "GET".to_owned(),
                path: "/app.js".to_owned(),
                socket_key: None,
            })
        );
        let socket = request(
            "GET /ws HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==",
        )
        .expect("read");
        assert_eq!(
            socket.socket_key.as_deref(),
            Some("dGhlIHNhbXBsZSBub25jZQ==")
        );
        let no_upgrade = request("GET /ws HTTP/1.1\r\nSec-WebSocket-Key: abc").expect("read");
        assert_eq!(
            no_upgrade.socket_key, None,
            "a key without the upgrade is no socket"
        );
    }
}
