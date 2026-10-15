//! What a swing was made with: the hands stamped on it, a volley's round
//! on each of its arrows, the gauntlets' tell on the flare they lend, and
//! the worn list carried on the chunk's facts when it changes.
//!
//! The lines are the game's own, from a recorded session.

mod fsm_harness;

use fsm_harness::{bolded, run};
use hydra_model::GameState;
use hydra_model::state::combat::defs::defs;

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
