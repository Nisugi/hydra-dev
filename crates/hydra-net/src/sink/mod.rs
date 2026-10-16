//! Where a session's **wire** traffic goes to live on disk.
//!
//! # This is one of two logs, and it is the lower one
//!
//! A session has two kinds of log: this development log of the wire, and a
//! user log of the processed text.
//!
//! | | this file | the user log |
//! |---|---|---|
//! | content | raw bytes, both directions, chunk boundaries | display text as a player reads it |
//! | audience | developers: debugging, and cutting fixtures | the player: "what happened in that hunt" |
//! | layer | `hydra-net`, **below** the parser | needs `Frame`s, so **above** it |
//! | lifetime | churn freely | kept; searched years later |
//!
//! **The user log cannot live in this crate.** Processed text does not exist
//! until `hydra-protocol` has parsed it, and `hydra-net` is below
//! `hydra-protocol`. So it is not an extension of this type -- it is a
//! different type at a different layer, and [`SessionSink`] is named for the
//! wire rather than for logging in general so that it does not squat on the
//! name the other one wants.
//!
//! [`Recorder`](crate::record::Recorder) holds one session's wire bytes in
//! memory and is what a replay test replays. It is **pure** -- no clock, no file
//! handle, `seq` seeded at 0 -- and that purity is what makes a replay of a
//! replay byte-identical. This module is the other half: the part that writes,
//! kept separate so the recorder stays deterministic.
//!
//! # Why the recorder does not own a file
//!
//! Giving `Recorder` a `File` would put I/O, a path, and a failure mode inside
//! the type every replay test constructs. The tests would then either touch
//! the filesystem or carry a null-writer branch that production never takes.
//! A sink the session flushes to costs one field and leaves the replay tests
//! free of I/O.
//!
//! # What lands on disk
//!
//! **`.bytes` is the point.** It is the raw wire with chunk boundaries
//! preserved: replay input, and the source fixtures should be cut from.
//! Everything a session did is in here already, in the form the server sent
//! it.
//!
//! `.log` is a **debug log**, and it is small on purpose:
//!
//! | File | Holds | For |
//! |---|---|---|
//! | `<char>-<stamp>.bytes` | the raw wire, both directions | replay, cutting fixtures |
//! | `<char>-<stamp>.log` | lifecycle and errors -- things that are **not** on the wire | why a session did something |
//!
//! # What `.log` must NOT become
//!
//! **A timestamped text mirror of the wire.** `.bytes` is the whole point, and
//! duplicate timestamped lines add nothing to it.
//!
//! In particular `.log` does not hold commands: a command is wire content and
//! is already in `.bytes`, sent exactly as the server received it. Writing it
//! again in another format makes two sources of truth for one fact and
//! doubles the disk for nothing.
//!
//! The formatted, timestamped, human-readable view of a session **is the user
//! log**, which is a different artifact at a different layer (see above) and
//! is not this.
//!
//! # This is a PRIVATE development log
//!
//! Credentials are scrubbed exactly (see [`Redactions`]): the account name,
//! the account holder's real name and the session key are known before or
//! during the handshake, so removing them is exact rather than heuristic.
//!
//! **Other players' names are NOT scrubbed, and this file does not pretend
//! otherwise.** `hydra_protocol::scrub` deliberately refuses to guess which
//! capitalised word is a person -- "`Inochi` and `Rawknuckle's` are the same
//! shape, one is a player and one is a tavern" -- and a live session has
//! nobody to name them in advance. So a session log is safe from the
//! *credential* angle and is still **not automatically shareable**. Cutting a
//! fixture out of one goes through `Scrubber` with the names named.

mod config;
mod redactions;
mod writer;

pub use config::{
    BYTES_TIMESTAMP_ENV, DEFAULT_LOG_DIR, LOG_DIR_ENV, ROTATE_AFTER_LINES, ROTATE_ENV, TIME_FORMAT,
    bytes_timestamps_enabled, date_dir, file_stamp, line_time, log_dir, moment, rotate_after_lines,
    stamp_ago,
};
pub use redactions::Redactions;
pub use writer::SessionSink;
