use super::*;

/// The recorded barrage, its main lines in order with others' left out:
/// the rounds' roundtimes and the hiding between end nothing; its last
/// arrow ends it.
const BARRAGE: &[&str] = &[
    "Drawing several arrows from your bandolier, you grip them loosely between your fingers in \
     preparation for a rapid barrage.",
    "Nocking another arrow to your bowstring, you swiftly draw back and loose again!",
    "The arrow sticks in a tawny armor-clad pegasus's abdomen!",
    "Roundtime: 2 sec.",
    "A tenebrous shroud stitches itself into existence around you as you gracefully retreat into \
     the shadows!",
    "Nocking another arrow to your bowstring, you swiftly draw back and loose again!",
    "Roundtime: 1 sec.",
    "Nocking another arrow to your bowstring, you swiftly draw back and loose again!",
    "Upon firing your last arrow, you release a measured breath and lower your glowbark long bow.",
    "Your satisfying display of dexterity bolsters you and inspires those around you!",
];

#[test]
fn every_assault_is_read_with_every_line() {
    let names: Vec<&str> = every().iter().map(|a| a.mnemonic.as_str()).collect();
    assert_eq!(
        names,
        ["barrage", "flurry", "fury", "gthrusts", "pummel", "thrash"]
    );
    // Its own end, twelve shared ends, twelve refusals, moved and
    // recovered.
    assert_eq!(
        find("barrage").expect("barrage").lines.len(),
        1 + 12 + 12 + 2
    );
    assert_eq!(find("gthrusts").expect("gthrusts").lines.len(), 12 + 12 + 2);
}

#[test]
fn the_recorded_barrage_ends_at_its_last_arrow() {
    let barrage = find("BARRAGE #123").expect("barrage");
    let first = BARRAGE
        .iter()
        .position(|line| barrage.answer(line).is_some())
        .expect("an end");
    assert_eq!(barrage.answer(BARRAGE[first]), Some(Answer::Ended));
    assert!(BARRAGE[first].starts_with("Upon firing your last arrow"));
    assert_eq!(barrage.answer(BARRAGE[9]), Some(Answer::Ended), "its own");
}

#[test]
fn each_answer_is_read() {
    let thrash = find("thrash").expect("thrash");
    let flurry = find("flurry").expect("flurry");
    let twirl = "The mesmerizing sway of body and blade glides to its inevitable end with one final \
                 twirl of your falchion.";
    assert_eq!(
        thrash.answer("You complete your assault."),
        Some(Answer::Ended)
    );
    assert_eq!(
        thrash.answer("Distracted, you hesitate, and your assault falters."),
        Some(Answer::Ended)
    );
    assert_eq!(
        thrash.answer("Thrash is still in cooldown."),
        Some(Answer::Refused)
    );
    assert_eq!(
        find("gthrusts")
            .expect("gthrusts")
            .answer("Guardant Thrusts is still in cooldown."),
        Some(Answer::Refused)
    );
    assert_eq!(thrash.answer("thrash what?"), Some(Answer::Refused));
    assert_eq!(
        thrash.answer("You are still stunned."),
        Some(Answer::Refused)
    );
    assert_eq!(thrash.answer("...wait 1 seconds."), Some(Answer::Wait(1)));
    assert_eq!(
        thrash.answer("You don't seem to be able to move to do that."),
        Some(Answer::Moved)
    );
    assert_eq!(
        thrash.answer("You don't seem to be able to move your legs to do that."),
        Some(Answer::Ended)
    );
    assert_eq!(
        thrash.answer("You regain control of your senses!"),
        Some(Answer::Recovered)
    );
    assert_eq!(flurry.answer(twirl), Some(Answer::Ended));
    assert_eq!(thrash.answer(twirl), None, "flurry's own");
    assert_eq!(thrash.answer("Roundtime: 2 sec."), None);
    assert_eq!(
        thrash.answer("Aelric says, \"It is quite dead already.\""),
        None,
        "speech"
    );
}

#[test]
fn nothing_known_stops_nothing() {
    let barrage = find("barrage").expect("barrage");
    assert_eq!(unusable(&hydra_model::GameState::default(), barrage), None);
}
