//! A note deposited at a bank goes out as `deposit all`.
//!
//! The teller states what notes are worth only when they go in together
//! (`They add up to N silvers`); a note deposited by name gets `You deposit
//! your note into your account.`, which states nothing, and the ledger's
//! silver (`hydra_silver`) would miss it. So at a bank, `deposit` followed
//! by a note (`note`, `scrip` or `chit`, as the model names them) is sent
//! as `deposit all`. Coins deposited by amount state it already and go as
//! typed, as does every line anywhere else, to the caster and the game.
//!
//! A bank is a room the map tags `bank`, looked up by the uid the game's
//! `<nav rm=>` gives on arrival. A room the map does not know is not a bank.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use hydra_protocol::Frame;

use hydra_session::{Event, Origin, SessionHandle, Taker};
use hydra_travel::{Map, Uid};
use tokio::sync::broadcast::error::RecvError;

/// What a deposit at a bank is sent as.
const DEPOSIT_ALL: &str = "deposit all";

/// The rule in front of `inner`: a `deposit` line at a bank is sent as
/// `deposit all` and claimed; every other line is `inner`'s to take. A task
/// keeps whether the character is at a bank, from each arrival; it ends
/// with the session.
pub(crate) fn start(handle: &SessionHandle, inner: Taker) -> Taker {
    let at_bank = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&at_bank);
    let watched = handle.clone();
    tokio::spawn(hydra_mem::task(hydra_mem::Part::Commands, async move {
        watch(&watched, &flag).await;
    }));
    let sender = handle.clone();
    Arc::new(move |line: &str| {
        if rewrites(line) && at_bank.load(Ordering::Relaxed) {
            let handle = sender.clone();
            tokio::spawn(async move {
                let _ = handle.write(DEPOSIT_ALL, Origin::Player).await;
            });
            return true;
        }
        inner(line)
    })
}

/// Whether `line` is a deposit the rule sends as `deposit all`: `deposit`
/// with a note named after it, by its noun, in any words (`deposit note`,
/// `deposit my scrips`, `deposit second chit`). Coins by amount, `deposit
/// all`, and a bare `deposit` go as typed.
pub(crate) fn rewrites(line: &str) -> bool {
    let line = line.trim();
    let Some((word, rest)) = line.split_once(char::is_whitespace) else {
        return false;
    };
    word.eq_ignore_ascii_case("deposit")
        && rest.split_whitespace().any(|word| {
            let word = word.trim_end_matches('s');
            hydra_model::state::bank::NOTE_NOUNS
                .iter()
                .any(|noun| word.eq_ignore_ascii_case(noun))
        })
}

/// Whether the room the game calls `nav_id` is a bank on `map`.
pub(crate) fn bank_at(map: &Map, nav_id: &str) -> bool {
    let Ok(number) = nav_id.trim().parse::<i64>() else {
        return false;
    };
    map.ids_for_uid(Uid(number))
        .iter()
        .filter_map(|id| map.room(*id))
        .any(|room| room.tags.iter().any(|tag| tag.eq_ignore_ascii_case("bank")))
}

/// Keep `at_bank` true while the character is in a room the map tags
/// `bank`, from each `<nav>`.
async fn watch(handle: &SessionHandle, at_bank: &AtomicBool) {
    let Some((_, mut events)) = handle.join().await else {
        return;
    };
    let map = tokio::task::spawn_blocking(hydra_travel::shared_map)
        .await
        .ok()
        .and_then(|loaded| loaded.as_ref().ok().map(|loaded| Arc::clone(&loaded.map)));
    let Some(map) = map else {
        return;
    };
    loop {
        match events.recv().await {
            Ok(Event::Frame(frame)) => {
                if let Frame::RoomId { id } = &*frame {
                    let here = id.as_deref().is_some_and(|id| bank_at(&map, id));
                    at_bank.store(here, Ordering::Relaxed);
                }
            }
            Ok(event) if event.ends() => return,
            Ok(_) | Err(RecvError::Lagged(_)) => {}
            Err(RecvError::Closed) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_note_deposited_by_name_is_rewritten() {
        assert!(rewrites("deposit note"));
        assert!(rewrites("DEPOSIT my Scrip"));
        assert!(rewrites("deposit second chit"));
        assert!(rewrites("deposit notes"));
        assert!(!rewrites("deposit"));
        assert!(!rewrites("deposit 1500"));
        assert!(!rewrites("deposit all"));
        assert!(!rewrites("withdraw 15000000 note"));
        assert!(!rewrites("depositor note"));
        assert!(!rewrites("deposit noted"));
    }

    #[test]
    fn a_bank_is_known_by_the_map_s_tag() {
        let Ok(loaded) = hydra_travel::shared_map().as_ref() else {
            panic!("the built-in map loads");
        };
        let map = &loaded.map;
        let bank = map
            .rooms()
            .iter()
            .find(|room| room.tags.iter().any(|tag| tag == "bank") && !room.uid.is_empty())
            .unwrap_or_else(|| panic!("the map has a bank with a uid"));
        let uid = bank.uid[0].0.to_string();
        assert!(bank_at(map, &uid), "room {} ({uid})", bank.id.0);
        let elsewhere = map
            .rooms()
            .iter()
            .find(|room| room.tags.is_empty() && !room.uid.is_empty())
            .unwrap_or_else(|| panic!("the map has an untagged room with a uid"));
        assert!(!bank_at(map, &elsewhere.uid[0].0.to_string()));
        assert!(!bank_at(map, "not a number"));
        assert!(!bank_at(map, ""));
    }
}
