//! A Survivalist's Kit, read from what the game says of it.
//!
//! The wire here is copied from real game logs.

use hydra_model::GameState;
use hydra_protocol::Parser;

fn state_after(lines: &[&str]) -> GameState {
    let mut parser = Parser::new();
    let mut state = GameState::default();
    for line in lines {
        for frame in parser.parse_line(line) {
            state.apply(&frame);
        }
    }
    for frame in parser.parse_line("<prompt time=\"1\">&gt;</prompt>") {
        state.apply(&frame);
    }
    state
}

/// `look in` a kit: both forms on one line, solid doses then tinctures.
const LISTING: &str = r#"The <a exist="241814292" noun="kit">kit</a> contains DOSEs of the following solid herbs: <a exist="241814326" noun="acantha">acantha</a> (30), <a exist="241814320" noun="ambrominas">ambrominas</a> (45), <a exist="241814297" noun="wolifrew">wolifrew</a> (49), <a exist="241814324" noun="basal">basal</a> (46), <a exist="241814293" noun="ephlox">ephlox</a> (47), <a exist="241814301" noun="aloeas">aloeas</a> (49), <a exist="241814323" noun="pothinir">pothinir</a> (49), <a exist="241814299" noun="cactacae">cactacae</a> (50), <a exist="241814295" noun="torban">torban</a> (50), <a exist="241814300" noun="haphip">haphip</a> (48), <a exist="241814294" noun="calamia">calamia</a> (48), <a exist="241814296" noun="woth">woth</a> (48), <a exist="241814298" noun="sovyn">sovyn</a> (50).  The <a exist="241814292" noun="kit">kit</a> contains TINCTUREs of the following liquid herbs: <a exist="241814306" noun="rose-marrow">rose-marrow</a> (48), <a exist="241814304" noun="bolmara">bolmara</a> (49), <a exist="241814303" noun="talneo">talneo</a> (49), <a exist="241814305" noun="brostheras">brostheras</a> (48), <a exist="241814325" noun="wingstem">wingstem</a> (49), <a exist="241814302" noun="bur-clover">bur-clover</a> (50)."#;

/// Both forms on one line are read apart: the kit is not one of its own
/// herbs, every dose is solid, every tincture liquid.
#[test]
fn a_listing_of_both_forms_on_one_line_is_read_apart() {
    let state = state_after(&[LISTING]);
    let herbs = state.kits.listing("241814292").expect("listed");
    let solid: Vec<_> = herbs.iter().filter(|h| !h.liquid).collect();
    let liquid: Vec<_> = herbs.iter().filter(|h| h.liquid).collect();
    assert_eq!(solid.len(), 13, "{herbs:#?}");
    assert_eq!(liquid.len(), 6, "{herbs:#?}");
    assert!(herbs.iter().all(|h| h.item.noun != "kit"), "{herbs:#?}");
    assert_eq!(
        (solid[0].item.noun.as_str(), solid[0].count),
        ("acantha", 30)
    );
    assert_eq!(
        (solid[12].item.noun.as_str(), solid[12].count),
        ("sovyn", 50)
    );
    assert_eq!(
        (liquid[5].item.noun.as_str(), liquid[5].count),
        ("bur-clover", 50)
    );
}

/// What `analyze` says of a kit.
#[test]
fn an_analysis_says_it_is_a_kit() {
    let state = state_after(&[
        r#"You analyze the <a exist="542725937" noun="kit">leather herb kit</a> and sense that the creator has provided the following information:"#,
        r#"The <a exist="542725937" noun="kit">leather herb kit</a> is a Survivalist's Kit, which is a specialized container for storing healing herbs.  All herbs stack up to 50 by default and maintain the weight of a single dose."#,
    ]);
    let analysis = state.kits.analysis("542725937").expect("analyzed");
    assert!(analysis.is_kit);
}

/// Every item id changes at a login: a kit known by its old id is
/// forgotten on reconnect, not kept under an id that names nothing.
#[test]
fn kits_are_forgotten_on_reconnect() {
    let mut state = state_after(&[LISTING]);
    assert!(state.kits.listing("241814292").is_some());
    state.invalidate_for_reconnect();
    assert_eq!(state.kits.listing("241814292"), None);
}
