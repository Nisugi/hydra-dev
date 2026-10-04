//! Hydra speaking to the player: a message with a **kind** that picks its
//! colour, prose or a **mono** block for tables, and whether it answers
//! something the player did. Every feature that tells the player anything
//! goes through it: a route table, a trip that ends with a sword still
//! stored, a crossing that stops and says why.
//!
//! # Typed, not markup
//!
//! A notice is never written as game markup (`<preset id='whisper'>`,
//! `<output class="mono"/>`, `<pushBold/>`) for the parser to read back.
//! Hydra is one binary: emitting markup only to parse it again is a round
//! trip with a forgery in the middle, and it would put text the game never
//! sent into a stream whose whole value is that the game sent it.
//!
//! So a notice is **typed**, and travels as an [`Event`](crate::Event) beside
//! the frames rather than among them. The terminal prints it; a web frontend
//! draws a mono block in a fixed-width box; neither parses anything, and
//! neither can mistake Hydra's voice for the game's.
//!
//! # What is built, and what is not
//!
//! The kind and the two bodies, because each has a user today, and whether
//! it answers the player ([`Notice::answer`]). **Not** a clickable command
//! link: nothing here would send one yet, and a field with no writer is an
//! option with one value. It is named here so it is found when its first
//! user arrives.

/// What a notice is about, which is how a frontend colours it.
///
/// These are four meanings, without colour names: what colour an error is
/// belongs to whoever draws it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    /// Something went wrong, and the player should know.
    Error,
    /// Something is off, and nothing has failed yet.
    Warn,
    /// Something worth saying: an answer to the player, or what Hydra is
    /// doing.
    Info,
    /// For whoever is chasing a fault. Whether it is shown is the
    /// frontend's choice, since a log may want what a screen does not.
    Debug,
}

/// What a notice says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    /// Prose, a line at a time. May be re-wrapped by whoever draws it.
    Lines(Vec<String>),
    /// Lines whose **columns matter** -- a table. Drawn fixed-width and never
    /// re-wrapped.
    Mono(Vec<String>),
}

/// One thing Hydra says to the player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// What it is about, which is how a frontend colours it (and whether it
    /// shows a `Debug` one at all).
    pub kind: NoticeKind,
    /// The words: prose to wrap, or a fixed-width table.
    pub body: Body,
    /// It answers something the player did -- a command typed, a room
    /// shift-clicked on the minimap -- and so is shown among the game's
    /// lines. Otherwise it is Hydra's own: what it is doing, and what went
    /// wrong that nobody asked about, in its own pane, a debug and info
    /// window into Hydra.
    pub answer: bool,
}

impl Notice {
    /// One line of prose.
    #[must_use]
    pub fn line(kind: NoticeKind, text: impl Into<String>) -> Notice {
        Notice::prose(kind, vec![text.into()])
    }

    /// Prose, `lines` of it.
    #[must_use]
    pub fn prose(kind: NoticeKind, lines: Vec<String>) -> Notice {
        Notice {
            kind,
            body: Body::Lines(lines),
            answer: false,
        }
    }

    /// A table, as the lines that make it.
    #[must_use]
    pub fn table(kind: NoticeKind, lines: Vec<String>) -> Notice {
        Notice {
            kind,
            body: Body::Mono(lines),
            answer: false,
        }
    }

    /// This, as an answer to something the player did ([`Notice::answer`]).
    #[must_use]
    pub fn answering(mut self) -> Notice {
        self.answer = true;
        self
    }

    /// The lines, whichever body holds them: what a plain terminal prints.
    #[must_use]
    pub fn lines(&self) -> &[String] {
        match &self.body {
            Body::Lines(lines) | Body::Mono(lines) => lines,
        }
    }
}
