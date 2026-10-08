//! `.bestiary`: the creature codex Hydra carries, read on the command
//! line.
//!
//! The codex is the model's bestiary (`hydra_model::state::creature`):
//! 627 creature templates with where each is found, how it attacks and
//! defends, what it drops, and what players have written about it. Nothing
//! here watches the game: the answers are the same for everyone.
//!
//! `.bestiary <name>` is one creature's entry: its name as typed, else the
//! one creature of that noun, else the one whose name holds the words;
//! several, and they are listed to choose from. `.bestiary here` lists
//! what spawns around the character's room, `level`, `area`, `family`,
//! `undead` and `search` the rest. Every list and entry is a linked table
//! ([`hydra_session::notice::Span`]): a name opens its entry, a level its
//! level, a family its family, a ground's `[go2]` walks there, and the
//! wiki a page.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::Arc;

use hydra_model::state::creature::{self as codex, Area, AttackCategory, Creature, Stat};
use hydra_session::claimant::Claimed;
use hydra_session::notice::Span;
use hydra_session::{Notice, NoticeKind, SessionHandle};

use crate::commands::Handler;

/// What `.bestiary help` says.
const HELP: &[&str] = &[
    "bestiary <name>          one creature's entry: its name, its noun, or words of its name",
    "bestiary here            what spawns around this room",
    "bestiary level <n|a-b>   every creature of that level, or in that band",
    "bestiary area <name>     every creature of a ground whose name holds the words",
    "bestiary family <name>   every creature of a family",
    "bestiary undead          every undead creature",
    "bestiary search <text>   every creature whose name holds the text",
];

/// What a `.bestiary` line asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    Help,
    Entry(String),
    Here,
    Level(i32, i32),
    Area(String),
    Family(String),
    Undead,
    Search(String),
}

/// What `rest`, the line after `bestiary`, asks.
pub(crate) fn asked(rest: &str) -> Result<Asked, String> {
    let rest = rest.trim();
    let (word, after) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    let after = after.trim();
    Ok(match word.to_ascii_lowercase().as_str() {
        "" | "help" => Asked::Help,
        "here" => Asked::Here,
        "undead" => Asked::Undead,
        "level" => {
            let (low, high) = after.split_once('-').unwrap_or((after, after));
            let level = |text: &str| {
                text.trim()
                    .parse::<i32>()
                    .map_err(|_| format!("`{after}` is not a level: 29, or a band, 25-33."))
            };
            Asked::Level(level(low)?, level(high)?)
        }
        "area" if !after.is_empty() => Asked::Area(after.to_owned()),
        "family" if !after.is_empty() => Asked::Family(after.to_owned()),
        "search" if !after.is_empty() => Asked::Search(after.to_owned()),
        "area" | "family" | "search" => {
            return Err(format!("{word} what? .bestiary {word} <words>"));
        }
        _ => Asked::Entry(rest.to_owned()),
    })
}

/// The creatures `name` means: the ones named so, else the ones of that
/// noun, else those whose name holds the words.
fn named(name: &str) -> Vec<&'static Creature> {
    let exact = codex::by_name(name);
    if !exact.is_empty() {
        return exact;
    }
    let by_noun = codex::by_noun(name);
    if !by_noun.is_empty() {
        return by_noun;
    }
    searched(name)
}

/// Every creature whose name holds `text`, in level order.
fn searched(text: &str) -> Vec<&'static Creature> {
    let wanted = text.trim().to_lowercase();
    let mut found: Vec<&Creature> = codex::creatures()
        .filter(|c| c.name.to_lowercase().contains(&wanted))
        .collect();
    found.sort_by_key(|c| (c.level.unwrap_or(i32::MAX), c.name.clone()));
    found
}

/// `creatures` as a table: level, name, family, each a link.
fn listed(heading: &str, mut creatures: Vec<&'static Creature>) -> Notice {
    creatures.sort_by_key(|c| (c.level.unwrap_or(i32::MAX), c.name.clone()));
    let mut lines = vec![vec![Span::plain(heading.to_owned())]];
    if creatures.is_empty() {
        lines.push(vec![Span::plain("  nothing.")]);
    }
    let width = creatures.iter().map(|c| c.name.len()).max().unwrap_or(0);
    for creature in creatures {
        let shown = creature
            .level
            .map_or_else(|| "  ?".to_owned(), |level| format!("{level:>3}"));
        let mut line = vec![
            match creature.level {
                Some(level) => Span::hydra(shown, format!("bestiary level {level}")),
                None => Span::plain(shown),
            },
            Span::plain("  "),
            Span::hydra(
                format!("{:<width$}", creature.name),
                format!("bestiary {}", creature.name),
            ),
        ];
        if let Some(family) = &creature.family {
            line.push(Span::plain("  "));
            line.push(Span::hydra(
                family.clone(),
                format!("bestiary family {family}"),
            ));
        }
        if creature.undead == Some(true) {
            line.push(Span::plain("  undead"));
        }
        lines.push(line);
    }
    Notice::linked(NoticeKind::Info, lines)
}

/// A stat as the entry writes it: exact, or its span.
fn stat(stat: Stat) -> String {
    match stat {
        Stat::Exact(value) => value.to_string(),
        Stat::Range(low, high) => format!("{low}-{high}"),
    }
}

/// Which circle a target defense key is: `wiz_td` is the Wizard's.
fn circle(key: &str) -> &str {
    match key {
        "bar_td" => "Bard",
        "cle_td" => "Cleric",
        "emp_td" => "Empath",
        "pal_td" => "Paladin",
        "ran_td" => "Ranger",
        "sor_td" => "Sorcerer",
        "wiz_td" => "Wizard",
        "mje_td" => "Major Elemental",
        "mne_td" => "Minor Elemental",
        "mjs_td" => "Major Spirit",
        "mns_td" => "Minor Spirit",
        "mnm_td" => "Minor Mental",
        other => other,
    }
}

/// `text` wrapped to lines no wider than `width`, each indented two.
fn wrapped(text: &str, width: usize) -> Vec<Vec<Span>> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.len() + 1 + word.len() > width {
            lines.push(vec![Span::plain(format!("  {line}"))]);
            line.clear();
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(vec![Span::plain(format!("  {line}"))]);
    }
    lines
}

/// One creature's entry, `profession` the character's, whose tips come
/// first.
fn entry(creature: &Creature, profession: Option<&str>) -> Notice {
    let mut lines: Vec<Vec<Span>> = Vec::new();
    let mut head = vec![Span::plain(creature.name.to_uppercase())];
    if let Some(level) = creature.level {
        head.push(Span::plain("  level "));
        head.push(Span::hydra(
            level.to_string(),
            format!("bestiary level {level}"),
        ));
    }
    if !creature.areas.is_empty() {
        head.push(Span::plain("  "));
        head.push(Span::hydra("[map]", format!("map {}", creature.name)));
    }
    lines.push(head);
    if let Some(description) = creature.description() {
        lines.extend(wrapped(description, 70));
    }
    lines.push(identity(creature));
    lines.extend(grounds(creature));
    lines.extend(offense(creature));
    lines.extend(defense(creature));
    lines.extend(treasure(creature));
    for note in &creature.special_notes {
        lines.extend(wrapped(note, 70));
    }
    lines.extend(tips(creature, profession));
    if let Some(url) = &creature.url {
        lines.push(vec![
            Span::plain("Wiki: "),
            Span::url(url.clone(), url.clone()),
        ]);
    }
    Notice::linked(NoticeKind::Info, lines)
}

/// The line that says what it is: family, type, undead, hit points.
fn identity(creature: &Creature) -> Vec<Span> {
    let mut line = Vec::new();
    if let Some(family) = &creature.family {
        line.push(Span::plain("Family: "));
        line.push(Span::hydra(
            family.clone(),
            format!("bestiary family {family}"),
        ));
    }
    if let Some(kind) = &creature.kind {
        line.push(Span::plain(format!("  Type: {kind}")));
    }
    if creature.undead == Some(true) {
        line.push(Span::plain("  Undead"));
    }
    if let Some(hp) = creature.max_hp {
        line.push(Span::plain(format!("  HP: {}", stat(hp))));
    }
    if creature.boss {
        line.push(Span::plain(format!(
            "  Boss{}",
            creature
                .boss_type
                .as_deref()
                .map_or_else(String::new, |kind| format!(" ({kind})"))
        )));
    }
    if line.is_empty() {
        line.push(Span::plain(String::new()));
    }
    line
}

/// Where it is found: each ground, how many rooms, and a `[go2]` to its
/// first.
fn grounds(creature: &Creature) -> Vec<Vec<Span>> {
    if creature.areas.is_empty() {
        return Vec::new();
    }
    let mut lines = vec![vec![Span::plain("Found in:")]];
    let mut by_name: BTreeMap<&str, Vec<&Area>> = BTreeMap::new();
    for area in &creature.areas {
        by_name.entry(area.name.as_str()).or_default().push(area);
    }
    for (name, spans) in by_name {
        let rooms: u32 = spans
            .iter()
            .map(|span| span.uid_high.saturating_sub(span.uid_low) + 1)
            .sum();
        let first = spans.iter().map(|span| span.uid_low).min().unwrap_or(0);
        lines.push(vec![
            Span::plain("  "),
            Span::hydra(name.to_owned(), format!("bestiary area {name}")),
            Span::plain(format!("  {rooms} rooms  ")),
            Span::hydra("[go2]", format!("go2 u{first}")),
        ]);
    }
    lines
}

/// How it attacks: each category that has anything, a line an attack.
fn offense(creature: &Creature) -> Vec<Vec<Span>> {
    let mut lines = Vec::new();
    for category in AttackCategory::ALL {
        let attacks: Vec<_> = creature
            .attacks
            .iter()
            .filter(|attack| attack.category == category)
            .collect();
        if attacks.is_empty() {
            continue;
        }
        lines.push(vec![Span::plain(format!("{}:", category.as_str()))]);
        for attack in attacks {
            let mut said = format!("  {}", attack.name);
            if let Some(strength) = attack.attack_strength {
                let _ = write!(said, "  AS {}", stat(strength));
            }
            if let Some(strength) = attack.casting_strength {
                let _ = write!(said, "  CS {}", stat(strength));
            }
            if let Some(note) = &attack.note {
                let _ = write!(said, "  {note}");
            }
            lines.push(vec![Span::plain(said)]);
        }
    }
    for ability in &creature.abilities {
        let mut said = format!("  {}", ability.name);
        if let Some(notes) = &ability.notes {
            let _ = write!(said, "  {notes}");
        }
        if lines.is_empty() || lines.last().is_none_or(|l| l[0].text != "Abilities:") {
            lines.push(vec![Span::plain("Abilities:")]);
        }
        lines.push(vec![Span::plain(said)]);
    }
    lines
}

/// How it defends: armour, DS by kind, UDF, TD by circle, immunities,
/// its spells and abilities.
fn defense(creature: &Creature) -> Vec<Vec<Span>> {
    let mut parts = Vec::new();
    if let Some(asg) = &creature.asg {
        parts.push(format!("ASG {asg}"));
    }
    for (name, value) in [
        ("Melee DS", creature.melee_ds),
        ("Ranged DS", creature.ranged_ds),
        ("Bolt DS", creature.bolt_ds),
        ("UDF", creature.udf),
    ] {
        if let Some(value) = value {
            parts.push(format!("{name} {}", stat(value)));
        }
    }
    let mut lines = Vec::new();
    if !parts.is_empty() {
        lines.push(vec![Span::plain(format!("Defense: {}", parts.join("  ")))]);
    }
    if !creature.target_defense.is_empty() {
        let td: Vec<String> = creature
            .target_defense
            .iter()
            .map(|(key, value)| format!("{} {}", circle(key), stat(*value)))
            .collect();
        lines.extend(wrapped(&format!("TD: {}", td.join(", ")), 70));
    }
    for (name, list) in [
        ("Immune to", &creature.immunities),
        ("Defensive spells", &creature.defensive_spells),
        ("Special defenses", &creature.special_defenses),
    ] {
        if !list.is_empty() {
            lines.extend(wrapped(&format!("{name}: {}", list.join(", ")), 70));
        }
    }
    if !creature.defensive_abilities.is_empty() {
        let said: Vec<String> = creature
            .defensive_abilities
            .iter()
            .map(|entry| match &entry.note {
                Some(note) => format!("{} ({note})", entry.name),
                None => entry.name.clone(),
            })
            .collect();
        lines.extend(wrapped(
            &format!("Defensive abilities: {}", said.join(", ")),
            70,
        ));
    }
    lines
}

/// What it drops.
fn treasure(creature: &Creature) -> Vec<Vec<Span>> {
    let treasure = &creature.treasure;
    if treasure.is_empty() {
        return Vec::new();
    }
    let mut parts = Vec::new();
    for (name, has) in [
        ("coins", treasure.coins),
        ("gems", treasure.gems),
        ("boxes", treasure.boxes),
        ("magic items", treasure.magic_items),
    ] {
        if has == Some(true) {
            parts.push(name.to_owned());
        }
    }
    if let Some(skin) = &treasure.skin {
        parts.push(format!("skin: {skin}"));
    }
    if treasure.blunt_required == Some(true) {
        parts.push("blunt required".to_owned());
    }
    parts.extend(treasure.armaments.iter().cloned());
    parts.extend(treasure.other.iter().cloned());
    if parts.is_empty() {
        return Vec::new();
    }
    wrapped(&format!("Treasure: {}", parts.join(", ")), 70)
}

/// The tips written about it: the character's profession's first, then
/// the general ones, then the rest.
fn tips(creature: &Creature, profession: Option<&str>) -> Vec<Vec<Span>> {
    let mut lines = Vec::new();
    let own = profession.map(str::to_lowercase);
    let mut sections: Vec<&String> = creature.info.keys().collect();
    sections.sort_by_key(|section| {
        if Some(section.as_str()) == own.as_deref() {
            0
        } else if *section == "general" {
            1
        } else {
            2
        }
    });
    for section in sections {
        for tip in creature.tips(section) {
            lines.extend(wrapped(&format!("{section}: {tip}"), 70));
        }
    }
    lines
}

/// The character's room by the game's number, when the game has said it.
fn room_uid(state: &hydra_model::GameState) -> Option<u32> {
    state.room.id.as_deref()?.trim().parse().ok()
}

/// What `.bestiary` answers to `asked`, for a character in room `uid` of
/// profession `profession`.
pub(crate) fn answered(asked: Asked, uid: Option<u32>, profession: Option<&str>) -> Notice {
    match asked {
        Asked::Help => Notice::table(
            NoticeKind::Info,
            HELP.iter().map(|&line| line.to_owned()).collect(),
        ),
        Asked::Entry(name) => match named(&name).as_slice() {
            [] => Notice::line(
                NoticeKind::Warn,
                format!("The bestiary has no creature like {name}."),
            ),
            [one] => entry(one, profession),
            several => listed(&format!("Creatures like {name}:"), several.to_vec()),
        },
        Asked::Here => match uid {
            Some(uid) => listed(&format!("Found around room {uid}:"), codex::in_room(uid)),
            None => Notice::line(
                NoticeKind::Warn,
                "The game has not said which room this is yet.",
            ),
        },
        Asked::Level(low, high) => {
            let (low, high) = (low.min(high), low.max(high));
            let heading = if low == high {
                format!("Level {low}:")
            } else {
                format!("Levels {low} to {high}:")
            };
            listed(
                &heading,
                codex::creatures()
                    .filter(|c| c.level.is_some_and(|level| (low..=high).contains(&level)))
                    .collect(),
            )
        }
        Asked::Area(name) => {
            let wanted = name.to_lowercase();
            listed(
                &format!("Found in {name}:"),
                codex::creatures()
                    .filter(|c| {
                        c.areas
                            .iter()
                            .any(|area| area.name.to_lowercase().contains(&wanted))
                    })
                    .collect(),
            )
        }
        Asked::Family(name) => {
            let wanted = name.to_lowercase();
            listed(
                &format!("The {name} family:"),
                codex::creatures()
                    .filter(|c| {
                        c.family
                            .as_deref()
                            .is_some_and(|family| family.to_lowercase() == wanted)
                    })
                    .collect(),
            )
        }
        Asked::Undead => listed(
            "The undead:",
            codex::creatures()
                .filter(|c| c.undead == Some(true))
                .collect(),
        ),
        Asked::Search(text) => listed(&format!("Creatures like {text}:"), searched(&text)),
    }
}

/// The `.bestiary` family.
pub(crate) fn family(handle: SessionHandle) -> Handler {
    Arc::new(move |line: &str, _| {
        let line = line.trim();
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        if !word.eq_ignore_ascii_case("bestiary") {
            return None;
        }
        let asked = asked(rest);
        let handle = handle.clone();
        tokio::spawn(async move {
            let notice = match asked {
                Err(why) => Notice::line(NoticeKind::Error, format!("Bestiary: {why}")),
                Ok(asked) => {
                    let snapshot = handle.snapshot().await;
                    let state = snapshot.as_ref().map(|snapshot| &snapshot.state);
                    let uid = state.and_then(room_uid);
                    let profession =
                        state.and_then(|state| state.character.identity.profession.as_deref());
                    answered(asked, uid, profession)
                }
            };
            handle.say_unlogged(notice.answering());
        });
        Some(Claimed::Done)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words after `bestiary` are read as what they ask.
    #[test]
    fn the_line_is_read() {
        assert_eq!(asked(""), Ok(Asked::Help));
        assert_eq!(asked("here"), Ok(Asked::Here));
        assert_eq!(asked("level 29"), Ok(Asked::Level(29, 29)));
        assert_eq!(asked("level 25-33"), Ok(Asked::Level(25, 33)));
        assert!(asked("level high").is_err());
        assert_eq!(
            asked("area the graveyard"),
            Ok(Asked::Area("the graveyard".into()))
        );
        assert!(asked("area").is_err());
        assert_eq!(asked("Agresh bear"), Ok(Asked::Entry("Agresh bear".into())));
    }

    /// A creature's entry is linked: its level, its family, its grounds'
    /// go2, its wiki; and the tips of the character's profession come first.
    #[test]
    fn an_entry_is_linked_and_the_professions_tips_come_first() {
        let notice = answered(Asked::Entry("agresh bear".into()), None, Some("Wizard"));
        let lines = notice.lines();
        assert!(
            lines[0].starts_with("AGRESH BEAR  level 16"),
            "{}",
            lines[0]
        );
        let hydra_session::notice::Body::Linked { spans, .. } = &notice.body else {
            panic!("linked");
        };
        let commands: Vec<String> = spans
            .iter()
            .flatten()
            .filter_map(|span| match &span.link {
                Some(hydra_session::notice::NoticeLink::Hydra(command)) => Some(command.clone()),
                _ => None,
            })
            .collect();
        assert!(
            commands.contains(&"bestiary level 16".to_owned()),
            "{commands:?}"
        );
        assert!(
            commands.contains(&"bestiary family Bear".to_owned()),
            "{commands:?}"
        );
        assert!(
            commands.iter().any(|link| link.starts_with("go2 u")),
            "{commands:?}"
        );
        assert!(lines.iter().any(|line| line.starts_with("Wiki: https://")));
    }

    /// Several creatures of one noun are listed to choose from; a word no
    /// creature has is said so; a level band lists what is in it.
    #[test]
    fn a_noun_of_many_lists_them_and_nothing_is_said_so() {
        let spiders = answered(Asked::Entry("spider".into()), None, None);
        assert!(spiders.lines().len() > 2, "{:?}", spiders.lines());
        assert!(spiders.is_mono());
        let none = answered(Asked::Entry("gorbat".into()), None, None);
        assert_eq!(none.kind, NoticeKind::Warn);
        let band = answered(Asked::Level(33, 25), None, None);
        assert!(band.lines()[0].starts_with("Levels 25 to 33"));
        assert!(band.lines().len() > 1);
        let here = answered(Asked::Here, None, None);
        assert_eq!(here.kind, NoticeKind::Warn);
    }
}
