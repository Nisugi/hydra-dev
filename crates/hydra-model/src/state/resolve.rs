//! What does a name mean? Turning `"kron"` into an item the game will accept.
//!
//! # Resolution only
//!
//! Using an item splits in two:
//!
//! | | What it does |
//! |---|---|
//! | **Resolution** | "which item does this name mean?" |
//! | **Manipulation** | get it, wear it, swap hands, retry |
//!
//! Manipulation sends commands and watches for the reply, which needs a
//! connection and roundtime; it belongs above this crate, which has no
//! socket. Resolution needs nothing but state, and is what everything above
//! it will ask first. It is all this module does.
//!
//! # The ordering is the real content
//!
//! [`GameState::find_items`] sorts by two keys, in the order the game itself
//! resolves a bare noun in:
//!
//! 1. **How specific the match is** -- the whole name beats part of it beats
//!    a loose hit ([`Specificity`]).
//! 2. **Where the item is** -- hands, then the ready list, then worn, then
//!    inside a container ([`Location`]).
//!
//! Both matter, and the second is why this cannot live below `GameState`: it
//! reads the hands, the ready list and the inventory tree at once.
//!
//! # No regex
//!
//! Matching is over words, so a caller's string is never compiled into a
//! pattern: a profile naming a bag `"pack (old)"` cannot raise or mismatch
//! on its metacharacters.

use crate::state::GameState;
use crate::state::containers::{ReadySlot, StowSlot};

/// How well a name matched an item, best first.
///
/// A type rather than `0 | 1 | 2`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Specificity {
    /// The name is the item's whole name.
    Exact,
    /// The name is a run of whole words inside the item's name.
    Phrase,
    /// The name matched loosely -- a single word, or words in order but apart.
    Loose,
}

/// Where an item is, in the order the game resolves a bare noun.
///
/// Hands, the ready list, worn, in a container, and last items known only
/// from the inventory tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Location {
    /// In a hand. Already held, so nothing needs fetching.
    Hand,
    /// Named by the ready list.
    Ready,
    /// Worn. Needs `remove`, not `get`.
    Worn,
    /// Inside a container that has been looked in.
    Container,
    /// Known only from the inventory snapshot -- possibly in a container
    /// nobody has opened.
    Inventory,
}

/// One candidate for a name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    /// The item's exist id. **What a command targets.**
    pub id: String,
    /// Its display name.
    pub name: String,
    /// How well the name matched.
    pub specificity: Specificity,
    /// Where it is.
    pub location: Location,
}

/// Whether `name` matches `item`, and how well.
///
/// Whether it matches and how well are one question, so one function answers
/// both.
///
/// **Word-based, not regex.** The three cases are tested directly, so no
/// caller's string is ever compiled.
#[must_use]
pub fn match_of(item_name: &str, name: &str) -> Option<Specificity> {
    let wanted = name.trim().to_lowercase();
    if wanted.is_empty() {
        return None;
    }
    let actual = item_name.trim().to_lowercase();
    if actual == wanted {
        return Some(Specificity::Exact);
    }
    // A run of whole words: `"long bow"` in `"a scorched glowbark long bow"`,
    // but not `"ow"` in `"bow"`.
    if contains_words(&actual, &wanted) {
        return Some(Specificity::Phrase);
    }
    // The loose form: the first word, then anything, then the rest. Words
    // in order but not adjacent.
    words_in_order(&actual, &wanted).then_some(Specificity::Loose)
}

/// Whether `haystack` contains `needle` on whole-word boundaries.
fn contains_words(haystack: &str, needle: &str) -> bool {
    haystack
        .match_indices(needle)
        .any(|(at, _)| starts_word(haystack, at) && ends_word(haystack, at + needle.len()))
}

/// Whether position `at` begins a word.
fn starts_word(text: &str, at: usize) -> bool {
    at == 0 || text[..at].ends_with(char::is_whitespace)
}

/// Whether position `at` ends a word.
fn ends_word(text: &str, at: usize) -> bool {
    at == text.len() || text[at..].starts_with(char::is_whitespace)
}

/// Whether every word of `needle` appears in `haystack`, in order, on word
/// boundaries.
fn words_in_order(haystack: &str, needle: &str) -> bool {
    let mut rest = haystack;
    for word in needle.split_whitespace() {
        let Some(at) = rest
            .match_indices(word)
            .find(|&(at, _)| starts_word(rest, at) && ends_word(rest, at + word.len()))
            .map(|(at, _)| at)
        else {
            return false;
        };
        rest = &rest[at + word.len()..];
    }
    true
}

impl GameState {
    /// Every item this name could mean, best first.
    ///
    /// **Sends nothing** -- it reads the
    /// hands, the ready list and the inventory this state already holds, so
    /// the answer is only as good as what the game has said. A caller that
    /// needs certainty refreshes inventory first, which is a behavior's job.
    ///
    /// Ordered by [`Specificity`] then [`Location`]: the order the game
    /// itself resolves a bare noun in. Duplicate ids collapse; items with the
    /// **same name** collapse too, because they are interchangeable -- and a
    /// caller picking between two identical names has no basis to choose.
    #[must_use]
    pub fn find_items(&self, name: &str) -> Vec<Match> {
        let mut found: Vec<Match> = self
            .candidates()
            .filter_map(|(id, item_name, location)| {
                match_of(&item_name, name).map(|specificity| Match {
                    id,
                    name: item_name,
                    specificity,
                    location,
                })
            })
            .collect();
        // `sort_by_key` is stable, so equal (specificity, location) pairs keep
        // the order `candidates` yielded, which is what makes a replay
        // deterministic.
        found.sort_by_key(|m| (m.specificity, m.location));
        let mut seen_ids = Vec::new();
        let mut seen_names = Vec::new();
        found.retain(|m| {
            let fresh = !seen_ids.contains(&m.id) && !seen_names.contains(&m.name);
            if fresh {
                seen_ids.push(m.id.clone());
                seen_names.push(m.name.clone());
            }
            fresh
        });
        found
    }

    /// The single best item this name means, or `None`.
    ///
    /// A caller decides what an unresolvable name means, because at this
    /// layer it is a question, not an error.
    #[must_use]
    pub fn find_item(&self, name: &str) -> Option<Match> {
        self.find_items(name).into_iter().next()
    }

    /// Which hand holds this id, if either.
    ///
    /// **By id, not name** -- which is what
    /// [`Hand`](super::hands::Hand) carrying the wire's `exist=` bought.
    #[must_use]
    pub fn hand_holding(&self, id: &str) -> Option<Held> {
        if self.right_hand.holds(id) {
            return Some(Held::Right);
        }
        self.left_hand.holds(id).then_some(Held::Left)
    }

    /// Whether the object with exist id `id` (a leading `#` allowed) is known
    /// to be the character's own: in a hand, worn, named by a stow or ready
    /// slot, in the inventory tree, or listed inside a container window whose
    /// object is one of those.
    ///
    /// **Known, not merely possible.** `false` for anything the model has
    /// not seen as carried -- an object in the room, a player, a bin, or an
    /// item of the character's the game has not listed yet -- so a caller
    /// that must never put something where it is lost refuses on `false`. A container window is
    /// not taken as the character's on its own: only one whose object is
    /// carried, one level down.
    #[must_use]
    pub fn carries(&self, id: &str) -> bool {
        let id = id.strip_prefix('#').unwrap_or(id);
        if id.is_empty() {
            return false;
        }
        self.carries_directly(id)
            || self.inventory.containers().any(|(window, container)| {
                let object = container.target.as_deref().unwrap_or(window);
                self.carries_directly(object) && container.items.iter().any(|item| item.id == id)
            })
    }

    /// [`Self::carries`] without looking inside a container window.
    fn carries_directly(&self, id: &str) -> bool {
        let listed = |items: Option<&[super::containers::ItemRef]>| {
            items.is_some_and(|items| items.iter().any(|item| item.id == id))
        };
        self.hand_holding(id).is_some()
            || listed(self.worn.items())
            || StowSlot::ALL
                .into_iter()
                .any(|slot| self.containers.stow(slot).is_some_and(|item| item.id == id))
            || ReadySlot::ALL.into_iter().any(|slot| {
                self.containers
                    .ready(slot)
                    .is_some_and(|item| item.id == id)
            })
            || self.inventory_snapshot.get(id).is_some()
    }

    /// Every item the game has named, with where it is.
    ///
    /// One pass, including the inventory-only fallback. Yielded in
    /// [`Location`] order so the sort above is stable against it.
    fn candidates(&self) -> impl Iterator<Item = (String, String, Location)> + '_ {
        let hands = [&self.right_hand, &self.left_hand]
            .into_iter()
            .filter_map(|hand| {
                Some((
                    hand.id()?.to_owned(),
                    hand.name()?.to_owned(),
                    Location::Hand,
                ))
            });
        let ready = ReadySlot::ALL.into_iter().filter_map(|slot| {
            let item = self.containers.ready(slot)?;
            Some((item.id.clone(), item.text.clone(), Location::Ready))
        });
        let carried = self.inventory_snapshot.all().map(|item| {
            // `worn,player` is worn; anything else the snapshot lists is
            // inside something. The distinction decides `remove` against
            // `get`.
            let where_it_is = if item.relation == "worn" {
                Location::Worn
            } else {
                Location::Inventory
            };
            (item.id.clone(), item.name.clone(), where_it_is)
        });
        let in_containers = self.inventory.containers().flat_map(|(_, container)| {
            container
                .items
                .iter()
                .map(|item| (item.id.clone(), item.text.clone(), Location::Container))
        });
        hands.chain(ready).chain(carried).chain(in_containers)
    }
}

/// Which hand holds something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// The right hand.
    Right,
    /// The left hand.
    Left,
}
