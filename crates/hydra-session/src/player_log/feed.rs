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

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::time::{Duration, Instant};

use hydra_protocol::frame::Frame;

use hydra_model::state::combat::LineMark;

use super::links::{self, Does, LogLink};
use super::{COMMANDS, LogLine, MAIN, PlayerLog, READOUTS};
use crate::chunk_kinds::{self, Kind, Verdict};
use crate::stream_rules::{Compiled, Line, SortedLine, StreamRules};

/// The class the built-in stream rule gives every main-window line of a
/// chunk with fighting in it.
pub const COMBAT: &str = crate::stream_rules::COMBAT;

/// The style the game gives a room's description.
const ROOM_DESC: &str = "roomDesc";

/// The style the game gives a room's name.
const ROOM_NAME: &str = "roomName";

/// The part of a room's telling a line began as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RoomPart {
    /// Its name: `[Town Square]`.
    Name,
    /// Its description.
    Desc,
}

impl RoomPart {
    /// The part a line in `preset` begins, if it begins one.
    fn of(preset: Option<&str>) -> Option<Self> {
        match preset? {
            ROOM_NAME => Some(Self::Name),
            ROOM_DESC => Some(Self::Desc),
            _ => None,
        }
    }
}

/// Whether `text` is the line a room's telling ends on: its exits.
fn ends_a_room(text: &str) -> bool {
    let text = text.trim_start();
    text.starts_with("Obvious paths:") || text.starts_with("Obvious exits:")
}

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
    /// Whose attacks the combat reader found in it: `Some(true)`, one of
    /// the character's own; `Some(false)`, only others' -- a creature's,
    /// another player's; `None`, none.
    pub ours: Option<bool>,
}

/// What a closed chunk answered.
///
/// A chunk is the game's answer to one thing: the oldest command sent and
/// not yet answered, or something the game did on its own -- a creature
/// arriving, another player's swing, a spell wearing off. A command sent
/// while the one before is still unanswered is queued by the game, and its
/// answer comes in a chunk of its own after.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cause {
    /// A command, as it went to the game.
    Command {
        /// What was sent.
        text: String,
        /// The tag it is logged under, its sender after it: `cmd/lich`.
        feed: String,
    },
    /// The game's own: no command was waiting for an answer, the chunk
    /// said nothing in the main window, or the combat reader found only
    /// others' attacks in it.
    Game,
}

impl Cause {
    /// The command it was, when it was one: what was sent, and whether a
    /// script sent it.
    #[must_use]
    pub fn command(&self) -> Option<(&str, bool)> {
        match self {
            Self::Command { text, feed } => Some((
                text,
                super::sender(feed) == Some(crate::Origin::Lich.sender()),
            )),
            Self::Game => None,
        }
    }
}

/// A command sent and not yet answered.
#[derive(Debug)]
struct Awaiting {
    text: String,
    feed: String,
    sent: Instant,
}

/// The most commands kept waiting for their answers: a game queues no more
/// than a few.
const AWAITING_MOST: usize = 8;

/// How long a command waits for its answer before it is taken to have had
/// none: a command whose answer is a stream's alone, or one the game
/// dropped, must not be taken as the cause of what comes long after.
const AWAITING_FOR: Duration = Duration::from_secs(15);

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
    /// Whether the character's log is kept at all; unset, Hydra's own
    /// switch decides, which is on unless turned off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept: Option<bool>,
    /// Whether the character's sessions are recorded, the raw game stream
    /// to a `.bytes` file; unset, Hydra's own switch decides: on in a
    /// development build, off in a release, `HYDRA_RECORD` over either.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record_sessions: Option<bool>,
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
    /// The blank lines the game sent on its stream before it, since the
    /// last line with words there: written in front of it
    /// ([`super::writer::with_blanks`]).
    blanks: usize,
    /// The part of a room's telling it began as: the lookout leaves a
    /// description out.
    room: Option<RoomPart>,
}

/// `line` as the log takes it, sorted `to` a stream when it was: its
/// blank lines in front of its text, its links moved past them.
fn logged(line: Held, to: Option<String>) -> LogLine {
    let stream = match to {
        Some(to) => format!("{}/{to}", line.feed),
        None => line.feed,
    };
    let moved = line.blanks * super::writer::BLANK.len();
    let links = if moved == 0 {
        line.links
    } else {
        line.links
            .into_iter()
            .map(|link| LogLink {
                from: link.from + moved,
                to: link.to + moved,
                does: link.does,
            })
            .collect()
    };
    LogLine {
        at: line.at,
        stream,
        text: super::writer::with_blanks(line.blanks, &line.text),
        links,
    }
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
    /// Each stream's line under way, as text, its links, and the part of
    /// a room's telling it began as.
    unfinished: BTreeMap<String, (String, Vec<LogLink>, Option<RoomPart>)>,
    held: Vec<Held>,
    /// Each stream's blank lines since its last line with words: the next
    /// one carries them.
    blanks: BTreeMap<String, usize>,
    /// What each readout last wrote, so an unchanged rewrite is not written.
    written: BTreeMap<String, Vec<String>>,
    /// The lookout its lines are shown to, once the game has said whose.
    lookout: Option<Watched>,
    /// When the character became ready to play: until then, and for the
    /// lookout's quiet minute after, its lines are learned and not shown.
    ready: Option<std::time::Instant>,
    /// The lines the lookout found new since last taken.
    noticed: Vec<Noticed>,
    /// The commands sent and not yet answered, oldest first.
    awaiting: VecDeque<Awaiting>,
    /// What the chunk last closed answered.
    cause: Option<Cause>,
    /// The chunk kinds its game's chunks are counted in and judged by
    /// ([`crate::chunk_kinds`]); `None`, neither.
    kinds: Option<chunk_kinds::Shared>,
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
            blanks: BTreeMap::new(),
            written: BTreeMap::new(),
            lookout: None,
            ready: None,
            noticed: Vec::new(),
            awaiting: VecDeque::new(),
            cause: None,
            kinds: None,
        }
    }

    /// Count its chunks the readers know in `table`, and judge by it those
    /// they do not, from now on.
    pub fn learn_into(&mut self, table: chunk_kinds::Shared) {
        self.kinds = Some(table);
    }

    /// Whether its chunks are counted in a table of chunk kinds.
    pub(crate) const fn learning(&self) -> bool {
        self.kinds.is_some()
    }

    /// What the chunk last closed answered; `None` before one has.
    #[must_use]
    pub const fn cause(&self) -> Option<&Cause> {
        self.cause.as_ref()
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
                if line.is_empty() {
                    *room = RoomPart::of(text.style.preset.as_deref());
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
                    // The newline ending the line is its end, not a blank
                    // line after it; one between two is.
                    let mut pieces: Vec<&str> = whole.split('\n').collect();
                    if pieces.len() > 1 && pieces.last() == Some(&"") {
                        pieces.pop();
                    }
                    for (index, piece) in pieces.into_iter().enumerate() {
                        let piece_links = links::within(&links, (at, at + piece.len()));
                        self.linked(
                            &text.stream,
                            piece,
                            piece_links,
                            room.filter(|_| index == 0),
                        );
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
        self.linked(stream, text, Vec::new(), None);
    }

    /// [`Self::line`], with its links, and the part of a room's telling it
    /// began as. A blank line is counted for the next with words on its
    /// stream, not held.
    fn linked(&mut self, stream: &str, text: &str, links: Vec<LogLink>, room: Option<RoomPart>) {
        if text.trim().is_empty() {
            *self.blanks.entry(tag(stream).to_owned()).or_default() += 1;
        } else {
            self.hold(tag(stream), text, links, room);
        }
    }

    /// One command, as it went to the game, under who sent it: held for
    /// its chunk, and waiting for its answer. The client's own protocol
    /// commands (`_menu`) get no answer of their own and wait for none.
    pub fn command(&mut self, line: &str, origin: crate::Origin) {
        let text = line.trim_end_matches(['\r', '\n']);
        if text.is_empty() {
            return;
        }
        let feed = super::command_tag(origin);
        if !text.starts_with('_') {
            self.awaiting.push_back(Awaiting {
                text: text.to_owned(),
                feed: feed.clone(),
                sent: Instant::now(),
            });
            while self.awaiting.len() > AWAITING_MOST {
                self.awaiting.pop_front();
            }
        }
        self.hold(&feed, text, Vec::new(), None);
    }

    /// `lines`, left out of a fight told briefly and read as nothing,
    /// written in the log's stream of their own, to be looked at.
    pub fn left_over(&self, lines: &[String]) {
        let Some(log) = &self.log else {
            return;
        };
        for text in lines {
            log.record(LogLine {
                at: hydra_net::line_time(),
                stream: "brief/left_over".to_owned(),
                text: text.clone(),
                links: Vec::new(),
            });
        }
    }

    /// The chunk under way told briefly, as `facts` -- the combat reader's
    /// word on it -- tell of it ([`crate::brief`]): its main lines with
    /// words. `None` when there was no attack in it.
    #[must_use]
    pub fn brief(
        &self,
        facts: &[hydra_model::state::combat::ChunkFacts],
    ) -> Option<crate::brief::Brief> {
        let lines: Vec<(&str, &[LogLink])> = self
            .held
            .iter()
            .filter(|line| line.feed == MAIN && !line.text.trim().is_empty())
            .map(|line| (line.text.as_str(), line.links.as_slice()))
            .collect();
        crate::brief::Brief::of(&lines, facts)
    }

    /// The chunk under way, when it only prepares a spell, told as nothing.
    #[must_use]
    pub fn brief_prep(&self) -> Option<crate::brief::Brief> {
        let lines: Vec<(&str, &[LogLink])> = self
            .held
            .iter()
            .filter(|line| line.feed == MAIN && !line.text.trim().is_empty())
            .map(|line| (line.text.as_str(), line.links.as_slice()))
            .collect();
        crate::brief::Brief::of_prep(&lines)
    }

    /// What `held`, a chunk's lines, answered ([`Cause`]): the oldest
    /// command still waiting, taken, when the chunk said anything in the
    /// main window and its attacks, if any, are not only others'. An attack
    /// waiting (`rules`' attacks) is answered by a chunk with no attack in
    /// it only when the chunk speaks to the character -- `You cannot`,
    /// `...wait` --: a creature arriving between an attack and its answer is
    /// the game's own. A command that waited too long is let go first.
    fn cause_of(&mut self, held: &[Held], ours: Option<bool>, rules: &Compiled) -> Cause {
        let now = Instant::now();
        self.awaiting
            .retain(|waiting| now.saturating_duration_since(waiting.sent) < AWAITING_FOR);
        let mut main = held.iter().filter(|line| line.feed == MAIN);
        let answered = ours != Some(false)
            && main.clone().next().is_some()
            && (ours == Some(true)
                || self
                    .awaiting
                    .front()
                    .is_none_or(|waiting| !rules.rules().attacks(&waiting.text))
                || main.any(|line| to_the_character(&line.text)));
        match answered.then(|| self.awaiting.pop_front()).flatten() {
            Some(waiting) => Cause::Command {
                text: waiting.text,
                feed: waiting.feed,
            },
            None => Cause::Game,
        }
    }

    fn hold(&mut self, feed: &str, text: &str, links: Vec<LogLink>, room: Option<RoomPart>) {
        self.held.push(Held {
            at: hydra_net::line_time(),
            feed: feed.to_owned(),
            text: text.to_owned(),
            links,
            blanks: self.blanks.remove(feed).unwrap_or(0),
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
    /// The command the chunk answered ([`Cause`]) goes with it
    /// ([`crate::stream_rules::Rules::command`]), whichever chunk it was
    /// sent in; a stance or a target answered while a hostile creature is
    /// by takes the chunk as one with fighting in it. A command is logged
    /// as it was sent.
    pub fn close(&mut self, chunk: Chunk, marks: &[LineMark]) {
        let Chunk {
            fighting,
            hostile,
            looted,
            ours,
        } = chunk;
        let held = std::mem::take(&mut self.held);
        self.notice(&held);
        let rules = self.rules.current();
        let cause = self.cause_of(&held, ours, &rules);
        let (fighting, looted, likely) = self.kinds_of(&held, &cause, (fighting, looted), &rules);
        let set_up = hostile
            && cause
                .command()
                .is_some_and(|(text, _)| rules.rules().sets_up(text));
        let fought = fighting;
        let fighting = fighting || set_up;
        // The command it answered, sorted with it.
        if let Cause::Command { text, feed } = &cause
            && let Some(sorted) = rules.rules().command(&crate::stream_rules::Command {
                text,
                by_script: super::sender(feed) == Some(crate::Origin::Lich.sender()),
                fighting: fought,
                set_up,
                looted,
            })
        {
            self.sorted.push(SortedLine {
                stream: feed.clone(),
                text: text.clone(),
                to: sorted.to.to_owned(),
                copy: sorted.copy,
                kept: false,
            });
        }
        self.cause = Some(cause);
        // Each line sorted, written or not: the windows are told. A room
        // told in a fight's chunk -- a fear that made the character flee --
        // is copied wherever its lines go, never moved: the story keeps
        // where the character is.
        let mut kept = Vec::with_capacity(held.len());
        let mut in_room = false;
        for line in held {
            if line.feed == MAIN && line.room.is_some() {
                in_room = true;
            }
            let room_line = in_room && line.feed == MAIN;
            if room_line && ends_a_room(&line.text) {
                in_room = false;
            }
            // A command is sorted by who sent it, a readout is no line.
            let command = line.feed.starts_with(COMMANDS);
            let sortable = !command && !READOUTS.contains(&line.feed.as_str());
            let marked = || {
                let text = line.text.trim();
                marks.iter().any(|mark| mark.text.trim() == text)
            };
            // A command is sorted as its answer's, above.
            let sorted = sortable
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
                .filter(|sorted| sorted.to != line.feed);
            let stays = likely || (room_line && fighting);
            if let Some(sorted) = sorted {
                self.sorted.push(SortedLine {
                    stream: line.feed.clone(),
                    text: line.text.clone(),
                    to: sorted.to.to_owned(),
                    copy: sorted.copy || stays,
                    kept: stays,
                });
            }
            if self.log.is_some() && self.capture.wants(&line.feed) {
                let to = sorted.map(|sorted| sorted.to.to_owned());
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
            log.record(logged(line, to));
        }
    }

    /// What the chunk of `held`, which answered `cause`, was, once the
    /// chunk kinds have their word ([`crate::chunk_kinds`]): whether it had
    /// fighting in it, whether a creature was searched or skinned in it, and
    /// whether its lines are only likely so, and so copied rather than
    /// moved. A chunk the readers know -- a fight, a search or a skin, a
    /// room, the answer to a command that goes with neither -- is counted
    /// as what they know it to be; one they do not is judged by its
    /// sentences.
    fn kinds_of(
        &self,
        held: &[Held],
        cause: &Cause,
        (fighting, looted): (bool, bool),
        rules: &Compiled,
    ) -> (bool, bool, bool) {
        let unchanged = (fighting, looted, false);
        let Some(table) = &self.kinds else {
            return unchanged;
        };
        let sentences: Vec<String> = held
            .iter()
            .filter(|line| line.feed == MAIN)
            .map(|line| chunk_kinds::sentence(&line.text, &objects(&line.links)))
            .filter(|sentence| !sentence.is_empty())
            .collect();
        if sentences.is_empty() {
            return unchanged;
        }
        let room = held
            .iter()
            .any(|line| line.feed == MAIN && line.room.is_some());
        let known = if fighting {
            Some(Kind::Fight)
        } else if looted {
            Some(Kind::Loot)
        } else if room
            || cause
                .command()
                .is_some_and(|(text, _)| !rules.rules().goes_with_chunks(text))
        {
            Some(Kind::Other)
        } else {
            None
        };
        let mut table = chunk_kinds::lock(table);
        if let Some(kind) = known {
            table.learn(&sentences, kind);
            table.save_now_and_then();
            return unchanged;
        }
        match table.judge(&sentences) {
            Verdict::Move(Kind::Fight) => (true, looted, false),
            Verdict::Copy(Kind::Fight) => (true, looted, true),
            Verdict::Move(Kind::Loot) => (fighting, true, false),
            Verdict::Copy(Kind::Loot) => (fighting, true, true),
            Verdict::Move(Kind::Other) | Verdict::Copy(Kind::Other) | Verdict::Unknown => unchanged,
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
            let objects = objects(&line.links);
            let verdict = lookout.judge(
                &watched.who,
                &hydra_lookout::Line {
                    stream: &line.feed,
                    text: &line.text,
                    objects: &objects,
                    room: line.room == Some(RoomPart::Desc),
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

/// Whether `text`, a line of the game's, speaks to the character, as an
/// answer to its command does: `You cannot see that.`, `...wait 2
/// seconds.`, `What were you referring to?`.
fn to_the_character(text: &str) -> bool {
    let text = text.trim_start();
    [
        "You",
        "Your",
        "...wait",
        "Wait ",
        "What were you",
        "I could not",
    ]
    .iter()
    .any(|start| text.starts_with(start))
}

/// The game objects `links` name, where they sit in their line.
fn objects(links: &[LogLink]) -> Vec<hydra_lookout::Object> {
    links
        .iter()
        .filter_map(|link| match &link.does {
            Does::Object { noun, .. } => Some(hydra_lookout::Object {
                at: link.from..link.to,
                noun: noun.clone(),
            }),
            _ => None,
        })
        .collect()
}

impl Drop for Feed {
    /// A connection that ends mid-chunk still logs what it saw: the last lines
    /// before a drop are the ones a reader goes looking for.
    fn drop(&mut self) {
        self.close(Chunk::default(), &[]);
    }
}

#[cfg(test)]
mod tests;
