//! The one loop that runs every named routine ([`super::super::routines`]):
//! show the solver what the walker sees, do what it asks, and show it again.
//!
//! **A routine's moves go back through the trip** ([`Trip::aside`]), so `go
//! door` inside a puzzle has the same ladder of remedies as a plain exit, and
//! whatever its steps change is owed back by the trip like any crossing's.
//! A routine's walk to a room or a tag ([`Next::WalkTo`],
//! [`Next::WalkToTag`]) is a trip inside the trip: the same driver walks it,
//! with the same hands and the same stop. A line's own answer is waited for
//! by the driver, by what it hears ([`Driver::ask_answered`]).

use std::collections::BTreeMap;
use std::time::Duration;

use cena_map::{Action, Map, RoomId, Routine, Step};
use hydra_model::ChunkLine;
use hydra_model::movement::{self, MoveFeedback};
use hydra_session::Origin;
use tokio::time::Instant;

use super::super::Trip;
use super::super::mover::wait_ms;
use super::super::routines::{Answers, Next, Seen, Solver, solver_for};
use super::{DEED_DEADLINE, Driver, Ended, Setting, Turn};
use crate::route::{Meant, destination};

/// How many things one routine may ask for: the driver's stop, above any
/// solver's own, since some routines loop with no bound of their own.
const MAX_ASKS: u32 = 2000;
/// How often a command refused for roundtime is sent again.
const MAX_WAITS: u32 = 3;

impl<F: FnMut(&[u32]), W: FnMut(&BTreeMap<String, String>)> Driver<'_, F, W> {
    /// Run a routine to its end. `false`: it could not cross.
    pub(super) async fn solve(
        &mut self,
        trip: &mut Trip,
        map: &Map,
        setting: &Setting,
        routine: &Routine,
    ) -> Result<bool, Ended> {
        let Some(goal) = trip.routine_to() else {
            return Ok(false);
        };
        let mut solver = solver_for(routine, map, goal, &mut self.kept);
        let crossed = self
            .ask_solver(trip, map, setting, solver.as_mut(), goal)
            .await;
        solver.keep(&mut self.kept);
        crossed
    }

    /// Show the solver what is seen and do what it asks, until it is done.
    async fn ask_solver(
        &mut self,
        trip: &mut Trip,
        map: &Map,
        setting: &Setting,
        solver: &mut (dyn Solver + Send),
        goal: RoomId,
    ) -> Result<bool, Ended> {
        let mut ok = true;
        let mut answer: Vec<ChunkLine> = Vec::new();
        let mut shown_after_put: Option<usize> = None;
        for _ in 0..MAX_ASKS {
            self.drain(trip).await?;
            let here = self.locate(map);
            let walker = self.walker(setting);
            let next = solver.next(&Seen {
                here,
                goal,
                walker: &walker,
                state: &self.state,
                answer: &answer,
                ok,
                random: trip.draw(),
            });
            answer.clear();
            // What the solver has been shown: an `Await` starts after it, not
            // after whatever came since. A recital outlasts the prompt that
            // answers `touch mural`, and its first verses arrive in between.
            let shown = shown_after_put
                .take()
                .filter(|_| matches!(next, Next::Await(..)));
            ok = true;
            match next {
                Next::Put(command) => {
                    answer = self.put(trip, &command).await?;
                    shown_after_put = Some(answer.len());
                }
                Next::Ask(command, answers) => {
                    answer = self.ask_answered(trip, &command, answers.test).await?;
                    shown_after_put = Some(answer.len());
                }
                Next::Go(command) => {
                    let step = Step {
                        action: Action::Move(command),
                        when: None,
                    };
                    ok = self.aside(trip, map, setting, vec![step]).await?;
                }
                Next::Steps(steps) => ok = self.aside(trip, map, setting, steps).await?,
                Next::WalkTo(room) => ok = self.walk_to(trip, map, setting, room).await?,
                Next::WalkToTag(tag) => {
                    let room = here.and_then(|from| {
                        match destination(map, &walker, from, &tag, &setting.targets) {
                            Meant::Room(room) => Some(room),
                            Meant::Several(_) | Meant::Nowhere => None,
                        }
                    });
                    ok = match room {
                        Some(room) => self.walk_to(trip, map, setting, room).await?,
                        None => false,
                    };
                }
                Next::Await(lines, ms) => {
                    ok = self.await_line(trip, &lines, ms, shown).await?;
                    answer.clone_from(&self.answer);
                }
                Next::Pause(ms) => {
                    let until = Instant::now() + Duration::from_millis(ms);
                    while Instant::now() < until {
                        self.hold(trip, until - Instant::now()).await?;
                    }
                }
                Next::Stop(why) => return Err(Ended::Halted(why)),
                Next::Done => return Ok(true),
                Next::Failed => return Ok(false),
            }
        }
        Ok(false)
    }

    /// Send `command` and give back **its own** answer: from the first line
    /// `answers` accepts to the prompt after it -- past prompts the game sent
    /// for something else, and not a late answer to an earlier line, which
    /// came before it. Empty when nothing answered within
    /// [`DEED_DEADLINE`]. Roundtime is waited out and the line sent again.
    async fn ask_answered(
        &mut self,
        trip: &mut Trip,
        command: &str,
        answers: Answers,
    ) -> Result<Vec<ChunkLine>, Ended> {
        for _ in 0..MAX_WAITS {
            self.out_of_roundtime(trip).await?;
            self.answer.clear();
            if !self.handle.write(command, Origin::Travel).await {
                return Err(Ended::Lost);
            }
            let until = Instant::now() + DEED_DEADLINE;
            let mut from: Option<(usize, u64)> = None;
            while Instant::now() < until {
                if from.is_none() {
                    from = self
                        .answer
                        .iter()
                        .rposition(|line| answers(line.text().trim()))
                        .map(|at| (at, self.prompts));
                }
                // Its own prompt: one after the answering line came.
                if from.is_some_and(|(_, prompts)| self.prompts > prompts) {
                    break;
                }
                self.hold(trip, until - Instant::now()).await?;
            }
            let wait = self
                .answer
                .iter()
                .find_map(|line| match movement::classify(&line.text()) {
                    Some(MoveFeedback::Wait(seconds)) => Some(seconds),
                    _ => None,
                });
            if let (None, Some(seconds)) = (from, wait) {
                let until = Instant::now() + Duration::from_millis(wait_ms(seconds));
                while Instant::now() < until {
                    self.hold(trip, until - Instant::now()).await?;
                }
                continue;
            }
            return Ok(match from {
                Some((at, _)) => self.answer[at.min(self.answer.len())..].to_vec(),
                None => Vec::new(),
            });
        }
        Ok(Vec::new())
    }

    /// Steps run beside the plan, to their end: whether they worked.
    pub(super) async fn aside(
        &mut self,
        trip: &mut Trip,
        map: &Map,
        setting: &Setting,
        steps: Vec<Step>,
    ) -> Result<bool, Ended> {
        trip.aside(steps, None);
        loop {
            match Box::pin(self.turn(trip, map, setting)).await? {
                Turn::Aside(worked) => return Ok(worked),
                Turn::Arrived => return Ok(true),
                Turn::On => {}
            }
        }
    }

    /// A trip inside the trip, to `room`: `false` when there is no way.
    pub(super) async fn walk_to(
        &mut self,
        trip: &mut Trip,
        map: &Map,
        setting: &Setting,
        room: RoomId,
    ) -> Result<bool, Ended> {
        let mut inner = Trip::seeded(room, trip.draw());
        // What the routine put away is its own to take back: set aside for
        // the walk, so a crossing on the way that empties and fills the
        // hands takes back only what it put away itself.
        let outer = std::mem::take(&mut self.stored);
        let walked = Box::pin(self.walk(&mut inner, map, setting)).await;
        let left = std::mem::replace(&mut self.stored, outer);
        self.stored.extend(left);
        match walked {
            // The routine reads the room it walked to: not before it is
            // told, which a move sent ahead lands well ahead of.
            Ended::Arrived => {
                self.until_the_room_is_told(trip).await?;
                Ok(true)
            }
            Ended::Failed(_) => Ok(false),
            stopped => Err(stopped),
        }
    }

    /// Until the game says one of these, or `ms`. `false`: it never did.
    async fn await_line(
        &mut self,
        trip: &mut Trip,
        lines: &[String],
        ms: u64,
        shown: Option<usize>,
    ) -> Result<bool, Ended> {
        // After a `Put`, only its answer is old news; otherwise all of it is.
        match shown {
            Some(shown) => drop(self.answer.drain(..shown.min(self.answer.len()))),
            None => self.answer.clear(),
        }
        let until = Instant::now() + Duration::from_millis(ms);
        loop {
            let said = self.answer.iter().any(|line| {
                let text = line.text();
                lines.iter().any(|wanted| text.contains(wanted.as_str()))
            });
            if said || Instant::now() >= until {
                return Ok(said);
            }
            self.hold(trip, until - Instant::now()).await?;
        }
    }
}
