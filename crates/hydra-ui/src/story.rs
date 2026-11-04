//! One character's story as its window shows it: the game's lines, its
//! prompts and what was sent; each stream's own lines, for a widget of that
//! stream; and what Hydra says of the connection, for Hydra's own pane.
//!
//! Hydra's own news is never among the game's lines: its pane is an info
//! window into what Hydra is doing, and its errors.
//!
//! # Lines are assembled here, from the session's frames
//!
//! The parser gives one text frame per markup boundary and marks the last of
//! each wire line with `ends_line`; the frames are gathered per stream until
//! one ends the line, as the model gathers them (`hydra-model`'s `lines.rs`).
//!
//! # Where a stream's line goes
//!
//! Every line not on the main stream is kept on its own stream
//! ([`Streams`]), for a widget of it: that widget is the stream's window,
//! open. The story takes it too when the game sends it to the main window
//! while that window is closed, as the game declared with
//! `<streamWindow ifClosed= styleIfClosed=>`
//! ([`Windows::route`](hydra_model::state::stream_windows::Windows::route)):
//! into the story (`logons`, `death`), into the story in a style
//! (`thoughts`, `familiar`), or nowhere (`room`, `inv`, `speech`: panels, or
//! copies of what main already says). A story line of another stream is kept
//! as [`Shown::From`], so a play window with that stream's widget open leaves
//! it out of the story. The declarations are read off the frames as they
//! come, so a line is routed by what was declared before it.
//!
//! # Highlights
//!
//! Each line the game finishes, the story's and every stream's, is looked at
//! once by the character's highlights ([`Story::highlight_with`]) before
//! anything else takes it: painted, hidden, or calling for attention. A
//! banner is kept here for the window to show ([`Story::alerts_at`]); a
//! sound or a notification waits for whoever plays them
//! ([`Story::calls`]). Each highlight calls at most once in its cooldown.
//!
//! # A creature's own lines
//!
//! A line that is a creature's death, its spell coming, a special about to
//! land or its recovery, as the bestiary records them, takes that kind's
//! preset before the highlights see it ([`crate::creature_line`]), so the
//! theme colours it as it colours speech.
//!
//! # The combat reader's word
//!
//! When the game's prompt closes a chunk, the session says which of its
//! lines the combat reader found to be a flare, a status landing on the
//! character or a killing blow ([`Event::Marked`]); the story finds each
//! among the main lines it showed in that chunk, by its text, and gives it
//! the preset ([`crate::combat_line`]). The reader matched them once; the
//! story matches nothing again. In Lich's view the marks come before Lich's
//! copy of the chunk does, and each waits for its line.
//!
//! # The stream rules' word
//!
//! When the game's prompt closes a chunk, the session also says which of
//! its lines the stream rules sorted, and where to ([`Event::Sorted`]): the
//! story finds each among the lines it showed in that chunk, by its stream
//! and its text, and puts it in its stream. A line a rule moves leaves the
//! stream the game sent it to; one from the main stream stays in the story
//! as the stream's own ([`Shown::From`]), so a play window with a widget of
//! that stream leaves it out, and one without shows it where it was. A line
//! a rule copies stays where it was too. In Lich's view the word comes
//! before Lich's copy of the chunk does, and each waits for its line.
//!
//! A line of Lich's own, a script's words, comes in no chunk of the game's,
//! so no word comes for it: the story asks the rules itself as it places
//! the line ([`Story::sort_lich_by`]), passing over a rule that asks for
//! fighting, looting or a mark, which only a chunk can say.
//!
//! # The player's Lich
//!
//! While the player's Lich runs, the story shows one of two texts
//! ([`View`]), switched between as a toggle:
//!
//! - **Lich's** ([`View::Lich`], the default): what Lich shows a frontend,
//!   so its squelches hold and its scripts' words show. The game's own lines
//!   are still looked at, for the highlights' sounds, banners and
//!   notifications alone, so those answer the game whatever Lich hid.
//! - **The game's** ([`View::Game`]): the game's own text, and Lich's own
//!   lines beside it. A Lich that marks what it forwards (`--sentinel`) says
//!   which are its own; one that does not is guessed at: a line the game
//!   itself said lately is the game's, and is not shown twice.
//!
//! A Lich started late shows again the login it was handed; that is left
//! out, up to its prompt. Lich echoes its scripts' commands itself
//! (`[go2]>north`), so the story does not.
//!
//! # A chunk shown whole
//!
//! A story that holds chunks ([`Story::hold_chunks`]) keeps what the game
//! says out of [`Story::lines`] until its chunk is whole: in the game's
//! text, until the session says every word on it is in
//! ([`Event::ChunkDone`]); in Lich's, until Lich's prompt. So a window sees
//! a chunk once, already sorted and marked, its combat lines already where
//! they go. What is held is let go after [`HOLD_MOST`] with no word, and
//! before anything Hydra or the player puts in the story, so the order
//! holds.
//!
//! A chunk the stream rules put in combat, or in loot, takes its blank
//! lines and its prompt there too; moved, not copied, those leave the story as combat's
//! own ([`Shown::From`]), so a play window with a combat widget shows
//! nothing of the fight in the story.
//!
//! A command the stream rules sort goes the same way: a script's attack,
//! shown as Lich echoes it (`[bigshot]>fire #1160177756`), and a stance
//! typed with a creature by. The story keeps each echo and each line typed
//! for two chunks (`ECHOES_KEPT`), and the sort finds its own by who sent
//! it and its words.
//!
//! # Prompts
//!
//! The game sends a prompt with every chunk, one of effects alone among them.
//! A prompt is shown after the story has had a line with something to read,
//! or when it changed (`R>` to `>`), never twice in a row for nothing. A
//! blank line the game sent is its formatting and is shown; a line left
//! blank by a highlight hiding its words is not. The
//! live prompt drops its `R` once roundtime has
//! run out ([`Story::settle`]): the game sends no prompt when it ends.

pub mod fights;
mod scrollback;
mod stamp;
mod streams;

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::perf::Perf;

use hydra_model::GameState;
use hydra_model::state::stream_windows::{Destination, MAIN, Windows};
use hydra_protocol::Frame;
use hydra_protocol::runs::Run;
use hydra_session::lich::{Mark, View};
use hydra_session::player_log::feed::Noticed;
use hydra_session::stream_rules::{COMBAT, LOOT, SortedLine};
use hydra_session::{Event, Origin, State};

pub use scrollback::Scrollback;
pub use stamp::{Hours, Stamp};
pub use streams::{Kept, MAX_STREAM, STREAMS, Streams, own_streams};

use crate::run::{StyledRun, styled};

/// Lines a story keeps, newest last, unless its character's scrollback
/// says ([`Scrollback`]).
pub const MAX_STORY: usize = 1000;
/// Hydra's messages a story keeps for Hydra's own pane.
pub const MAX_SAID: usize = 200;
/// Banners shown at once, newest kept.
pub const MAX_ALERTS: usize = 5;
/// How long a banner is shown.
pub const ALERT_FOR: Duration = Duration::from_secs(10);
/// The game's lines kept to tell a Lich's copy by: to leave it out while it
/// marks nothing, and to time it.
const RECENT: usize = 200;
/// Lines shown and not yet painted, kept for timing: a story no window
/// paints keeps no more.
const UNPAINTED: usize = 2_000;

/// Each line of `unpainted` timed into `perf`, painted in a frame that
/// began at `began`, done `now`.
fn timed(
    unpainted: &mut Vec<(Instant, Instant, bool)>,
    perf: &mut Perf,
    began: Instant,
    now: Instant,
) {
    for (arrived, shown, reply) in unpainted.drain(..) {
        let took = now.saturating_duration_since(arrived);
        if reply {
            perf.screen.push(took);
        } else {
            perf.line.push(took);
            perf.feed.push(shown.saturating_duration_since(arrived));
            perf.wait.push(began.saturating_duration_since(shown));
        }
    }
}
/// How long a chunk is held for its word: a chunk no prompt closes, or
/// whose word never comes, is shown after this.
pub const HOLD_MOST: Duration = Duration::from_millis(250);
/// How long a typed line waits to be matched to its writing: one Lich
/// swallowed is let go.
const TYPED_FOR: Duration = Duration::from_secs(10);
/// The combat reader's marks waiting for Lich's copy of their lines: a mark
/// whose line Lich hid waits until a later one's line comes, and no more
/// than this many wait.
const AWAITED: usize = 32;

/// The most creatures' tag characters kept: the session says them again
/// before each line that links one.
const CREATURE_MARKS: usize = 1024;

/// A highlight's sound or notification, for whoever plays them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    /// The highlight's name.
    pub name: String,
    /// The sound to play: a file name in the sounds folder.
    pub sound: Option<String>,
    /// How loud, a percent of the window's volume; `None`, as loud.
    pub volume: Option<u8>,
    /// What the notification says.
    pub notify: Option<String>,
    /// What the banner on each phone paired for push says.
    pub push: Option<String>,
    /// The words spoken aloud.
    pub speak: Option<String>,
    /// The controller's rumble, by its pattern's name.
    pub rumble: Option<String>,
}

/// One line of the story.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    /// A line the game sent on the main stream.
    Game(Vec<StyledRun>),
    /// A line of another stream, which the game sends to the story while
    /// that stream's window is closed: kept apart from the story's own, so
    /// the story leaves it out while a widget of the stream is open.
    From(String, Vec<StyledRun>),
    /// A line written to the game, on the prompt it followed: `>look`.
    Typed {
        /// The prompt shown before it.
        prompt: String,
        /// What was sent.
        line: String,
    },
    /// The game's prompt: the end of what it said.
    Prompt(String),
    /// Lines were lost here: the window fell behind the session.
    Gap,
    /// One of Hydra's own messages: drawn in the story only while the
    /// window has no Hydra widget to show it.
    Hydra(String),
    /// Hydra's answer to something the player did -- a command typed --
    /// among the game's lines, as a script's own words are.
    Said(hydra_session::Notice),
    /// A picture a script placed in the text, between the lines around it:
    /// where it comes from is decided where it is drawn
    /// ([`crate::picture`]).
    Picture(hydra_protocol::frame::InlineImage),
    /// A line of the game's the story leaves out, its runs kept: one of a
    /// fight told briefly or hidden ([`fights`]). Drawn nowhere.
    Left(Vec<StyledRun>),
}

/// `line` as the game said it, whatever a Lich script wrote in: without the
/// tags such a script puts after a creature's name, ` (VEN)`, so the line
/// is still known for the game's.
fn untagged(line: &str) -> String {
    static TAG: std::sync::OnceLock<Option<regex::Regex>> = std::sync::OnceLock::new();
    let tag = TAG.get_or_init(|| regex::Regex::new(r" \([A-Z0-9/-]{1,8}\)").ok());
    tag.as_ref().map_or_else(
        || line.trim().to_owned(),
        |tag| tag.replace_all(line.trim(), "").into_owned(),
    )
}

/// What a window shows of one character's story.
#[derive(Debug, Default)]
pub struct Story {
    /// The story, oldest first, each line with when it arrived.
    pub lines: VecDeque<(Stamp, Shown)>,
    /// The most lines kept; [`MAX_STORY`] until its character's scrollback
    /// says.
    most: Option<usize>,
    /// Lines dropped from the front, ever: the first kept line's number.
    pub dropped: u64,
    /// Hydra's messages, oldest first, for Hydra's own pane.
    pub said: VecDeque<String>,
    /// Lines of the game's heard, ever: a tab not showing counts how many
    /// came since it last did.
    pub heard: u64,
    /// Hydra's messages told, ever, for the same.
    pub told: u64,
    /// Each stream's own lines, for a widget of it.
    pub streams: Streams,
    /// Each stream line heard since last taken, with its stream, for the
    /// merged history every character's feed fills ([`Self::take_merging`]).
    merging: Vec<(String, Vec<StyledRun>)>,
    /// The game's last answer to a menu asked for on this connection, and
    /// how many came before it, for a request to know one after it.
    pub menu: Option<(u64, hydra_protocol::frame::Menu)>,
    /// Each stream's line under way.
    unfinished: BTreeMap<String, Vec<Run>>,
    /// What each stream does while its window is closed, as declared.
    windows: Windows,
    /// The last prompt shown.
    prompt: Option<String>,
    /// The story has had a line with something to read since the last prompt.
    since_prompt: bool,
    /// The prompt that closed the last chunk, shown or not: what follows
    /// that chunk's lines in the combat stream.
    chunk_prompt: Option<String>,
    /// The story's number of the prompt the last chunk ended on, when it
    /// was shown.
    chunk_prompt_at: Option<u64>,
    /// The chunk under way's lines put in combat, or in loot, so far.
    in_combat: Option<InCombat>,
    /// While chunks are held until whole ([`Self::hold_chunks`]), what the
    /// chunk under way has shown so far.
    held: Option<Held>,
    /// The character's highlights.
    highlights: Option<Arc<crate::highlight::Matcher>>,
    /// The stream rules, which sort Lich's own lines as the story places
    /// them ([`Self::sort_lich_by`]); `None`, Lich's lines stay where they
    /// came.
    lich_rules: Option<hydra_session::stream_rules::StreamRules>,
    /// The rules sorting the frame being taken, while it is a line of
    /// Lich's own, a script's words, not Lich's copy of the game's: sorted
    /// as it is placed, since no chunk of the game's carries it. `None`
    /// for any other frame, and when there are no rules.
    sorting_lich: Option<Arc<hydra_session::stream_rules::Compiled>>,
    /// The game's main lines shown since the last prompt, each with its
    /// text and its number in the story: what the combat reader's marks for
    /// this chunk find their lines among ([`crate::combat_line`]).
    chunk_lines: Vec<(String, u64)>,
    /// The same for the chunk the last prompt closed, while its marks are
    /// awaited.
    closed_lines: Vec<(String, u64)>,
    /// In Lich's view, the marks whose lines Lich has not shown yet: its
    /// copy of a chunk comes after the game's prompt that closed it, and so
    /// after the marks. Oldest first, at most [`AWAITED`].
    awaited: VecDeque<hydra_model::state::combat::LineMark>,
    /// The game's lines of other streams placed since the last prompt, each
    /// with its stream, its text, and its number in the story when the
    /// story took it too: what the stream rules' word for this chunk finds
    /// its lines among.
    chunk_streamed: Vec<(String, String, Option<u64>)>,
    /// The same for the chunk the last prompt closed.
    closed_streamed: Vec<(String, String, Option<u64>)>,
    /// In Lich's view, the lines the stream rules sorted that Lich has not
    /// shown yet, as [`Self::awaited`] are. Oldest first, at most
    /// [`AWAITED`].
    awaited_sorts: VecDeque<SortedLine>,
    /// In Lich's view, the lines the lookout found new that Lich has not
    /// shown yet, each with whether the story marks it, as
    /// [`Self::awaited`] are. Oldest first, at most [`AWAITED`].
    awaited_lookout: VecDeque<(Noticed, bool)>,
    /// The commands shown lately, a script's echoed by Lich and the lines
    /// typed, for a sort of a command to find ([`Self::sort_command`]).
    /// Oldest first.
    echoes: VecDeque<Echo>,
    /// The game's main lines shown lately, each with its text and its
    /// number in the story, oldest first, at most [`RECENT_MAIN`]: what a
    /// fight told briefly finds its lines among.
    recent_main: VecDeque<(String, u64)>,
    /// In Lich's view, the fights told briefly whose lines Lich has not
    /// shown yet, each with the time on its prompt, oldest first, at most
    /// [`AWAITED`].
    awaited_briefs: VecDeque<(hydra_session::brief::Brief, Option<u64>)>,
    /// The time on the game's last prompt: a fight told briefly is that
    /// prompt's.
    game_prompt: Option<u64>,
    /// How fights are shown.
    fights: fights::Fights,
    /// The names of Hydra's other characters: a fight of theirs is a
    /// companion's.
    companions: Vec<String>,
    /// Answering a question Hydra asked quietly (`Event::Quiet`): the
    /// main window's lines, the line written and the prompt are left out.
    hushed: bool,
    /// In Lich's view, the main lines of a quiet answer, by their text,
    /// whose copies Lich has yet to show: left out as they come. Oldest
    /// first, at most [`AWAITED`].
    hushed_lines: VecDeque<String>,
    /// How container looks are sorted (`crate::sorter`); `None`, not.
    sorting: Option<crate::sorter::Sorted>,
    /// What the `<inv>` lines said around each item's name, for the look
    /// that follows them.
    listed: crate::sorter::Listed,
    /// When each highlight last called.
    called: HashMap<String, Instant>,
    /// How its creatures' tags look while `.targetid` shows them.
    tags: Option<hydra_model::targetid::Style>,
    /// Each creature's tag characters, by id, as the session said them; at
    /// most [`CREATURE_MARKS`], then begun again.
    creature_marks: HashMap<String, hydra_model::targetid::Mark>,
    /// The character as last seen, for the highlights' conditions.
    seen: Option<Arc<hydra_session::Snapshot>>,
    /// The flags the triggers set.
    pub flags: crate::condition::Flags,
    /// The custom statuses the triggers lit.
    pub statuses: crate::condition::Flags,
    /// The game commands the triggers sent and not yet taken.
    sends: Vec<String>,
    /// The pictures the highlights placed, each with its highlight's name,
    /// to follow the lines they found.
    pictures_due: Vec<(String, String)>,
    /// Each condition alone, watched for the moment it comes to hold.
    edges: HashMap<String, crate::condition::Edge>,
    /// The banners raised, oldest first, each with when.
    alerts: VecDeque<(Instant, String)>,
    /// Sounds and notifications not yet taken.
    calls: Vec<Call>,
    /// Timers of the player's own the highlights started or cleared, not
    /// yet taken.
    timers: Vec<crate::highlight::Timing>,
    /// The lines under way of the text not shown: the game's, in Lich's
    /// view, for the highlights' calls; Lich's own, in the game's.
    beside: BTreeMap<String, Vec<Run>>,
    /// The player's Lich, while it runs.
    lich: Option<LichShowing>,
    /// A Lich has ended and no other has begun: what it wrote that arrives
    /// late is not Lich running again.
    lich_ended: bool,
    /// Which text is shown while it runs.
    view: View,
    /// How quick the window is, stage by stage.
    pub perf: Perf,
    /// How quick a terminal is at the stages a screen's drawing takes:
    /// a line to the screen, its feed and wait, a reply to the screen, a
    /// paint and a frame. Kept apart from the window's.
    pub terminal: Perf,
    /// When what the session publishes next happened (`Event::Clock`).
    clock: Option<Instant>,
    /// The lines shown and not yet painted, each with when its bytes
    /// arrived, when it was shown, and whether it is a reply's.
    unpainted: Vec<(Instant, Instant, bool)>,
    /// The same, for a terminal to paint.
    unpainted_terminal: Vec<(Instant, Instant, bool)>,
    /// When each line typed and not yet written was typed, oldest first.
    typed: VecDeque<Instant>,
    /// When the player's last line was written, until the game answers.
    sent_at: Option<Instant>,
    /// When the game's answer arrived, until a line is shown after it.
    reply_at: Option<Instant>,
}

/// What the chunk under way has shown, held out of [`Story::lines`] until
/// it is whole.
#[derive(Debug, Default)]
struct Held {
    /// The lines, each with when it arrived.
    lines: VecDeque<(Stamp, Shown)>,
    /// When the oldest was held.
    since: Option<Instant>,
}

/// The chunks a command shown is kept for a sort to find it.
const ECHOES_KEPT: u8 = 2;

/// The most of the game's main lines kept for a fight told briefly to find
/// its lines among.
const RECENT_MAIN: usize = 256;

/// The time a prompt `frame` states.
fn prompt_time(frame: &Frame) -> Option<u64> {
    match frame {
        Frame::Prompt { time, .. } => time.parse().ok(),
        _ => None,
    }
}

/// The most commands kept for a sort to find.
const ECHOES_MOST: usize = 16;

/// A command shown in the story.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Echo {
    /// The story's number of its line.
    number: u64,
    /// Who sent it, as the player log's tag says: `lich`, `player`.
    sender: &'static str,
    /// What was sent.
    text: String,
    /// The chunks done since it was shown.
    age: u8,
}

/// The command a line of Lich's echoes, `[bigshot]>fire #1160177756`: what
/// follows the script's name, which may name its folder
/// (`[custom/volley]>weapon volley`).
fn script_echo(text: &str) -> Option<&str> {
    let (name, command) = text.strip_prefix('[')?.split_once("]>")?;
    let named = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '/'));
    named.then(|| command.trim())
}

/// A chunk's lines put in combat so far.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct InCombat {
    /// The story's number of the last.
    last: u64,
    /// Moved out of the story, not copied.
    moved: bool,
    /// The stream: combat or loot.
    stream: &'static str,
}

/// `stream` when it is one a chunk goes to whole, its blanks and prompt
/// with it: combat, loot.
fn chunk_stream(stream: &str) -> Option<&'static str> {
    [COMBAT, LOOT].into_iter().find(|whole| *whole == stream)
}

/// The player's Lich, as the story keeps it.
#[derive(Debug, Default)]
struct LichShowing {
    /// What it shows is the login it was handed, up to its prompt.
    skip: bool,
    /// The game's latest lines Lich has not yet been seen to pass on: as
    /// text, when their bytes arrived, and the line itself with its
    /// stream, newest last.
    recent: VecDeque<Heard>,
}

/// One line the game said while Lich's text was shown.
#[derive(Debug, Clone)]
struct Heard {
    text: String,
    at: Instant,
    stream: String,
    line: Vec<StyledRun>,
    /// Shown as it came, the game's view being on: not shown again.
    shown: bool,
}

impl LichShowing {
    /// The game said `line` on `stream`, its bytes arriving `at`; `shown`
    /// when the story showed it then.
    fn heard(&mut self, stream: &str, line: &[StyledRun], at: Instant, shown: bool) {
        self.recent.push_back(Heard {
            text: plain(line),
            at,
            stream: stream.to_owned(),
            line: line.to_vec(),
            shown,
        });
        while self.recent.len() > RECENT {
            self.recent.pop_front();
        }
    }

    /// Whether Lich's line `text` is a copy of one the game said, and when
    /// that arrived: once each.
    ///
    /// Lich passes the game's lines on in the order they came, so those
    /// older than the one matched, still unmatched, are lines it hid or
    /// changed: let go, so a later copy of one is not timed from it (the
    /// author's Lich read 620 ms until restarted, and 14 ms after).
    fn forwarded(&mut self, text: &str) -> Option<Instant> {
        let at = self.recent.iter().position(|heard| heard.text == text)?;
        self.recent.drain(..=at).next_back().map(|heard| heard.at)
    }
}

/// What the story does with a frame, by whose it is and what is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    /// The game's, shown: looked at and called for.
    Shown,
    /// The game's, while Lich's text is shown: called for, never shown.
    Calls,
    /// Lich's, while its text is shown: looked at, never called for.
    Look,
    /// Lich's own line beside the game's: shown, never called for.
    Own,
    /// A line of Lich's that may be its own or the game's: shown unless the
    /// game said it lately.
    Guess,
}

impl Role {
    /// Whether its lines are the ones shown, rather than [`Story::beside`].
    const fn shown(self) -> bool {
        matches!(self, Self::Shown | Self::Look)
    }

    /// Whether it is the game's own frame.
    const fn games(self) -> bool {
        matches!(self, Self::Shown | Self::Calls)
    }
}

/// A line's text, as its runs spell it.
fn plain(runs: &[StyledRun]) -> String {
    runs.iter()
        .map(|run| run.text.as_str())
        .collect::<String>()
        .trim()
        .to_owned()
}

impl Story {
    /// Look at each line from now with `highlights`; `None`, none.
    pub fn highlight_with(&mut self, highlights: Option<Arc<crate::highlight::Matcher>>) {
        self.highlights = highlights.filter(|matcher| !matcher.is_empty());
    }

    /// Sort each of Lich's own lines from now by `rules` as it is placed,
    /// as the session sorts the game's; `None`, leave them where they came.
    /// A rule that asks whether there was fighting, looting or a mark is
    /// passed over: a script's line comes in no chunk of the game's.
    pub fn sort_lich_by(&mut self, rules: Option<hydra_session::stream_rules::StreamRules>) {
        self.lich_rules = rules;
    }

    /// Sort each container look from now as `sorting` says
    /// ([`crate::sorter::Sorting::sorted`]); `None`, show it as it came.
    pub const fn sort_looks(&mut self, sorting: Option<crate::sorter::Sorted>) {
        self.sorting = sorting;
    }

    /// The character as it now is, `snapshot`: the highlights' conditions
    /// read it, and each condition alone that has come to hold acts.
    pub fn see(&mut self, snapshot: Arc<hydra_session::Snapshot>) {
        self.see_at(snapshot, Instant::now());
    }

    /// [`Self::see`] at `now`.
    pub fn see_at(&mut self, snapshot: Arc<hydra_session::Snapshot>, now: Instant) {
        self.seen = Some(snapshot);
        let Some(highlights) = self.highlights.clone() else {
            return;
        };
        let rising = {
            let Some(world) = self.world() else {
                return;
            };
            highlights
                .conditions(&world)
                .map(|(name, holds, rearm)| (name.to_owned(), holds, rearm))
                .collect::<Vec<_>>()
        };
        let rising: Vec<String> = rising
            .into_iter()
            .filter(|(name, holds, rearm)| {
                self.edges
                    .entry(name.clone())
                    .or_default()
                    .observe(*holds, now, *rearm)
            })
            .map(|(name, ..)| name)
            .collect();
        let fired = rising
            .iter()
            .filter_map(|name| highlights.fired_alone(name))
            .collect();
        self.attend(fired);
        self.place_pictures();
    }

    /// The world the highlights' conditions read: the character as last
    /// seen, the flags, the time.
    #[must_use]
    pub fn world(&self) -> Option<crate::condition::World<'_>> {
        let seen = self.seen.as_ref()?;
        Some(crate::condition::World {
            state: &seen.state,
            flags: &self.flags,
            statuses: &self.statuses,
            unix: jiff::Timestamp::now().as_second(),
        })
    }

    /// What the highlights make of `line`, as the character now is.
    fn respond(
        &self,
        highlights: &crate::highlight::Matcher,
        line: &[StyledRun],
    ) -> crate::highlight::Response {
        let world = self.world();
        // Counted on its own: each highlight's pattern keeps memory.
        hydra_mem::part(hydra_mem::Part::Highlights, || {
            highlights.respond_in(line, world.as_ref())
        })
    }

    /// A banner shown as a highlight's is, saying `text`: what Hydra calls
    /// the player's attention to without a highlight, such as an Ebon Gate
    /// merchant opening.
    pub fn alert(&mut self, text: String) {
        self.alert_at(Instant::now(), text);
    }

    /// A banner from `at`, saying `text`: the newest [`MAX_ALERTS`] kept.
    fn alert_at(&mut self, at: Instant, text: String) {
        self.alerts.push_back((at, text));
        while self.alerts.len() > MAX_ALERTS {
            self.alerts.pop_front();
        }
    }

    /// The banners still shown at `now`, oldest first.
    #[must_use]
    pub fn alerts_at(&self, now: Instant) -> Vec<(Instant, &str)> {
        self.alerts_within(now, ALERT_FOR)
    }

    /// The banners still shown at `now` when each lasts `lasting`, oldest
    /// first.
    #[must_use]
    pub fn alerts_within(&self, now: Instant, lasting: Duration) -> Vec<(Instant, &str)> {
        self.alerts
            .iter()
            .filter(|(at, _)| now.saturating_duration_since(*at) < lasting)
            .map(|(at, text)| (*at, text.as_str()))
            .collect()
    }

    /// The game commands the triggers sent since last taken.
    pub fn sends(&mut self) -> Vec<String> {
        std::mem::take(&mut self.sends)
    }

    /// `commands` a trigger sends: none while the character is not yet
    /// ready to play, as when the game is still logging it in. Each
    /// trigger's cooldown is the pace of its sends.
    fn send(&mut self, commands: Vec<String>) {
        let ready = self
            .seen
            .as_ref()
            .is_some_and(|seen| seen.lifecycle == State::Ready);
        if ready {
            self.sends.extend(commands);
        }
    }

    /// The sounds and notifications called for since last taken.
    pub fn calls(&mut self) -> Vec<Call> {
        std::mem::take(&mut self.calls)
    }

    /// The timers the highlights started or cleared since last taken.
    pub fn timers(&mut self) -> Vec<crate::highlight::Timing> {
        std::mem::take(&mut self.timers)
    }

    /// What highlights that found something call for, each once in its
    /// cooldown.
    fn attend(&mut self, fired: Vec<crate::highlight::Fired>) {
        let now = Instant::now();
        let clock = self
            .seen
            .as_ref()
            .and_then(|seen| seen.state.game_time_now());
        for fired in fired {
            // A flag or a status is set at every find, its cooldown aside.
            for (mark, kept) in [
                (&fired.flag, &mut self.flags),
                (&fired.status, &mut self.statuses),
            ] {
                let Some(mark) = mark else {
                    continue;
                };
                if mark.clears() {
                    kept.clear(mark.name());
                } else {
                    match (mark.seconds(), clock) {
                        // Timed, with no clock yet to time it by: not set.
                        // Set until cleared, it would stay for ever; and a
                        // flag's time is not read before the clock is.
                        (Some(_), None) => {}
                        (Some(seconds), Some(clock)) => {
                            kept.set(mark.name(), Some(clock.saturating_add(seconds)));
                        }
                        (None, _) => kept.set(mark.name(), None),
                    }
                }
            }
            let waiting = self
                .called
                .get(&fired.name)
                .is_some_and(|at| now.saturating_duration_since(*at) < fired.cooldown);
            if waiting {
                continue;
            }
            self.called.insert(fired.name.clone(), now);
            // A send shares its highlight's cooldown with what it calls for.
            self.send(fired.send.clone());
            if let Some(alert) = fired.alert {
                self.alert_at(now, alert);
            }
            if let Some(timing) = fired.timer {
                self.timers.push(timing);
            }
            if let Some(picture) = fired.picture {
                self.pictures_due.push((fired.name.clone(), picture));
            }
            if fired.sound.is_some()
                || fired.notify.is_some()
                || fired.push.is_some()
                || fired.speak.is_some()
                || fired.rumble.is_some()
            {
                self.calls.push(Call {
                    name: fired.name,
                    sound: fired.sound,
                    volume: fired.volume,
                    notify: fired.notify,
                    push: fired.push,
                    speak: fired.speak,
                    rumble: fired.rumble,
                });
            }
        }
    }

    /// Which text is shown while the player's Lich runs.
    #[must_use]
    pub const fn view(&self) -> View {
        self.view
    }

    /// Whether Lich's text is the one shown.
    fn lichs_view(&self) -> bool {
        self.lich.is_some() && self.view == View::Lich
    }

    /// Whether the player's Lich runs, as the story last heard.
    #[must_use]
    pub const fn lich_running(&self) -> bool {
        self.lich.is_some()
    }

    /// A line was typed at `at`, to be timed to its writing.
    pub fn typing(&mut self, at: Instant) {
        self.perf.typed += 1;
        self.typed
            .retain(|typed| at.saturating_duration_since(*typed) < TYPED_FOR);
        self.typed.push_back(at);
    }

    /// A window painted the story in a frame that began at `began`, done
    /// `now`: each line shown since is timed.
    pub fn painted(&mut self, began: Instant, now: Instant) {
        timed(&mut self.unpainted, &mut self.perf, began, now);
    }

    /// A terminal painted the story in a frame that began at `began`, done
    /// `now`: each line shown since is timed, as the terminal's.
    pub fn painted_in_terminal(&mut self, began: Instant, now: Instant) {
        timed(&mut self.unpainted_terminal, &mut self.terminal, began, now);
    }

    /// A line is shown whose bytes arrived `arrived`: timed once painted.
    fn paint_later(&mut self, arrived: Option<Instant>) {
        let now = Instant::now();
        let mut shown = Vec::with_capacity(2);
        // The reply's own line, or a later one: in Lich's view, Lich's copy
        // of it, never of a line older than the reply.
        if let Some(reply) = self.reply_at
            && arrived.is_some_and(|arrived| arrived >= reply)
        {
            self.reply_at = None;
            shown.push((reply, now, true));
        }
        if let Some(arrived) = arrived {
            shown.push((arrived, now, false));
        }
        for queue in [&mut self.unpainted, &mut self.unpainted_terminal] {
            if queue.len() < UNPAINTED {
                queue.extend_from_slice(&shown);
            }
        }
    }

    /// Take in one event the session published.
    pub fn hear(&mut self, event: &Event) {
        match event {
            Event::Clock(at) => self.clock = Some(*at),
            Event::CreatureMark { exist, mark } => self.creature_marked(exist, *mark),
            Event::Frame(frame) => {
                if let Some(time) = prompt_time(frame) {
                    self.game_prompt = Some(time);
                }
                self.listed.hear(frame);
                if let (Some(sent), Some(at)) = (self.sent_at, self.clock)
                    && at > sent
                {
                    self.sent_at = None;
                    self.perf.reply.push(at - sent);
                    self.reply_at = Some(at);
                }
                let role = if self.lichs_view() {
                    Role::Calls
                } else {
                    Role::Shown
                };
                self.take(frame, role);
            }
            Event::Prompt(text) => {
                self.chunk_prompt = Some(text.clone());
                self.closed_lines = std::mem::take(&mut self.chunk_lines);
                self.closed_streamed = std::mem::take(&mut self.chunk_streamed);
                if !self.lichs_view() && !self.hushed {
                    self.prompted(text);
                }
            }
            Event::Quiet(on) => self.hushed = *on,
            // In Lich's view the chunk is whole at Lich's prompt.
            Event::ChunkDone => self.chunk_done(),
            Event::Marked(marks) => self.marked(marks),
            Event::Sorted(lines) => self.sorted(lines),
            Event::Brief(brief) => self.briefed(brief),
            Event::Lookout { lines, mark } => self.lookout(lines, *mark),
            Event::LichShown { frame, mark } => self.lich_shown(frame, *mark),
            Event::LichBegun { login } => {
                self.lich = Some(LichShowing {
                    skip: *login,
                    ..LichShowing::default()
                });
                self.lich_ended = false;
                self.switched();
            }
            Event::LichEnded => {
                let unseen = self.lich.take().map(|lich| lich.recent);
                self.lich_ended = true;
                self.switched();
                // What the game said that Lich never passed on -- all of
                // it, when Lich failed part-way -- and that was not shown as
                // it came, in whichever view, is shown now.
                for heard in unseen.into_iter().flatten().filter(|heard| !heard.shown) {
                    self.show_unseen(&heard.stream, heard.line);
                }
            }
            Event::LichView(view) => {
                if *view != self.view {
                    self.view = *view;
                    self.switched();
                }
            }
            // The facts whole are a recorder's; the story has its marks. And
            // Lich echoes its scripts' commands itself: `[go2]>north`.
            Event::Combat(_)
            | Event::Loot(_)
            | Event::Sent {
                origin: Origin::Lich,
                ..
            } => {}
            // The client's own protocol commands (`_menu`, `_drag`) are not
            // the player's words, and Wrayth does not echo them.
            Event::Sent { line, origin, .. } if !line.starts_with('_') && !self.hushed => {
                // The typing timed is the player's: a trigger's or a walk's
                // line was never typed, and would take a typed line's turn.
                if *origin == Origin::Player
                    && let Some(typed) = self.typed.pop_front()
                {
                    let at = self.clock.unwrap_or_else(Instant::now);
                    self.perf.sent.push(at.saturating_duration_since(typed));
                    self.sent_at = Some(at);
                }
                self.sent(line, origin.sender());
            }
            Event::Claimed(line) => {
                // Typed, and never written: not timed.
                self.typed.pop_front();
                self.sent(line, Origin::Player.sender());
            }
            Event::Notice(notice) => self.said(notice),
            Event::Sent { .. } | Event::StateChanged(_) => {
                if let Event::StateChanged(state) = event {
                    // A connection begun or lost ends a quiet answer under
                    // way.
                    self.hushed = false;
                    self.hushed_lines.clear();
                    self.release();
                    self.changed(*state);
                }
            }
            Event::ConnectFailed {
                attempt,
                delay,
                detail,
            } => self.tell(&format!(
                "{detail}; try {} in {:.1}s.",
                attempt + 1,
                delay.as_secs_f64()
            )),
        }
    }

    /// What is shown changed: a line under way of either text is dropped,
    /// never finished by the other's.
    fn switched(&mut self) {
        self.release();
        self.in_combat = None;
        self.echoes.clear();
        self.unfinished.clear();
        self.beside.clear();
        self.awaited.clear();
        self.awaited_sorts.clear();
        self.awaited_lookout.clear();
        self.hushed_lines.clear();
    }

    /// A frame of what the player's Lich shows, and whose line it was.
    fn lich_shown(&mut self, frame: &Frame, mark: Mark) {
        // Written by a Lich that has since ended, and arriving after it.
        if self.lich.is_none() && self.lich_ended {
            return;
        }
        let lich = self.lich.get_or_insert_with(LichShowing::default);
        if lich.skip {
            // The login it was handed, which the story showed once already.
            lich.skip = !matches!(frame, Frame::Prompt { .. });
            return;
        }
        match self.view {
            View::Lich => {
                // Lich's own line, which the rules sort as it is placed;
                // one it may have copied waits for the session's word.
                self.sorting_lich = (mark == Mark::Lich)
                    .then(|| {
                        self.lich_rules
                            .as_ref()
                            .map(hydra_session::stream_rules::StreamRules::current)
                    })
                    .flatten();
                self.take(frame, Role::Look);
                self.sorting_lich = None;
                if let Frame::Prompt { text, .. } = frame {
                    self.prompted(text);
                    self.combat_done(text);
                    self.brief_awaited(prompt_time(frame));
                    self.release();
                }
            }
            View::Game => {
                let role = match mark {
                    Mark::Game => return,
                    Mark::Lich => Role::Own,
                    Mark::Unsure => Role::Guess,
                };
                if matches!(
                    frame,
                    Frame::Text(_) | Frame::ClearStream { .. } | Frame::InlineImage(_)
                ) {
                    // Shown here only when Lich's own: a guess the game
                    // said lately is left out as it is taken.
                    self.sorting_lich = self
                        .lich_rules
                        .as_ref()
                        .map(hydra_session::stream_rules::StreamRules::current);
                    self.take(frame, role);
                    self.sorting_lich = None;
                }
            }
        }
    }

    fn changed(&mut self, state: State) {
        match state {
            State::Reconnecting => {
                // A line under way never finishes on another connection, and
                // a menu was this connection's.
                self.unfinished.clear();
                self.menu = None;
                self.tell("The connection dropped; reconnecting.");
            }
            State::Closed => self.tell("The session has ended."),
            State::Connecting | State::Syncing | State::Ready => {}
        }
    }

    /// Events were lost: mark the place, once.
    pub fn missed(&mut self) {
        self.perf.gaps += 1;
        self.release();
        if self.lines.back().map(|(_, shown)| shown) != Some(&Shown::Gap) {
            self.push(Shown::Gap);
        }
    }

    /// The live prompt as the clock has it now: `R>` becomes `>` once
    /// `state`'s roundtime has run out. Only `R`: the other letters end with
    /// an action, and an action brings a prompt. The scrollback's prompts
    /// stay as printed, each true when it was; an unknown clock changes
    /// nothing.
    pub fn settle(&mut self, state: &GameState) {
        if state.in_roundtime() != Some(false) {
            return;
        }
        let last = match self.held.as_mut() {
            Some(held) if !held.lines.is_empty() => held.lines.back_mut(),
            _ => self.lines.back_mut(),
        };
        let Some((_, Shown::Prompt(text))) = last else {
            return;
        };
        if !text.contains('R') {
            return;
        }
        *text = text.replacen('R', "", 1);
        self.prompt = Some(text.clone());
    }

    /// Hydra says `text`: in its own pane, and in the story where it was
    /// said, for a window without that pane.
    pub fn tell(&mut self, text: &str) {
        self.push(Shown::Hydra(text.to_owned()));
        self.said.push_back(text.to_owned());
        self.told += 1;
        while self.said.len() > MAX_SAID {
            self.said.pop_front();
        }
    }

    /// Hydra said `notice`: an answer among the game's lines, its own news
    /// in its pane; one for whoever chases a fault, nowhere.
    fn said(&mut self, notice: &hydra_session::Notice) {
        if notice.kind == hydra_session::NoticeKind::Debug {
            return;
        }
        if notice.answer {
            self.push(Shown::Said(notice.clone()));
            return;
        }
        for line in notice.lines() {
            self.tell(line);
        }
    }

    /// A frame of either text, as `role` says.
    fn take(&mut self, frame: &Frame, role: Role) {
        match frame {
            Frame::Text(text) => {
                let lines = if role.shown() {
                    &mut self.unfinished
                } else {
                    &mut self.beside
                };
                let line = lines.entry(text.stream.clone()).or_default();
                line.push(text.as_run());
                if text.ends_line {
                    let runs = std::mem::take(line);
                    self.finished(&text.stream, &runs, role);
                }
            }
            // Declared whatever text is shown: the windows must be known
            // when the other text is shown again.
            Frame::StreamWindow { id, attrs, .. } => {
                self.windows.declare(id, attrs);
            }
            Frame::ClearStream { id, .. } => {
                if role.shown() {
                    self.unfinished.remove(id);
                } else {
                    self.beside.remove(id);
                }
            }
            // The game's copy is left out while Lich's text is shown: Lich's
            // own shows it.
            Frame::InlineImage(picture) if role != Role::Calls => self.pictured(picture, role),
            // The answer to Hydra's own request, which only the game gives.
            Frame::MenuResponse(menu) if role.games() => {
                let count = self.menu.as_ref().map_or(0, |(count, _)| count + 1);
                self.menu = Some((count, menu.clone()));
            }
            _ => {}
        }
    }

    /// A whole line on `stream`: kept on its stream, and into the story as
    /// its stream declared, one story line for each line of its text; or,
    /// as `role` says, only called for, or left out.
    fn finished(&mut self, stream: &str, runs: &[Run], role: Role) {
        let mut styled = styled(runs);
        // A `:shortcode:` typed by a player is shown as its emoji.
        for run in &mut styled {
            if let Some(expanded) = crate::emoji::expanded(&run.text) {
                run.text = expanded;
            }
        }
        let mut lines = split_lines(styled);
        if is_main(stream) && self.hush(&mut lines, role) {
            return;
        }
        // When the bytes of what is shown arrived: the game's own, or, for
        // Lich's copy of a game line, the game's that it copies.
        let mut arrived = role.games().then_some(self.clock).flatten();
        if let Some(lich) = self.lich.as_mut() {
            match role {
                Role::Shown | Role::Calls => {
                    let at = self.clock.unwrap_or_else(Instant::now);
                    for line in &lines {
                        lich.heard(stream, line, at, role == Role::Shown);
                    }
                }
                Role::Guess => lines.retain(|line| lich.forwarded(&plain(line)).is_none()),
                Role::Look => {
                    if let Some(line) = lines.first()
                        && let Some(at) = lich.forwarded(&plain(line))
                    {
                        self.perf.lich.push(at.elapsed());
                        arrived = Some(at);
                    }
                }
                Role::Own => {}
            }
        }
        let heard = lines.len() as u64;
        if role.games() {
            self.perf.game_lines += heard;
        } else {
            self.perf.lich_lines += heard;
        }
        if role == Role::Calls {
            if let Some(highlights) = self.highlights.clone() {
                for line in &lines {
                    let fired = self.respond(&highlights, line).fired;
                    self.attend(fired);
                }
            }
            self.place_pictures();
            return;
        }
        if matches!(role, Role::Own | Role::Guess) {
            lines.retain(|line| visible(line));
        }
        // A creature's own lines -- its death, a spell coming -- and a
        // channel's take their preset before the highlights paint over them.
        for line in &mut lines {
            crate::creature_line::mark(line);
            crate::channel_line::mark(line);
        }
        // Each line with the words it came with, which the session's word
        // on the chunk names it by, whatever a highlight makes of it.
        let mut lines: Vec<(String, Vec<StyledRun>)> =
            lines.into_iter().map(|line| (plain(&line), line)).collect();
        if let Some(highlights) = self.highlights.clone() {
            let mut kept = Vec::with_capacity(lines.len());
            for (text, line) in lines {
                let had_words = visible(&line);
                let response = self.respond(&highlights, &line);
                if role == Role::Shown {
                    self.attend(response.fired);
                }
                // Squelched, or left blank by what a highlight hid: a blank
                // the game sent is formatting and stays, one Hydra made is
                // not.
                if response.squelched || (had_words && !visible(&response.runs)) {
                    continue;
                }
                kept.push((text, response.runs));
            }
            lines = kept;
        }
        // A container look shown sorted, once the highlights have seen it
        // as the game sent it: its first line keeps the words it came with.
        if let Some(sorted) = self.sorting
            && is_main(stream)
        {
            lines = lines
                .into_iter()
                .flat_map(|(text, line)| {
                    let pieces = crate::sorter::sort(
                        &line,
                        sorted.layout.width(),
                        sorted.long_names.then_some(&self.listed),
                    )
                    .unwrap_or_else(|| vec![line]);
                    pieces.into_iter().enumerate().map(move |(at, piece)| {
                        (if at == 0 { text.clone() } else { String::new() }, piece)
                    })
                })
                .collect();
        }
        self.place(stream, lines, arrived);
        self.place_pictures();
    }

    /// `lines` of the main window, left out when they answer a question
    /// Hydra asked quietly: the game's while the answer comes, kept in
    /// Lich's view to know Lich's copies of them, and those copies as they
    /// come. Whether none is left.
    fn hush(&mut self, lines: &mut Vec<Vec<StyledRun>>, role: Role) -> bool {
        if role.games() && self.hushed {
            if self.lich.is_some() {
                for line in lines.iter() {
                    if self.hushed_lines.len() == AWAITED {
                        self.hushed_lines.pop_front();
                    }
                    self.hushed_lines.push_back(plain(line).trim().to_owned());
                }
            }
            return true;
        }
        if matches!(role, Role::Look | Role::Guess) && !self.hushed_lines.is_empty() {
            lines.retain(|line| {
                let text = plain(line);
                let text = text.trim();
                match self.hushed_lines.iter().position(|hushed| hushed == text) {
                    Some(at) => {
                        self.hushed_lines.remove(at);
                        false
                    }
                    None => true,
                }
            });
            return lines.is_empty();
        }
        false
    }

    /// The pictures the highlights placed since, each after the lines it
    /// found: in the story, named by its highlight.
    fn place_pictures(&mut self) {
        for (name, src) in std::mem::take(&mut self.pictures_due) {
            self.since_prompt = true;
            self.show(Shown::Picture(hydra_protocol::frame::InlineImage {
                stream: String::new(),
                src,
                alt: Some(name),
                width: None,
                height: None,
                attrs: Vec::new(),
            }));
            self.heard += 1;
        }
    }

    /// A picture placed in its stream: the line under way there ends before
    /// it, and it is shown in the story, between that line and the next,
    /// unless its stream goes nowhere. A stream's own widget shows text
    /// alone.
    fn pictured(&mut self, picture: &hydra_protocol::frame::InlineImage, role: Role) {
        let lines = if role.shown() {
            &mut self.unfinished
        } else {
            &mut self.beside
        };
        if let Some(runs) = lines.remove(&picture.stream)
            && !runs.is_empty()
        {
            self.finished(&picture.stream, &runs, role);
        }
        if matches!(
            self.windows.route(&picture.stream, &|_| false),
            Destination::Dropped
        ) {
            return;
        }
        self.since_prompt = true;
        self.show(Shown::Picture(picture.clone()));
        self.heard += 1;
    }

    /// The stream lines heard since this was last called, each with its
    /// stream: what the merged history is offered.
    pub fn take_merging(&mut self) -> Vec<(String, Vec<StyledRun>)> {
        std::mem::take(&mut self.merging)
    }

    /// Lines of `stream`, as the highlights left them, each with the words
    /// it came with, put where the stream goes: on its stream, and into the
    /// story as its window declared; and where the stream rules put each,
    /// when their word waits for it.
    fn place(
        &mut self,
        stream: &str,
        lines: Vec<(String, Vec<StyledRun>)>,
        arrived: Option<Instant>,
    ) {
        let main = is_main(stream);
        let route = self.windows.route(stream, &|_| false);
        let style = match &route {
            Destination::MainStyled(style) => Some(style.clone()),
            _ => None,
        };
        let mut shown = false;
        for (text, mut runs) in lines {
            let sort = self
                .awaited_sort_for(stream, &text)
                .or_else(|| self.lich_sort_for(stream, &text));
            // A line a mark has taken is not looked for again: a flare's
            // line comes word for word chunk after chunk.
            let marked = main
                && self.awaited_for(&text).is_some_and(|mark| {
                    crate::combat_line::mark(&mut runs, &mark.kind);
                    true
                });
            if let Some((noticed, mark)) = self.awaited_lookout_for(stream, &text) {
                let copy = lookout_copy(&runs, noticed.stat);
                if main && (mark || noticed.stat) {
                    crate::lookout_line::mark(&mut runs);
                }
                self.put_in_stream(crate::lookout_line::STREAM, copy);
            }
            let copy = sort.as_ref().map(|sort| self.copies(sort));
            let stays = copy.is_none_or(|copy| copy);
            if !main && stays {
                self.put_in_stream(stream, runs.clone());
            }
            if let Some(sort) = &sort {
                if main && let Some(whole) = chunk_stream(&sort.to) {
                    let number = self.next_number();
                    self.put_in_combat(whole, number, !stays);
                }
                self.put_in_stream(&sort.to, runs.clone());
            }
            if matches!(route, Destination::Dropped) {
                if !main {
                    self.chunk_streamed.push((stream.to_owned(), text, None));
                }
                continue;
            }
            shown = true;
            self.since_prompt |= visible(&runs);
            if let Some(style) = &style {
                for run in runs.iter_mut().filter(|run| run.preset.is_none()) {
                    run.preset = Some(style.clone());
                }
            }
            let number = self.next_number();
            if main && let Some(command) = script_echo(&text) {
                let command = command.to_owned();
                self.echoes.push_back(Echo {
                    number,
                    sender: Origin::Lich.sender(),
                    text: command,
                    age: 0,
                });
                if self.echoes.len() > ECHOES_MOST {
                    self.echoes.pop_front();
                }
            }
            if main && !text.trim().is_empty() {
                if self.recent_main.len() == RECENT_MAIN {
                    self.recent_main.pop_front();
                }
                self.recent_main.push_back((text.clone(), number));
            }
            // A line a sort has taken is not looked for again either: a
            // shot's lines come word for word shot after shot, and the next
            // shot's sort would find this one's.
            let sorted = sort.is_some();
            if main && !marked && !sorted {
                self.chunk_lines.push((text, number));
            } else if !main && !sorted {
                self.chunk_streamed
                    .push((stream.to_owned(), text, Some(number)));
            }
            self.tag_creatures(&mut runs);
            self.show(match sort {
                Some(sort) if !stays => Shown::From(sort.to, runs),
                _ if main => Shown::Game(runs),
                _ => Shown::From(stream.to_owned(), runs),
            });
            self.heard += 1;
        }
        if shown {
            self.paint_later(arrived);
        }
    }

    /// A line of the game's that Lich never passed on, shown as the game's
    /// own once Lich has ended: unless the highlights hide it. Its calls
    /// were made as it arrived.
    fn show_unseen(&mut self, stream: &str, line: Vec<StyledRun>) {
        let text = plain(&line);
        let line = match self.highlights.clone() {
            Some(highlights) => {
                let response = self.respond(&highlights, &line);
                if response.squelched {
                    return;
                }
                response.runs
            }
            None => line,
        };
        if !visible(&line) {
            return;
        }
        // Routed as the game's line would have been as it came.
        self.place(stream, vec![(text, line)], None);
    }

    /// `line` was written to the game by `sender`: on the prompt line it
    /// follows, as a terminal shows it, or after the last prompt shown.
    fn sent(&mut self, line: &str, sender: &'static str) {
        self.release();
        let prompt = match self.lines.back() {
            Some((_, Shown::Prompt(prompt))) => {
                let prompt = prompt.clone();
                self.lines.pop_back();
                prompt
            }
            _ => self.prompt.clone().unwrap_or_else(|| ">".to_owned()),
        };
        // Numbered once the prompt it takes is off the story.
        self.echoed(sender, line);
        self.push(Shown::Typed {
            prompt,
            line: line.to_owned(),
        });
    }

    /// Each of `marks`, the combat reader's word on the chunk the last prompt
    /// closed, given to its line: found by its text among that chunk's
    /// lines, in order, and given the mark's preset on every run without one
    /// of its own. A line a highlight hid or rewrote is not found, and keeps
    /// what it has.
    ///
    /// In Lich's view a mark not found waits for its line ([`Self::awaited`]):
    /// Lich shows the chunk after the marks come.
    fn marked(&mut self, marks: &[hydra_model::state::combat::LineMark]) {
        let lichs = self.lichs_view();
        let mut from = 0;
        for mark in marks {
            let text = mark.text.trim();
            let Some(at) = self.closed_lines[from..]
                .iter()
                .position(|(seen, _)| seen.trim() == text)
            else {
                if lichs {
                    if self.awaited.len() == AWAITED {
                        self.awaited.pop_front();
                    }
                    self.awaited.push_back(mark.clone());
                }
                continue;
            };
            let number = self.closed_lines[from + at].1;
            from += at + 1;
            if let Some(Shown::Game(runs)) = self.line_mut(number) {
                crate::combat_line::mark(runs, &mark.kind);
            }
        }
    }

    /// Each of `lines`, the stream rules' word on the chunk the last prompt
    /// closed, put in its stream: found by its stream and its text among
    /// that chunk's lines, in order. A line a highlight hid or rewrote is not
    /// found, and stays where it is.
    ///
    /// In Lich's view a line not found waits for Lich to show it
    /// ([`Self::awaited_sorts`]).
    fn sorted(&mut self, lines: &[SortedLine]) {
        let lichs = self.lichs_view();
        let (mut main_from, mut other_from) = (0, 0);
        for sorted in lines {
            if let Some(sender) = hydra_session::player_log::sender(&sorted.stream) {
                self.sort_command(sorted, sender);
                continue;
            }
            let found = if is_main(&sorted.stream) {
                self.sort_main(sorted, &mut main_from)
            } else {
                self.sort_streamed(sorted, &mut other_from)
            };
            if !found && lichs {
                if self.awaited_sorts.len() == AWAITED {
                    self.awaited_sorts.pop_front();
                }
                self.awaited_sorts.push_back(sorted.clone());
            }
        }
        // In the game's text the chunk's prompt came before its word; in
        // Lich's, Lich's prompt ends the chunk ([`Self::lich_shown`]).
        if !lichs && let Some(prompt) = self.chunk_prompt.clone() {
            self.combat_done(&prompt);
        }
    }

    /// The story's line `number`, a main line put in `stream`, combat or
    /// loot: the story's blank lines since the chunk's last one put there
    /// before it, the game's own spacing, which the stream rules never see,
    /// since only lines with words are sorted. `moved`, those blanks leave
    /// the story as the stream's own. A chunk is one stream's: the first
    /// it put lines in.
    fn put_in_combat(&mut self, stream: &'static str, number: u64, moved: bool) {
        if self.in_combat.is_some_and(|combat| combat.stream != stream) {
            return;
        }
        if let Some(before) = self.in_combat.map(|combat| combat.last) {
            let mut blanks = Vec::new();
            for between in before + 1..number {
                let Some(shown) = self.line_mut(between) else {
                    continue;
                };
                let Shown::Game(runs) = shown else {
                    continue;
                };
                if visible(runs) {
                    continue;
                }
                blanks.push(runs.clone());
                if moved {
                    *shown = Shown::From(stream.to_owned(), runs.clone());
                }
            }
            if !blanks.is_empty() {
                self.streams.hear(stream, blanks);
            }
        }
        self.in_combat = Some(InCombat {
            last: number,
            moved: moved || self.in_combat.is_some_and(|combat| combat.moved),
            stream,
        });
    }

    /// The chunk under way ends on `prompt`: when it put lines in combat,
    /// the prompt follows them there, and leaves the story with them when
    /// they were moved.
    fn combat_done(&mut self, prompt: &str) {
        let Some(combat) = self.in_combat.take() else {
            return;
        };
        if prompt.trim().is_empty() {
            return;
        }
        self.streams.hear(
            combat.stream,
            std::iter::once(vec![StyledRun::prompt(prompt)]),
        );
        if combat.moved
            && let Some(number) = self.chunk_prompt_at
            && let Some(shown) = self.line_mut(number)
            && let Shown::Prompt(text) = shown
        {
            let runs = vec![StyledRun::prompt(text)];
            *shown = Shown::From(combat.stream.to_owned(), runs);
        }
    }

    /// `sorted`, a main line, found among the closed chunk's from `from` on
    /// and put in its stream: shown in the story as the stream's own unless
    /// the rule copies it, after the chunk's blank lines when it goes to
    /// combat ([`Self::put_in_combat`]). Whether it was found.
    fn sort_main(&mut self, sorted: &SortedLine, from: &mut usize) -> bool {
        let text = sorted.text.trim();
        let Some(at) = self.closed_lines[*from..]
            .iter()
            .position(|(seen, _)| seen.trim() == text)
        else {
            return false;
        };
        let number = self.closed_lines[*from + at].1;
        *from += at + 1;
        let Some(Shown::Game(runs)) = self.line_mut(number) else {
            return true;
        };
        let runs = runs.clone();
        let copy = self.copies(sorted);
        if !copy && let Some(shown) = self.line_mut(number) {
            *shown = Shown::From(sorted.to.clone(), runs.clone());
        }
        if let Some(whole) = chunk_stream(&sorted.to) {
            self.put_in_combat(whole, number, !copy);
        }
        self.put_in_stream(&sorted.to, runs);
        true
    }

    /// The creature `exist` carries `mark`.
    fn creature_marked(&mut self, exist: &str, mark: hydra_model::targetid::Mark) {
        if self.creature_marks.len() >= CREATURE_MARKS {
            self.creature_marks.clear();
        }
        self.creature_marks.insert(exist.to_owned(), mark);
    }

    /// Tag creatures' names in the story with `tags` from now on; `None`,
    /// not (`.targetid`).
    pub fn creature_tags(&mut self, tags: Option<hydra_model::targetid::Style>) {
        self.tags = tags;
    }

    /// `runs` with each creature's tag after its name, as a run of its own
    /// so a line's links stay as they came. The tag is the one the creature
    /// has as the line comes, without its health: a line is never drawn
    /// again as the creature's health changes.
    fn tag_creatures(&self, runs: &mut Vec<StyledRun>) {
        let Some(style) = self.tags else {
            return;
        };
        let mut at = 0;
        while at < runs.len() {
            let Some(crate::run::RunLink::Object { exist, .. }) = &runs[at].link else {
                at += 1;
                continue;
            };
            let exist = exist.clone();
            // A name a highlight painted in parts is one name.
            let same = |run: &StyledRun| matches!(&run.link, Some(crate::run::RunLink::Object { exist: other, .. }) if *other == exist);
            while runs.get(at + 1).is_some_and(same) {
                at += 1;
            }
            at += 1;
            let Some(mark) = self.creature_marks.get(&exist) else {
                continue;
            };
            let tag = format!(" ({})", hydra_model::targetid::tag(*mark, style, None));
            if runs.get(at).is_some_and(|run| run.text == tag) {
                continue;
            }
            runs.insert(at, StyledRun::plain(&tag));
            at += 1;
        }
    }

    /// Show fights as `fights` says from now on, `companions` the names of
    /// Hydra's other characters.
    pub fn fights(&mut self, fights: fights::Fights, companions: Vec<String>) {
        self.fights = fights;
        self.companions = companions;
    }

    /// Whether `sorted`, a line a stream rule put in its stream, stays in
    /// the story too: as the character chose for the fights or the loot it
    /// goes with, when it chose, and as the rule says when it did not; a
    /// line kept whatever is chosen stays.
    fn copies(&self, sorted: &SortedLine) -> bool {
        if sorted.kept {
            return true;
        }
        let chosen = match sorted.to.as_str() {
            COMBAT => self.fights.keep_fights,
            LOOT => self.fights.keep_loot,
            _ => None,
        };
        chosen.unwrap_or(sorted.copy)
    }

    /// `brief`, a fight of the chunk the last prompt closed told briefly,
    /// shown as the character chose for its attacker; in Lich's view, kept
    /// until Lich shows its lines when it has not yet.
    fn briefed(&mut self, brief: &hydra_session::brief::Brief) {
        if !self.tell_briefly(brief) && self.lichs_view() {
            if self.awaited_briefs.len() == AWAITED {
                self.awaited_briefs.pop_front();
            }
            self.awaited_briefs
                .push_back((brief.clone(), self.game_prompt));
        }
    }

    /// Lich's prompt, of the time `time`: each fight waiting for Lich to
    /// show its lines told now that it has. Lich keeps the game's order and
    /// its prompt times, however far behind it runs, so a prompt of a later
    /// second than a fight's is past the fight: lines still not shown were
    /// taken or changed by a script, and the fight is let go.
    fn brief_awaited(&mut self, time: Option<u64>) {
        let awaited = std::mem::take(&mut self.awaited_briefs);
        for (brief, said) in awaited {
            let past = matches!((said, time), (Some(said), Some(time)) if time > said);
            if !self.tell_briefly(&brief) && !past {
                self.awaited_briefs.push_back((brief, said));
            }
        }
    }

    /// `brief` shown in its lines' place as the character chose for its
    /// attacker: the game's lines, the block, or neither. Whether it is
    /// done -- shown, or left as it came on purpose: a line of it a
    /// highlight hid, a block longer than the lines; `false` while its
    /// lines are not all shown.
    fn tell_briefly(&mut self, brief: &hydra_session::brief::Brief) -> bool {
        let show = self.fights.show(&brief.attacker, &self.companions);
        if show == fights::Show::Full {
            return true;
        }
        let Some(found) = self.recent_lines(&brief.lines) else {
            return false;
        };
        let mut lines = Vec::with_capacity(found.len());
        for (_, number) in &found {
            match self.line_mut(*number) {
                Some(Shown::Game(runs) | Shown::From(_, runs)) => lines.push(runs.clone()),
                _ => return true,
            }
        }
        let block = match show {
            fights::Show::Hidden => Vec::new(),
            fights::Show::OneLine if !brief.told.is_empty() => fights::one_line(brief),
            fights::Show::Full | fights::Show::Brief | fights::Show::OneLine => {
                self.fights.block(brief, &lines)
            }
        };
        if block.len() > found.len() {
            return true;
        }
        // The lines kept have their tags; the line a block adds has its own.
        let block: Vec<Vec<StyledRun>> = block
            .into_iter()
            .map(|mut runs| {
                self.tag_creatures(&mut runs);
                runs
            })
            .collect();
        let mut block = block.into_iter();
        for ((_, number), runs) in found.iter().zip(lines) {
            let Some(shown) = self.line_mut(*number) else {
                continue;
            };
            *shown = match (block.next(), &*shown) {
                (Some(told), Shown::From(stream, _)) => Shown::From(stream.clone(), told),
                (Some(told), _) => Shown::Game(told),
                (None, _) => Shown::Left(runs),
            };
        }
        // The empty lines among the fight's, and one after, go with them.
        if let (Some((_, first)), Some((_, last))) = (found.first(), found.last()) {
            for number in *first..=last.saturating_add(1) {
                let Some(shown) = self.line_mut(number) else {
                    continue;
                };
                if let Shown::Game(runs) | Shown::From(_, runs) = &*shown
                    && runs.iter().all(|run| run.text.trim().is_empty())
                {
                    *shown = Shown::Left(runs.clone());
                }
            }
        }
        // Told once: a fight like it after finds its own lines.
        let mut taken: Vec<usize> = found.iter().map(|(at, _)| *at).collect();
        taken.sort_unstable();
        for at in taken.into_iter().rev() {
            self.recent_main.remove(at);
        }
        true
    }

    /// `lines` among the main lines shown lately, in order, the latest
    /// that holds them all: each one's place there and its number in the
    /// story; `None` when they are not all shown.
    fn recent_lines(&self, lines: &[String]) -> Option<Vec<(usize, u64)>> {
        let first = untagged(lines.first()?);
        for start in (0..self.recent_main.len()).rev() {
            if untagged(&self.recent_main[start].0) != first {
                continue;
            }
            let mut found = vec![(start, self.recent_main[start].1)];
            let mut from = start + 1;
            for line in &lines[1..] {
                let text = untagged(line);
                let Some(at) = self
                    .recent_main
                    .range(from..)
                    .position(|(seen, _)| untagged(seen) == text)
                else {
                    break;
                };
                found.push((from + at, self.recent_main[from + at].1));
                from += at + 1;
            }
            if found.len() == lines.len() {
                return Some(found);
            }
        }
        None
    }

    /// The session's chunk is done: shown, in the game's view; in Lich's,
    /// whole at Lich's prompt. The commands shown are a chunk older.
    fn chunk_done(&mut self) {
        if !self.lichs_view() {
            self.release();
        }
        for echo in &mut self.echoes {
            echo.age += 1;
        }
        self.echoes.retain(|echo| echo.age < ECHOES_KEPT);
    }

    /// The line about to be shown, `text` written by `sender`, kept for a
    /// sort of it to find ([`Self::sort_command`]).
    fn echoed(&mut self, sender: &'static str, text: &str) {
        let number = self.next_number();
        self.echoes.push_back(Echo {
            number,
            sender,
            text: text.trim().to_owned(),
            age: 0,
        });
        if self.echoes.len() > ECHOES_MOST {
            self.echoes.pop_front();
        }
    }

    /// `sorted`, a command `sender` sent, put in its stream: the oldest
    /// line shown of it lately, a script's echo or a line typed, shown in
    /// the story as the stream's own unless the rule copies it. A command
    /// not shown, or shown long ago, stays where it is.
    fn sort_command(&mut self, sorted: &SortedLine, sender: &str) {
        let text = sorted.text.trim();
        let Some(at) = self
            .echoes
            .iter()
            .position(|echo| echo.sender == sender && echo.text == text)
        else {
            return;
        };
        let Some(echo) = self.echoes.remove(at) else {
            return;
        };
        let runs = match self.line_mut(echo.number) {
            Some(Shown::Game(runs)) => runs.clone(),
            Some(Shown::Typed { prompt, line }) => {
                vec![StyledRun::prompt(prompt), StyledRun::plain(line)]
            }
            _ => return,
        };
        let copy = self.copies(sorted);
        if !copy && let Some(shown) = self.line_mut(echo.number) {
            *shown = Shown::From(sorted.to.clone(), runs.clone());
        }
        if let Some(whole) = chunk_stream(&sorted.to) {
            self.put_in_combat(whole, echo.number, !copy);
        }
        self.put_in_stream(&sorted.to, runs);
    }

    /// `sorted`, a line of another stream, found among the closed chunk's
    /// from `from` on and put in its stream: taken out of the stream the game
    /// sent it to unless the rule copies it, and shown in the story as its
    /// new stream's where the story took it. Whether it was found.
    fn sort_streamed(&mut self, sorted: &SortedLine, from: &mut usize) -> bool {
        let text = sorted.text.trim();
        let Some(at) = self.closed_streamed[*from..]
            .iter()
            .position(|(stream, seen, _)| *stream == sorted.stream && seen.trim() == text)
        else {
            return false;
        };
        let number = self.closed_streamed[*from + at].2;
        *from += at + 1;
        let runs = if sorted.copy {
            self.streams.last(&sorted.stream, text).cloned()
        } else {
            self.streams.take_last(&sorted.stream, text)
        };
        let Some(runs) = runs else {
            return true;
        };
        if !sorted.copy
            && let Some(number) = number
            && let Some(Shown::From(stream, _)) = self.line_mut(number)
        {
            stream.clone_from(&sorted.to);
        }
        self.put_in_stream(&sorted.to, runs);
        true
    }

    /// `runs`, a line put in `stream`: the highlights that look at that
    /// stream alone see it first ([`crate::highlight::Rule::stream`]), then
    /// it goes to the stream and the merged history.
    fn put_in_stream(&mut self, stream: &str, mut runs: Vec<StyledRun>) {
        // A stream shows the creature tags the story does.
        self.tag_creatures(&mut runs);
        let runs = match self.highlights.clone() {
            Some(highlights) if highlights.has_stream(stream) => {
                let response = {
                    let world = self.world();
                    hydra_mem::part(hydra_mem::Part::Highlights, || {
                        highlights.respond_streamed(stream, &runs, world.as_ref())
                    })
                };
                self.attend(response.fired);
                if response.squelched {
                    return;
                }
                response.runs
            }
            _ => runs,
        };
        self.merging.push((stream.to_owned(), runs.clone()));
        self.streams.hear(stream, std::iter::once(runs));
    }

    /// Each of `lines`, the lookout's word on the chunk the last prompt
    /// closed, copied into its stream: found by its stream and its text
    /// among that chunk's lines, in order, and marked in the story when
    /// `mark` asks or its stat is absurd. In Lich's view a line not found
    /// waits for Lich to show it ([`Self::awaited_lookout`]).
    fn lookout(&mut self, lines: &[Noticed], mark: bool) {
        let lichs = self.lichs_view();
        let (mut main_from, mut other_from) = (0, 0);
        for noticed in lines {
            let found = if is_main(&noticed.stream) {
                self.lookout_main(noticed, mark, &mut main_from)
            } else {
                self.lookout_streamed(noticed, &mut other_from)
            };
            if !found && lichs {
                if self.awaited_lookout.len() == AWAITED {
                    self.awaited_lookout.pop_front();
                }
                self.awaited_lookout.push_back((noticed.clone(), mark));
            }
        }
    }

    /// `noticed`, a main line, found among the closed chunk's from `from`
    /// on: copied into the lookout's stream, and marked where it is when
    /// `mark` asks or its stat is absurd. Whether it was found.
    fn lookout_main(&mut self, noticed: &Noticed, mark: bool, from: &mut usize) -> bool {
        let text = noticed.text.trim();
        let Some(at) = self.closed_lines[*from..]
            .iter()
            .position(|(seen, _)| seen.trim() == text)
        else {
            return false;
        };
        let number = self.closed_lines[*from + at].1;
        *from += at + 1;
        let Some(Shown::Game(runs) | Shown::From(_, runs)) = self.line_mut(number) else {
            return true;
        };
        let copy = lookout_copy(runs, noticed.stat);
        if mark || noticed.stat {
            crate::lookout_line::mark(runs);
        }
        self.put_in_stream(crate::lookout_line::STREAM, copy);
        true
    }

    /// `noticed`, a line of another stream, found among the closed chunk's
    /// from `from` on: copied into the lookout's stream from the stream it
    /// is in. Whether it was found.
    fn lookout_streamed(&mut self, noticed: &Noticed, from: &mut usize) -> bool {
        let text = noticed.text.trim();
        let Some(at) = self.closed_streamed[*from..]
            .iter()
            .position(|(stream, seen, _)| *stream == noticed.stream && seen.trim() == text)
        else {
            return false;
        };
        *from += at + 1;
        let Some(runs) = self.streams.last(&noticed.stream, text).cloned() else {
            return true;
        };
        let copy = lookout_copy(&runs, noticed.stat);
        self.put_in_stream(crate::lookout_line::STREAM, copy);
        true
    }

    /// The awaited word of the lookout on the line of `stream` that says
    /// `text`, if one waits: taken, and every one before it let go, as
    /// marks are ([`Self::awaited_for`]).
    fn awaited_lookout_for(&mut self, stream: &str, text: &str) -> Option<(Noticed, bool)> {
        if self.awaited_lookout.is_empty() {
            return None;
        }
        let stream = if is_main(stream) { MAIN } else { stream };
        let text = text.trim();
        let at = self
            .awaited_lookout
            .iter()
            .position(|(noticed, _)| noticed.stream == stream && noticed.text.trim() == text)?;
        self.awaited_lookout.drain(..at);
        self.awaited_lookout.pop_front()
    }

    /// The awaited word of the stream rules on the line of `stream` that
    /// says `text`, if one waits: taken, and every one before it let go, as
    /// marks are ([`Self::awaited_for`]).
    fn awaited_sort_for(&mut self, stream: &str, text: &str) -> Option<SortedLine> {
        if self.awaited_sorts.is_empty() {
            return None;
        }
        let stream = if is_main(stream) { MAIN } else { stream };
        let text = text.trim();
        let at = self
            .awaited_sorts
            .iter()
            .position(|sorted| sorted.stream == stream && sorted.text.trim() == text)?;
        self.awaited_sorts.drain(..at);
        self.awaited_sorts.pop_front()
    }

    /// Where the stream rules put `text`, a line of Lich's own on `stream`,
    /// if one sorts it ([`Self::sort_lich_by`]): the session's word never
    /// comes for a script's line, so the story asks the rules itself, as
    /// for a line read back from a log. `None` for the game's lines, which
    /// the session sorts, and for a line no rule moves.
    fn lich_sort_for(&self, stream: &str, text: &str) -> Option<SortedLine> {
        let rules = self.sorting_lich.as_ref()?;
        if text.trim().is_empty() {
            return None;
        }
        let stream = if is_main(stream) { MAIN } else { stream };
        let line = hydra_session::stream_rules::Line {
            stream,
            text,
            links: &[],
            fighting: false,
            looted: false,
            marked: false,
        };
        let sorted = rules
            .sort_past(&line)
            .filter(|sorted| sorted.to != stream)?;
        Some(SortedLine {
            stream: stream.to_owned(),
            text: text.to_owned(),
            to: sorted.to.to_owned(),
            copy: sorted.copy,
            kept: false,
        })
    }

    /// The awaited mark whose line is `text`, if one waits: taken, and every
    /// mark before it let go, since Lich shows a chunk's lines in order and
    /// theirs did not come.
    fn awaited_for(&mut self, text: &str) -> Option<hydra_model::state::combat::LineMark> {
        if self.awaited.is_empty() {
            return None;
        }
        let text = text.trim();
        let at = self
            .awaited
            .iter()
            .position(|mark| mark.text.trim() == text)?;
        self.awaited.drain(..at);
        self.awaited.pop_front()
    }

    /// The game's prompt `text`: shown after a line with something to read,
    /// or when it changed; an empty one never.
    fn prompted(&mut self, text: &str) {
        let changed = self.prompt.as_deref().unwrap_or(">").trim() != text.trim();
        self.chunk_prompt_at = None;
        if (self.since_prompt || changed) && !text.trim().is_empty() {
            self.prompt = Some(text.to_owned());
            self.chunk_prompt_at = Some(self.next_number());
            self.show(Shown::Prompt(text.to_owned()));
        }
        self.since_prompt = false;
    }

    /// Add `shown` to the story, now, after anything held: Hydra's own
    /// word, or the player's. A test stamps lines as it likes.
    pub fn push(&mut self, shown: Shown) {
        self.release();
        self.lines.push_back((Stamp::now(), shown));
        self.trim();
    }

    /// Hold each chunk until it is whole from now (`true`), or show each
    /// line as it comes: what is held is shown at once when holding ends.
    pub fn hold_chunks(&mut self, holds: bool) {
        if holds {
            self.held.get_or_insert_with(Held::default);
        } else {
            self.release();
            self.held = None;
        }
    }

    /// Whether lines are held, waiting for their chunk to be whole.
    #[must_use]
    pub fn holding(&self) -> bool {
        self.held
            .as_ref()
            .is_some_and(|held| !held.lines.is_empty())
    }

    /// What is held let go once it has waited [`HOLD_MOST`] at `now`:
    /// whether any was.
    pub fn release_due(&mut self, now: Instant) -> bool {
        let due = self
            .held
            .as_ref()
            .and_then(|held| held.since)
            .is_some_and(|since| now.saturating_duration_since(since) >= HOLD_MOST);
        if due {
            self.release();
        }
        due
    }

    /// A line of the chunk under way: held while chunks are, shown at once
    /// while not.
    fn show(&mut self, shown: Shown) {
        if let Some(held) = self.held.as_mut() {
            held.since.get_or_insert_with(Instant::now);
            held.lines.push_back((Stamp::now(), shown));
        } else {
            self.lines.push_back((Stamp::now(), shown));
            self.trim();
        }
    }

    /// Everything held, shown.
    fn release(&mut self) {
        let Some(held) = self.held.as_mut() else {
            return;
        };
        held.since = None;
        if held.lines.is_empty() {
            return;
        }
        self.lines.append(&mut held.lines);
        self.trim();
    }

    /// The number the next line shown will have: after those held.
    fn next_number(&self) -> u64 {
        let held = self.held.as_ref().map_or(0, |held| held.lines.len());
        self.dropped + (self.lines.len() + held) as u64
    }

    /// The story's line `number`, shown or held.
    fn line_mut(&mut self, number: u64) -> Option<&mut Shown> {
        let place = usize::try_from(number.checked_sub(self.dropped)?).ok()?;
        let shown = self.lines.len();
        if place < shown {
            self.lines.get_mut(place).map(|(_, line)| line)
        } else {
            self.held
                .as_mut()?
                .lines
                .get_mut(place - shown)
                .map(|(_, line)| line)
        }
    }

    /// Keep as many lines as `scrollback` says, in the story and in each
    /// stream, from now: the oldest past them let go at once.
    pub fn scrollback(&mut self, scrollback: Scrollback) {
        self.most = Some(scrollback.story());
        self.trim();
        self.streams.keep(scrollback.streams());
    }

    /// The oldest lines past what is kept, let go and counted.
    fn trim(&mut self) {
        let most = self.most.unwrap_or(MAX_STORY);
        while self.lines.len() > most {
            self.lines.pop_front();
            self.dropped += 1;
        }
    }
}

/// The copy of `runs` the lookout's stream shows: marked when its stat is
/// absurd, so the stream says why it is there.
fn lookout_copy(runs: &[StyledRun], stat: bool) -> Vec<StyledRun> {
    let mut copy = runs.to_vec();
    if stat {
        crate::lookout_line::mark(&mut copy);
    }
    copy
}

/// Whether a line is on the main stream: the wire writes main's text with an
/// empty stream id and declares the window `main`.
#[must_use]
pub fn is_main(stream: &str) -> bool {
    stream.is_empty() || stream == MAIN
}

/// Which of the story's prompts are drawn, walking it in order: one with
/// nothing to read since the last drawn is not, unless it changed -- the
/// lines between went to streams shown elsewhere, and their prompts alone
/// would fill the story. Every front end walks its story with it; the web
/// page, which decides in the browser what it hides, follows the same rule
/// in its script (`foldPrompts`).
#[derive(Default)]
pub struct Prompts<'a> {
    /// A line was drawn since the last prompt drawn.
    since: bool,
    /// The last prompt drawn; none yet.
    last: Option<&'a str>,
}

impl<'a> Prompts<'a> {
    /// A line was drawn: it earns the next prompt if it has something to
    /// read ([`visible`]).
    pub fn line(&mut self, runs: &[StyledRun]) {
        self.since |= visible(runs);
    }

    /// Hydra said something: that earns the next prompt as a line does.
    pub fn said(&mut self) {
        self.since = true;
    }

    /// Whether `prompt`, next, is drawn: after a line drawn, or changed.
    pub fn draws(&mut self, prompt: &'a str) -> bool {
        let changed = self.last.is_none_or(|last| last.trim() != prompt.trim());
        let draws = self.since || changed;
        if draws {
            self.last = Some(prompt);
        }
        self.since = false;
        draws
    }
}

/// Whether a line has anything to read: a blank one earns no prompt.
#[must_use]
pub fn visible(runs: &[StyledRun]) -> bool {
    runs.iter().any(|run| !run.text.trim().is_empty())
}

/// `runs` cut at each newline in their text: a component's body can hold
/// several lines.
fn split_lines(runs: Vec<StyledRun>) -> Vec<Vec<StyledRun>> {
    let mut lines = vec![Vec::new()];
    for run in runs {
        for (index, piece) in run.text.split('\n').enumerate() {
            if index > 0 {
                lines.push(Vec::new());
            }
            if !piece.is_empty()
                && let Some(line) = lines.last_mut()
            {
                line.push(StyledRun {
                    text: piece.to_owned(),
                    ..run.clone()
                });
            }
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use hydra_protocol::Parser;
    use hydra_session::Origin;

    use super::*;

    /// A prompt with nothing to read since the last drawn is not drawn:
    /// a line kept out of the story, or a blank one, earns none. One after a
    /// line read is, and so is one whose words changed.
    #[test]
    fn a_prompt_needs_a_line_read_since_or_a_change() {
        let line = |text: &str| vec![StyledRun::plain(text)];
        let mut prompts = Prompts::default();
        assert!(prompts.draws(">"), "the first");
        // Lines kept out of the story are not offered; a blank one is.
        prompts.line(&line("   "));
        assert!(!prompts.draws(">"), "nothing read since");
        prompts.line(&line("You swing."));
        assert!(prompts.draws(">"), "a line read since");
        assert!(prompts.draws("R>"), "changed: roundtime begins");
        assert!(prompts.draws(">"), "changed: it ends");
        assert!(!prompts.draws(">"));
        prompts.said();
        assert!(prompts.draws(">"), "Hydra said something");
    }

    /// The story after the session published `wire` as frames and prompts.
    fn heard(story: &mut Story, wire: &str) {
        let mut parser = Parser::new();
        for frame in parser.push_bytes(wire.as_bytes()) {
            if let Frame::Prompt { text, .. } = &frame {
                story.hear(&Event::Prompt(text.clone()));
            }
            story.hear(&Event::Frame(Box::new(frame)));
        }
    }

    fn text(shown: &Shown) -> String {
        match shown {
            Shown::Game(runs) | Shown::From(_, runs) => {
                runs.iter().map(|run| run.text.as_str()).collect()
            }
            Shown::Typed { prompt, line } => format!("{prompt}{line}"),
            Shown::Prompt(prompt) => prompt.clone(),
            Shown::Gap => "[gap]".to_owned(),
            Shown::Hydra(text) => format!("[hydra] {text}"),
            Shown::Said(notice) => notice.lines().join("\n"),
            Shown::Picture(picture) => format!("[picture {}]", picture.src),
            Shown::Left(runs) => format!(
                "[left] {}",
                runs.iter().map(|run| run.text.as_str()).collect::<String>()
            ),
        }
    }

    fn shown(story: &Story) -> Vec<String> {
        story.lines.iter().map(|(_, shown)| text(shown)).collect()
    }

    const DECLARED: &str = "<streamWindow id='room' title='Room' ifClosed='' resident='true'/>\n\
        <streamWindow id=\"speech\" title=\"Speech\" ifClosed=\"\" appearance=\"story\"/>\n\
        <streamWindow id=\"thoughts\" title=\"Thoughts\" styleIfClosed=\"thought\"/>\n\
        <streamWindow id=\"logons\" title=\"Arrivals\"/>\n\
        <streamWindow id='voln' title='Voln' ifClosed='thoughts'/>\n";

    /// The combat reader's marks for the chunk a prompt closed reach their
    /// lines: found by their text, in order, given their preset where a run
    /// has none of its own; a mark for a line the story never showed
    /// changes nothing.
    #[test]
    fn the_combat_readers_marks_reach_their_lines() {
        use hydra_model::state::combat::{LineMark, MarkKind};
        let mut story = Story::default();
        heard(
            &mut story,
            concat!(
                "** Your bow flares with acid! **\n",
                "You are stunned for 5 rounds!\n",
                "A kobold swings at you.\n",
                "<prompt time=\"1\">&gt;</prompt>\n",
            ),
        );
        let mark = |line, text: &str, kind| LineMark {
            line,
            text: text.to_owned(),
            kind,
        };
        story.hear(&Event::Marked(vec![
            mark(
                0,
                "** Your bow flares with acid! **",
                MarkKind::Flare("acid".to_owned()),
            ),
            mark(
                1,
                "You are stunned for 5 rounds!",
                MarkKind::StatusYou("stunned"),
            ),
            mark(2, "A line the story never showed.", MarkKind::Fatal),
        ]));
        let presets: Vec<Option<String>> = story
            .lines
            .iter()
            .filter_map(|(_, shown)| match shown {
                Shown::Game(runs) => Some(runs.first()?.preset.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            presets,
            [
                Some("flare:acid".to_owned()),
                Some("status_you:stunned".to_owned()),
                None
            ]
        );
    }

    /// The stream rules' word reaches the lines the chunk showed: a main
    /// line moved shows in the story as its new stream's, which a widget of
    /// that stream leaves out, and is heard there; one copied stays the
    /// game's and is heard there too; a line of another stream moved leaves
    /// it; a line the story never showed is passed over.
    #[test]
    fn combat_reads_as_the_story_does() {
        use hydra_session::stream_rules::SortedLine;
        let mut story = Story::default();
        heard(
            &mut story,
            concat!(
                "You fire an arrow at a triton.\n",
                "\n",
                "  AS: +616 vs DS: +294 with AvD: +25 + d100 roll: +40 = +387\n",
                "A warg howls.\n",
                "<prompt time=\"1\">R&gt;</prompt>\n",
            ),
        );
        let fought = |text: &str| SortedLine {
            stream: "main".to_owned(),
            text: text.to_owned(),
            to: COMBAT.to_owned(),
            copy: true,
            kept: false,
        };
        story.hear(&Event::Sorted(vec![
            fought("You fire an arrow at a triton."),
            fought("  AS: +616 vs DS: +294 with AvD: +25 + d100 roll: +40 = +387"),
        ]));
        let combat: Vec<String> = story
            .streams
            .get(COMBAT)
            .expect("combat")
            .lines
            .iter()
            .map(|(_, runs)| runs.iter().map(|run| run.text.as_str()).collect())
            .collect();
        assert_eq!(
            combat,
            [
                "You fire an arrow at a triton.",
                "",
                "  AS: +616 vs DS: +294 with AvD: +25 + d100 roll: +40 = +387",
                "R>",
            ],
            "the game's blank line between, its spacing, and the prompt after; \
             a line of the chunk not sorted there stays out"
        );
    }

    /// The lines of the combat stream, as text.
    fn combat_lines(story: &Story) -> Vec<String> {
        story
            .streams
            .get(COMBAT)
            .map(|kept| {
                kept.lines
                    .iter()
                    .map(|(_, runs)| runs.iter().map(|run| run.text.as_str()).collect())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// A story that holds chunks shows none of one until the session says
    /// it is done, then all of it, its prompt last.
    #[test]
    fn a_chunk_is_held_until_it_is_done() {
        let mut story = Story::default();
        story.hold_chunks(true);
        heard(
            &mut story,
            "A warg howls.
You swing at a kobold.
<prompt time=\"1\">&gt;</prompt>
",
        );
        assert!(story.lines.is_empty(), "held");
        assert!(story.holding());
        story.hear(&Event::ChunkDone);
        assert_eq!(
            shown(&story),
            ["A warg howls.", "You swing at a kobold.", ">"]
        );
        assert!(!story.holding());
    }

    /// A chunk whose word never comes is shown once it has waited long
    /// enough; a line typed shows what is held before it.
    #[test]
    fn what_is_held_is_let_go_in_time_and_before_a_line_typed() {
        let mut story = Story::default();
        story.hold_chunks(true);
        heard(
            &mut story,
            "A warg howls.
",
        );
        assert!(!story.release_due(Instant::now()), "not yet");
        assert!(story.release_due(Instant::now() + HOLD_MOST));
        assert_eq!(shown(&story), ["A warg howls."]);
        heard(
            &mut story,
            "You swing at a kobold.
",
        );
        story.hear(&Event::Sent {
            line: "look".to_owned(),
            origin: Origin::Player,
        });
        assert_eq!(
            shown(&story),
            ["A warg howls.", "You swing at a kobold.", ">look"]
        );
    }

    /// A chunk the stream rules move to combat takes its blank lines and
    /// its prompt with it: the story keeps them only as combat's own, and
    /// combat has the chunk as the story would have shown it.
    #[test]
    fn a_chunk_moved_to_combat_takes_its_prompt() {
        use hydra_session::stream_rules::SortedLine;
        let mut story = Story::default();
        story.hold_chunks(true);
        heard(
            &mut story,
            concat!(
                "You swing at a kobold.
",
                "
",
                "A kobold dies.
",
                "<prompt time=\"1\">R&gt;</prompt>
",
            ),
        );
        let moved = |text: &str| SortedLine {
            stream: "main".to_owned(),
            text: text.to_owned(),
            to: COMBAT.to_owned(),
            copy: false,
            kept: false,
        };
        story.hear(&Event::Sorted(vec![
            moved("You swing at a kobold."),
            moved("A kobold dies."),
        ]));
        story.hear(&Event::ChunkDone);
        assert!(
            story
                .lines
                .iter()
                .all(|(_, shown)| matches!(shown, Shown::From(stream, _) if stream == COMBAT)),
            "{:?}",
            story.lines
        );
        assert_eq!(story.lines.len(), 4);
        assert_eq!(
            combat_lines(&story),
            ["You swing at a kobold.", "", "A kobold dies.", "R>"]
        );
    }

    /// A line a highlight rewrote is still found by the words the game
    /// sent, and goes to combat as the highlight left it.
    #[test]
    fn a_line_a_highlight_rewrote_is_still_sorted() {
        use crate::highlight::{HighlightFile, Matcher};
        use hydra_session::stream_rules::SortedLine;
        let file = HighlightFile::parse(concat!(
            "[highlight.short]
",
            "text = \"kobold\"
",
            "substitute = \"KOB\"
",
        ))
        .unwrap();
        let (matcher, problems) = Matcher::new(&file, "GS3:Ashryn");
        assert!(problems.is_empty(), "{problems:?}");
        let mut story = Story::default();
        story.highlight_with(Some(Arc::new(matcher)));
        heard(
            &mut story,
            "You swing at a kobold.
<prompt time=\"1\">&gt;</prompt>
",
        );
        story.hear(&Event::Sorted(vec![SortedLine {
            stream: "main".to_owned(),
            text: "You swing at a kobold.".to_owned(),
            to: COMBAT.to_owned(),
            copy: true,
            kept: false,
        }]));
        assert_eq!(combat_lines(&story), ["You swing at a KOB.", ">"]);
    }

    #[test]
    fn the_stream_rules_put_lines_in_their_streams() {
        use hydra_session::stream_rules::SortedLine;
        let mut story = Story::default();
        heard(
            &mut story,
            concat!(
                "A warg howls.\n",
                "You swing at a kobold.\n",
                "<pushStream id=\"thoughts\"/>[Guild] Someone: hi\n<popStream/>",
                "<prompt time=\"1\">&gt;</prompt>\n",
            ),
        );
        let sorted = |stream: &str, text: &str, to: &str, copy| SortedLine {
            stream: stream.to_owned(),
            text: text.to_owned(),
            to: to.to_owned(),
            copy,
            kept: false,
        };
        story.hear(&Event::Sorted(vec![
            sorted("main", "A warg howls.", "ambients", false),
            sorted("main", "You swing at a kobold.", "combat", true),
            sorted("thoughts", "[Guild] Someone: hi", "guild", false),
            sorted("main", "A line the story never showed.", "elsewhere", false),
        ]));
        let lines: Vec<(Option<String>, String)> = story
            .lines
            .iter()
            .filter_map(|(_, shown)| match shown {
                Shown::Game(_) => Some((None, text(shown))),
                Shown::From(stream, _) => Some((Some(stream.clone()), text(shown))),
                _ => None,
            })
            .collect();
        assert!(lines.contains(&(Some("ambients".to_owned()), "A warg howls.".to_owned())));
        assert!(lines.contains(&(None, "You swing at a kobold.".to_owned())));
        let count = |stream: &str| story.streams.get(stream).map_or(0, |kept| kept.lines.len());
        assert_eq!(
            (
                count("ambients"),
                count("combat"),
                count("guild"),
                count("thoughts")
            ),
            (1, 2, 1, 0),
            "combat: the line, and its chunk's prompt after it"
        );
        assert_eq!(count("elsewhere"), 0);
        let merged: Vec<String> = story
            .take_merging()
            .into_iter()
            .map(|(stream, _)| stream)
            .filter(|stream| stream != "thoughts")
            .collect();
        assert_eq!(
            merged,
            ["ambients", "combat", "guild"],
            "offered to the merge"
        );
    }

    /// A question Hydra asked quietly: the line written, the main window's
    /// lines of its answer and its prompt are left out; what came beside
    /// it on a stream of its own, and what comes after, are shown.
    #[test]
    fn a_quiet_answer_is_left_out_of_the_story() {
        let mut story = Story::default();
        heard(
            &mut story,
            "You are in a harbour.\n<prompt time=\"1\">&gt;</prompt>\n",
        );
        story.hear(&Event::Quiet(true));
        story.hear(&Event::Sent {
            line: "ship info".to_owned(),
            origin: Origin::Travel,
        });
        heard(
            &mut story,
            concat!(
                "You own a sloop.\n",
                "<pushStream id=\"thoughts\"/>[General] Someone: hi\n<popStream/>",
                "<prompt time=\"2\">&gt;</prompt>\n",
            ),
        );
        story.hear(&Event::Quiet(false));
        heard(
            &mut story,
            "A gull cries.\n<prompt time=\"3\">&gt;</prompt>\n",
        );
        let lines: Vec<String> = story.lines.iter().map(|(_, shown)| text(shown)).collect();
        assert!(lines.contains(&"A gull cries.".to_owned()), "{lines:?}");
        assert!(
            lines.contains(&"You are in a harbour.".to_owned()),
            "{lines:?}"
        );
        assert!(
            !lines
                .iter()
                .any(|line| line.contains("sloop") || line.contains("ship info")),
            "{lines:?}"
        );
        assert_eq!(
            story.streams.get("thoughts").map(|kept| kept.lines.len()),
            Some(1),
            "a stream of its own is not quiet"
        );
    }

    fn noticed(stream: &str, text: &str, stat: bool) -> Noticed {
        Noticed {
            stream: stream.to_owned(),
            text: text.to_owned(),
            stat,
        }
    }

    fn presets_of(story: &Story, text: &str) -> Vec<Option<String>> {
        story
            .lines
            .iter()
            .find_map(|(_, shown)| match shown {
                Shown::Game(runs) | Shown::From(_, runs) if plain(runs) == text => Some(
                    runs.iter()
                        .map(|run| run.preset.clone())
                        .collect::<Vec<_>>(),
                ),
                _ => None,
            })
            .unwrap_or_default()
    }

    /// The lookout's word copies its lines into its stream, marks one in
    /// the story only when asked, and marks one whose stat is absurd
    /// always, in the story and in the stream.
    #[test]
    fn the_lookout_s_lines_are_copied_and_marked_as_asked() {
        let mut story = Story::default();
        heard(
            &mut story,
            concat!(
                "A hooded figure asks, \"Are you there?\"\n",
                "AS: +450 vs DS: +12000\n",
                "<pushStream id=\"speech\"/>Someone says, \"Hello.\"\n<popStream/>",
                "<prompt time=\"1\">&gt;</prompt>\n",
            ),
        );
        story.hear(&Event::Lookout {
            lines: vec![
                noticed("main", "A hooded figure asks, \"Are you there?\"", false),
                noticed("main", "AS: +450 vs DS: +12000", true),
                noticed("speech", "Someone says, \"Hello.\"", false),
            ],
            mark: false,
        });
        let kept = story
            .streams
            .get(crate::lookout_line::STREAM)
            .map(|kept| kept.lines.clone())
            .unwrap_or_default();
        assert_eq!(kept.len(), 3);
        assert!(
            presets_of(&story, "A hooded figure asks, \"Are you there?\"")
                .iter()
                .all(Option::is_none),
            "not marked unless asked"
        );
        assert!(
            presets_of(&story, "AS: +450 vs DS: +12000")
                .iter()
                .all(|preset| preset.as_deref() == Some(crate::lookout_line::PRESET)),
            "an absurd stat is marked always"
        );
        // Still the game's line in the story: copied, not moved.
        assert!(
            story
                .lines
                .iter()
                .any(|(_, shown)| matches!(shown, Shown::Game(_)))
        );

        let mut asked = Story::default();
        heard(
            &mut asked,
            "A hooded figure asks, \"Are you there?\"\n<prompt time=\"1\">&gt;</prompt>\n",
        );
        asked.hear(&Event::Lookout {
            lines: vec![noticed(
                "main",
                "A hooded figure asks, \"Are you there?\"",
                false,
            )],
            mark: true,
        });
        assert!(
            presets_of(&asked, "A hooded figure asks, \"Are you there?\"")
                .iter()
                .all(|preset| preset.as_deref() == Some(crate::lookout_line::PRESET)),
            "marked when asked"
        );
    }

    /// A highlight of a stream looks at a line only as it reaches that
    /// stream: the lookout's line raises its banner; the same words in the
    /// story alone do not.
    #[test]
    fn a_highlight_of_a_stream_acts_on_the_lines_put_there() {
        use crate::highlight::{HighlightFile, Matcher};
        let file = HighlightFile::parse(concat!(
            "[highlight.Lookout]\n",
            "stream = \"lookout\"\n",
            "alert = true\n",
        ))
        .unwrap();
        let (matcher, problems) = Matcher::new(&file, "GS3:Ashryn");
        assert!(problems.is_empty(), "{problems:?}");
        let mut story = Story::default();
        story.highlight_with(Some(Arc::new(matcher)));
        heard(
            &mut story,
            "A hooded figure asks, \"Are you there?\"\nYou see a rock.\n<prompt time=\"1\">&gt;</prompt>\n",
        );
        assert!(
            story.alerts_at(Instant::now()).is_empty(),
            "the story alone"
        );
        story.hear(&Event::Lookout {
            lines: vec![noticed(
                "main",
                "A hooded figure asks, \"Are you there?\"",
                false,
            )],
            mark: false,
        });
        let alerts: Vec<String> = story
            .alerts_at(Instant::now())
            .into_iter()
            .map(|(_, text)| text.to_owned())
            .collect();
        assert_eq!(alerts, ["A hooded figure asks, \"Are you there?\""]);
    }

    /// A highlight's timer is taken once in its cooldown, its seconds from
    /// the number it caught.
    #[test]
    fn a_highlights_timer_is_taken_from_the_story() {
        use crate::highlight::{HighlightFile, Matcher, Timing};
        let file = HighlightFile::parse(concat!(
            "[highlight.stun]\n",
            r"regex = 'stunned for (\d+) rounds'",
            "\ntimer = \"stun\"\nseconds = 10\ncaught = \"$1\"\ntimes = 5\n",
        ))
        .unwrap();
        let (matcher, problems) = Matcher::new(&file, "GS3:Ashryn");
        assert!(problems.is_empty(), "{problems:?}");
        let mut story = Story::default();
        story.highlight_with(Some(Arc::new(matcher)));
        heard(
            &mut story,
            "You are stunned for 3 rounds!\nYou are stunned for 3 rounds!\n<prompt time=\"1\">&gt;</prompt>\n",
        );
        assert_eq!(
            story.timers(),
            [Timing {
                name: "stun".to_owned(),
                seconds: Some(15),
                list: hydra_model::state::custom_timers::List::Custom,
            }],
            "once in its cooldown"
        );
        assert!(story.timers().is_empty(), "taken");
    }

    /// A container look is shown sorted while sorting is on, and as the game
    /// sent it while off; the highlights see it as the game sent it.
    #[test]
    fn a_look_is_sorted_while_sorting_is_on() {
        use crate::highlight::{HighlightFile, Matcher};
        const LOOK: &str = "In the <a exist=\"1\" noun=\"box\">box</a> you see a \
             <a exist=\"2\" noun=\"lockpick\">copper lockpick</a> and a \
             <a exist=\"3\" noun=\"sapphire\">blue sapphire</a>.\n\
             <prompt time=\"1\">&gt;</prompt>\n";
        let mut story = Story::default();
        heard(&mut story, LOOK);
        assert_eq!(
            shown(&story),
            [
                "In the box you see a copper lockpick and a blue sapphire.",
                ">"
            ]
        );
        let file =
            HighlightFile::parse("[highlight.look]\ntext = \"you see a copper\"\nalert = true\n")
                .unwrap();
        let mut story = Story::default();
        story.highlight_with(Some(Arc::new(Matcher::new(&file, "GS3:Ashryn").0)));
        story.sort_looks(Some(crate::sorter::Sorted {
            layout: crate::sorter::Layout::List,
            long_names: true,
        }));
        heard(&mut story, LOOK);
        assert_eq!(
            shown(&story),
            [
                "In the box:",
                "lockpick (1): a copper lockpick.",
                "gem (1): a blue sapphire.",
                ">"
            ]
        );
        assert_eq!(story.alerts_at(Instant::now()).len(), 1, "seen as sent");
    }

    /// The highlights look at the story's lines and every stream's once:
    /// painted, hidden from both, and a banner and a sound once in each
    /// highlight's cooldown.
    #[test]
    fn highlights_paint_hide_and_call_in_the_story_and_its_streams() {
        use crate::highlight::{HighlightFile, Matcher, Rule};
        let file = HighlightFile::parse(
            "[highlight.bob]\ntext = \"Bob\"\ncolor = \"#ecc013\"\nalert = true\nsound = \"ding\"\n\
             [highlight.hide]\ntext = \"erratically\"\nsquelch = true\n",
        )
        .unwrap();
        assert_eq!(
            file.rules["hide"],
            Rule {
                text: Some("erratically".to_owned()),
                squelch: true,
                ..Rule::default()
            }
        );
        let (matcher, _) = Matcher::new(&file, "GS3:Ashryn");
        let mut story = Story::default();
        story.highlight_with(Some(Arc::new(matcher)));
        heard(
            &mut story,
            &format!(
                "{DECLARED}<pushStream id=\"thoughts\"/>[General]-GSIV:Bob: \"hello\"\n<popStream/>\
                 Bob waves.\nThe kobold is moving too erratically for that.\n\
                 <prompt time=\"1\">&gt;</prompt>\n"
            ),
        );
        assert_eq!(
            shown(&story),
            ["[General]-GSIV:Bob: \"hello\"", "Bob waves.", ">"]
        );
        let Some((_, Shown::Game(runs))) = story.lines.get(1) else {
            panic!("{:?}", story.lines);
        };
        assert_eq!(runs[0].color.as_deref(), Some("#ecc013"));
        let thoughts = &story.streams.get("thoughts").expect("kept").lines;
        assert!(
            thoughts[0]
                .1
                .iter()
                .any(|run| run.text == "Bob" && run.color.is_some())
        );
        let now = Instant::now();
        let alerts: Vec<&str> = story
            .alerts_at(now)
            .into_iter()
            .map(|(_, text)| text)
            .collect();
        assert_eq!(
            alerts,
            ["[General]-GSIV:Bob: \"hello\""],
            "once in its cooldown"
        );
        assert_eq!(story.calls().len(), 1);
        assert!(story.calls().is_empty(), "taken");
        assert!(
            story.alerts_at(now + ALERT_FOR).is_empty(),
            "gone after its time"
        );
    }

    #[test]
    fn a_line_split_at_markup_is_one_line_with_its_styles() {
        let mut story = Story::default();
        heard(
            &mut story,
            "You also see <pushBold/>a <a exist=\"1\" noun=\"kobold\">kobold</a><popBold/>.\n\
             <prompt time=\"1\">&gt;</prompt>\n",
        );
        assert_eq!(shown(&story), ["You also see a kobold.", ">"]);
        let Some((_, Shown::Game(runs))) = story.lines.front() else {
            panic!("a game line");
        };
        assert!(runs.iter().any(|run| run.bold && run.text == "kobold"));
    }

    #[test]
    fn each_stream_goes_where_it_was_declared() {
        let mut story = Story::default();
        heard(
            &mut story,
            &format!(
                "{DECLARED}<pushStream id='room'/>Room panel text\n<popStream/>\
                 <pushStream id=\"speech\"/>You say, \"hi\"\n<popStream/>\
                 You say, \"hi\"\n\
                 <pushStream id=\"thoughts\"/>[General]-GSIV:Bob: \"hello\"\n<popStream/>\
                 <pushStream id='voln'/>A Voln thought\n<popStream/>\
                 <pushStream id=\"logons\"/> * Bob joins the adventure.\n<popStream/>\
                 <prompt time=\"1\">&gt;</prompt>\n"
            ),
        );
        assert_eq!(
            shown(&story),
            [
                "You say, \"hi\"",
                "[General]-GSIV:Bob: \"hello\"",
                "A Voln thought",
                " * Bob joins the adventure.",
                ">"
            ],
            "the room panel and the speech copy are left out"
        );
        let styles: Vec<Option<&str>> = story
            .lines
            .iter()
            .filter_map(|(_, shown)| match shown {
                Shown::Game(runs) | Shown::From(_, runs) => {
                    Some(runs.first().and_then(|run| run.preset.as_deref()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            styles,
            [None, Some("channel_general"), Some("thought"), None],
            "a channel's thought in its channel's colour, another in the thoughts' style,              and voln routed through thoughts"
        );
    }

    #[test]
    fn a_prompt_after_nothing_to_read_is_left_out_unless_it_changed() {
        let mut story = Story::default();
        heard(
            &mut story,
            "Obvious paths: north\n<prompt time=\"1\">&gt;</prompt>\n\
             <prompt time=\"2\">&gt;</prompt>\n\
             <roundTime value='5'/><prompt time=\"3\">R&gt;</prompt>\n\
             \n<prompt time=\"4\">R&gt;</prompt>\n",
        );
        // The blank between the last two prompts is the game's, and shown.
        assert_eq!(shown(&story), ["Obvious paths: north", ">", "R>", ""]);
    }

    #[test]
    fn a_blank_line_the_game_sent_stays() {
        let mut story = Story::default();
        heard(
            &mut story,
            "\nfirst\n\nsecond\n<prompt time=\"1\">&gt;</prompt>\n",
        );
        assert_eq!(shown(&story), ["", "first", "", "second", ">"]);
    }

    #[test]
    fn what_was_sent_goes_on_the_prompt_line() {
        let mut story = Story::default();
        let sent = |line: &str| Event::Sent {
            line: line.to_owned(),
            origin: Origin::Player,
        };
        heard(&mut story, "Hello.\n<prompt time=\"1\">R&gt;</prompt>\n");
        story.hear(&sent("look"));
        story.hear(&sent("north"));
        assert_eq!(shown(&story), ["Hello.", "R>look", "R>north"]);
    }

    #[test]
    fn the_connection_is_told_and_a_line_under_way_is_dropped() {
        let mut story = Story::default();
        heard(&mut story, "half a line");
        story.hear(&Event::StateChanged(State::Reconnecting));
        story.hear(&Event::ConnectFailed {
            attempt: 1,
            delay: Duration::from_secs(2),
            detail: "connection refused".to_owned(),
        });
        heard(&mut story, " and a new one\n");
        story.missed();
        story.missed();
        assert_eq!(
            shown(&story),
            [
                "[hydra] The connection dropped; reconnecting.",
                "[hydra] connection refused; try 2 in 2.0s.",
                " and a new one",
                "[gap]"
            ],
            "in the story where they were said, for a window without the pane"
        );
        assert_eq!(
            story.said,
            [
                "The connection dropped; reconnecting.",
                "connection refused; try 2 in 2.0s."
            ],
            "and in Hydra's own pane"
        );
    }

    #[test]
    fn a_command_for_hydra_is_echoed_and_its_answer_shown_in_the_story() {
        use hydra_session::{Notice, NoticeKind};
        let mut story = Story::default();
        heard(
            &mut story,
            "Hello.
<prompt time=\"1\">&gt;</prompt>
",
        );
        story.hear(&Event::Claimed(".history tail".to_owned()));
        story.hear(&Event::Notice(
            Notice::prose(
                NoticeKind::Info,
                vec!["History, the last 1 lines:".to_owned()],
            )
            .answering(),
        ));
        story.hear(&Event::Notice(Notice::line(
            NoticeKind::Info,
            "Not an answer: Hydra's own news.",
        )));
        story.hear(&Event::Notice(Notice::line(
            NoticeKind::Debug,
            "for a fault",
        )));
        assert_eq!(
            shown(&story),
            [
                "Hello.",
                ">.history tail",
                "History, the last 1 lines:",
                "[hydra] Not an answer: Hydra's own news."
            ],
            "echoed on the prompt, the answer among the lines, the news in the pane's fallback"
        );
        assert_eq!(story.said, ["Not an answer: Hydra's own news."]);
    }

    /// The story and each stream keep as many lines as the scrollback
    /// says: more once raised, and lowered, the oldest let go at once and
    /// counted as dropped, so the lines keep their numbers.
    #[test]
    fn the_scrollback_is_kept_as_set() {
        let lines = |count: usize, said: &str| -> String {
            use std::fmt::Write as _;
            (0..count).fold(String::new(), |mut wire, n| {
                let _ = writeln!(wire, "{said} {n}");
                wire
            })
        };
        let mut story = Story::default();
        story.scrollback(Scrollback {
            story: Some(5000),
            streams: Some(300),
        });
        heard(&mut story, &lines(4000, "line"));
        assert_eq!(story.lines.len(), 4000, "past the first thousand");
        let dropped = story.dropped;
        story.scrollback(Scrollback {
            story: Some(200),
            streams: Some(200),
        });
        assert_eq!(story.lines.len(), 200);
        assert_eq!(story.dropped, dropped + 3800);
        story.streams.hear(
            "thoughts",
            (0..250).map(|n| vec![StyledRun::plain(&n.to_string())]),
        );
        let thoughts = story.streams.get("thoughts").expect("heard");
        assert_eq!(thoughts.lines.len(), 200);
        assert_eq!(thoughts.heard, 250);
        assert_eq!(Scrollback::default().story(), MAX_STORY);
        assert_eq!(Scrollback::default().streams(), MAX_STREAM);
    }

    #[test]
    fn a_long_story_keeps_its_newest_lines() {
        let mut story = Story::default();
        let mut wire = String::new();
        for n in 0..MAX_STORY + 5 {
            wire.push_str("line ");
            wire.push_str(&n.to_string());
            wire.push('\n');
        }
        heard(&mut story, &wire);
        assert_eq!(story.lines.len(), MAX_STORY);
        assert_eq!(story.dropped, 5);
        assert_eq!(
            story.lines.front().map(|(_, shown)| text(shown)).as_deref(),
            Some("line 5")
        );
    }

    #[test]
    fn an_embedded_newline_is_a_line_boundary() {
        let lines = split_lines(vec![StyledRun::plain("one\n\nthree")]);
        let texts: Vec<String> = lines
            .iter()
            .map(|runs| runs.iter().map(|run| run.text.as_str()).collect())
            .collect();
        assert_eq!(texts, ["one", "", "three"]);
    }
    /// A condition alone raises its banner as it comes to hold, the first
    /// look aside, and its sound is called for.
    #[test]
    fn a_condition_alone_acts_as_the_character_changes() {
        use crate::condition::Condition;
        use crate::highlight::{HighlightFile, Matcher, Rule, Say};
        let mut file = HighlightFile::default();
        file.rules.insert(
            "stunned!".to_owned(),
            Rule {
                when: Some(Condition::Indicator {
                    id: "stunned".to_owned(),
                    active: true,
                }),
                alert: Some(Say::Words("Stunned!".to_owned())),
                sound: Some("ding.wav".to_owned()),
                ..Rule::default()
            },
        );
        let (matcher, problems) = Matcher::new(&file, "GS3:Ashryn");
        assert!(problems.is_empty(), "{problems:?}");
        let mut story = Story::default();
        story.highlight_with(Some(Arc::new(matcher)));
        let seen = |stunned: bool| {
            let mut state = GameState::default();
            state.status.set("stunned", stunned);
            Arc::new(hydra_session::Snapshot {
                state,
                lifecycle: State::Ready,
                generation: hydra_session::Generation::FIRST,
            })
        };
        let now = Instant::now();
        story.see_at(seen(false), now);
        story.see_at(seen(true), now + Duration::from_secs(1));
        let alerts: Vec<&str> = story
            .alerts_at(now + Duration::from_secs(1))
            .into_iter()
            .map(|(_, text)| text)
            .collect();
        assert_eq!(alerts, ["Stunned!"]);
        assert_eq!(story.calls().len(), 1);
        story.see_at(seen(true), now + Duration::from_secs(2));
        assert!(story.calls().is_empty(), "still stunned");
    }

    /// A picture is shown between the lines around it: the line under way
    /// ends before it, and the rest of its line is a line of its own. One
    /// on a stream that goes nowhere is not shown.
    #[test]
    fn a_picture_is_shown_between_its_lines() {
        let mut story = Story::default();
        heard(
            &mut story,
            concat!(
                "Before <sagaImage src=\"https://example.com/a.png\" alt=\"A\"/> after\n",
                "<sagaImage src=\"b.png\"/>\n",
                "<streamWindow id='room' title='Room' ifClosed='' resident='true'/>\n",
                "<pushStream id=\"room\"/><sagaImage src=\"c.png\"/><popStream/>\n",
                "The end.\n",
            ),
        );
        assert_eq!(
            shown(&story),
            [
                "Before ",
                "[picture https://example.com/a.png]",
                " after",
                "[picture b.png]",
                "The end.",
            ]
        );
        let Some((_, Shown::Picture(picture))) = story.lines.get(1) else {
            panic!("a picture");
        };
        assert_eq!(picture.alt.as_deref(), Some("A"));
    }

    /// A highlight's picture follows the line it found, named by the
    /// highlight, once in its cooldown; the file keeps it as written.
    #[test]
    fn a_highlights_picture_follows_its_line() {
        let file = crate::highlight::HighlightFile::parse(concat!(
            "[highlight.pumpkin]\n",
            "text = \"pumpkin\"\n",
            "picture = \"ebon/pumpkin.png\"\n",
            "cooldown = 60\n",
        ))
        .unwrap();
        assert_eq!(
            file.rules
                .get("pumpkin")
                .and_then(|rule| rule.picture.as_deref()),
            Some("ebon/pumpkin.png")
        );
        let (matcher, problems) = crate::highlight::Matcher::new(&file, "GS3:Ashryn");
        assert!(problems.is_empty(), "{problems:?}");
        let mut story = Story::default();
        story.highlight_with(Some(Arc::new(matcher)));
        heard(
            &mut story,
            concat!(
                "A carved pumpkin grins.\n",
                "Another pumpkin.\n",
                "The end.\n",
            ),
        );
        assert_eq!(
            shown(&story),
            [
                "A carved pumpkin grins.",
                "[picture ebon/pumpkin.png]",
                "Another pumpkin.",
                "The end.",
            ],
            "after its line, once in its cooldown"
        );
        let Some((_, Shown::Picture(picture))) = story.lines.get(1) else {
            panic!("a picture");
        };
        assert_eq!(picture.alt.as_deref(), Some("pumpkin"));
    }

    /// A banner Hydra raises itself is shown as a highlight's, and only the
    /// newest are kept; it calls for nothing else.
    #[test]
    fn a_banner_of_hydras_own_is_shown() {
        let mut story = Story::default();
        for n in 0..=MAX_ALERTS {
            story.alert(format!("Banner {n}"));
        }
        let shown: Vec<&str> = story
            .alerts_at(Instant::now())
            .into_iter()
            .map(|(_, text)| text)
            .collect();
        assert_eq!(shown.len(), MAX_ALERTS);
        assert_eq!(shown.first(), Some(&"Banner 1"), "the oldest went");
        assert!(story.calls().is_empty());
    }
    /// A line sets a flag for its seconds, on the game's clock, another
    /// clears it; a status lit is what a condition's indicator reads.
    #[test]
    fn a_line_sets_a_flag_and_lights_a_status() {
        use crate::condition::{Condition, World};
        use crate::highlight::{HighlightFile, Matcher};
        let file = HighlightFile::parse(concat!(
            "[highlight.ready]
text = \"You feel ready\"
",
            "flag = { name = \"ready\", seconds = 30 }
status = \"Primed\"
",
            "[highlight.spent]
text = \"You feel spent\"
",
            "flag = { name = \"ready\", clear = true }
",
        ))
        .expect("the file");
        let (matcher, problems) = Matcher::new(&file, "GS3:Ashryn");
        assert!(problems.is_empty(), "{problems:?}");
        let mut story = Story::default();
        story.highlight_with(Some(Arc::new(matcher)));
        let mut state = GameState::default();
        state.apply(&Frame::Prompt {
            time: "1000".to_owned(),
            text: ">".to_owned(),
        });
        story.see(Arc::new(hydra_session::Snapshot {
            state: state.clone(),
            lifecycle: State::Ready,
            generation: hydra_session::Generation::FIRST,
        }));
        heard(
            &mut story,
            "You feel ready.
<prompt time=\"1000\">&gt;</prompt>
",
        );
        assert!(story.flags.is_up("ready", Some(1029)));
        assert!(!story.flags.is_up("ready", Some(1030)), "for its seconds");
        // With no clock yet, a timed flag is not set: it could not be timed,
        // and set until cleared it would stay for ever.
        let mut early = Story::default();
        early.highlight_with(Some(Arc::new(Matcher::new(&file, "GS3:Ashryn").0)));
        heard(
            &mut early,
            "You feel ready.
",
        );
        assert!(!early.flags.is_up("ready", None));
        assert!(!early.flags.is_up("ready", Some(1000)), "not set at all");
        let primed = Condition::Indicator {
            id: "primed".to_owned(),
            active: true,
        };
        let world = World {
            state: &state,
            flags: &story.flags,
            statuses: &story.statuses,
            unix: 0,
        };
        assert!(primed.holds(&world), "a status is an indicator");
        heard(
            &mut story,
            "You feel spent.
<prompt time=\"1001\">&gt;</prompt>
",
        );
        assert!(!story.flags.is_up("ready", Some(1001)));
        assert!(story.statuses.is_up("primed", Some(5000)), "until cleared");
    }
    /// A trigger sends only once the character is ready to play, at its
    /// cooldown's pace: at 0, for every line it finds; at its own 3
    /// seconds, once for lines that come together.
    #[test]
    fn a_trigger_sends_when_ready_and_at_its_pace() {
        use crate::highlight::{HighlightFile, Matcher};
        let answering = |cooldown: &str| {
            let file = HighlightFile::parse(&format!(
                "[highlight.answer]\nregex = 'attacks (\\w+)'\nsend = \"look at $1\"\n{cooldown}"
            ))
            .expect("the file");
            let (matcher, problems) = Matcher::new(&file, "GS3:Ashryn");
            assert!(problems.is_empty(), "{problems:?}");
            let mut story = Story::default();
            story.highlight_with(Some(Arc::new(matcher)));
            story
        };
        let mut story = answering("cooldown = 0\n");
        let seen = |lifecycle| {
            Arc::new(hydra_session::Snapshot {
                state: GameState::default(),
                lifecycle,
                generation: hydra_session::Generation::FIRST,
            })
        };
        story.see(seen(State::Syncing));
        heard(
            &mut story,
            "It attacks you.\n<prompt time=\"1\">&gt;</prompt>\n",
        );
        assert!(story.sends().is_empty(), "not while logging in");
        story.see(seen(State::Ready));
        let lines: String = (0..7).map(|_| "It attacks you.\n").collect();
        heard(
            &mut story,
            &format!("{lines}<prompt time=\"2\">&gt;</prompt>\n"),
        );
        assert_eq!(story.sends(), vec!["look at you".to_owned(); 7]);
        let mut story = answering("");
        story.see(seen(State::Ready));
        heard(
            &mut story,
            &format!("{lines}<prompt time=\"2\">&gt;</prompt>\n"),
        );
        assert_eq!(
            story.sends(),
            ["look at you"],
            "its cooldown holds the rest"
        );
    }
}

#[cfg(test)]
mod lich_tests;

#[cfg(test)]
mod perf_tests;

#[cfg(test)]
mod fights_tests;
