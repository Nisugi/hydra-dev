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
//! room by its title (`room`) and the stance (`stance`); the encumbrance
//! (`encumbrance`) and a counted resource (`resource`); and the target --
//! the first creature in the room the character may attack -- its status
//! (`crtr_status`), its classification (`target_flag`), its kind from the
//! bestiary (`target_kind`) and its health (`target_health`); and how many
//! creatures the room holds (`creatures`).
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
        /// The conditions.
        conditions: Vec<Condition>,
    },
    /// One holds; none, false.
    Any {
        /// The conditions.
        conditions: Vec<Condition>,
    },
    /// It does not hold.
    Not {
        /// The condition turned over.
        condition: Box<Condition>,
    },
    /// An effect is up.
    EffectActive {
        /// The list it is on.
        category: EffectCategory,
        /// Its name.
        name: String,
        /// How the name is matched.
        #[serde(default)]
        name_match: NameMatch,
    },
    /// An effect is not up.
    EffectInactive {
        /// The list it would be on.
        category: EffectCategory,
        /// Its name.
        name: String,
        /// How the name is matched.
        #[serde(default)]
        name_match: NameMatch,
    },
    /// The seconds an effect has left, compared; false when it is not up
    /// or has no end.
    EffectTime {
        /// The list it is on.
        category: EffectCategory,
        /// Its name.
        name: String,
        /// How the name is matched.
        #[serde(default)]
        name_match: NameMatch,
        /// How its seconds left are compared to `seconds`.
        cmp: Cmp,
        /// The seconds compared to.
        seconds: i64,
    },
    /// Roundtime is running.
    RtActive,
    /// Casttime is running.
    CtActive,
    /// A status indicator by id, as the game names it, `Icon` and case
    /// aside: `standing`, `kneeling`, `stunned`, `hidden`, `webbed`...
    Indicator {
        /// The indicator's id.
        id: String,
        /// Whether it is lit; unwritten, lit.
        #[serde(default = "yes")]
        active: bool,
    },
    /// A vital compared to a value.
    Vital {
        /// Which vital.
        vital: VitalKind,
        /// How it is compared to `value`.
        cmp: Cmp,
        /// The value compared to, in `unit`.
        value: u32,
        /// Percent or amount; unwritten, percent.
        #[serde(default)]
        unit: VitalUnit,
    },
    /// A body part's injury compared to a level: 1-3 a wound, 4-6 a scar,
    /// 0 none.
    Injury {
        /// The body part, by the injury window's id for it.
        area: String,
        /// How its level is compared to `level`.
        cmp: Cmp,
        /// The level compared to.
        level: u8,
    },
    /// The spell table states the spell's costs, and the vitals now pay
    /// them; false for a spell it does not know or a vital not told.
    SpellAffordable {
        /// The spell's number.
        number: u16,
    },
    /// The part of the day in the game, which keeps US Eastern time.
    TimeOfDay {
        /// The part of the day.
        phase: DayPhase,
    },
    /// A hand holds nothing.
    HandEmpty {
        /// Which hand; unwritten, the right.
        #[serde(default)]
        hand: HandSlot,
    },
    /// The hand holds a thing of `item_type` (a kind the object table
    /// names: `weapon`, `gem`...) and of `name`, each when given.
    HandHolds {
        /// Which hand; unwritten, the right.
        #[serde(default)]
        hand: HandSlot,
        /// The kind of thing, when it matters.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        item_type: Option<String>,
        /// The thing's name, when it matters.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        /// How the name is matched.
        #[serde(default)]
        name_match: NameMatch,
    },
    /// A spell is prepared, of `name` when given.
    SpellPrepared {
        /// The spell's name, when it matters.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        /// How the name is matched.
        #[serde(default)]
        name_match: NameMatch,
    },
    /// A creature's status, where a creature is in question; a character's
    /// conditions have none, and read it false.
    CrtrStatus {
        /// The status's id.
        id: String,
        /// Whether it is on; unwritten, on.
        #[serde(default = "yes")]
        active: bool,
    },
    /// A flag a trigger set is up.
    Flag {
        /// The flag's name.
        name: String,
        /// Whether it is up; unwritten, up.
        #[serde(default = "yes")]
        active: bool,
    },
    /// The room's title.
    Room {
        /// The title.
        name: String,
        /// How the title is matched.
        #[serde(default)]
        name_match: NameMatch,
    },
    /// The stance: `offensive`, `advance`, `forward`, `neutral`, `guarded`,
    /// `defensive`.
    Stance {
        /// The stance's name.
        stance: String,
    },
    /// The encumbrance, by percent.
    Encumbrance {
        /// How it is compared to `percent`.
        cmp: Cmp,
        /// The percent compared to.
        percent: u32,
    },
    /// A counted resource the character has.
    Resource {
        /// Which.
        resource: ResourceKind,
        /// How it is compared to `value`.
        cmp: Cmp,
        /// The amount compared to.
        value: u32,
    },
    /// The target's classification, as the game states it: `hostile`,
    /// `disengaged`, `dead`, `sympathetic`, `ascended`, `inferior`,
    /// `AscensionBoss`, `MiniBoss`, `challenging`, `rider`, `mount`.
    TargetFlag {
        /// The flag's name, as the wire writes it.
        flag: String,
        /// Whether it is set; unwritten, set.
        #[serde(default = "yes")]
        active: bool,
    },
    /// The target's kind, from the bestiary by its name.
    TargetKind {
        /// Which kind.
        kind: TargetKindName,
    },
    /// The target's health, by percent of what it has at most.
    TargetHealth {
        /// How it is compared to `percent`.
        cmp: Cmp,
        /// The percent compared to.
        percent: u32,
    },
    /// How many creatures are in the room.
    Creatures {
        /// How the count is compared to `count`.
        cmp: Cmp,
        /// The count compared to.
        count: u32,
        /// Those the character may attack alone; unwritten, every one.
        #[serde(default)]
        hostile: bool,
    },
    /// The room lists an object by this name: a spell's growth, a disk, a
    /// portal.
    RoomHolds {
        /// The object's name.
        name: String,
        /// How the name is matched.
        #[serde(default)]
        name_match: NameMatch,
    },
    /// A spell laid on the room blows here, as the character saw it:
    /// `Breeze`.
    RoomSpell {
        /// The spell's name.
        spell: String,
    },
}

/// A counted resource.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceKind {
    /// A sorcerer's shadow essence, 0 to 5.
    ShadowEssence,
    /// The society's resource earned this week.
    ResourceWeekly,
    /// The society's resource earned in all.
    ResourceTotal,
    /// Covert arts charges.
    CovertArts,
}

/// What the bestiary says a creature is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetKindName {
    /// Undead.
    Undead,
    /// Living: not undead.
    Living,
    /// Noncorporeal: without flesh and blood.
    Noncorporeal,
}

const fn yes() -> bool {
    true
}

/// An effect list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EffectCategory {
    /// The game's Buffs list.
    Buffs,
    /// The game's Debuffs list.
    Debuffs,
    /// The game's Cooldowns list.
    Cooldowns,
    /// The game's Active Spells list.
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
    /// The whole name.
    #[default]
    Exact,
    /// Anywhere in the name.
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
    /// Less than.
    #[serde(rename = "<")]
    Lt,
    /// Less than or equal.
    #[serde(rename = "<=")]
    Le,
    /// Greater than.
    #[serde(rename = ">")]
    Gt,
    /// Greater than or equal.
    #[serde(rename = ">=")]
    Ge,
}

impl Cmp {
    /// Whether `left` compares so to `right`.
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

/// One of the four vitals.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VitalKind {
    /// Health.
    Health,
    /// Mana.
    Mana,
    /// Stamina.
    Stamina,
    /// Spirit.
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
    /// A percent of its most.
    #[default]
    Percent,
    /// Its amount.
    Absolute,
}

/// The parts of the game's day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DayPhase {
    /// From 6 in the morning.
    Dawn,
    /// From 8 in the morning.
    Day,
    /// From 6 in the evening.
    Dusk,
    /// From 8 in the evening.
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
    /// The right hand.
    #[default]
    Right,
    /// The left hand.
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
            // Seen only as events come: not held for its rearm, however long
            // ago it was last seen so, counts, as it would had it been seen.
            if self.spent
                && self
                    .false_since
                    .is_some_and(|since| now.saturating_duration_since(since) >= rearm)
            {
                self.spent = false;
            }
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
    /// The character's state.
    pub state: &'a GameState,
    /// The flags triggers set.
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
            Self::CrtrStatus { id, active } => target(state).is_some_and(|creature| {
                hydra_model::state::combat::status::StatusName::parse(id)
                    .is_some_and(|status| creature.has_status(status, now) == *active)
            }),
            Self::Flag { name, active } => world.flags.is_up(name, now) == *active,
            Self::Room { name, name_match } => in_room(state, name, *name_match),
            Self::Stance { stance } => in_stance(state, stance),
            Self::Encumbrance { .. }
            | Self::Resource { .. }
            | Self::TargetFlag { .. }
            | Self::TargetKind { .. }
            | Self::TargetHealth { .. }
            | Self::Creatures { .. }
            | Self::RoomHolds { .. }
            | Self::RoomSpell { .. } => self.holds_beyond(state),
        }
    }

    /// Whether a test of Hydra's own holds: the encumbrance, a resource,
    /// the target and the room's creatures.
    fn holds_beyond(&self, state: &GameState) -> bool {
        match self {
            Self::Encumbrance { cmp, percent } => state
                .character
                .encumbrance
                .percent
                .is_some_and(|now| cmp.holds(i64::from(now), i64::from(*percent))),
            Self::Resource {
                resource,
                cmp,
                value,
            } => resource_amount(state, *resource)
                .is_some_and(|amount| cmp.holds(amount, i64::from(*value))),
            Self::TargetFlag { flag, active } => target(state).is_some_and(|creature| {
                hydra_model::state::creature::status::Classification::parse(flag)
                    .is_some_and(|class| creature.flag(class) == *active)
            }),
            Self::TargetKind { kind } => {
                target(state).is_some_and(|creature| is_kind(&creature.name, *kind))
            }
            Self::TargetHealth { cmp, percent } => target(state).is_some_and(|creature| {
                // Whole percents, in whole numbers.
                let now =
                    u64::from(creature.current_hp()) * 100 / u64::from(creature.max_hp().max(1));
                cmp.holds(i64::try_from(now).unwrap_or(i64::MAX), i64::from(*percent))
            }),
            Self::Creatures {
                cmp,
                count,
                hostile,
            } => {
                let creatures = state.creatures();
                let now = if *hostile {
                    creatures.targets().count()
                } else {
                    creatures.in_room().count()
                };
                cmp.holds(i64::try_from(now).unwrap_or(i64::MAX), i64::from(*count))
            }
            Self::RoomHolds { name, name_match } => state
                .room
                .objects
                .iter()
                .any(|object| name_match.matches(&object.text, name)),
            Self::RoomSpell { spell } => {
                spell.eq_ignore_ascii_case(hydra_model::state::room_spells::BREEZE)
                    && state.breeze_here().is_some()
            }
            _ => false,
        }
    }
}

/// The target: the first creature in the room the character may attack.
fn target(state: &GameState) -> Option<&hydra_model::state::creatures::CreatureInstance> {
    state.creatures().targets().next()
}

/// A counted resource's amount; none while it is not known.
fn resource_amount(state: &GameState, resource: ResourceKind) -> Option<i64> {
    let standing = &state.character.standing;
    match resource {
        ResourceKind::ShadowEssence => standing.shadow_essence.map(i64::from),
        ResourceKind::ResourceWeekly => standing
            .resources
            .as_ref()
            .map(|amounts| i64::from(amounts.weekly)),
        ResourceKind::ResourceTotal => standing
            .resources
            .as_ref()
            .map(|amounts| i64::from(amounts.total)),
        ResourceKind::CovertArts => standing.covert_arts_charges.map(i64::from),
    }
}

/// Whether the bestiary says the creature called `name` is of `kind`: an
/// unknown creature is of none.
fn is_kind(name: &str, kind: TargetKindName) -> bool {
    let Some(creature) = hydra_model::state::creature::by_name(name)
        .into_iter()
        .next()
    else {
        return false;
    };
    match kind {
        TargetKindName::Undead => creature.undead == Some(true),
        TargetKindName::Living => creature.undead == Some(false),
        TargetKindName::Noncorporeal => creature.blood == Some(false),
    }
}

/// The injury of the body part `area`: 1-3 its wound, 4-6 its scar, 0
/// none.
fn injury_level(state: &GameState, area: &str) -> u8 {
    state.character.injuries.get(area).map_or(0, |injury| {
        if injury.wound > 0 {
            injury.wound
        } else if injury.scar > 0 {
            injury.scar.saturating_add(3)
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
