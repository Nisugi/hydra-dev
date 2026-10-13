//! The game socket: the second connection, and the handshake that makes it
//! usable.
//!
//! **This is not the eaccess socket.** [`super::handshake`] finishes with a
//! host, a port and a one-shot key over TLS; this opens a *plain* TCP
//! connection to that host and hands the key over in the clear. It is a module
//! of its own because nothing below speaks the tab-delimited `EAccess`
//! protocol at all.

use super::wire::{CLIENT_BANNER, EaccessError, LaunchPayload, err};
use crate::bytes::ByteSource;
use crate::gemstone::endpoint::other_spelling;
use crate::gemstone::shim;
use crate::live::LiveSource;

/// Open the game socket and send the three-part handshake.
///
/// This is the second connection: **plain TCP, not TLS**, to the host and port
/// the [`LaunchPayload`] names. The eaccess socket is already closed by the
/// time this is called.
///
/// The handshake is key, then banner, then two `<c>` ready signals once the
/// game is ready for them:
///
/// 1. `{key}\n` -- the one-shot key from `L`.
/// 2. [`CLIENT_BANNER`] -- which selects the **extended feed**. See that
///    constant: it is not cosmetic.
/// 3. Wait for the game's `<settingsInfo>`, which says it is ready.
/// 4. Two `<c>` signals, ~300ms apart.
///
/// What the game sent while the handshake waited is not lost: the
/// [`GameSource`] returned reads it first, as if it had just arrived.
///
/// # The `<c>` signals, and why they are sent
///
/// The game server expects two `<c>` signals with a delay between them. An
/// A/B run against the live server settled whether they matter:
///
/// | run | result |
/// |---|---|
/// | with the signals | **2,347 bytes** -- full login burst: room, exits, inventory, `exposeContainer` |
/// | without | **163 bytes** -- stops at `<settingsInfo>` |
///
/// So they are **not required to log in, and required to be usable.** Both
/// runs "connect"; only one produces a session worth having. Connected is not
/// working, which is why the pass criterion is game text, not a TCP accept.
///
/// # Waiting for `<settingsInfo>` before sending them
///
/// Sent on a timer from the banner, the signals can arrive before the game
/// is listening for them, and are lost: the game stops at `<settingsInfo>`
/// as if they were never sent, and waits for the player's first command.
/// Recorded: a team of four logged in within one second, and three stopped
/// there; on another day, two of three. Every team whose logins were a
/// second or more apart got through. The game takes longer to validate
/// logins that arrive together, and `<settingsInfo>` is its word that it is
/// ready. Should it never come, the signals go after 30 seconds
/// (`READY_WAIT`), as they did before.
///
/// # The endpoint fallback
///
/// The connect is tried twice when the endpoint has a known second spelling:
/// `connect_with_fallback` below has the detail, and `gemstone::endpoint`
/// records why the table is a fallback rather than a pre-emptive rewrite.
///
/// # Errors
///
/// [`EaccessError`] with stage `game_connect` or `game_handshake`.
pub async fn connect_game(payload: &LaunchPayload) -> Result<GameSource, EaccessError> {
    let mut sock = connect_with_fallback(&payload.gamehost, payload.gameport)
        .await
        .map_err(|e| err("game_connect", e))?;

    // One write per message throughout -- `ByteSource::write_all`'s contract.
    let mut key_line = Vec::with_capacity(payload.key.len() + 1);
    key_line.extend_from_slice(payload.key.as_bytes());
    key_line.push(b'\n');
    sock.write_all(&key_line)
        .await
        .map_err(|e| err("game_handshake", e))?;

    let mut banner = Vec::with_capacity(CLIENT_BANNER.len() + 1);
    banner.extend_from_slice(CLIENT_BANNER.as_bytes());
    banner.push(b'\n');
    sock.write_all(&banner)
        .await
        .map_err(|e| err("game_handshake", e))?;

    let early = until_ready(&mut sock)
        .await
        .map_err(|e| err("game_handshake", e))?;

    for _ in 0..2 {
        sock.write_all(b"<c>\n")
            .await
            .map_err(|e| err("game_handshake", e))?;
        tokio::time::sleep(READY_SIGNAL_GAP).await;
    }

    Ok(GameSource { early, sock })
}

/// What the game says when it is ready for the client's `<c>` signals.
const READY: &[u8] = b"<settingsInfo";

/// The longest the handshake waits to hear [`READY`] before sending the
/// signals anyway: well past a slow validation, and only ever waited out by
/// a game that never says it.
const READY_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// Read `sock` until the game says it is ready ([`READY`]), it closes, or
/// [`READY_WAIT`] passes: what it sent meanwhile.
///
/// # Errors
///
/// A read that failed.
async fn until_ready(sock: &mut LiveSource) -> std::io::Result<Vec<u8>> {
    let deadline = tokio::time::Instant::now() + READY_WAIT;
    let mut early = Vec::new();
    let mut buf = [0u8; 4096];
    while !early.windows(READY.len()).any(|window| window == READY) {
        match tokio::time::timeout_at(deadline, sock.read(&mut buf)).await {
            // Waited long enough, or closed: the session finds the rest out.
            Err(_) | Ok(Ok(0)) => break,
            Ok(Ok(read)) => early.extend_from_slice(&buf[..read]),
            Ok(Err(e)) => return Err(e),
        }
    }
    Ok(early)
}

/// The game socket as the handshake leaves it: what the game sent while
/// the handshake waited for it to be ready is read first, as if it had just
/// arrived, then the socket.
pub struct GameSource {
    /// What the game sent before it said it was ready, not yet read.
    early: Vec<u8>,
    /// The socket.
    sock: LiveSource,
}

impl std::fmt::Debug for GameSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GameSource")
            .field("early", &self.early.len())
            .finish_non_exhaustive()
    }
}

impl ByteSource for GameSource {
    async fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.early.is_empty() {
            return self.sock.read(buf).await;
        }
        let read = self.early.len().min(buf.len());
        buf[..read].copy_from_slice(&self.early[..read]);
        self.early.drain(..read);
        Ok(read)
    }

    async fn write_all(&mut self, message: &[u8]) -> std::io::Result<()> {
        self.sock.write_all(message).await
    }

    async fn shutdown(&mut self) -> std::io::Result<()> {
        self.sock.shutdown().await
    }
}

/// The gap between the two `<c>` ready signals.
///
/// 300ms. Whether the *gap* matters, as against the two signals existing at
/// all, is **UNVERIFIED** -- the live A/B varied their presence, not their
/// spacing. It is `tokio::time::sleep`, so it is virtual under
/// `tokio::time::pause()` and costs a test nothing.
const READY_SIGNAL_GAP: std::time::Duration = std::time::Duration::from_millis(300);

/// Connect to the game, retrying once against the endpoint's other spelling.
///
/// A connect failure is caught, the inverse host/port mapping applied, and
/// the connect tried once more before giving up.
///
/// # Why the retry is scoped to the connect and no further
///
/// A connect failure is the only failure the other spelling could fix. Once
/// bytes have been exchanged, a failure means something about *this* session --
/// a rejected key, a closed socket mid-handshake -- and retrying against a
/// different host would send the one-shot key to a second server. The key is
/// single-use, so a handshake retry would burn it.
///
/// # Which error is reported when both fail
///
/// **The first one.** `L` named the first host, so its failure is the answer to
/// "why could I not reach the server the login told me to use". The fallback's
/// failure is a footnote: it is expected to fail whenever the table is simply
/// not relevant to this endpoint.
///
/// # Then the WebSocket shim
///
/// When neither spelling connects, the same stream is tried through play.net's
/// WebSocket shim on 443 (`crate::gemstone::shim`). That is for the network
/// that blocks the game port and leaves 443 open -- a school, a hotel, a
/// carrier -- and the fallback is automatic rather than a flag.
///
/// **Every connect failure triggers it**, not a chosen list of error kinds.
/// A list would spare a delay on an error the shim would hit identically; but
/// nothing has been exchanged at this point and the key is unspent, so the
/// cost of trying is one bounded connect, and an allowlist of error KINDS is
/// fragile: a DNS failure's kind differs by platform. A shim failure after a
/// direct one reports both.
async fn connect_with_fallback(host: &str, port: u16) -> std::io::Result<LiveSource> {
    let first = match LiveSource::connect(host, port).await {
        Ok(sock) => return Ok(sock),
        Err(e) => e,
    };

    // No counterpart is the common case -- an endpoint the table does not know
    // -- and it is not an error. There is simply nothing else to try on TCP.
    if let Some((alt_host, alt_port)) = other_spelling(host, port)
        && let Ok(sock) = LiveSource::connect(alt_host, alt_port).await
    {
        return Ok(sock);
    }

    match LiveSource::connect_shim(host, port).await {
        Ok(sock) => {
            // Said once, where the operator will see it: a session on the
            // fallback behaves the same, and nothing else would tell them the
            // game port is blocked where they are.
            eprintln!(
                "[game] {host}:{port} unreachable ({first}); connected through \
                 the WebSocket shim at wss://{}/shim/{port}",
                shim::shim_host(host)
            );
            Ok(sock)
        }
        Err(shim) => Err(std::io::Error::new(
            first.kind(),
            format!("{first}; the WebSocket shim fallback failed too: {shim}"),
        )),
    }
}
