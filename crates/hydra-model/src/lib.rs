//! What the game has told one character, folded from the parser's frames.
//!
//! [`GameState::apply`] takes each [`hydra_protocol::Frame`] in wire order.
//! Nothing here sees raw wire text, and nothing here plays the game: hunting,
//! loot, herbs, travel and Lich are not this crate's vocabulary.
//!
//! Each area is built against a real capture, and keeps everything the game
//! states.

pub mod crit;
pub mod movement;
pub mod pattern;
pub mod spells;
pub mod state;
pub mod status;
pub mod targetid;

pub use spells::{CastType, CooldownKind, Duration, Role, Spell, circle_name, spell, spell_named};
pub use state::armaments::{ArmamentKind, Armor, Coverage, Shield, Weapon};
pub use state::bank::{Account, BankBalance, NOTE_NOUNS, Note, note_line};
pub use state::bounty::{Task, TaskKind};
pub use state::character::blocks::InfoReport;
pub use state::character::body::{Body, InjuryMode, Track};
pub use state::character::enhancive::{Bonus, EnhanciveLine, EnhanciveTotals, Resource, Section};
pub use state::character::enhancive_items::{
    Charged, Charges, EnhanciveItem, EnhanciveItems, Poured,
};
pub use state::character::experience::{Encumbrance, Experience};
pub use state::character::injured::{Able, Injuries};
pub use state::character::psm::cost::{
    Gauge, PsmAvailability, PsmCost, every_cost, psm_cost, warcry_cost,
};
pub use state::character::psm::{AscensionTable, PsmLine, PsmRanks, PsmSet};
pub use state::character::skills::{Skill, SkillKind, SkillLine, SkillSet};
pub use state::character::spellsong::{Spellsong, base_duration, to_bonus};
pub use state::character::stats::{Identity, Stat, StatKind, StatLine, StatValue};
pub use state::character::vocabulary::{
    AccountType, Che, DeathsSting, PsmCategory, ResourceType, Society, Warcry,
};
pub use state::character::{Character, Injury};
pub use state::combat::Actor;
pub use state::combat::attack::{AmbushKind, AmbushPrefix, AttackLine, RedirectPrefix, TargetKind};
pub use state::combat::bracket::{AssaultName, BracketStart, SequenceName};
pub use state::combat::damage::DamageLine;
pub use state::combat::flare::FlareLine;
pub use state::combat::outcome::{Outcome, OutcomeKind};
pub use state::combat::resolution::{Resolution, ResolutionKind};
pub use state::combat::spell_loss::SpellLoss;
pub use state::combat::status::{StatusAction, StatusLine, StatusName};
pub use state::combat::ucs::{PositionTier, UcsAttack, UcsLine};
pub use state::containers::{ContainerEvent, Containers, ItemRef, ReadySlot, StoreMode, StowSlot};
pub use state::effects;
pub use state::effects::{Effect, Effects};
pub use state::hands::Hand;
pub use state::known_spells::{KnownSpell, KnownSpells};
pub use state::lines::{Chunk, ChunkLine, MAX_CHUNK_LINES};
pub use state::message::{Channel, Message, Messages};
pub use state::resolve::{Held, Location, Match, Specificity, match_of};
// `creature::Stat` and `creature::status::Classification` are reached by their
// module path: `character::stats::Stat` and `gameobj::Classification` hold
// those names here. So are `creature::Message` and `creature::Ability`:
// `message::Message` and `societies::Ability` hold those.
pub use state::creature::status::{CreatureStatus, Status};
pub use state::creature::{Area, Attack, AttackCategory, Creature, MessageKind, Treasure};
pub use state::creatures::{
    Ally, BodyPart, BossPhase, CreatureInstance, Creatures, Ending, SpellMark,
};
pub use state::gameobj::{Classification, ObjectTypes};
pub use state::menu::{LearnedCommands, MenuCommand, MenuCommands, ResolvedItem, category_path};
// A run's link, for a projection above the model that carries what a click does.
pub use hydra_protocol::frame::{Link, LinkKind, Menu, MenuItem};
pub use state::societies::membership::MembershipLine;
pub use state::societies::{Ability, AbilityKind, AlternateCost, Cost, CostTiming, Target};
pub use state::streams::{LineTally, MAX_STREAM_LINES};
pub use state::vitals::{Vital, Vitals};
pub use state::{
    Container, DISK_NOUNS, Disk, Found, GameState, Inventory, MAX_UNKNOWN_TAGS, PlayerStatus, Room,
    RoomItem, UnknownTag, Where,
};
pub use status::StatusInfo;
