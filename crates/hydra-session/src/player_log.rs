//! The player log: what each character read, as text, one file per day,
//! kept for years and searched.
//!
//! The second of the two logs: the wire log (`hydra_net::sink`) keeps the raw
//! bytes for development and churns; this keeps the processed text a player
//! read -- the game's lines by stream, what was sent, and Hydra's own word on
//! the connection -- and is the record a player goes back to.
//!
//! ```text
//! <log_dir>/player/<character>/<character>_2026-10-02.log
//! [06:47:12.481][main] You see a rock.
//! [06:47:13.002][main/combat] You swing a steel broadsword at a kobold!
//! [06:47:13.110][cmd] look
//! ```
//!
//! - [`channel`]: the record and the bounded channel. **The actor never
//!   blocks on the disk**; a full channel drops a line and counts it.
//! - [`feed`]: one connection's lines, held to the prompt so a combat chunk
//!   is tagged `main/combat`, and what is captured.
//! - [`writer`]: lines to disk, buffered, a file per character per day.
//! - [`archive`]: a closed month's (or week's) days into one gzip file,
//!   monthly by default; [`retention`]: what is old enough to go, forever
//!   by default; both run when a character starts.
//! - [`reader`]: the days, the tail, a time window, and search, plain or
//!   archived.
//! - [`links`]: a line's links, kept after its text, so the log window
//!   draws them.

pub mod archive;
pub mod channel;
pub mod feed;
pub mod links;
pub mod reader;
pub mod retention;
pub mod writer;

pub use channel::{Arrival, CAPACITY, LogLine, LogSink, PlayerLog};
pub use feed::{Capture, Feed};
pub use links::{Does, LogLink};

/// Streams that carry state rather than history: off by default, and written
/// only when they change: the streams the game clears and rewrites whole,
/// found by a survey of 24 logs across 6 characters.
pub const READOUTS: [&str; 6] = ["room", "inv", "bounty", "society", "charprofile", "Spells"];

/// The tag sent commands are logged under.
pub const COMMANDS: &str = "cmd";

/// The tag Hydra's own lines are logged under.
pub const NOTICES: &str = "hydra";

/// The tag the main window's lines are logged under.
pub const MAIN: &str = "main";
