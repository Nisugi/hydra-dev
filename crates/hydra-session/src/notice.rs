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
//! # Links
//!
//! A table may carry links ([`Body::Linked`]): a creature's name that opens
//! its bestiary entry, a `[go2]` that walks to its ground, a wiki page.
//! Each line is spans ([`Span`]), a span's link one of Hydra's own
//! commands, sent with the command symbol before it; a game command, sent
//! as the game's; or a web address. A frontend with no links draws the
//! words alone ([`Notice::lines`]).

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
    /// A table whose cells may be links: each line as its spans, and as
    /// the words alone for a frontend that draws no links.
    Linked {
        /// The words of each line.
        lines: Vec<String>,
        /// Each line's spans, in order; their text is the line's.
        spans: Vec<Vec<Span>>,
    },
    /// Help: commands and what each does, under headings. Drawn as two
    /// columns, each description wrapping within its own; `lines` are the
    /// same padded into fixed-width columns, for whoever draws none.
    Help {
        /// The parts padded into lines.
        lines: Vec<String>,
        /// The parts, in order.
        parts: Vec<HelpPart>,
    },
}

/// One part of a help notice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HelpPart {
    /// A heading over the commands after it.
    Heading(String),
    /// A command, and what it does.
    Entry {
        /// The command as typed, without its symbol: `go2 help`,
        /// `to <name> <line>`.
        command: String,
        /// What a click on it runs, without the symbol; none when a click
        /// would do more than show something.
        runs: Option<String>,
        /// What it does.
        says: String,
    },
    /// A line of prose across both columns.
    Note(String),
}

/// What a click on a span does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoticeLink {
    /// One of Hydra's own commands, without its symbol: `bestiary kobold`.
    Hydra(String),
    /// A command for the game: `go gate`.
    Game(String),
    /// A web address.
    Url(String),
}

/// A piece of a linked line: its words, and what a click on them does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    /// The words.
    pub text: String,
    /// What a click on them does; none for plain words.
    pub link: Option<NoticeLink>,
}

impl Span {
    /// Words that are no link.
    #[must_use]
    pub fn plain(text: impl Into<String>) -> Span {
        Span {
            text: text.into(),
            link: None,
        }
    }

    /// Words a click sends as one of Hydra's own commands.
    #[must_use]
    pub fn hydra(text: impl Into<String>, command: impl Into<String>) -> Span {
        Span {
            text: text.into(),
            link: Some(NoticeLink::Hydra(command.into())),
        }
    }

    /// Words a click sends to the game.
    #[must_use]
    pub fn game(text: impl Into<String>, command: impl Into<String>) -> Span {
        Span {
            text: text.into(),
            link: Some(NoticeLink::Game(command.into())),
        }
    }

    /// Words a click opens as a web page.
    #[must_use]
    pub fn url(text: impl Into<String>, href: impl Into<String>) -> Span {
        Span {
            text: text.into(),
            link: Some(NoticeLink::Url(href.into())),
        }
    }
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

    /// A table whose cells may be links: each line as its spans.
    #[must_use]
    pub fn linked(kind: NoticeKind, spans: Vec<Vec<Span>>) -> Notice {
        let lines = spans
            .iter()
            .map(|line| line.iter().map(|span| span.text.as_str()).collect())
            .collect();
        Notice {
            kind,
            body: Body::Linked { lines, spans },
            answer: false,
        }
    }

    /// Help, as its parts: padded into lines for whoever draws no columns.
    #[must_use]
    pub fn help(kind: NoticeKind, parts: Vec<HelpPart>) -> Notice {
        let widest = parts
            .iter()
            .filter_map(|part| match part {
                HelpPart::Entry { command, .. } => Some(command.chars().count()),
                _ => None,
            })
            .max()
            .unwrap_or(0);
        let lines = parts
            .iter()
            .map(|part| match part {
                HelpPart::Heading(heading) => heading.clone(),
                HelpPart::Entry { command, says, .. } => {
                    format!("  {command:<widest$}  {says}")
                }
                HelpPart::Note(note) => note.clone(),
            })
            .collect();
        Notice {
            kind,
            body: Body::Help { lines, parts },
            answer: false,
        }
    }

    /// Help written as a table, each line a command, two or more spaces,
    /// and what it does; a line with no such gap is prose. Read into
    /// [`Notice::help`]'s parts, a command that ends in `help` a link.
    #[must_use]
    pub fn help_table(kind: NoticeKind, lines: &[impl AsRef<str>]) -> Notice {
        let parts = lines
            .iter()
            .map(|line| {
                let line = line.as_ref().trim_end();
                match line.split_once("  ") {
                    Some((command, says))
                        if !command.trim().is_empty() && !says.trim().is_empty() =>
                    {
                        let command = command.trim().to_owned();
                        let runs = command.ends_with(" help").then(|| command.clone());
                        HelpPart::Entry {
                            command,
                            runs,
                            says: says.trim().to_owned(),
                        }
                    }
                    _ => HelpPart::Note(line.trim().to_owned()),
                }
            })
            .collect();
        Notice::help(kind, parts)
    }

    /// This, as an answer to something the player did ([`Notice::answer`]).
    #[must_use]
    pub fn answering(mut self) -> Notice {
        self.answer = true;
        self
    }

    /// It says a hunt closed: the combat recorder's word, with the hunt's
    /// report a click away.
    #[must_use]
    pub fn closes_a_hunt(&self) -> bool {
        let Body::Linked { spans, .. } = &self.body else {
            return false;
        };
        spans.iter().flatten().any(|span| {
            span.text == "[report]"
                && matches!(&span.link, Some(NoticeLink::Hydra(command)) if command.starts_with("cstats "))
        })
    }

    /// The lines, whichever body holds them: what a plain terminal prints.
    #[must_use]
    pub fn lines(&self) -> &[String] {
        match &self.body {
            Body::Lines(lines)
            | Body::Mono(lines)
            | Body::Linked { lines, .. }
            | Body::Help { lines, .. } => lines,
        }
    }

    /// Whether its columns matter: a table, linked or not.
    #[must_use]
    pub fn is_mono(&self) -> bool {
        matches!(
            self.body,
            Body::Mono(_) | Body::Linked { .. } | Body::Help { .. }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A linked notice's lines are its spans' words, for whoever draws no
    /// links; a table is mono, linked or not.
    #[test]
    fn a_linked_notices_lines_are_its_words() {
        let notice = Notice::linked(
            NoticeKind::Info,
            vec![
                vec![
                    Span::plain(" 1  "),
                    Span::hydra("kobold", "bestiary kobold"),
                    Span::plain("  "),
                    Span::game("[go]", "go gate"),
                ],
                vec![Span::url("Wiki", "https://gswiki.play.net/kobold")],
            ],
        );
        assert_eq!(notice.lines(), [" 1  kobold  [go]", "Wiki"]);
        assert!(notice.is_mono());
        assert!(!Notice::line(NoticeKind::Info, "x").is_mono());
        assert!(Notice::table(NoticeKind::Info, vec![]).is_mono());
    }
}
