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

/// The name of a player the game does not name.
const SOMEONE: &str = "Someone";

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
    /// Who attacked, when another did and the game says who.
    pub who: Option<Actor>,
    /// The character did.
    pub ours: bool,
    /// It was aimed at the character.
    pub inbound: bool,
    /// What they did, up to the target: `fires at`, `casts Bane at`; with
    /// no one to say it of, what it was: `Bleed on`.
    pub doing: String,
    /// The creature; `None` when the attack names none.
    pub target: Option<Target>,
    /// The player it was aimed at, when another.
    pub at: Option<String>,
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
    /// The character known to have made a shot from hiding the game names
    /// no one for.
    pub shooter: Option<String>,
}

impl Brief {
    /// The chunk's `lines` (each with its links), of a fight `facts` tell
    /// of, told briefly; `None` when the reader found no attack in it, or
    /// nothing to tell.
    #[must_use]
    pub fn of(lines: &[(&str, &[LogLink])], facts: &[ChunkFacts]) -> Option<Self> {
        if only_stray_rolls(facts) {
            return None;
        }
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
        let start = attack_line(lines, |text, links| named_in(text, links, None).is_some())
            .or_else(|| attack_line(lines, |_, _| true))
            .or_else(|| {
                lines.iter().position(|(text, links)| {
                    !beside_the_attack(text) && named_in(text, links, None).is_some()
                })
            })
            .or_else(|| unnamed_start(lines))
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
        let first_named = named_in(opening, opening_links, None);
        if let Some((exist, noun)) = first_named.clone() {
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
        // The line that looses a volley is the only one to say whose it is.
        if let Some(at) = lines.iter().position(|(text, _)| {
            text.contains(" arrow after arrow ") || text.contains(" bolt after bolt ")
        }) {
            block.insert(0, BriefLine::Line(at));
        }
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
            told: told_of(facts, &dead, first_named, says_your(lines[start].0)),
            shooter: None,
        })
    }

    /// A chunk that only prepares a spell, told as nothing: the cast is in
    /// the next chunk. `None` when any line says more.
    #[must_use]
    pub fn of_prep(lines: &[(&str, &[LogLink])]) -> Option<Self> {
        let (mut prep, mut attacker) = (false, None);
        for (text, _) in lines {
            if text.trim() == "Your spell is ready." {
                continue;
            }
            if !prepares(text) {
                return None;
            }
            prep = true;
            attacker.get_or_insert_with(|| preparer(text));
        }
        prep.then(|| Self {
            attacker: attacker.unwrap_or(Attacker::You),
            lines: lines.iter().map(|(text, _)| (*text).to_owned()).collect(),
            block: Vec::new(),
            first: 0,
            others: 0,
            left_over: Vec::new(),
            told: Vec::new(),
            shooter: None,
        })
    }

    /// The creature a shot from hiding was aimed at, when the fight is one
    /// the game names no one for.
    #[must_use]
    pub fn unnamed_shot_at(&self) -> Option<&str> {
        if !matches!(&self.attacker, Attacker::Player(name) if name == SOMEONE) {
            return None;
        }
        self.told
            .iter()
            .find(|told| told.who.as_ref().is_some_and(|who| who.name == SOMEONE))
            .and_then(|told| told.target.as_ref())
            .map(|target| target.exist.as_str())
    }

    /// `name` made the shot from hiding this fight names no one for.
    pub fn name_shooter(&mut self, name: &str) {
        self.attacker = Attacker::Player(name.to_owned());
        for who in self.told.iter_mut().filter_map(|told| told.who.as_mut()) {
            if who.name == SOMEONE {
                name.clone_into(&mut who.name);
            }
        }
        self.shooter = Some(name.to_owned());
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
        .filter(|event| {
            // A stray roll with no attack to it says nothing.
            if event.orphan && event.total_damage() == 0 {
                return false;
            }
            // A gesture at no one, a self-cast, is no attack to tell.
            event.target.id().is_some_and(|_| event.name != "unknown")
                || event.total_damage() > 0
                || !event.resolutions.is_empty()
        })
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
            // A tick with no attacker has these for a name.
            let who = event
                .attacker
                .clone()
                .filter(|actor| !ours && !matches!(actor.name.as_str(), "environment" | "self"))
                .or_else(|| {
                    (event.foreign_caster && !event.inbound).then(|| Actor::unlinked(SOMEONE))
                });
            let form = if ours {
                Form::You
            } else if who.is_some() || event.foreign_caster {
                Form::They
            } else {
                Form::Nobody
            };
            Told {
                who,
                ours,
                inbound: event.inbound,
                doing: doing(&event.name, form),
                at: match &event.target {
                    EventTarget::Foreign(name) if name != "you" => Some(name.clone()),
                    _ => None,
                },
                killed: target.as_ref().is_some_and(|t| dead.contains(&t.exist)),
                target,
                roll: event
                    .resolutions
                    .last()
                    .and_then(|roll| roll.roll.zip(roll.result)),
                outcome: event.outcomes.iter().find_map(|outcome| {
                    // The arms hold; they strike no blow.
                    if event.name == "grasp_of_the_grave" && *outcome == OutcomeKind::Hit {
                        Some("pinned")
                    } else {
                        outcome_word(*outcome)
                    }
                }),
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

/// Each attack of `facts` told in one line, `named` the creature its first line names.
fn told_of(
    facts: &[ChunkFacts],
    dead: &[String],
    named: Option<(String, String)>,
    first_says_you: bool,
) -> Vec<Told> {
    named_by_the_line(
        without_the_silent(&told(facts, dead)),
        named,
        first_says_you,
    )
}

/// Whether `text` is of the character's own body.
fn says_your(text: &str) -> bool {
    text.starts_with("Your ") || text.contains(" your ")
}

/// `told` with an attack that names no one aimed at the creature its
/// fight's first line names: a tick the reader has no target for.
fn named_by_the_line(
    mut told: Vec<Told>,
    named: Option<(String, String)>,
    first_says_you: bool,
) -> Vec<Told> {
    // A bleed on the character says `your right leg`, and names no one.
    if first_says_you && named.is_none() {
        for one in told
            .iter_mut()
            .filter(|one| one.target.is_none() && one.at.is_none() && one.who.is_none())
        {
            one.inbound = true;
        }
    }
    // A tick the line links no one for: its damage, and who the reader cannot say.
    for one in told.iter_mut().filter(|one| {
        named.is_none()
            && !first_says_you
            && one.doing == "Attack on"
            && one.target.is_none()
            && one.at.is_none()
    }) {
        "Damage:".clone_into(&mut one.doing);
    }
    if let Some((exist, noun)) = named {
        for one in told.iter_mut().filter(|one| {
            one.target.is_none() && one.at.is_none() && !one.inbound && one.who.is_none()
        }) {
            one.target = Some(Target {
                exist: exist.clone(),
                name: noun.clone(),
                noun: noun.clone(),
            });
        }
    }
    told
}

/// `told` less each attack that says nothing of a target another attack
/// tells of: a mug's words around the jab that did the work.
fn without_the_silent(told: &[Told]) -> Vec<Told> {
    let says = |one: &Told| one.roll.is_some() || one.damage > 0 || one.outcome.is_some();
    let spoken: Vec<Option<String>> = told
        .iter()
        .filter(|one| says(one))
        .map(|one| one.target.as_ref().map(|target| target.exist.clone()))
        .collect();
    told.iter()
        .filter(|one| {
            says(one)
                || one.killed
                || one.target.is_none()
                || !spoken.contains(&one.target.as_ref().map(|target| target.exist.clone()))
        })
        .cloned()
        .collect()
}

/// Who an attack is told of.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    /// The character.
    You,
    /// Another.
    They,
    /// No one: a lasting effect.
    Nobody,
}

/// What an attack the reader named `name` is called, told of `form`.
fn doing(name: &str, form: Form) -> String {
    let says = |you: &str, they: &str, nobody: &str| {
        match form {
            Form::You => you,
            Form::They => they,
            Form::Nobody => nobody,
        }
        .to_owned()
    };
    if let Some(spell) = spell_of(name) {
        return match form {
            Form::You => format!("cast {spell} at"),
            Form::They => format!("casts {spell} at"),
            Form::Nobody => format!("{spell} on"),
        };
    }
    match name {
        "fire" | "hidden_fire" | "volley" => says("fire at", "fires at", "Shot at"),
        "thorn_release" => says("tear away thorns", "tears away thorns", "Thorns"),
        "cast" | "creature_spell" => says("cast at", "casts at", "Spell at"),
        "attack" | "uac" | "thrust" | "unknown" | "natural" | "companion" => {
            says("attack", "attacks", "Attack on")
        }
        "jab" => says("jab", "jabs", "Jab at"),
        "punch" => says("punch", "punches", "Punch at"),
        "kick" => says("kick", "kicks", "Kick at"),
        "grapple" => says("grapple", "grapples", "Grapple on"),
        "mug" => says("mug", "mugs", "Mugging of"),
        other => {
            let words = other.replace('_', " ");
            match form {
                Form::You => format!("use {words} on"),
                Form::They => format!("uses {words} on"),
                Form::Nobody => {
                    let mut letters = words.chars();
                    let first = letters.next().map(|c| c.to_ascii_uppercase());
                    format!(
                        "{}{} on",
                        first.map(String::from).unwrap_or_default(),
                        letters.as_str()
                    )
                }
            }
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
        .filter(|(at, (text, _))| {
            !read.contains(at) && !in_block(*at) && !passing(text) && unknown_attack(text)
        })
        .map(|(_, (text, _))| (*text).to_owned())
        .collect()
}

/// Whether `facts` hold only stray rolls with nothing to them, a balance
/// kept on a log: no fight.
fn only_stray_rolls(facts: &[ChunkFacts]) -> bool {
    facts
        .iter()
        .flat_map(|chunk| chunk.events.iter())
        .all(|event| event.orphan && event.total_damage() == 0)
}

/// The first attack's own line of `lines` that `also` holds of.
fn attack_line(
    lines: &[(&str, &[LogLink])],
    also: impl Fn(&str, &[LogLink]) -> bool,
) -> Option<usize> {
    let defs = hydra_model::state::combat::defs::defs();
    lines.iter().position(|(text, links)| {
        !beside_the_attack(text)
            && (defs.any_match("attack", text) || defs.any_match("flare", text))
            && also(text, links)
    })
}

/// Where a fight opens when no line is an attack's or names a target: the
/// first to link anything that is not beside the attack.
fn unnamed_start(lines: &[(&str, &[LogLink])]) -> Option<usize> {
    lines.iter().position(|(text, links)| {
        !beside_the_attack(text)
            && links
                .iter()
                .any(|link| matches!(link.does, Does::Object { .. }))
    })
}

/// Whether `text` is a spell being prepared, not yet cast.
fn prepares(text: &str) -> bool {
    static PREPARES: OnceLock<Option<Regex>> = OnceLock::new();
    finds(
        &PREPARES,
        r"(?x)
          \ as\ (?:he|she|you)\ prepares?\  | \ gestures\ while\ calling\ upon
        | \ brings\ a\ hand\ up\ to\ \w+\ lips | \ raises\ a\ hand\ while\ murmuring
        | \ makes\ a\ (?:quick\ gesture|nearly\ imperceptible\ motion)\ while
        | ^Ephemeral\ twists\ of\ silver-hazed\ mist | \ traces\ a\ sign\ while\ petitioning
        | \ traces\ a\ simple\ symbol\ as | silkily\ whispers\ a\ few\ magic\ words
        | \ murmurs\ a\ chant\ as\ a\ shadowy\ film | \ recites\ a\ series\ of\ mystical\ phrases
        | \ whispers\ arcane\ incantations | \ grunts\ a\ short\ phrase
        | \ folds\ \w+\ hands\ and\ deeply\ intones | \ chants\ a\ reverent\ litany
        | \ skin\ is\ suffused\ with\ a\ subtle\ gold\ glow\ as | ^A\ faint\ blue\ glow\ surrounds
        | ^A\ strange\ cracking\ noise\ cuts | \ as\ (?:he|she|you)\ commands?\ the\ spirits
        | \ glowers\ and\ chants | \ clenches\ \w+\ fist\ as\ \w+\ knuckles
        | ^Spreading\ \w+\ fingers\ wide | \ invokes\ the\ virtues\ of\ the\ stars
        | ^You\ feel\ your\ skin\ tense
        ",
        text,
    )
}

/// Who a prepare line `text` is of: the character, or the first name in it
/// past the line's opening word.
fn preparer(text: &str) -> Attacker {
    if text.contains(" you ") || text.starts_with("You ") {
        return Attacker::You;
    }
    let opening = text.split(' ').next().unwrap_or_default();
    let starts_named = !matches!(
        opening,
        "A" | "An" | "The" | "Ephemeral" | "Delivering" | "Spreading" | "Wisps"
    );
    text.split(' ')
        .skip(usize::from(!starts_named))
        .find(|word| word.starts_with(|c: char| c.is_ascii_uppercase()))
        .map_or_else(
            || Attacker::Player(SOMEONE.to_owned()),
            |word| {
                let name = word.trim_end_matches("'s").trim_end_matches([',', '.']);
                Attacker::Player(name.to_owned())
            },
        )
}

/// Whether `text` reads like a blow or how one ended, in words the combat
/// reader has no line for. Every other line of a fight just goes.
fn unknown_attack(text: &str) -> bool {
    static SHAPED: OnceLock<Option<Regex>> = OnceLock::new();
    let shaped = finds(
        &SHAPED,
        r"(?ix)\b(?:
          thrusts? | swings? | slash(?:es)? | lunges? | strikes?\ (?:at|out) | hurls? | fires?
        | snatch(?:es)? | jams? | attacks? | bites? | claws? | charges? | stabs? | kicks?
        | punch(?:es)? | jabs? | avoids? | evades? | dodges? | misses | lash(?:es)?\ out
        | gestures?\ at | tackles? | bash(?:es)? | damage | goes\ wide | connects
        )\b",
        text,
    );
    let defs = hydra_model::state::combat::defs::defs();
    shaped
        && ![
            "attack",
            "outcome",
            "flare",
            "flare_mirror",
            "status",
            "foreign_spell",
            "coup_kill",
            "redirect_prefix",
        ]
        .iter()
        .any(|family| defs.any_match(family, text))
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
    if let Some(actor) = player {
        return Some(Attacker::Player(actor.name.clone()));
    }
    // A shot from hiding at a creature is a player's, though nothing says
    // whose.
    if events
        .iter()
        .any(|event| event.foreign_caster && !event.inbound)
    {
        return Some(Attacker::Player(SOMEONE.to_owned()));
    }
    Some(Attacker::Creature)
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
        || text.ends_with(" comes out of hiding.")
        || text == "Your spell is ready."
        || text.starts_with("Bloodstained light spills down")
}

/// Whether a line is one a brief leaves out as known: a spell or a shot made
/// ready, an attack dodged, a passing effect.
fn passing(text: &str) -> bool {
    static PASSING: OnceLock<Option<Regex>> = OnceLock::new();
    finds(
        &PASSING,
        r"(?x)
          \ leaps\ from\ hiding\ to\ attack! | \ lashes\ out\ with\ a\ [\w-]+\ shield\ bash!
        | ^One\ of\ the\ thorns\ jabs | \ falls\ to\ the\ floor\.$ | nightshade\ anklet
        | misshapen\ hands\ that\ gesture | ^A\ dark\ shadowy\ tendril\ rises | ^The\ motes\ rapidly\ sink | \ as\ you\ prepare\
        | ^Your\ attack\ is\ hindered | \ raises\ (?:her|his|its)\ .+\ and\ throws\ | ^Several\ of\b
        | desperate\ windmilling | ^Dark\ tendrils\ lash | \ hangs\ back\ for\ a\ moment
        | ^One\ of\ the\ vines\ surrounding | \ snatches\ up\  | ^The\ lustrous\ sphere | seems\ to\ intensify\ the
        | ^(?:Light,\ bruising|Quick,\ powerful)\ slash | ^The\ residual\ psychic | intensifies\ the\ attack
        | ^You\ could\ use\ this\ opportunity | bash\ connects!$ | more\ vulnerable\ to\ the\ attack
        | reverent\ litany | forms?\ a\ sign | ^\S+\ traces?\  | ^You\ trace\  | \bnocks?\ a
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
        | shivers\ as\ the\ cold | ^You\ rifle | soft\ tinkle\ of\ rolling\ dice
        | hasty\ search | roughly\ pats | divine\ insight | revealed\ from\ hiding
        | considerably\ more\ powerful | moving\ light-footedly | gaze\ refocuses
        | beginning\ to\ feel\ a\ little\ fatigued | secures\ his | ebony\ orbs
        | layer\ of\ bark | throws\ herself\ be | ^Blood\ sprays\ from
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
