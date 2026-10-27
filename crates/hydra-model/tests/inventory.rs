//! Hands and containers: real captures through the parser into the model,
//! then the rules.
//!
//! Fixtures from `hydra-protocol/tests/fixtures` (provenance in its
//! `FIXTURES.md`): `login_burst_full.xml` and `vitals_secondary.xml` for the
//! hands, `inventory_container.xml` for a cloak and its contents.

use hydra_model::{GameState, Hand};
use hydra_protocol::Parser;

fn fold(wire: &str) -> GameState {
    let mut parser = Parser::new();
    let mut state = GameState::default();
    for line in wire.lines() {
        for frame in parser.parse_line(line) {
            state.apply(&frame);
        }
    }
    state
}

#[expect(
    clippy::expect_used,
    reason = "a file that cannot be read must fail the test, not parse as nothing"
)]
fn fixture(name: &str) -> GameState {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../hydra-protocol/tests/fixtures")
        .join(name);
    fold(&std::fs::read_to_string(path).expect("the file is read"))
}

mod golden {
    use super::*;

    #[test]
    fn a_held_thing_keeps_its_id_and_noun() {
        let state = fixture("login_burst_full.xml");
        assert_eq!(
            state.left_hand,
            Hand::Holding {
                id: Some("364757584".to_owned()),
                noun: Some("gift".to_owned()),
                name: "plain gift".to_owned(),
            }
        );
        assert_eq!(state.right_hand, Hand::Empty);
    }

    #[test]
    fn both_hands_empty() {
        let state = fixture("vitals_secondary.xml");
        assert_eq!(
            (state.left_hand, state.right_hand),
            (Hand::Empty, Hand::Empty)
        );
    }

    #[test]
    fn the_cloak_holds_its_contents_and_not_itself() {
        let state = fixture("inventory_container.xml");
        let stow = state.inventory.container("stow");
        let stow = stow.cloned().unwrap_or_default();
        assert_eq!(stow.title.as_deref(), Some("My Cloak"));
        assert_eq!(stow.target.as_deref(), Some("2376048"));
        assert_eq!(stow.items.len(), 8, "nine lines, one the header");
        assert!(stow.items.iter().all(|item| item.id != "2376048"));
        assert_eq!(stow.items[0].text, "material swatch");
        assert_eq!(stow.items[0].before.as_deref(), Some("a"));
    }
}

#[test]
fn hands_are_unknown_until_told() {
    assert_eq!(GameState::default().left_hand, Hand::Unknown);
}

#[test]
fn a_hand_reads_its_name_id_and_noun() {
    let state = fold("<right exist=\"7\" noun=\"sword\">broadsword</right>");
    assert_eq!(state.right_hand.name(), Some("broadsword"));
    assert_eq!(state.right_hand.id(), Some("7"));
    assert_eq!(state.right_hand.noun(), Some("sword"));
}

const STOW: &str = "<container id='stow' title=\"My Cloak\" target='#100'/>\n\
<inv id='stow'>In the <a exist=\"100\" noun=\"cloak\">cloak</a>:</inv>\n\
<inv id='stow'> a <a exist=\"1\" noun=\"anklet\">nightshade anklet</a> caught with bloodwood spiders</inv>";

#[test]
fn the_prose_either_side_is_kept() {
    let state = fold(STOW);
    let items = &state
        .inventory
        .container("stow")
        .map(|c| c.items.clone())
        .unwrap_or_default();
    assert_eq!(items.len(), 1);
    assert_eq!(
        items[0].after.as_deref(),
        Some("caught with bloodwood spiders")
    );
}

#[test]
fn a_clear_empties_and_keeps_the_title() {
    let state = fold(&format!("{STOW}\n<clearContainer id=\"stow\"/>"));
    let stow = state
        .inventory
        .container("stow")
        .cloned()
        .unwrap_or_default();
    assert!(stow.items.is_empty());
    assert_eq!(stow.title.as_deref(), Some("My Cloak"));
}

#[test]
fn a_delete_removes_it() {
    let state = fold(&format!("{STOW}\n<deleteContainer id=\"stow\"/>"));
    assert!(state.inventory.container("stow").is_none());
}

#[test]
fn nothing_is_no_item() {
    let state = fold("<inv id='5'> nothing</inv>");
    assert!(
        state
            .inventory
            .container("5")
            .is_some_and(|c| c.items.is_empty())
    );
}

/// Each change the game sends a container marks it changed then: a look in
/// one marks it after the others it has not touched.
#[test]
fn a_container_is_marked_when_the_game_last_sent_it() {
    let other = "<container id='9' title=\"Pouch\" target='#9'/>";
    let state = fold(&format!("{STOW}\n{other}"));
    let (stow, pouch) = (
        state.inventory.container("stow").map(|c| c.changed),
        state.inventory.container("9").map(|c| c.changed),
    );
    assert!(stow < pouch, "{stow:?} {pouch:?}");
    assert_eq!(pouch, Some(state.inventory.changes()));

    let looked = fold(&format!(
        "{STOW}\n{other}\n<clearContainer id=\"stow\"/>\n\
         <inv id='stow'> a <a exist=\"2\" noun=\"ring\">ring</a></inv>"
    ));
    let (stow, pouch) = (
        looked.inventory.container("stow").map(|c| c.changed),
        looked.inventory.container("9").map(|c| c.changed),
    );
    assert!(stow > pouch, "{stow:?} {pouch:?}");
}
