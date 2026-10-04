//! Creatures that hide, and the room they hid in.

use hydra_model::GameState;
use hydra_model::state::overwatch::{Sighting, classify};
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

fn line(wire: &str) -> hydra_model::ChunkLine {
    let mut parser = Parser::new();
    let mut runs = Vec::new();
    for frame in parser.parse_line(wire) {
        if let hydra_protocol::frame::Frame::Text(text) = frame {
            runs.push(text.as_run());
        }
    }
    hydra_model::ChunkLine {
        runs: hydra_protocol::runs::Runs { runs },
    }
}

/// A bolded creature, as the game sends one. The creature patterns require
/// exactly this shape: `<pushBold/>`, a positive `exist` id, and `<popBold/>`.
fn creature(id: &str, noun: &str, name: &str, tail: &str) -> String {
    format!("<pushBold/>a <a exist=\"{id}\" noun=\"{noun}\">{name}</a><popBold/>{tail}")
}

mod hiding {
    use super::{Sighting, classify, creature, line, state_after};

    #[test]
    fn a_creature_slipping_into_hiding_is_noticed() {
        assert_eq!(
            classify(&line(&creature(
                "123456",
                "kobold",
                "grimy kobold",
                " slips into hiding."
            ))),
            Some(Sighting::Hid)
        );
    }

    #[test]
    fn a_hiding_line_that_names_nobody_still_counts() {
        // Several of the game's hiding lines name no creature at all,
        // which is why `Sighting::Hid` carries nobody: what matters is that
        // SOMETHING is in this room, not which thing.
        for wire in [
            "Something stirs in the shadows.",
            "A faint silvery light flickers from the shadows.",
            "The figure quickly disappears from view.",
        ] {
            assert_eq!(classify(&line(wire)), Some(Sighting::Hid), "{wire}");
        }
    }

    #[test]
    fn the_room_is_remembered() {
        let state = state_after(&[
            "<nav rm='7503251'/>",
            &creature("123456", "kobold", "grimy kobold", " slips into hiding."),
        ]);
        assert_eq!(state.overwatch.room(), Some("7503251"));
        assert!(state.overwatch.hiders_in(Some("7503251")));
    }

    #[test]
    fn another_room_has_no_hiders() {
        // The tracker holds ONE room, so walking away
        // answers false -- and walking back answers false too, until
        // something hides again. That is the honest
        // answer: nobody said the creature was still there.
        let state = state_after(&[
            "<nav rm='7503251'/>",
            &creature("123456", "kobold", "grimy kobold", " slips into hiding."),
            "<nav rm='7086'/>",
        ]);
        assert_eq!(state.overwatch.room(), Some("7503251"), "still recorded");
        assert!(!state.overwatch.hiders_in(Some("7086")), "but not here");
    }

    #[test]
    fn nothing_seen_means_no_hiders_anywhere() {
        let state = state_after(&["<nav rm='7503251'/>"]);
        assert!(!state.overwatch.hiders_in(Some("7503251")));
        assert!(!state.overwatch.hiders_in(None), "nor in an unknown room");
    }
}

mod revealing {
    use super::{Sighting, classify, creature, line, state_after};

    #[test]
    fn a_revealed_creature_carries_its_id_and_noun() {
        let found = classify(&line(&creature(
            "123456",
            "kobold",
            "grimy kobold",
            " comes out of hiding.",
        )));
        assert_eq!(
            found,
            Some(Sighting::Revealed {
                id: "123456".to_owned(),
                noun: "kobold".to_owned(),
                name: "grimy kobold".to_owned(),
                struck: false,
            })
        );
    }

    #[test]
    fn a_strike_from_hiding_is_marked_as_one() {
        // A creature that strikes from hiding may re-hide immediately,
        // so the flag is what a behavior reacts to.
        //
        // NOT tested here: that strikes are checked BEFORE reveals. VERIFIED
        // that no STRUCK phrase contains any REVEALED phrase, so no line can
        // reach both and the order is unreachable. A mutation swapping them
        // passes, and writing a test to kill it would mean inventing input
        // the game does not send.
        let found = classify(&line(&creature(
            "123456",
            "kobold",
            "grimy kobold",
            " leaps from hiding to attack!",
        )));
        assert!(
            matches!(found, Some(Sighting::Revealed { struck: true, .. })),
            "{found:?}"
        );
    }

    #[test]
    fn a_revealed_creature_goes_back_on_the_roster() {
        // **What the tracker is FOR.** A revealed creature must be known
        // again and first among the targets; `Creatures::register` does
        // both, and it is what makes the creature targetable again.
        let state = state_after(&[
            "<nav rm='7503251'/>",
            &creature("123456", "kobold", "grimy kobold", " comes out of hiding."),
        ]);
        assert_eq!(
            state.creatures().get(123_456).map(|c| c.noun.as_deref()),
            Some(Some("kobold")),
            "registered by its noun"
        );
        assert!(
            state.creatures().in_room().any(|c| c.id == 123_456),
            "and present in the room"
        );
    }

    /// A creature that came out of hiding in the room the character then
    /// left is on that room's roster, not the next one's: the reveal is read
    /// in wire order with the `<nav>`.
    #[test]
    fn a_reveal_before_a_move_belongs_to_the_room_left() {
        let state = super::state_after(&[
            "<nav rm='7503251'/>",
            &creature("123456", "kobold", "grimy kobold", " comes out of hiding."),
            "<nav rm='7086'/>",
        ]);
        assert!(
            !state.creatures().in_room().any(|c| c.id == 123_456),
            "not in the room moved to"
        );
    }

    #[test]
    fn every_reveal_family_is_read() {
        // The markup is read once, so each reveal message is just its
        // phrase and the many reveal families collapse -- but each still
        // has to be READ, and a family dropped in the collapse is a
        // creature that stays invisible.
        for tail in [
            " is revealed from hiding.",
            " is forced from hiding!",
            " comes out of hiding.",
            ", who was hidden!",
            " explodes from the shadows!",
        ] {
            let found = classify(&line(&creature("1", "kobold", "a kobold", tail)));
            assert!(
                matches!(found, Some(Sighting::Revealed { .. })),
                "{tail}: {found:?}"
            );
        }
    }
}

mod the_creature_test {
    use super::{Sighting, classify, creature, line, state_after};

    #[test]
    fn a_player_coming_out_of_hiding_is_not_a_creature() {
        // **VERIFIED AGAINST REAL LOGS**, and this is a deliberate narrowing.
        //
        // The creature patterns require `<pushBold/>` AND a positive `exist`
        // id. In real logs, every "comes out of hiding" and "leaps from
        // hiding" line from a non-creature is a PLAYER -- negative id, no
        // bold -- and not one matches.
        //
        // That is correct. Overwatch re-targets hidden CREATURES for a
        // hunting behavior; a player stepping out of hiding is not a hunt
        // target, and is already tracked by `room players`' own status.
        for wire in [
            r#"<a exist="-10319971" noun="Riend">Riend</a> comes out of hiding."#,
            r#"<a exist="-11182674" noun="Clairebie">Clairebie</a> leaps from hiding to attack!"#,
        ] {
            assert_eq!(classify(&line(wire)), None, "{wire}");
        }
    }

    #[test]
    fn a_player_reveal_does_not_register_a_creature() {
        let state = state_after(&[
            "<nav rm='7503251'/>",
            r#"<a exist="-10319971" noun="Riend">Riend</a> comes out of hiding."#,
        ]);
        assert!(
            state.creatures().is_empty(),
            "{:?}",
            state.creatures().all().collect::<Vec<_>>()
        );
    }

    #[test]
    fn an_unbolded_creature_line_is_not_read() {
        // Bold is the test, not the id's sign. A line with a positive id and
        // no bold is not what the game sends for a creature, and reading it
        // would be inventing a shape.
        let wire = r#"<a exist="123456" noun="kobold">grimy kobold</a> comes out of hiding."#;
        assert_eq!(classify(&line(wire)), None);
    }

    #[test]
    fn a_bolded_creature_is_read() {
        // The guard for the test above: it must fail for the RIGHT reason.
        assert!(matches!(
            classify(&line(&creature(
                "1",
                "kobold",
                "a kobold",
                " comes out of hiding."
            ))),
            Some(Sighting::Revealed { .. })
        ));
    }
}

#[test]
fn an_ordinary_line_is_not_a_sighting() {
    assert_eq!(classify(&line("You see a large rock.")), None);
    assert_eq!(
        classify(&line("The kobold attacks you.")),
        None,
        "no hiding prose"
    );
}

#[test]
fn the_hiding_room_is_forgotten_on_a_reconnect() {
    // **Cleared, with the spell cooldowns and unlike the messages.** It is a
    // claim about NOW -- "something is hiding in room 7503251" -- and a
    // creature does not wait there while we are logged off.
    //
    // The tracker can be reset whenever it may be stale, and a reconnect
    // is exactly that.
    let mut state = state_after(&[
        "<nav rm='7503251'/>",
        &creature("123456", "kobold", "grimy kobold", " slips into hiding."),
    ]);
    assert!(state.overwatch.room().is_some(), "guard: known first");
    state.invalidate_for_reconnect();
    assert_eq!(state.overwatch.room(), None);
}

mod vanishing {
    use super::state_after;

    /// A `room objs` body listing bolded creatures.
    ///
    /// **Copied from real wire**: the `<crtrStatus>` is
    /// self-closing, carries `exist=`, and sits INSIDE the component just
    /// before the link it vouches for. An invented
    /// `<crtrStatus id=...>hostile</crtrStatus>` after the component would
    /// leave the creature unregistered -- which the `guard:` assertions catch.
    ///
    /// ```text
    /// room objs'>  You also see<crtrStatus exist="203584689" flying="1"/><b>
    ///   <pushBold/>a <a exist="203584689" noun="snow-owl">pure white snow-owl</a><popBold/></b>
    /// ```
    fn room_with(creatures: &[(&str, &str, &str)]) -> String {
        let mut listed = String::new();
        for (id, noun, name) in creatures {
            use std::fmt::Write as _;
            let _ = write!(
                listed,
                "<crtrStatus exist=\"{id}\" hostile=\"1\"/><b>                  <pushBold/>a <a exist=\"{id}\" noun=\"{noun}\">{name}</a><popBold/></b>"
            );
        }
        format!("<component id='room objs'>  You also see{listed}</component>")
    }

    #[test]
    fn gone_does_not_mean_hidden() {
        // **Gone just means not in the room; it does not mean hid.** The
        // game sends arrival and leaving messages, and those belong to the
        // creature.
        //
        // Inferring a hide takes THREE conditions: gone, not dead, and
        // **not seen to leave**. This tracker does not infer from the
        // roster at all (`vanished_unaccounted.rs` covers the inference).
        //
        // So the tracker RECORDS NOTHING here: a creature that walked
        // out satisfies "not dead" exactly as one that hid does, and claiming
        // it is hiding would have a behavior search an empty room.
        let mut state = state_after(&[
            "<nav rm='7503251'/>",
            &room_with(&[("123456", "kobold", "grimy kobold")]),
        ]);
        assert!(
            state.creatures().in_room().any(|c| c.id == 123_456),
            "guard: in the room first"
        );

        let mut parser = hydra_protocol::Parser::new();
        for frame in parser.parse_line(&room_with(&[])) {
            state.apply(&frame);
        }
        assert!(
            !state.overwatch.hiders_in(Some("7503251")),
            "gone is not hidden -- it may simply have walked away"
        );
    }

    #[test]
    fn the_hiding_prose_still_records_a_hider() {
        // What DOES record one: the game saying so. That signal is
        // unambiguous, which is why it is the only one acted on today.
        let state = state_after(&[
            "<nav rm='7503251'/>",
            &super::creature("123456", "kobold", "grimy kobold", " slips into hiding."),
        ]);
        assert!(state.overwatch.hiders_in(Some("7503251")));
    }

    #[test]
    fn a_creature_that_stays_is_not_hiding() {
        let mut state = state_after(&[
            "<nav rm='7503251'/>",
            &room_with(&[("123456", "kobold", "grimy kobold")]),
        ]);
        let mut parser = hydra_protocol::Parser::new();
        for frame in parser.parse_line(&room_with(&[("123456", "kobold", "grimy kobold")])) {
            state.apply(&frame);
        }
        assert!(!state.overwatch.hiders_in(Some("7503251")));
    }
}

mod hiding_edge_cases {
    use super::{Sighting, classify, creature, line, state_after};

    #[test]
    fn a_reveal_forgets_the_hiding_room() {
        // A reveal clears the hiding room before anything else. Registering
        // the creature alone would leave the room reporting a hider after
        // the thing hiding in it had come out.
        let state = state_after(&[
            "<nav rm='7503251'/>",
            &creature("123456", "kobold", "grimy kobold", " slips into hiding."),
            &creature("123456", "kobold", "grimy kobold", " comes out of hiding."),
        ]);
        assert!(!state.overwatch.hiders_in(Some("7503251")));
        assert_eq!(state.overwatch.room(), None);
    }

    #[test]
    fn a_hide_after_a_reveal_in_the_same_chunk_still_counts() {
        // Wire order, not prompt order: one creature comes out, another goes
        // in. Clearing at the prompt would erase the second.
        let state = state_after(&[
            "<nav rm='7503251'/>",
            &creature("1", "kobold", "grimy kobold", " comes out of hiding."),
            &creature("2", "rat", "giant rat", " slips into hiding."),
        ]);
        assert!(state.overwatch.hiders_in(Some("7503251")));
    }

    #[test]
    fn a_player_saying_the_words_is_not_a_hider() {
        // The bare-prose hiding lines are unanchored, so a quoted line could
        // trip them. The speech preset says who is talking.
        for wire in [
            r#"<preset id='speech'><a exist="-5" noun="Bob">Bob</a> says</preset>, "Something stirs in the shadows.""#,
            r#"<preset id='whisper'><a exist="-5" noun="Bob">Bob</a> whispers,</preset> "The figure quickly disappears from view.""#,
        ] {
            assert_eq!(classify(&line(wire)), None, "{wire}");
        }
    }

    #[test]
    fn a_creature_phrase_needs_the_creature_before_it() {
        // These are anchored to `<pushBold/>\w+ <a exist="\d+" ...>`.
        // Without the bolded creature link straight
        // before it the phrase is somebody's prose.
        for wire in [
            "A cat slips into hiding.",
            r#"<a exist="-5" noun="Bob">Bob</a> slips into hiding."#,
            r#"<pushBold/>a <a exist="1" noun="kobold">kobold</a><popBold/> growls, and a rat slips into hiding."#,
        ] {
            assert_eq!(classify(&line(wire)), None, "{wire}");
        }
        assert_eq!(
            classify(&line(&creature(
                "1",
                "kobold",
                "kobold",
                " darts into the shadows."
            ))),
            Some(Sighting::Hid),
            "guard: the anchored form still reads"
        );
    }

    #[test]
    fn something_flying_out_of_the_shadows_at_someone_is_a_hider() {
        // Toward a player's (unbolded, negative) link, toward a bolded
        // creature after its article, and toward you.
        for wire in [
            "A small dart flies out of the shadows toward you!",
            r#"A small dart flies out of the shadows toward <a exist="-5" noun="Bob">Bob</a>!"#,
            r#"A small dart flies out of the shadows toward <pushBold/>a <a exist="7" noun="rat">rat</a><popBold/>!"#,
        ] {
            assert_eq!(classify(&line(wire)), Some(Sighting::Hid), "{wire}");
        }
    }
}
