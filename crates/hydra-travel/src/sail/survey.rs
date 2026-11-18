//! The sea survey: every sea of the ocean sailed for [`MOVES_A_SEA`] moves,
//! each move timed, to learn how long a room of each takes to cross.
//!
//! # What the player does, and what the survey does
//!
//! The player makes the ship ready and puts to sea, as for any voyage. The
//! survey then takes the wheel: it sails for the nearest sea not yet done,
//! wanders inside it until it has enough moves, and goes on to the nearest
//! sea left from wherever it is. No wind is called, so every move is the
//! ship's own pace.
//!
//! # A sea is wandered on long runs
//!
//! Inside a sea the ship is sent to the room of it farthest away by the
//! sea's own water, then from there to the farthest again: long straight
//! runs, the wheel touched seldom. Every move is counted to the sea of the
//! room it ends in, so moves made on the way to a sea count too.
//!
//! # A move is timed to the frame
//!
//! The move's moment is when the game's line for it is folded into the
//! model ([`Listener::hold_until_state`]), not the prompt's whole second.
//! A move that came while a line was being sent is not timed exactly, and
//! neither it nor the move after counts.
//!
//! # Weather, mishaps, storms
//!
//! Each move keeps the first sentence of the room's description, and the
//! weather read from it ([`weather`]): the words for each kind are those
//! seen in recorded voyages, and anything else is kept as unknown. A move
//! after which the anchor was raised or the sail let out again is a mishap
//! and does not count. Storm moves do not count toward a sea's moves; a
//! storm met in a sea keeps the ship there until [`STORM_MOVES`] of them
//! are timed, or [`CALM_ENDS_STORM`] moves in a row with no storm show it
//! over: a storm's rooms do not all read as storm.
//!
//! # Seas with no name
//!
//! Some rooms have no sea in the ocean's table. In one, the survey steps
//! into the Captain's Quarters and reads the captain's map, which names the
//! sea, and steps back to the helm; only when the wheel is not wanted at
//! the next room. A name read is kept against the room in the survey's own
//! file, never in the ocean's table; an answer with no name is kept whole.
//!
//! # The file
//!
//! One line of JSON per thing learned ([`Record`]), appended as it is
//! learned, so a survey stopped or cut off loses at most the move under
//! way, and started again it goes on from what the file holds.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hydra_map::{Heading, Navigator, Ocean, OceanRoom, Sailing};
use hydra_model::GameState;
use hydra_model::state::ship::aboard;
use hydra_session::SessionHandle;
use hydra_session::ask::Listener;
use serde::{Deserialize, Serialize};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use super::{Act, Runner, Sailed, Voyage};

/// The moves a sea needs, storms and mishaps not counted.
pub const MOVES_A_SEA: usize = 40;

/// The storm moves a storm met in a sea is held in that sea for.
pub const STORM_MOVES: usize = 20;

/// The moves in a row with no storm that end a storm's hold. A storm's
/// rooms do not all read as storm, so one calm room is not its end.
pub const CALM_ENDS_STORM: usize = 3;

/// How long the room the ship has moved into is waited for.
const ROOM_WAIT: Duration = Duration::from_secs(4);

/// How long one wait for a move lasts before the survey looks again.
const IDLE: Duration = Duration::from_secs(1);

/// The most times the survey is asked what is next: a day at sea.
const MOST_TURNS: u32 = 200_000;

/// The weather a room's description tells of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Weather {
    /// Blue water, gentle swell.
    Calm,
    /// Rain falling or coming, clouds gathering.
    Unsettled,
    /// Angry waves, wind and rain at the sails.
    Storm,
    /// Words not yet seen.
    Unknown,
}

impl Weather {
    /// In a word, for the report.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Calm => "calm",
            Self::Unsettled => "unsettled",
            Self::Storm => "storm",
            Self::Unknown => "unknown",
        }
    }
}

/// The weather `description`, a room of the ocean's, tells of: by words
/// seen in recorded voyages, a storm's first.
#[must_use]
pub fn weather(description: &str) -> Weather {
    const STORM: [&str; 8] = [
        "angry",
        "fury",
        "torment",
        "tortur",
        "churning",
        "heavy rain",
        "pounding",
        "come crashing down",
    ];
    const UNSETTLED: [&str; 5] = [
        "light rain",
        "impending rain",
        "storm builds",
        "deepen in hue",
        "charcoal grey clouds",
    ];
    const CALM: [&str; 4] = ["tranquil", "gently", "clear blue", "calm"];
    let text = description.to_lowercase();
    let any = |words: &[&str]| words.iter().any(|word| text.contains(word));
    if any(&STORM) {
        Weather::Storm
    } else if any(&UNSETTLED) {
        Weather::Unsettled
    } else if any(&CALM) {
        Weather::Calm
    } else {
        Weather::Unknown
    }
}

/// The first sentence of `description`.
fn first_sentence(description: &str) -> String {
    let text = description.trim();
    text.find(". ")
        .map_or(text, |end| text.get(..=end).unwrap_or(text))
        .to_owned()
}

/// One move timed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Move {
    /// When it came, in milliseconds since 1970.
    pub at_ms: u64,
    /// Milliseconds since the move before, when both were timed exactly.
    pub gap_ms: Option<u64>,
    /// The room of the ocean it ended in.
    pub room: i64,
    /// The heading it was made on.
    pub heading: String,
    /// Whether the heading was another than the move before's.
    pub turned: bool,
    /// The weather the room's description told of.
    pub weather: Weather,
    /// The description's first sentence.
    pub sky: String,
    /// What the survey sent since the move before.
    pub sent: Vec<String>,
    /// The anchor was raised or the sail let out again since the move
    /// before.
    pub mishap: bool,
}

impl Move {
    /// Whether it counts toward its sea's moves: timed, no mishap, no storm.
    #[must_use]
    pub fn counts(&self) -> bool {
        self.gap_ms.is_some() && !self.mishap && self.weather != Weather::Storm
    }
}

/// One line of the survey's file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Record {
    /// A move timed.
    Move(Move),
    /// The captain's map named a room's sea.
    Named {
        /// The room.
        room: i64,
        /// The sea the map named.
        sea: String,
    },
    /// The captain's map was looked at in a room and named no sea: what
    /// the game said.
    Unnamed {
        /// The room.
        room: i64,
        /// The game's answer.
        said: Vec<String>,
    },
}

/// The survey's file, as read and as added to.
#[derive(Clone, Debug, Default)]
pub struct Log {
    path: PathBuf,
    /// Every move, oldest first.
    pub moves: Vec<Move>,
    /// The seas the map named, by room.
    pub learned: HashMap<i64, String>,
    /// The rooms the map has been looked at in.
    pub looked: HashSet<i64>,
    /// The rooms named since the file was opened.
    pub named_now: Vec<(i64, String)>,
}

impl Log {
    /// The file at `path`, read if it is there.
    ///
    /// # Errors
    ///
    /// It is there and cannot be read, or a line of it is not a record.
    pub fn open(path: &Path) -> Result<Self, String> {
        let mut log = Self {
            path: path.to_owned(),
            ..Self::default()
        };
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(format!("{}: {error}", path.display())),
        };
        for (at, line) in text.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let record: Record = serde_json::from_str(line)
                .map_err(|error| format!("{}, line {}: {error}", path.display(), at + 1))?;
            log.take(record);
        }
        log.named_now.clear();
        Ok(log)
    }

    /// The file's path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Add `record` to the file and to what is known.
    ///
    /// # Errors
    ///
    /// The file cannot be written.
    pub fn add(&mut self, record: Record) -> Result<(), String> {
        let line = serde_json::to_string(&record).map_err(|error| error.to_string())?;
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
        }
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|error| format!("{}: {error}", self.path.display()))?;
        writeln!(file, "{line}").map_err(|error| format!("{}: {error}", self.path.display()))?;
        self.take(record);
        Ok(())
    }

    fn take(&mut self, record: Record) {
        match record {
            Record::Move(one) => self.moves.push(one),
            Record::Named { room, sea } => {
                self.looked.insert(room);
                self.named_now.push((room, sea.clone()));
                self.learned.insert(room, sea);
            }
            Record::Unnamed { room, .. } => {
                self.looked.insert(room);
            }
        }
    }

    /// The sea `room` is in: the ocean's table's, else the map's word.
    #[must_use]
    pub fn sea_of(&self, ocean: &Ocean, room: i64) -> Option<String> {
        let known = ocean.room(room)?;
        if known.sea.is_empty() {
            self.learned.get(&room).cloned()
        } else {
            Some(known.sea.clone())
        }
    }

    /// A room with no sea known, the map not yet looked at there.
    fn unnamed(&self, room: &OceanRoom) -> bool {
        room.sea.is_empty()
            && !self.learned.contains_key(&room.uid)
            && !self.looked.contains(&room.uid)
    }

    /// The moves of each sea.
    #[must_use]
    pub fn tallies(&self, ocean: &Ocean) -> BTreeMap<String, Tally> {
        let mut tallies: BTreeMap<String, Tally> = BTreeMap::new();
        for one in &self.moves {
            let Some(sea) = self.sea_of(ocean, one.room) else {
                continue;
            };
            let tally = tallies.entry(sea).or_default();
            if one.mishap {
                tally.mishaps += 1;
            }
            let Some(gap) = one.gap_ms else {
                continue;
            };
            if !one.mishap {
                tally.by_weather.entry(one.weather).or_default().push(gap);
            }
            if one.counts() {
                tally.counted += 1;
            }
        }
        tallies
    }

    /// Every sea there is to survey: the table's, and the map's words.
    fn seas(&self, ocean: &Ocean) -> BTreeSet<String> {
        ocean
            .rooms()
            .iter()
            .map(|room| room.sea.clone())
            .filter(|sea| !sea.is_empty())
            .chain(self.learned.values().cloned())
            .collect()
    }
}

/// One sea's moves.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    /// The moves that count toward it.
    pub counted: usize,
    /// The gaps timed, in milliseconds, by weather; mishaps left out.
    pub by_weather: BTreeMap<Weather, Vec<u64>>,
    /// Moves after a mishap.
    pub mishaps: usize,
}

impl Tally {
    /// Whether it has its moves.
    #[must_use]
    pub const fn done(&self) -> bool {
        self.counted >= MOVES_A_SEA
    }

    /// The storm moves timed.
    #[must_use]
    pub fn storms(&self) -> usize {
        self.by_weather.get(&Weather::Storm).map_or(0, Vec::len)
    }

    /// The gaps that count, in milliseconds.
    #[must_use]
    pub fn counted_gaps(&self) -> Vec<u64> {
        self.by_weather
            .iter()
            .filter(|(weather, _)| **weather != Weather::Storm)
            .flat_map(|(_, gaps)| gaps.iter().copied())
            .collect()
    }
}

/// What the survey sails for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// A sea, by its name.
    Sea(String),
    /// The nearest room with no sea known, to read the map there.
    Unnamed,
}

/// The rooms reached from `from` by water a ship sails, through rooms
/// `inside` allows, and how many rooms away each is.
fn reach(ocean: &Ocean, from: i64, inside: impl Fn(&OceanRoom) -> bool) -> HashMap<i64, u32> {
    let mut away = HashMap::from([(from, 0)]);
    let mut next = VecDeque::from([from]);
    while let Some(uid) = next.pop_front() {
        let (Some(here), Some(&crossed)) = (ocean.room(uid), away.get(&uid)) else {
            continue;
        };
        for heading in Heading::ALL {
            if !ocean.runs_true(here, heading) {
                continue;
            }
            let Some(there) = here.toward(heading).and_then(|uid| ocean.room(uid)) else {
                continue;
            };
            if there.odd || !inside(there) || away.contains_key(&there.uid) {
                continue;
            }
            away.insert(there.uid, crossed + 1);
            next.push_back(there.uid);
        }
    }
    away
}

/// A room a leg may end in: not a port's, where turning to it docks.
fn a_goal(ocean: &Ocean, room: i64) -> bool {
    ocean.port_at(room).is_none()
}

/// The sea a storm holds the ship in: the sea of the latest storm move
/// among the last [`CALM_ENDS_STORM`], while it has fewer than
/// [`STORM_MOVES`]. A storm met where no sea is known holds nothing.
#[must_use]
pub fn storm_hold(ocean: &Ocean, log: &Log) -> Option<String> {
    let storm = log
        .moves
        .iter()
        .rev()
        .take(CALM_ENDS_STORM)
        .find(|one| one.weather == Weather::Storm)?;
    let sea = log.sea_of(ocean, storm.room)?;
    let short = log
        .tallies(ocean)
        .get(&sea)
        .is_some_and(|tally| tally.storms() < STORM_MOVES);
    short.then_some(sea)
}

/// The sea to sail for next from `here`: `only`, while it is not done; else
/// the nearest not done; else the nearest room with no sea known. `None`
/// when everything is done.
#[must_use]
pub fn next_target(ocean: &Ocean, log: &Log, here: i64, only: Option<&str>) -> Option<Target> {
    let tallies = log.tallies(ocean);
    let done = |sea: &str| tallies.get(sea).is_some_and(Tally::done);
    if let Some(only) = only {
        return (!done(only)).then(|| Target::Sea(only.to_owned()));
    }
    let away = reach(ocean, here, |_| true);
    let nearest = ocean
        .rooms()
        .iter()
        .filter_map(|room| {
            let sea = log.sea_of(ocean, room.uid)?;
            if done(&sea) {
                return None;
            }
            Some((*away.get(&room.uid)?, sea))
        })
        .min();
    if let Some((_, sea)) = nearest {
        return Some(Target::Sea(sea));
    }
    ocean
        .rooms()
        .iter()
        .any(|room| log.unnamed(room) && away.contains_key(&room.uid))
        .then_some(Target::Unnamed)
}

/// Where the next leg from `here` ends, sailing for `target`.
#[must_use]
pub fn leg_goal(ocean: &Ocean, log: &Log, here: i64, target: &Target) -> Option<i64> {
    match target {
        Target::Unnamed => {
            let away = reach(ocean, here, |_| true);
            ocean
                .rooms()
                .iter()
                .filter(|room| room.uid != here && log.unnamed(room) && a_goal(ocean, room.uid))
                .filter_map(|room| Some((*away.get(&room.uid)?, room.uid)))
                .min()
                .map(|(_, uid)| uid)
        }
        Target::Sea(sea) => {
            // A sea only the map has named is the rooms it named and the
            // rooms with no name yet beside them.
            let tabled = ocean.rooms().iter().any(|room| room.sea == *sea);
            let of_it = |room: &OceanRoom| {
                log.sea_of(ocean, room.uid).as_deref() == Some(sea.as_str())
                    || (!tabled && log.unnamed(room))
            };
            let inside = ocean.room(here).is_some_and(&of_it);
            if inside {
                let away = reach(ocean, here, of_it);
                let farthest = away
                    .iter()
                    .filter(|(uid, crossed)| **crossed > 0 && a_goal(ocean, **uid))
                    .map(|(uid, crossed)| (*crossed, std::cmp::Reverse(*uid)))
                    .max();
                if let Some((_, std::cmp::Reverse(uid))) = farthest {
                    return Some(uid);
                }
            }
            // Out of it, or it is one room: its nearest room, by any water.
            let away = reach(ocean, here, |_| true);
            ocean
                .rooms()
                .iter()
                .filter(|room| room.uid != here && of_it(room) && a_goal(ocean, room.uid))
                .filter_map(|room| Some((*away.get(&room.uid)?, room.uid)))
                .min()
                .map(|(_, uid)| uid)
        }
    }
}

/// The port nearest `here`, by rooms.
#[must_use]
pub fn nearest_port(ocean: &Ocean, here: i64) -> Option<&str> {
    let away = reach(ocean, here, |_| true);
    ocean
        .ports()
        .iter()
        .filter_map(|port| Some((*away.get(&port.uid)?, port.name.as_str())))
        .min()
        .map(|(_, name)| name)
}

/// What the survey tells as it goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    /// Begun: the file, and how many moves it held already.
    Started {
        /// The survey's file.
        path: PathBuf,
        /// The moves it held.
        moves: usize,
    },
    /// Sailing for this, so many rooms off.
    Bound {
        /// The sea, or none for a room with no sea known.
        sea: Option<String>,
        /// The rooms to its nearest room.
        rooms: usize,
    },
    /// A move timed: its sea, and that sea's moves counted so far.
    Moved {
        /// The sea, when known.
        sea: Option<String>,
        /// Its moves counted.
        counted: usize,
    },
    /// A sea has its moves.
    SeaDone(String),
    /// The map named a room's sea.
    Named {
        /// The room.
        room: i64,
        /// The sea.
        sea: String,
    },
    /// Anything else worth a word.
    Note(String),
}

/// Survey the seas from where `handle`'s character's ship is, at sea, into
/// the file at `path`: every sea, or `only` one. Ends when every sea has its
/// moves, when it cannot go on, or when `stop` is cancelled; the ship is
/// left at sea, sailing on.
///
/// # Errors
///
/// The survey's file cannot be read or written.
pub async fn survey(
    handle: &SessionHandle,
    stop: &CancellationToken,
    ocean: &Ocean,
    path: &Path,
    only: Option<&str>,
    mut said: impl FnMut(Said),
) -> Result<Sailed, String> {
    let mut log = Log::open(path)?;
    let Some(listener) = Listener::join(handle, stop.clone()).await else {
        return Ok(Sailed::Lost);
    };
    let mut runner = Runner {
        listener,
        wheel: None,
    };
    said(Said::Started {
        path: path.to_owned(),
        moves: log.moves.len(),
    });
    let mut sea = Sea::new(only);
    let sailed = sea.sail(&mut runner, ocean, &mut log, &mut said).await;
    Ok(match sailed {
        Ok(()) => Sailed::Arrived,
        Err(sailed) => sailed,
    })
}

/// A survey under way.
struct Sea<'a> {
    only: Option<&'a str>,
    navigator: Navigator,
    began: Instant,
    /// The moves the game had told of when last looked.
    moves: u32,
    /// When the last move timed exactly came, in milliseconds since 1970.
    last_exact: Option<u64>,
    /// The heading of the move before.
    heading: Option<String>,
    /// What was sent since the move before.
    sent: Vec<String>,
    /// What is sailed for, and the leg under way toward it.
    target: Option<Target>,
    leg: Option<Voyage>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

impl<'a> Sea<'a> {
    fn new(only: Option<&'a str>) -> Self {
        Self {
            only,
            navigator: Navigator::default(),
            began: Instant::now(),
            moves: 0,
            last_exact: None,
            heading: None,
            sent: Vec::new(),
            target: None,
            leg: None,
        }
    }

    async fn sail(
        &mut self,
        runner: &mut Runner,
        ocean: &Ocean,
        log: &mut Log,
        said: &mut impl FnMut(Said),
    ) -> Result<(), Sailed> {
        self.moves = runner.state().ship.moves;
        for _ in 0..MOST_TURNS {
            let state = runner.state().into_owned();
            let here = self.here(ocean, &state)?;
            // A move came while a line was sent: not timed exactly.
            if state.ship.moves != self.moves {
                self.moved(runner, ocean, log, said, false).await?;
                continue;
            }
            let Some(target) = self.aim(ocean, log, here, said) else {
                said(Said::Note(match nearest_port(ocean, here) {
                    Some(port) => {
                        format!(
                            "every sea has its moves. The ship sails on; the nearest port is {port}"
                        )
                    }
                    None => "every sea has its moves. The ship sails on".to_owned(),
                }));
                return Ok(());
            };
            if self.leg.is_none() {
                let Some(goal) = leg_goal(ocean, log, here, &target) else {
                    return Err(Sailed::Halted(
                        "I find no water to sail for the next sea.".to_owned(),
                    ));
                };
                self.leg = Some(Voyage::passing(goal, self.began.elapsed().as_secs()));
            }
            let Some(leg) = self.leg.as_mut() else {
                continue;
            };
            let at = self.navigator.fix(ocean, &runner.state());
            let now = self.began.elapsed().as_secs();
            let act = leg.next(ocean, &runner.state(), at, now);
            for note in leg.notes() {
                said(Said::Note(note));
            }
            match act {
                Act::Send(line) => {
                    self.sent.push(line.clone());
                    runner.send(&line).await?;
                }
                Act::Wait => {
                    let seen = self.moves;
                    let moved = runner
                        .listener
                        .hold_until_state(IDLE, |state| state.ship.moves != seen)
                        .await?;
                    if moved {
                        self.moved(runner, ocean, log, said, true).await?;
                    }
                }
                Act::Done => self.leg = None,
                Act::Stop(why) => return Err(Sailed::Halted(why)),
            }
        }
        Err(Sailed::Halted(
            "the survey has gone on too long, so I have let go of the wheel.".to_owned(),
        ))
    }

    /// The room the ship is in, or why there is none.
    fn here(&mut self, ocean: &Ocean, state: &GameState) -> Result<i64, Sailed> {
        if state.room.title.is_some() && aboard(&state.room).is_none() {
            return Err(Sailed::Halted("you have left the ship.".to_owned()));
        }
        match self.navigator.fix(ocean, state) {
            Sailing::At { room, .. } => Ok(room),
            Sailing::Docked { .. } => Err(Sailed::Halted(
                "the ship is in port: put to sea first, and survey again.".to_owned(),
            )),
            Sailing::Ashore => Err(Sailed::Halted(
                "you are not aboard your ship at sea.".to_owned(),
            )),
            Sailing::Lost => Err(Sailed::Halted(
                "I have lost the ship's place: look at the ocean, and survey again.".to_owned(),
            )),
        }
    }

    /// What to sail for now: a storm met in a sea holds the ship there
    /// until it has its storm moves; else [`next_target`]. A change of it
    /// ends the leg under way.
    fn aim(
        &mut self,
        ocean: &Ocean,
        log: &Log,
        here: i64,
        said: &mut impl FnMut(Said),
    ) -> Option<Target> {
        let target = storm_hold(ocean, log)
            .map(Target::Sea)
            .or_else(|| next_target(ocean, log, here, self.only))?;
        if self.target.as_ref() != Some(&target) {
            self.leg = None;
            let rooms = leg_goal(ocean, log, here, &target)
                .and_then(|goal| ocean.course(here, goal))
                .map_or(0, |course| course.rooms.len());
            let sea = match &target {
                Target::Sea(sea) => Some(sea.clone()),
                Target::Unnamed => None,
            };
            if log.sea_of(ocean, here) != sea || sea.is_none() {
                said(Said::Bound { sea, rooms });
            }
            self.target = Some(target.clone());
        }
        Some(target)
    }

    /// A move has come: wait for its room, record it, and read the map in a
    /// room with no sea known. `exact`: it was seen as it came.
    async fn moved(
        &mut self,
        runner: &mut Runner,
        ocean: &Ocean,
        log: &mut Log,
        said: &mut impl FnMut(Said),
        exact: bool,
    ) -> Result<(), Sailed> {
        let at_ms = now_ms();
        let jumped = runner.state().ship.moves != self.moves.wrapping_add(1);
        let exact = exact && !jumped;
        let moves = runner.state().ship.moves;
        self.moves = moves;
        // The room the game states for it, when the ocean is watched.
        runner
            .listener
            .hold_until_state(ROOM_WAIT, |state| {
                state
                    .ship
                    .waters
                    .as_ref()
                    .is_some_and(|waters| waters.as_of == moves && waters.uid.is_some())
            })
            .await?;
        let state = runner.state().into_owned();
        let room = self.here(ocean, &state)?;
        let heading = state
            .ship
            .legs
            .back()
            .map(|leg| leg.heading.clone())
            .unwrap_or_default();
        let description = state
            .ship
            .waters
            .as_ref()
            .filter(|waters| waters.as_of == moves)
            .map(|waters| waters.description.clone())
            .unwrap_or_default();
        let sent = std::mem::take(&mut self.sent);
        let mishap = sent
            .iter()
            .any(|line| line == "push capstan" || line == "lower sail");
        let gap_ms = if exact {
            self.last_exact.map(|last| at_ms.saturating_sub(last))
        } else {
            None
        };
        self.last_exact = exact.then_some(at_ms);
        let turned = self
            .heading
            .as_ref()
            .is_some_and(|before| *before != heading);
        self.heading = Some(heading.clone());
        let one = Move {
            at_ms,
            gap_ms,
            room,
            heading,
            turned,
            weather: weather(&description),
            sky: first_sentence(&description),
            sent,
            mishap,
        };
        log.add(Record::Move(one)).map_err(Sailed::Halted)?;
        let sea = log.sea_of(ocean, room);
        let counted = sea
            .as_ref()
            .and_then(|sea| log.tallies(ocean).get(sea).map(|tally| tally.counted))
            .unwrap_or(0);
        said(Said::Moved {
            sea: sea.clone(),
            counted,
        });
        if let Some(sea) = &sea
            && counted == MOVES_A_SEA
            && log.moves.last().is_some_and(Move::counts)
        {
            said(Said::SeaDone(sea.clone()));
        }
        if sea.is_none() && !log.looked.contains(&room) && self.free_of_the_wheel(ocean, &state) {
            self.read_the_map(runner, log, said, room).await?;
        }
        Ok(())
    }

    /// Whether the wheel is not wanted at the next room: the leg goes on
    /// past it the way the wheel holds, and the character is at the helm.
    fn free_of_the_wheel(&self, ocean: &Ocean, state: &GameState) -> bool {
        let at_helm = aboard(&state.room).is_some_and(|deck| deck.deck == "Helm");
        let held = state
            .ship
            .gear
            .wheel
            .as_deref()
            .and_then(|wheel| wheel.strip_prefix("to the "))
            .and_then(Heading::named);
        let course = self.leg.as_ref().map(Voyage::course).unwrap_or_default();
        let (Some(held), Some(&next), Some(&after)) = (held, course.get(1), course.get(2)) else {
            return false;
        };
        at_helm && ocean.room(next).and_then(|room| room.toward(held)) == Some(after)
    }

    /// Into the Captain's Quarters, the map read, and back to the helm.
    async fn read_the_map(
        &mut self,
        runner: &mut Runner,
        log: &mut Log,
        said: &mut impl FnMut(Said),
        room: i64,
    ) -> Result<(), Sailed> {
        self.send(runner, "go door").await?;
        let deck = aboard(&runner.state().room).map(|deck| deck.deck);
        if deck.as_deref() != Some("Captain's Quarters") {
            return Ok(());
        }
        let reply = runner
            .listener
            .ask(
                "look map",
                hydra_session::Origin::Travel,
                super::ANSWER_WAIT,
            )
            .await?;
        self.sent.push("look map".to_owned());
        let moves = runner.state().ship.moves;
        let chart = runner
            .state()
            .ship
            .chart
            .as_ref()
            .filter(|chart| chart.as_of == moves)
            .map(|chart| chart.sea.clone());
        // A move under way while the map was read is the room after.
        let record = match chart {
            Some(sea) if moves == self.moves => {
                said(Said::Named {
                    room,
                    sea: sea.clone(),
                });
                Record::Named { room, sea }
            }
            _ => Record::Unnamed {
                room,
                said: reply.texts(),
            },
        };
        log.add(record).map_err(Sailed::Halted)?;
        self.send(runner, "out").await
    }

    async fn send(&mut self, runner: &mut Runner, line: &str) -> Result<(), Sailed> {
        self.sent.push(line.to_owned());
        runner.send(line).await
    }
}

/// The survey so far, in lines: each sea with moves, by ocean, then what is
/// left and the rooms named.
#[must_use]
pub fn report(ocean: &Ocean, log: &Log) -> Vec<String> {
    let tallies = log.tallies(ocean);
    let ocean_of = |sea: &str| {
        ocean
            .rooms()
            .iter()
            .find(|room| room.sea == sea || log.learned.get(&room.uid).is_some_and(|it| it == sea))
            .map_or_else(String::new, |room| room.ocean.clone())
    };
    let mut lines = vec![format!(
        "Sea survey: {} moves in {}.",
        log.moves.len(),
        log.path().display()
    )];
    let mut by_ocean: BTreeMap<String, Vec<(&String, &Tally)>> = BTreeMap::new();
    for (sea, tally) in &tallies {
        by_ocean
            .entry(ocean_of(sea))
            .or_default()
            .push((sea, tally));
    }
    for (name, seas) in by_ocean {
        lines.push(format!("{name}:"));
        for (sea, tally) in seas {
            let mut line = format!("  {sea}: {}", spread(&tally.counted_gaps()));
            for (weather, gaps) in &tally.by_weather {
                let _ = write!(line, "; {} {}", weather.word(), spread(gaps));
            }
            if tally.mishaps > 0 {
                let _ = write!(line, "; {} after a mishap", tally.mishaps);
            }
            if !tally.done() {
                let _ = write!(line, " (needs {} more)", MOVES_A_SEA - tally.counted);
            }
            lines.push(line);
        }
    }
    let left: Vec<String> = log
        .seas(ocean)
        .into_iter()
        .filter(|sea| !tallies.get(sea).is_some_and(Tally::done))
        .collect();
    let unnamed = ocean
        .rooms()
        .iter()
        .filter(|room| log.unnamed(room))
        .count();
    lines.push(format!(
        "Left: {} seas{}{}.",
        left.len(),
        if left.is_empty() { "" } else { ": " },
        left.join(", ")
    ));
    if unnamed > 0 {
        lines.push(format!("{unnamed} rooms have no sea known yet."));
    }
    if !log.learned.is_empty() {
        let mut named: Vec<(&i64, &String)> = log.learned.iter().collect();
        named.sort();
        let named: Vec<String> = named
            .into_iter()
            .map(|(room, sea)| format!("{room} {sea}"))
            .collect();
        lines.push(format!("Rooms named by the map: {}.", named.join(", ")));
    }
    lines
}

/// `n moves, 17.5 s (median 17.0, 13.0-23.0)`.
fn spread(gaps: &[u64]) -> String {
    if gaps.is_empty() {
        return "no moves".to_owned();
    }
    let mut sorted = gaps.to_vec();
    sorted.sort_unstable();
    let count = u64::try_from(sorted.len()).unwrap_or(u64::MAX);
    let mean = sorted.iter().sum::<u64>() / count.max(1);
    let middle = sorted.len() / 2;
    let median = match (sorted.len().is_multiple_of(2), middle.checked_sub(1)) {
        (true, Some(before)) => sorted[before].midpoint(sorted[middle]),
        _ => sorted[middle],
    };
    format!(
        "{} moves, {} s (median {}, {}-{})",
        sorted.len(),
        seconds(mean),
        seconds(median),
        seconds(sorted[0]),
        seconds(sorted[sorted.len() - 1])
    )
}

/// Milliseconds as seconds to a tenth: `17.5`.
fn seconds(ms: u64) -> String {
    let tenths = (ms + 50) / 100;
    format!("{}.{}", tenths / 10, tenths % 10)
}

#[cfg(test)]
mod tests {
    use hydra_map::ocean;

    use super::*;

    fn built_in() -> &'static Ocean {
        ocean().as_ref().expect("the tables read")
    }

    fn a_move(room: i64, gap_ms: Option<u64>, weather: Weather) -> Move {
        Move {
            at_ms: 0,
            gap_ms,
            room,
            heading: "north".to_owned(),
            turned: false,
            weather,
            sky: String::new(),
            sent: Vec::new(),
            mishap: false,
        }
    }

    /// The words of recorded voyages, read as their weather.
    #[test]
    fn a_rooms_words_tell_its_weather() {
        assert_eq!(
            weather("The oceans tranquil blue water ripples quietly under a cool breeze."),
            Weather::Calm
        );
        assert_eq!(
            weather("Rising and falling gently, the swell of the ocean moves to and fro."),
            Weather::Calm
        );
        assert_eq!(
            weather("A light rain begins to fall, plinking against the oceans surface."),
            Weather::Unsettled
        );
        assert_eq!(
            weather(
                "The skies deepen in hue, the pale blue changing to dark orange and then hazy grey as a storm builds in the distance."
            ),
            Weather::Unsettled
        );
        assert_eq!(
            weather("Dark, angry waves rise up, only to come pounding down into the ocean."),
            Weather::Storm
        );
        assert_eq!(
            weather("A heavy rain begins to fall, slamming against the oceans surface."),
            Weather::Storm
        );
        assert_eq!(
            weather(
                "Rising up, giant waves come crashing down, releasing nature's indomitable fury."
            ),
            Weather::Storm
        );
        assert_eq!(weather("Something never seen."), Weather::Unknown);
        assert_eq!(first_sentence("One thing. Another."), "One thing.");
    }

    /// The file written and read back: every record, and what they say.
    #[test]
    fn the_file_is_read_back_as_written() {
        let dir = std::env::temp_dir().join(format!("hydra-sea-survey-{}", std::process::id()));
        let path = dir.join("sea.jsonl");
        let _ = fs::remove_file(&path);
        let mut log = Log::open(&path).expect("no file yet");
        log.add(Record::Move(a_move(7_116_361, Some(17_000), Weather::Calm)))
            .expect("written");
        log.add(Record::Named {
            room: 7_143_200,
            sea: "Sea of Galthan".to_owned(),
        })
        .expect("written");
        log.add(Record::Unnamed {
            room: 7_143_201,
            said: vec!["The map is a blur.".to_owned()],
        })
        .expect("written");
        let read = Log::open(&path).expect("read back");
        assert_eq!(read.moves, log.moves);
        assert_eq!(
            read.learned.get(&7_143_200).map(String::as_str),
            Some("Sea of Galthan")
        );
        assert!(read.looked.contains(&7_143_201));
        assert!(read.named_now.is_empty(), "named before it was opened");
        let _ = fs::remove_dir_all(&dir);
    }

    /// A storm whose rooms read storm and calm in turn holds the ship in its
    /// sea; three calm moves in a row let it go.
    #[test]
    fn a_calm_room_in_a_storm_does_not_end_its_hold() {
        let ocean = built_in();
        let mut log = Log::default();
        for _ in 0..3 {
            log.moves
                .push(a_move(7_116_176, Some(20_000), Weather::Storm));
            log.moves
                .push(a_move(7_116_170, Some(20_000), Weather::Unknown));
            assert_eq!(storm_hold(ocean, &log).as_deref(), Some("East Blue"));
        }
        log.moves
            .push(a_move(7_116_176, Some(20_000), Weather::Unknown));
        assert_eq!(storm_hold(ocean, &log).as_deref(), Some("East Blue"));
        log.moves
            .push(a_move(7_116_170, Some(20_000), Weather::Unknown));
        assert_eq!(storm_hold(ocean, &log), None);
    }

    /// Storms, mishaps and moves not timed do not count toward a sea.
    #[test]
    fn only_timed_calm_moves_count() {
        let ocean = built_in();
        let mut log = Log::default();
        log.moves
            .push(a_move(7_116_361, Some(17_000), Weather::Calm));
        log.moves.push(a_move(7_116_361, None, Weather::Calm));
        log.moves
            .push(a_move(7_116_361, Some(33_000), Weather::Storm));
        let mut mishap = a_move(7_116_361, Some(40_000), Weather::Calm);
        mishap.mishap = true;
        log.moves.push(mishap);
        let tallies = log.tallies(ocean);
        let kestrel = tallies.get("Kestrel Sea").expect("its moves");
        assert_eq!(kestrel.counted, 1);
        assert_eq!(kestrel.storms(), 1);
        assert_eq!(kestrel.mishaps, 1);
        assert_eq!(kestrel.counted_gaps(), [17_000]);
    }

    /// Off Solhaven, the sea sailed for first is the one it lies in; done,
    /// a sea beside it.
    #[test]
    fn the_nearest_sea_not_done_is_sailed_for() {
        let ocean = built_in();
        let solhaven = 7_116_362;
        let mut log = Log::default();
        assert_eq!(
            next_target(ocean, &log, solhaven, None),
            Some(Target::Sea("Kestrel Sea".to_owned()))
        );
        for _ in 0..MOVES_A_SEA {
            log.moves
                .push(a_move(7_116_361, Some(17_000), Weather::Calm));
        }
        let Some(Target::Sea(next)) = next_target(ocean, &log, solhaven, None) else {
            panic!("a sea left");
        };
        assert_ne!(next, "Kestrel Sea");
        assert_eq!(
            next_target(ocean, &log, solhaven, Some("Kestrel Sea")),
            None
        );
    }

    /// Inside a sea a leg ends far off in it, never at a port; outside, at
    /// its nearest room.
    #[test]
    fn a_leg_inside_a_sea_is_a_long_run_in_it() {
        let ocean = built_in();
        let log = Log::default();
        let solhaven = 7_116_362;
        let kestrel = Target::Sea("Kestrel Sea".to_owned());
        let goal = leg_goal(ocean, &log, solhaven, &kestrel).expect("a goal");
        assert_eq!(log.sea_of(ocean, goal).as_deref(), Some("Kestrel Sea"));
        assert!(ocean.port_at(goal).is_none());
        let rooms = ocean.course(solhaven, goal).expect("a course").rooms.len();
        assert!(rooms >= 5, "{rooms} rooms");
        let lazuli = Target::Sea("Sea of Lazuli".to_owned());
        let goal = leg_goal(ocean, &log, solhaven, &lazuli).expect("a goal");
        assert_eq!(log.sea_of(ocean, goal).as_deref(), Some("Sea of Lazuli"));
    }

    /// The rooms with no sea are sailed for once every named sea is done,
    /// and a room the map was read in is not sailed for again.
    #[test]
    fn rooms_with_no_sea_are_sailed_for_last() {
        let ocean = built_in();
        let mut log = Log::default();
        for sea in log.seas(ocean) {
            let room = ocean
                .rooms()
                .iter()
                .find(|room| room.sea == sea)
                .expect("a room")
                .uid;
            for _ in 0..MOVES_A_SEA {
                log.moves.push(a_move(room, Some(17_000), Weather::Calm));
            }
        }
        let solhaven = 7_116_362;
        assert_eq!(
            next_target(ocean, &log, solhaven, None),
            Some(Target::Unnamed)
        );
        let goal = leg_goal(ocean, &log, solhaven, &Target::Unnamed).expect("a goal");
        assert!(ocean.room(goal).expect("a room").sea.is_empty());
        log.looked.insert(goal);
        assert_ne!(
            leg_goal(ocean, &log, solhaven, &Target::Unnamed),
            Some(goal)
        );
    }

    #[test]
    fn the_report_says_each_sea_and_what_is_left() {
        let ocean = built_in();
        let mut log = Log::default();
        log.moves
            .push(a_move(7_116_361, Some(17_000), Weather::Calm));
        log.moves
            .push(a_move(7_116_361, Some(19_000), Weather::Calm));
        let lines = report(ocean, &log);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("Kestrel Sea: 2 moves, 18.0 s")),
            "{lines:#?}"
        );
        assert!(
            lines.iter().any(|line| line.starts_with("Left: 38 seas")),
            "{lines:#?}"
        );
        assert_eq!(
            spread(&[13_000, 23_000, 17_000]),
            "3 moves, 17.7 s (median 17.0, 13.0-23.0)"
        );
    }
}
