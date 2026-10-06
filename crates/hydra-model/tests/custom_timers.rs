//! The player's own timers: a script's `<vellumTimer>`, Hydra's `.timer`
//! and a highlight's, each a name and the second it ends, by the game's
//! clock, as a roundtime's is.

use hydra_model::GameState;
use hydra_protocol::{Frame, Parser};

fn read(markup: &str) -> GameState {
    let mut state = GameState::default();
    for frame in Parser::new().push_bytes(markup.as_bytes()) {
        state.apply(&frame);
    }
    state
}

/// The tag a script sends, as the parser reads it; one with no name, or
/// no number for its end, is a tag that cannot be read.
#[test]
fn a_scripts_timer_tag_is_read() {
    let frames = Parser::new().push_bytes(
        b"<vellumTimer id='dark-cataclyst' value='1764904999'/><vellumTimer id='' value='5'/><vellumTimer id='x' value='soon'/>\n",
    );
    assert!(frames.contains(&Frame::Timer {
        id: "dark-cataclyst".to_owned(),
        value: 1_764_904_999,
        category: None,
    }));
    let unread = frames
        .iter()
        .filter(|frame| matches!(frame, Frame::MalformedTag { .. }))
        .count();
    assert_eq!(unread, 2, "{frames:#?}");
}

/// A timer is kept by its name until it is set again or cleared with 0.
#[test]
fn a_timer_is_kept_until_cleared() {
    let state =
        read("<vellumTimer id='cata' value='1000'/><vellumTimer id='sigil' value='1100'/>\n");
    assert_eq!(state.custom_timers.get("cata"), Some(1000));
    assert_eq!(
        state.custom_timers.iter().collect::<Vec<_>>(),
        [("cata", 1000), ("sigil", 1100)]
    );
    let state = read(
        "<vellumTimer id='cata' value='1000'/><vellumTimer id='cata' value='1200'/><vellumTimer id='sigil' value='1100'/><vellumTimer id='sigil' value='0'/>\n",
    );
    assert_eq!(state.custom_timers.get("cata"), Some(1200), "set again");
    assert_eq!(state.custom_timers.get("sigil"), None, "cleared");
}

/// A timer shows in the list it names -- one of the game's effect lists,
/// in the player's words or the game's -- or the player's own; it keeps the
/// second it was set, for a bar to fill from.
#[test]
fn a_timer_shows_in_the_list_it_names() {
    use hydra_model::state::custom_timers::List;
    for (words, list) in [
        ("buff", List::Buffs),
        ("Debuffs", List::Debuffs),
        ("active spell", List::ActiveSpells),
        ("Active Spells", List::ActiveSpells),
        ("cooldown", List::Cooldowns),
        ("custom", List::Custom),
    ] {
        assert_eq!(List::named(words), Some(list), "{words}");
    }
    assert_eq!(List::named("sometimes"), None);
    let state = read(
        "<prompt time=\"1000\">&gt;</prompt>\n<vellumTimer id='cata' value='1300' category='buff'/><vellumTimer id='mine' value='1100'/><vellumTimer id='odd' value='1100' category='sometimes'/>\n",
    );
    let timer = |name| state.custom_timers.timer(name).copied().expect(name);
    assert_eq!(timer("cata").list, List::Buffs);
    assert_eq!(timer("cata").set_at, Some(1000));
    assert_eq!(timer("mine").list, List::Custom);
    assert_eq!(timer("odd").list, List::Custom, "a list it does not know");
}
