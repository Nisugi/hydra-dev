//! Probe: every fight of a recording told briefly, against what its lines
//! and the combat reader say. `brief_probe <file> [--show] [--audit]`;
//! `--audit` writes a tab-separated row for each thing worth a look.
#![allow(
    clippy::all,
    clippy::pedantic,
    clippy::unwrap_used,
    clippy::expect_used,
    missing_docs
)]
use hydra_model::GameState;
use hydra_protocol::Parser;
use hydra_session::brief::{Attacker, BriefLine};
use hydra_session::player_log::feed::{Chunk, Feed};

fn damage_of(line: &str) -> Option<u32> {
    let t = line.trim_start();
    let t = t.strip_prefix("... ")?;
    t.split(' ')
        .next()?
        .parse()
        .ok()
        .filter(|_| t.contains("point"))
}

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let show = std::env::args().any(|a| a == "--show");
    let audit = std::env::args().any(|a| a == "--audit");
    let bytes = std::fs::read(&path).unwrap();
    let mut parser = Parser::new();
    let mut state = GameState::default();
    let mut feed = Feed::new(None, Default::default(), Default::default());
    let (mut chunks, mut briefs, mut you, mut player, mut creature) = (0, 0, 0, 0, 0);
    let (mut off_lines, mut off_reader, mut nameless, mut no_brief_dmg, mut long) = (0, 0, 0, 0, 0);
    for frame in parser.push_bytes(&bytes).into_iter().chain(parser.finish()) {
        feed.frame(&frame);
        if !state.apply(&frame) {
            continue;
        }
        chunks += 1;
        let facts = state.combat_mut().take_facts();
        let marks: Vec<_> = facts.iter().flat_map(|f| f.marks.iter().cloned()).collect();
        let brief = feed.brief(&facts);
        let held = feed_lines_damage(&brief);
        let reader: u32 = facts
            .iter()
            .flat_map(|f| f.events.iter())
            .map(|e| e.total_damage())
            .sum();
        if let Some(brief) = &brief {
            briefs += 1;
            match brief.attacker {
                Attacker::You => you += 1,
                Attacker::Player(_) => player += 1,
                _ => creature += 1,
            }
            let said: u32 = brief
                .block
                .iter()
                .map(|l| match l {
                    BriefLine::Damage { damage, .. } => *damage,
                    _ => 0,
                })
                .sum();

            let first = &brief.lines[match brief.block.get(brief.first) {
                Some(BriefLine::Line(at) | BriefLine::Cast { at, .. }) => *at,
                _ => 0,
            }];
            let unnamed = said > 0 && !first.contains(" at ");
            if unnamed {
                nameless += 1;
            }
            if brief.block.len() > brief.lines.len() {
                long += 1;
            }
            let a = said != held;
            let b = said != reader;
            if a {
                off_lines += 1;
            }
            if b {
                off_reader += 1;
            }
            if audit {
                audit_rows(chunks, brief, said, reader);
            }
            if show {
                println!(
                    "--- chunk {chunks} {:?} brief={said} lines={held} reader={reader} others={}",
                    brief.attacker, brief.others
                );
                for l in &brief.lines {
                    println!("  | {l}");
                }
                for l in &brief.left_over {
                    println!("  L {l}");
                }
                for l in &brief.block {
                    println!("  > {l:?}");
                }
                for e in facts.iter().flat_map(|f| f.events.iter()) {
                    println!(
                        "  r {} -> {:?} dmg {}",
                        e.name,
                        e.target.id(),
                        e.total_damage()
                    );
                }
            }
        } else if reader > 0 {
            no_brief_dmg += 1;
        }
        feed.close(
            Chunk {
                fighting: hydra_session::stream_rules::fought(&facts),
                hostile: false,
                looted: false,
                ours: hydra_session::stream_rules::ours(&facts),
            },
            &marks,
        );
    }
    println!(
        "{path}\n chunks {chunks} briefs {briefs} (you {you}, player {player}, creature {creature})"
    );
    println!(
        " brief != lines {off_lines}; brief != reader {off_reader}; first line names no target {nameless}; block longer than lines {long}; reader damage with no brief {no_brief_dmg}"
    );
}

/// A line's wording, its numbers gone, to count alike lines together.
fn wording(line: &str) -> String {
    let plain: String = line
        .trim()
        .chars()
        .map(|c| if c.is_ascii_digit() { '#' } else { c })
        .collect();
    plain.chars().take(200).collect()
}

fn audit_rows(chunk: u32, brief: &hydra_session::brief::Brief, said: u32, reader: u32) {
    let kept: Vec<usize> = brief
        .block
        .iter()
        .filter_map(|l| match l {
            BriefLine::Line(at)
            | BriefLine::Roll(at)
            | BriefLine::Flare(at)
            | BriefLine::Roundtime(at) => Some(*at),
            BriefLine::Damage { then, .. } => *then,
            BriefLine::Cast { at, .. } => Some(*at),
            BriefLine::Left { .. } => None,
        })
        .collect();
    let who = match &brief.attacker {
        Attacker::You => "you",
        Attacker::Player(_) => "player",
        Attacker::Creature => "creature",
    };
    let defs = hydra_model::state::combat::defs::defs();
    let attack = |t: &str| {
        t.contains(" gestures at ")
            || t.starts_with("You gesture at ")
            || defs.any_match("attack", t)
    };
    // A later attack in a chunk may merge into the first; lost is an attack
    // when nothing at all is told of the chunk.
    for (at, line) in brief.lines.iter().enumerate() {
        if attack(line) && !kept.contains(&at) && brief.told.is_empty() && reader > 0 {
            println!("lost_attack	{who}	{chunk}	{}", wording(line));
        }
    }
    let opener = brief.block.iter().find_map(|l| match l {
        BriefLine::Line(at) | BriefLine::Cast { at, .. } => Some(*at),
        _ => None,
    });
    if let Some(at) = opener {
        let line = &brief.lines[at];
        let opens = attack(line)
            || defs.any_match("flare", line)
            || defs.any_match("outcome", line)
            || line.contains(" arrow after arrow ");
        if at != 0 && !opens {
            println!("odd_opener	{who}	{chunk}	{}", wording(&brief.lines[at]));
        }
    }
    if said != reader {
        println!("damage_off	{who}	{chunk}	brief {said} reader {reader}");
    }
    let told: u32 = brief.told.iter().map(|t| t.damage).sum();
    if told != reader {
        println!("oneline_damage	{who}	{chunk}	told {told} reader {reader}");
    }
    if brief.told.is_empty() && reader > 0 {
        println!(
            "oneline_empty	{who}	{chunk}	{}",
            wording(brief.lines.first().map_or("", String::as_str))
        );
    }
    if brief.told.len() > brief.lines.len() {
        println!(
            "oneline_longer	{who}	{chunk}	{} for {}",
            brief.told.len(),
            brief.lines.len()
        );
    }
    for t in &brief.told {
        let doing = t.doing.as_str();
        println!("oneline_doing	{who}	{chunk}	{doing}");
        if t.target.is_none()
            && t.at.is_none()
            && !t.inbound
            && !doing.contains("thorns")
            && doing != "Damage:"
        {
            println!("oneline_no_target	{who}	{chunk}	{doing}");
        }
        // A gesture with nothing after it is all the game showed.
        let bare_gesture =
            (doing.starts_with("cast") && !doing.contains("Grasp")) && t.roll.is_none();
        if t.roll.is_none() && t.damage == 0 && t.outcome.is_none() && !bare_gesture && !t.killed {
            println!("oneline_says_nothing	{who}	{chunk}	{doing}");
        }
        if t.ours && who != "you" {
            println!("oneline_you_in_others	{who}	{chunk}	{doing}");
        }
    }
    for line in &brief.left_over {
        println!("left_over	{who}	{chunk}	{}", wording(line));
    }
}

fn feed_lines_damage(brief: &Option<hydra_session::brief::Brief>) -> u32 {
    brief
        .iter()
        .flat_map(|b| b.lines.iter())
        .filter_map(|l| damage_of(l))
        .sum()
}
