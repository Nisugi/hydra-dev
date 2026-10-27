//! Where Hydra's memory goes.
//!
//! Built with the `measure` feature, every allocation is counted against
//! the part of Hydra whose code made it, for as long as it is held: [`part`]
//! marks a stretch of code as one part's, and [`held`] says what each part
//! holds now. Memory made outside every part is *other*. Built without it,
//! [`part`] only runs its code and [`held`] says nothing, so no other build
//! pays for the counting.
//!
//! What is counted is what Rust allocates. Memory the graphics driver or the
//! system holds for Hydra is not, so the parts add up to less than the
//! process's committed memory: the difference is theirs.
//!
//! A part is marked on stretches of code that run on one thread without
//! pausing, since what is being counted follows the thread, or on a task
//! ([`task`]), counted each time it runs, or on a whole thread ([`thread`]),
//! for what it makes outside every other part. A part inside another counts
//! as its own: the combat matching inside the game text counts as combat.

/// A part of Hydra whose memory is counted on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The game's text read into each character's state: the parser and
    /// the model, but for the combat matching.
    GameText,
    /// Combat lines matched against the attack, flare, outcome and crit
    /// patterns, and what the matching keeps between lines, but for the
    /// gates.
    Combat,
    /// The gates over the combat families and the crit patterns no first
    /// word places, each line asked of them: what their lazy DFAs learn.
    CombatGates,
    /// Each character's whole state copied for its windows and the page.
    Snapshots,
    /// Each character's story: the lines it shows, heard from its session.
    Story,
    /// The highlights matched against each line.
    Highlights,
    /// Each character's session but for its game text and snapshots: its
    /// connection, its commands, what it records, and what it keeps.
    Session,
    /// The windows' feed from each session: its events heard, its
    /// highlights and triggers built and handed on, its lines sent.
    Feeds,
    /// The relay between each character and its Lich.
    Lich,
    /// The web page: served, and each browser on it answered.
    WebPage,
    /// Hydra's own commands run as tasks: travel, casting, timers, the
    /// inventory, the survey, the bestiary, the history.
    Commands,
    /// The ledger's writing thread: the rows waiting, and the file written.
    Ledger,
    /// The windows, while they are open.
    Windows,
    /// The Infinite doll, drawn, and what it keeps.
    Doll,
    /// The map: read, and its areas laid out.
    Map,
    /// The windows' own threads: logs and settings written, sounds and
    /// notifications, the logs window read.
    WindowThreads,
    /// Whatever else the runtime's threads run, outside every part.
    Background,
    /// The main thread outside the windows: starting up, and resting.
    MainThread,
}

impl Part {
    /// Every part, in the order [`held`] says them.
    pub const ALL: [Self; 18] = [
        Self::GameText,
        Self::Combat,
        Self::CombatGates,
        Self::Snapshots,
        Self::Story,
        Self::Highlights,
        Self::Session,
        Self::Feeds,
        Self::Lich,
        Self::WebPage,
        Self::Commands,
        Self::Ledger,
        Self::Windows,
        Self::Doll,
        Self::Map,
        Self::WindowThreads,
        Self::Background,
        Self::MainThread,
    ];

    /// As the memory line says it.
    #[must_use]
    pub fn said(self) -> &'static str {
        match self {
            Self::GameText => "game text",
            Self::Combat => "combat",
            Self::CombatGates => "combat gates",
            Self::Snapshots => "snapshots",
            Self::Story => "story",
            Self::Highlights => "highlights",
            Self::Session => "session",
            Self::Feeds => "feeds",
            Self::Lich => "lich",
            Self::WebPage => "web page",
            Self::Commands => "commands",
            Self::Ledger => "ledger",
            Self::Windows => "windows",
            Self::Doll => "doll",
            Self::Map => "map",
            Self::WindowThreads => "window threads",
            Self::Background => "background tasks",
            Self::MainThread => "main thread",
        }
    }
}

#[cfg(not(feature = "measure"))]
mod off {
    use super::Part;

    /// Run `run` as `part`'s: counted, in a measuring build.
    #[inline]
    pub fn part<R>(_part: Part, run: impl FnOnce() -> R) -> R {
        run()
    }

    /// The task `run` as `part`'s: counted, in a measuring build.
    #[inline]
    pub fn task<F: Future>(_part: Part, run: F) -> F {
        run
    }

    /// This thread's own part, in a measuring build.
    pub fn thread(_part: Part) {}

    /// Start counting, in a measuring build.
    pub fn start() {}

    /// What each part holds now, in a measuring build; `None` in this one.
    #[must_use]
    pub fn held() -> Option<String> {
        None
    }
}

#[cfg(not(feature = "measure"))]
pub use off::{held, part, start, task, thread};

#[cfg(feature = "measure")]
mod counted;

#[cfg(feature = "measure")]
pub use counted::{held, part, start, task, thread};
