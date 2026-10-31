use hydra_model::state::effects::Effect;
use hydra_protocol::Frame;

use super::*;

/// A character with a clock at server second 1000: hurt to 40%, mana 30 of
/// 100, holding a sword, Celerity up for a minute, kneeling, its right arm
/// wounded and its neck scarred, in a town square, offensive.
fn state() -> GameState {
    let mut state = GameState::default();
    state.apply(&Frame::Prompt {
        time: "1000".to_owned(),
        text: ">".to_owned(),
    });
    let vital = |percent, current| hydra_model::state::vitals::Vital {
        percent,
        current: Some(current),
        max: Some(100),
    };
    state.vitals.insert("health".to_owned(), vital(40, 40));
    state.vitals.insert("mana".to_owned(), vital(30, 30));
    state.status.set("kneeling", true);
    state.right_hand = Hand::Holding {
        id: Some("1".to_owned()),
        noun: Some("broadsword".to_owned()),
        name: "steel broadsword".to_owned(),
    };
    state.left_hand = Hand::Empty;
    state.effects.clear_category("Buffs");
    state.effects.insert(
        "506".to_owned(),
        Effect {
            category: "Buffs".to_owned(),
            text: "Celerity".to_owned(),
            ends_at: Some(1060),
            percent: 50,
        },
    );
    state.character.injuries.insert(
        "rightArm".to_owned(),
        hydra_model::state::character::Injury { wound: 2, scar: 0 },
    );
    state.character.injuries.insert(
        "neck".to_owned(),
        hydra_model::state::character::Injury { wound: 0, scar: 1 },
    );
    state.room.title = Some("Wehnimer's Landing, Town Square".to_owned());
    state.character.stance = Some("offensive".to_owned());
    state
}

fn read(text: &str) -> Condition {
    #[derive(Deserialize)]
    struct Holder {
        when: Condition,
    }
    toml::from_str::<Holder>(text).expect("a condition").when
}

fn holds(condition: &Condition, state: &GameState, flags: &Flags) -> bool {
    condition.holds(&World {
        state,
        flags,
        statuses: &Flags::default(),
        unix: 0,
    })
}

/// A condition written as a Vellum file writes it reads, and holds as the
/// state says.
#[test]
fn a_tree_reads_and_holds() {
    let state = state();
    let flags = Flags::default();
    let when = read(
        r#"
when = { type = "all", conditions = [
    { type = "vital", vital = "health", cmp = "<", value = 50 },
    { type = "not", condition = { type = "rt_active" } },
    { type = "effect_active", category = "Buffs", name = "celerity" },
    { type = "indicator", id = "KNEELING" },
    { type = "any", conditions = [
        { type = "hand_empty", hand = "left" },
        { type = "spell_prepared" },
    ] },
] }
"#,
    );
    assert!(holds(&when, &state, &flags));
    let mut standing = state.clone();
    standing.status.set("kneeling", false);
    assert!(!holds(&when, &standing, &flags));
}

/// Each test against the character.
#[test]
fn each_test_reads_the_state() {
    let state = state();
    let mut flags = Flags::default();
    let cases = [
        (
            r#"when = { type = "vital", vital = "mana", cmp = ">=", value = 30, unit = "absolute" }"#,
            true,
        ),
        (
            r#"when = { type = "vital", vital = "spirit", cmp = ">=", value = 0 }"#,
            false,
        ),
        (
            r#"when = { type = "effect_time", category = "Buffs", name = "Cel", name_match = "contains", cmp = "<", seconds = 90 }"#,
            true,
        ),
        (
            r#"when = { type = "effect_inactive", category = "Buffs", name = "Spirit Shield" }"#,
            true,
        ),
        (
            r#"when = { type = "effect_inactive", category = "Debuffs", name = "Poison" }"#,
            false,
        ),
        (
            r#"when = { type = "injury", area = "rightArm", cmp = ">=", level = 2 }"#,
            true,
        ),
        (
            r#"when = { type = "injury", area = "neck", cmp = "<=", level = 3 }"#,
            false,
        ),
        (
            r#"when = { type = "injury", area = "neck", cmp = ">=", level = 4 }"#,
            true,
        ),
        (
            r#"when = { type = "indicator", id = "poisoned", active = false }"#,
            true,
        ),
        (
            r#"when = { type = "hand_holds", hand = "either", item_type = "weapon" }"#,
            true,
        ),
        (
            r#"when = { type = "hand_holds", name = "sword", name_match = "contains" }"#,
            true,
        ),
        (r#"when = { type = "hand_holds", hand = "left" }"#, false),
        (r#"when = { type = "room", name = "town square" }"#, true),
        (r#"when = { type = "stance", stance = "offensive" }"#, true),
        (r#"when = { type = "crtr_status", id = "stunned" }"#, false),
        (r#"when = { type = "flag", name = "ready" }"#, false),
    ];
    for (text, want) in cases {
        let Ok(holder) = toml::from_str::<toml::Table>(text) else {
            panic!("{text}");
        };
        let Ok(condition) = holder["when"].clone().try_into::<Condition>() else {
            assert!(!want, "{text} does not read");
            continue;
        };
        assert_eq!(holds(&condition, &state, &flags), want, "{text}");
    }
    flags.set("Ready", None);
    let ready = read(r#"when = { type = "flag", name = "ready" }"#);
    assert!(holds(&ready, &state, &flags));
    flags.set("ready", Some(900));
    assert!(!holds(&ready, &state, &flags), "it ran out");
    flags.clear("ready");
    assert_eq!(flags.names(Some(1000)).count(), 0);
}

/// What is not known reads false: a vital not told, an effect list never
/// filled, the clock not yet read.
#[test]
fn what_is_not_known_is_false() {
    let state = GameState::default();
    let flags = Flags::default();
    for text in [
        r#"when = { type = "vital", vital = "health", cmp = "<", value = 50 }"#,
        r#"when = { type = "effect_inactive", category = "Buffs", name = "Celerity" }"#,
        r#"when = { type = "rt_active" }"#,
        r#"when = { type = "hand_empty" }"#,
    ] {
        assert!(!holds(&read(text), &state, &flags), "{text}");
    }
}

/// The game's day keeps the Eastern clock: dawn from 6, day from 8, dusk
/// from 18, night from 20.
#[test]
fn the_day_has_its_parts() {
    assert_eq!(DayPhase::at_hour(5), DayPhase::Night);
    assert_eq!(DayPhase::at_hour(6), DayPhase::Dawn);
    assert_eq!(DayPhase::at_hour(12), DayPhase::Day);
    assert_eq!(DayPhase::at_hour(19), DayPhase::Dusk);
    assert_eq!(DayPhase::at_hour(23), DayPhase::Night);
    // Noon UTC on 2026-01-15 is 7 in the morning in New York.
    assert_eq!(DayPhase::at(1_768_478_400), Some(DayPhase::Dawn));
}

/// A condition acts as it comes to hold, never on the first look, and
/// again only once it has not held for its rearm.
#[test]
fn an_edge_acts_as_it_comes_to_hold() {
    use std::time::{Duration, Instant};
    let start = Instant::now();
    let at = |seconds: u64| start + Duration::from_secs(seconds);
    let rearm = Duration::from_secs(3);
    let mut edge = Edge::default();
    assert!(!edge.observe(true, at(0), rearm), "already so");
    assert!(!edge.observe(false, at(1), rearm));
    assert!(edge.observe(true, at(2), rearm), "came to hold");
    assert!(!edge.observe(true, at(3), rearm), "still holds");
    assert!(!edge.observe(false, at(4), rearm));
    assert!(!edge.observe(true, at(5), rearm), "not rearmed yet");
    assert!(!edge.observe(false, at(6), rearm));
    assert!(!edge.observe(false, at(9), rearm), "rearmed");
    assert!(edge.observe(true, at(10), rearm));
    // Quiet after it stops holding: nothing seen until it holds again,
    // past its rearm, which counts as much as being seen not to hold.
    assert!(!edge.observe(false, at(11), rearm));
    assert!(edge.observe(true, at(20), rearm), "rearmed while quiet");
    assert!(!edge.observe(false, at(21), rearm));
    assert!(!edge.observe(true, at(22), rearm), "not quiet long enough");
}

/// A scar's rank past three, which no real wound has, reads as a level
/// rather than overflowing the byte.
#[test]
fn a_scar_past_the_ranks_is_a_level_not_an_overflow() {
    let mut state = GameState::default();
    state.character.injuries.insert(
        "leftArm".to_owned(),
        hydra_model::state::character::Injury {
            wound: 0,
            scar: 255,
        },
    );
    assert_eq!(injury_level(&state, "leftArm"), 255);
    state.character.injuries.insert(
        "neck".to_owned(),
        hydra_model::state::character::Injury { wound: 0, scar: 2 },
    );
    assert_eq!(injury_level(&state, "neck"), 5);
}

/// A room with one hostile creature in it, stunned and hurt, as the wire
/// states it, after the state `state()` holds.
fn with_creature(status: &str) -> GameState {
    let mut state = state();
    let mut parser = hydra_protocol::Parser::new();
    let wire = format!(
        "<component id='room objs'>  You also see<crtrStatus exist=\"123456\" hostile=\"1\" \
         {status} health=\"30\" maxhealth=\"100\"/><b><pushBold/>a <a exist=\"123456\" \
         noun=\"kobold\">grimy kobold</a><popBold/></b></component>"
    );
    for frame in parser.parse_line(&wire) {
        state.apply(&frame);
    }
    state
}

/// The target is the first creature the character may attack: its status,
/// its flag, its kind and its health are read off it; the creatures in the
/// room are counted; with no creature, every target test is false.
#[test]
fn the_target_and_the_rooms_creatures_are_tested() {
    let flags = Flags::default();
    let room = with_creature("stunned=\"1\"");
    assert!(
        room.creatures().targets().next().is_some(),
        "guard: a target"
    );
    let holds_now = |text: &str| holds(&read(text), &room, &flags);
    assert!(holds_now(
        r#"when = { type = "crtr_status", id = "stunned" }"#
    ));
    assert!(!holds_now(
        r#"when = { type = "crtr_status", id = "prone" }"#
    ));
    assert!(holds_now(
        r#"when = { type = "crtr_status", id = "prone", active = false }"#
    ));
    assert!(holds_now(
        r#"when = { type = "target_flag", flag = "hostile" }"#
    ));
    assert!(!holds_now(
        r#"when = { type = "target_flag", flag = "MiniBoss" }"#
    ));
    assert!(holds_now(
        r#"when = { type = "target_health", cmp = "<=", percent = 30 }"#
    ));
    assert!(!holds_now(
        r#"when = { type = "target_health", cmp = "<", percent = 30 }"#
    ));
    assert!(holds_now(
        r#"when = { type = "creatures", cmp = ">=", count = 1 }"#
    ));
    assert!(holds_now(
        r#"when = { type = "creatures", cmp = "<", count = 2, hostile = true }"#
    ));
    assert!(
        !holds_now(r#"when = { type = "target_kind", kind = "undead" }"#),
        "a kobold is not undead"
    );
    let empty = state();
    let none = |text: &str| !holds(&read(text), &empty, &flags);
    assert!(none(r#"when = { type = "crtr_status", id = "stunned" }"#));
    assert!(none(
        r#"when = { type = "target_health", cmp = "<=", percent = 100 }"#
    ));
    assert!(none(
        r#"when = { type = "creatures", cmp = ">=", count = 1 }"#
    ));
}

/// The encumbrance and the counted resources are compared as the vitals
/// are; one not yet told is false.
#[test]
fn encumbrance_and_resources_are_compared() {
    let flags = Flags::default();
    let mut state = state();
    assert!(!holds(
        &read(r#"when = { type = "encumbrance", cmp = "<", percent = 50 }"#),
        &state,
        &flags
    ));
    state.character.encumbrance.percent = Some(20);
    state.character.standing.shadow_essence = Some(3);
    assert!(holds(
        &read(r#"when = { type = "encumbrance", cmp = "<", percent = 50 }"#),
        &state,
        &flags
    ));
    assert!(holds(
        &read(
            r#"when = { type = "resource", resource = "shadow_essence", cmp = ">=", value = 3 }"#
        ),
        &state,
        &flags
    ));
    assert!(!holds(
        &read(r#"when = { type = "resource", resource = "covert_arts", cmp = ">=", value = 0 }"#),
        &state,
        &flags
    ));
}

/// The room holds an object by its name, or part of it; Breeze blows in
/// the room the character saw it start in, and its time left is counted
/// down when the character evoked it.
#[test]
fn the_room_holds_an_object_and_a_breeze_blows_in_it() {
    use hydra_model::state::room::RoomItem;
    use hydra_model::state::room_spells::Heard;
    let mut state = state();
    let weed = Condition::RoomHolds {
        name: "tangleweed".to_owned(),
        name_match: NameMatch::Contains,
    };
    let breeze = Condition::RoomSpell {
        spell: "Breeze".to_owned(),
    };
    let flags = crate::condition::Flags::default();
    let holds = |state: &GameState, condition: &Condition| {
        condition.holds(&World {
            state,
            flags: &flags,
            statuses: &flags,
            unix: 0,
        })
    };
    assert!(!holds(&state, &weed));
    state.room.objects.push(RoomItem {
        id: "1".to_owned(),
        noun: "tangleweed".to_owned(),
        text: "writhing mass of tangleweed".to_owned(),
        before: None,
        after: None,
        status: None,
    });
    assert!(holds(&state, &weed));
    state.room.id = Some("7503201".to_owned());
    assert!(!holds(&state, &breeze));
    state.room_spells.read(
        hydra_model::state::room_spells::kinds(),
        "A strong breeze suddenly picks up and begins to blow around in different directions through the area!",
        Heard {
            room: "7503201",
            now: 1000,
            own: Some(("Breeze", Some(100))),
        },
    );
    assert!(holds(&state, &breeze));
    let left = crate::hotbar::Countdown::RoomSpell {
        spell: "Breeze".to_owned(),
    }
    .left(&World {
        state: &state,
        flags: &flags,
        statuses: &flags,
        unix: 0,
    });
    assert_eq!(left, Some(297));
    state.room.id = Some("7503114".to_owned());
    assert!(!holds(&state, &breeze), "another room");
}
