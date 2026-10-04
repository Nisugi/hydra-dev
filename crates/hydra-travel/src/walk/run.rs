//! Crossing one exit: its steps, run one at a time. A plain exit is the
//! one-step list `[move "north"]`, so there is one way across and move
//! recovery lives inside it.
//!
//! Blueprint: Cena's `cena-behavior/src/travel/steps.rs`, its `Run`, as far
//! as stage 2 goes: a step that **moves**. The rest of the vocabulary --
//! exchanges, loops, waits and deeds -- is stage 3's, and the trip prices
//! those crossings shut until then ([`crate::coverage::RUNS`]).

use cena_map::{Action, RoomId, Step, Walker};
use hydra_model::movement::MoveFeedback;

use super::mover::{Moved, Mover};

/// What one tick of a crossing comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Out {
    Send(String),
    Hold,
    /// Every step is done.
    Done,
    /// This exit cannot be crossed on this trip. `ban`: never offer it
    /// again. `wrong`: the game said there is no such way.
    GiveUp {
        ban: bool,
        wrong: bool,
    },
    /// The game said a move landed where no room change could show it.
    Believed(RoomId),
}

/// What the trip knows this tick, lent to the crossing.
pub(super) struct Tick<'a> {
    pub walker: &'a Walker,
    pub here: RoomId,
    pub ms: u64,
    /// Lines heard since the last tick, named by Lich's ladder.
    pub feedback: &'a [MoveFeedback],
    /// The trip has left the room it began in: see [`Mover`]'s ban rule.
    pub left_first_room: bool,
}

/// One exit being crossed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Run {
    pub from: RoomId,
    /// The room the exit leaves in the map: `from`, unless the path passed
    /// through a room only the map has. It is what a ban names.
    pub leaving: RoomId,
    pub expected: RoomId,
    steps: Vec<Step>,
    at: usize,
    moving: Option<Mover>,
}

impl Run {
    pub fn new(from: RoomId, leaving: RoomId, expected: RoomId, steps: Vec<Step>) -> Run {
        Run {
            from,
            leaving,
            expected,
            steps,
            at: 0,
            moving: None,
        }
    }

    pub fn tick(&mut self, tick: &Tick<'_>) -> Out {
        loop {
            if let Some(mut mover) = self.moving.take() {
                match mover.tick(tick) {
                    Moved::Not(out) => {
                        self.moving = Some(mover);
                        return out;
                    }
                    Moved::Landed { believed: true } => return Out::Believed(self.expected),
                    Moved::Landed { believed: false } => self.at += 1,
                }
            }
            let Some(step) = self.steps.get(self.at).cloned() else {
                return Out::Done;
            };
            if step
                .when
                .as_ref()
                .is_some_and(|when| !when.holds(tick.walker))
            {
                self.at += 1;
                continue;
            }
            let Action::Move(command) = step.action else {
                // Stage 3's: never planned before then.
                return cannot();
            };
            let Some(command) = filled(&command, tick.walker) else {
                return cannot();
            };
            self.moving = Some(Mover::new(tick.here, &command, tick.ms));
            return Out::Send(command);
        }
    }
}

fn cannot() -> Out {
    Out::GiveUp {
        ban: true,
        wrong: false,
    }
}

/// A command with its `{setting:…}` placeholders filled from the walker's
/// settings. `None` when one cannot be: a setting not set, or a
/// placeholder of stage 3's (`{item:…}`, `{told}`).
pub(super) fn filled(command: &str, walker: &Walker) -> Option<String> {
    let mut out = String::new();
    let mut rest = command;
    while let Some((before, after)) = rest.split_once('{') {
        let (name, tail) = after.split_once('}')?;
        out.push_str(before);
        let value = walker
            .settings
            .get(name.strip_prefix("setting:")?)
            .filter(|value| !value.is_empty())?;
        out.push_str(value);
        rest = tail;
    }
    out.push_str(rest);
    Some(out)
}
