//! A move under way: sent, and insisted on until the room changes, with
//! Lich's ladder of remedies behind it ([`super::recovery`]) and Vellum's
//! rules round it ([`super`]'s module docs).
//!
//! Blueprint: Cena's `cena-behavior/src/travel/mover.rs`, its `Mover`. The
//! two remedies that need the hands or a spell -- emptying them for a climb,
//! Sigil of Resolve for a walker too injured -- wait for the deeds of
//! stage 3: until then the exit is given up for the trip, not retried blind,
//! as Cena's stage 2 had it.

use cena_map::{Cond, RoomId, Walker};

use super::recovery::{Attempt, First, Reaction};
use super::run::{Out, Tick};

/// An unanswered move is sent again after this. Vellum's `STEP_TIMEOUT_MS`.
pub const STEP_TIMEOUT_MS: u64 = 8000;
/// ...this many times. Vellum's `MAX_EDGE_RETRIES`.
pub const MAX_RESENDS: u32 = 2;
const STUN_POLL_MS: u64 = 500;

/// Lich sleeps N - 0.2 seconds, or 0.3 for a wait of one.
pub(super) fn wait_ms(seconds: u32) -> u64 {
    if seconds > 1 {
        u64::from(seconds) * 1000 - 200
    } else {
        300
    }
}

/// A move under way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Mover {
    from: RoomId,
    attempt: Attempt,
    sent_at: u64,
    resends: u32,
    hold_until: u64,
    again: bool,
    unstunned: bool,
    /// Commands to send before the move is sent again.
    first: Vec<String>,
}

/// How a [`Mover`] ended.
pub(super) enum Moved {
    /// Still under way: do this.
    Not(Out),
    /// The room changed, or the game said it did.
    Landed { believed: bool },
}

impl Mover {
    pub(super) fn new(from: RoomId, command: &str, ms: u64) -> Mover {
        Mover {
            from,
            attempt: Attempt::new(command),
            sent_at: ms,
            resends: 0,
            hold_until: 0,
            again: false,
            unstunned: false,
            first: Vec::new(),
        }
    }

    pub(super) fn tick(&mut self, tick: &Tick<'_>) -> Moved {
        // A room change is looked at before anything that was heard.
        if tick.here != self.from {
            return Moved::Landed { believed: false };
        }
        let standing = tick
            .walker
            .posture
            .as_deref()
            .is_none_or(|is| is == "standing");
        // Sigil of Resolve is cast by a deed, which stage 3 brings.
        let resolve = false;
        for feedback in tick.feedback {
            match self.attempt.react(*feedback, standing, resolve) {
                Reaction::Again {
                    first,
                    after_ms,
                    unstunned,
                } => {
                    for first in first {
                        match first {
                            First::Send(command) => self.first.push(command),
                            // The hands or a spell: stage 3's deeds.
                            First::EmptyHands | First::Cast(_) => {
                                return Moved::Not(Out::GiveUp {
                                    ban: true,
                                    wrong: false,
                                });
                            }
                        }
                    }
                    self.hold_until = tick.ms + after_ms;
                    self.again = true;
                    self.unstunned = unstunned;
                }
                Reaction::GiveUp { wrong_for_map } => {
                    return Moved::Not(Out::GiveUp {
                        ban: true,
                        wrong: wrong_for_map,
                    });
                }
                Reaction::Landed => return Moved::Landed { believed: true },
            }
        }
        if !self.first.is_empty() {
            return Moved::Not(Out::Send(self.first.remove(0)));
        }
        if tick.ms < self.hold_until {
            return Moved::Not(Out::Hold);
        }
        if self.again {
            if self.unstunned && is_stunned(tick.walker) {
                self.hold_until = tick.ms + STUN_POLL_MS;
                return Moved::Not(Out::Hold);
            }
            self.again = false;
            self.sent_at = tick.ms;
            return Moved::Not(Out::Send(self.attempt.sent.clone()));
        }
        if tick.ms.saturating_sub(self.sent_at) < STEP_TIMEOUT_MS {
            return Moved::Not(Out::Hold);
        }
        // Silence. Not a failure: the game may only be slow.
        if self.resends < MAX_RESENDS {
            self.resends += 1;
            self.sent_at = tick.ms;
            return Moved::Not(Out::Send(self.attempt.sent.clone()));
        }
        Moved::Not(Out::GiveUp {
            ban: !tick.left_first_room,
            wrong: false,
        })
    }
}

pub(super) fn is_stunned(walker: &Walker) -> bool {
    Cond::Flag("stunned".to_owned()).holds(walker)
}
