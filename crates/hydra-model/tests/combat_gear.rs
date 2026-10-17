//! What a swing was made with: the hands stamped on it, a volley's round
//! on each of its arrows, the gauntlets' tell on the flare they lend, and
//! the worn list carried on the chunk's facts when it changes.
//!
//! The lines are the game's own, from a recorded session.

mod fsm_harness;

use fsm_harness::{bolded, run};
use hydra_model::state::combat::defs::defs;
use hydra_model::{GameState, OutcomeKind};

/// A volley is loosed once; each hail after is a round, and every arrow
/// of a round carries it; the volley spent, an arrow after it is nobody's
/// round.
#[test]
fn a_volleys_arrows_carry_their_round() {
    let skald = bolded(860_068_900, "skald", "a grim gigas skald");
    let warg = bolded(860_096_218, "warg", "a niveous giant warg");
    let mut state = GameState::default();
    let first = run(
        &mut state,
        &[
            "Raising your ruic longbow high, you loose arrow after arrow as fast as you can, filling the sky with a volley of deadly projectiles!",
            "An ominous shadow falls over your surroundings as a whistling hail of arrows arcs down from above!",
            &format!("An arrow pierces {skald}!"),
            "   Fine shot pierces jugular vein!  The brain wonders where all its oxygen went, briefly.",
        ],
    );
    let rounds: Vec<Option<u8>> = first.events.iter().map(|e| e.round).collect();
    assert_eq!(rounds, [Some(1)], "{first:#?}");
    let second = run(
        &mut state,
        &[
            "An ominous shadow falls over your surroundings as a whistling hail of arrows arcs down from above!",
            &format!("An arrow skewers {warg}!"),
            &format!("{warg} is struck by a falling arrow!"),
        ],
    );
    let rounds: Vec<Option<u8>> = second.events.iter().map(|e| e.round).collect();
    assert_eq!(rounds, [Some(2), Some(2)], "{second:#?}");
    let ordinary = run(
        &mut state,
        &[
            &format!("You fire a faewood arrow at {warg}!"),
            "  AS: +594 vs DS: +327 with AvD: +38 + d100 roll: +96 = +401",
            "   ... and hit for 88 points of damage!",
        ],
    );
    assert_eq!(
        ordinary.events[0].round, None,
        "a shot of our own, not the volley's"
    );
    let spent = run(
        &mut state,
        &[
            "The air clears as the deadly volley of arrows abates.",
            &format!("An arrow pierces {warg}!"),
        ],
    );
    assert_eq!(spent.events[0].round, None, "the volley is spent");
}

/// The hands as the chunk closed are on every swing of ours, by the
/// item's id; a creature's attack carries none.
#[test]
fn our_swings_carry_the_hands_as_the_chunk_closed() {
    let warg = bolded(860_096_218, "warg", "a niveous giant warg");
    let mut state = GameState::default();
    let facts = run(
        &mut state,
        &[
            r#"<left exist="859975828" noun="bow">glowbark long bow</left>"#,
            r#"<right exist="859975900" noun="arrow">faewood arrow</right>"#,
            &format!("You fire a faewood arrow at {warg}!"),
            "  AS: +594 vs DS: +327 with AvD: +38 + d100 roll: +96 = +401",
            "   ... and hit for 88 points of damage!",
            &format!("With a quick lunge, {warg} tries to hamstring you with its jaws!"),
            "[SMR result: 28 (Open d100: 114, Penalty: 3)]",
            &format!("{warg}'s swing goes wide!"),
        ],
    );
    let ours = facts.events.iter().find(|e| !e.inbound).expect("our shot");
    let hands = ours.hands.as_ref().expect("stamped");
    assert_eq!(
        hands.left.as_ref().map(|h| (h.id, h.name.as_str())),
        Some((Some(859_975_828), "glowbark long bow"))
    );
    assert_eq!(hands.right.as_ref().map(|h| h.id), Some(Some(859_975_900)));
    assert!(hands.holding("glowbark long bow").is_some());
    let theirs = facts.events.iter().find(|e| e.inbound).expect("the warg's");
    assert_eq!(theirs.hands, None);
}

/// `You feel drained.` before a flare of ours marks it the gauntlets'; a
/// flare with no tell before it is the weapon's own.
#[test]
fn the_gloves_tell_marks_the_flare_they_lend() {
    let skald = bolded(860_068_900, "skald", "a grim gigas skald");
    let facts = run(
        &mut GameState::default(),
        &[
            "You nock a faewood arrow fletched with plain white feathers in your glowbark long bow.",
            "You feel drained.",
            &format!("You fire a faewood arrow at {skald}!"),
            "  AS: +594 vs DS: +327 with AvD: +38 + d100 roll: +96 = +401",
            "   ... and hit for 88 points of damage!",
            &format!(
                " ** Your glowbark long bow glows brightly for a moment, consuming the magical energies around {skald}! **"
            ),
            &format!(
                " ** Countless points of pale phosphorescence awaken across your glowbark long bow, racing along its length before bursting forth as a brilliant wave that washes over {skald}! **"
            ),
        ],
    );
    let ours = facts.events.iter().find(|e| !e.inbound).expect("our shot");
    let gloves: Vec<(&str, bool)> = ours
        .flares
        .iter()
        .map(|f| (f.name.as_str(), f.gloves))
        .collect();
    assert!(gloves.contains(&("dispel", true)), "{gloves:?}");
    assert!(
        gloves
            .iter()
            .all(|(name, gloves)| *name == "dispel" || !gloves),
        "{gloves:?}"
    );
}

/// The worn list goes with the first chunk after it changes, and not with
/// the chunks between; the first-flight flares are flagged.
#[test]
fn the_worn_list_is_carried_when_it_changes_and_first_flight_is_flagged() {
    let mut state = GameState::default();
    let worn = "<clearStream id='inv' ifClosed=''/><pushStream id='inv'/>Your worn items are:\n  a <a exist=\"859975832\" noun=\"gauntlets\">pair of dusky centaur hide gauntlets</a>\n  an <a exist=\"859975833\" noun=\"band\">enruned urglaes band</a>\n<popStream/>";
    let facts = run(&mut state, &[worn]);
    let carried = facts.worn.as_ref().expect("the list, first seen");
    assert_eq!(carried.len(), 2);
    assert_eq!(carried[0].id, "859975832");
    let again = run(&mut state, &[worn]);
    assert!(again.worn.is_none(), "unchanged: not carried again");
    let changed = run(
        &mut state,
        &[
            "<clearStream id='inv' ifClosed=''/><pushStream id='inv'/>Your worn items are:\n  an <a exist=\"859975833\" noun=\"band\">enruned urglaes band</a>\n<popStream/>",
        ],
    );
    assert_eq!(changed.worn.as_ref().map(|w| w.len()), Some(1));
    assert!(defs().first_flight("phosphorescence"));
    assert!(defs().first_flight("dispel"));
    assert!(!defs().first_flight("briar"));
    assert!(!defs().first_flight("fire"));
}

/// A creature's second swing blocked in the same chunk is a second
/// attack: the plunderer fights with two weapons and the thorns take both.
#[test]
fn two_blocks_in_a_chunk_are_two_attacks() {
    let plunderer = bolded(749_349_873, "plunderer", "a goliath plunderer");
    let facts = run(
        &mut GameState::default(),
        &[
            &format!("{plunderer} boldly accosts you!"),
            &format!("The thorny barrier surrounding you blocks the attack from the {plunderer}!"),
            &format!(
                "One of the vines surrounding you lashes out at the {plunderer}, scraping a thorn across his body!  The goliath plunderer flinches slightly."
            ),
            &format!("The thorny barrier surrounding you blocks the attack from the {plunderer}!"),
        ],
    );
    let blocked: Vec<usize> = facts
        .events
        .iter()
        .filter(|e| e.inbound)
        .map(|e| {
            e.flares
                .iter()
                .filter(|f| f.name == "wthorns640_block")
                .count()
        })
        .collect();
    assert_eq!(blocked, [1, 1], "{facts:#?}");
}

/// The game prints the bark's absorb before the maneuver it absorbed: the
/// absorb goes to the fear that follows it, which the tables now know,
/// and that fear was resisted. The howl, the tackle and the shield bash
/// say how they ended.
#[test]
fn an_absorb_printed_before_its_maneuver_goes_to_it_and_maneuvers_say_how_they_ended() {
    let warg = bolded(703_586_056, "warg", "a spectral giant warg");
    let facts = run(
        &mut GameState::default(),
        &[
            "The layer of bark on you hardens and absorbs the attack!  The bark crackles, but maintains its form.",
            "[SMR result: 0 (Open d100: 87, Penalty: 3)]",
            &format!(
                "The horrific nature of the {warg} startles you, but you manage to steel yourself."
            ),
        ],
    );
    let inbound: Vec<&_> = facts.events.iter().filter(|e| e.inbound).collect();
    assert_eq!(inbound.len(), 1, "{facts:#?}");
    assert_eq!(inbound[0].name, "fear");
    assert_eq!(flares_of(inbound[0]), ["barkskin"]);
    assert!(
        inbound[0].outcomes.contains(&OutcomeKind::Resisted),
        "{facts:#?}"
    );

    let warg = bolded(698_661_495, "warg", "a niveous giant warg");
    let facts = run(
        &mut GameState::default(),
        &[
            &format!(
                "{warg} sits back on its haunches and unleashes a long, high-pitched howl that sends a shiver of primal terror down your spine."
            ),
            "[SSR result: 85 (Open d100: 40)]",
            &format!("Taking a deep breath, you stand fast against the {warg}'s unnerving howl!"),
            &format!("{warg} hurls itself at you!"),
            "[SMR result: 60 (Open d100: 20, Penalty: 3)]",
            &format!("{warg} fails to bring you down, but manages to scramble to its feet!"),
            &format!("{warg} hurls itself at you!"),
            "[SMR result: 140 (Open d100: 90, Penalty: 3)]",
            &format!("{warg} pins you to the ground and quickly jumps to its feet!"),
        ],
    );
    let ended: Vec<(&str, Vec<OutcomeKind>)> = facts
        .events
        .iter()
        .filter(|e| e.inbound)
        .map(|e| (e.name.as_str(), e.outcomes.clone()))
        .collect();
    assert_eq!(
        ended,
        [
            ("howl", vec![OutcomeKind::Resisted]),
            ("tackle", vec![OutcomeKind::Miss]),
            ("tackle", vec![OutcomeKind::Hit]),
        ],
        "{facts:#?}"
    );
}

/// A line that shortens a creature's name does not make a second creature
/// of it: the thorns' "the giant warg" is the niveous giant warg the room
/// list named, by its id.
#[test]
fn a_shortened_name_on_a_line_is_the_creature_the_room_named() {
    let mut state = GameState::default();
    run(
        &mut state,
        &[
            "<component id='room objs'>  You also see<crtrStatus exist=\"698661495\"/><b> <pushBold/>a <a exist=\"698661495\" noun=\"warg\">niveous giant warg</a><popBold/></b>.</component>",
        ],
    );
    let facts = run(
        &mut state,
        &[
            "The thorny barrier surrounding you blocks the attack from the <pushBold/><a exist=\"698661495\" noun=\"warg\">giant warg</a><popBold/>!",
        ],
    );
    let inbound = facts.events.iter().find(|e| e.inbound).expect("the block");
    assert_eq!(
        inbound.attacker.as_ref().map(|a| a.name.as_str()),
        Some("niveous giant warg"),
        "{facts:#?}"
    );
}

fn flares_of(event: &hydra_model::state::combat::AttackEvent) -> Vec<&str> {
    event.flares.iter().map(|f| f.name.as_str()).collect()
}

/// A creature's attack is stamped with the barrier spells up as it came,
/// from the active spells; the thorns block before any roll, the bark
/// absorbs a hit, and the tables say which is which.
#[test]
fn an_inbound_attack_carries_the_barriers_up_as_it_came() {
    let warg = bolded(698_661_495, "warg", "a niveous giant warg");
    let mut state = GameState::default();
    let facts = run(
        &mut state,
        &[
            "<dialogData id='Active Spells' clear='t'></dialogData><dialogData id='Active Spells'><progressBar id='640' value='99' text=\"Wall of Thorns\" left='22%' top='0' width='76%' height='15' time='01:00:00'/></dialogData>",
            &format!("With a quick lunge, {warg} tries to hamstring you with its jaws!"),
            "[SMR result: 28 (Open d100: 114, Penalty: 3)]",
            &format!("{warg}'s swing goes wide!"),
        ],
    );
    let inbound = facts.events.iter().find(|e| e.inbound).expect("the lunge");
    let barriers = inbound.barriers.expect("stamped");
    assert!(barriers.thorns && !barriers.bark, "{barriers:?}");
    let ours = run(
        &mut state,
        &[
            &format!("You fire a faewood arrow at {warg}!"),
            "  AS: +594 vs DS: +327 with AvD: +38 + d100 roll: +96 = +401",
            "   ... and hit for 88 points of damage!",
        ],
    );
    assert_eq!(
        ours.events[0].barriers, None,
        "a swing of ours carries none"
    );
    assert_eq!(defs().barrier("wthorns640_block"), Some("block"));
    assert_eq!(defs().barrier("mirror_image_def"), Some("block"));
    assert_eq!(defs().barrier("barkskin"), Some("absorb"));
    assert_eq!(defs().barrier("fire"), None);
}
