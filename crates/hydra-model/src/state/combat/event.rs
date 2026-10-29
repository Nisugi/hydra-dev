//! What a chunk of combat yields: attack events and the facts beside them.
//!
//! An attack event and its per-fact companions (statuses, spell losses, UCS),
//! typed. A recorder or a highlighter reads these; nothing here is a
//! creature's running state -- that is the registry's, applied from these.
//!
//! # Lineage is by index into the chunk's event list
//!
//! A blob's spawn tree is recorded as indices: an event's
//! [`AttackEvent::root`] and [`AttackEvent::parent`] are indices into the
//! same [`ChunkFacts::events`] list. A reference to an event that was not
//! emitted degrades to self-root / no parent.

use super::attack::AmbushKind;
use super::outcome::OutcomeKind;
use super::resolution::Resolution;
use super::status::{StatusAction, StatusName};
use super::target::Actor;
use super::ucs::{PositionTier, UcsAttack};
use crate::crit::{CritEntry, Location, Position, SecondaryWound};

/// Who an event was aimed at.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum EventTarget {
    /// A creature, by link.
    Creature(Actor),
    /// A player or an unresolvable name: bound, and never to adopt a creature.
    Foreign(String),
    /// Nobody, or us.
    #[default]
    None,
}

impl EventTarget {
    /// The creature's `exist`, when the target is a creature.
    #[must_use]
    pub fn id(&self) -> Option<i64> {
        match self {
            Self::Creature(a) => a.id,
            _ => None,
        }
    }

    /// The creature, when the target is one.
    #[must_use]
    pub const fn creature(&self) -> Option<&Actor> {
        match self {
            Self::Creature(a) => Some(a),
            _ => None,
        }
    }
}

/// A critical, as recorded on the hit that produced it.
///
/// The crit table entry's facts, without its pattern. The coup de grace has
/// no table row -- its success line IS the killing blow -- and is recorded
/// as a synthetic fatal at the struck location.
// `struct_excessive_bools` is right that this usually means a missing
// enum. These are the table's flags, each an independent fact a recorder
// reads by name; an enum would encode a hierarchy the game does not have.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Crit {
    /// Where it landed.
    pub location: Location,
    /// The table's damage type, or `None` for the coup's synthetic crit.
    pub damage_type: Option<crate::crit::DamageType>,
    /// Severity 0..=9 (`None` for the coup).
    pub rank: Option<u8>,
    /// The wound left, 0..=3 (`None` for the coup).
    pub wound_rank: Option<u8>,
    /// The target died of this.
    pub fatal: bool,
    /// A limb came off.
    pub amputated: bool,
    /// Rounds of stun; see `CritEntry::stun_is_known`.
    pub stunned: u16,
    /// Extra roundtime, seconds.
    pub roundtime: u8,
    /// Knocked to a floor position.
    pub position: Option<Position>,
    /// Silenced.
    pub silenced: bool,
    /// Slowed.
    pub slowed: bool,
    /// Dazed.
    pub dazed: bool,
    /// Put to sleep.
    pub sleeping: bool,
    /// Crippled.
    pub crippled: bool,
    /// Favouring a limb.
    pub limb_favored: bool,
    /// A second location wounded by the same crit.
    pub secondary_wound: Option<SecondaryWound>,
    /// Where the crit text sat in the chunk: crit statuses are applied after
    /// the whole chunk is parsed, so this is the only record of where the
    /// crit stood relative to the messages around it (`position_recovered?`).
    pub line: usize,
}

impl Crit {
    /// From a crit table entry, at the line it matched.
    #[must_use]
    pub fn from_entry(entry: &CritEntry, line: usize) -> Self {
        Self {
            location: entry.location,
            damage_type: Some(entry.damage_type),
            rank: Some(entry.rank),
            wound_rank: Some(entry.wound_rank),
            fatal: entry.fatal,
            amputated: entry.amputated,
            stunned: entry.stunned,
            roundtime: entry.roundtime,
            position: entry.position,
            silenced: entry.silenced,
            slowed: entry.slowed,
            dazed: entry.dazed,
            sleeping: entry.sleeping,
            crippled: entry.crippled,
            limb_favored: entry.limb_favored,
            secondary_wound: entry.secondary_wound,
            line,
        }
    }

    /// The coup de grace's synthetic fatal crit.
    #[must_use]
    pub fn coup_de_grace(location: Location, line: usize) -> Self {
        Self {
            location,
            damage_type: None,
            rank: None,
            wound_rank: None,
            fatal: true,
            amputated: false,
            stunned: 0,
            roundtime: 0,
            position: None,
            silenced: false,
            slowed: false,
            dazed: false,
            sleeping: false,
            crippled: false,
            limb_favored: false,
            secondary_wound: None,
            line,
        }
    }

    /// Is this the coup's synthetic crit rather than a table row?
    #[must_use]
    pub const fn is_coup_de_grace(&self) -> bool {
        self.damage_type.is_none()
    }
}

/// One landed hit: its damage, bound to the crit it produced.
///
/// ONE record per landed hit, damage bound to the crit it produced.
/// Parallel arrays could not express the pairing: their counts differ on
/// 28.7% of events and 48.5% of flares (MEASURED). `crit`
/// stays `None` when the lookahead finds none -- which IS the concussion
/// marker: holy fire prints *"ravaged for 65"* then *"... 5 points of
/// damage!"*, and only the 5 carries the fire crit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    /// Points of damage. Zero for the coup de grace.
    pub damage: u32,
    /// The crit this damage produced, if a table row matched within three
    /// lines.
    pub crit: Option<Crit>,
    /// The damage line's position in the chunk.
    pub line: usize,
}

/// What one hand held as a swing was made: the item's `exist` id when the
/// wire gave one, and its words.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HeldItem {
    /// `exist=`, the item's identity: two bows of one noun are two bows.
    pub id: Option<i64>,
    /// The hand tag's text: `glowbark long bow`.
    pub name: String,
}

/// Both hands as a swing was made, from the `<right>` and `<left>` tags
/// the game sends on every change. A bow is held in the left hand; the
/// right holds the arrow nocked, or whatever else was in it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Held {
    /// The right hand; `None` when empty or never told.
    pub right: Option<HeldItem>,
    /// The left hand; `None` when empty or never told.
    pub left: Option<HeldItem>,
}

impl Held {
    /// The item in either hand whose words are `name`, when one is.
    #[must_use]
    pub fn holding(&self, name: &str) -> Option<&HeldItem> {
        [self.left.as_ref(), self.right.as_ref()]
            .into_iter()
            .flatten()
            .find(|item| item.name == name)
    }
}

/// The barrier spells up as an attack came in: what could have stopped
/// it, so a rate has its denominator.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Barriers {
    /// Wall of Thorns (640): a block before any roll, one attack in five.
    pub thorns: bool,
    /// Barkskin (605): the next hit absorbed.
    pub bark: bool,
}

/// A flare that rode an attack, with what it did.
#[allow(clippy::struct_excessive_bools)] // see `Crit`
#[derive(Debug, Clone, PartialEq)]
pub struct FlareEvent {
    /// The def name.
    pub name: String,
    /// A damage line is expected to follow.
    pub damaging: bool,
    /// May strike more than one target.
    pub aoe: bool,
    /// Casts an imbedded spell as a separate attack.
    pub spawns: bool,
    /// The creature the announce line named, when it named one -- an `AoE`
    /// flare can strike a different creature than the swing.
    pub target: Option<Actor>,
    /// The flaring weapon, when the line linked it.
    pub weapon: Option<Actor>,
    /// Whose item flared, for a third-person form. `None` is ours.
    pub attacker: Option<Actor>,
    /// Damage it dealt.
    pub hits: Vec<Hit>,
    /// Outcomes on its own roll.
    pub outcomes: Vec<OutcomeKind>,
    /// Its own roll lines.
    pub resolutions: Vec<Resolution>,
    /// What the line said of it beyond its name, from its definition:
    /// barkskin's `physical_endured`, `magical_crumbled` and the two between.
    pub kind: Option<String>,
    /// Set off by a creature's attack on us, never by a swing of ours: the
    /// thorns' block, the bark's absorb, an image taking the blow. It is
    /// that attack's, and no swing of ours may claim it.
    pub reactive: bool,
    /// The gauntlets' flare, lent to the weapon: the chunk said `You feel
    /// drained.` before it, which is the gloves' tell and costs stamina.
    pub gloves: bool,
    /// Fired BEFORE the swing line (dispel-on-nock, ensorcell's veil): never
    /// the cause of a status the swing's own crit inflicts afterwards.
    pub pre: bool,
    /// The line it announced on.
    pub line: usize,
    /// Carried over from the previous chunk unclaimed.
    pub(super) held: bool,
    /// A spell-releasing flare whose one spell has been claimed.
    pub(super) release_claimed: bool,
}

impl FlareEvent {
    /// Our own item fired.
    #[must_use]
    pub const fn is_ours(&self) -> bool {
        self.attacker.is_none()
    }
}

/// A guardian took the hit meant for someone else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Redirect {
    /// Who stepped in.
    pub interceptor: Actor,
    /// The intended victim's noun.
    pub intended: String,
    /// The attack actually resolved against the guardian. `false` for the
    /// UAC shape, where the announce follows the attack line and the roll
    /// still lands on the intended creature (MEASURED: 21 of 130 in a corpus).
    pub honored: bool,
}

/// The flare an event was spawned by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParentFlare {
    /// The flare's name.
    pub flare: String,
    /// The weapon that flared, when linked.
    pub weapon: Option<Actor>,
}

/// How sure the lineage is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confidence {
    /// The game declared it: blink's bracketed cast.
    Bracket,
    /// Forced by a count constraint: N echo flares, N echo swings; one
    /// releasing flare, one released spell.
    Count,
}

/// One attack, assembled from its lines.
#[allow(clippy::struct_excessive_bools)] // see `Crit`
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AttackEvent {
    /// The def name, or `unknown` for an orphan.
    pub name: String,
    /// Who was attacked.
    pub target: EventTarget,
    /// Who attacked, when the line says. `None` for our own.
    pub attacker: Option<Actor>,
    /// Aimed at us.
    pub inbound: bool,
    /// A nearby player's attack.
    pub foreign_caster: bool,
    /// An effect tick with no owning cast: the creature's damage is real,
    /// but it is not our deal.
    pub unowned: bool,
    /// The orphan sink: facts whose initiation had no def.
    pub orphan: bool,
    /// Struck from hiding.
    pub ambush: bool,
    /// Which hiding maneuver, or a reaction.
    pub attack_kind: Option<AmbushKind>,
    /// A guardian redirect.
    pub redirect: Option<Redirect>,
    /// An aimed shot.
    pub aimed: bool,
    /// The weapon, from the swing line or the def.
    pub weapon: Option<String>,
    /// A volley's round this arrow fell in, from one: a volley is loosed
    /// once and its hails fall over the rounds after. `None` for any other
    /// attack.
    pub round: Option<u8>,
    /// What the hands held as the swing was made; stamped by the state as
    /// the chunk closes, from the hand tags, for our own swings only.
    pub hands: Option<Held>,
    /// The barrier spells up as a creature's attack came in; stamped by
    /// the state as the chunk closes, from the active spells, for inbound
    /// attacks only.
    pub barriers: Option<Barriers>,
    /// Opened by a bare `cast` gesture the spell line superseded.
    pub via_cast: bool,
    /// The flare that spawned it.
    pub parent_flare: Option<ParentFlare>,
    /// This chunk's tree root: an index into the chunk's events, self for a
    /// root. Resolved at emit.
    pub root: Option<usize>,
    /// The immediate spawner, only when asserted.
    pub parent: Option<usize>,
    /// How the parent was established.
    pub parent_confidence: Option<Confidence>,
    /// Damage dealt.
    pub hits: Vec<Hit>,
    /// Flares that rode it.
    pub flares: Vec<FlareEvent>,
    /// How its swings resolved.
    pub outcomes: Vec<OutcomeKind>,
    /// Its roll lines.
    pub resolutions: Vec<Resolution>,
    /// The chunk's prompt time, server epoch seconds.
    pub at: Option<u32>,
    /// Born from a real initiation line (`_attack_born`): multi-strike
    /// rolls keep attaching after outcomes and damage.
    pub(super) attack_born: bool,
    /// A status line applied to this event's target (`_had_status`): a
    /// per-target line whose only payload is the status keeps its event.
    pub(super) had_status: bool,
    /// The chunk line the target switcher created it on (`_line`), so the
    /// attack branch can tell a same-line artifact from a real event.
    pub(super) born_line: Option<usize>,
    /// Carried over from the previous chunk as a held cast (`_held`).
    pub(super) held: bool,
    /// A spell a flare released (`_released`).
    pub(super) released: bool,
}

impl AttackEvent {
    /// Was it born from a real initiation line, rather than by the target
    /// switcher, an outcome, or the orphan sink?
    #[must_use]
    pub const fn is_attack_born(&self) -> bool {
        self.attack_born
    }

    /// Is it a spell that one of our own flares released?
    #[must_use]
    pub const fn is_released(&self) -> bool {
        self.released
    }

    /// The def named a target that is not a creature.
    #[must_use]
    pub const fn is_foreign_target(&self) -> bool {
        matches!(self.target, EventTarget::Foreign(_))
    }

    /// Our own outbound attack: not inbound, not a nearby player's, not on a
    /// foreign target, not an unowned tick, not the orphan sink.
    ///
    /// The recorder's `ours` column, decided here rather than at write time.
    #[must_use]
    pub const fn is_ours(&self) -> bool {
        !self.inbound
            && !self.foreign_caster
            && !self.is_foreign_target()
            && !self.unowned
            && !self.orphan
    }

    /// Whether a flare of this attack that names no attacker is ours. The
    /// attack's standing decides the whole blob: a foreign caster's, a
    /// foreign target's, an unowned tick's and the orphan sink's flares are
    /// not ours however they read, while a creature's swing at us keeps
    /// our reactive flares.
    #[must_use]
    pub const fn flares_can_be_ours(&self) -> bool {
        !self.foreign_caster && !self.is_foreign_target() && !self.unowned && !self.orphan
    }

    /// Every hit, the attack's own and its flares'.
    pub fn all_hits(&self) -> impl Iterator<Item = &Hit> {
        self.hits
            .iter()
            .chain(self.flares.iter().flat_map(|f| f.hits.iter()))
    }

    /// Total damage across the attack and its flares.
    #[must_use]
    pub fn total_damage(&self) -> u32 {
        self.all_hits().map(|h| h.damage).sum()
    }
}

/// Who a status fact is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Subject {
    /// A creature, by id and name.
    Creature(Actor),
    /// Us: a second-person line (`You are stunned!`).
    Us,
}

/// Why a spell left its subject.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LossCause {
    /// A dispel-family flare struck this chunk.
    Dispel,
    /// The subject died this chunk: death cleanup, not expiry.
    Death,
}

/// A fact recognised while parsing, beside the attacks.
///
/// Listed after [`ChunkFacts::events`], so a recorder keying on the open
/// attack files them correctly, and each carries the event it rode, when it
/// rode one.
#[derive(Debug, Clone, PartialEq)]
pub enum Fact {
    /// A status began or ended.
    Status {
        /// Who.
        subject: Subject,
        /// Which status.
        status: StatusName,
        /// Began or ended.
        action: StatusAction,
        /// The event it rode, when that event touched the subject.
        event: Option<usize>,
        /// The 1-based position of the flare it rode on that event.
        flare_seq: Option<usize>,
        /// Where the line sat in the chunk.
        line: usize,
    },
    /// A spell wore off.
    SpellLoss {
        /// Who lost it: creature, player, or bare name.
        subject: Actor,
        /// The spell number, `None` for the generic wear-off.
        spell: Option<u16>,
        /// Its name.
        spell_name: String,
        /// Why, when the chunk says.
        cause: Option<LossCause>,
    },
    /// A UCS fact.
    Ucs {
        /// The creature.
        creature: Actor,
        /// Which.
        kind: UcsKind,
    },
    /// A crit table's stun estimate, beside the `Stunned` status it implies.
    ///
    /// Produced by the registry, not the parse: the
    /// table's row says how long, which no message does.
    Stun {
        /// The creature stunned.
        creature: Actor,
        /// The table's estimate, in rounds.
        rounds: u16,
        /// The event whose crit said so.
        event: usize,
        /// The 1-based flare on that event, for a flare's crit.
        flare_seq: Option<usize>,
    },
    /// A crit table's roundtime, in seconds.
    Roundtime {
        /// The creature slowed.
        creature: Actor,
        /// Seconds, already -- not rounds.
        seconds: u8,
        /// The event whose crit said so.
        event: usize,
        /// The 1-based flare on that event, for a flare's crit.
        flare_seq: Option<usize>,
    },
    /// A creature a room refresh confirmed dead after an event touched it.
    Dead {
        /// The creature.
        creature: Actor,
    },
}

/// A UCS fact's payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UcsKind {
    /// Our tier against it.
    Position(PositionTier),
    /// Its tier against us.
    PositionInbound(PositionTier),
    /// A followup opened.
    Tierup(UcsAttack),
    /// Smite applied.
    SmiteOn,
    /// Smite gone.
    SmiteOff,
}

/// Everything one chunk yielded.
#[derive(Debug, Clone, Default, PartialEq)]
///
/// # One per chunk, never one per fact
///
/// Splitting a chunk into separate topics would make every consumer
/// reassemble it with per-chunk uids, a batch id and an emit-order rule,
/// and reassembly is where bugs live. A consumer of `Event::Combat` reads the
/// chunk the state machine produced instead, and an event's index is its
/// identity.
pub struct ChunkFacts {
    /// The attack events, in emit order.
    pub events: Vec<AttackEvent>,
    /// The facts beside them.
    pub facts: Vec<Fact>,
    /// The server time of the prompt that closed the chunk. Facts carry no
    /// time of their own, and a chunk of facts alone -- a confirmed death --
    /// still has to be recorded at one. `None`: no clock was known.
    pub at: Option<u32>,
    /// The chunk's lines the reader found to be a flare, a status landing on
    /// the character or a killing blow, for a frontend to colour
    /// ([`super::marks`]).
    pub marks: Vec<super::marks::LineMark>,
    /// How many living hostile creatures the room held as the chunk closed,
    /// before this chunk's kills were counted: what a flare that spreads to
    /// other targets could have reached.
    pub room_targets: usize,
    /// The character's gemstones, when they changed since the last chunk
    /// that carried them: the first listing, a gemstone equipped or
    /// unequipped. A recorder keeps the last it was handed; a set cannot
    /// change in combat, so a change ends a hunt.
    pub gemstones: Option<std::sync::Arc<crate::state::character::gemstones::Gemstones>>,
    /// The items worn, when the worn list changed since the last chunk that
    /// carried it: the game sends the list with most attacks, so a recorder
    /// keeps the last it was handed as what the swings after wore.
    pub worn: Option<std::sync::Arc<Vec<crate::state::containers::ItemRef>>>,
    /// The effects up, when the set changed since the last chunk that
    /// carried it: a spell cast or ended, a buff, debuff or cooldown come or
    /// gone, the bark formed or crumbled. A recorder keeps the last it was
    /// handed as what was up until the next.
    pub effects: Option<std::sync::Arc<Vec<crate::state::effects::ActiveEffect>>>,
}

impl ChunkFacts {
    /// Nothing at all: no event, no fact, and no set of gemstones to carry.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        // `at` is when, not what: a stamped chunk with nothing in it is empty
        self.events.is_empty()
            && self.facts.is_empty()
            && self.gemstones.is_none()
            && self.worn.is_none()
            && self.effects.is_none()
    }
}
