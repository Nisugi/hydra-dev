//! The walk, as a **pure state machine**: [`Trip::tick`] is told where the
//! walker is and what time it is, and answers with what to send. It owns no
//! socket and reads no clock, so every rule below is tested by table; the
//! driver that feeds it the game and sends what it asks is [`drive`], thin
//! by design.
//!
//! It crosses plain exits, passes through an urchin hub, **every list of
//! steps** the map gives an exit, and **every named routine**: the
//! searches, puzzles and errands no list of steps can say. A routine is a
//! pure solver (`routines`); the driver runs it, and its moves come back
//! through the trip as steps beside the plan ([`Trip::aside`]).
//!
//! # Arrival is where the walker *is*, not what the game said
//!
//! A move has arrived when the located room is the one expected. Landing
//! anywhere else is a fact to plan from: the trip plans again from wherever
//! it now is.
//!
//! # When a move does not simply work
//!
//! The driver hands every line [`hydra_model::movement`] can name to
//! [`Trip::heard`]. Nothing is done with it there: it waits for the next
//! tick, **so that a room change is always looked at first**. A failure
//! line that raced an arrival belongs to a move that worked, and acting on
//! one sends the walker somewhere it never meant to go. The remedies and
//! their budgets are in `recovery`; the rules round them:
//!
//! - **what is sent again is what was sent**, never the map's text, since a
//!   remedy may have rewritten it;
//! - after an exit is given up there is an **orphan window** in which lines
//!   are ignored, because they are about the move just abandoned;
//! - **silence is not failure**: a move that gets no answer is sent again a
//!   couple of times, and the exit is banned only if the trip has never left
//!   its first room. Lag further along must never cost the map an exit.

//!
//! # Crossings that are lists of steps
//!
//! `run` runs them, and a plain exit is the one-step list `[move]`, so
//! there is one way across. What the trip cannot spell as a command it hands
//! to the driver as a [`Deed`]. **Whatever a crossing changed is owed back
//! before the trip says it is over** -- hands, stance, language, a key -- on
//! arrival, and on failure ([`Trip::owed`]).

pub mod drive;
mod hands;
pub mod instability;
mod kept;
mod mover;
mod pace;
pub mod preflight;
mod recovery;
mod replies;
pub(crate) mod routines;
mod run;
mod standing;

use std::collections::HashSet;

use cena_map::{Action, Crossing, Exit, Map, Room, RoomId, Routine, Step, Target, Walker};
use hydra_model::movement::{self, MoveFeedback};

pub use hands::{Stored, cast_commands, store_commands, take_back};
pub use mover::{EXCHANGE_TIMEOUT_MS, MAX_RESENDS, STEP_TIMEOUT_MS};
pub use pace::{DEFAULT_TYPEAHEAD, GAP_MS, GAP_STEP_MS, SETTLE_MS};
pub use recovery::{MAX_REMEDIES, MAX_ROLLS};
pub use run::{CARRIED_WITHIN_MS, Deed, MAX_TURNS, MAX_WAIT_MS};
use run::{Out, Owes, Run, Tick};
pub use standing::{MAX_STANDS, STAND_TIMEOUT_MS};

/// How many times one trip may plan again before it gives up. A walker that
/// is carried somewhere unexpected replans; one that is carried somewhere
/// unexpected *forever* has met something this machine does not understand,
/// and says so rather than walking in circles.
pub const MAX_REPLANS: u32 = 20;

/// How many times a stopped batch may plan again without counting against
/// [`MAX_REPLANS`]. A batch stops for harmless reasons -- roundtime, a line
/// about the room -- and a long trip meets many; bounded all the same, so a
/// walker sent back over and over still ends.
pub const MAX_BATCH_STOPS: u32 = 100;

/// After giving an exit up, how long lines are ignored: they are about the
/// move just abandoned: the orphan window.
pub const ORPHAN_MS: u64 = 1500;

/// What the trip asks of whoever drives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    /// Send this, and tick again.
    Send(String),
    /// Send these together, plain moves sent ahead of the walker
    /// (the `pace` module); then let this many milliseconds pass, folding what
    /// comes, and tick again.
    SendAll(Vec<String>, u64),
    /// Do this to completion, and tick again.
    Do(Deed),
    /// The next exit is crossed by a named routine (`cena_map::Routine`):
    /// run it to its end, say [`Trip::could_not`] if it failed, and tick
    /// again. Where it landed is then looked at like any other arrival.
    Routine(Routine),
    /// The steps handed to [`Trip::aside`] are over, and whether they
    /// worked.
    Aside(bool),
    /// Nothing to do yet: the room is not known, a move is under way, or a
    /// wait has not run out. Tick again on the next line, or the next beat
    /// of the clock.
    Hold,
    /// The walker is at the destination. The trip is over.
    Arrived,
    /// The trip is over, and did not get there.
    Failed(Why),
}

/// Why a trip ended short.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The map has no way from here to there that this walker can take.
    NoRoute,
    /// The walker is in a room the map does not have.
    OffTheMap,
    /// Planned again [`MAX_REPLANS`] times without arriving.
    TooManyReplans,
}

/// What the driver knows this tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Now {
    /// The located room; `None` while it has not been identified.
    pub here: Option<RoomId>,
    /// Milliseconds on any steady clock. Passed in, never read, so a replay
    /// keeps the same time.
    pub ms: u64,
}

/// One journey to one room.
#[derive(Debug, Clone)]
#[allow(clippy::struct_excessive_bools)] // each is its own fact about the walk
pub struct Trip {
    goal: RoomId,
    /// The rooms still to pass through, the next first and the goal last.
    /// Empty until planned, and again once there.
    ahead: Vec<RoomId>,
    /// The exit being crossed.
    run: Option<Run>,
    /// Exits this trip will not try again, as `(from, to)`.
    /// Exits the trip will not offer again: one exit between two rooms by
    /// its place in the room's list, or every exit between them (`None`).
    banned: HashSet<(RoomId, RoomId, Option<usize>)>,
    /// Exits the game answered once with lines no rule knows: banned the
    /// next time ([`Out::Doubted`]).
    doubted: HashSet<(RoomId, RoomId, Option<usize>)>,
    /// Of those, the ones the game said do not exist: facts about the map.
    wrong: Vec<(RoomId, RoomId)>,
    /// How many times the trip has planned, the first included.
    plans: u32,
    /// Batches stopped, and how many of the plans after them went uncounted
    /// ([`MAX_BATCH_STOPS`]).
    batch_stops: u32,
    /// The room the last batch stopped with the walker in, and whether two
    /// in a row have left it where the one before did: then moves go one at
    /// a time for the rest of the trip, each answer weighed by the mover.
    stopped_in: Option<RoomId>,
    batching_gets_nowhere: bool,
    stops_planned: u32,
    /// Set once the trip has ended short; the answer it goes on giving.
    ended: Option<Why>,
    /// Lines heard since the last tick: named, and as text.
    feedback: Vec<MoveFeedback>,
    lines: Vec<String>,
    prompted: bool,
    deaf_until: u64,
    /// The game said a move landed where no room change could show it (pitch
    /// dark, a long swim): while the walker still seems to be in `.0` it is
    /// taken to be in `.1`.
    believed: Option<(RoomId, RoomId)>,
    first_room: Option<RoomId>,
    left_first_room: bool,
    /// `stand`s sent before the crossing about to begin.
    stands: u32,
    /// When the last of them went out, while it is still unanswered by the
    /// walker's posture.
    stand_sent: Option<u64>,
    /// No `stand` before this: the game asked for roundtime to pass.
    stand_rt_until: u64,
    /// The game said the walker cannot stand here: move without it. Cleared
    /// once the walker is seen on its feet.
    stand_waived: bool,
    /// What the crossings have changed and not yet put back.
    owes: Owes,
    /// The driver could not do the deed it was last handed.
    could_not: bool,
    /// A routine was handed over: the exit it crosses, as `(leaving,
    /// expected)`, the room the walker was then in, and which of
    /// `leaving`'s exits it is.
    routine: Option<(RoomId, RoomId, RoomId, Option<usize>)>,
    /// Steps to run beside the plan, not yet begun ([`Self::aside`]).
    aside: Option<(Vec<Step>, Option<RoomId>)>,
    /// The crossing under way is those steps.
    in_aside: bool,
    /// xorshift64. Seeded, so a replay takes the same turns in a maze.
    random: u64,
    /// How plain moves go ahead of the walker, once the walker is known.
    pace: Option<pace::Pace>,
    /// Plain moves sent ahead and not yet landed.
    batch: Option<pace::Batch>,
    /// After a batched move was refused, nothing until the walker has been
    /// still in `settled_at` this long.
    settle_until: u64,
    settled_at: RoomId,
    /// The batched move the game refused, from and to: whenever it comes
    /// again it goes alone, where its remedies can be tried, until the
    /// walker is past it.
    alone: Option<(RoomId, RoomId)>,
}

impl Trip {
    /// A trip to `goal`. Nothing is planned until the first [`Self::tick`],
    /// because where it starts is not known until then.
    #[must_use]
    pub fn to(goal: RoomId) -> Trip {
        Trip::seeded(goal, 0x9E37_79B9_7F4A_7C15)
    }

    /// [`Self::to`], with the seed for the choices a maze asks for. The
    /// session records it, so a replay walks the same way.
    #[must_use]
    pub fn seeded(goal: RoomId, seed: u64) -> Trip {
        Trip {
            goal,
            ahead: Vec::new(),
            run: None,
            banned: HashSet::new(),
            doubted: HashSet::new(),
            wrong: Vec::new(),
            plans: 0,
            batch_stops: 0,
            stopped_in: None,
            batching_gets_nowhere: false,
            stops_planned: 0,
            ended: None,
            feedback: Vec::new(),
            lines: Vec::new(),
            prompted: false,
            deaf_until: 0,
            believed: None,
            first_room: None,
            left_first_room: false,
            stands: 0,
            stand_sent: None,
            stand_rt_until: 0,
            stand_waived: false,
            owes: Owes::default(),
            could_not: false,
            routine: None,
            aside: None,
            in_aside: false,
            // xorshift has one bad seed.
            random: seed.max(1),
            pace: None,
            batch: None,
            settle_until: 0,
            settled_at: RoomId(0),
            alone: None,
        }
    }

    /// Never offer an exit from `from` to `to` to the trip again: every one
    /// between the two rooms.
    pub fn ban(&mut self, from: RoomId, to: RoomId) {
        self.banned.insert((from, to, None));
        self.ahead.clear();
    }

    /// Never offer the exit `run` was crossing again: that one alone, when
    /// it is known which, so another way between the same rooms (a climb
    /// beside a locked gate) stays open.
    /// `run`'s exit is given up: what is heard for a while is about it,
    /// and it is banned for the trip, or named wrong for the map, as asked.
    fn give_up(&mut self, run: &Run, ban: bool, wrong: bool, ms: u64) {
        self.deaf_until = ms + ORPHAN_MS;
        if ban {
            self.ban_run(run);
        }
        if wrong {
            self.wrong.push((run.leaving, run.expected));
        }
    }

    fn ban_run(&mut self, run: &Run) {
        self.banned.insert((run.leaving, run.expected, run.exit));
    }

    /// How many times this trip has planned again.
    #[must_use]
    pub fn replans(&self) -> u32 {
        self.plans.saturating_sub(1)
    }

    /// The rooms still ahead, the goal last: those already sent for, in a
    /// batch or a crossing under way, then those planned. Empty before the
    /// first plan.
    #[must_use]
    pub fn ahead(&self) -> Vec<RoomId> {
        let sent = self.batch.iter().flat_map(|batch| batch.expected.iter());
        sent.chain(self.run.iter().map(|run| &run.expected))
            .chain(&self.ahead)
            .copied()
            .collect()
    }

    /// Where the trip is going.
    #[must_use]
    pub fn goal(&self) -> RoomId {
        self.goal
    }

    /// Exits the game said do not exist -- "You can't go there" -- as
    /// `(from, to)`. The trip only goes round them; whether the map should
    /// change is for whoever reads this.
    #[must_use]
    pub fn wrong_for_the_map(&self) -> &[(RoomId, RoomId)] {
        &self.wrong
    }

    /// Whether the crossing under way is waiting on the game to carry the
    /// walker or answer it ([`Run::awaiting`]): a room the map does not
    /// know is then the ride, not the walker lost.
    #[must_use]
    pub fn awaiting(&self) -> bool {
        self.run.as_ref().is_some_and(Run::awaiting)
    }

    /// A line of text from the game. Kept for the next [`Self::tick`]: see
    /// the module docs for why nothing happens here.
    pub fn heard(&mut self, line: &str) {
        let said = movement::classify(line);
        if let (Some(batch), Some(said)) = (self.batch.as_mut(), said)
            && said != MoveFeedback::TypeAhead
        {
            batch.refusal_heard();
        }
        self.feedback.extend(said);
        self.lines.push(line.to_owned());
    }

    /// The character arrived in a room, as the game told it: in the game's
    /// order with what [`Self::heard`] is told, which is how a refusal among
    /// moves sent ahead is put to the move it refused.
    pub fn arrived(&mut self) {
        if let Some(batch) = self.batch.as_mut() {
            batch.arrivals += 1;
        }
    }

    /// The game has prompted: whatever was sent has been answered.
    pub fn prompted(&mut self) {
        self.prompted = true;
    }

    /// The deed just handed over could not be done: there is no such key.
    /// The crossing that asked for it is given up, and the trip goes round.
    pub fn could_not(&mut self) {
        self.could_not = true;
    }

    /// Run these steps from wherever the walker is, **beside the plan**: a
    /// routine's `go door` gets the whole ladder a plain exit has, and its
    /// deeds are owed back like any crossing's. `to` is where they should
    /// land, when that is known. The answer is [`Said::Aside`].
    pub fn aside(&mut self, steps: Vec<Step>, to: Option<RoomId>) {
        self.aside = Some((steps, to));
    }

    /// The rooms this trip would walk from `from` to `to`, **both included**,
    /// by its own pricing. For pre-flight, which prices a walk in silver.
    #[must_use]
    pub fn path_from(
        &self,
        map: &Map,
        walker: &Walker,
        from: RoomId,
        to: RoomId,
    ) -> Option<Vec<RoomId>> {
        let routes = map.routes(from, Target::Room(to), self.pricing(walker));
        let mut path = vec![from];
        path.extend(routes.path_to(to)?);
        Some(path)
    }

    /// Where the routine just handed over is meant to land.
    #[must_use]
    pub fn routine_to(&self) -> Option<RoomId> {
        self.routine.map(|(_, expected, _, _)| expected)
    }

    /// A number from the trip's seed, for a routine's own choices.
    pub fn draw(&mut self) -> u64 {
        self.next_random()
    }

    /// What was last asked to be sent names a thing nobody has (`{item:…}`):
    /// the exit is given up for this trip.
    pub fn cannot_send(&mut self) {
        if let Some(run) = self.run.take() {
            self.ban_run(&run);
            self.owes = run.owes;
        }
        self.ahead.clear();
    }

    /// What the trip has changed and not yet put back. Taking it clears
    /// it. The driver keeps its own record of what it stored and took out,
    /// and takes back from that when it is stopped; this is the trip's
    /// side of the same debt, which the tests read.
    pub fn owed(&mut self) -> Vec<Deed> {
        std::iter::from_fn(|| self.next_owed()).collect()
    }

    /// The first thing still owed, **and only that one** cleared.
    ///
    /// The order is [`Self::owed`]'s: the key first, since it goes back with
    /// the hands as they are.
    ///
    /// Separate from `owed` because `tick` hands the driver one deed at a
    /// time. Calling `owed()` and keeping `.next()` will not do: `owed` takes
    /// *every* flag as it builds the list, so a trip owing a stance and the
    /// hands would restore the stance, drop the hands on the floor and say
    /// `Arrived` with the sword still stored.
    fn next_owed(&mut self) -> Option<Deed> {
        let owes = &mut self.owes;
        [
            (&mut owes.taken, Deed::PutBack),
            (&mut owes.speech, Deed::RestoreSpeech),
            (&mut owes.stance, Deed::RestoreStance),
            (&mut owes.hands, Deed::FillHands),
        ]
        .into_iter()
        .find_map(|(owed, deed)| std::mem::take(owed).then_some(deed))
    }

    /// Where the walker is, what time it is, and what it knows of itself.
    /// Answers with what to do.
    ///
    /// Safe to call as often as the driver likes: a move under way answers
    /// [`Said::Hold`] and is not sent twice, and a finished trip goes on
    /// giving the answer it finished with.
    pub fn tick(&mut self, map: &Map, walker: &Walker, now: Now) -> Said {
        let said = self.tick_inner(map, walker, now);
        // Whatever ends the trip, what it changed is put back first -- one
        // deed a tick, the rest still owed for the ticks after.
        if matches!(said, Said::Arrived | Said::Failed(_))
            && let Some(deed) = self.next_owed()
        {
            return Said::Do(deed);
        }
        said
    }

    /// The aside asked for, begun from `here`.
    fn begin_aside(&mut self, here: RoomId) {
        let Some((steps, to)) = self.aside.take() else {
            return;
        };
        // Nowhere the map has, when where it lands is not known.
        let to = to.unwrap_or(RoomId(u32::MAX));
        // What an earlier crossing owes is this run's too, as a planned
        // crossing's is (`step_from`): begun with nothing owed, its first
        // tick would write that over the trip's, and hands put away for a ledge
        // before a routine would never be filled.
        let mut run = Run::new(here, here, to, steps);
        run.owes = self.owes;
        self.run = Some(run);
        self.in_aside = true;
    }

    fn tick_inner(&mut self, map: &Map, walker: &Walker, now: Now) -> Said {
        let Some(seen) = now.here else {
            return Said::Hold;
        };
        let here = match self.believed {
            Some((from, landed)) if seen == from => landed,
            _ => {
                self.believed = None;
                seen
            }
        };
        let feedback = std::mem::take(&mut self.feedback);
        let lines = std::mem::take(&mut self.lines);
        let prompted = std::mem::take(&mut self.prompted);
        let could_not = std::mem::take(&mut self.could_not);
        self.heard_about_standing(&feedback, &lines, now.ms);
        self.begin_aside(here);
        // A routine's own moves are asides: it is over when none is under way.
        if !self.in_aside
            && let Some((leaving, expected, from, exit)) = self.routine.take()
            && here != expected
        {
            // It said it could not, or it ran and the walker never moved:
            // trying it again would do the same again.
            if could_not || here == from {
                self.banned.insert((leaving, expected, exit));
            }
            return self.replan(map, walker, here, now.ms);
        }
        if let Some(said) = self.batch_tick(map, walker, here, (&feedback, &lines), now.ms) {
            return said;
        }
        // At the goal -- but a crossing under way is finished first: the door
        // behind the walker is still to be closed and locked, the hands still
        // to be filled.
        if here == self.goal && self.run.is_none() {
            self.ahead.clear();
            return Said::Arrived;
        }
        if let Some(why) = self.ended {
            // Finished short, and then ticked again: the answer stands.
            return Said::Failed(why);
        }
        if *self.first_room.get_or_insert(here) != here {
            self.left_first_room = true;
        }
        let Some(mut run) = self.run.take() else {
            return self.step_from(map, walker, here, now.ms);
        };
        // Inside the orphan window, what is heard is about a move given up.
        let deaf = now.ms < self.deaf_until;
        let out = run.tick(&Tick {
            walker,
            here,
            ms: now.ms,
            feedback: if deaf { &[] } else { &feedback },
            lines: if deaf { &[] } else { &lines },
            prompted,
            left_first_room: self.left_first_room,
            random: self.next_random(),
            could_not,
        });
        self.owes = run.owes;
        if self.in_aside {
            return self.aside_said(run, out, now.ms);
        }
        match out {
            Out::Send(command) => {
                self.run = Some(run);
                Said::Send(command)
            }
            Out::Deed(deed) => {
                self.run = Some(run);
                Said::Do(deed)
            }
            Out::Hold => {
                self.run = Some(run);
                Said::Hold
            }
            Out::Believed(landed) => {
                self.believed = Some((seen, landed));
                if landed == self.goal {
                    return Said::Arrived;
                }
                self.step_from(map, walker, landed, now.ms)
            }
            Out::GiveUp { ban, wrong } => {
                self.give_up(&run, ban, wrong, now.ms);
                self.replan(map, walker, here, now.ms)
            }
            Out::Doubted => {
                let again = !self.doubted.insert((run.leaving, run.expected, run.exit));
                self.give_up(&run, again, false, now.ms);
                self.replan(map, walker, here, now.ms)
            }
            Out::Replan => self.replan(map, walker, here, now.ms),
            Out::Done => {
                if here == run.expected {
                    return self.step_from(map, walker, here, now.ms);
                }
                // Every step ran and the walker is not where the exit leads.
                // If it never moved at all, this exit did nothing and trying
                // it again would do nothing again.
                if here == run.from {
                    self.ban_run(&run);
                }
                self.replan(map, walker, here, now.ms)
            }
        }
    }

    /// What a tick of steps run beside the plan comes to ([`Self::aside`]).
    fn aside_said(&mut self, run: Run, out: Out, ms: u64) -> Said {
        match out {
            Out::Send(command) => {
                self.run = Some(run);
                Said::Send(command)
            }
            Out::Deed(deed) => {
                self.run = Some(run);
                Said::Do(deed)
            }
            Out::Hold => {
                self.run = Some(run);
                Said::Hold
            }
            Out::Done | Out::Believed(_) => {
                self.in_aside = false;
                Said::Aside(true)
            }
            Out::GiveUp { .. } | Out::Doubted | Out::Replan => {
                self.in_aside = false;
                self.deaf_until = ms + ORPHAN_MS;
                Said::Aside(false)
            }
        }
    }

    fn step_from(&mut self, map: &Map, walker: &Walker, here: RoomId, ms: u64) -> Said {
        if here == self.goal {
            self.ahead.clear();
            return Said::Arrived;
        }
        if map.room(here).is_none() {
            return self.fail(Why::OffTheMap);
        }
        if self.ahead.is_empty()
            && let Err(why) = self.plan(map, walker, here)
        {
            return self.fail(why);
        }
        if let Some(said) = self.send_ahead(map, walker, here, ms) {
            return said;
        }
        // The room the next exit leaves. It is `here` unless the path passes
        // through a room that exists only in the map (an urchin hub): that
        // hop sends nothing, and the hub's own exit is sent from `here`.
        let mut leaving = here;
        loop {
            let Some(next) = self.ahead.first().copied() else {
                return self.fail(Why::NoRoute);
            };
            let Some(exit) = self.exit_between(map, walker, leaving, next) else {
                // The plan names an exit the map no longer has.
                return self.replan(map, walker, here, ms);
            };
            let steps = match &exit.crossing {
                Crossing::PassThrough(_) => {
                    self.ahead.remove(0);
                    leaving = next;
                    continue;
                }
                Crossing::Command(command) => vec![Step {
                    action: Action::Move(command.clone()),
                    when: None,
                }],
                Crossing::Steps(steps) => steps.clone(),
                Crossing::Routine(routine) => {
                    self.ahead.remove(0);
                    let exit = exit_index(map, leaving, exit);
                    self.routine = Some((leaving, next, here, exit));
                    return Said::Routine(routine.clone());
                }
                _ => return self.replan(map, walker, here, ms),
            };
            if mover::is_stunned(walker) {
                return Said::Hold;
            }
            if let Some(said) = self.stand_first(walker, &steps, ms) {
                return said;
            }
            self.ahead.remove(0);
            self.stands = 0;
            self.stand_sent = None;
            // What an earlier crossing changed is still owed: a ledge may be
            // climbed with empty hands that are filled at the top of the next.
            let mut run = Run::new(here, leaving, next, steps);
            run.exit = exit_index(map, leaving, exit);
            run.owes = self.owes;
            self.run = Some(run);
            // The crossing's first step happens on this same tick.
            return self.tick_inner(
                map,
                walker,
                Now {
                    here: Some(self.believed.map_or(here, |(seen, _)| seen)),
                    ms,
                },
            );
        }
    }

    fn replan(&mut self, map: &Map, walker: &Walker, here: RoomId, ms: u64) -> Said {
        self.ahead.clear();
        self.run = None;
        match self.plan(map, walker, here) {
            Ok(()) => self.step_from(map, walker, here, ms),
            Err(why) => self.fail(why),
        }
    }

    fn plan(&mut self, map: &Map, walker: &Walker, here: RoomId) -> Result<(), Why> {
        // Planning again after a batch stopped is not the trip going wrong.
        if self.stops_planned < self.batch_stops.min(MAX_BATCH_STOPS) {
            self.stops_planned += 1;
        } else {
            if self.plans > MAX_REPLANS {
                return Err(Why::TooManyReplans);
            }
            self.plans += 1;
        }
        let routes = map.routes(here, Target::Room(self.goal), self.pricing(walker));
        self.ahead = routes.path_to(self.goal).ok_or(Why::NoRoute)?;
        Ok(())
    }

    /// The trip's own pricing: every route's ([`crate::route::pricing`]),
    /// less what the trip has banned.
    pub fn pricing<'a>(&'a self, walker: &'a Walker) -> impl Fn(&Room, &Exit) -> Option<f64> + 'a {
        let theirs = crate::route::pricing(walker);
        move |room, exit| {
            let which = room.exits.iter().position(|one| std::ptr::eq(one, exit));
            let banned = self.banned.contains(&(room.id, exit.to, None))
                || (which.is_some() && self.banned.contains(&(room.id, exit.to, which)));
            (!banned).then(|| theirs(room, exit)).flatten()
        }
    }

    /// The exit the plan means. Two exits may join the same two rooms -- a
    /// cheap one only some walkers can take, and a dear one anyone can -- and
    /// the pathfinder chose the cheapest *this* walker can pay, so that is
    /// the one to send.
    fn exit_between<'m>(
        &self,
        map: &'m Map,
        walker: &Walker,
        from: RoomId,
        to: RoomId,
    ) -> Option<&'m Exit> {
        let room = map.room(from)?;
        let price = self.pricing(walker);
        room.exits
            .iter()
            .filter(|exit| exit.to == to)
            .filter_map(|exit| Some((price(room, exit)?, exit)))
            .min_by(|(a, _), (b, _)| a.total_cmp(b))
            .map(|(_, exit)| exit)
    }

    fn fail(&mut self, why: Why) -> Said {
        self.ended = Some(why);
        self.run = None;
        self.ahead.clear();
        Said::Failed(why)
    }

    fn next_random(&mut self) -> u64 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        self.random
    }
}

/// Where `exit` is in the list of the room `from`: what names one exit
/// among several between the same two rooms.
fn exit_index(map: &Map, from: RoomId, exit: &Exit) -> Option<usize> {
    map.room(from)?
        .exits
        .iter()
        .position(|one| std::ptr::eq(one, exit))
}
