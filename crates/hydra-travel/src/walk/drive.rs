//! The thin `async` layer round [`Trip`]: what has the socket and the
//! clock. It joins the session (`SessionHandle::join`), keeps its own
//! [`GameState`] by folding the frames that follow, says where the character
//! is, sends what the trip says to send, does its [`Deed`]s (`deeds`), and
//! stops when told.
//!
//! # When it stops
//!
//! - **Stopped**: `.stop`, `.go2 stop`, or another `.go2`.
//! - **Handed to Lich**: one of the player's Lich scripts sent a move while
//!   Hydra walked. Hydra hands over control rather than fight it: there is no
//!   telling whether that script will go on moving the character, and two
//!   walkers pulling one character apart get neither where they mean to go.
//! - **Lost**: the connection dropped or the session ended. A walk does not
//!   outlive the connection it set out on, and sends nothing after.
//! - **Halted**: a rule of the walk stopped it, such as `stop_for_dead`
//!   beside someone dead.
//!
//! A walk that cannot tell where it is for [`LOST_WAIT`] ends, rather than
//! wait for ever -- unless a crossing is waiting on the game to carry the
//! walker or answer it: a caravan's sleigh is on no map, and the ride is
//! waited out, for [`RIDE_WAIT`] at most.
//!
//! # Nothing is sent into roundtime
//!
//! A search is followed by roundtime, and so are climbs and many other
//! steps: a command sent into it is only told to wait. So after any single
//! command -- a search, a climb, a step of a crossing -- nothing more is
//! sent until the game's prompt has closed its answer ([`ANSWER_WAIT`] at
//! most), which is when its roundtime is known; and then nothing until the
//! roundtime is over. Plain moves sent ahead in a batch cause none, and a
//! batch begins only out of roundtime.
//!
//! # What a stop sends
//!
//! A stop is not a reason to send more, with **one exception**: what a
//! crossing put away is asked back, **one command each and nothing else**,
//! since where the walker stands it may not even be able to hold a shield;
//! and a key a crossing took out goes back first, so the walk finishes up
//! and leaves the character safe. Nothing is waited for. What was not seen
//! back is in [`Walked`], for the player to be told. A stance or a language
//! is not put back on a stop. A walk that lost its connection sends nothing
//! at all.

mod confluence;
mod deeds;
mod preflight;
mod solve;

pub use confluence::{ELEMENT, LAST_INSTABILITY};

use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use cena_map::{Map, Origin as Whence, RoomId};
use hydra_model::state::group::{self, GroupEvent};
use hydra_model::{ChunkLine, GameState};
use hydra_protocol::Frame;
use hydra_session::{Event, Origin, SessionHandle, State};
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::{RecvError, TryRecvError};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use super::hands::{Stored, take_back};
use super::{Deed, Now, Said, Trip, Why, kept};
use crate::facts::walker_from;
use crate::settings::TravelSettings;

/// How long a [`Said::Hold`] waits for the game before ticking anyway: the
/// trip's own timeouts only run when it is ticked.
pub const BEAT: Duration = Duration::from_millis(250);

/// How long, after a single command, the walk waits for the prompt that
/// closes its answer before it sends anything else.
pub const ANSWER_WAIT: Duration = Duration::from_secs(3);

/// The longest roundtime waited out before the walk goes on regardless:
/// the game's own `...wait` then answers, and the trip waits as told.
const LONGEST_ROUNDTIME: Duration = Duration::from_mins(1);

/// How long the walker may not know where it is before the walk ends.
pub const LOST_WAIT: Duration = Duration::from_secs(10);

/// [`LOST_WAIT`] while a crossing waits to be carried: as long as the
/// crossing itself would wait for the game's word.
pub const RIDE_WAIT: Duration = Duration::from_millis(super::run::MAX_WAIT_MS);

/// How long one command of a deed may go unanswered: long enough for a
/// society power's answer.
pub const DEED_DEADLINE: Duration = Duration::from_secs(3);

/// How long the walker waits for its group before going on without it.
pub const FOLLOW_WAIT: Duration = Duration::from_secs(30);

/// What a walk starts from: the character's travel settings, its memories,
/// and where it was last known to be.
#[derive(Debug, Clone, Default)]
pub struct Setting {
    /// The Travel page's settings.
    pub settings: TravelSettings,
    /// What earlier crossings wrote down.
    pub memories: BTreeMap<String, String>,
    /// The travel file's last room: a tie-breaker, never a fact.
    pub last_room: Option<u32>,
    /// The names the player saved, for a routine's walk to a place.
    pub targets: BTreeMap<String, Vec<u32>>,
    /// Into the Elemental Confluence first: by an instability
    /// of the walker's element (`drive::confluence`).
    pub into: Option<super::instability::Into>,
    /// `.go2`'s `--instability=<room>`: the instability to use.
    pub instability_at: Option<u32>,
    /// The instabilities seen lately on this game, as the travel file keeps
    /// them.
    pub instabilities: Vec<super::instability::Seen>,
    /// Seconds since 1970, now: what "lately" is measured from.
    pub now: u64,
}

/// How a walk ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    /// The walker reached the goal.
    Arrived,
    /// The trip gave up, and why.
    Failed(Why),
    /// The player stopped it.
    Stopped,
    /// One of the player's Lich scripts sent a move, and Hydra let go.
    HandedToLich(String),
    /// The connection dropped, or the session ended.
    Lost,
    /// A rule of the walk stopped it, in words.
    Halted(String),
    /// The map names a spell that is not in the spell table.
    UnknownSpell(String),
}

/// What a finished walk leaves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Walked {
    /// How it ended.
    pub ended: Ended,
    /// The last room the walk knew itself to be in.
    pub last_room: Option<RoomId>,
    /// A typeahead the game's refusal named, to keep as the setting.
    pub typeahead: Option<u32>,
    /// Exits the game said do not exist, as `(from, to)`.
    pub wrong_for_the_map: Vec<(RoomId, RoomId)>,
    /// Put away by a crossing and not seen to come back.
    pub still_stored: Vec<Stored>,
    /// The stance a crossing replaced and did not put back.
    pub stance_before: Option<String>,
    /// The language a crossing replaced and did not put back.
    pub speech_before: Option<String>,
    /// What crossings took out of containers (as the map names each) and
    /// were not seen to put back; and whether a stop's one put-back was
    /// sent for each.
    pub still_out: Vec<(String, bool)>,
    /// The instabilities seen lately, when the walk changed them: to keep.
    pub instabilities: Option<Vec<super::instability::Seen>>,
    /// How long the walk took, from setting out to its end.
    pub took: Duration,
}

/// Walk to `goal` on `handle`'s character, over `map`, until it arrives,
/// fails or `stop` is cancelled. `shown` is told the route still ahead,
/// from the room the walker is in, each time it changes; `wrote` the
/// memories, each time a crossing changes them, to be kept at once -- a
/// memory lost strands the character.
pub async fn walk(
    handle: &SessionHandle,
    map: &Map,
    goal: RoomId,
    setting: Setting,
    stop: &CancellationToken,
    shown: impl FnMut(&[u32]),
    wrote: impl FnMut(&BTreeMap<String, String>),
) -> Walked {
    let mut trip = Trip::to(goal);
    let Some((snapshot, events)) = handle.join().await else {
        return gone(&trip);
    };
    if matches!(snapshot.lifecycle, State::Reconnecting | State::Closed) {
        return gone(&trip);
    }
    let mut trip_seeded = Trip::seeded(goal, seed_for(&snapshot.state, goal));
    std::mem::swap(&mut trip, &mut trip_seeded);
    let heard = heard_so_far(&snapshot.state);
    let mut driver = Driver {
        handle,
        stop,
        state: snapshot.state,
        events,
        heard,
        began: Instant::now(),
        was: None,
        hint: setting.last_room.map(RoomId),
        lost_since: None,
        typeahead: None,
        shown,
        last_shown: Vec::new(),
        wrote,
        memories: setting.memories.clone(),
        answer: Vec::new(),
        stored: Vec::new(),
        stance_before: None,
        speech_before: None,
        taken: Vec::new(),
        behind: Vec::new(),
        found: HashMap::new(),
        unanswered: None,
        kept: super::routines::Kept::default(),
        prompts: 0,
        arrived_at_prompt: None,
        instabilities: setting.instabilities.clone(),
        instabilities_changed: false,
        now: setting.now,
        table: None,
    };
    let ended = match setting.into {
        Some(into) => match driver.enter_the_plane(&mut trip, map, &setting, into).await {
            // Inside, and on to a room of the plane.
            Ok(Some(room)) => {
                let mut inside = Trip::seeded(room, trip.draw());
                let ended = driver.walk(&mut inside, map, &setting).await;
                trip = inside;
                ended
            }
            Ok(None) => Ended::Arrived,
            Err(ended) => ended,
        },
        None => match driver.preflight(&mut trip, map, &setting).await {
            Ok(()) => driver.walk(&mut trip, map, &setting).await,
            Err(ended) => ended,
        },
    };
    if matches!(ended, Ended::Stopped | Ended::Halted(_)) {
        driver.take_back_once().await;
    }
    Walked {
        ended,
        last_room: driver.was.map(|(_, room)| room),
        typeahead: driver.typeahead,
        wrong_for_the_map: trip.wrong_for_the_map().to_vec(),
        // Still put away: what no hand holds as the walk ends, whatever the
        // record says of when it was taken back.
        still_stored: driver
            .stored
            .into_iter()
            .filter(|stored| driver.state.hand_holding(&stored.id).is_none())
            .collect(),
        stance_before: driver.stance_before,
        speech_before: driver.speech_before,
        still_out: driver
            .taken
            .into_iter()
            .map(|taken| (taken.name, taken.sent_back))
            .collect(),
        instabilities: driver.instabilities_changed.then_some(driver.instabilities),
        took: driver.began.elapsed(),
    }
}

/// A walk that never set out: the session had gone.
fn gone(trip: &Trip) -> Walked {
    Walked {
        ended: Ended::Lost,
        last_room: None,
        typeahead: None,
        wrong_for_the_map: trip.wrong_for_the_map().to_vec(),
        still_stored: Vec::new(),
        stance_before: None,
        speech_before: None,
        still_out: Vec::new(),
        instabilities: None,
        took: Duration::ZERO,
    }
}

/// The seed for the choices a crossing asks of this trip: a wander, a
/// random way out. **Made of what the wire said** -- the game's clock at the
/// last prompt, the room, the goal -- so a replay chooses the same; mixed
/// with `splitmix64`'s finaliser so clocks a second apart are not seeds a
/// bit apart.
#[must_use]
pub fn seed_for(state: &GameState, goal: RoomId) -> u64 {
    let room = state.room.id.as_deref().unwrap_or("");
    let mut seed = u64::from(state.game_time().unwrap_or(0));
    seed = mix(seed ^ u64::from(goal.0).rotate_left(32));
    for byte in room.bytes() {
        seed = mix(seed ^ u64::from(byte));
    }
    seed
}

const fn mix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// How many lines of the open chunk are already old news: counted with what
/// a long chunk dropped from its front, so a line is heard once however the
/// buffer slides.
fn heard_so_far(state: &GameState) -> usize {
    let chunk = state.open_chunk();
    chunk.dropped() + chunk.lines().len()
}

/// What a crossing took out, the container it came from, as ids; what the
/// map called it; and whether a stop's one put-back was sent.
#[derive(Debug, Clone)]
struct Taken {
    thing: String,
    container: String,
    name: String,
    sent_back: bool,
    /// Its crossing's put-back is still to come.
    owed: bool,
}

struct Driver<'a, F, W> {
    handle: &'a SessionHandle,
    stop: &'a CancellationToken,
    state: GameState,
    events: Receiver<Event>,
    /// How many lines of the model's open chunk the trip has heard.
    heard: usize,
    began: Instant,
    /// The model's arrival count and the room it was located as, last tick.
    was: Option<(u32, RoomId)>,
    /// Where the character was last known to be, from an earlier walk.
    hint: Option<RoomId>,
    lost_since: Option<Instant>,
    typeahead: Option<u32>,
    shown: F,
    last_shown: Vec<u32>,
    wrote: W,
    memories: BTreeMap<String, String>,
    /// The lines heard since the last deed's command went out: its answer.
    answer: Vec<ChunkLine>,
    /// What the deeds put away, first first.
    stored: Vec<Stored>,
    stance_before: Option<String>,
    speech_before: Option<String>,
    /// What the crossings took out, first first: the last is the one a
    /// put-back puts back.
    taken: Vec<Taken>,
    /// Who a crossing is still waiting for, by id.
    behind: Vec<String>,
    /// Facts the walk found out: the day passes held, at the pre-flight,
    /// and a mount, when the game refuses something for it.
    found: HashMap<String, bool>,
    /// When the last single command went out, while its prompt has not come.
    unanswered: Option<Instant>,
    /// What routines have learned on this trip: the Confluence's ways, the
    /// maze's.
    kept: super::routines::Kept,
    /// [`Self::prompts`] as the character last arrived somewhere: the room
    /// is told by the prompt after it.
    arrived_at_prompt: Option<u64>,
    /// How many prompts the game has sent: what tells a line's own prompt
    /// from one before it.
    prompts: u64,
    /// The instabilities seen lately, and whether this walk changed them.
    instabilities: Vec<super::instability::Seen>,
    instabilities_changed: bool,
    /// Seconds since 1970 when the walk set out.
    now: u64,
    /// The map's `instability` table for the instability the walker last
    /// entered the plane by: that room, and the table.
    table: Option<(u32, HashMap<u32, f64>)>,
}

/// What one [`Driver::turn`] came to.
enum Turn {
    On,
    Arrived,
    /// The steps handed to `Trip::aside` are over, and whether they worked.
    Aside(bool),
}

impl<F: FnMut(&[u32]), W: FnMut(&BTreeMap<String, String>)> Driver<'_, F, W> {
    async fn walk(&mut self, trip: &mut Trip, map: &Map, setting: &Setting) -> Ended {
        loop {
            match self.turn(trip, map, setting).await {
                Ok(Turn::Arrived) => return Ended::Arrived,
                Ok(_) => {}
                Err(ended) => return ended,
            }
        }
    }

    /// One tick of the trip, and what it asked done.
    async fn turn(&mut self, trip: &mut Trip, map: &Map, setting: &Setting) -> Result<Turn, Ended> {
        if self.stop.is_cancelled() {
            return Err(Ended::Stopped);
        }
        self.drain(trip).await?;
        // Dead already when the walk began: nothing new was heard to say so.
        if self.dead() {
            return Err(Ended::Halted(
                "you are dead, so the walk has stopped.".to_owned(),
            ));
        }
        // A single command's answer first, and then its roundtime.
        if self
            .unanswered
            .is_some_and(|sent| sent.elapsed() < ANSWER_WAIT)
        {
            self.hold(trip, BEAT).await?;
            return Ok(Turn::On);
        }
        self.unanswered = None;
        self.out_of_roundtime(trip).await?;
        let before = self.was;
        let here = self.locate(map);
        if before.is_some() && before != self.was {
            self.arrived(&setting.settings).await?;
        }
        if here.is_some() {
            self.lost_since = None;
        } else {
            let patience = if trip.awaiting() {
                RIDE_WAIT
            } else {
                LOST_WAIT
            };
            if self.lost_since.get_or_insert_with(Instant::now).elapsed() >= patience {
                return Err(Ended::Failed(Why::OffTheMap));
            }
        }
        let now = Now {
            here,
            ms: u64::try_from(self.began.elapsed().as_millis()).unwrap_or(u64::MAX),
        };
        self.price_the_way_out(map, setting);
        let walker = self.walker(setting);
        let said = trip.tick(map, &walker, now);
        if let Some(typeahead) = trip.typeahead_learned() {
            self.typeahead = Some(typeahead);
        }
        if let Some(here) = here {
            self.show(here, &trip.ahead());
        }
        match said {
            Said::Arrived => return Ok(Turn::Arrived),
            Said::Failed(why) => return Err(Ended::Failed(why)),
            Said::Aside(worked) => return Ok(Turn::Aside(worked)),
            Said::Routine(routine) => {
                // A routine reads the room it is in: not before the room is
                // told, which ends with the prompt after the arrival. A move
                // sent ahead lands at its `<nav>`, before the room's things.
                self.until_the_room_is_told(trip).await?;
                // A routine moves by asking the trip to, which comes back
                // through here: boxed, as recursion must be.
                if !Box::pin(self.solve(trip, map, setting, &routine)).await? {
                    // Said, not only gone round: the player sees why the walk
                    // turned aside.
                    self.handle.say(
                        hydra_session::Notice::line(
                            hydra_session::NoticeKind::Warn,
                            format!(
                                "Travel: the {} could not be crossed; going another way.",
                                routine_name(&routine)
                            ),
                        )
                        .answering(),
                    );
                    trip.could_not();
                }
            }
            Said::Hold => self.hold(trip, BEAT).await?,
            Said::Send(line) => match kept::with_items(&line, &self.state) {
                Some(line) => {
                    self.send(&line).await?;
                    self.unanswered = Some(Instant::now());
                }
                // A thing nobody has: the crossing cannot be made.
                None => trip.cannot_send(),
            },
            Said::SendAll(lines, gap) => {
                for line in &lines {
                    self.send(line).await?;
                }
                let until = Instant::now() + Duration::from_millis(gap);
                while Instant::now() < until {
                    self.hold(trip, until - Instant::now()).await?;
                }
            }
            Said::Do(Deed::Remember(name, value)) => {
                self.memories.insert(name, value);
                (self.wrote)(&self.memories);
            }
            // The caravan out asks this forgotten; it is kept for the next time.
            Said::Do(Deed::Forget(name)) if name == super::preflight::HINTERWILDS_SIDE => {}
            Said::Do(Deed::Forget(name)) => {
                self.memories.remove(&name);
                (self.wrote)(&self.memories);
            }
            Said::Do(deed) => self.deed(trip, deed, setting).await?,
        }
        Ok(Turn::On)
    }

    /// Until a prompt has followed the last arrival, so what the room holds
    /// has been told; no longer than [`DEED_DEADLINE`].
    pub(super) async fn until_the_room_is_told(&mut self, trip: &mut Trip) -> Result<(), Ended> {
        let until = Instant::now() + DEED_DEADLINE;
        while self.arrived_at_prompt.is_some_and(|at| self.prompts <= at) && Instant::now() < until
        {
            self.hold(trip, until - Instant::now()).await?;
        }
        Ok(())
    }

    /// The walker's facts now: the model's, the Travel page's, the
    /// memories, and what the pre-flight found out.
    fn walker(&self, setting: &Setting) -> cena_map::Walker {
        let mut walker = walker_from(&self.state, &setting.settings, &self.memories);
        walker.flags.extend(self.found.clone());
        if let Some((_, table)) = &self.table {
            walker
                .tables
                .insert("instability".to_owned(), table.clone());
        }
        walker
    }

    /// The map's `instability` table, worked out once for the instability
    /// the walker last entered the plane by ([`LAST_INSTABILITY`]): leaving
    /// the plane puts it back there, so the way out to each town costs the
    /// walk from it. Unknown, and so shut, for a walker Hydra did not see
    /// go in.
    fn price_the_way_out(&mut self, map: &Map, setting: &Setting) {
        let Some(entered) = self
            .memories
            .get(LAST_INSTABILITY)
            .and_then(|room| room.parse::<u32>().ok())
        else {
            self.table = None;
            return;
        };
        if self.table.as_ref().is_some_and(|(at, _)| *at == entered) {
            return;
        }
        let walker = walker_from(&self.state, &setting.settings, &self.memories);
        let table = super::instability::instability_table(
            map,
            RoomId(entered),
            crate::route::pricing(&walker),
        );
        self.table = Some((entered, table));
    }

    /// Tell `shown` the route from `here` on, when it is not what it last
    /// was.
    fn show(&mut self, here: RoomId, ahead: &[RoomId]) {
        let route: Vec<u32> = std::iter::once(here.0)
            .chain(ahead.iter().map(|room| room.0))
            .collect();
        if route != self.last_shown {
            (self.shown)(&route);
            self.last_shown = route;
        }
    }

    /// The two rules for a room just walked into:
    /// `delay` seconds are waited, and `stop_for_dead` halts the walk where
    /// someone lies dead. Not asked of the room the walk began in, so
    /// starting again beside the body walks on.
    async fn arrived(&mut self, settings: &TravelSettings) -> Result<(), Ended> {
        let dead = |player: &hydra_model::RoomItem| {
            player
                .status
                .as_ref()
                .is_some_and(|status| status.as_str().contains("dead"))
        };
        if settings.on("stop_for_dead") && self.state.room.players.iter().any(dead) {
            return Err(Ended::Halted(
                "someone here is dead, and Stop beside the dead is on.".to_owned(),
            ));
        }
        let delay = settings
            .0
            .get("delay")
            .and_then(|delay| delay.parse::<f64>().ok())
            .filter(|delay| delay.is_finite() && *delay > 0.0);
        if let Some(delay) = delay {
            let pause = tokio::time::sleep(Duration::from_secs_f64(delay.min(600.0)));
            tokio::select! {
                biased;
                () = self.stop.cancelled() => return Err(Ended::Stopped),
                () = pause => {}
            }
        }
        Ok(())
    }

    /// Which room of the map the model's room is, remembering the last one
    /// so that two rooms alike in everything are told apart by the way in.
    /// "Has it moved" is the model's arrival count, which answers for a room
    /// with no number too.
    fn locate(&mut self, map: &Map) -> Option<RoomId> {
        let arrivals = self.state.arrivals;
        let whence = match self.was {
            Some((then, at)) if then == arrivals => Whence::Still(at),
            Some((_, at)) => Whence::Left(at),
            None => self.hint.map_or(Whence::Nowhere, Whence::Still),
        };
        let here = hydra_map::room_of(map, &self.state, whence)?;
        self.was = Some((arrivals, here));
        Some(here)
    }

    /// Fold every event already waiting, without waiting for more.
    async fn drain(&mut self, trip: &mut Trip) -> Result<(), Ended> {
        loop {
            match self.events.try_recv() {
                Ok(event) => self.fold(trip, &event)?,
                Err(TryRecvError::Lagged(_)) => self.rejoin().await?,
                Err(TryRecvError::Empty) => return Ok(()),
                Err(TryRecvError::Closed) => return Err(Ended::Lost),
            }
        }
    }

    /// Events were lost: the state is taken afresh, with the stream from just
    /// after it, rather than decided from the holes.
    async fn rejoin(&mut self) -> Result<(), Ended> {
        let (snapshot, events) = self.handle.join().await.ok_or(Ended::Lost)?;
        if matches!(snapshot.lifecycle, State::Reconnecting | State::Closed) {
            return Err(Ended::Lost);
        }
        self.heard = heard_so_far(&snapshot.state);
        self.state = snapshot.state;
        self.events = events;
        self.was = None;
        Ok(())
    }

    fn fold(&mut self, trip: &mut Trip, event: &Event) -> Result<(), Ended> {
        match event {
            Event::Frame(frame) => {
                let arrivals = self.state.arrivals;
                self.state.apply(frame);
                if self.state.arrivals != arrivals {
                    self.arrived_at_prompt = Some(self.prompts);
                    trip.arrived();
                }
                // Dead, the walker goes nowhere: a move, a routine's command
                // or a wait would go on and on. Heard here, every one of them
                // stops at once.
                if self.dead() {
                    return Err(Ended::Halted(
                        "you are dead, so the walk has stopped.".to_owned(),
                    ));
                }
                match &**frame {
                    // The chunk closed, and took its lines with it.
                    Frame::Prompt { .. } => {
                        self.heard = 0;
                        self.prompts += 1;
                        self.unanswered = None;
                        trip.prompted();
                    }
                    Frame::Text(_) => self.hear(trip),
                    _ => {}
                }
                Ok(())
            }
            Event::Sent {
                line,
                origin: Origin::Lich,
            } if is_a_move(line) => Err(Ended::HandedToLich(line.clone())),
            Event::StateChanged(State::Reconnecting | State::Closed) => Err(Ended::Lost),
            _ => Ok(()),
        }
    }

    /// Tell the trip the whole lines the model has finished since it last
    /// heard any, keep them as the answer to a deed's command, and strike
    /// off whoever they say has rejoined.
    fn hear(&mut self, trip: &mut Trip) {
        let chunk = self.state.open_chunk();
        let lines = chunk.lines();
        let total = chunk.dropped() + lines.len();
        let fresh = total.saturating_sub(self.heard).min(lines.len());
        for line in &lines[lines.len() - fresh..] {
            let text = line.text();
            trip.heard(&text);
            // The one way the game tells of a mount: by refusing.
            if text.ends_with("while mounted.") {
                self.found.insert("mounted".to_owned(), true);
            }
            self.answer.push(line.clone());
            if let Some(GroupEvent::Joined(member) | GroupEvent::Added(member)) =
                group::classify(line)
            {
                self.behind.retain(|id| *id != member.id);
            }
        }
        self.heard = total;
    }

    /// Until the roundtime the game stated is over, or
    /// [`LONGEST_ROUNDTIME`]: folding what comes meanwhile.
    async fn out_of_roundtime(&mut self, trip: &mut Trip) -> Result<(), Ended> {
        let until = Instant::now() + LONGEST_ROUNDTIME;
        while self.state.in_roundtime() == Some(true) && Instant::now() < until {
            // To the tick: whatever comes before it is folded, and looked at.
            self.hold(
                trip,
                self.state
                    .until_roundtime_over()
                    .unwrap_or_default()
                    .max(hydra_session::ask::TICK_SLACK)
                    .min(until - Instant::now()),
            )
            .await?;
        }
        Ok(())
    }

    /// Wait for the game's next word, or `most`, whichever is first.
    async fn hold(&mut self, trip: &mut Trip, most: Duration) -> Result<(), Ended> {
        let event = tokio::select! {
            biased;
            () = self.stop.cancelled() => return Err(Ended::Stopped),
            event = self.events.recv() => event,
            () = tokio::time::sleep(most) => return Ok(()),
        };
        match event {
            Ok(event) => self.fold(trip, &event),
            Err(RecvError::Lagged(_)) => self.rejoin().await,
            Err(RecvError::Closed) => Err(Ended::Lost),
        }
    }

    /// Write `line` to the game at once: the trip checks every move by the
    /// room it lands in, so nothing waits for an answer here.
    async fn send(&mut self, line: &str) -> Result<(), Ended> {
        if self.stop.is_cancelled() {
            return Err(Ended::Stopped);
        }
        if self.handle.write(line, Origin::Travel).await {
            Ok(())
        } else {
            Err(Ended::Lost)
        }
    }

    /// Whether the game says the character is dead.
    fn dead(&self) -> bool {
        self.state.status.known().dead() == Some(true)
    }

    /// The exception to "a stop sends nothing": the key a crossing
    /// took out put back, then one command per stored thing, none waited
    /// for (module docs). They stay on the record, since nothing saw them go.
    async fn take_back_once(&mut self) {
        // A dead character can take nothing back.
        if self.dead() {
            return;
        }
        for taken in self.taken.iter_mut().rev() {
            let command = format!("put #{} in #{}", taken.thing, taken.container);
            taken.sent_back = self.handle.write(&command, Origin::Travel).await;
        }
        for stored in self.stored.iter().rev() {
            let command = take_back(&self.state, stored);
            let _ = self.handle.write(&command, Origin::Travel).await;
        }
    }
}

/// Whether `line` moves the character: a direction, or a verb that walks
/// it through something. What a Lich script sends when it walks.
#[must_use]
pub fn is_a_move(line: &str) -> bool {
    const WAYS: [&str; 26] = [
        "n",
        "s",
        "e",
        "w",
        "ne",
        "nw",
        "se",
        "sw",
        "u",
        "d",
        "north",
        "south",
        "east",
        "west",
        "northeast",
        "northwest",
        "southeast",
        "southwest",
        "up",
        "down",
        "out",
        "go",
        "climb",
        "swim",
        "crawl",
        "jump",
    ];
    line.split_whitespace()
        .next()
        .is_some_and(|word| WAYS.iter().any(|way| way.eq_ignore_ascii_case(word)))
}

/// A routine as the player is told of it: its name in the map, in words
/// (`minotaur maze`).
fn routine_name(routine: &cena_map::Routine) -> String {
    serde_json::to_value(routine)
        .ok()
        .and_then(|value| {
            value
                .get("name")?
                .as_str()
                .map(|name| name.replace('_', " "))
        })
        .unwrap_or_else(|| "way".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_move_is_a_way_or_a_verb_that_walks() {
        for line in ["north", "N", "go door", "climb rope", "out", "swim river"] {
            assert!(is_a_move(line), "{line}");
        }
        for line in ["look", "get box", "goodbye", "", "say north"] {
            assert!(!is_a_move(line), "{line}");
        }
    }

    #[test]
    fn a_seed_is_the_wires_and_differs_by_goal() {
        let state = GameState::default();
        assert_eq!(seed_for(&state, RoomId(1)), seed_for(&state, RoomId(1)));
        assert_ne!(seed_for(&state, RoomId(1)), seed_for(&state, RoomId(2)));
    }
}
