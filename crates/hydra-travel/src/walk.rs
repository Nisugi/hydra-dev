//! The walk, as a **pure state machine**: [`Trip::tick`] is told where the
//! walker is and what time it is, and answers with what to send. It owns no
//! socket and reads no clock, so every rule below is tested by table; the
//! driver that feeds it the game and sends what it asks is [`drive`], thin
//! by design.
//!
//! Blueprint: Cena's `cena-behavior/src/travel.rs` (`Trip`), with its
//! `mover`, `recovery`, `standing` and `pace`, as far as **stage 2** goes:
//! plain exits and passes through an urchin hub. What stage 3 and 5 add --
//! the steps, the deeds, the routines -- every route's pricing shuts until
//! they come ([`crate::route::pricing`]), so the pathfinder goes round them
//! and never offers one.
//!
//! # Arrival is where the walker *is*, not what the game said
//!
//! A move has arrived when the located room is the one expected (Vellum,
//! `executor.rs:1035`). Landing anywhere else is a fact to plan from: the
//! trip plans again from wherever it now is.
//!
//! # When a move does not simply work
//!
//! The driver hands every line [`hydra_model::movement`] can name to
//! [`Trip::heard`]. Nothing is done with it there: it waits for the next
//! tick, **so that a room change is always looked at first**. A failure
//! line that raced an arrival belongs to a move that worked, and Vellum
//! recorded acting on one as a live bug. The remedies and their budgets are
//! Lich's ([`recovery`]); the rules round them are Vellum's lessons:
//!
//! - **what is sent again is what was sent**, never the map's text, since a
//!   remedy may have rewritten it;
//! - after an exit is given up there is an **orphan window** in which lines
//!   are ignored, because they are about the move just abandoned;
//! - **silence is not failure**: a move that gets no answer is sent again a
//!   couple of times, and the exit is banned only if the trip has never left
//!   its first room. Lag further along must never cost the map an exit.

pub mod drive;
mod mover;
mod pace;
mod recovery;
mod run;
mod standing;

use std::collections::HashSet;

use cena_map::{Action, Crossing, Exit, Map, Room, RoomId, Step, Target, Walker};
use hydra_model::movement::{self, MoveFeedback};

pub use mover::{MAX_RESENDS, STEP_TIMEOUT_MS};
pub use pace::{DEFAULT_TYPEAHEAD, GAP_MS, GAP_STEP_MS, SETTLE_MS};
pub use recovery::{MAX_REMEDIES, MAX_ROLLS};
use run::{Out, Run, Tick};
pub use standing::{MAX_STANDS, STAND_TIMEOUT_MS};

/// How many times one trip may plan again before it gives up. A walker that
/// is carried somewhere unexpected *forever* has met something this machine
/// does not understand, and says so rather than walking in circles.
pub const MAX_REPLANS: u32 = 20;

/// After giving an exit up, how long lines are ignored: they are about the
/// move just abandoned. Vellum's orphan window.
pub const ORPHAN_MS: u64 = 1500;

/// What the trip asks of whoever drives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    /// Send this, and tick again.
    Send(String),
    /// Send these together, plain moves sent ahead of the walker
    /// ([`pace`]); then let this many milliseconds pass, folding what comes,
    /// and tick again.
    SendAll(Vec<String>, u64),
    /// Nothing to do yet: the room is not known, a move is under way, or a
    /// wait has not run out. Tick again on the next line, or the next beat.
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
    /// Milliseconds on any steady clock. Passed in, never read.
    pub ms: u64,
}

/// One journey to one room.
#[derive(Debug, Clone)]
#[allow(clippy::struct_excessive_bools)] // each is its own fact about the walk
pub struct Trip {
    goal: RoomId,
    /// The rooms still to pass through, the next first and the goal last.
    ahead: Vec<RoomId>,
    /// The exit being crossed.
    run: Option<Run>,
    /// Exits this trip will not try again, as `(from, to)`.
    banned: HashSet<(RoomId, RoomId)>,
    /// Of those, the ones the game said do not exist.
    wrong: Vec<(RoomId, RoomId)>,
    plans: u32,
    ended: Option<Why>,
    /// Lines heard since the last tick: named, and as text.
    feedback: Vec<MoveFeedback>,
    lines: Vec<String>,
    deaf_until: u64,
    /// The game said a move landed where no room change could show it
    /// (pitch dark, a long swim): while the walker still seems to be in
    /// `.0` it is taken to be in `.1`.
    believed: Option<(RoomId, RoomId)>,
    first_room: Option<RoomId>,
    left_first_room: bool,
    /// `stand`s sent before the crossing about to begin.
    stands: u32,
    stand_sent: Option<u64>,
    stand_rt_until: u64,
    stand_waived: bool,
    /// How plain moves go ahead of the walker, once the walker is known.
    pace: Option<pace::Pace>,
    /// Plain moves sent ahead and not yet landed.
    batch: Option<pace::Batch>,
    settle_until: u64,
    settled_at: RoomId,
}

impl Trip {
    /// A trip to `goal`. Nothing is planned until the first [`Self::tick`],
    /// because where it starts is not known until then.
    #[must_use]
    pub fn to(goal: RoomId) -> Trip {
        Trip {
            goal,
            ahead: Vec::new(),
            run: None,
            banned: HashSet::new(),
            wrong: Vec::new(),
            plans: 0,
            ended: None,
            feedback: Vec::new(),
            lines: Vec::new(),
            deaf_until: 0,
            believed: None,
            first_room: None,
            left_first_room: false,
            stands: 0,
            stand_sent: None,
            stand_rt_until: 0,
            stand_waived: false,
            pace: None,
            batch: None,
            settle_until: 0,
            settled_at: RoomId(0),
        }
    }

    /// Never offer this exit to the trip again.
    pub fn ban(&mut self, from: RoomId, to: RoomId) {
        self.banned.insert((from, to));
        self.ahead.clear();
    }

    /// The goal.
    #[must_use]
    pub fn goal(&self) -> RoomId {
        self.goal
    }

    /// The rooms still ahead, the goal last; and those already sent for, in
    /// a batch, before them. Empty before the first plan.
    #[must_use]
    pub fn ahead(&self) -> Vec<RoomId> {
        let sent = self.batch.iter().flat_map(|batch| batch.expected.iter());
        sent.chain(self.run.iter().map(|run| &run.expected))
            .chain(&self.ahead)
            .copied()
            .collect()
    }

    /// How many times this trip has planned again.
    #[must_use]
    pub fn replans(&self) -> u32 {
        self.plans.saturating_sub(1)
    }

    /// Exits the game said do not exist -- "You can't go there" -- as
    /// `(from, to)`. The trip only goes round them.
    #[must_use]
    pub fn wrong_for_the_map(&self) -> &[(RoomId, RoomId)] {
        &self.wrong
    }

    /// A line of text from the game. Kept for the next [`Self::tick`]: see
    /// the module docs for why nothing happens here.
    pub fn heard(&mut self, line: &str) {
        self.feedback.extend(movement::classify(line));
        self.lines.push(line.to_owned());
    }

    /// Where the walker is, what time it is, and what it knows of itself.
    /// Answers with what to do. Safe to call as often as the driver likes:
    /// a move under way answers [`Said::Hold`] and is not sent twice, and a
    /// finished trip goes on giving the answer it finished with.
    pub fn tick(&mut self, map: &Map, walker: &Walker, now: Now) -> Said {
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
        self.heard_about_standing(&feedback, &lines, now.ms);
        if let Some(said) = self.batch_tick(map, walker, here, (&feedback, &lines), now.ms) {
            return said;
        }
        if here == self.goal && self.run.is_none() {
            self.ahead.clear();
            return Said::Arrived;
        }
        if let Some(why) = self.ended {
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
            left_first_room: self.left_first_room,
        });
        match out {
            Out::Send(command) => {
                self.run = Some(run);
                Said::Send(command)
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
                self.deaf_until = now.ms + ORPHAN_MS;
                if ban {
                    self.banned.insert((run.leaving, run.expected));
                }
                if wrong {
                    self.wrong.push((run.leaving, run.expected));
                }
                self.replan(map, walker, here, now.ms)
            }
            Out::Done => {
                if here == run.expected {
                    return self.step_from(map, walker, here, now.ms);
                }
                // Every step ran and the walker is not where the exit leads.
                // If it never moved at all, trying again would do nothing.
                if here == run.from {
                    self.banned.insert((run.leaving, run.expected));
                }
                self.replan(map, walker, here, now.ms)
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
        // The room the next exit leaves: `here`, unless the path passes
        // through a room only the map has (an urchin hub), whose own exit is
        // then sent from `here`.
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
            self.run = Some(Run::new(here, leaving, next, steps));
            // The crossing's first step happens on this same tick.
            return self.tick(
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
        if self.plans > MAX_REPLANS {
            return Err(Why::TooManyReplans);
        }
        self.plans += 1;
        let routes = map.routes(here, Target::Room(self.goal), self.pricing(walker));
        self.ahead = routes.path_to(self.goal).ok_or(Why::NoRoute)?;
        Ok(())
    }

    /// The trip's own pricing: every route's ([`crate::route::pricing`]),
    /// less what the trip has banned.
    pub fn pricing<'a>(&'a self, walker: &'a Walker) -> impl Fn(&Room, &Exit) -> Option<f64> + 'a {
        let theirs = crate::route::pricing(walker);
        move |room, exit| {
            (!self.banned.contains(&(room.id, exit.to)))
                .then(|| theirs(room, exit))
                .flatten()
        }
    }

    /// The exit the plan means: of two joining the same rooms, the cheapest
    /// *this* walker can pay, which is the one the pathfinder chose.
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
}
