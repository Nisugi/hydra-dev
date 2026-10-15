//! `gem list all`, typed: the collection, which gemstones are equipped,
//! and each property with its rank and mnemonic; then the equip and
//! unequip answers keeping the set current between listings.
//!
//! `gem_list_all.xml` is a real listing, cut from a recording. The answers
//! are the game's own two lines, as recorded.

use hydra_model::GameState;
use hydra_model::state::character::gemstones::Binding;
use hydra_model::state::character::snapshot::{CharacterSnapshot, Group};
use hydra_protocol::Parser;

/// A property as the test reads it: mnemonic, name, rank.
type Named<'a> = (&'a str, &'a str, Option<(u8, u8)>);

const LISTING: &str = include_str!("../../hydra-protocol/tests/fixtures/gem_list_all.xml");

fn fed(state: &mut GameState, wire: &str) {
    for frame in Parser::new().push_bytes(wire.as_bytes()) {
        state.apply(&frame);
    }
}

#[test]
fn the_listing_is_the_collection_with_its_properties_and_ranks() {
    let mut state = GameState::default();
    fed(&mut state, LISTING);
    let gems = &state.character.gemstones;
    assert_eq!(gems.collection.len(), 20);
    let six = &gems.collection[5];
    assert_eq!(six.number, 6);
    assert_eq!(six.description, "a broken sanguine jewel");
    assert_eq!(six.binding, Binding::Greater);
    assert!(six.equipped);
    let names: Vec<Named<'_>> = six
        .properties
        .iter()
        .map(|p| (p.mnemonic.as_str(), p.name.as_str(), p.rank))
        .collect();
    assert_eq!(
        names,
        [
            ("boldbrawler", "Bold Brawler", Some((1, 5))),
            ("hunterafter", "Hunter's Afterimage", Some((3, 5))),
            ("mirrorimage", "Mirror Image", Some((1, 5))),
        ]
    );
    let seven = &gems.collection[6];
    assert_eq!(seven.binding, Binding::Lesser);
    assert_eq!(seven.properties[0].name, "Journey's Beginning");
    assert_eq!(seven.properties[0].rank, None, "a property with no ranks");
    let equipped: Vec<u32> = gems.equipped().map(|g| g.number).collect();
    assert_eq!(equipped, [2, 4, 6, 7]);
    let (gemstone, property) = gems.equipped_property("mirrorimage").expect("equipped");
    assert_eq!(gemstone.number, 6);
    assert_eq!(property.rank, Some((1, 5)));
    assert!(gems.equipped_property("stamprism").is_some());
    assert!(
        gems.equipped_property("seraphicveil").is_none(),
        "not equipped"
    );
}

#[test]
fn the_equip_answers_flip_the_jewel_they_name() {
    let mut state = GameState::default();
    fed(&mut state, LISTING);
    fed(
        &mut state,
        "Focusing briefly, you release your attunement on your sanguine jewel and cease to \
         benefit from its powers.\n<prompt time=\"1791346080\">&gt;</prompt>\n",
    );
    assert!(!state.character.gemstones.collection[5].equipped);
    assert!(
        state
            .character
            .gemstones
            .equipped_property("mirrorimage")
            .is_none()
    );
    fed(
        &mut state,
        "Focusing briefly, you prepare your hematite jewel for use.\n\
         <prompt time=\"1791346083\">&gt;</prompt>\n",
    );
    assert!(state.character.gemstones.collection[0].equipped);
    assert!(
        state
            .character
            .gemstones
            .equipped_property("pixiemischief")
            .is_some()
    );
    // A jewel no gemstone is called, or two are, changes nothing.
    fed(
        &mut state,
        "Focusing briefly, you prepare your blue jewel for use.\n\
         <prompt time=\"1791346084\">&gt;</prompt>\n",
    );
    let equipped: Vec<u32> = state
        .character
        .gemstones
        .equipped()
        .map(|g| g.number)
        .collect();
    assert_eq!(equipped, [1, 2, 4, 7], "two blue jewels: neither flipped");
}

/// The listing is a group of its own: taught by `gem list all`, kept in the
/// snapshot, and restored from it.
#[test]
fn the_gemstones_are_a_group_the_listing_teaches() {
    assert_eq!(Group::Gemstones.sync_commands(), ["gem list all"]);
    assert_eq!(Group::Gemstones.refresh_command(), "gem list all");
    assert!(Group::ALL.contains(&Group::Gemstones));
    let mut state = GameState::default();
    fed(&mut state, LISTING);
    let snapshot = CharacterSnapshot::of(
        "Nisugi",
        "Prime",
        &state.character,
        std::collections::BTreeMap::new(),
    );
    assert_eq!(snapshot.gemstones.collection.len(), 20);
    let mut fresh = GameState::default();
    assert!(snapshot.restore_into(&mut fresh.character));
    assert_eq!(fresh.character.gemstones, state.character.gemstones);
}

/// The chunk's facts carry the gemstones on the first chunk after they
/// move (a listing, a flip), and not on the chunks between.
#[test]
fn the_facts_carry_the_set_when_it_moves() {
    let mut state = GameState::default();
    fed(&mut state, LISTING);
    let facts = state.combat_mut().take_facts();
    let carried = facts.iter().filter_map(|f| f.gemstones.as_ref()).count();
    assert_eq!(carried, 1, "the listing's chunk carries the set");
    let set = facts
        .iter()
        .find_map(|f| f.gemstones.clone())
        .expect("carried");
    assert_eq!(set.equipped().count(), 4);
    assert!(set.known());
    fed(
        &mut state,
        "You feel fully rested.\n<prompt time=\"1791346081\">&gt;</prompt>\n",
    );
    let facts = state.combat_mut().take_facts();
    assert!(facts.iter().all(|f| f.gemstones.is_none()), "nothing moved");
    fed(
        &mut state,
        "Focusing briefly, you release your attunement on your sanguine jewel and cease to \
         benefit from its powers.\n<prompt time=\"1791346082\">&gt;</prompt>\n",
    );
    let facts = state.combat_mut().take_facts();
    let set = facts
        .iter()
        .find_map(|f| f.gemstones.clone())
        .expect("the flip's chunk carries the set");
    assert_eq!(set.equipped().count(), 3);
}
