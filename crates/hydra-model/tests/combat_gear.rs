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
    assert!(!defs().first_flight("ensorcell"));
    assert!(defs().spreads("spectral_bloom"));
    assert!(!defs().spreads("ensorcell"));
    assert!(!defs().spreads("phosphorescence"));

    assert!(defs().names_its_owner("phosphorescence"));
    assert!(defs().names_its_owner("benediction307_lorebenefit"));
    assert!(!defs().names_its_owner("necromancy_flourish"));
    assert!(!defs().names_its_owner("reckoning"));
    assert!(!defs().names_its_owner("spectral_bloom"));
    assert_eq!(
        hydra_model::state::combat::defs::Defs::tick_of("lowsteel_dot"),
        Some("lowsteel")
    );
    assert_eq!(
        hydra_model::state::combat::defs::Defs::tick_of("minorfire906_burn"),
        Some("minorfire906")
    );
    assert_eq!(
        hydra_model::state::combat::defs::Defs::tick_of("telepathy_loreflaredot"),
        Some("telepathy")
    );
    assert_eq!(
        hydra_model::state::combat::defs::Defs::tick_of("fire"),
        None
    );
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

/// One chunk closed by a prompt at `time` on the game's clock: the harness
/// closes with a prompt of its own, so a test of a clock feeds its own.
fn run_at(
    state: &mut GameState,
    lines: &[&str],
    time: u32,
) -> hydra_model::state::combat::ChunkFacts {
    let mut wire = String::new();
    for l in lines {
        wire.push_str(l);
        wire.push('\n');
    }
    wire.push_str("<prompt time=\"");
    wire.push_str(&time.to_string());
    wire.push_str("\">&gt;</prompt>\n");
    for frame in hydra_protocol::Parser::new().push_bytes(wire.as_bytes()) {
        state.apply(&frame);
    }
    state.combat_mut().take_facts().pop().unwrap_or_default()
}

/// Barkskin shows no bar while up, only its cooldown after: the bark is
/// up from the line that forms it to the line that wears it off or
/// crumbles it.
#[test]
fn the_bark_is_up_from_the_line_that_forms_it_to_the_line_that_ends_it() {
    let warg = bolded(698_661_495, "warg", "a niveous giant warg");
    let lunge = [
        format!("With a quick lunge, {warg} tries to hamstring you with its jaws!"),
        "[SMR result: 28 (Open d100: 114, Penalty: 3)]".to_owned(),
        format!("{warg}'s swing goes wide!"),
    ];
    let lunge: Vec<&str> = lunge.iter().map(String::as_str).collect();
    let bark_of = |facts: &hydra_model::state::combat::ChunkFacts| {
        facts
            .events
            .iter()
            .find(|e| e.inbound)
            .and_then(|e| e.barriers)
            .map(|b| b.bark)
    };
    let mut state = GameState::default();
    assert_eq!(bark_of(&run_at(&mut state, &lunge, 1000)), Some(false));
    run_at(
        &mut state,
        &["A knobby layer of bark swiftly forms on you."],
        1001,
    );
    assert_eq!(bark_of(&run_at(&mut state, &lunge, 1030)), Some(true));
    assert_eq!(
        bark_of(&run_at(&mut state, &lunge, 1062)),
        Some(true),
        "still up"
    );
    run_at(
        &mut state,
        &["The knobby layer of bark on you creaks and twists briefly before disintegrating."],
        1090,
    );
    assert_eq!(
        bark_of(&run_at(&mut state, &lunge, 1095)),
        Some(false),
        "worn off"
    );
    run_at(
        &mut state,
        &["A knobby layer of bark swiftly forms on you."],
        1100,
    );
    run_at(
        &mut state,
        &[
            "The layer of bark on you hardens and absorbs the attack!  The bark crackles as it crumbles to dust.",
        ],
        1105,
    );
    assert_eq!(
        bark_of(&run_at(&mut state, &lunge, 1110)),
        Some(false),
        "it crumbled"
    );
}

/// A creature's cast is two lines and the roll follows the second: one
/// attack. A creature's attack rolled but not yet resolved is held for a
/// chunk, so a "Warded off!" after the prompt is its own. A bark's absorb
/// before a fumble the tables now know goes to that fumble.
#[test]
fn a_creatures_cast_is_one_attack_and_its_result_may_come_after_the_prompt() {
    let warlock = bolded(700_000_001, "warlock", "a triton warlock");
    let facts = run(
        &mut GameState::default(),
        &[
            &format!("{warlock} points a single golden nail toward you!"),
            &format!("{warlock} glares malevolently at you."),
            "  CS: +411 - TD: +429 + CvA: +15 + d100: +98 - -5 == +100",
            "  Warded off!",
        ],
    );
    let inbound: Vec<&_> = facts.events.iter().filter(|e| e.inbound).collect();
    assert_eq!(inbound.len(), 1, "{facts:#?}");
    assert_eq!(inbound[0].outcomes, [OutcomeKind::Warded]);

    let mut state = GameState::default();
    let first = run(
        &mut state,
        &[
            &format!("{warlock} points a single golden nail toward you!"),
            &format!("{warlock} glares malevolently at you."),
            "  CS: +411 - TD: +429 + CvA: +15 + d100: +98 - -5 == +100",
        ],
    );
    assert!(
        first.events.iter().all(|e| !e.inbound),
        "held for the result: {first:#?}"
    );
    let second = run(
        &mut state,
        &[
            "  Warded off!",
            "The residual psychic energy from the attack disperses.",
        ],
    );
    let inbound: Vec<&_> = second.events.iter().filter(|e| e.inbound).collect();
    assert_eq!(inbound.len(), 1, "{second:#?}");
    assert_eq!(inbound[0].name, "creature_spell");
    assert_eq!(inbound[0].outcomes, [OutcomeKind::Warded]);
    assert_eq!(inbound[0].resolutions.len(), 1);

    let berserker = bolded(700_000_002, "berserker", "a tattooed gigas berserker");
    let facts = run(
        &mut GameState::default(),
        &[
            "The layer of bark on you hardens and absorbs the attack!  The bark crackles, but maintains its form.",
            "[SMR result: 0 (Open d100: 83, Penalty: 3)]",
            &format!(
                "{berserker} attempts to attack you, but fails miserably, leaving himself vulnerable and off-balance."
            ),
        ],
    );
    let inbound: Vec<&_> = facts.events.iter().filter(|e| e.inbound).collect();
    assert_eq!(inbound.len(), 1, "{facts:#?}");
    assert_eq!(
        inbound[0].attacker.as_ref().map(|a| a.name.as_str()),
        Some("a tattooed gigas berserker")
    );
    assert_eq!(flares_of(inbound[0]), ["barkskin"]);
    assert_eq!(inbound[0].outcomes, [OutcomeKind::Fumble]);
}

/// Lines read at last: another's coup de grace, the wall of wind, and a
/// dodge told of another.
#[test]
fn anothers_coup_the_wall_of_wind_and_anothers_dodge() {
    let warden = bolded(55, "warden", "the triton warden");
    let facts = run(
        &mut GameState::default(),
        &[
            &format!("Nisugi lunges towards {warden}, most likely intending to finish her off!"),
            "[SMR result: 244 (Open d100: 54, Bonus: 105)]",
        ],
    );
    assert_eq!(facts.events[0].name, "coup_de_grace", "{facts:#?}");
    assert!(!facts.events[0].is_ours(), "{facts:#?}");

    let facts = run(
        &mut GameState::default(),
        &[
            "A wall of wind connects with you in a bone-crushing collision!",
            "   ... 15 points of damage!",
        ],
    );
    assert_eq!(facts.events[0].name, "wall_of_wind", "{facts:#?}");
    assert_eq!(facts.events[0].total_damage(), 15, "{facts:#?}");
    assert!(!facts.events[0].is_ours(), "{facts:#?}");

    let bash = bolded(56, "shield-maiden", "a brawny gigas shield-maiden");
    let facts = run(
        &mut GameState::default(),
        &[
            &format!(
                "{bash} lunges forward at Dicate with her golden targe and attempts a shield bash!"
            ),
            "Dicate avoids the bash!",
        ],
    );
    assert_eq!(facts.events[0].outcomes, [OutcomeKind::Evade], "{facts:#?}");
}

/// A shot from hiding at the character is a sniper's, at us; at another
/// player it is no one's of ours and no player's.
#[test]
fn a_shot_from_hiding_at_a_player_is_a_creatures() {
    let facts = run(
        &mut GameState::default(),
        &[
            "A brackish green arrow flies out of the shadows toward you!",
            "  AS: +400 vs DS: +300 with AvD: +32 + d100 roll: +50 = +182",
            "   ... and hits for 40 points of damage!",
        ],
    );
    assert_eq!(facts.events.len(), 1, "{facts:#?}");
    assert!(facts.events[0].inbound, "{facts:#?}");
    assert!(!facts.events[0].foreign_caster, "{facts:#?}");

    let facts = run(
        &mut GameState::default(),
        &[
            "A brackish green arrow flies out of the shadows toward Sprockit!",
            "  AS: +400 vs DS: +300 with AvD: +32 + d100 roll: +50 = +182",
            "   ... and hits for 40 points of damage!",
        ],
    );
    assert_eq!(facts.events.len(), 1, "{facts:#?}");
    assert!(!facts.events[0].foreign_caster, "{facts:#?}");
    assert!(!facts.events[0].is_ours(), "{facts:#?}");
}

/// A dispel on the nock that kills its target leaves no shot: the flare is
/// told in its own chunk, and nothing of it reaches the next.
#[test]
fn a_dispel_that_kills_on_the_nock_stays_in_its_chunk() {
    let mastodon = bolded(702_836_362, "mastodon", "the armored battle mastodon");
    let mut state = GameState::default();
    let facts = run(
        &mut state,
        &[
            "You nock a faewood arrow in your glowbark long bow.",
            &format!(
                " ** Your glowbark long bow glows brightly for a moment, consuming the magical energies around {mastodon}! **"
            ),
            " [SMR result: 199 (Open d100: 30, Bonus: 96)]",
            "   ... 30 points of damage!",
            "The arrow streaks off into the distance!",
        ],
    );
    let damage: u32 = facts
        .events
        .iter()
        .map(hydra_model::state::combat::AttackEvent::total_damage)
        .sum();
    assert_eq!(damage, 30, "{facts:#?}");
    let next = run(&mut state, &["You are now in a defensive stance."]);
    assert!(next.events.is_empty(), "{next:#?}");
}

/// A companion's arrow from hiding is another's attack, never a swing of
/// ours; the plunderer's flourished swing is an attack the bark can take,
/// and the thorns' block after it is the second swing; a room maneuver is
/// at us, so the shield that thickens against it is its own.
#[test]
fn anothers_shot_a_flourished_swing_and_a_room_maneuver() {
    let maiden = bolded(743_567_703, "shield-maiden", "a brawny gigas shield-maiden");
    let facts = run(
        &mut GameState::default(),
        &[
            &format!("A faewood arrow flies out of the shadows toward {maiden}!"),
            "  AS: +657 vs DS: +540 with AvD: +32 + d100 roll: +92 = +241",
            "   ... and hits for 69 points of damage!",
        ],
    );
    assert_eq!(facts.events.len(), 1, "{facts:#?}");
    assert_eq!(facts.events[0].name, "hidden_fire");
    assert!(facts.events[0].foreign_caster, "{facts:#?}");
    assert!(!facts.events[0].is_ours(), "{facts:#?}");

    let pl = bolded(749_062_383, "plunderer", "a masked goliath plunderer");
    let his = bolded(749_062_383, "plunderer", "his");
    let short = bolded(749_062_383, "plunderer", "goliath plunderer");
    let facts = run(
        &mut GameState::default(),
        &[
            &format!(
                "{} shining eyes agleam with cunning, {pl} lashes out at you with {his} {}!",
                bolded(749_062_383, "plunderer", "His"),
                bolded(749_062_387, "poignard", "rainbow glaes poignard")
            ),
            "The layer of bark on you hardens and absorbs the attack!  The bark crackles, but maintains its form.",
            &format!("The thorny barrier surrounding you blocks the attack from the {short}!"),
        ],
    );
    let inbound: Vec<&_> = facts.events.iter().filter(|e| e.inbound).collect();
    assert_eq!(inbound.len(), 2, "{facts:#?}");
    assert_eq!(inbound[0].name, "attack");
    assert_eq!(flares_of(inbound[0]), ["barkskin"]);
    assert!(
        flares_of(inbound[1]).contains(&"wthorns640_block"),
        "{facts:#?}"
    );

    let mastodon = bolded(744_382_859, "mastodon", "a heavily armored battle mastodon");
    let facts = run(
        &mut GameState::default(),
        &[
            &format!(
                "{mastodon} slams a gigantic foot down, sending tremors rippling outward from the point of impact!"
            ),
            "The ground begins to shake violently, making it hard to stand.",
            "<a exist=\"-11147573\" noun=\"Sugiin\">Sugiin</a> loses <a exist=\"-11147573\" noun=\"Sugiin\">his</a> balance and falls over.",
            "The evanescent shield shrouding you flares to life and thickens to create a substantial buffer around you.",
        ],
    );
    let inbound: Vec<&_> = facts.events.iter().filter(|e| e.inbound).collect();
    assert_eq!(inbound.len(), 1, "{facts:#?}");
    assert_eq!(inbound[0].name, "tremors");
    assert_eq!(flares_of(inbound[0]), ["sward319"]);
}

/// The sidestep is a flare of ours, not an evade, and the bark's absorb
/// after it stands; a spell line naming no caster takes the gesture
/// before it.
#[test]
fn the_sidestep_is_a_flare_and_a_casterless_spell_line_takes_its_gesture() {
    let pegasus = bolded(749_193_942, "pegasus", "a tawny armor-clad pegasus");
    let facts = run(
        &mut GameState::default(),
        &[
            &format!("{pegasus} hurtles down from on high, hooves outstretched!"),
            "You take a quick half step back.",
            "The layer of bark on you hardens and absorbs the attack!  The bark crackles, but maintains its form.",
            "[SMR result: 0 (Open d100: 142, Penalty: 3)]",
            &format!(
                "You narrowly avoid {}'s flailing hooves!",
                bolded(749_193_942, "pegasus", "the armor-clad pegasus")
            ),
        ],
    );
    let inbound: Vec<&_> = facts.events.iter().filter(|e| e.inbound).collect();
    assert_eq!(inbound.len(), 1, "{facts:#?}");
    assert_eq!(inbound[0].name, "dive");
    assert_eq!(flares_of(inbound[0]), ["sidestep", "barkskin"]);
    assert!(
        inbound[0].outcomes.contains(&OutcomeKind::Intercept),
        "{facts:#?}"
    );

    let aur = bolded(
        722_918_647,
        "auramancer",
        "a radiant-eyed goliath auramancer",
    );
    let facts = run(
        &mut GameState::default(),
        &[
            &format!(
                "{aur} turns both palms skyward, the glow about {} almost blinding!",
                bolded(722_918_647, "auramancer", "him")
            ),
            "The radiant burst of light engulfs you!",
            "  CS: +441 - TD: +460 + CvA: +13 + d100: +18 - -5 == +17",
            "  Warded off!",
            "You endure the luminescence and are unscathed!",
        ],
    );
    let inbound: Vec<&_> = facts.events.iter().filter(|e| e.inbound).collect();
    assert_eq!(inbound.len(), 1, "{facts:#?}");
    assert_eq!(inbound[0].name, "searing_light");
    assert_eq!(
        inbound[0].attacker.as_ref().map(|a| a.name.as_str()),
        Some("a radiant-eyed goliath auramancer")
    );
    assert_eq!(
        inbound[0].outcomes,
        [OutcomeKind::Warded, OutcomeKind::Resisted]
    );
}

/// A creature's stomp starts a tremor and is no attack itself: each shake
/// of the ground within it is that creature's warding roll on us, a hit
/// when we fall and a warding made when nothing more is said.
#[test]
fn a_tremors_shake_is_the_stompers_warding_roll_on_us() {
    let mastodon = bolded(749_076_846, "mastodon", "a heavily armored battle mastodon");
    let mut state = GameState::default();
    let stomp = run_at(
        &mut state,
        &[&format!(
            "{mastodon} slams a gigantic foot down, sending tremors rippling outward from the point of impact!"
        )],
        1_000,
    );
    assert!(
        stomp.events.iter().all(|e| e.name != "tremors"),
        "{stomp:#?}"
    );
    let fell = run_at(
        &mut state,
        &[
            "The ground begins to shake violently, making it hard to stand.",
            "<a exist=\"-11147573\" noun=\"Sugiin\">Sugiin</a> loses <a exist=\"-11147573\" noun=\"Sugiin\">his</a> balance and falls over.",
            "You lose your balance and fall over.",
        ],
        1_004,
    );
    let inbound: Vec<&_> = fell.events.iter().filter(|e| e.inbound).collect();
    assert_eq!(inbound.len(), 1, "{fell:#?}");
    assert_eq!(inbound[0].name, "tremors");
    assert_eq!(
        inbound[0].attacker.as_ref().map(|a| a.name.as_str()),
        Some("a heavily armored battle mastodon")
    );
    assert_eq!(inbound[0].outcomes, [OutcomeKind::Hit]);
    let stood = run_at(
        &mut state,
        &["The ground begins to shake violently, making it hard to stand."],
        1_009,
    );
    let inbound: Vec<&_> = stood.events.iter().filter(|e| e.inbound).collect();
    assert_eq!(inbound.len(), 1, "{stood:#?}");
    assert_eq!(inbound[0].outcomes, [OutcomeKind::Resisted]);
    assert!(inbound[0].attacker.is_some());
}

/// A maneuver line naming nobody is at us until its result names another
/// player; a creature's gesture at another creature whose spell reaches
/// us is at us, and the spell's lines at other creatures are its; a
/// spell cast at nobody is its caster's miss.
#[test]
fn an_unnamed_dive_at_another_player_and_a_spell_at_another_creature_that_reaches_us() {
    let pegasus = bolded(749_475_018, "pegasus", "a tawny armor-clad pegasus");
    let facts = run(
        &mut GameState::default(),
        &[
            &format!("{pegasus} hurtles down from on high, hooves outstretched!"),
            "[SMR result: 0 (Open d100: 69, Penalty: 21)]",
            &format!(
                "<a exist=\"-11038089\" noun=\"Nidal\">Nidal</a> narrowly avoids {}'s flailing hooves!",
                bolded(749_475_018, "pegasus", "the armor-clad pegasus")
            ),
        ],
    );
    assert_eq!(facts.events.len(), 1, "{facts:#?}");
    assert!(!facts.events[0].inbound, "{facts:#?}");
    assert!(facts.events[0].is_foreign_target(), "{facts:#?}");

    let aur = bolded(
        749_220_152,
        "auramancer",
        "a radiant-eyed goliath auramancer",
    );
    let other = bolded(
        749_231_037,
        "auramancer",
        "a radiant-eyed goliath auramancer",
    );
    let mastodon = bolded(749_076_846, "mastodon", "a heavily armored battle mastodon");
    let facts = run(
        &mut GameState::default(),
        &[
            &format!("{aur} raises a glowing palm toward {other}!"),
            "The radiant burst of light engulfs you!",
            "  CS: +435 - TD: +480 + CvA: +13 + d100: +83 - -5 == +56",
            "  Warded off!",
            &format!("The radiant burst of light engulfs {mastodon}!"),
            "  CS: +441 - TD: +377 + CvA: +25 + d100: +29 == +118",
            "  Warding failed!",
        ],
    );
    let ours: Vec<&_> = facts.events.iter().filter(|e| e.inbound).collect();
    assert_eq!(ours.len(), 1, "{facts:#?}");
    assert_eq!(ours[0].name, "searing_light");
    assert_eq!(
        ours[0].attacker.as_ref().and_then(|a| a.id),
        Some(749_220_152)
    );
    assert_eq!(ours[0].outcomes, [OutcomeKind::Warded]);
    let theirs: Vec<&_> = facts
        .events
        .iter()
        .filter(|e| !e.inbound && e.name == "searing_light")
        .collect();
    assert_eq!(theirs.len(), 1, "{facts:#?}");
    assert!(theirs[0].foreign_caster, "{facts:#?}");
    assert!(!theirs[0].is_ours(), "{facts:#?}");

    let facts = run(
        &mut GameState::default(),
        &[&format!(
            "{aur} traces a brightly prismatic sigil in the air with one finger.  It sparkles away into harmless motes."
        )],
    );
    let inbound: Vec<&_> = facts.events.iter().filter(|e| e.inbound).collect();
    assert_eq!(inbound.len(), 1, "{facts:#?}");
    assert_eq!(inbound[0].outcomes, [OutcomeKind::Miss]);
    assert_eq!(
        inbound[0].attacker.as_ref().and_then(|a| a.id),
        Some(749_220_152)
    );
}

/// Nothing is rolled against the dead: a creature's attack while we lie
/// dead ends as already dead, and the roll printed under it, a living
/// companion's, is not ours.
#[test]
fn an_attack_on_us_while_dead_is_already_dead_and_claims_no_roll() {
    let warg = bolded(703_433_626, "warg", "a niveous giant warg");
    let mut state = GameState::default();
    let _ = run(&mut state, &["<indicator id='IconDEAD' visible='y'/>"]);
    let facts = run(
        &mut state,
        &[
            &format!(
                "{warg} sits back on {} haunches and unleashes a long, high-pitched howl that sends a shiver of primal terror down your spine.",
                bolded(703_433_626, "warg", "its")
            ),
            "[SSR result: 119 (Open d100: 60)]",
            "<a exist=\"-10966483\" noun=\"Nisugi\">Nisugi</a> falls further into the clutches of primal terror, clearly insensate with the sound of the warg's cries!",
        ],
    );
    // Rolled with no result of ours, the howl waits one chunk for one.
    assert!(facts.events.is_empty(), "{facts:#?}");
    let facts = run(&mut state, &["The warg's howl echoes off the longhouses."]);
    let inbound: Vec<&_> = facts.events.iter().filter(|e| e.inbound).collect();
    assert_eq!(inbound.len(), 1, "{facts:#?}");
    assert_eq!(inbound[0].name, "howl");
    assert_eq!(inbound[0].outcomes, [OutcomeKind::AlreadyDead]);
    assert!(inbound[0].resolutions.is_empty(), "{facts:#?}");
}
