//! What a cast asked for does: the checks it passes or is refused by, the
//! stance it is cast from, its verb, and the commands it sends.
//!
//! **The checks**, in order; a refusal is said and nothing is sent:
//!
//! - the spell is known: refused only when the game's own list of the
//!   character's spells says it is not (a society power is not on that list,
//!   and is never refused here);
//! - with **conserve**: mana enough for every cast asked for (Mana Leech,
//!   516, needs only 1), and an attack spell's target a live one here;
//! - with **safety**: an attack spell with a live target in the room.
//!
//! An attack spell is any whose roles include attack: `attack/area` (410)
//! and `attack/utility` (516) as well.
//!
//! **A live target** is one the game lists as a target that is in the room
//! and not dead, leaving out an animated one (but for animated slush) and a
//! creature's limb (but for a kraken's named tentacle). A target typed is
//! found among them as the game would: `kobold` the last that fits,
//! `second kobold` (or `other kobold`) the second, and two words the first,
//! then anything, then the second (`great kobold`).
//!
//! **The stance**: the spell's own, or its alias's; else offensive for an
//! aimed spell while the stance option is on; else none.
//!
//! **The verb**: the spell's own, or its alias's; else cast. While the
//! channel option is on, a spell that can be channeled is channeled, and
//! evoked with `channel evoke`.
//!
//! **The commands**:
//!
//! | target | verb | sent |
//! |---|---|---|
//! | none | cast | `incant N [count]` |
//! | none | another | `incant N <verb> [count]` |
//! | one | cast | `prepare N`, then `cast <target> [count]` |
//! | one | another | `target <target>`, then `incant N <verb> [count]` |
//!
//! A spell that is never incanted (410, `incant='no'`) is prepared and cast
//! instead. A society power sends the line the game knows it by, the target
//! after it when it takes one.

use hydra_model::spells::ProcLine;
use hydra_model::{GameState, Role};

use crate::request::Request;
use crate::settings::{CasterSettings, Chosen};

/// The words that pick one of several targets that fit, in order.
const ORDINALS: [&str; 11] = [
    "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth",
    "eleventh",
];

/// Mana Leech: cast to win mana back, so it needs only 1.
const MANA_LEECH: u16 = 516;

/// How a spell is cast.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    /// `cast`, or `incant` with no verb.
    Cast,
    /// `channel`.
    Channel,
    /// `evoke`.
    Evoke,
    /// `channel evoke`: evoked, channeled.
    ChannelEvoke,
}

impl Verb {
    /// Its words after `incant N`; none for a plain cast.
    #[must_use]
    pub const fn words(self) -> Option<&'static str> {
        match self {
            Self::Cast => None,
            Self::Channel => Some("channel"),
            Self::Evoke => Some("evoke"),
            Self::ChannelEvoke => Some("channel evoke"),
        }
    }
}

/// The commands a cast sends, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commands {
    /// `target <target>`, before a cast at a target with a verb of its own.
    pub target: Option<String>,
    /// `prepare N`, before a cast at a target.
    pub prepare: Option<String>,
    /// The cast.
    pub cast: String,
    /// The cast again as a plain one, for when the game says the spell
    /// cannot be channeled or evoked.
    pub plain: Option<String>,
    /// The game answers the cast with its roundtime; a society power's line
    /// is sent and not waited on.
    pub waits: bool,
}

/// A cast, worked out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cast {
    /// The spell.
    pub spell: u16,
    /// Its name.
    pub name: String,
    /// The stance to cast from, when it has one.
    pub stance: Option<String>,
    /// How it is cast.
    pub verb: Verb,
    /// Hide after.
    pub hide: bool,
    /// What it sends.
    pub commands: Commands,
}

/// What `request` does, by `settings`, for the character `state` has; or
/// why it is refused, in words for the player.
///
/// # Errors
///
/// The cast is refused: the reason.
pub fn plan(
    request: &Request,
    settings: &CasterSettings,
    state: &GameState,
) -> Result<Cast, String> {
    let number = request.spell;
    let spell = hydra_model::spell(number).ok_or_else(|| format!("{number} is not a spell."))?;
    let name = spell.name.clone();
    let attack = spell.is(Role::Attack);
    let count = request.count.unwrap_or(1);
    if number < 9000 && state.known_spells.knows(u32::from(number)) == Some(false) {
        return Err(format!("You do not know {name}."));
    }
    let live = live_targets(state);
    if settings.options.conserve {
        if !affordable(state, number, count) {
            return Err(format!("Not enough mana to cast {name}."));
        }
        if let Some(target) = &request.target
            && attack
            && !found(target, &live)
        {
            return Err(format!("No live target here is {target}."));
        }
    }
    if settings.options.safety && attack && live.is_empty() {
        return Err(format!("No live target here to cast {name} at."));
    }
    let alias = request.alias.as_deref();
    let stance = settings
        .stance(number, alias)
        .map(str::to_owned)
        .or_else(|| {
            (settings.options.stance && spell.extras.stance).then(|| "offensive".to_owned())
        });
    let channels = settings.options.channel && spell.extras.channel;
    let verb = match settings.verb(number, alias).unwrap_or(Chosen::Cast) {
        Chosen::Cast if channels => Verb::Channel,
        Chosen::Cast => Verb::Cast,
        Chosen::Channel => Verb::Channel,
        Chosen::Evoke if channels => Verb::ChannelEvoke,
        Chosen::Evoke => Verb::Evoke,
    };
    let commands = match &spell.extras.cast_proc {
        Some(proc) => power(proc, request.target.as_deref(), &name)?,
        None => commands(
            number,
            (request.target.as_deref(), request.count),
            verb,
            spell.extras.incant,
        ),
    };
    Ok(Cast {
        spell: number,
        name,
        stance,
        verb,
        hide: settings.options.hide && settings.hide.contains(&number),
        commands,
    })
}

/// The commands that cast `number` at `target`, `count` times, with `verb`;
/// `incanted`, it may be incanted.
fn commands(
    number: u16,
    (target, count): (Option<&str>, Option<u32>),
    verb: Verb,
    incanted: bool,
) -> Commands {
    let count = count.map_or_else(String::new, |count| format!(" {count}"));
    let incant = |verb: Verb| match verb.words() {
        Some(words) => format!("incant {number} {words}{count}"),
        None => format!("incant {number}{count}"),
    };
    let plain = (verb != Verb::Cast).then(|| incant(Verb::Cast));
    match (target, verb) {
        (Some(target), Verb::Cast) => Commands {
            target: None,
            prepare: Some(format!("prepare {number}")),
            cast: format!("cast {target}{count}"),
            plain: None,
            waits: true,
        },
        (Some(target), verb) => Commands {
            target: Some(format!("target {target}")),
            prepare: None,
            cast: incant(verb),
            plain,
            waits: true,
        },
        (None, Verb::Cast) if !incanted => Commands {
            target: None,
            prepare: Some(format!("prepare {number}")),
            cast: format!("cast{count}"),
            plain: None,
            waits: true,
        },
        (None, verb) => Commands {
            target: None,
            prepare: None,
            cast: incant(verb),
            plain,
            waits: true,
        },
    }
}

/// A society power's commands: the line its cast-proc sends, the target
/// after it when it takes one.
fn power(proc: &str, target: Option<&str>, name: &str) -> Result<Commands, String> {
    match ProcLine::read(proc) {
        ProcLine::Sends { line, targeted } => Ok(Commands {
            target: None,
            prepare: None,
            cast: match target {
                Some(target) if targeted => format!("{line} {target}"),
                _ => line,
            },
            plain: None,
            waits: false,
        }),
        ProcLine::Nothing => Err(format!(
            "{name} asks nothing to be done: it works by itself."
        )),
        ProcLine::Refuses => Err(format!("{name} is not cast by a command.")),
    }
}

/// Whether the character has mana for `count` casts of `number`. Unknown
/// mana, or a cost that cannot be worked out, passes: the game decides.
fn affordable(state: &GameState, number: u16, count: u32) -> bool {
    let Some(mana) = state.mana().and_then(|vital| vital.current) else {
        return true;
    };
    if number == MANA_LEECH {
        return mana >= 1;
    }
    let Some(cost) = state.spell_cost(number, "mana") else {
        return true;
    };
    f64::from(mana) >= cost * f64::from(count)
}

/// The live targets' names, lower case, in the game's order.
#[must_use]
pub fn live_targets(state: &GameState) -> Vec<String> {
    let creatures = state.creatures();
    state
        .targeting
        .ids()
        .iter()
        .filter(|id| creatures.room_ids().contains(id))
        .filter_map(|id| creatures.get(*id))
        .filter(|creature| !creature.corpse())
        .map(|creature| {
            (
                creature.name.to_lowercase(),
                creature.noun.as_deref().unwrap_or_default().to_lowercase(),
            )
        })
        .filter(|(name, noun)| {
            let animated = name.starts_with("animated ") && !name.starts_with("animated slush");
            let limb = matches!(
                noun.trim_end_matches('s'),
                "arm" | "appendage" | "claw" | "limb" | "pincer" | "tentacle"
            ) || matches!(noun.as_str(), "palpus" | "palpi");
            let kraken = ["amaranthine", "ghostly", "grizzled", "ancient"]
                .iter()
                .any(|kind| name.contains(&format!("{kind} kraken tentacle")));
            !animated && (!limb || kraken)
        })
        .map(|(name, _)| name)
        .collect()
}

/// Whether `target`, as typed, is one of `live`.
fn found(target: &str, live: &[String]) -> bool {
    let target = target.to_lowercase();
    let words: Vec<&str> = target.split_whitespace().collect();
    let (ordinal, words) = match words.split_first() {
        Some((first, rest)) => {
            let first = if *first == "other" { "second" } else { first };
            match ORDINALS.iter().position(|word| *word == first) {
                Some(at) if !rest.is_empty() => (Some(at), rest),
                _ => (None, words.as_slice()),
            }
        }
        None => return false,
    };
    let (first, then) = (words[0], words.get(1).copied());
    let fits: Vec<&String> = live
        .iter()
        .filter(|name| in_order(name, first, then))
        .collect();
    match ordinal {
        Some(at) => fits.get(at).is_some(),
        None => !fits.is_empty(),
    }
}

/// Whether `name` holds `first`, and, when given, `then` after it with
/// something between.
fn in_order(name: &str, first: &str, then: Option<&str>) -> bool {
    let Some(then) = then else {
        return name.contains(first);
    };
    name.match_indices(first).any(|(at, _)| {
        name.get(at + first.len() + 1..)
            .is_some_and(|after| after.contains(then))
    })
}

#[cfg(test)]
mod tests {
    use hydra_protocol::Parser;

    use super::*;
    use crate::request::request;

    /// The character as `wire` leaves it.
    fn state(wire: &str) -> GameState {
        let mut state = GameState::default();
        let mut parser = Parser::new();
        for frame in parser.push_bytes(wire.as_bytes()) {
            state.apply(&frame);
        }
        state
    }

    /// A room with a kobold and a greater kobold, both targets, and the
    /// character with `mana` mana.
    fn kobolds(mana: u32) -> GameState {
        state(&format!(
            "<progressBar id='mana' value='50' text='mana {mana}/100' />\n\
             <component id='room objs'>  You also see<crtrStatus exist=\"11\" /><b> <pushBold/>a <a exist=\"11\" noun=\"kobold\">kobold</a><popBold/></b> and<crtrStatus exist=\"12\" /><b> <pushBold/>a <a exist=\"12\" noun=\"kobold\">greater kobold</a><popBold/></b>.</component>\n\
             <dropDownBox id='dDBTarget' value=\"none\" cases=\"none,kobold,greater kobold\" content_text=\"none,kobold,greater kobold\" content_value=\"none,#11,#12\" />\n\
             <prompt time=\"100\">&gt;</prompt>\n"
        ))
    }

    fn cast(line: &str, settings: &CasterSettings, state: &GameState) -> Result<Cast, String> {
        let asked = request(line, settings).ok_or("not a cast")?;
        plan(&asked, settings, state)
    }

    fn sent(line: &str, settings: &CasterSettings) -> Vec<String> {
        let cast = cast(line, settings, &GameState::default()).unwrap();
        [
            cast.commands.target,
            cast.commands.prepare,
            Some(cast.commands.cast),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    #[test]
    fn each_target_and_verb_sends_its_commands() {
        let mut settings = CasterSettings::default();
        assert_eq!(sent("901", &settings), ["incant 901"]);
        assert_eq!(sent("101 3", &settings), ["incant 101 3"]);
        assert_eq!(
            sent("901 kobold", &settings),
            ["prepare 901", "cast kobold"]
        );
        assert_eq!(
            sent("901 second kobold 2", &settings),
            ["prepare 901", "cast second kobold 2"]
        );
        settings.set_verb("901", "evoke").unwrap();
        assert_eq!(sent("901", &settings), ["incant 901 evoke"]);
        assert_eq!(
            sent("901 kobold 3", &settings),
            ["target kobold", "incant 901 evoke 3"]
        );
        let evoked = cast("901", &settings, &GameState::default()).unwrap();
        assert_eq!(
            evoked.commands.plain.as_deref(),
            Some("incant 901"),
            "plain again"
        );
        // Elemental Wave is never incanted: prepared and cast.
        assert_eq!(sent("410", &settings), ["prepare 410", "cast"]);
    }

    #[test]
    fn the_channel_option_channels_what_can_be() {
        let mut settings = CasterSettings::default();
        settings.set_option("channel", "on").unwrap();
        // Minor Shock can be channeled; Spirit Warding I cannot.
        assert_eq!(sent("901", &settings), ["incant 901 channel"]);
        assert_eq!(sent("101", &settings), ["incant 101"]);
        settings.set_verb("901", "evoke").unwrap();
        assert_eq!(sent("901", &settings), ["incant 901 channel evoke"]);
    }

    #[test]
    fn an_alias_casts_its_spell_by_its_own_verb_and_stance() {
        let mut settings = CasterSettings::default();
        settings.alias("901", "zap").unwrap();
        settings.set_verb("zap", "evoke").unwrap();
        settings.set_stance("901", "forward").unwrap();
        let zap = cast("zap", &settings, &GameState::default()).unwrap();
        assert_eq!(zap.commands.cast, "incant 901 evoke");
        assert_eq!(zap.stance.as_deref(), Some("forward"));
        let plain = cast("901", &settings, &GameState::default()).unwrap();
        assert_eq!(plain.commands.cast, "incant 901", "the number alone casts");
        settings.set_stance("zap", "advance").unwrap();
        let zap = cast("zap", &settings, &GameState::default()).unwrap();
        assert_eq!(
            zap.stance.as_deref(),
            Some("advance"),
            "the alias's own wins"
        );
    }

    #[test]
    fn the_stance_option_takes_aimed_spells_offensive_and_hide_follows_its_list() {
        let mut settings = CasterSettings::default();
        assert_eq!(
            cast("901", &settings, &GameState::default())
                .unwrap()
                .stance,
            None
        );
        settings.set_option("stance", "on").unwrap();
        // Minor Shock is aimed; Spirit Warding I is not.
        assert_eq!(
            cast("901", &settings, &GameState::default())
                .unwrap()
                .stance
                .as_deref(),
            Some("offensive")
        );
        assert_eq!(
            cast("101", &settings, &GameState::default())
                .unwrap()
                .stance,
            None
        );
        settings.toggle_hide("901").unwrap();
        assert!(
            !cast("901", &settings, &GameState::default()).unwrap().hide,
            "option off"
        );
        settings.set_option("hide", "on").unwrap();
        assert!(cast("901", &settings, &GameState::default()).unwrap().hide);
    }

    #[test]
    fn conserve_and_safety_refuse_what_cannot_be_cast() {
        let mut settings = CasterSettings::default();
        settings.set_option("conserve", "on").unwrap();
        let here = kobolds(10);
        assert!(cast("901 kobold", &settings, &here).is_ok());
        assert!(cast("901 second kobold", &settings, &here).is_ok());
        assert!(cast("901 other kobold", &settings, &here).is_ok());
        assert!(cast("901 greater kobold", &settings, &here).is_ok());
        assert_eq!(
            cast("901 third kobold", &settings, &here),
            Err("No live target here is third kobold.".to_owned())
        );
        assert!(cast("901 orc", &settings, &here).is_err());
        // Three Minor Shocks at a mana each fit 10; eleven do not.
        assert!(cast("901 kobold 3", &settings, &here).is_ok());
        assert_eq!(
            cast("901 kobold 11", &settings, &here),
            Err("Not enough mana to cast Minor Shock.".to_owned())
        );
        assert!(
            cast("516", &settings, &kobolds(1)).is_ok(),
            "Mana Leech needs 1"
        );

        let mut safe = CasterSettings::default();
        safe.set_option("safety", "on").unwrap();
        assert!(cast("901", &safe, &here).is_ok());
        assert_eq!(
            cast("901", &safe, &GameState::default()),
            Err("No live target here to cast Minor Shock at.".to_owned())
        );
        assert!(
            cast("410", &safe, &GameState::default()).is_err(),
            "attack/area is attack"
        );
        assert!(
            cast("101", &safe, &GameState::default()).is_ok(),
            "not an attack"
        );
    }

    #[test]
    fn a_spell_the_game_says_is_not_known_is_refused() {
        let settings = CasterSettings::default();
        let knows = state(
            "<clearStream id=\"Spells\"/>\n\
             <stream id=\"Spells\">Minor Spiritual:</stream>\n\
             <stream id=\"Spells\">  <a exist=\"-1\" coord=\"1,2\" noun=\"101\">Spirit Warding I</a></stream>\n",
        );
        assert!(cast("101", &settings, &knows).is_ok());
        assert_eq!(
            cast("901", &settings, &knows),
            Err("You do not know Minor Shock.".to_owned())
        );
        assert!(
            cast("901", &settings, &GameState::default()).is_ok(),
            "not listed yet"
        );
    }

    #[test]
    fn a_society_power_sends_its_own_line() {
        let settings = CasterSettings::default();
        let power = cast("9705", &settings, &GameState::default()).unwrap();
        assert_eq!(power.commands.prepare, None);
        assert!(
            power.commands.cast.starts_with("sigil of"),
            "{}",
            power.commands.cast
        );
        assert!(!power.commands.waits, "sent, not waited on");
    }

    #[test]
    fn a_target_is_found_as_the_game_would() {
        let live = [
            "kobold".to_owned(),
            "greater kobold".to_owned(),
            "orc".to_owned(),
        ];
        assert!(found("kobold", &live));
        assert!(found("second kobold", &live));
        assert!(!found("third kobold", &live));
        assert!(
            found("great kobold", &live),
            "a word, then anything, then another"
        );
        assert!(!found("kobold great", &live));
        assert!(!found("troll", &live));
        assert!(found("first orc", &live));
    }
}
