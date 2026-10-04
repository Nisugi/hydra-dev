//! [`LiveSource`]: the TCP+TLS [`ByteSource`], the transport a real login uses.
//!
//! # No test reaches a real host
//!
//! **No test in this workspace calls [`LiveSource::connect`] against a real
//! host**, and none may: logging into the live game service is done by hand.
//! One test calls it against a LOOPBACK listener in its own process
//! (`tests/keepalive.rs`), to read back the socket options it sets -- nothing
//! leaves the machine.
//!
//! # Async, and why
//!
//! Every await here is cancellable. A blocking `read` is not:
//! `set_read_timeout` is a timeout, not a cancellation, and a 250ms stop is
//! unreachable from inside one.
//!
//! # Three facts about the servers this relies on
//!
//! 1. **One write per message.** Two `write_all` calls can emit two TLS
//!    records and this server does not tolerate a command split across them.
//!    Encoded in [`ByteSource::write_all`]'s contract and honoured below.
//! 2. **`native-tls`, not `rustls`.** eaccess negotiates TLS 1.2 static-RSA
//!    key exchange (0x009c), which rustls refuses to implement. Verified by
//!    packet capture.
//! 3. **The game socket is not the eaccess socket.** A login connects to
//!    eaccess over TLS for the handshake, then opens a *plain* TCP connection
//!    to the game host and sends the key. This type is the second of those:
//!    the session's byte source is the game stream, which is not TLS.
//!    `LiveSource::connect_tls` exists for the eaccess half, and is reachable
//!    only through the certificate pin (`eaccess/pin.rs`).
//!
//! The game stream has a second route: the WebSocket shim on 443
//! ([`LiveSource::connect_shim`], `shim.rs`), which IS TLS -- verified TLS,
//! unlike eaccess. It is the fallback when the game port is unreachable.

use crate::bytes::ByteSource;
use crate::gemstone::shim;
use std::io;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// Idle time before the kernel sends its first keepalive probe.
///
/// This low to stay ahead of idle reapers in the network path (load balancers
/// and NATs that drop a connection quiet for too long).
pub const KEEPALIVE_IDLE: Duration = Duration::from_secs(30);

/// Time between probes once they start.
pub const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(30);

/// How long sent data may sit unacknowledged before the kernel fails the
/// socket. `TCP_USER_TIMEOUT`, Linux and Android only -- see
/// `set_user_timeout` in this file for why it is only those two.
///
/// **120s, not something tighter.** A value known to work against these
/// servers; 10s would drop a session over an ordinary mobile handover.
///
/// What it buys is the send-side twin of keepalive. Keepalive only probes an
/// IDLE connection; once a command has been written and not acknowledged, the
/// socket is not idle, keepalive stays silent, and Linux retransmits for
/// `tcp_retries2` = 15 rounds before the write errors -- `tcp(7)` puts the
/// default at a hypothetical 924.6 seconds, about 15 minutes. Not measured
/// here: no test in this workspace may sever a real connection.
pub const UNACKED_SEND_TIMEOUT: Duration = Duration::from_mins(2);

/// A live connection: plain TCP to the game, or TLS to eaccess.
///
/// Two shapes rather than two types because they differ only in whether a TLS
/// layer is wrapped around the same socket, and everything above them --
/// read, single-write, shutdown -- is identical. Two types would be a trait
/// with two implementors that never diverge: an abstraction with nothing to
/// abstract over.
///
/// The third shape is the same game stream reached another way, when the game
/// port cannot be: see `gemstone/shim.rs`.
#[derive(Debug)]
pub enum LiveSource {
    /// The game stream. Plain TCP: the game host takes the key in the clear.
    Plain(TcpStream),
    /// The eaccess handshake. TLS 1.2, static-RSA, `native-tls`.
    Tls(Box<tokio_native_tls::TlsStream<TcpStream>>),
    /// The game stream through play.net's WebSocket shim on 443, over
    /// verified TLS. The fallback when [`Self::Plain`] cannot connect.
    WebSocket(Box<shim::ShimStream>),
}

/// Turn on TCP keepalive, so a half-open socket eventually fails a read.
///
/// # The failure this exists for
///
/// **A connection that is severed rather than closed never returns `Ok(0)`.**
/// Measured: putting the machine into airplane mode mid-session produced *no*
/// disconnect and *no* reconnect -- the session sat
/// in its 500ms read deadline indefinitely, treating "nothing arrived" as a
/// quiet game, which for a text MUD it usually is.
///
/// Keepalive is what makes that case distinguishable. The kernel sends empty
/// ACK probes on an idle connection; when enough go unanswered it fails the
/// socket, `read` returns an error, and [`EndReason::ReadFailed`] flows into
/// the reconnect ladder that already exists. **No new policy, no new timer,
/// and nothing sent to the game.**
///
/// # Why not an application-level ping
///
/// Because a command is the wrong layer. It would spend one of the account's
/// type-ahead slots (MEASURED at 2), appear in the log indistinguishably from
/// a real command, and risk roundtime -- while detecting nothing a kernel
/// probe does not.
///
/// # Best-effort, and it SAYS SO when it fails
///
/// A failure does not stop the session -- one that works without keepalive is
/// better than no session -- but it is **reported**, because the cost of the
/// option not applying is that airplane-mode-style disappearance goes back to
/// being undetectable, and that is the one thing this function exists to
/// prevent.
///
/// `eprintln!` rather than the session log because this runs before a sink
/// exists, and a silent degradation is the failure being guarded against.
fn set_keepalive(stream: &TcpStream) {
    let params = socket2::TcpKeepalive::new()
        .with_time(KEEPALIVE_IDLE)
        .with_interval(KEEPALIVE_INTERVAL);
    // A borrowed view of the same socket -- it does not take ownership and
    // does not close the fd when dropped.
    if let Err(e) = socket2::SockRef::from(stream).set_tcp_keepalive(&params) {
        eprintln!(
            "[socket] WARNING: TCP keepalive could not be set ({e}). The \
             session continues on OS defaults, but a connection that \
             disappears without a FIN -- airplane mode, a dropped VPN -- may \
             now hang instead of failing, which is what this setting exists \
             to prevent."
        );
    }
}

/// Bound how long a SENT byte may go unacknowledged, where the platform lets
/// this crate say so.
///
/// Best-effort and warned on failure, exactly as [`set_keepalive`] is and for
/// the same reason: a session without it still works, but a write into a dead
/// link goes back to hanging for the OS default, and nobody would know why.
///
/// # Only Linux and Android, and why not Windows
///
/// The equivalent exists on both families: `TCP_USER_TIMEOUT` on Unix and
/// `TCP_MAXRT` on Windows. socket2 0.6.5 exposes the first and **not the
/// second**, and setting it by hand is a raw `setsockopt`, which is `unsafe`,
/// which the workspace denies (`Cargo.toml`, `unsafe_code = "deny"`). So
/// Windows keeps its OS default. Changing that needs either an `unsafe`
/// exception or a dependency that wraps the call.
///
/// macOS has `TCP_RXT_CONNDROPTIME`, which socket2 does not expose either.
/// Nothing is claimed for it.
///
/// `SO_RCVTIMEO`/`SO_SNDTIMEO` are deliberately NOT set. Those bound a
/// BLOCKING call; tokio's sockets are non-blocking, where the options do not
/// apply. The read side is already bounded where it can be cancelled: the
/// session's own read deadline.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn set_user_timeout(stream: &TcpStream) {
    if let Err(e) = socket2::SockRef::from(stream).set_tcp_user_timeout(Some(UNACKED_SEND_TIMEOUT))
    {
        eprintln!(
            "[socket] WARNING: TCP_USER_TIMEOUT could not be set ({e}). The \
             session continues, but a command written into a dead link may \
             now wait out the kernel's ~15 minute retransmission default \
             before the session notices."
        );
    }
}

/// No `TCP_USER_TIMEOUT` here -- see the Linux version's docs for why.
#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn set_user_timeout(_stream: &TcpStream) {}

/// Every option a GAME socket carries, in one place.
///
/// Shared by [`LiveSource::connect`] and [`LiveSource::connect_shim`] so the
/// two routes to the same stream cannot drift. The eaccess socket
/// takes only `nodelay` -- see [`LiveSource::connect_tls`] for why.
fn configure_game_socket(stream: &TcpStream) -> io::Result<()> {
    // Nagle batches small writes, which is exactly wrong for a stream of
    // one-line commands: it would add up to 200ms to every round trip and
    // make the PREEMPT_GRACE measurement a measurement of Nagle.
    stream.set_nodelay(true)?;
    set_keepalive(stream);
    set_user_timeout(stream);
    Ok(())
}

impl LiveSource {
    /// Open a plain TCP connection.
    ///
    /// `tests/keepalive.rs` calls this against a LOOPBACK listener and reads
    /// the options back off the socket it returns -- the only way to know
    /// they are set by the code that runs, rather than by a test's own copy.
    ///
    /// # Errors
    ///
    /// The underlying connect error, unchanged: a caller that cannot reach the
    /// host needs to know why, and wrapping it in a crate error type would be
    /// an abstraction with one caller.
    pub async fn connect(host: &str, port: u16) -> io::Result<Self> {
        let stream = connect_bounded(host, port).await?;
        configure_game_socket(&stream)?;
        Ok(Self::Plain(stream))
    }

    /// Open the game stream through the WebSocket shim, for the game host and
    /// port the login named.
    ///
    /// The socket goes to `shim_host`'s remap of `gamehost` on 443 and the game port
    /// rides in the upgrade path. Nagle, keepalive and the send timeout are
    /// set on the TCP socket underneath, for the same reasons as
    /// [`Self::connect`]: they are socket options, and the WebSocket above
    /// cannot set them.
    ///
    /// # Errors
    ///
    /// The TCP connect, TLS or upgrade failure.
    pub async fn connect_shim(gamehost: &str, gameport: u16) -> io::Result<Self> {
        let host = shim::shim_host(gamehost);
        let stream = connect_bounded(host, shim::SHIM_PORT).await?;
        configure_game_socket(&stream)?;
        let shim = shim::ShimStream::open(stream, host, gameport).await?;
        Ok(Self::WebSocket(Box::new(shim)))
    }

    /// Open a TLS connection for the eaccess handshake.
    ///
    /// # Three deliberate weakenings, and why each is required
    ///
    /// This connector is **not** `TlsConnector::new()`, which cannot work
    /// against this server.
    ///
    /// 1. **`use_sni(false)`** -- the `ClientHello` carries no `server_name`
    ///    extension. eaccess.play.net sits behind an AWS load balancer that
    ///    may route on it, and the handshake is known to work without it, so
    ///    this does not find out the hard way.
    /// 2. **`danger_accept_invalid_certs(true)`** -- the server's certificate
    ///    is **self-signed with no chain of trust**, so ordinary verification
    ///    cannot succeed against it. The certificate is pinned instead.
    /// 3. **`danger_accept_invalid_hostnames(true)`** -- follows from 1 and 2.
    ///    With no SNI and no chain, there is no name to check against.
    ///
    /// # What replaces the verification: the pin
    ///
    /// **This function does not verify the peer, and must not be the last
    /// thing between the network and the password.** Its one caller is
    /// `eaccess::pin::open_pinned`, which reads the certificate off the
    /// finished handshake ([`Self::peer_certificate_der`]) and compares it
    /// with the pin in `simu.pem` before the conversation sends a byte:
    /// trust on first use, and a **fatal** refusal on change. A pin that
    /// re-pinned silently on a mismatch would let an attacker who intercepts
    /// one connection install a persistent pin. Read `eaccess/pin.rs` for the
    /// whole argument.
    ///
    /// `pub(crate)`, not `pub`, for exactly that reason: outside this crate
    /// there is no way to open the eaccess TLS connection except through the
    /// pin.
    ///
    /// What the pin cannot do is vouch for the FIRST connection. A machine
    /// with no `simu.pem` trusts whatever it reaches first. The first-use line
    /// in the login output says so.
    ///
    /// # Errors
    ///
    /// Connect, TLS-builder and handshake errors, each mapped to
    /// [`io::Error`] so one `?` chain covers the sequence.
    pub(crate) async fn connect_tls(host: &str, port: u16) -> io::Result<Self> {
        let stream = connect_bounded(host, port).await?;
        stream.set_nodelay(true)?;
        // NO keepalive here, unlike the game socket. This connection is a
        // handshake -- a few request/response pairs that finish in seconds,
        // each already bounded by `eaccess`'s per-stage deadline. Keepalive
        // guards a connection that sits IDLE for minutes, which this one never
        // does. Stated because its absence beside `connect`'s presence would
        // otherwise read as an oversight.
        let connector = native_tls::TlsConnector::builder()
            .danger_accept_invalid_certs(true)
            .danger_accept_invalid_hostnames(true)
            .use_sni(false)
            .build()
            .map_err(|e| io::Error::other(format!("tls connector: {e}")))?;
        let connector = tokio_native_tls::TlsConnector::from(connector);
        // The TLS handshake is bounded too: CONNECT_TIMEOUT covers only the
        // TCP handshake, and an unbounded TLS handshake can hang forever.
        let tls = tokio::time::timeout(TLS_HANDSHAKE_TIMEOUT, connector.connect(host, stream))
            .await
            .map_err(|_elapsed| {
                io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("tls handshake with {host} did not complete within {TLS_HANDSHAKE_TIMEOUT:?}"),
                )
            })?
            .map_err(|e| io::Error::other(format!("tls handshake with {host}: {e}")))?;
        Ok(Self::Tls(Box::new(tls)))
    }

    /// The certificate the peer presented in the TLS handshake, as DER.
    ///
    /// For the eaccess pin (`eaccess/pin.rs`), which is what stands in for
    /// the chain verification [`Self::connect_tls`] turns off.
    ///
    /// # Errors
    ///
    /// Not a [`Self::Tls`] connection, no certificate presented, or the TLS
    /// library could not encode it.
    pub(crate) fn peer_certificate_der(&self) -> io::Result<Vec<u8>> {
        let Self::Tls(tls) = self else {
            return Err(io::Error::other("not a TLS connection"));
        };
        tls.get_ref()
            .peer_certificate()
            .map_err(io::Error::other)?
            .ok_or_else(|| io::Error::other("the server presented no certificate"))?
            .to_der()
            .map_err(io::Error::other)
    }
}

/// Bound on the TCP handshake.
///
/// 5 seconds. A **silently-dropped SYN** -- firewalled or blocked, with no RST
/// -- otherwise hangs on the OS connect timeout, commonly ~75s on Linux. That
/// has been seen against the login host.
const CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Bound on the TLS handshake, which `CONNECT_TIMEOUT` does not cover.
const TLS_HANDSHAKE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// `TcpStream::connect`, bounded by [`CONNECT_TIMEOUT`].
///
/// Shared by both constructors: an unreachable game host hangs exactly as an
/// unreachable login host does, and there is no reason for one to be bounded
/// and the other not.
async fn connect_bounded(host: &str, port: u16) -> io::Result<TcpStream> {
    tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect((host, port)))
        .await
        .map_err(|_elapsed| {
            io::Error::new(
                io::ErrorKind::TimedOut,
                format!(
                    "no TCP connection to {host}:{port} within {CONNECT_TIMEOUT:?}. A \
                     dropped SYN with no RST otherwise hangs on the OS timeout \
                     (~75s on Linux, ~21s on Windows)."
                ),
            )
        })?
}

impl ByteSource for LiveSource {
    async fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Plain(s) => s.read(buf).await,
            Self::Tls(s) => s.read(buf).await,
            Self::WebSocket(s) => s.read(buf).await,
        }
    }

    async fn write_all(&mut self, message: &[u8]) -> io::Result<()> {
        // ONE write of the finished message, then flush. See fact 1 in this
        // module's docs: splitting this into a write of the body and a write
        // of the newline emits two TLS records and the server drops the
        // command.
        match self {
            Self::Plain(s) => {
                s.write_all(message).await?;
                s.flush().await
            }
            Self::Tls(s) => {
                s.write_all(message).await?;
                s.flush().await
            }
            // One message is one WebSocket frame, which is one TLS write.
            Self::WebSocket(s) => s.write_all(message).await,
        }
    }

    async fn shutdown(&mut self) -> io::Result<()> {
        let result = match self {
            Self::Plain(s) => s.shutdown().await,
            Self::Tls(s) => s.shutdown().await,
            Self::WebSocket(s) => s.shutdown().await,
        };
        // Idempotence (the trait's contract): a second
        // shutdown on a closed socket returns NotConnected on every platform
        // this targets, and that is success, not failure. The session shuts
        // down on three paths -- cancel, end of stream, read error -- and they
        // are not mutually exclusive.
        match result {
            Err(e) if e.kind() == io::ErrorKind::NotConnected => Ok(()),
            other => other,
        }
    }
}
