//! One connection's feed into the player log: what is captured, and what a
//! line is tagged once its chunk is understood.
//!
//! A line is tagged where the game sent it, and after that where the stream
//! rules put it ([`crate::stream_rules`]): the built-in rule puts each main
//! line of a chunk with fighting in it in `combat`, so the combat feed reads
//! apart from the rest.
//!
//! # A line's class is not known when the line ends
//!
//! The blob is the model's prompt-to-prompt chunk, and the combat tracker
//! classifies it when the prompt closes it. So the feed **holds a chunk's
//! lines and writes them at the prompt**, when the actor can say whether the
//! chunk had fighting in it and which lines the reader marked. Everything is
//! held, not only the main window's lines, so the file stays in the order
//! things happened; each line keeps the stamp of the moment it arrived.
//!
//! # The tag: `source/class`
//!
//! A line from a combat chunk is tagged `main/combat`. **The class never
//! replaces the source**: `main` is where the game sent it, `combat` is what
//! the rules made of it. A line no rule matches stays `main`. A command, a
//! readout, is never sorted.
//!
//! # Every feed a player reads is written
//!
//! [`Capture`] decides what is WRITTEN; what is SHOWN is the reader's
//! choice alone. A player has no choice of what is written: a feed left out
//! is a hole no reader can fill, and the feeds cost little beside the story.
//! The readouts -- streams the game clears and rewrites whole -- are left
//! out, the connection's recording keeping them; a capture that asks for
//! one writes it **only when it changes**.

use std::collections::{BTreeMap, BTreeSet};

use hydra_protocol::frame::Frame;

use hydra_model::state::combat::LineMark;

use super::links::{self, Does, LogLink};
use super::{COMMANDS, LogLine, MAIN, PlayerLog, READOUTS};
use crate::stream_rules::{Line, SortedLine, StreamRules};

/// The class the built-in stream rule gives every main-window line of a
/// chunk with fighting in it.
pub const COMBAT: &str = crate::stream_rules::COMBAT;

/// The style the game gives a room's description.
const ROOM_DESC: &str = "roomDesc";

/// A chunk is written unclassified once it holds this many lines: the login
/// burst and a long `look` in a crowded room run far past anything a combat
/// chunk does, and a connection that never prompts must not hold its log in
/// memory.
pub const MAX_HELD: usize = 512;

/// What a closed chunk was, as the stream rules ask.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Chunk {
    /// The combat reader found fighting in it
    /// ([`crate::stream_rules::fought`]).
    pub fighting: bool,
    /// A hostile creature is in the room.
    pub hostile: bool,
    /// The loot reader found a creature searched or skinned in it.
    pub looted: bool,
}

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
        // A command under its sender is the commands' feed.
        let feed = if super::sender(feed).is_some() {
            COMMANDS
        } else {
            feed
        };
        !self.off.contains(feed)
    }
}

/// The player log's section of a character's settings
/// ([`crate::settings_store`]): how closed days are kept, and for how long.
/// A file that still names feeds to write or not, as players once chose,
/// is read without them: every feed is written.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LogSettings {
    /// How closed days are kept; monthly when the file does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive: Option<super::archive::Archive>,
    /// How many days are kept, counting today; unset or 0 is forever.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_days: Option<u32>,
}

/// The name of [`LogSettings`]' section.
pub const SECTION: &str = "player_log";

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
    /// It began as a room's description: the lookout leaves it out.
    room: bool,
}

/// A line the lookout found new, as the windows are told it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Noticed {
    /// The stream the game sent it to, `main` for the main window.
    pub stream: String,
    /// Its text.
    pub text: String,
    /// It gave a resolution stat at or over the lookout's floor.
    pub stat: bool,
}

/// The lookout a feed shows its lines to, and whose they are.
#[derive(Debug)]
struct Watched {
    lookout: hydra_lookout::Shared,
    who: String,
}

/// One connection's feed: owned by the actor, which hands it each frame,
/// each command sent, and each prompt's verdict. It sorts each chunk's lines
/// by the stream rules whether or not it writes them, for the windows.
#[derive(Debug)]
pub struct Feed {
    /// Where its lines are written; `None`, nowhere.
    log: Option<PlayerLog>,
    capture: Capture,
    /// What sorts its lines.
    rules: StreamRules,
    /// The lines the rules sorted since last taken.
    sorted: Vec<SortedLine>,
    /// Each stream's line under way, as text, its links, and whether it
    /// began as a room's description.
    unfinished: BTreeMap<String, (String, Vec<LogLink>, bool)>,
    held: Vec<Held>,
    /// What each readout last wrote, so an unchanged rewrite is not written.
    written: BTreeMap<String, Vec<String>>,
    /// The lookout its lines are shown to, once the game has said whose.
    lookout: Option<Watched>,
    /// When the character became ready to play: until then, and for the
    /// lookout's quiet minute after, its lines are learned and not shown.
    ready: Option<std::time::Instant>,
    /// The lines the lookout found new since last taken.
    noticed: Vec<Noticed>,
}

impl Feed {
    /// A feed writing to `log` what `capture` wants, its lines sorted by
    /// `rules`, with nothing held; with no log, sorting alone.
    #[must_use]
    pub fn new(log: Option<PlayerLog>, capture: Capture, rules: StreamRules) -> Self {
        Self {
            log,
            capture,
            rules,
            sorted: Vec::new(),
            unfinished: BTreeMap::new(),
            held: Vec::new(),
            written: BTreeMap::new(),
            lookout: None,
            ready: None,
            noticed: Vec::new(),
        }
    }

    /// Show its lines to `lookout` from now on, as `who`'s.
    pub(crate) fn watch(&mut self, lookout: hydra_lookout::Shared, who: &str) {
        hydra_lookout::lock(&lookout).own(who);
        self.lookout = Some(Watched {
            lookout,
            who: who.to_owned(),
        });
    }

    /// Whether it is shown to a lookout.
    pub(crate) const fn watched(&self) -> bool {
        self.lookout.is_some()
    }

    /// The character became ready to play, at `at`.
    pub(crate) const fn ready(&mut self, at: std::time::Instant) {
        self.ready = Some(at);
    }

    /// The lines the lookout found new since last asked, in order, and
    /// whether the story marks them too.
    pub fn take_noticed(&mut self) -> (Vec<Noticed>, bool) {
        if self.noticed.is_empty() {
            return (Vec::new(), false);
        }
        let mark = self
            .lookout
            .as_ref()
            .is_some_and(|watched| hydra_lookout::lock(&watched.lookout).settings().mark);
        (std::mem::take(&mut self.noticed), mark)
    }

    /// Sort its lines by `rules` from now on.
    pub(crate) fn set_rules(&mut self, rules: StreamRules) {
        self.rules = rules;
    }

    /// Write to `log` what `capture` wants from now on; `None`, nowhere.
    pub(crate) fn write_to(&mut self, log: Option<PlayerLog>, capture: Capture) {
        self.log = log;
        self.capture = capture;
    }

    /// The lines the rules sorted since last asked, in order.
    pub fn take_sorted(&mut self) -> Vec<SortedLine> {
        std::mem::take(&mut self.sorted)
    }

    /// One frame the game sent: its text gathered into lines, each held
    /// once it ends.
    pub fn frame(&mut self, frame: &Frame) {
        match frame {
            Frame::Text(text) => {
                let (line, links, room) = self.unfinished.entry(text.stream.clone()).or_default();
                if line.is_empty() && text.style.preset.as_deref() == Some(ROOM_DESC) {
                    *room = true;
                }
                let from = line.len();
                line.push_str(&text.content);
                if let Some(does) = text.link.as_ref().and_then(Does::of) {
                    links::add(links, (from, line.len()), does);
                }
                if text.ends_line {
                    let (whole, links) = (std::mem::take(line), std::mem::take(links));
                    let room = std::mem::take(room);
                    let mut at = 0;
                    for (index, piece) in whole.split('\n').enumerate() {
                        let piece_links = links::within(&links, (at, at + piece.len()));
                        self.linked(&text.stream, piece, piece_links, room && index == 0);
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
        self.linked(stream, text, Vec::new(), false);
    }

    /// [`Self::line`], with its links, and whether it began as a room's
    /// description.
    fn linked(&mut self, stream: &str, text: &str, links: Vec<LogLink>, room: bool) {
        if !text.trim().is_empty() {
            self.hold(tag(stream), text, links, room);
        }
    }

    /// One command, as it went to the game, under who sent it.
    pub fn command(&mut self, line: &str, origin: crate::Origin) {
        let text = line.trim_end_matches(['\r', '\n']);
        if !text.is_empty() {
            self.hold(&super::command_tag(origin), text, Vec::new(), false);
        }
    }

    fn hold(&mut self, feed: &str, text: &str, links: Vec<LogLink>, room: bool) {
        self.held.push(Held {
            at: hydra_net::line_time(),
            feed: feed.to_owned(),
            text: text.to_owned(),
            links,
            room,
        });
        if self.held.len() >= MAX_HELD {
            self.close(Chunk::default(), &[]);
        }
    }

    /// The prompt closed the chunk: write what was held, each line sorted by
    /// the stream rules, as `chunk` says what it was; `marks` the lines the
    /// combat reader marked, by their text.
    ///
    /// A command goes with its chunk ([`crate::stream_rules::Rules::command`]);
    /// a stance or a target sent while a hostile creature is by takes the
    /// chunk as one with fighting in it. A command is logged as it was sent.
    pub fn close(&mut self, chunk: Chunk, marks: &[LineMark]) {
        let Chunk {
            fighting,
            hostile,
            looted,
        } = chunk;
        let held = std::mem::take(&mut self.held);
        self.notice(&held);
        let rules = self.rules.current();
        let set_up = hostile
            && held
                .iter()
                .any(|line| line.feed.starts_with(COMMANDS) && rules.rules().sets_up(&line.text));
        let fought = fighting;
        let fighting = fighting || set_up;
        // Each line sorted, written or not: the windows are told.
        let mut kept = Vec::with_capacity(held.len());
        for line in held {
            // A command is sorted by who sent it, a readout is no line.
            let command = line.feed.starts_with(COMMANDS);
            let sortable = !command && !READOUTS.contains(&line.feed.as_str());
            let marked = || {
                let text = line.text.trim();
                marks.iter().any(|mark| mark.text.trim() == text)
            };
            let sorted = if command {
                rules.rules().command(&crate::stream_rules::Command {
                    text: &line.text,
                    by_script: super::sender(&line.feed) == Some(crate::Origin::Lich.sender()),
                    fighting: fought,
                    set_up,
                    looted,
                })
            } else {
                sortable
                    .then(|| {
                        rules.sort(&Line {
                            stream: &line.feed,
                            text: &line.text,
                            links: &line.links,
                            fighting,
                            looted,
                            marked: marked(),
                        })
                    })
                    .flatten()
            }
            .filter(|sorted| sorted.to != line.feed);
            if let Some(sorted) = sorted {
                self.sorted.push(SortedLine {
                    stream: line.feed.clone(),
                    text: line.text.clone(),
                    to: sorted.to.to_owned(),
                    copy: sorted.copy,
                });
            }
            if self.log.is_some() && self.capture.wants(&line.feed) {
                let to = sorted
                    .filter(|_| !command)
                    .map(|sorted| sorted.to.to_owned());
                kept.push((line, to));
            }
        }
        let Some(log) = self.log.clone() else {
            return;
        };
        let held: Vec<&Held> = kept.iter().map(|(line, _)| line).collect();
        let unchanged = self.unchanged_readouts(&held);
        for (line, to) in kept {
            if unchanged.contains(&line.feed) {
                continue;
            }
            let stream = match to {
                Some(to) => format!("{}/{to}", line.feed),
                None => line.feed,
            };
            log.record(LogLine {
                at: line.at,
                stream,
                text: line.text,
                links: line.links,
            });
        }
    }

    /// Each of `held` the lookout finds new, kept for the windows; a
    /// command and a readout are no line of the game's to it.
    fn notice(&mut self, held: &[Held]) {
        let Some(watched) = &self.lookout else {
            return;
        };
        let now = hydra_lookout::now_seconds();
        let mut lookout = hydra_lookout::lock(&watched.lookout);
        let quiet_for = std::time::Duration::from_secs(u64::from(lookout.settings().quiet_secs));
        let quiet = self.ready.is_none_or(|at| at.elapsed() < quiet_for);
        for line in held {
            if line.feed.starts_with(COMMANDS) || READOUTS.contains(&line.feed.as_str()) {
                continue;
            }
            let objects: Vec<hydra_lookout::Object> = line
                .links
                .iter()
                .filter_map(|link| match &link.does {
                    Does::Object { noun, .. } => Some(hydra_lookout::Object {
                        at: link.from..link.to,
                        noun: noun.clone(),
                    }),
                    _ => None,
                })
                .collect();
            let verdict = lookout.judge(
                &watched.who,
                &hydra_lookout::Line {
                    stream: &line.feed,
                    text: &line.text,
                    objects: &objects,
                    room: line.room,
                },
                now,
                quiet,
            );
            if verdict.shown() {
                self.noticed.push(Noticed {
                    stream: line.feed.clone(),
                    text: line.text.clone(),
                    stat: verdict == hydra_lookout::Verdict::Stat,
                });
            }
        }
        lookout.save_now_and_then();
    }

    /// The readouts in this chunk that say exactly what they said last time.
    /// A readout arrives whole, with no prompt inside it, so a chunk's lines
    /// for one readout ARE its snapshot. Remembers the new snapshot for the
    /// ones that did change.
    fn unchanged_readouts(&mut self, held: &[&Held]) -> BTreeSet<String> {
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
        self.close(Chunk::default(), &[]);
    }
}
