//! The editor's words for a button's states: each condition and each look
//! as a sentence; the states offered in one click, and those a button's
//! command suggests; and a state that can never win, below one that holds
//! whenever it does.

use hydra_ui::condition::{
    Cmp, Condition, DayPhase, EffectCategory, HandSlot, NameMatch, ResourceKind, TargetKindName,
    VitalKind, VitalUnit,
};
use hydra_ui::hotbar::{ButtonState, Countdown, Countdowns, Style};

/// A condition, said: `in roundtime`, `health below 50%`, `not hidden`.
pub(crate) fn condition(when: &Condition) -> String {
    match when {
        Condition::All { conditions } if conditions.is_empty() => "always".to_owned(),
        Condition::Any { conditions } if conditions.is_empty() => "never".to_owned(),
        Condition::All { conditions } | Condition::Any { conditions } if conditions.len() == 1 => {
            condition(&conditions[0])
        }
        Condition::All { conditions } => joined(conditions, " and "),
        Condition::Any { conditions } => joined(conditions, " or "),
        Condition::Not { condition: inner } => not(inner),
        Condition::EffectActive { name, .. } => format!("{} is up", named(name)),
        Condition::EffectInactive { name, .. } => format!("{} is not up", named(name)),
        Condition::EffectTime {
            name, cmp, seconds, ..
        } => format!("{} has {} {seconds} s left", named(name), compared(*cmp)),
        Condition::RtActive => "in roundtime".to_owned(),
        Condition::CtActive => "in casttime".to_owned(),
        Condition::Indicator { id, active: true } => id.clone(),
        Condition::Indicator { id, active: false } => format!("not {id}"),
        Condition::Vital {
            vital,
            cmp,
            value,
            unit,
        } => format!(
            "{} {} {value}{}",
            vital_name(*vital),
            compared(*cmp),
            match unit {
                VitalUnit::Percent => "%",
                VitalUnit::Absolute => "",
            }
        ),
        Condition::Injury { area, cmp, level } => {
            format!("{area}'s injury {} {level}", compared(*cmp))
        }
        Condition::SpellAffordable { number } => format!("{} is affordable", spell(*number)),
        Condition::TimeOfDay { phase } => format!("it is {}", phase_name(*phase)),
        Condition::HandEmpty { hand } => format!("{} is empty", hand_name(*hand)),
        Condition::HandHolds {
            hand,
            item_type,
            name,
            ..
        } => {
            let what = [item_type.as_deref(), name.as_deref()]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" ");
            let what = if what.is_empty() { "something" } else { &what };
            format!("{} holds {what}", hand_name(*hand))
        }
        Condition::SpellPrepared { name: None, .. } => "a spell is prepared".to_owned(),
        Condition::SpellPrepared {
            name: Some(name), ..
        } => format!("{name} is prepared"),
        Condition::Flag { name, active: true } => format!("flag {name} is set"),
        Condition::Flag {
            name,
            active: false,
        } => format!("flag {name} is not set"),
        Condition::Room { name, .. } => format!("in {}", named(name)),
        Condition::Stance { stance } => format!("stance {stance}"),
        beyond => beyond_said(beyond),
    }
}

/// A test of Hydra's own as a sentence: the encumbrance, a resource, the
/// target, the room's creatures.
fn beyond_said(when: &Condition) -> String {
    match when {
        Condition::CrtrStatus { id, active: true } => format!("the target is {id}"),
        Condition::CrtrStatus { id, active: false } => format!("the target is not {id}"),
        Condition::Encumbrance { cmp, percent } => {
            format!("encumbrance {} {percent}%", compared(*cmp))
        }
        Condition::Resource {
            resource,
            cmp,
            value,
        } => format!("{} {} {value}", resource_name(*resource), compared(*cmp)),
        Condition::TargetFlag { flag, active: true } => format!("the target is {flag}"),
        Condition::TargetFlag {
            flag,
            active: false,
        } => format!("the target is not {flag}"),
        Condition::TargetKind { kind } => format!(
            "the target is {}",
            match kind {
                TargetKindName::Undead => "undead",
                TargetKindName::Living => "living",
                TargetKindName::Noncorporeal => "noncorporeal",
            }
        ),
        Condition::TargetHealth { cmp, percent } => {
            format!("the target's health {} {percent}%", compared(*cmp))
        }
        Condition::Creatures {
            cmp,
            count,
            hostile,
        } => format!(
            "{} {} {count}",
            if *hostile {
                "creatures to attack"
            } else {
                "creatures in the room"
            },
            compared(*cmp)
        ),
        Condition::RoomHolds { name, .. } => format!("the room holds {}", named(name)),
        Condition::RoomSpell { spell } => format!("{spell} is laid here"),
        _ => String::new(),
    }
}

/// `inner`, turned over.
fn not(inner: &Condition) -> String {
    match inner {
        Condition::RtActive => "not in roundtime".to_owned(),
        Condition::CtActive => "not in casttime".to_owned(),
        Condition::SpellAffordable { number } => format!("{} is not affordable", spell(*number)),
        Condition::EffectActive { name, .. } => format!("{} is not up", named(name)),
        Condition::Indicator { id, active } => condition(&Condition::Indicator {
            id: id.clone(),
            active: !active,
        }),
        other => format!("not ({})", condition(other)),
    }
}

fn joined(conditions: &[Condition], with: &str) -> String {
    conditions
        .iter()
        .map(condition)
        .collect::<Vec<_>>()
        .join(with)
}

fn named(name: &str) -> String {
    if name.trim().is_empty() {
        "(no name)".to_owned()
    } else {
        name.trim().to_owned()
    }
}

fn compared(cmp: Cmp) -> &'static str {
    match cmp {
        Cmp::Lt => "below",
        Cmp::Le => "at most",
        Cmp::Gt => "above",
        Cmp::Ge => "at least",
    }
}

const fn resource_name(resource: ResourceKind) -> &'static str {
    match resource {
        ResourceKind::ShadowEssence => "shadow essence",
        ResourceKind::ResourceWeekly => "society resource this week",
        ResourceKind::ResourceTotal => "society resource in all",
        ResourceKind::CovertArts => "covert arts charges",
    }
}

const fn vital_name(vital: VitalKind) -> &'static str {
    match vital {
        VitalKind::Health => "health",
        VitalKind::Mana => "mana",
        VitalKind::Stamina => "stamina",
        VitalKind::Spirit => "spirit",
    }
}

const fn phase_name(phase: DayPhase) -> &'static str {
    match phase {
        DayPhase::Dawn => "dawn",
        DayPhase::Day => "day",
        DayPhase::Dusk => "dusk",
        DayPhase::Night => "night",
    }
}

const fn hand_name(hand: HandSlot) -> &'static str {
    match hand {
        HandSlot::Right => "the right hand",
        HandSlot::Left => "the left hand",
        HandSlot::Either => "a hand",
        HandSlot::Spell => "the spell hand",
    }
}

/// A spell by number, with its name when the table knows it.
fn spell(number: u16) -> String {
    hydra_model::spells::spell(number).map_or_else(
        || number.to_string(),
        |spell| format!("{number} {}", spell.name),
    )
}

/// What a countdown counts, said.
pub(crate) fn countdown(countdown: &Countdown) -> String {
    match countdown {
        Countdown::Roundtime => "roundtime".to_owned(),
        Countdown::Casttime => "casttime".to_owned(),
        Countdown::Effect { name, .. } => format!("{}'s time", named(name)),
        Countdown::RoomSpell { spell } => format!("the room's {spell}"),
    }
}

/// What countdowns count, said: `Barkskin's time, then Barkskin's time`.
pub(crate) fn countdowns(counts: &Countdowns) -> String {
    counts
        .0
        .iter()
        .map(|timer| countdown(&timer.countdown))
        .collect::<Vec<_>>()
        .join(", then ")
}

/// A state's look and what it does, said: `dimmed, counts down roundtime`.
pub(crate) fn look(style: &Style, counts: &Countdowns, command: Option<&str>) -> String {
    let mut said = Vec::new();
    if style.dim {
        said.push("dimmed".to_owned());
    }
    if let Some(label) = &style.label {
        said.push(format!("reads \u{201c}{label}\u{201d}"));
    }
    if let Some(fg) = &style.fg {
        said.push(format!("text {fg}"));
    }
    if let Some(bg) = &style.bg {
        said.push(format!("ground {bg}"));
    }
    if !counts.is_empty() {
        said.push(format!("counts down {}", countdowns(counts)));
    }
    if let Some(command) = command {
        said.push(format!("sends \u{201c}{command}\u{201d}"));
    }
    if said.is_empty() {
        "plain".to_owned()
    } else {
        said.join(", ")
    }
}

/// A state, said: `While in roundtime: dimmed, counts down roundtime.`
pub(crate) fn state(state: &ButtonState) -> String {
    format!(
        "While {}: {}.",
        condition(&state.when),
        look(&state.style, &state.countdown, state.command.as_deref())
    )
}

/// A state offered in one click: its name in the menu, and the state.
pub(crate) struct Offered {
    pub(crate) name: String,
    pub(crate) state: ButtonState,
}

fn dimmed() -> Style {
    Style {
        dim: true,
        ..Style::default()
    }
}

fn lit(fg: &str) -> Style {
    Style {
        fg: Some(fg.to_owned()),
        ..Style::default()
    }
}

/// Lit, the colour a state that says the character is so is drawn.
const LIT: &str = "#80ff80";

/// The states the Add menu offers, for a button that sends `command`.
pub(crate) fn offered(command: &str) -> Vec<Offered> {
    let number = spell_number(command).unwrap_or(101);
    let effect = |category: EffectCategory| Countdown::Effect {
        category,
        name: String::new(),
        name_match: NameMatch::Contains,
    };
    let one = |name: &str, when: Condition, style: Style, countdown: Option<Countdown>| Offered {
        name: name.to_owned(),
        state: ButtonState {
            when,
            style,
            countdown: countdown.into(),
            command: None,
        },
    };
    vec![
        one(
            "Dim during roundtime",
            Condition::RtActive,
            dimmed(),
            Some(Countdown::Roundtime),
        ),
        one(
            "Dim during casttime",
            Condition::CtActive,
            dimmed(),
            Some(Countdown::Casttime),
        ),
        one(
            "Dim when a spell can't be afforded",
            not_affordable(number),
            dimmed(),
            None,
        ),
        one(
            "Count down an effect while it is up",
            Condition::EffectActive {
                category: EffectCategory::ActiveSpells,
                name: String::new(),
                name_match: NameMatch::Contains,
            },
            lit(LIT),
            Some(effect(EffectCategory::ActiveSpells)),
        ),
        one(
            "Dim while on cooldown",
            Condition::EffectActive {
                category: EffectCategory::Cooldowns,
                name: String::new(),
                name_match: NameMatch::Contains,
            },
            dimmed(),
            Some(effect(EffectCategory::Cooldowns)),
        ),
        one("Light up while hidden", indicator("hidden"), lit(LIT), None),
        one("Dim while stunned", indicator("stunned"), dimmed(), None),
        one(
            "Light up while a stance",
            Condition::Stance {
                stance: "offensive".to_owned(),
            },
            lit(LIT),
            None,
        ),
        one(
            "Warn when health is low",
            Condition::Vital {
                vital: VitalKind::Health,
                cmp: Cmp::Lt,
                value: 50,
                unit: VitalUnit::Percent,
            },
            Style {
                bg: Some("#802020".to_owned()),
                ..Style::default()
            },
            None,
        ),
    ]
}

fn indicator(id: &str) -> Condition {
    Condition::Indicator {
        id: id.to_owned(),
        active: true,
    }
}

fn not_affordable(number: u16) -> Condition {
    Condition::Not {
        condition: Box::new(Condition::SpellAffordable { number }),
    }
}

/// The spell a command casts or prepares, by number: `incant 909`,
/// `prep 101`, `cast 909 at kobold`, `channel 1700`.
fn spell_number(command: &str) -> Option<u16> {
    let mut words = command.split_whitespace();
    let verb = words.next()?.to_ascii_lowercase();
    let casts = ["incant", "prep", "prepare", "cast", "channel", "evoke"];
    if !casts.iter().any(|cast| verb == *cast) {
        return None;
    }
    words.next()?.parse().ok()
}

/// The states a button that sends `command` is suggested, none of them in
/// `has` already: what its command makes likely.
pub(crate) fn suggested(command: &str, has: &[ButtonState]) -> Vec<Offered> {
    let verb = command
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let second = command
        .split_whitespace()
        .nth(1)
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mut offers = Vec::new();
    let offer =
        |name: String, when: Condition, style: Style, countdown: Option<Countdown>| Offered {
            name,
            state: ButtonState {
                when,
                style,
                countdown: countdown.into(),
                command: None,
            },
        };
    if let Some(number) = spell_number(command) {
        offers.push(offer(
            format!("Dim when {} can't be afforded", spell(number)),
            not_affordable(number),
            dimmed(),
            None,
        ));
        offers.push(offer(
            "Dim during casttime".to_owned(),
            Condition::CtActive,
            dimmed(),
            Some(Countdown::Casttime),
        ));
        if let Some(found) = hydra_model::spells::spell(number) {
            offers.push(offer(
                format!("Count down {} while it is up", found.name),
                Condition::EffectActive {
                    category: EffectCategory::ActiveSpells,
                    name: found.name.clone(),
                    name_match: NameMatch::Exact,
                },
                lit(LIT),
                Some(Countdown::Effect {
                    category: EffectCategory::ActiveSpells,
                    name: found.name.clone(),
                    name_match: NameMatch::Exact,
                }),
            ));
        }
    }
    let lights = [
        ("hide", "hidden"),
        ("kneel", "kneeling"),
        ("sit", "sitting"),
        ("stand", "standing"),
        ("lie", "prone"),
        ("join", "joined"),
    ];
    if let Some((_, id)) = lights.iter().find(|(word, _)| verb == *word) {
        offers.push(offer(
            format!("Light up while {id}"),
            indicator(id),
            lit(LIT),
            None,
        ));
    }
    if verb == "stance" && !second.is_empty() {
        offers.push(offer(
            format!("Light up while in stance {second}"),
            Condition::Stance { stance: second },
            lit(LIT),
            None,
        ));
    }
    let swings = [
        "attack", "ambush", "fire", "kill", "feint", "mstrike", "hide", "search", "forage",
    ];
    if swings.iter().any(|swing| verb == *swing) {
        offers.push(offer(
            "Dim during roundtime".to_owned(),
            Condition::RtActive,
            dimmed(),
            Some(Countdown::Roundtime),
        ));
    }
    offers.retain(|offered| !has.iter().any(|state| state.when == offered.state.when));
    offers
}

/// Of `states`, in order, the state above each that holds whenever it
/// does, so that it never wins: by place, for each state.
pub(crate) fn shadowed(states: &[ButtonState]) -> Vec<Option<usize>> {
    states
        .iter()
        .enumerate()
        .map(|(at, state)| {
            states[..at]
                .iter()
                .position(|above| implies(&state.when, &above.when))
        })
        .collect()
}

/// Whether `below` holding means `above` holds: the same test; `above`
/// always true; or a vital or an injury past a nearer mark the same way.
fn implies(below: &Condition, above: &Condition) -> bool {
    if below == above {
        return true;
    }
    match (below, above) {
        (_, Condition::All { conditions }) if conditions.is_empty() => true,
        (
            Condition::Vital {
                vital,
                cmp,
                value,
                unit,
            },
            Condition::Vital {
                vital: vital_above,
                cmp: cmp_above,
                value: value_above,
                unit: unit_above,
            },
        ) if vital == vital_above && unit == unit_above => {
            past(*cmp, i64::from(*value), *cmp_above, i64::from(*value_above))
        }
        (
            Condition::Injury { area, cmp, level },
            Condition::Injury {
                area: area_above,
                cmp: cmp_above,
                level: level_above,
            },
        ) if area == area_above => {
            past(*cmp, i64::from(*level), *cmp_above, i64::from(*level_above))
        }
        _ => false,
    }
}

/// Whether every number `cmp value` holds for also holds `cmp_above
/// value_above`, on whole numbers.
fn past(cmp: Cmp, value: i64, cmp_above: Cmp, value_above: i64) -> bool {
    // As bounds on whole numbers: below `< v` is `<= v-1`.
    let most = |cmp: Cmp, value: i64| match cmp {
        Cmp::Lt => Some(value - 1),
        Cmp::Le => Some(value),
        Cmp::Gt | Cmp::Ge => None,
    };
    let least = |cmp: Cmp, value: i64| match cmp {
        Cmp::Gt => Some(value + 1),
        Cmp::Ge => Some(value),
        Cmp::Lt | Cmp::Le => None,
    };
    match (most(cmp, value), most(cmp_above, value_above)) {
        (Some(most), Some(most_above)) => return most <= most_above,
        (None, None) => {}
        _ => return false,
    }
    match (least(cmp, value), least(cmp_above, value_above)) {
        (Some(least), Some(least_above)) => least >= least_above,
        _ => false,
    }
}

#[cfg(test)]
mod tests;
