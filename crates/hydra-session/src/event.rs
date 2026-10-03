//! What a session tells its frontends.
//!
//! Blueprint: Cena's `cena-session/src/actor/event.rs`.

use std::time::Duration;

use hydra_protocol::Frame;

use crate::command::Origin;
use crate::lifecycle::State;

/// How many events a slow frontend may fall behind before it misses some.
pub(crate) const EVENT_CHANNEL_BOUND: usize = 4096;

/// One thing that happened, in the order it happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// When what follows happened: before each chunk of the game's bytes,
    /// the moment it arrived, and before each line written, the moment it
    /// was. For a window to time itself by (`hydra_ui::perf`).
    Clock(std::time::Instant),
    /// A frame the game sent, after the game state has taken it.
    Frame(Box<Frame>),
    /// A prompt: its text. Also sent as a frame; this is the one a frontend
    /// draws an input line by.
    Prompt(String),
    /// A line was written to the game.
    Sent {
        /// The line, without its newline.
        line: String,
        /// Who sent it.
        origin: Origin,
    },
    /// The session moved to a new state.
    StateChanged(State),
    /// A line typed for Hydra's own command line (`claimant`): echoed where
    /// it was typed, and never sent to the game.
    Claimed(String),
    /// Hydra says something to the player (`notice`).
    Notice(crate::notice::Notice),
    /// A frame of what the player's Lich shows, and whose line it came from
    /// (`crate::lich`).
    LichShown {
        /// The frame.
        frame: Box<Frame>,
        /// Whose line it was.
        mark: crate::lich::Mark,
    },
    /// The player's Lich is handed the game from here on: after a `login`
    /// built from the model when it started late, which it shows again up to
    /// that login's prompt.
    LichBegun {
        /// Whether it was handed a built login.
        login: bool,
    },
    /// The player's Lich has gone.
    LichEnded,
    /// Which text a window shows while the player's Lich runs.
    LichView(crate::lich::View),
    /// A connection failed or dropped; the next try is after `delay`.
    ConnectFailed {
        /// How many tries in a row.
        attempt: u32,
        /// How long until the next.
        delay: Duration,
        /// What went wrong.
        detail: String,
    },
}
