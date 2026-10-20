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

/// A timer effect the game never lists in a dialog goes up on its message
/// alone, among the buffs with the table's duration, and comes down on
/// its down message: Briar Betrayer, as the log showed it.
#[test]
fn a_timer_effect_goes_up_and_down_by_its_messages() {
    let up = "As you begin to raise your ruic longbow, the briars imbedded in your flesh release \
              their stored blood in a massive pulse of power that you can feel in the core of \
              your very being.  The vines lose all crimson hues, and strength courses through \
              your blood.";
    // A line is read as its chunk closes, at the next prompt.
    let prompt = "<prompt time=\"1000\">&gt;</prompt>\n";
    let state = read(&format!("{prompt}{up}\n{prompt}"));
    let briar = state.effects.get("9105").expect("Briar Betrayer up");
    assert_eq!(
        (briar.category.as_str(), briar.text.as_str(), briar.ends_at),
        ("Buffs", "Briar Betrayer", Some(1120)),
        "two minutes from the prompt"
    );
    assert_eq!(state.effects.active("9105", 1100), Some(true));
    let state = read(&format!(
        "{prompt}{up}\n{prompt}You no longer look stronger.\n{prompt}"
    ));
    assert!(state.effects.get("9105").is_none(), "down on its message");
    let plain = read(&format!("{prompt}You feel more refreshed.\n{prompt}"));
    assert!(plain.effects.is_empty(), "an ordinary line puts nothing up");
}

/// A dialog that lists an effect of the same name outranks the message:
/// the message's entry comes down when the dialog lists it, under the
/// game's own id, and the up message puts nothing up while it is listed.
#[test]
fn a_dialog_listing_the_effect_outranks_its_message() {
    let up = "As you begin to raise your ruic longbow, the briars imbedded in your flesh release \
              their stored blood in a massive pulse of power that you can feel in the core of \
              your very being.  The vines lose all crimson hues, and strength courses through \
              your blood.";
    let prompt = "<prompt time=\"1000\">&gt;</prompt>\n";
    let listed = "<dialogData id='Buffs' clear='t'></dialogData><dialogData id='Buffs'>\
                  <progressBar id='31105' value='100' text=\"Briar Betrayer\" time='00:01:30'/>\
                  </dialogData>\n";
    // Up by its message, then the dialog lists it: one entry, the dialog's.
    let state = read(&format!("{prompt}{up}\n{prompt}{listed}{prompt}"));
    assert!(
        state.effects.get("9105").is_none(),
        "the message's entry is gone"
    );
    let game = state.effects.get("31105").expect("the dialog's");
    assert_eq!(game.ends_at, Some(1090), "the game's own time");
    // Listed first, then the message: still one entry.
    let state = read(&format!("{prompt}{listed}{prompt}{up}\n{prompt}"));
    assert!(
        state.effects.get("9105").is_none(),
        "nothing put up over the dialog's"
    );
    assert!(state.effects.get("31105").is_some());
    // A dialog refilled without it takes the dialog's down; the message can
    // put it up again after.
    let empty =
        "<dialogData id='Buffs' clear='t'></dialogData><dialogData id='Buffs'></dialogData>\n";
    let state = read(&format!(
        "{prompt}{listed}{prompt}{empty}{prompt}{up}\n{prompt}"
    ));
    assert!(state.effects.get("31105").is_none());
    assert!(
        state.effects.get("9105").is_some(),
        "up by its message again"
    );
}
