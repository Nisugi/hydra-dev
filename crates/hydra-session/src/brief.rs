//! A fight's chunk told briefly: who attacked, then for each target what
//! it took and how it was left, in the place of every line the game said.
//!
//! The block is the attack's first line, then for each target the line of
//! its own that opens its telling, when it is not that one: the first to
//! name it, or a later gesture at it. Then its rolls and its
//! flares, the damage it took on the line that ended it (`  .. 45
//! damage!  The blow shatters ...`), and its state after (`A troll is
//! KILLED!`). Lines are given to a target as the game names it: a line that
//! links a creature other than the attacker turns to it, and what the game
//! indents after it -- what each blow did -- is its until another is named.
//! A chunk is told whole: a line not in the block is gone from the story,
//! and one nothing here read is named in [`Brief::left_over`], to be looked
//! at. A target's many blows are told by one: the last when it died, the
//! first when it did not.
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
use hydra_model::state::combat::outcome::OutcomeKind;
use hydra_model::state::combat::target::Actor;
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
    /// A target's opening line and the spell that struck it, by name:
    /// `Dicate casts Divine Wrath at a troll.`.
    Cast {
        /// The line, by its place among [`Brief::lines`].
        at: usize,
        /// The spell's name.
        spell: String,
    },
    /// A roundtime's line, shown when the roundtimes are.
    Roundtime(usize),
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

/// One attack on one target, told on a line of its own from the combat
/// reader's facts: `You fire at a troll: +76 = +466, hit, 71 dmg, puncture
/// R8 chest`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    /// Who attacked; `None` the character.
    pub who: Option<Actor>,
    /// What they did, up to the target: `fires at`, `casts Bane at`.
    pub doing: String,
    /// The creature; `None` when the attack names none.
    pub target: Option<Target>,
    /// The die and the endroll.
    pub roll: Option<(i64, i64)>,
    /// How it resolved, when that is more than the damage says.
    pub outcome: Option<&'static str>,
    /// The damage it did.
    pub damage: u32,
    /// Its worst crit: `puncture R8 chest`.
    pub crit: Option<String>,
    /// It killed the target.
    pub killed: bool,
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
    /// How many targets the attack reached that have no line of their own
    /// to name them: the first line says `and 2 others.`.
    pub others: usize,
    /// The lines the block left out that nothing here read as part of the
    /// fight, by their text.
    pub left_over: Vec<String>,
    /// Each attack on each target, for a fight told in one line each.
    pub told: Vec<Told>,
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
        // A line may name a target with no link, `...beneath a troll!`: the
        // one under way when it is that, else the first of that name.
        let named_in = |text: &str, links: &[LogLink], under_way: Option<&str>| {
            creature_in(links).or_else(|| {
                let bare =
                    |name: &str| !text.starts_with(char::is_whitespace) && text.contains(name);
                names
                    .iter()
                    .find(|(id, name)| under_way == Some(id.as_str()) && bare(name))
                    .or_else(|| names.iter().find(|(_, name)| bare(name)))
                    .map(|(id, name)| {
                        let noun = name.rsplit(' ').next().unwrap_or(name);
                        (id.clone(), noun.to_owned())
                    })
            })
        };
        // The block begins at the line that names a target, or failing
        // one -- a creature's attack on the character -- the first that
        // names anyone.
        let start = lines
            .iter()
            .position(|(text, links)| {
                !beside_the_attack(text) && named_in(text, links, None).is_some()
            })
            .or_else(|| {
                lines.iter().position(|(_, links)| {
                    links
                        .iter()
                        .any(|link| matches!(link.does, Does::Object { .. }))
                })
            })
            .unwrap_or(0);
        let mut builder = Builder {
            attacker: match &attacker {
                Attacker::Player(name) => Some(name.clone()),
                _ => None,
            },
            ..Builder::default()
        };
        // The attack's first line may name its target.
        let (opening, opening_links) = lines.get(start)?;
        if let Some((exist, noun)) = named_in(opening, opening_links, None) {
            builder.turn_to(&exist, &noun, start, lines[start].0);
        }
        // The opening line may state damage of its own.
        if let Some(damage) = damage_in(opening) {
            let turn = builder.turn();
            turn.damage = turn.damage.saturating_add(damage);
        }
        // What came before the line that names it is the same target's: a
        // spell's damage may be said first.
        for (at, (text, links)) in lines.iter().enumerate() {
            if at != start {
                let creature = named_in(text, links, builder.under_way());
                builder.line(at, text, creature);
            }
        }
        // A chunk's first line may be of another spell than any target's
        // telling: then the tellings begin it.
        let opens = builder.turns.iter().any(|turn| turn.opener == Some(start))
            || builder.turns.iter().all(|turn| turn.opener.is_none());
        let mut block: Vec<BriefLine> = opens
            .then_some(BriefLine::Line(start))
            .into_iter()
            .collect();
        for turn in &builder.turns {
            turn.tell(lines, start, (&dead, &names), &mut block);
        }
        name_spells(&mut block, &builder.turns, facts);
        block.extend(builder.bounty.map(BriefLine::Line));
        block.extend(builder.roundtimes.iter().copied().map(BriefLine::Roundtime));
        let left_over = left_over(lines, &builder.read, &block);
        // A target with a line of its own says itself.
        let targets = builder
            .turns
            .iter()
            .filter(|turn| turn.exist.is_some() && turn.opener.is_none())
            .count();
        Some(Self {
            attacker,
            lines: lines.iter().map(|(text, _)| (*text).to_owned()).collect(),
            block,
            first: 0,
            others: targets,
            left_over,
            told: told(facts, &dead),
        })
    }
}

/// Each target's opening line in `block` given the spell the reader found
/// struck it, when what struck it is a spell by that name.
fn name_spells(block: &mut [BriefLine], turns: &[Turn], facts: &[ChunkFacts]) {
    for turn in turns {
        let (Some(exist), Some(opener)) = (&turn.exist, turn.opener) else {
            continue;
        };
        let spell = facts
            .iter()
            .flat_map(|chunk| chunk.events.iter())
            .filter(|event| event.target.id().is_some_and(|id| id.to_string() == *exist))
            .find_map(|event| spell_of(&event.name));
        let Some(spell) = spell else {
            continue;
        };
        if let Some(line) = block
            .iter_mut()
            .find(|line| **line == BriefLine::Line(opener))
        {
            *line = BriefLine::Cast { at: opener, spell };
        }
    }
}

/// Each attack in `facts` that did something, told; `dead` the creatures
/// that died, by id.
fn told(facts: &[ChunkFacts], dead: &[String]) -> Vec<Told> {
    facts
        .iter()
        .flat_map(|chunk| chunk.events.iter())
        .filter(|event| event.total_damage() > 0 || !event.resolutions.is_empty())
        .map(|event| {
            let ours = event.is_ours();
            let target = match &event.target {
                EventTarget::Creature(actor) => actor.id.map(|id| Target {
                    exist: id.to_string(),
                    noun: actor.noun.clone().unwrap_or_default(),
                    name: actor.name.clone(),
                }),
                _ => None,
            };
            let worst = event
                .all_hits()
                .filter_map(|hit| hit.crit.as_ref())
                .max_by_key(|crit| crit.rank);
            Told {
                who: if ours { None } else { event.attacker.clone() },
                doing: doing(&event.name, ours),
                killed: target.as_ref().is_some_and(|t| dead.contains(&t.exist)),
                target,
                roll: event
                    .resolutions
                    .last()
                    .and_then(|roll| roll.roll.zip(roll.result)),
                outcome: event
                    .outcomes
                    .iter()
                    .find_map(|outcome| outcome_word(*outcome)),
                damage: event.total_damage(),
                crit: worst.map(|crit| {
                    let kind = crit
                        .damage_type
                        .map_or_else(String::new, |t| format!("{t} "));
                    let rank = crit.rank.map_or_else(String::new, |r| format!("R{r} "));
                    let place = format!("{:?}", crit.location).to_lowercase();
                    format!("{kind}{rank}{place}")
                }),
            }
        })
        .collect()
}

/// What an attack the reader named `name` is called, by the character when
/// `ours`.
fn doing(name: &str, ours: bool) -> String {
    let says = |you: &str, they: &str| if ours { you } else { they }.to_owned();
    if let Some(spell) = spell_of(name) {
        return format!("{} {spell} at", if ours { "cast" } else { "casts" });
    }
    match name {
        "fire" | "hidden_fire" | "volley" => says("fire at", "fires at"),
        "cast" => says("cast at", "casts at"),
        "attack" | "uac" | "thrust" | "unknown" => says("attack", "attacks"),
        other => {
            let words = other.replace('_', " ");
            format!("{} {words} on", if ours { "use" } else { "uses" })
        }
    }
}

/// The word for how an attack resolved, when the damage does not say it.
const fn outcome_word(outcome: OutcomeKind) -> Option<&'static str> {
    match outcome {
        OutcomeKind::Miss => Some("miss"),
        OutcomeKind::Hit => Some("hit"),
        OutcomeKind::Evade => Some("evaded"),
        OutcomeKind::Block => Some("blocked"),
        OutcomeKind::Parry => Some("parried"),
        OutcomeKind::Warded => Some("warded"),
        _ => None,
    }
}

/// The name of the spell an attack the reader named `name` is, if it is one.
fn spell_of(name: &str) -> Option<String> {
    // The spell table holds spells with lasting effects; this one has none.
    if name == "bane" {
        return Some("Bane".to_owned());
    }
    hydra_model::spells::spell_named(&name.replace('_', " ")).map(|spell| spell.name.clone())
}

/// The lines of `lines` the `block` left out and nothing `read`.
fn left_over(lines: &[(&str, &[LogLink])], read: &[usize], block: &[BriefLine]) -> Vec<String> {
    let in_block = |at: usize| {
        block.iter().any(|line| match line {
            BriefLine::Line(kept)
            | BriefLine::Roll(kept)
            | BriefLine::Flare(kept)
            | BriefLine::Roundtime(kept)
            | BriefLine::Cast { at: kept, .. } => *kept == at,
            BriefLine::Damage { then, .. } => *then == Some(at),
            BriefLine::Left { .. } => false,
        })
    };
    lines
        .iter()
        .enumerate()
        .filter(|(at, _)| !read.contains(at) && !in_block(*at))
        .map(|(_, (text, _))| (*text).to_owned())
        .collect()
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
    /// The line of its own that opens its telling: not a blow's, nor a
    /// flare's.
    opener: Option<usize>,
    /// That line is the attacker's own doing.
    by_attacker: bool,
    noun: String,
    damage: u32,
    rolls: Vec<usize>,
    flares: Vec<usize>,
    /// The last line said of it.
    last: Option<usize>,
    /// That line tells what a blow did.
    blow_said: bool,
    /// Lines of a blow to a part of it.
    aimed: Vec<usize>,
    states: Vec<String>,
}

impl Turn {
    /// Its telling added to `block`: its own line unless it is the chunk's
    /// first, at `start`, its rolls and flares, its damage with the one blow
    /// that tells it, and how it was left. `dead` the creatures that died,
    /// `names` each target's name by id.
    fn tell(
        &self,
        lines: &[(&str, &[LogLink])],
        start: usize,
        (dead, names): (&[String], &[(String, String)]),
        block: &mut Vec<BriefLine>,
    ) {
        let told_of = self.damage > 0
            || !self.rolls.is_empty()
            || !self.flares.is_empty()
            || !self.aimed.is_empty()
            || !self.states.is_empty();
        if told_of {
            block.extend(self.opener.filter(|at| *at != start).map(BriefLine::Line));
        }
        block.extend(self.rolls.iter().copied().map(BriefLine::Roll));
        block.extend(self.flares.iter().copied().map(BriefLine::Flare));
        let killed = self
            .exist
            .as_ref()
            .is_some_and(|exist| dead.contains(exist))
            || self.states.iter().any(|state| state == "dead");
        let blow = if killed {
            self.aimed.last()
        } else {
            self.aimed.first()
        };
        let said = blow
            .copied()
            .or_else(|| self.last.filter(|at| lines[*at].0 != lines[start].0))
            .filter(|at| *at != start && self.opener != Some(*at));
        let told_down = said.is_some_and(|at| tells_down(lines[at].0) || grabs_down(lines[at].0))
            || self.opener.is_some_and(|at| grabs_down(lines[at].0));
        if self.damage > 0 {
            block.push(BriefLine::Damage {
                damage: self.damage,
                then: said,
            });
        } else {
            block.extend(said.map(BriefLine::Line));
        }
        let Some(exist) = &self.exist else {
            return;
        };
        if let Some(state) = self.left(dead, told_down) {
            block.push(BriefLine::Left {
                target: Target {
                    exist: exist.clone(),
                    noun: self.noun.clone(),
                    name: names
                        .iter()
                        .find(|(id, _)| id == exist)
                        .map_or_else(|| self.noun.clone(), |(_, name)| name.clone()),
                },
                state,
            });
        }
    }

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
    /// The attacking player's name, when another player attacked.
    attacker: Option<String>,
    /// The roundtimes' lines, by their place.
    roundtimes: Vec<usize>,
    /// The lines read as part of the fight, by their place.
    read: Vec<usize>,
}

impl Builder {
    /// Whether a line is the attacker's own doing, not a word about it.
    fn by_attacker(&self, text: &str) -> bool {
        let you = text.starts_with("You ")
            && !text.starts_with("You notice ")
            && !text.starts_with("You have ");
        you || self
            .attacker
            .as_deref()
            .is_some_and(|name| text.starts_with(&format!("{name} ")))
    }

    /// The creature of the turn under way.
    fn under_way(&self) -> Option<&str> {
        self.turns.get(self.at?)?.exist.as_deref()
    }

    /// The turn under way, one begun for no one when none is.
    fn turn(&mut self) -> &mut Turn {
        let at = *self.at.get_or_insert_with(|| {
            self.turns.push(Turn::default());
            self.turns.len() - 1
        });
        &mut self.turns[at]
    }

    /// The turn under way made the creature `exist`'s, of `noun`, one begun
    /// when it has none.
    fn turn_for(&mut self, exist: &str, noun: &str) -> usize {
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
        index
    }

    /// The creature `exist`, of `noun`, named on line `at`: its turn, one
    /// begun when it has none; the line its last said unless it `flared`.
    fn turn_to(&mut self, exist: &str, noun: &str, at: usize, text: &str) {
        let flared = text.contains("**");
        let blow = text.starts_with(char::is_whitespace);
        let by_attacker = self.by_attacker(text);
        let index = self.turn_for(exist, noun);
        let rolls = std::mem::take(&mut self.rolls);
        let turn = &mut self.turns[index];
        turn.rolls.extend(rolls);
        // The first line to name a target opens its telling, until the
        // attacker's own line names it. A chunk may
        // hold several spells: a later gesture at it, before its damage,
        // takes that place.
        let gesture = text.contains(" gestures at ") || text.starts_with("You gesture at ");
        let takes_over = (gesture && turn.damage == 0) || (by_attacker && !turn.by_attacker);
        if !flared && !blow && (turn.opener.is_none() || takes_over) {
            turn.opener = Some(at);
            turn.by_attacker = by_attacker;
        }
        if flared {
            turn.flares.push(at);
        } else if blow || !turn.blow_said {
            // What a blow did is indented; a line of its own that names the
            // creature -- a spell wearing off it -- takes no blow's place.
            turn.last = Some(at);
            turn.blow_said = blow;
        }
    }

    /// Line `at`, `text`, which links the creature `named` if any.
    fn line(&mut self, at: usize, text: &str, named: Option<(String, String)>) {
        let indented = text.starts_with(char::is_whitespace);
        let states = states_in(text);
        if text.trim().is_empty()
            || text.starts_with("Cast Roundtime")
            || indented
            || !states.is_empty()
            || text.contains("**")
            || rolls_in(text)
        {
            self.read.push(at);
        }
        if text.trim().is_empty() {
            return;
        }
        if text.starts_with("Cast Roundtime") || text.starts_with("Roundtime") {
            self.read.push(at);
            self.roundtimes.push(at);
            return;
        }
        if passing(text) {
            self.read.push(at);
        }
        // Such a line turns to its creature and tells nothing of the blow.
        if beside_the_attack(text) {
            if let Some((exist, noun)) = &named {
                self.turn_for(exist, noun);
            }
            self.read.push(at);
            return;
        }
        if bounty_in(text) {
            self.bounty = Some(at);
            return;
        }
        if let Some(damage) = damage_in(text) {
            self.read.push(at);
            self.give_rolls();
            let turn = self.turn();
            turn.damage = turn.damage.saturating_add(damage);
            turn.states.extend(states);
            return;
        }
        if let Some((exist, noun)) = named {
            let died = dies(&noun, text);
            if died {
                self.read.push(at);
            }
            self.turn_to(&exist, &noun, at, text);
            self.turn().states.extend(states);
            if died {
                self.turn().states.push("dead".to_owned());
            }
            if indented && aimed(text) {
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
            self.turn().blow_said = true;
            self.turn().states.extend(states);
        } else {
            self.turn().states.extend(states);
        }
        if indented && aimed(text) {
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
    if text.ends_with("before going lifeless.") {
        return true;
    }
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
    // This line states a total the blow after it comes out of.
    if text.starts_with("A spiritual malady wracks ") {
        return None;
    }
    pattern(&DAMAGE, r"(?i)(\d+) (?:points? of )?damage")?
        .captures(text)?
        .get(1)?
        .as_str()
        .parse()
        .ok()
}

/// Whether a line names a target but is only beside the attack on it: an
/// aura taking some of the blow, or light any caster's spell may bring.
fn beside_the_attack(text: &str) -> bool {
    text.contains("aura absorbs some of the damage")
        || text.starts_with("Bloodstained light spills down")
}

/// Whether a line is one a brief leaves out as known: a spell or a shot made
/// ready, an attack dodged, a passing effect.
fn passing(text: &str) -> bool {
    static PASSING: OnceLock<Option<Regex>> = OnceLock::new();
    finds(
        &PASSING,
        r"(?x)
          reverent\ litany | forms?\ a\ sign | ^\S+\ traces?\  | ^You\ trace\  | \bnocks?\ a
        | ^The\ arrow\ breaks | ^As\ the\ figure\ vanishes
        | ^Numerous\ grotesque\ limbs | ^Your\ spell\ is\ ready | \ is\ blinded!$ | ^You\ blinded\  | ^A\ glint\ shimmers
        | ^The\ arrow\ (?:sticks|streaks) | \ glow\ rushes\ away | ^Shadows\ flit
        | \ shudders\ ever\ so\ slightly | ethereal,\ glossy\ black\ censer
        | ^As\ the\ fragrant\ haze | \ comes?\ up\ empty-handed | earthy,\ sweet\ aroma
        | surrounded\ by\ a\ (?:circle|small\ whirlwind)
        | \ suddenly\ looks\ very\ weak!$ | \ appears\ to\ recover\ some\ strength
        | ^A\ gust\ of\ wind\ shoves | \ is\ unharmed\ by\ the\ plasma
        | \ attempts?\ to\ jab\  | ^You\ have\ \w+\ positioning | suddenly\ sprouts\ from
        | ^A\ tenebrous\ shroud | ^Vital\ energy\ infuses | ^\S+\ gestures\.$
        | \ staff\ glows\ intensely | ^Pearly\ light\ flares | corruscating\ plasma
        | ^The\ \w+\ \w+\ slowly\ \w+\ (?:around\ )?the | ^Translucent\ echoes
        | ^Thin\ tendrils\ of | ^A\ briar\ runner | necrotic\ power\ wane
        | ^\S+\ veins\ stand\ out | ^You\ feel\ drained | draw\ the\ attention\ of\ the
        | ^A\ shadowy\ figure | ^The\ violet\ haze | ^A\ sickly,\ violet\ haze
        | ^You\ (?:evade|dodge|barely\ dodge|gracefully\ avoid|skillfully\ dodge
            |move\ slightly|move\ at\ the\ last)
        ",
        text,
    )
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

/// Whether a line is the arms of the grave taking a creature down, which
/// says how it was left.
fn grabs_down(text: &str) -> bool {
    static GRABS: OnceLock<Option<Regex>> = OnceLock::new();
    finds(
        &GRABS,
        r"snatch(?:es)? .*(?: and (?:pin|drag) |, (?:holding|dragging) )",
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
