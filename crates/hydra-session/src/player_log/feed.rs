//! One connection's feed into the player log: what is captured, and what a
//! line is tagged once its chunk is understood.
//!
//! A goal of the log is a combat feed separable from the main feed: with
//! enough definitions, a blob is classified as combat when it contains one of
//! them.
//!
//! # A line's class is not known when the line ends
//!
//! The blob is the model's prompt-to-prompt chunk, and the combat tracker
//! classifies it when the prompt closes it. So the feed **holds a chunk's
//! lines and writes them at the prompt**, when the actor can say whether the
//! chunk produced combat facts. Everything is held, not only the main
//! window's lines, so the file stays in the order things happened; each line
//! keeps the stamp of the moment it arrived.
//!
//! # The tag: `source/class`
//!
//! A line from a combat chunk is tagged `main/combat`. **The class never
//! replaces the source**: `main` is where the game sent it, `combat` is what
//! our definitions made of it. A chunk the definitions miss stays `main`.
//!
//! # Capture is configurable because a feed costs disk
//!
//! [`Capture`] decides what is WRITTEN; filtering what is SHOWN is the
//! reader's. Every feed is available. The readouts -- streams the game clears
//! and rewrites whole -- default to off, and when on are written **only when
//! they change**. A character's choice of feeds is its settings file's
//! ([`LogSettings`]), from the settings menu's *Player log* page.

use std::collections::{BTreeMap, BTreeSet};

use hydra_protocol::frame::Frame;

use super::links::{self, Does, LogLink};
use super::{COMMANDS, LogLine, MAIN, PlayerLog, READOUTS};

/// The class given to every main-window line of a chunk that produced combat
/// facts.
pub const COMBAT: &str = "combat";

/// A chunk is written unclassified once it holds this many lines: the login
/// burst and a long `look` in a crowded room run far past anything a combat
/// chunk does, and a connection that never prompts must not hold its log in
/// memory.
pub const MAX_HELD: usize = 512;

/// Which feeds are written to disk.
///
/// A set of what is switched OFF, so that a stream nobody has heard of is
/// captured: a reader can filter noise and cannot fill a hole.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capture {
    off: BTreeSet<String>,
}

impl Default for Capture {
    /// Text feeds on; the readouts ([`READOUTS`]) off.
    fn default() -> Self {
        Self {
            off: READOUTS.iter().map(|s| (*s).to_owned()).collect(),
        }
    }
}

impl Capture {
    /// Every feed, readouts included.
    #[must_use]
    pub const fn everything() -> Self {
        Self {
            off: BTreeSet::new(),
        }
    }

    /// Switch one feed on or off, by the tag it is logged under (`main`,
    /// `cmd`, `inv`, `thoughts`...).
    #[must_use]
    pub fn set(mut self, feed: &str, on: bool) -> Self {
        if on {
            self.off.remove(feed);
        } else {
            self.off.insert(feed.to_owned());
        }
        self
    }

    /// Whether a feed is written.
    #[must_use]
    pub fn wants(&self, feed: &str) -> bool {
        !self.off.contains(feed)
    }
}

/// The player log's section of a character's settings
/// ([`crate::settings_store`]): which feeds are written, how closed days are
/// kept, and for how long.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LogSettings {
    /// Feed tag to on or off, over each feed's default.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub feeds: std::collections::BTreeMap<String, bool>,
    /// How closed days are kept; monthly when the file does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive: Option<super::archive::Archive>,
    /// How many days are kept, counting today; unset or 0 is forever.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_days: Option<u32>,
}

/// The name of [`LogSettings`]' section.
pub const SECTION: &str = "player_log";

impl Capture {
    /// This capture with a character's choices laid over it.
    #[must_use]
    pub fn with(self, settings: &LogSettings) -> Self {
        settings
            .feeds
            .iter()
            .fold(self, |capture, (feed, on)| capture.set(feed, *on))
    }
}

/// The tag a stream's lines are logged under: the main window's id on the
/// wire is the empty string, which is no use to someone grepping a file.
#[must_use]
pub const fn tag(stream: &str) -> &str {
    if stream.is_empty() { MAIN } else { stream }
}

/// A line waiting for its chunk to close.
#[derive(Debug)]
struct Held {
    at: String,
    feed: String,
    text: String,
    links: Vec<LogLink>,
}

/// One connection's feed: owned by the actor, which hands it each frame,
/// each command sent, and each prompt's verdict.
#[derive(Debug)]
pub struct Feed {
    log: PlayerLog,
    capture: Capture,
    /// Each stream's line under way, as text, and its links.
    unfinished: BTreeMap<String, (String, Vec<LogLink>)>,
    held: Vec<Held>,
    /// What each readout last wrote, so an unchanged rewrite is not written.
    written: BTreeMap<String, Vec<String>>,
}

impl Feed {
    /// A feed writing to `log` what `capture` wants, with nothing held.
    #[must_use]
    pub fn new(log: PlayerLog, capture: Capture) -> Self {
        Self {
            log,
            capture,
            unfinished: BTreeMap::new(),
            held: Vec::new(),
            written: BTreeMap::new(),
        }
    }

    /// One frame the game sent: its text gathered into lines, each held
    /// once it ends.
    pub fn frame(&mut self, frame: &Frame) {
        match frame {
            Frame::Text(text) => {
                let (line, links) = self.unfinished.entry(text.stream.clone()).or_default();
                let from = line.len();
                line.push_str(&text.content);
                if let Some(does) = text.link.as_ref().and_then(Does::of) {
                    links::add(links, (from, line.len()), does);
                }
                if text.ends_line {
                    let (whole, links) = (std::mem::take(line), std::mem::take(links));
                    let mut at = 0;
                    for piece in whole.split('\n') {
                        let piece_links = links::within(&links, (at, at + piece.len()));
                        self.linked(&text.stream, piece, piece_links);
                        at += piece.len() + 1;
                    }
                }
            }
            Frame::ClearStream { id, .. } => {
                self.unfinished.remove(id);
            }
            _ => {}
        }
    }

    /// One completed line of game text, from the stream the wire named.
    pub fn line(&mut self, stream: &str, text: &str) {
        self.linked(stream, text, Vec::new());
    }

    /// [`Self::line`], with its links.
    fn linked(&mut self, stream: &str, text: &str, links: Vec<LogLink>) {
        if !text.trim().is_empty() {
            self.hold(tag(stream), text, links);
        }
    }

    /// One command, as it went to the game.
    pub fn command(&mut self, line: &str) {
        let text = line.trim_end_matches(['\r', '\n']);
        if !text.is_empty() {
            self.hold(COMMANDS, text, Vec::new());
        }
    }

    fn hold(&mut self, feed: &str, text: &str, links: Vec<LogLink>) {
        self.held.push(Held {
            at: hydra_net::line_time(),
            feed: feed.to_owned(),
            text: text.to_owned(),
            links,
        });
        if self.held.len() >= MAX_HELD {
            self.close(false);
        }
    }

    /// The prompt closed the chunk: write what was held. `combat` is whether
    /// the chunk produced combat facts; only the main window's lines take the
    /// class -- a thought that arrived mid-swing is someone else's words.
    pub fn close(&mut self, combat: bool) {
        let held: Vec<Held> = std::mem::take(&mut self.held)
            .into_iter()
            .filter(|line| self.capture.wants(&line.feed))
            .collect();
        let unchanged = self.unchanged_readouts(&held);
        for line in held {
            if unchanged.contains(&line.feed) {
                continue;
            }
            let stream = if combat && line.feed == MAIN {
                format!("{}/{COMBAT}", line.feed)
            } else {
                line.feed
            };
            self.log.record(LogLine {
                at: line.at,
                stream,
                text: line.text,
                links: line.links,
            });
        }
    }

    /// The readouts in this chunk that say exactly what they said last time.
    /// A readout arrives whole, with no prompt inside it, so a chunk's lines
    /// for one readout ARE its snapshot. Remembers the new snapshot for the
    /// ones that did change.
    fn unchanged_readouts(&mut self, held: &[Held]) -> BTreeSet<String> {
        let mut snapshots: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for line in held {
            if READOUTS.contains(&line.feed.as_str()) {
                snapshots
                    .entry(&line.feed)
                    .or_default()
                    .push(line.text.clone());
            }
        }
        let mut unchanged = BTreeSet::new();
        for (feed, snapshot) in snapshots {
            if self.written.get(feed) == Some(&snapshot) {
                unchanged.insert(feed.to_owned());
            } else {
                self.written.insert(feed.to_owned(), snapshot);
            }
        }
        unchanged
    }
}

impl Drop for Feed {
    /// A connection that ends mid-chunk still logs what it saw: the last lines
    /// before a drop are the ones a reader goes looking for.
    fn drop(&mut self) {
        self.close(false);
    }
}
