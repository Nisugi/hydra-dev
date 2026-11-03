//! What a session tells its frontends.

use std::time::Duration;

use hydra_protocol::Frame;

use crate::command::Origin;
use crate::lifecycle::State;

/// One chunk's combat facts, shared: the same chunk is the same facts, so
/// two of these are equal when they are the one chunk.
#[derive(Clone, Debug)]
pub struct Facts(pub std::sync::Arc<hydra_model::state::combat::ChunkFacts>);

impl PartialEq for Facts {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Facts {}

impl std::ops::Deref for Facts {
    type Target = hydra_model::state::combat::ChunkFacts;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// How many events a slow frontend may fall behind before it misses some.
pub(crate) const EVENT_CHANNEL_BOUND: usize = 4096;

/// One thing that happened, in the order it happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// When what follows happened: before each chunk of the game's bytes,
    /// the moment it arrived, and before each line written, the moment it
    /// was. For a window to time itself by (`hydra_ui::perf`).
    Clock(std::time::Instant),
    /// The creature `exist` carries `mark`: said before a line that links
    /// it, for the story to write its tag after its name (`.targetid`).
    CreatureMark {
        /// The creature's id, as its links give it.
        exist: String,
        /// Its tag's characters.
        mark: hydra_model::targetid::Mark,
    },
    /// A frame the game sent, after the game state has taken it.
    Frame(Box<Frame>),
    /// A prompt: its text. Also sent as a frame; this is the one a frontend
    /// draws an input line by.
    Prompt(String),
    /// The game's lines of the chunk the last prompt closed that the combat
    /// reader found to be a flare, a status landing on the character or a
    /// killing blow, each with its text, for a frontend to colour.
    Marked(Vec<hydra_model::state::combat::LineMark>),
    /// The lines of the chunk the last prompt closed that the stream rules
    /// sorted, each with where it goes (`crate::stream_rules`).
    Sorted(Vec<crate::stream_rules::SortedLine>),
    /// The chunk the last prompt closed, a fight's, told briefly
    /// (`crate::brief`): for the story to show in its lines' place, as the
    /// player chooses for its attacker.
    Brief(Box<crate::brief::Brief>),
    /// The lines of the chunk the last prompt closed that the lookout found
    /// new (`hydra_lookout`): for the lookout's stream.
    Lookout {
        /// The lines, in order.
        lines: Vec<crate::player_log::feed::Noticed>,
        /// The story marks them where they came, as well.
        mark: bool,
    },
    /// The chunk the last prompt closed is done: every word on it, its
    /// marks, its sorts and the lookout's, has been sent. A window that
    /// holds a chunk's lines until it is whole shows them now.
    ChunkDone,
    /// What the combat reader made of the chunk the last prompt closed:
    /// its attacks and the facts beside them, for a recorder.
    Combat(Facts),
    /// What the game said of loot in the chunk the last prompt closed: a
    /// search, a mug, a box, an appraisal or a sale, for a recorder. Boxed:
    /// the event is many words, and every event is the size of its largest.
    Loot(Box<hydra_model::state::loot::LootEvent>),
    /// From here (`true`) until the prompt that ends its answer
    /// (`false`), the story is answering a question Hydra asked quietly
    /// (`SessionHandle::write_quietly`): the main window's lines, the line
    /// written and the prompt are kept out of the story.
    Quiet(bool),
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

impl Event {
    /// Whether it says the session has ended: nothing follows it, so a
    /// listener holding the session's handle stops here rather than
    /// waiting for a stream its own handle keeps open.
    #[must_use]
    pub const fn ends(&self) -> bool {
        matches!(self, Self::StateChanged(State::Closed))
    }
}
