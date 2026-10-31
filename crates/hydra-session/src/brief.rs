//! A fight's chunk told briefly: who attacked, then for each target what
//! it took and how it was left, in the place of every line the game said.
//!
//! The block is the attack's first line, then for each target its rolls
//! and its flares, the damage it took on the line that ended it (`  .. 45
//! damage!  The blow shatters ...`), and its state after (`A troll is
//! KILLED!`). Lines are given to a target as the game names it: a line that
//! links a creature other than the attacker turns to it, and what the game
//! indents after it -- what each blow did -- is its until another is named.
//! A line before the first that names a target is kept as it is, before
//! the block.
//!
//! The combat reader says who attacked ([`Attacker`]) and who died: a
//! killing blow, or a death the room confirmed; the bestiary knows a
//! creature's death message. The rest is read off the lines as the game
//! words them. A frontend chooses for each kind of attacker whether the
//! story shows the game's lines, the block, or neither, and whether a block
//! shows its rolls and its flares; the combat stream always has the game's
//! lines.

use std::sync::OnceLock;

use hydra_model::state::combat::event::EventTarget;
use hydra_model::state::combat::{ChunkFacts, Fact};
use regex::Regex;

use crate::player_log::{Does, LogLink};

/// Who made a fight's attacks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Attacker {
    /// The character.
    You,
    /// Another player, by the name the game gave: one of Hydra's own
    /// characters, or anyone else.
    Player(String),
    /// A creature, or a lasting effect no cast owns.
    Creature,
}

/// One creature a block tells of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    /// Its id, as the game's links carry it.
    pub exist: String,
    /// Its noun.
    pub noun: String,
    /// Its name, as the combat reader has it.
    pub name: String,
}

/// One line of a block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BriefLine {
    /// One of the chunk's lines as it was, by its place among
    /// [`Brief::lines`].
    Line(usize),
    /// A roll's line, shown when the rolls are.
    Roll(usize),
    /// A flare's line, shown when the flares are.
    Flare(usize),
    /// The damage a target took, before the line its turn ended on, if
    /// any: `  .. 45 damage!  ` and that line.
    Damage {
        /// The points.
        damage: u32,
        /// The line, by its place among [`Brief::lines`].
        then: Option<usize>,
    },
    /// How a target was left: `  A troll is stunned, knocked down!`.
    Left {
        /// The creature.
        target: Target,
        /// What it is, in words; `KILLED` when it died.
        state: String,
    },
}

/// A fight's chunk told briefly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Brief {
    /// Who attacked.
    pub attacker: Attacker,
    /// The chunk's main lines it stands for, by their text, in order: every
    /// one with words, those kept and those left out.
    pub lines: Vec<String>,
    /// The block, in the lines' place.
    pub block: Vec<BriefLine>,
    /// The attack's first line, by its place in [`Brief::block`].
    pub first: usize,
    /// How many targets beside the first the attack reached: the first
    /// line says `and 2 others.` when there were more than one.
    pub others: usize,
}

impl Brief {
    /// The chunk's `lines` (each with its links), of a fight `facts` tell
    /// of, told briefly; `None` when the reader found no attack in it, or
    /// nothing to tell.
    #[must_use]
    pub fn of(lines: &[(&str, &[LogLink])], facts: &[ChunkFacts]) -> Option<Self> {
        let attacker = attacker(facts)?;
        let attacker_id = facts
            .iter()
            .flat_map(|chunk| chunk.events.iter())
            .find_map(|event| event.attacker.as_ref().and_then(|actor| actor.id));
        let dead = dead(facts);
        let names = names(facts);
        // A creature the attacks were aimed at, never the attacker, nor a
        // thing such as the weapon that flared.
        let creature_in = |links: &[LogLink]| {
            links.iter().find_map(|link| match &link.does {
                Does::Object { exist, noun, .. }
                    if names.iter().any(|(id, _)| id == exist)
                        && attacker_id.is_none_or(|attacker| exist.parse() != Ok(attacker)) =>
                {
                    Some((exist.clone(), noun.clone()))
                }
                _ => None,
            })
        };
        // The block begins at the line that names a target, or failing
        // one -- a creature's attack on the character -- the first that
        // names anyone.
        let start = lines
            .iter()
            .position(|(_, links)| creature_in(links).is_some())
            .or_else(|| {
                lines.iter().position(|(_, links)| {
                    links
                        .iter()
                        .any(|link| matches!(link.does, Does::Object { .. }))
                })
            })
            .unwrap_or(0);
        let mut builder = Builder::default();
        // The attack's first line may name its target.
        if let Some((exist, noun)) = creature_in(lines.get(start)?.1) {
            builder.turn_to(&exist, &noun, start, false);
        }
        for (at, (text, links)) in lines.iter().enumerate().skip(start + 1) {
            builder.line(at, text, creature_in(links));
        }
        let mut block: Vec<BriefLine> = (0..start).map(BriefLine::Line).collect();
        block.push(BriefLine::Line(start));
        let first = lines[start].0;
        for turn in &builder.turns {
            block.extend(turn.rolls.iter().copied().map(BriefLine::Roll));
            block.extend(turn.flares.iter().copied().map(BriefLine::Flare));
            let mut said: Vec<usize> = if turn.aimed.is_empty() {
                turn.last
                    .filter(|at| lines[*at].0 != first)
                    .into_iter()
                    .collect()
            } else {
                let mut aimed = turn.aimed.clone();
                aimed.dedup_by(|a, b| lines[*a].0 == lines[*b].0);
                aimed
            };
            said.retain(|at| *at != start);
            let mut said = said.into_iter();
            if turn.damage > 0 {
                block.push(BriefLine::Damage {
                    damage: turn.damage,
                    then: said.next(),
                });
            }
            let shown: Vec<usize> = said.collect();
            let told_down = shown.iter().any(|at| {
                let text = lines[*at].0;
                tells_down(text)
            });
            block.extend(shown.into_iter().map(BriefLine::Line));
            let Some(exist) = &turn.exist else {
                continue;
            };
            if let Some(state) = turn.left(&dead, told_down) {
                block.push(BriefLine::Left {
                    target: Target {
                        exist: exist.clone(),
                        noun: turn.noun.clone(),
                        name: names
                            .iter()
                            .find(|(id, _)| id == exist)
                            .map_or_else(|| turn.noun.clone(), |(_, name)| name.clone()),
                    },
                    state,
                });
            }
        }
        block.extend(builder.bounty.map(BriefLine::Line));
        let targets = builder
            .turns
            .iter()
            .filter(|turn| turn.exist.is_some())
            .count();
        Some(Self {
            attacker,
            lines: lines.iter().map(|(text, _)| (*text).to_owned()).collect(),
            block,
            first: start,
            others: targets.saturating_sub(1),
        })
    }
}

/// Who made the attacks `facts` tell of: the character, when any is its
/// own; else another player who made one; else a creature. `None` when
/// there was no attack.
fn attacker(facts: &[ChunkFacts]) -> Option<Attacker> {
    let events: Vec<_> = facts.iter().flat_map(|chunk| chunk.events.iter()).collect();
    if events.is_empty() {
        return None;
    }
    if events.iter().any(|event| event.is_ours()) {
        return Some(Attacker::You);
    }
    let player = events.iter().find_map(|event| {
        event
            .attacker
            .as_ref()
            .filter(|actor| actor.is_player() || event.foreign_caster)
            .filter(|_| !event.inbound)
    });
    Some(player.map_or(Attacker::Creature, |actor| {
        Attacker::Player(actor.name.clone())
    }))
}

/// The creatures `facts` say died, by id.
fn dead(facts: &[ChunkFacts]) -> Vec<String> {
    let mut dead = Vec::new();
    for chunk in facts {
        for event in &chunk.events {
            if event
                .all_hits()
                .any(|hit| hit.crit.as_ref().is_some_and(|crit| crit.fatal))
                && let Some(id) = event.target.id()
            {
                dead.push(id.to_string());
            }
        }
        for fact in &chunk.facts {
            if let Fact::Dead { creature } = fact
                && let Some(id) = creature.id
            {
                dead.push(id.to_string());
            }
        }
    }
    dead
}

/// The creatures `facts` name as targets, by id, with their names.
fn names(facts: &[ChunkFacts]) -> Vec<(String, String)> {
    facts
        .iter()
        .flat_map(|chunk| chunk.events.iter())
        .filter_map(|event| match &event.target {
            EventTarget::Creature(actor) => actor.id.map(|id| (id.to_string(), actor.name.clone())),
            _ => None,
        })
        .collect()
}

/// What a target took in a chunk, line by line.
#[derive(Debug, Default)]
struct Turn {
    /// The creature, by id; `None` for the turn before any is named.
    exist: Option<String>,
    noun: String,
    damage: u32,
    rolls: Vec<usize>,
    flares: Vec<usize>,
    /// The last line said of it.
    last: Option<usize>,
    /// Lines of a blow to a part of it.
    aimed: Vec<usize>,
    states: Vec<String>,
}

impl Turn {
    /// How its creature was left, in words: `KILLED` when `dead` names it
    /// or a line said so; else its states, unless a line said it was put
    /// down (`told_down`); `None` with nothing to say.
    fn left(&self, dead: &[String], told_down: bool) -> Option<String> {
        let exist = self.exist.as_ref()?;
        if dead.contains(exist) || self.states.iter().any(|state| state == "dead") {
            return Some("KILLED".to_owned());
        }
        if self.states.is_empty() || told_down {
            return None;
        }
        let mut states: Vec<&str> = Vec::new();
        for state in &self.states {
            let word = if state == "knockdown" {
                "knocked down"
            } else {
                state.as_str()
            };
            if !states.contains(&word) {
                states.push(word);
            }
        }
        Some(states.join(", "))
    }
}

/// A chunk's lines given to the targets they tell of.
#[derive(Debug, Default)]
struct Builder {
    turns: Vec<Turn>,
    /// The turn under way, by its place in `turns`.
    at: Option<usize>,
    /// Rolls read before a target was named, given to the next.
    rolls: Vec<usize>,
    bounty: Option<usize>,
}

impl Builder {
    /// The turn under way, one begun for no one when none is.
    fn turn(&mut self) -> &mut Turn {
        let at = *self.at.get_or_insert_with(|| {
            self.turns.push(Turn::default());
            self.turns.len() - 1
        });
        &mut self.turns[at]
    }

    /// The creature `exist`, of `noun`, named on line `at`: its turn, one
    /// begun when it has none; the line its last said unless it `flared`.
    fn turn_to(&mut self, exist: &str, noun: &str, at: usize, flared: bool) {
        let found = self
            .turns
            .iter()
            .position(|turn| turn.exist.as_deref() == Some(exist));
        let index = found.unwrap_or_else(|| {
            self.turns.push(Turn {
                exist: Some(exist.to_owned()),
                noun: noun.to_owned(),
                ..Turn::default()
            });
            self.turns.len() - 1
        });
        self.at = Some(index);
        let rolls = std::mem::take(&mut self.rolls);
        let turn = &mut self.turns[index];
        turn.rolls.extend(rolls);
        if flared {
            turn.flares.push(at);
        } else {
            turn.last = Some(at);
        }
    }

    /// Line `at`, `text`, which links the creature `named` if any.
    fn line(&mut self, at: usize, text: &str, named: Option<(String, String)>) {
        if text.trim().is_empty() || text.starts_with("Cast Roundtime") {
            return;
        }
        if bounty_in(text) {
            self.bounty = Some(at);
            return;
        }
        let states = states_in(text);
        if let Some(damage) = damage_in(text) {
            self.give_rolls();
            let turn = self.turn();
            turn.damage = turn.damage.saturating_add(damage);
            turn.states.extend(states);
            return;
        }
        if let Some((exist, noun)) = named {
            let died = dies(&noun, text);
            self.turn_to(&exist, &noun, at, text.contains("**"));
            self.turn().states.extend(states);
            if died {
                self.turn().states.push("dead".to_owned());
            }
            if aimed(text) {
                self.turn().aimed.push(at);
            }
            return;
        }
        if text.contains("**") {
            self.give_rolls();
            self.turn().flares.push(at);
        } else if rolls_in(text) {
            self.give_rolls();
            self.rolls.push(at);
        } else if text.starts_with(char::is_whitespace) && !passed_over(text) {
            // The game indents what a blow did; a line of its own that
            // names no one -- a spell wearing off -- is no target's word.
            self.turn().last = Some(at);
            self.turn().states.extend(states);
        } else {
            self.turn().states.extend(states);
        }
        if aimed(text) {
            self.turn().aimed.push(at);
        }
    }

    /// The rolls read since a target was named, given to the one under
    /// way, when there is one.
    fn give_rolls(&mut self) {
        if self.at.is_some() && !self.rolls.is_empty() {
            let rolls = std::mem::take(&mut self.rolls);
            self.turn().rolls.extend(rolls);
        }
    }
}

/// Whether `text` is a death message of the creature `noun` names, as the
/// bestiary has them.
fn dies(noun: &str, text: &str) -> bool {
    use hydra_model::state::creature::{self, MessageKind};
    creature::by_noun(noun).into_iter().any(|creature| {
        hydra_model::state::creature_message::classify(creature, text, &[MessageKind::Death])
            .is_some()
    })
}

/// A pattern of Hydra's own, compiled once into `cell`; one that does not
/// compile finds nothing.
fn pattern(cell: &'static OnceLock<Option<Regex>>, pattern: &str) -> Option<&'static Regex> {
    cell.get_or_init(|| hydra_model::pattern::compile(pattern).ok())
        .as_ref()
}

/// Whether the pattern in `cell` finds `text`.
fn finds(cell: &'static OnceLock<Option<Regex>>, written: &str, text: &str) -> bool {
    pattern(cell, written).is_some_and(|found| found.is_match(text))
}

/// The damage a line states: `... and hits for 45 points of damage!`.
fn damage_in(text: &str) -> Option<u32> {
    static DAMAGE: OnceLock<Option<Regex>> = OnceLock::new();
    pattern(&DAMAGE, r"(?i)(\d+) (?:points? of )?damage")?
        .captures(text)?
        .get(1)?
        .as_str()
        .parse()
        .ok()
}

/// Whether a line is one of rolls.
fn rolls_in(text: &str) -> bool {
    static ROLLS: OnceLock<Option<Regex>> = OnceLock::new();
    finds(&ROLLS, r"CS:|AS:|UAF:|d100", text)
}

/// Whether a line is a bounty's word on a kill.
fn bounty_in(text: &str) -> bool {
    static BOUNTY: OnceLock<Option<Regex>> = OnceLock::new();
    finds(
        &BOUNTY,
        r"You succeeded in your task|kills? remaining",
        text,
    )
}

/// Whether a line is one that is never a target's last word.
fn passed_over(text: &str) -> bool {
    static PASSED: OnceLock<Option<Regex>> = OnceLock::new();
    finds(
        &PASSED,
        r"Roundtime|Forcing stance down|appears to gain succour|comdemnation lifts|Feeling nervous yet|A hit|Warding failed|breaks into tiny fragments|gain succor|^\s*You |(?:arrow|bolt) sticks|lands solidly in|fragrant haze",
        text,
    )
}

/// Whether a line tells a target was put down, so its state need not be
/// said again.
fn tells_down(text: &str) -> bool {
    static DOWN: OnceLock<Option<Regex>> = OnceLock::new();
    finds(
        &DOWN,
        r"knocked|webbing|buffeted|stunned|to the (?:ground|floor)",
        text,
    )
}

/// Whether a line tells of a blow to a part of the body, the line a
/// target's turn is best told by.
fn aimed(text: &str) -> bool {
    static PART: OnceLock<Option<Regex>> = OnceLock::new();
    static NOT: OnceLock<Option<Regex>> = OnceLock::new();
    finds(
        &PART,
        r"(?i)head|neck|eye|left hand|right hand|left leg|right leg|finger|solar plexus|elbow|abdomen|chest|skull|heart|back|brain|jugular|stomach|nose|forearm|knee|sliced open",
        text,
    ) && !finds(
        &NOT,
        r"(?i)(?:arrow|bolt) sticks|lands solidly in|cutting invisible runes",
        text,
    )
}

/// The states a line puts its target in, by name.
fn states_in(text: &str) -> Vec<String> {
    static STATES: OnceLock<Vec<(&'static str, Regex)>> = OnceLock::new();
    STATES
        .get_or_init(|| {
            [
                ("stunned", r"stunned|strength of holy incantation"),
                (
                    "frozen",
                    r"freezes|encased in a thick block of ice|stops all movement",
                ),
                (
                    "knockdown",
                    r"falls over|(?:dragged|knocked|down|flattening itself) to the (?:\w+)|collapses on",
                ),
                ("sympathized", r"eyes begin to glow (?:purple|dark)"),
                ("pinned", r"pins? (?:.*) to the"),
                ("webbed", r"ensnared in thick strands of webbing"),
                ("buffeted", r"buffeted by"),
                (
                    "dead",
                    r"tries to crawl away on the (?:ground|floor) but|rolls over on the (?:ground|floor) and goes still|body falls to the (?:ground|floor) as it is consumed by ethereal flame|(?:collapses|crashes) to the (?:ground|floor)|grows dim as s?he falls to the (?:ground|floor)|falls to the (?:ground|floor) motionless|lets out a ragged gasp before collapsing",
                ),
            ]
            .into_iter()
            .filter_map(|(name, written)| {
                hydra_model::pattern::compile(written)
                    .ok()
                    .map(|found| (name, found))
            })
            .collect()
        })
        .iter()
        .filter(|(_, found)| found.is_match(text))
        .map(|(name, _)| (*name).to_owned())
        .collect()
}

#[cfg(test)]
mod tests;
