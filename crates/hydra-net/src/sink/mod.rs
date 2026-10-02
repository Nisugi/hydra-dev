//! Where a session's **wire** traffic goes to live on disk.
//!
//! # This is one of two logs, and it is the lower one
//!
//! Author's call, 2026-09-18: *"ideally logging will have a few options right.
//! We'll have this dev log of the wire, then we would want a user log of the
//! processed text. We only need the dev now but I'm sure that matters."*
//!
//! | | this file | the user log, later |
//! |---|---|---|
//! | content | raw bytes, both directions, chunk boundaries | display text as a player reads it |
//! | audience | us: debugging, and cutting fixtures | the author: "what happened in that hunt" |
//! | layer | `hydra-net`, **below** the parser | needs `Frame`s, so **above** it |
//! | lifetime | churn freely | kept; searched years later |
//!
//! **The user log cannot live in this crate.** Processed text does not exist
//! until `cena-protocol` has parsed it, and `hydra-net` is below
//! `cena-protocol` (`plan/12:74-76`). So it is not a later retrofit of this
//! type -- it is a different type at a different layer, and [`SessionSink`] is
//! named for the wire rather than for logging in general so that it does not
//! squat on the name the other one will want.
//!
//! [`Recorder`](crate::record::Recorder) holds one session's wire bytes in
//! memory and is what criterion 7 replays. It is **pure** -- no clock, no file
//! handle, `seq` seeded at 0 -- and that purity is what makes a replay of a
//! replay byte-identical. This module is the other half: the part that writes,
//! kept separate so the recorder stays deterministic.
//!
//! # Why the recorder does not own a file
//!
//! Giving `Recorder` a `File` would put I/O, a path, and a failure mode inside
//! the type every replay test constructs. The tests would then either touch
//! the filesystem or carry a null-writer branch that production never takes.
//! A sink the session flushes to costs one field and leaves
//! `crates/cena-session/tests/replay_determinism.rs` untouched.
//!
//! # What lands on disk
//!
//! **`.bytes` is the point.** It is the raw wire with chunk boundaries
//! preserved: replay input for criterion 7, and the source future fixtures
//! should be cut from. Until now the only recordings were synthetic, and
//! today's fixtures were hand-written or lifted from a Lich archive whose
//! format is a different thing entirely (`CLAUDE.md`: "Only `.xml` is wire
//! data"). Everything a session did is in here already, in the form the
//! server sent it.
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
//! **A timestamped text mirror of the wire.** Author's call, 2026-09-18: *"we
//! don't need duplicate lines timestamped, the .bytes is the whole point."*
//!
//! An earlier version of this table said `.log` holds "commands, lifecycle,
//! errors" -- and *commands* is the drift, because a command is wire content
//! and is already in `.bytes`, sent exactly as the server received it. Writing
//! it again in another format makes two sources of truth for one fact and
//! doubles the disk for nothing.
//!
//! The formatted, timestamped, human-readable view of a session **is the user
//! log**, which is a different artifact at a different layer (see above) and
//! is not this. Conflating them is what produced that stray row.
//!
//! # This is a PRIVATE development log
//!
//! Credentials are scrubbed exactly (see [`Redactions`]): the account name,
//! the author's real name and the session key are known before or during the
//! handshake, so removing them is exact rather than heuristic.
//!
//! **Other players' names are NOT scrubbed, and this file does not pretend
//! otherwise.** `cena_protocol::scrub` deliberately refuses to guess which
//! capitalised word is a person -- "`Inochi` and `Rawknuckle's` are the same
//! shape, one is a player and one is a tavern" -- and a live session has
//! nobody to name them in advance. So a session log is safe from the
//! *credential* angle and is still **not automatically shareable**. Cutting a
//! fixture out of one goes through `Scrubber` with the names named, exactly as
//! it does today.
//!
//! Author's call, 2026-09-18: a private dev log, matching the 49.55 GB archive
//! it sits beside.

mod config;
mod redactions;
mod writer;

pub use config::{
    BYTES_TIMESTAMP_ENV, DEFAULT_LOG_DIR, LOG_DIR_ENV, ROTATE_AFTER_LINES, ROTATE_ENV, TIME_FORMAT,
    bytes_timestamps_enabled, date_dir, file_stamp, line_time, log_dir, rotate_after_lines,
    stamp_ago,
};
pub use redactions::Redactions;
pub use writer::SessionSink;
