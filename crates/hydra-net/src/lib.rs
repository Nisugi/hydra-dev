//! hydra-net: the bottom layer.
//!
//! The pipe a session's bytes come through, the eAccess login that opens it, and
//! the record of what went through it. Nothing here knows what a `Frame` is.
//!
//! - [`eaccess`]: account login (`docs/eaccess-spec.md`), producing a [`LaunchPayload`].
//! - [`live`]: the game connection ([`LiveSource`]), with keepalive and the WebSocket
//!   shim fallback when the game port is unreachable.
//! - [`bytes`]: the [`ByteSource`] trait every source implements.
//! - [`replay`], [`record`]: replaying recorded bytes, and recording them.
//! - [`sink`]: writes a session's raw wire to `<char>-<stamp>.bytes` plus a small `.log`.
//! - [`answering`]: a stand-in game for tests in this and higher crates.
//! - [`eastern`]: the US Eastern clock the game's own day runs on.
//! - [`trainer`]: the play.net skill manager, read and answered without a browser.
//! - [`store`]: the play.net store, the month's Simucoins claimed without a browser.

pub mod answering;
pub mod behind;
pub mod bytes;
pub mod eaccess;
pub mod eastern;

/// Game-specific data, kept under its own namespace.
///
/// Crate-private: its one consumer is [`eaccess`], which re-exports what it
/// needs. Public here would put a second path to the same item in the API.
pub(crate) mod gemstone;
pub use gemstone::endpoint::{DEFAULT_GAME_CODE, GAMES, INSTANCES, instance};
pub mod live;
pub mod record;
pub mod replay;
pub mod sink;
pub mod store;
pub mod trainer;

pub use answering::{AnsweringSource, LOGIN_BURST, TranscriptHandle};
pub use bytes::ByteSource;
pub use eaccess::{
    Credentials, EaccessError, GameSource, LaunchPayload, PIN_FILENAME, Prefer, Provider,
    authenticate, authenticate_via, connect_game, list_characters,
};
pub use live::{KEEPALIVE_IDLE, KEEPALIVE_INTERVAL, LiveSource, UNACKED_SEND_TIMEOUT};
pub use record::{MAX_RECORDED_BYTES, RecordedEvent, Recorder};
pub use replay::ReplaySource;
pub use sink::{
    DEFAULT_LOG_DIR, Redactions, SessionSink, date_dir, file_stamp, line_time, log_dir, moment,
    stamp_ago,
};
