//! `inventory enhancive list`, typed: every item held and worn with what
//! charges it, from `enhancive_list.xml`, a real list cut from a recording.

use hydra_model::state::character::snapshot::{CharacterSnapshot, Group};
use hydra_model::{Charged, Charges, GameState};
use hydra_protocol::Parser;

const LISTING: &str = include_str!("../../hydra-protocol/tests/fixtures/enhancive_list.xml");

fn fed(state: &mut GameState, wire: &str) {
    for frame in Parser::new().push_bytes(wire.as_bytes()) {
        state.apply(&frame);
    }
}

#[test]
fn the_list_is_every_item_with_what_charges_it() {
    let mut state = GameState::default();
    assert!(!state.character.enhancive_items.listed);
    fed(&mut state, LISTING);
    let items = &state.character.enhancive_items;
    assert!(items.listed);
    assert!(items.held.is_empty(), "not holding any");
    assert_eq!(items.worn.len(), 13);
    let bow = &items.worn[0];
    assert_eq!(bow.name, "a scorched glowbark long bow");
    assert_eq!(bow.exist.as_deref(), Some("687782633"));
    assert_eq!(bow.noun.as_deref(), Some("bow"));
    assert_eq!(
        bow.charges,
        Charges::Count {
            current: 6,
            max: 11
        }
    );
    assert!(!bow.hidden);
    let satchel = &items.worn[1];
    assert_eq!(
        satchel.charges,
        Charges::Count {
            current: 0,
            max: 25
        },
        "a bolded zero reads as zero"
    );
    let tattoo = &items.worn[4];
    assert_eq!(tattoo.name, "a shackled and distraught elven wizard tattoo");
    assert_eq!(tattoo.noun.as_deref(), Some("tattoo"));
    assert!(tattoo.hidden);
    assert_eq!(
        tattoo.charges,
        Charges::Until {
            said: "12/20/2026 19:10:16 CST".to_owned(),
            at: Some(1_797_815_416),
        }
    );
    assert_eq!(items.worn[5].charges, Charges::Permanent);
    assert_eq!(items.worn[5].name, "a pallid jade green dragonfly tattoo");
    let puppies = &items.worn[6];
    assert_eq!(
        puppies.name,
        "several ebon-inked puppies playing tug-of-war with a floriated vine"
    );
    assert_eq!(puppies.noun.as_deref(), Some("puppies"));
    assert_eq!(
        items.worn[12].name,
        "a spiderweb-patterned nightshade anklet caught with bloodwood spiders"
    );
    assert_eq!(items.active, None, "the list says nothing of on or off");
}

#[test]
fn the_list_is_kept_in_the_snapshot_and_taught_as_the_enhancives_group() {
    let mut state = GameState::default();
    fed(&mut state, LISTING);
    let taught = state.character.take_taught();
    assert!(taught.contains(&Group::Enhancives));
    let snapshot = CharacterSnapshot::of(
        "Nisugi",
        "GS3",
        &state.character,
        std::collections::BTreeMap::new(),
    );
    assert_eq!(snapshot.enhancive_items.worn.len(), 13);
    let mut fresh = GameState::default();
    assert!(snapshot.restore_into(&mut fresh.character));
    assert_eq!(
        fresh.character.enhancive_items,
        state.character.enhancive_items
    );
    assert_eq!(
        Group::Enhancives.sync_commands(),
        ["inventory enhancive totals", "inventory enhancive list"]
    );
}

#[test]
fn a_potion_poured_is_kept_with_the_item_the_confirm_line_named() {
    let mut state = GameState::default();
    fed(
        &mut state,
        "[Please repeat your command within 30 seconds to confirm that you wish to temporarily charge a veniom-bound witchwood badge.]\r\n<prompt time=\"1\">&gt;</prompt>\r\n",
    );
    assert_eq!(
        state.character.enhancive_items.charging.as_deref(),
        Some("a veniom-bound witchwood badge")
    );
    fed(
        &mut state,
        "You pour a dose of the thick liquid inside your potion onto your badge.\r\n[Your badge has 14,400 seconds out of a possible 14,400 seconds of in-game time.]\r\nThere are about 415 doses left.\r\n<prompt time=\"2\">&gt;</prompt>\r\n",
    );
    let poured = state
        .character
        .enhancive_items
        .last_poured
        .clone()
        .unwrap_or_else(|| panic!("a pour"));
    assert_eq!(
        poured.name.as_deref(),
        Some("a veniom-bound witchwood badge")
    );
    assert_eq!(poured.noun, "badge");
    assert_eq!(
        poured.charged,
        Charged::Seconds {
            seconds: 14_400,
            max: 14_400
        }
    );
    assert_eq!(
        state.character.enhancive_items.charging, None,
        "taken by the pour"
    );
    fed(
        &mut state,
        "[Your puppies will be charged until 12/25/2026 15:37:19 CST.]\r\n<prompt time=\"3\">&gt;</prompt>\r\n",
    );
    let poured = state
        .character
        .enhancive_items
        .last_poured
        .clone()
        .unwrap_or_else(|| panic!("a pour"));
    assert_eq!(poured.name, None, "no confirm line seen this time");
    assert_eq!(poured.noun, "puppies");
    assert!(matches!(poured.charged, Charged::Until { at: Some(_), .. }));
}

#[test]
fn the_benefit_lines_set_active() {
    let mut state = GameState::default();
    fed(
        &mut state,
        "You are not currently accepting the benefit of any enhancive items in your inventory.\r\n<prompt time=\"1\">&gt;</prompt>\r\n",
    );
    assert_eq!(state.character.enhancive_items.active, Some(false));
    fed(
        &mut state,
        "You are now accepting the benefits of your enhancive inventory items.\r\n<prompt time=\"2\">&gt;</prompt>\r\n",
    );
    assert_eq!(state.character.enhancive_items.active, Some(true));
}
