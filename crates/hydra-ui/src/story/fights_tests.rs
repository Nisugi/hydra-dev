//! Fights in the story: told briefly or hidden by who attacked, kept or
//! moved as the character chose, in the game's view and in Lich's.

use hydra_protocol::{Frame, Parser};
use hydra_session::Event;
use hydra_session::brief::{Attacker, Brief, BriefLine, Target};
use hydra_session::lich::Mark;
use hydra_session::stream_rules::{COMBAT, SortedLine};

use super::fights::{Fights, Show};
use super::{Shown, Story};
use crate::run::StyledRun;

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
        left_over: Vec::new(),
        shooter: None,
        told: Vec::new(),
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

/// One line says who, the target, the roll, the damage and the crit.
#[test]
fn one_line_says_an_attack_whole() {
    let mut said = brief(Attacker::You);
    said.told = vec![hydra_session::brief::Told {
        who: None,
        ours: true,
        inbound: false,
        doing: "fire at".to_owned(),
        at: None,
        target: Some(Target {
            exist: "123".to_owned(),
            noun: "troll".to_owned(),
            name: "ice troll".to_owned(),
        }),
        roll: Some((76, 466)),
        outcome: Some("hit"),
        damage: 71,
        crit: Some("puncture R8 chest".to_owned()),
        killed: true,
    }];
    let line: String = super::fights::one_line(&said)[0]
        .iter()
        .map(|run| run.text.clone())
        .collect();
    assert_eq!(
        line,
        "You fire at an ice troll: +76 = +466, hit, 71 dmg, puncture R8 chest, KILLED"
    );
}

/// With no attacker to name, One line says what it was and never `You`; a
/// creature's attack on the character says so.
#[test]
fn one_line_says_you_only_of_the_character() {
    let mut said = brief(Attacker::Creature);
    let one = |who, inbound, doing: &str, target| hydra_session::brief::Told {
        who,
        ours: false,
        inbound,
        doing: doing.to_owned(),
        at: None,
        target,
        roll: None,
        outcome: None,
        damage: 8,
        crit: None,
        killed: false,
    };
    said.told = vec![
        one(
            None,
            false,
            "Bleed on",
            Some(Target {
                exist: "123".to_owned(),
                noun: "troll".to_owned(),
                name: "ice troll".to_owned(),
            }),
        ),
        one(
            Some(hydra_model::state::combat::target::Actor {
                id: Some(123),
                noun: Some("troll".to_owned()),
                name: "ice troll".to_owned(),
            }),
            true,
            "attacks",
            None,
        ),
    ];
    let lines: Vec<String> = super::fights::one_line(&said)
        .iter()
        .map(|runs| runs.iter().map(|run| run.text.clone()).collect())
        .collect();
    assert_eq!(
        lines,
        [
            "Bleed on an ice troll: 8 dmg",
            "An ice troll attacks you: 8 dmg"
        ]
    );
}

/// A gesture is told as the spell it cast; any other line has it after.
#[test]
fn a_cast_says_its_spell() {
    let told = |line: &str| {
        let mut block = brief(Attacker::Player("Zoleta".to_owned()));
        block.lines = vec![line.to_owned()];
        block.block = vec![BriefLine::Cast {
            at: 0,
            spell: "Blood Burst".to_owned(),
        }];
        let runs = vec![vec![hydra_ui_run(line)]];
        Fights::default().block(&block, &runs)[0]
            .iter()
            .map(|run| run.text.clone())
            .collect::<String>()
    };
    assert_eq!(
        told("Zoleta gestures at a warg."),
        "Zoleta casts Blood Burst at a warg."
    );
    assert_eq!(
        told("You gesture at a warg."),
        "You cast Blood Burst at a warg."
    );
    assert_eq!(told("A figure appears."), "A figure appears. (Blood Burst)");
}

fn hydra_ui_run(text: &str) -> crate::run::StyledRun {
    crate::run::StyledRun::plain(text)
}

/// The empty lines the game put among a fight's, and after it, go with it.
#[test]
fn a_fight_told_briefly_leaves_no_empty_lines() {
    let mut story = Story::default();
    let wire = format!(
        "{}

{}

{}
{}

{PROMPT}",
        KILL[0], KILL[1], KILL[2], KILL[3]
    );
    game(&mut story, &wire);
    story.hear(&Event::Brief(Box::new(brief(Attacker::Player(
        "Ashryn".to_owned(),
    )))));
    let shown = shown(&story);
    assert!(
        shown.iter().all(|line| !line.trim().is_empty()),
        "{shown:?}"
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

/// The kill's chunk, by `who`, closed by a prompt of the second `time`.
fn kill_at(who: &str, time: u32) -> (String, Brief) {
    let lines = [
        format!("{who} gestures at a troll."),
        "  CS: +538 - TD: +434 + CvA: -10 + d100: +27 == +121".to_owned(),
        "   ... 47 points of damage!".to_owned(),
        "   The blow shatters the troll's skull.".to_owned(),
    ];
    let wire = format!(
        "{}\n<prompt time=\"{time}\">&gt;</prompt>\n",
        lines.join("\n")
    );
    let mut brief = brief(Attacker::Player(who.to_owned()));
    brief.lines = lines.to_vec();
    (wire, brief)
}

fn lich_shows(story: &mut Story, wire: &str) {
    let mut parser = Parser::new();
    for frame in parser.push_bytes(wire.as_bytes()) {
        story.hear(&Event::LichShown {
            frame: Box::new(frame),
            mark: Mark::Game,
        });
    }
}

/// Lich runs whole chunks behind the game, each fight named apart: every
/// one is told when its lines come, however many of Lich's prompts came
/// before them.
#[test]
fn in_lichs_view_a_fight_waits_however_far_behind_lich_runs() {
    let mut story = Story::default();
    story.hold_chunks(true);
    story.hear(&Event::LichBegun { login: false });
    let chunks: Vec<_> = (0..8)
        .map(|at| kill_at(&format!("Player{at}"), 100 + at))
        .collect();
    let mut shown_by_lich = 0;
    for (at, (wire, told)) in chunks.iter().enumerate() {
        game(&mut story, wire);
        story.hear(&Event::Brief(Box::new(told.clone())));
        story.hear(&Event::ChunkDone);
        // Five chunks behind.
        if at >= 5 {
            lich_shows(&mut story, &chunks[shown_by_lich].0);
            shown_by_lich += 1;
        }
    }
    while shown_by_lich < chunks.len() {
        lich_shows(&mut story, &chunks[shown_by_lich].0);
        shown_by_lich += 1;
    }
    let shown = shown(&story);
    assert_eq!(
        shown
            .iter()
            .filter(|line| line.contains("47 damage!"))
            .count(),
        chunks.len(),
        "{shown:#?}"
    );
    assert!(story.awaited_briefs.is_empty());
}

/// A fight whose lines a script took waits out the second it was said in,
/// and is let go at the first prompt of a later one.
#[test]
fn in_lichs_view_a_fight_is_let_go_at_a_prompt_of_a_later_second() {
    let mut story = Story::default();
    story.hold_chunks(true);
    story.hear(&Event::LichBegun { login: false });
    let (wire, told) = kill_at("Ashryn", 100);
    game(&mut story, &wire);
    story.hear(&Event::Brief(Box::new(told)));
    lich_shows(&mut story, "<prompt time=\"100\">&gt;</prompt>\n");
    assert_eq!(story.awaited_briefs.len(), 1, "the same second");
    lich_shows(&mut story, "<prompt time=\"101\">&gt;</prompt>\n");
    assert!(story.awaited_briefs.is_empty(), "a later second");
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

/// The mark a creature's tag is made from, for the tests.
const VEN: hydra_model::targetid::Mark = hydra_model::targetid::Mark {
    unique: 'V',
    random: ['E', 'N', 'X'],
};

/// A line linking creature 123, in a story showing tags.
fn tagged_story() -> Story {
    let mut story = Story::default();
    story.creature_tags(Some(hydra_model::targetid::Style::default()));
    story.hear(&Event::CreatureMark {
        exist: "123".to_owned(),
        mark: VEN,
    });
    game(
        &mut story,
        "You see <a exist=\"123\" noun=\"troll\">a troll</a> here.\n",
    );
    story
}

/// The first line of `story`, as drawn.
fn first_line(story: &Story) -> String {
    story
        .lines
        .iter()
        .find_map(|(_, shown)| match shown {
            Shown::Game(runs) => Some(super::plain(runs)),
            _ => None,
        })
        .expect("a line")
}

/// A creature's name in the story has its tag after it, as a run of its
/// own, and the link is left whole.
#[test]
fn a_creature_in_the_story_has_its_tag() {
    let story = tagged_story();
    let tag = hydra_model::targetid::tag(VEN, hydra_model::targetid::Style::default(), None);
    assert_eq!(first_line(&story), format!("You see a troll ({tag}) here."));
}

/// With `.targetid` off the line is as the game said it.
#[test]
fn no_tag_is_written_with_tags_off() {
    let mut story = tagged_story();
    story.creature_tags(None);
    game(
        &mut story,
        "Then <a exist=\"123\" noun=\"troll\">a troll</a> left.\n",
    );
    assert!(story.lines.iter().any(|(_, shown)| matches!(
        shown,
        Shown::Game(runs) if super::plain(runs) == "Then a troll left."
    )));
}

/// A script's tag on Lich's copy does not keep a fight from being told.
#[test]
fn a_fight_a_script_tagged_is_still_told() {
    let mut story = Story::default();
    story.fights(Fights::default(), Vec::new());
    let tagged = wire().replace("a troll", "a troll (VEN)");
    story.hear(&Event::LichBegun { login: false });
    game(&mut story, &wire());
    lich_shows(&mut story, &tagged);
    story.hear(&Event::Brief(Box::new(brief(Attacker::Player(
        "Ashryn".to_owned(),
    )))));
    assert!(story.lines.iter().any(|(_, shown)| matches!(
        shown,
        Shown::Game(runs) if super::plain(runs).contains("47 damage!")
    )));
}

/// A shot from hiding known to be a companion's says whose, in the line's
/// own words.
#[test]
fn a_known_shooter_is_named_on_the_first_line() {
    let mut said = brief(Attacker::Player("Nisugi".to_owned()));
    said.block = vec![BriefLine::Line(0)];
    said.first = 0;
    said.shooter = Some("Nisugi".to_owned());
    let lines = vec![vec![StyledRun::plain(
        "A faewood arrow flies out of the shadows toward a troll!",
    )]];
    let block = Fights::default().block(&said, &lines);
    assert_eq!(
        block[0][0].text,
        "Nisugi fires a faewood arrow from hiding at a troll!"
    );
}
