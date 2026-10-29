//! Coin piles on the ground, by their id, shared by every character's
//! watcher in the process.
//!
//! A search or a mug states its silver only to the one who did it, and the
//! pile it drops gets one id everyone in the room sees. When another
//! character of the household picks that pile up, by hand or by the fossil
//! charm, the pile's birth says whose it was and how much it held. A pile
//! nobody here dropped is unknown, and the picker's own line has to say
//! what it held, if it does.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use hydra_ledger::Who;

/// How long a pile is remembered before it is dropped as stale: picked up
/// by someone outside the household, or left to the game's cleanup.
const KEEP_SECONDS: u64 = 60 * 60;

/// A pile's birth: who dropped it, and what it held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Birth {
    /// Whose search or mug dropped it.
    pub who: Who,
    /// The silver it held.
    pub amount: i64,
}

/// The piles known, by the game's id for each.
#[derive(Debug, Default)]
pub struct Piles {
    known: Mutex<HashMap<String, (Birth, u64)>>,
}

impl Piles {
    /// The process's one table: every character's watcher shares it.
    pub fn shared() -> &'static Self {
        static SHARED: OnceLock<Piles> = OnceLock::new();
        SHARED.get_or_init(Self::default)
    }

    /// A pile dropped: `who`'s, holding `amount`, with the id `id`.
    pub fn born(&self, id: &str, who: &Who, amount: i64) {
        let mut known = self
            .known
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let now = seconds_now();
        known.retain(|_, (_, at)| now.saturating_sub(*at) < KEEP_SECONDS);
        known.insert(
            id.to_owned(),
            (
                Birth {
                    who: who.clone(),
                    amount,
                },
                now,
            ),
        );
    }

    /// Whether the pile `id` has a birth here.
    #[must_use]
    pub fn knows(&self, id: &str) -> bool {
        self.known
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .contains_key(id)
    }

    /// The pile `id` grew by `amount`: a second search or mug dropped its
    /// silver onto a pile already there, which the game keeps as one. The
    /// pile stays its first finder's. Whether the pile was known.
    pub fn grew(&self, id: &str, amount: i64) -> bool {
        let mut known = self
            .known
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match known.get_mut(id) {
            Some((birth, _)) => {
                birth.amount += amount;
                true
            }
            None => false,
        }
    }

    /// The pile `id` picked up: its birth, and it is forgotten. `None` for
    /// a pile nobody here dropped.
    pub fn taken(&self, id: &str) -> Option<Birth> {
        let mut known = self
            .known
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        known.remove(id).map(|(birth, _)| birth)
    }
}

fn seconds_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pile_is_known_once_from_its_birth_to_its_pickup() {
        let piles = Piles::default();
        let zoleta = Who::new("prime", "Zoleta");
        piles.born("892676299", &zoleta, 686);
        assert_eq!(
            piles.taken("892676299"),
            Some(Birth {
                who: zoleta,
                amount: 686
            })
        );
        assert_eq!(piles.taken("892676299"), None);
        assert_eq!(piles.taken("1"), None);
    }

    #[test]
    fn a_pile_grows_and_keeps_its_first_finder() {
        let piles = Piles::default();
        let zoleta = Who::new("prime", "Zoleta");
        piles.born("1", &zoleta, 499);
        assert!(piles.knows("1"));
        assert!(piles.grew("1", 396));
        assert!(!piles.grew("2", 5));
        assert_eq!(
            piles.taken("1"),
            Some(Birth {
                who: zoleta,
                amount: 895
            })
        );
    }
}
