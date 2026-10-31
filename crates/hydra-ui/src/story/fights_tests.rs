//! Fights in the story: told briefly or hidden by who attacked, kept or
//! moved as the character chose, in the game's view and in Lich's.

use hydra_protocol::{Frame, Parser};
use hydra_session::Event;
use hydra_session::brief::{Attacker, Brief, BriefLine, Target};
use hydra_session::lich::Mark;
use hydra_session::stream_rules::{COMBAT, SortedLine};

use super::fights::{Fights, Show};
use super::{Shown, Story};

const PROMPT: &str = "<prompt time=\"1\">&gt;</prompt>\n";

/// Another player's kill, as the game said it.
const KILL: [&str; 4] = [
    "Ashryn gestures at a troll.",
    "  CS: +538 - TD: +434 + CvA: -10 + d100: +27 == +121",
    "   ... 47 points of damage!",
    "   The blow shatters the troll's skull.",
];

fn wire() -> String {
    let mut wire = KILL.join("\n");
    wire.push('\n');
    wire.push_str(PROMPT);
    wire
}

/// The game's `wire`, as the session publishes it.
fn game(story: &mut Story, wire: &str) {
    let mut parser = Parser::new();
    for frame in parser.push_bytes(wire.as_bytes()) {
        let prompt = match &frame {
            Frame::Prompt { text, .. } => Some(text.clone()),
            _ => None,
        };
        story.hear(&Event::Frame(Box::new(frame)));
        if let Some(prompt) = prompt {
            story.hear(&Event::Prompt(prompt));
        }
    }
}

fn brief(attacker: Attacker) -> Brief {
    Brief {
        attacker,
        lines: KILL.iter().map(|line| (*line).to_owned()).collect(),
        block: vec![
            BriefLine::Line(0),
            BriefLine::Roll(1),
            BriefLine::Damage {
                damage: 47,
                then: Some(3),
            },
            BriefLine::Left {
                target: Target {
                    exist: "123".to_owned(),
                    noun: "troll".to_owned(),
                    name: "troll".to_owned(),
                },
                state: "KILLED".to_owned(),
            },
        ],
        first: 0,
        others: 0,
    }
}

/// The story's lines as text, a line left out as `[left]`.
fn shown(story: &Story) -> Vec<String> {
    story
        .lines
        .iter()
        .map(|(_, shown)| match shown {
            Shown::Game(runs) | Shown::From(_, runs) => {
                runs.iter().map(|run| run.text.as_str()).collect()
            }
            Shown::Prompt(prompt) => prompt.clone(),
            Shown::Left(_) => "[left]".to_owned(),
            other => format!("{other:?}"),
        })
        .collect()
}

fn told(story: &mut Story, attacker: Attacker) {
    game(story, &wire());
    story.hear(&Event::Brief(Box::new(brief(attacker))));
    story.hear(&Event::ChunkDone);
}

#[test]
fn another_players_fight_is_told_briefly_in_its_lines_place() {
    let mut story = Story::default();
    story.hold_chunks(true);
    told(&mut story, Attacker::Player("Ashryn".to_owned()));
    assert_eq!(
        shown(&story),
        [
            "Ashryn gestures at a troll.",
            "  CS: +538 - TD: +434 + CvA: -10 + d100: +27 == +121",
            "  .. 47 damage!  The blow shatters the troll's skull.",
            "  A troll is KILLED!",
            ">",
        ]
    );
}

#[test]
fn the_characters_own_fight_is_shown_as_it_came() {
    let mut story = Story::default();
    told(&mut story, Attacker::You);
    let mut said: Vec<String> = KILL.iter().map(|line| (*line).to_owned()).collect();
    said.push(">".to_owned());
    assert_eq!(shown(&story), said);
}

#[test]
fn a_hidden_fight_leaves_the_story_and_the_rolls_can_be_left_out() {
    let mut story = Story::default();
    story.fights(
        Fights {
            creatures: Some(Show::Hidden),
            rolls: Some(false),
            ..Fights::default()
        },
        Vec::new(),
    );
    told(&mut story, Attacker::Creature);
    assert_eq!(shown(&story), ["[left]", "[left]", "[left]", "[left]", ">"]);
    told(&mut story, Attacker::Player("Ashryn".to_owned()));
    let briefly = shown(&story);
    assert!(
        !briefly[5..].iter().any(|line| line.contains("CS:")),
        "no rolls: {briefly:#?}"
    );
}

#[test]
fn a_companions_fight_is_shown_as_chosen_for_companions() {
    let mut story = Story::default();
    story.fights(
        Fights {
            companions: Some(Show::Full),
            ..Fights::default()
        },
        vec!["Ashryn".to_owned()],
    );
    told(&mut story, Attacker::Player("Ashryn".to_owned()));
    assert_eq!(shown(&story).len(), KILL.len() + 1);
    assert!(
        !shown(&story)
            .iter()
            .any(|line| line.contains(".. 47 damage!"))
    );
}

#[test]
fn in_lichs_view_a_fight_is_told_once_lich_shows_its_lines() {
    let mut story = Story::default();
    story.hold_chunks(true);
    story.hear(&Event::LichBegun { login: false });
    game(&mut story, &wire());
    story.hear(&Event::Brief(Box::new(brief(Attacker::Player(
        "Ashryn".to_owned(),
    )))));
    story.hear(&Event::ChunkDone);
    assert!(story.lines.is_empty(), "Lich has shown nothing yet");
    let mut parser = Parser::new();
    for frame in parser.push_bytes(wire().as_bytes()) {
        story.hear(&Event::LichShown {
            frame: Box::new(frame),
            mark: Mark::Game,
        });
    }
    assert_eq!(
        shown(&story),
        [
            "Ashryn gestures at a troll.",
            "  CS: +538 - TD: +434 + CvA: -10 + d100: +27 == +121",
            "  .. 47 damage!  The blow shatters the troll's skull.",
            "  A troll is KILLED!",
            ">",
        ]
    );
}

#[test]
fn a_characters_choice_keeps_or_moves_a_fight_but_a_room_in_one_stays() {
    let sorted = |text: &str, kept: bool| SortedLine {
        stream: "main".to_owned(),
        text: text.to_owned(),
        to: COMBAT.to_owned(),
        copy: true,
        kept,
    };
    let mut story = Story::default();
    story.fights(
        Fights {
            keep_fights: Some(false),
            ..Fights::default()
        },
        Vec::new(),
    );
    game(
        &mut story,
        &format!("You flee north!\n[Town Square]\n{PROMPT}"),
    );
    story.hear(&Event::Sorted(vec![
        sorted("You flee north!", false),
        sorted("[Town Square]", true),
    ]));
    let kinds: Vec<bool> = story
        .lines
        .iter()
        .take(2)
        .map(|(_, shown)| matches!(shown, Shown::Game(_)))
        .collect();
    assert_eq!(
        kinds,
        [false, true],
        "moved, and the room kept: {:?}",
        story.lines
    );
}
