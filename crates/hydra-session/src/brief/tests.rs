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
        Some(
            "Ashryn traces a sign that contorts in the air while she forcefully incants a dark \
             invocation..."
        ),
        "a line before the attack's is kept: {told:#?}"
    );
    assert_eq!(
        told.get(1).map(String::as_str),
        Some("Ashryn gestures at a brawny gigas shield-maiden."),
        "{told:#?}"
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
