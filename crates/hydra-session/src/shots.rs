//! Who shot from hiding, when the game does not say.
//!
//! A shot from hiding names no one: `A faewood arrow flies out of the shadows
//! toward a troll!`. When the archer is another of Hydra's characters, Hydra
//! saw the command go out, before the game answered anyone. So every character
//! notes each shot it sends while hidden, and one that reads an unnamed shot
//! asks who sent one at that creature, from that room, just then.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

/// How long before the line a shot's command may have gone, in the game's
/// seconds: a shot waits on its roundtime.
const WINDOW: u32 = 6;
/// The most shots remembered, across every character.
const KEPT: usize = 64;

/// One shot sent while hidden.
#[derive(Clone, Debug)]
struct Shot {
    who: String,
    target: String,
    room: String,
    at: u32,
}

/// The shots Hydra's characters sent while hidden, shared between them.
#[derive(Clone, Debug, Default)]
pub struct Shots(Arc<Mutex<VecDeque<Shot>>>);

impl Shots {
    /// `who`, hidden in `room`, sent a shot at `target` at game time `at`.
    pub fn sent(&self, who: &str, target: &str, room: &str, at: u32) {
        let mut shots = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if shots.len() == KEPT {
            shots.pop_front();
        }
        shots.push_back(Shot {
            who: who.to_owned(),
            target: target.to_owned(),
            room: room.to_owned(),
            at,
        });
    }

    /// The one other character who shot at `target` from `room` just before
    /// `at`, `me` reading it; `None` when no one did, or more than one.
    #[must_use]
    pub fn shooter(&self, me: &str, target: &str, room: &str, at: u32) -> Option<String> {
        let shots = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let mut found: Option<&str> = None;
        for shot in shots.iter() {
            if shot.who != me
                && shot.target == target
                && shot.room == room
                && shot.at <= at.saturating_add(1)
                && at.saturating_sub(shot.at) <= WINDOW
            {
                match found {
                    Some(who) if who != shot.who => return None,
                    _ => found = Some(&shot.who),
                }
            }
        }
        found.map(str::to_owned)
    }
}

/// The creature a command fires at: `fire #123`, the id with no `#`.
#[must_use]
pub fn fired_at(command: &str) -> Option<&str> {
    let mut words = command.split_whitespace();
    if !words.next()?.eq_ignore_ascii_case("fire") {
        return None;
    }
    let id = words.next()?.strip_prefix('#')?;
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).then_some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shooter_is_the_one_other_who_fired_at_it_from_there_just_then() {
        let shots = Shots::default();
        shots.sent("Nisugi", "7", "room", 100);
        assert_eq!(
            shots.shooter("Dicate", "7", "room", 102).as_deref(),
            Some("Nisugi")
        );
        assert_eq!(
            shots.shooter("Nisugi", "7", "room", 102),
            None,
            "not itself"
        );
        assert_eq!(shots.shooter("Dicate", "8", "room", 102), None, "another");
        assert_eq!(shots.shooter("Dicate", "7", "hall", 102), None, "elsewhere");
        assert_eq!(
            shots.shooter("Dicate", "7", "room", 110),
            None,
            "too long ago"
        );
        shots.sent("Sugiin", "7", "room", 101);
        assert_eq!(
            shots.shooter("Dicate", "7", "room", 102),
            None,
            "two could have"
        );
    }

    #[test]
    fn only_a_fire_at_an_id_names_a_creature() {
        assert_eq!(fired_at("fire #702836362\n"), Some("702836362"));
        assert_eq!(fired_at("FIRE #7"), Some("7"));
        assert_eq!(fired_at("fire"), None);
        assert_eq!(fired_at("fire troll"), None);
        assert_eq!(fired_at("hide"), None);
    }
}
