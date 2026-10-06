//! Conditions: what a character's state is tested for, before a trigger
//! acts, or by itself as a trigger of its own.
//!
//! **A tree, `type`-tagged**, as a controller or hotbar file written for
//! Vellum writes one, so those read as they are:
//!
//! ```toml
//! when = { type = "all", conditions = [
//!     { type = "vital", vital = "health", cmp = "<", value = 50 },
//!     { type = "not", condition = { type = "rt_active" } },
//!     { type = "effect_active", category = "Buffs", name = "Celerity" },
//! ] }
//! ```
//!
//! `all` and `any` hold conditions; `not` turns one over. The tests: an
//! effect up or not (`effect_active`, `effect_inactive`) and how long it
//! has (`effect_time`), roundtime and casttime (`rt_active`, `ct_active`),
//! a status indicator (`indicator`, `standing`, `stunned`, `hidden`...), a
//! vital by percent or amount (`vital`), a body part's wound or scar
//! (`injury`), a spell the vitals pay for (`spell_affordable`), the time of
//! day in the game (`time_of_day`), a hand empty or holding a kind or name
//! of thing (`hand_empty`, `hand_holds`), a spell prepared
//! (`spell_prepared`), and Hydra's own: a flag a trigger set (`flag`), the
//! room by its title (`room`) and the stance (`stance`).
//!
//! **What is not known is false.** A vital not yet told, an effect list the
//! game never filled, an indicator never reported: each test reads false,
//! so `not` of it reads true. An indicator never reported reads inactive,
//! so `{ type = "indicator", id = "poisoned", active = false }` holds from
//! the start.

use std::collections::BTreeMap;

use hydra_model::GameState;
use hydra_model::state::hands::Hand;
use serde::{Deserialize, Serialize};

/// A condition: a test of the character's state, or a group of them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Condition {
    /// Every one holds; none, true.
    All {
        conditions: Vec<Condition>,
    },
    /// One holds; none, false.
    Any {
        conditions: Vec<Condition>,
    },
    /// It does not hold.
    Not {
        condition: Box<Condition>,
    },
    EffectActive {
        category: EffectCategory,
        name: String,
        #[serde(default)]
        name_match: NameMatch,
    },
    EffectInactive {
        category: EffectCategory,
        name: String,
        #[serde(default)]
        name_match: NameMatch,
    },
    /// The seconds an effect has left, compared; false when it is not up
    /// or has no end.
    EffectTime {
        category: EffectCategory,
        name: String,
        #[serde(default)]
        name_match: NameMatch,
        cmp: Cmp,
        seconds: i64,
    },
    RtActive,
    CtActive,
    /// A status indicator by id, as the game names it, `Icon` and case
    /// aside: `standing`, `kneeling`, `stunned`, `hidden`, `webbed`...
    Indicator {
        id: String,
        #[serde(default = "yes")]
        active: bool,
    },
    Vital {
        vital: VitalKind,
        cmp: Cmp,
        value: u32,
        #[serde(default)]
        unit: VitalUnit,
    },
    /// A body part's injury compared to a level: 1-3 a wound, 4-6 a scar,
    /// 0 none.
    Injury {
        area: String,
        cmp: Cmp,
        level: u8,
    },
    /// The spell table states the spell's costs, and the vitals now pay
    /// them; false for a spell it does not know or a vital not told.
    SpellAffordable {
        number: u16,
    },
    /// The part of the day in the game, which keeps US Eastern time.
    TimeOfDay {
        phase: DayPhase,
    },
    HandEmpty {
        #[serde(default)]
        hand: HandSlot,
    },
    /// The hand holds a thing of `item_type` (a kind the object table
    /// names: `weapon`, `gem`...) and of `name`, each when given.
    HandHolds {
        #[serde(default)]
        hand: HandSlot,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        item_type: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(default)]
        name_match: NameMatch,
    },
    /// A spell is prepared, of `name` when given.
    SpellPrepared {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(default)]
        name_match: NameMatch,
    },
    /// A creature's status, where a creature is in question; a character's
    /// conditions have none, and read it false.
    CrtrStatus {
        id: String,
        #[serde(default = "yes")]
        active: bool,
    },
    /// A flag a trigger set is up.
    Flag {
        name: String,
        #[serde(default = "yes")]
        active: bool,
    },
    /// The room's title.
    Room {
        name: String,
        #[serde(default)]
        name_match: NameMatch,
    },
    /// The stance: `offensive`, `advance`, `forward`, `neutral`, `guarded`,
    /// `defensive`.
    Stance {
        stance: String,
    },
}

const fn yes() -> bool {
    true
}

/// An effect list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EffectCategory {
    Buffs,
    Debuffs,
    Cooldowns,
    ActiveSpells,
}

impl EffectCategory {
    /// The game's name for its list.
    #[must_use]
    pub const fn dialog(self) -> &'static str {
        match self {
            Self::Buffs => "Buffs",
            Self::Debuffs => "Debuffs",
            Self::Cooldowns => "Cooldowns",
            Self::ActiveSpells => "Active Spells",
        }
    }
}

/// How a name is matched, case aside.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NameMatch {
    #[default]
    Exact,
    Contains,
}

impl NameMatch {
    pub(crate) fn matches(self, hay: &str, needle: &str) -> bool {
        let (hay, needle) = (hay.to_lowercase(), needle.to_lowercase());
        match self {
            Self::Exact => hay == needle,
            Self::Contains => hay.contains(&needle),
        }
    }
}

/// A comparison, written as its sign.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cmp {
    #[serde(rename = "<")]
    Lt,
    #[serde(rename = "<=")]
    Le,
    #[serde(rename = ">")]
    Gt,
    #[serde(rename = ">=")]
    Ge,
}

impl Cmp {
    #[must_use]
    pub const fn holds(self, left: i64, right: i64) -> bool {
        match self {
            Self::Lt => left < right,
            Self::Le => left <= right,
            Self::Gt => left > right,
            Self::Ge => left >= right,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VitalKind {
    Health,
    Mana,
    Stamina,
    Spirit,
}

impl VitalKind {
    const fn id(self) -> &'static str {
        match self {
            Self::Health => "health",
            Self::Mana => "mana",
            Self::Stamina => "stamina",
            Self::Spirit => "spirit",
        }
    }
}

/// A vital by percent, or by its amount.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VitalUnit {
    #[default]
    Percent,
    Absolute,
}

/// The parts of the game's day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DayPhase {
    Dawn,
    Day,
    Dusk,
    Night,
}

impl DayPhase {
    /// The part of the day at `hour`, 0 to 23, on the Eastern clock: dawn
    /// from 6, day from 8, dusk from 18, night from 20.
    #[must_use]
    pub const fn at_hour(hour: u8) -> Self {
        match hour % 24 {
            6..=7 => Self::Dawn,
            8..=17 => Self::Day,
            18..=19 => Self::Dusk,
            _ => Self::Night,
        }
    }

    /// The part of the day at `unix` seconds; none when the Eastern clock
    /// cannot be read.
    #[must_use]
    pub fn at(unix: i64) -> Option<Self> {
        let zone = jiff::tz::TimeZone::get("America/New_York").ok()?;
        let time = jiff::Timestamp::from_second(unix).ok()?.to_zoned(zone);
        u8::try_from(time.hour()).ok().map(Self::at_hour)
    }
}

/// Which hand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandSlot {
    #[default]
    Right,
    Left,
    /// Left or right.
    Either,
    /// The spell prepared.
    Spell,
}

/// The flags triggers set, each until a server second or until cleared.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Flags {
    up: BTreeMap<String, Option<u32>>,
}

impl Flags {
    /// `name` set, until the server second `until` when given.
    pub fn set(&mut self, name: &str, until: Option<u32>) {
        self.up.insert(name.to_lowercase(), until);
    }

    /// `name` cleared.
    pub fn clear(&mut self, name: &str) {
        self.up.remove(&name.to_lowercase());
    }

    /// Whether `name` is up at server second `now`.
    #[must_use]
    pub fn is_up(&self, name: &str, now: Option<u32>) -> bool {
        match self.up.get(&name.to_lowercase()) {
            Some(Some(until)) => now.is_some_and(|now| now < *until),
            Some(None) => true,
            None => false,
        }
    }

    /// The flags up at `now`, by name, each with the seconds it has left;
    /// none for one set until cleared.
    pub fn lit(&self, now: Option<u32>) -> impl Iterator<Item = (&str, Option<u32>)> {
        self.up.iter().filter_map(move |(name, until)| match until {
            None => Some((name.as_str(), None)),
            Some(until) => {
                let now = now?;
                (now < *until).then(|| (name.as_str(), Some(until - now)))
            }
        })
    }

    /// The flags up at `now`, by name.
    pub fn names(&self, now: Option<u32>) -> impl Iterator<Item = &str> {
        self.up
            .iter()
            .filter(move |(_, until)| until.is_none_or(|until| now.is_some_and(|now| now < until)))
            .map(|(name, _)| name.as_str())
    }
}

/// A condition watched for the moment it comes to hold: it acts then, and
/// again only once it has not held for its rearm. The first look only
/// learns where it stands, so what already holds as a character is first
/// seen does not act.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Edge {
    last: Option<bool>,
    spent: bool,
    false_since: Option<std::time::Instant>,
}

impl Edge {
    /// It `holds` at `now`: whether it acts, its rearm `rearm`.
    pub fn observe(
        &mut self,
        holds: bool,
        now: std::time::Instant,
        rearm: std::time::Duration,
    ) -> bool {
        let was = self.last.replace(holds);
        if holds {
            self.false_since = None;
            if was == Some(false) && !self.spent {
                self.spent = true;
                return true;
            }
            return false;
        }
        let since = *self.false_since.get_or_insert(now);
        if self.spent && now.saturating_duration_since(since) >= rearm {
            self.spent = false;
        }
        false
    }
}

/// What a condition is tested against: the character's state, the flags
/// up, and the time.
#[derive(Clone, Copy, Debug)]
pub struct World<'a> {
    pub state: &'a GameState,
    pub flags: &'a Flags,
    /// The custom statuses lit, which `indicator` reads as the game's.
    pub statuses: &'a Flags,
    /// The wall clock's seconds, for the time of day.
    pub unix: i64,
}

impl Condition {
    /// Whether it holds in `world`.
    #[must_use]
    pub fn holds(&self, world: &World<'_>) -> bool {
        let state = world.state;
        let now = state.game_time_now();
        match self {
            Self::All { conditions } => conditions.iter().all(|one| one.holds(world)),
            Self::Any { conditions } => conditions.iter().any(|one| one.holds(world)),
            Self::Not { condition } => !condition.holds(world),
            Self::EffectActive {
                category,
                name,
                name_match,
            } => effect_up(state, (*category, name, *name_match), now),
            Self::EffectInactive {
                category,
                name,
                name_match,
            } => {
                state.effects.saw_category(category.dialog())
                    && !effect_up(state, (*category, name, *name_match), now)
            }
            Self::EffectTime {
                category,
                name,
                name_match,
                cmp,
                seconds,
            } => now.is_some_and(|now| {
                state
                    .effects
                    .in_category(category.dialog())
                    .filter(|(_, effect)| name_match.matches(&effect.text, name))
                    .filter_map(|(id, _)| state.effects.remaining(id, now))
                    .any(|left| cmp.holds(i64::from(left), *seconds))
            }),
            Self::RtActive => state.in_roundtime() == Some(true),
            Self::CtActive => state.in_casttime() == Some(true),
            Self::Indicator { id, active } => {
                let lit = state.status.get(id) || world.statuses.is_up(id, now);
                lit == *active
            }
            Self::Vital {
                vital,
                cmp,
                value,
                unit,
            } => {
                let told = state.vital(vital.id());
                let amount = match unit {
                    VitalUnit::Percent => told.map(|vital| i64::from(vital.percent)),
                    VitalUnit::Absolute => told.and_then(|vital| vital.current).map(i64::from),
                };
                amount.is_some_and(|amount| cmp.holds(amount, i64::from(*value)))
            }
            Self::Injury { area, cmp, level } => {
                cmp.holds(i64::from(injury_level(state, area)), i64::from(*level))
            }
            Self::SpellAffordable { number } => affordable(state, *number),
            Self::TimeOfDay { phase } => DayPhase::at(world.unix) == Some(*phase),
            Self::HandEmpty { hand } => match hand {
                HandSlot::Right => state.right_hand == Hand::Empty,
                HandSlot::Left => state.left_hand == Hand::Empty,
                HandSlot::Either => {
                    state.right_hand == Hand::Empty || state.left_hand == Hand::Empty
                }
                HandSlot::Spell => prepared(state).is_none(),
            },
            Self::HandHolds {
                hand,
                item_type,
                name,
                name_match,
            } => holds_in_hand(
                state,
                *hand,
                (item_type.as_deref(), name.as_deref()),
                *name_match,
            ),
            Self::SpellPrepared { name, name_match } => prepared(state).is_some_and(|spell| {
                name.as_deref()
                    .is_none_or(|needle| name_match.matches(spell, needle))
            }),
            Self::CrtrStatus { .. } => false,
            Self::Flag { name, active } => world.flags.is_up(name, now) == *active,
            Self::Room { name, name_match } => in_room(state, name, *name_match),
            Self::Stance { stance } => in_stance(state, stance),
        }
    }
}

/// The injury of the body part `area`: 1-3 its wound, 4-6 its scar, 0
/// none.
fn injury_level(state: &GameState, area: &str) -> u8 {
    state.character.injuries.get(area).map_or(0, |injury| {
        if injury.wound > 0 {
            injury.wound
        } else if injury.scar > 0 {
            injury.scar + 3
        } else {
            0
        }
    })
}

/// Whether the room's title, or a part of it between commas, is `name`.
fn in_room(state: &GameState, name: &str, name_match: NameMatch) -> bool {
    let Some(title) = state.room.title.as_deref() else {
        return false;
    };
    let title = title.trim().trim_start_matches('[').trim_end_matches(']');
    let title = title.split(" - ").next().unwrap_or(title);
    title
        .split(", ")
        .chain(std::iter::once(title))
        .any(|part| name_match.matches(part.trim(), name))
}

/// Whether the stance is `stance`.
fn in_stance(state: &GameState, stance: &str) -> bool {
    state
        .character
        .stance
        .as_deref()
        .and_then(|now| now.split_whitespace().next())
        .is_some_and(|word| word.eq_ignore_ascii_case(stance))
}

/// Whether an effect named so is up in its list at server second `now`.
fn effect_up(
    state: &GameState,
    (category, name, name_match): (EffectCategory, &str, NameMatch),
    now: Option<u32>,
) -> bool {
    let Some(now) = now else {
        return false;
    };
    state
        .effects
        .in_category(category.dialog())
        .filter(|(_, effect)| name_match.matches(&effect.text, name))
        .any(|(id, _)| state.effects.active(id, now) == Some(true))
}

/// The spell prepared, by name; none for none.
fn prepared(state: &GameState) -> Option<&str> {
    state
        .prepared
        .as_deref()
        .map(str::trim)
        .filter(|spell| !spell.is_empty() && !spell.eq_ignore_ascii_case("none"))
}

/// What a hand holds: its name and noun; none for empty or not told.
fn held(hand: &Hand) -> Option<(&str, &str)> {
    match hand {
        Hand::Holding { noun, name, .. } => Some((name.as_str(), noun.as_deref().unwrap_or(""))),
        _ => None,
    }
}

fn holds_in_hand(
    state: &GameState,
    hand: HandSlot,
    (kind, name): (Option<&str>, Option<&str>),
    name_match: NameMatch,
) -> bool {
    let check = |hand: &Hand| {
        let Some((held_name, noun)) = held(hand) else {
            return false;
        };
        let of_kind = kind.is_none_or(|kind| {
            hydra_model::state::gameobj::classify(noun, held_name)
                .types
                .iter()
                .any(|is| is.eq_ignore_ascii_case(kind))
        });
        of_kind && name.is_none_or(|needle| name_match.matches(held_name, needle))
    };
    match hand {
        HandSlot::Right => check(&state.right_hand),
        HandSlot::Left => check(&state.left_hand),
        HandSlot::Either => check(&state.right_hand) || check(&state.left_hand),
        HandSlot::Spell => {
            kind.is_none()
                && prepared(state).is_some_and(|spell| {
                    name.is_none_or(|needle| name_match.matches(spell, needle))
                })
        }
    }
}

/// Whether the vitals now pay the spell `number`'s stated costs.
fn affordable(state: &GameState, number: u16) -> bool {
    let Some(spell) = hydra_model::spells::spell(number) else {
        return false;
    };
    let pays = |cost: Option<u16>, vital: &str| {
        cost.is_none_or(|cost| {
            state
                .vital(vital)
                .and_then(|vital| vital.current)
                .is_some_and(|now| now >= i32::from(cost))
        })
    };
    pays(spell.mana, "mana") && pays(spell.spirit, "spirit") && pays(spell.stamina, "stamina")
}

#[cfg(test)]
mod tests;
