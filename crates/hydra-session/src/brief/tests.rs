use hydra_model::GameState;
use hydra_protocol::Parser;
use hydra_protocol::frame::Frame;

use super::*;
use crate::player_log::feed::{Capture, Feed};
use crate::stream_rules::StreamRules;

/// Each chunk of `wire`, a recording's, told briefly as a session tells it:
/// the briefs, in order, and the last chunk's lines.
fn briefs(wire: &str) -> Vec<Brief> {
    let mut parser = Parser::new();
    let mut state = GameState::default();
    let mut feed = Feed::new(None, Capture::default(), StreamRules::default());
    let mut briefs = Vec::new();
    let mut frames = parser.push_bytes(wire.as_bytes());
    frames.extend(parser.finish());
    for frame in frames {
        if let Frame::ClientCommand { command } = &frame {
            feed.command(command, crate::Origin::Player);
            continue;
        }
        feed.frame(&frame);
        if !state.apply(&frame) {
            continue;
        }
        let facts = state.combat_mut().take_facts();
        briefs.extend(feed.brief(&facts));
        feed.close(crate::player_log::feed::Chunk::default(), &[]);
        let _ = state.loot.take_events();
    }
    briefs
}

/// The block as words: each line kept by its text, a roll or a flare
/// marked so, and the lines made as a frontend says them.
fn told(brief: &Brief) -> Vec<String> {
    brief
        .block
        .iter()
        .map(|line| match line {
            BriefLine::Line(at) => brief.lines[*at].clone(),
            BriefLine::Roll(at) => format!("roll: {}", brief.lines[*at].trim()),
            BriefLine::Flare(at) => format!("flare: {}", brief.lines[*at].trim()),
            BriefLine::Roundtime(at) => format!("roundtime: {}", brief.lines[*at].trim()),
            BriefLine::Cast { at, spell } => format!("{} ({spell})", brief.lines[*at]),
            BriefLine::Damage { damage, then } => format!(
                "  .. {damage} damage!  {}",
                then.map_or("", |at| brief.lines[at].trim())
            ),
            BriefLine::Left { target, state } => format!("  {} is {state}!", target.name),
        })
        .collect()
}

#[test]
fn another_players_kill_is_their_attack_its_rolls_flares_damage_and_the_kill() {
    let briefs = briefs(include_str!("fixtures/another_players_kill.xml"));
    let kill = briefs.last().expect("a fight");
    assert_eq!(kill.attacker, Attacker::Player("Ashryn".to_owned()));
    let told = told(kill);
    assert_eq!(
        told.first().map(String::as_str),
        Some("Ashryn gestures at a brawny gigas shield-maiden."),
        "the attack's own line begins it: {told:#?}"
    );
    assert!(
        told.iter()
            .any(|line| line.starts_with("roll:") && line.contains("CS: +538")),
        "{told:#?}"
    );
    assert!(
        told.iter()
            .filter(|line| line.starts_with("flare:"))
            .count()
            == 2,
        "{told:#?}"
    );
    assert!(
        told.iter()
            .any(|line| line.starts_with("  .. 47 damage!  ")),
        "the damage summed: {told:#?}"
    );
    assert!(
        told.last()
            .is_some_and(|line| line.ends_with(" is KILLED!")),
        "{told:#?}"
    );
    assert!(
        told.len() < kill.lines.len(),
        "briefer than the game: {told:#?}"
    );
}

#[test]
fn the_characters_own_spell_is_its_own() {
    let briefs = briefs(include_str!("fixtures/own_spell.xml"));
    let cast = briefs
        .iter()
        .find(|brief| {
            brief
                .lines
                .iter()
                .any(|line| line.starts_with("You gesture at"))
        })
        .expect("the cast");
    assert_eq!(cast.attacker, Attacker::You);
    let told = told(cast);
    assert!(
        told.iter()
            .any(|line| line.starts_with("You gesture at a spectral")),
        "{told:#?}"
    );
    assert!(
        told.iter()
            .any(|line| line.contains("entangled") || line.contains("caught fast")),
        "its last word on the mastodon: {told:#?}"
    );
}

#[test]
fn a_creatures_swing_at_the_character_is_a_creatures() {
    let briefs = briefs(include_str!("fixtures/creatures_swing.xml"));
    let swing = briefs.last().expect("the swing");
    assert_eq!(swing.attacker, Attacker::Creature);
    let told = told(swing);
    assert!(
        told.iter()
            .any(|line| line.contains("thrusts with a gold-tipped heavy spear at you!")),
        "{told:#?}"
    );
}

#[test]
fn a_chunk_with_no_attack_is_not_told_briefly() {
    let briefs = briefs(
        "<prompt time=\"1\">&gt;</prompt>\nA breeze blows by.\n<prompt time=\"2\">&gt;</prompt>\n",
    );
    assert!(briefs.is_empty(), "{briefs:#?}");
}

/// A blow's line is the fight's last word: a spell wearing off its target
/// after, on a line of its own, does not take its place.
#[test]
fn a_line_of_its_own_about_the_target_takes_no_blows_place() {
    let troll = "<pushBold/>the <a exist=\"123\" noun=\"warrior\">shan warrior</a><popBold/>";
    let wire = format!(
        "<a exist=\"-5\" noun=\"Songz\">Songz</a> attempts to punch {troll}!\n  \
         UAF: 331 vs UDF: 344 = 0.962 * MM: 102 + d100: 50 = 148\n  \
         ... and hit for 52 points of damage!\n  \
         Larynx crushed!  Looks like {troll} won't be getting the last laugh now!\n\
         A {troll} appears dazed and unsure.\n\
         <prompt time=\"1\">&gt;</prompt>\n"
    );
    let briefs = briefs(&wire);
    let said = told(briefs.last().expect("a brief"));
    assert!(
        said.iter()
            .any(|line| line.contains("52 damage!") && line.contains("Larynx crushed")),
        "{said:#?}"
    );
}

/// A chunk is told whole: many blows by the one that killed, nothing loose
/// after it, and a line nothing read is named to be looked at.
#[test]
fn a_chunk_is_told_whole_and_what_is_left_over_is_named() {
    let creature = "a <a exist=\"12\" noun=\"fanatic\">deathsworn fanatic</a>";
    let wire = format!(
        "<a exist=\"-5\" noun=\"Shyvana\">Shyvana</a> gestures at {creature}.\n\
         [SMR result: 285 (Open d100: 82, Bonus: 117)]\n\
         \x20  ... 45 points of damage!\n\
         \x20  Right leg aflame.\n\
         \x20  ... 60 points of damage!\n\
         \x20  Left leg completely charred.\n\
         \x20  ... 55 points of damage!\n\
         \x20  Steam cooks the eye evenly.\n\
         The deep blue glow leaves {creature}.\n\
         {creature} swats a wing and misses wildly.\n\
         The eyes of {creature} momentarily return to normal before going lifeless.\n\
         <prompt time=\"1\">&gt;</prompt>\n"
    );
    let brief = briefs(&wire).remove(0);
    let told = told(&brief).join("\n");
    assert!(told.contains("160 damage"), "{told}");
    assert!(told.contains("Steam cooks"), "{told}");
    assert!(told.contains("KILLED"), "{told}");
    assert!(!told.contains("Right leg"), "{told}");
    assert!(!told.contains("Left leg"), "{told}");
    assert!(!told.contains("lifeless"), "{told}");
    assert!(!told.contains("glow"), "{told}");
    assert_eq!(
        brief.left_over,
        ["a deathsworn fanatic swats a wing and misses wildly."]
    );
}

/// The line of the attack opens the block: an aura's between it and the
/// damage takes no place, and a roundtime is kept apart.
#[test]
fn an_aura_does_not_take_the_attacks_place() {
    let creature = "a <a exist=\"12\" noun=\"skald\">grim gigas skald</a>";
    let wire = format!(
        "You fire a faewood arrow at {creature}!\n\
         A <a exist=\"12\" noun=\"skald\">grim gigas skald's</a> aura absorbs some of the damage!\n\
         \x20 AS: +612 vs DS: +520 with AvD: +32 + d100 roll: +96 = +220\n\
         \x20  ... and hit for 49 points of damage!\n\
         \x20  Strike pierces calf!\n\
         Roundtime: 3 sec.\n\
         <prompt time=\"1\">&gt;</prompt>\n"
    );
    let brief = briefs(&wire).remove(0);
    let told = told(&brief);
    assert_eq!(told[0], "You fire a faewood arrow at a grim gigas skald!");
    let said = told.join("\n");
    assert!(!said.contains("aura"), "{said}");
    assert!(said.contains(".. 49 damage!"), "{said}");
    assert!(said.contains("roundtime: Roundtime: 3 sec."), "{said}");
    assert!(brief.left_over.is_empty(), "{:?}", brief.left_over);
}

/// Light before the shot names the target, and the shot still opens the block.
#[test]
fn bloodstained_light_does_not_take_the_attacks_place() {
    let creature = "a <a exist=\"12\" noun=\"warg\">giant warg</a>";
    let wire = format!(
        "Bloodstained light spills down from the heavens, bathing {creature}'s form!\n\
         <a exist=\"-5\" noun=\"Nisugi\">Nisugi</a> fires a faewood arrow at {creature}!\n\
         \x20 AS: +609 vs DS: +422 with AvD: +38 + d100 roll: +85 = +310\n\
         \x20  ... and hits for 40 points of damage!\n\
         \x20  Nice puncture to the abdomen!\n\
         <prompt time=\"1\">&gt;</prompt>\n"
    );
    let brief = briefs(&wire).remove(0);
    let told = told(&brief);
    assert_eq!(told[0], "Nisugi fires a faewood arrow at a giant warg!");
    assert!(!told.join("\n").contains("Bloodstained"), "{told:?}");
}

/// The line that opens a block may itself state damage: it counts.
#[test]
fn damage_on_the_opening_line_counts() {
    let creature = "a <a exist=\"12\" noun=\"warg\">giant warg</a>";
    let wire = format!(
        "The sickly green miasma around {creature} flares causing 28 points of damage!\n\
         \x20  ... 10 points of damage!\n\
         \x20  Attack removes flesh from surface of left leg.\n\
         <prompt time=\"1\">&gt;</prompt>\n"
    );
    let brief = briefs(&wire).remove(0);
    let said = told(&brief).join("\n");
    assert!(said.contains(".. 38 damage!"), "{said}");
}

/// A word about the target before the shot gives way to the attacker's line,
/// and spiritual malady's total is not counted on top of its blow.
#[test]
fn the_attackers_line_opens_and_a_stated_total_is_not_added() {
    let creature = "a <a exist=\"12\" noun=\"skald\">grim gigas skald</a>";
    let wire = format!(
        "A white glow rushes away from {creature}.\n\
         <a exist=\"-5\" noun=\"Nisugi\">Nisugi</a> fires a faewood arrow at {creature}!\n\
         \x20 AS: +627 vs DS: +486 with AvD: +32 + d100 roll: +58 = +231\n\
         \x20  ... and hits for 55 points of damage!\n\
         \x20  Shot knocks the head back!\n\
         <prompt time=\"1\">&gt;</prompt>\n"
    );
    assert_eq!(
        told(&briefs(&wire).remove(0))[0],
        "Nisugi fires a faewood arrow at a grim gigas skald!"
    );
    let wire = format!(
        "A spiritual malady wracks {creature} causing 18 points of damage!\n\
         \x20  ... 4 points of damage!\n\
         \x20  Surface of right leg etched.\n\
         <prompt time=\"1\">&gt;</prompt>\n"
    );
    let said = told(&briefs(&wire).remove(0)).join("\n");
    assert!(said.contains(".. 4 damage!"), "{said}");
}

/// A spell the reader knows is named on the target's opening line.
#[test]
fn a_spell_is_named_on_its_targets_line() {
    let creature = "a <a exist=\"12\" noun=\"warg\">giant warg</a>";
    let wire = format!(
        "<a exist=\"-5\" noun=\"Dicate\">Dicate</a> gestures at {creature}.\n\
         A sickly, violet haze encompasses {creature}.\n\
         \x20 CS: +510 - TD: +432 + CvA: +19 + d100: +4 == +101\n\
         \x20 Warding failed!\n\
         <prompt time=\"1\">&gt;</prompt>\n"
    );
    assert_eq!(
        told(&briefs(&wire).remove(0))[0],
        "Dicate gestures at a giant warg. (Bane)"
    );
}

/// Each attack is told for its own line, from the reader's facts.
#[test]
fn each_attack_is_told_for_its_own_line() {
    let creature = "a <a exist=\"12\" noun=\"warg\">giant warg</a>";
    let wire = format!(
        "<a exist=\"-5\" noun=\"Nisugi\">Nisugi</a> fires a faewood arrow at {creature}!\n\
         \x20 AS: +609 vs DS: +422 with AvD: +38 + d100 roll: +85 = +310\n\
         \x20  ... and hits for 40 points of damage!\n\
         \x20  Nice puncture to the abdomen!\n\
         <prompt time=\"1\">&gt;</prompt>\n"
    );
    let brief = briefs(&wire).remove(0);
    let told = &brief.told[0];
    assert_eq!(
        told.who.as_ref().map(|who| who.name.as_str()),
        Some("Nisugi")
    );
    assert_eq!(told.doing, "fires at");
    assert_eq!(told.target.as_ref().map(|t| t.exist.as_str()), Some("12"));
    assert_eq!(told.roll, Some((85, 310)));
    assert_eq!(told.damage, 40);
}

/// The arms' line says how the creature was left: that is not said again.
#[test]
fn the_arms_taking_a_creature_down_are_not_told_twice() {
    let creature = "a <a exist=\"12\" noun=\"warg\">giant warg</a>";
    let wire = format!(
        "<a exist=\"-5\" noun=\"Zoleta\">Zoleta</a> gestures at {creature}.
         The arms snatch viciously at {creature} and pin it to the snow!
         <prompt time=\"1\">&gt;</prompt>
"
    );
    let brief = briefs(&wire).remove(0);
    assert!(
        !brief
            .block
            .iter()
            .any(|line| matches!(line, BriefLine::Left { .. })),
        "{:?}",
        told(&brief)
    );
}

/// A spell's line naming its target bare is that target's: each creature
/// keeps its own damage, and the first line says there were others.
#[test]
fn a_target_named_bare_keeps_its_own_damage() {
    let fanatic = "<pushBold/>a <a exist=\"12\" noun=\"fanatic\">deathsworn fanatic</a><popBold/>";
    let sentinel = "<pushBold/>a <a exist=\"13\" noun=\"sentinel\">veiled sentinel</a><popBold/>";
    let wire = format!(
        "<a exist=\"-5\" noun=\"Shyvana\">Shyvana</a> gestures at {fanatic}.\n\
         The ground beneath {fanatic} begins to boil violently!\n\
         Craggy debris explodes from the ground beneath a deathsworn fanatic!\n\
         [SMR result: 214 (Open d100: 27, Bonus: 100)]\n\
         \x20  ... 50 points of damage!\n\
         \x20  Right leg collapses as the bones turn to dust!\n\
         <a exist=\"-5\" noun=\"Shyvana\">Shyvana</a> gestures at {sentinel}.\n\
         The ground beneath {sentinel} begins to boil violently!\n\
         Craggy debris explodes from the ground beneath a veiled sentinel!\n\
         [SMR result: 250 (Open d100: 64, Bonus: 100)]\n\
         \x20  ... 40 points of damage!\n\
         \x20  Blow removes the left hand neatly!\n\
         <prompt time=\"1\">&gt;</prompt>\n"
    );
    let brief = briefs(&wire).remove(0);
    let told = told(&brief).join("\n");
    assert!(told.contains(".. 50 damage!"), "{told}");
    assert!(told.contains(".. 40 damage!"), "{told}");
    assert!(!told.contains("90 damage"), "{told}");
    assert!(told.contains("gestures at a deathsworn fanatic"), "{told}");
    assert!(told.contains("gestures at a veiled sentinel"), "{told}");
    assert!(!told.contains("boil"), "{told}");
    assert_eq!(brief.others, 0, "each has its own line: {told}");
}

/// A chunk that only prepares a spell tells nothing, of whoever prepared it;
/// a chunk that says more is no such chunk.
#[test]
fn a_prep_chunk_tells_nothing() {
    let brief = Brief::of_prep(&[(
        "A haze of black mist gathers around Nisugi as he prepares a spell...",
        &[][..],
    )])
    .expect("a prep");
    assert!(brief.block.is_empty());
    assert_eq!(brief.attacker, Attacker::Player("Nisugi".to_owned()));
    let brief = Brief::of_prep(&[
        (
            "A haze of black mist gathers around you as you prepare Celerity...",
            &[][..],
        ),
        ("Your spell is ready.", &[][..]),
    ])
    .expect("our prep");
    assert_eq!(brief.attacker, Attacker::You);
    assert!(
        Brief::of_prep(&[
            (
                "A haze of black mist gathers around Nisugi as he prepares a spell...",
                &[][..],
            ),
            ("Nisugi just arrived.", &[][..]),
        ])
        .is_none()
    );
}
