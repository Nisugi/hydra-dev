//! Hazards: what in a room hurts whoever stays, whether the game draws it as
//! an object or as a creature.
//!
//! # Two tables, because the game draws hazards two ways
//!
//! | drawn as | table |
//! |---|---|
//! | a room object, unbolded in `room objs` | [`OBJECTS`], 13 names |
//! | a creature, bolded, with a `<crtrStatus>` | [`CREATURES`], 2 names |
//!
//! The object-type table (`data/gameobj-data.tsv`) has no hazard category
//! (`cut -f2 gameobj-data.tsv | sort -u`), which is why these lists exist. A
//! `gas cloud` object is one of [`OBJECTS`]' `cloud`.
//!
//! # The two creatures a hunt would otherwise attack
//!
//! Both are ordinary bestiary rows with hit points (`data/creatures.tsv`,
//! `shimmering_fungus` and `wasp_nest`), and `gameobj-data.tsv`'s
//! `aggressive npc` names both, so a target list holding `any` would attack
//! them. A hunt should refuse them: drop them from its targets and leave
//! when nothing else is left, or walk away from a wasp nest. The fungus
//! summons maw spores (`creatures.tsv`'s `special_other`), and its shudder
//! warns that the ground is about to erupt.
//!
//! # Not here
//!
//! The gas-cloud warning lines (a cloud forming above you, sparks, rumbling,
//! dispersing). They are a room's state over time, which the hunt's flee
//! messages already read as phrases.

use std::sync::OnceLock;

use super::creatures::CreatureInstance;
use super::creatures::instance::without_boon;
use super::room::{Room, RoomItem};
use super::text::Pat;

/// The room objects that are hazards. Each matches as whole words anywhere in the name, ignoring
/// case, so `cloud` is also a gas cloud and `web` a sticky web.
pub const OBJECTS: [&str; 13] = [
    "acidic cloud of mist",
    "glimmering boltstone apparatus",
    "pale hovering runestone",
    "cloud",
    "unearthly silvery blue globe",
    "spiraling ghostly rift",
    "sandstorm",
    "vine",
    "black metal bomb",
    "black void",
    "windy vortex",
    "web",
    "whirlwind",
];

/// The creatures a hunt never targets, matched as the whole name, ignoring
/// case.
pub const CREATURES: [&str; 2] = ["shimmering fungus", "wasp nest"];

fn objects() -> &'static Pat {
    static P: OnceLock<Pat> = OnceLock::new();
    P.get_or_init(|| {
        let names = OBJECTS.map(regex::escape).join("|");
        Pat::new(&format!(r"(?i)\b(?:{names})\b"))
    })
}

/// Is a room object with this name a hazard? One of [`OBJECTS`] as whole
/// words, and not a disk: any name holding `disk` is excluded.
#[must_use]
pub fn is_object(name: &str) -> bool {
    !name.to_ascii_lowercase().contains("disk") && objects().is_match(name)
}

/// Is a creature with this display name a hazard? The whole name is one of
/// [`CREATURES`], ignoring case.
#[must_use]
pub fn is_creature(name: &str) -> bool {
    let name = name.trim();
    CREATURES.iter().any(|c| c.eq_ignore_ascii_case(name))
}

impl Room {
    /// The hazard objects lying in the room. Empty is the
    /// ordinary answer, and also the answer before `room objs` has been seen.
    pub fn hazards(&self) -> impl Iterator<Item = &RoomItem> {
        self.objects.iter().filter(|item| is_object(&item.text))
    }
}

impl CreatureInstance {
    /// **Is it a hazard rather than a target?** A wasp nest or a shimmering
    /// fungus, by its name or its name with a boon adjective stripped, as the
    /// bestiary retries a lookup. `false` is every other creature: the list
    /// is two names long, so `false` means "not one of those", not "safe".
    #[must_use]
    pub fn hazard(&self) -> bool {
        is_creature(&self.name) || without_boon(&self.name).is_some_and(|n| is_creature(&n))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_object_pattern_compiles() {
        assert!(objects().compiled());
    }
}
