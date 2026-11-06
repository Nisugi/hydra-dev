//! [`GameState`]: one character's state, and the one place frames enter it.
//!
//! Every area the game states is kept: all of the data, not a chosen subset.
//! Not here, because they are automation rather than game state: guard words,
//! the herb table and doses, triggers and their flags, the sorter, the loot
//! ledger, room claiming. Not kept yet: the player's own injuries.

pub mod afflictions;
pub mod armaments;
pub mod bank;
pub mod bounty;
pub mod bounty_status;
pub mod character;
mod clock;
pub mod combat;
pub mod containers;
pub mod cooldowns;
pub mod creature;
pub mod creature_message;
pub mod creatures;
pub mod custom_timers;
pub mod departure;
pub mod dialogs;
pub mod disk;
pub mod effects;
pub mod fog;
pub mod gameobj;
pub mod group;
pub mod hands;
pub mod hazard;
mod idle;
pub mod incident;
pub mod inspect;
pub mod inventory;
pub mod inventory_snapshot;
pub mod kit;
pub mod known_spells;
pub mod lines;
mod login;
pub mod loot;
pub mod maneuvers;
pub mod menu;
pub mod message;
pub mod movement;
mod nouns;
mod numbers;
pub mod objectives;
pub mod order_menu;
pub mod overwatch;
mod reconnect;
pub mod resolve;
mod ring;
pub mod room;
pub mod room_spells;
pub mod ship;
pub mod societies;
mod spell_time;
pub mod stream_windows;
pub mod streams;
mod stun;
pub mod targeting;
pub mod text;
mod unknown;
pub mod vitals;
pub mod world;
pub mod worn;

use std::time::Instant;

use hydra_protocol::Frame;

pub use disk::{DISK_NOUNS, Disk};
use idle::{IDLE_WARNING, IdleWarning};
pub use inventory::{Container, Inventory};
pub use nouns::{Found, Where};
pub use room::{PlayerStatus, Room, RoomItem};
pub use unknown::{MAX_UNKNOWN_TAGS, UnknownTag};

use crate::status::StatusInfo;
use character::Character;
use effects::Effects;
use hands::Hand;
use known_spells::KnownSpells;
use lines::{Chunk, Unfinished};
use vitals::Vitals;

/// When the last prompt reached us: what makes the server's clock keep
/// counting between prompts. A local reading, so it takes no part in
/// equality: two replays of one recording are equal however fast they ran.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Received(pub(crate) Option<Instant>);

impl PartialEq for Received {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Received {}

/// What the wire has told one character so far.
///
/// `None` throughout is "not told", never a default the game did not send.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameState {
    /// The room the character is in.
    pub room: Room,
    /// How many rooms the character has arrived in this session: how a
    /// consumer tells a move between two rooms that read alike from standing
    /// still. Wraps; what matters is whether it changed.
    pub arrivals: u32,
    /// The last `<prompt>` text, e.g. `>`.
    pub prompt: Option<String>,
    /// `<left>`.
    pub left_hand: Hand,
    /// `<right>`.
    pub right_hand: Hand,
    /// `<roundTime value=>`: the server second the roundtime ends.
    pub roundtime_ends: Option<u32>,
    /// How many seconds the roundtime was set for, as `<roundTime>` came:
    /// what a bar counting it down is full at. `None` until one has come
    /// with the clock known.
    pub roundtime_length: Option<u32>,
    /// `<castTime value=>`: the server second a cast's roundtime ends. Apart
    /// from [`Self::roundtime_ends`]: the two run at once and end apart.
    pub cast_time_ends: Option<u32>,
    /// How many seconds the cast roundtime was set for, as
    /// [`Self::roundtime_length`] is.
    pub cast_time_length: Option<u32>,
    /// The server second the character's stun ends, by the rounds the game
    /// gave; `None` when none was told.
    pub stun_ends: Option<u32>,
    /// How many seconds the stun was set for, from the rounds the game
    /// gave, lengthened as a stun is.
    pub stun_length: Option<u32>,
    /// Where the character aims, `right eye`; `None` when it aims at nothing
    /// or has not said.
    pub aiming: Option<String>,
    /// The game has said where the character aims since this state began:
    /// `aiming` is its word, not merely unsaid. Until then a front end may
    /// show the aim it remembers from the last time.
    pub aim_said: bool,
    /// `<spell>`: the spell prepared, verbatim.
    pub prepared: Option<String>,
    /// `<spell exist=>`: the prepared spell as an object.
    pub prepared_id: Option<String>,
    /// The gauges, by bar id.
    pub vitals: Vitals,
    /// The quest and bounty list (`<objectives>`).
    pub objectives: objectives::Objectives,
    /// The bounty task: what the guild asked for and what it will do next.
    pub bounty: bounty_status::BountyStatus,
    /// Survivalist's Kits, as `analyze` and `look in` describe them.
    pub kits: kit::Kits,
    /// The last shop `order` menu seen.
    pub order_menu: order_menu::OrderMenu,
    /// Maneuvers the game has said are on cooldown.
    pub maneuvers: maneuvers::Maneuvers,
    /// The spells laid on rooms, as the character saw them.
    pub room_spells: room_spells::RoomSpells,
    /// The room spell the character last let go, and the server second it
    /// did: the start or refusal that follows is its own.
    let_go: Option<(String, u32)>,
    /// What the game says you can attack: the `dDBTarget` list.
    pub targeting: targeting::Targeting,
    /// Who is grouped with you.
    pub group: group::Group,
    /// The stow and ready lists.
    pub containers: containers::Containers,
    /// What `bank account` last reported.
    pub bank: bank::Account,
    /// Which characters a spell has locked out.
    pub cooldowns: cooldowns::Cooldowns,
    /// What has been said, and by whom.
    pub messages: message::Messages,
    /// Creatures that hide, and the ones the game forgets to give back.
    pub overwatch: overwatch::Overwatch,
    /// The spells the game lists in the `Spells` window.
    pub known_spells: KnownSpells,
    /// What the character wears.
    pub worn: worn::Worn,
    /// What its wandolier holds in reserve.
    pub reserve: worn::Reserve,
    /// The society stream's lines since the game last cleared it, as it
    /// said them: the society and its task, which a Lich that starts late
    /// reads from the game's own words.
    pub society_said: Vec<String>,
    /// The context-menu commands the game has taught.
    pub learned_commands: menu::LearnedCommands,
    /// The game's own dialogs that nothing else reads.
    pub dialogs: dialogs::Dialogs,
    /// The player's own timers, a script's or Hydra's.
    pub custom_timers: custom_timers::CustomTimers,
    /// The whole-inventory snapshot.
    pub inventory_snapshot: inventory_snapshot::InventorySnapshot,
    /// What the game said of loot: searches, mugs, boxes, appraisals and
    /// sales, as events for a recorder. Boxed, as the ship is: a snapshot
    /// of the state travels in futures, which are the size of what they
    /// hold.
    pub loot: Box<loot::Loot>,
    /// The ship the character sails, and the ocean. Boxed: it is large,
    /// and most characters never board one.
    pub ship: Box<ship::Ship>,
    /// Status indicators: what the game says is true of you right now.
    pub status: StatusInfo,
    /// Spells, buffs, debuffs and cooldowns, with when they end.
    pub effects: Effects,
    /// `<prompt time=>`: the server's clock at the last prompt.
    game_time: Option<u32>,
    /// When that prompt reached us.
    game_time_received: Received,
    /// Unknown tags, the latest of them: a protocol change worth seeing.
    pub unknown_tags: Vec<UnknownTag>,
    /// Every unknown tag's count, by name.
    unknown_tag_counts: std::collections::BTreeMap<String, u64>,
    /// What the game says of the character.
    pub character: Character,
    /// The containers and what is in them.
    pub inventory: Inventory,
    /// What the game says of the world: pulses, world events, the Ebon Gate
    /// merchants.
    pub world: world::World,
    /// The server's idle warning, when it gave one.
    idle_warning: IdleWarning,
    /// Each stream's lines, bounded.
    streams: streams::StreamBuffers,
    /// How many lines of each stream's text are kept: none unless a
    /// consumer asks ([`Self::retain_streams`]).
    retained: usize,
    /// What each stream's text does when its window is closed.
    stream_windows: stream_windows::Windows,
    /// How many lines were kept and dropped.
    tally: streams::LineTally,
    /// The line each stream has under way.
    pending: Unfinished,
    /// The combat-line parser, and the facts it has read.
    combat: combat::CombatTracker,
    /// The lines a hunt reacts to that are not combat.
    incidents: incident::Incidents,
    /// Every creature the feed has shown.
    creatures: creatures::Creatures,
    /// The main-window lines since the last prompt.
    chunk: Chunk,
    /// The gemstones' generation last carried on a chunk's facts.
    gemstones_published: u64,
    /// The worn list's generation last carried on a chunk's facts.
    worn_published: u64,
    /// The effects as last carried on a chunk's facts, the bark among them.
    effects_published: Option<std::sync::Arc<Vec<effects::ActiveEffect>>>,
    /// Barkskin is up: it shows no bar while up, only its cooldown after,
    /// so it is read off its lines, from the one that forms it to the one
    /// that disintegrates it or crumbles it.
    bark_up: bool,
}

impl GameState {
    /// Barkskin is up, read off its lines: it shows no bar while up.
    #[must_use]
    pub const fn bark_up(&self) -> bool {
        self.bark_up
    }

    /// The combat-line parser, to read its facts.
    #[must_use]
    pub const fn combat(&self) -> &combat::CombatTracker {
        &self.combat
    }

    /// The combat-line parser, to hand it crit tables or drain its facts.
    pub const fn combat_mut(&mut self) -> &mut combat::CombatTracker {
        &mut self.combat
    }

    /// The creature registry.
    #[must_use]
    pub const fn creatures(&self) -> &creatures::Creatures {
        &self.creatures
    }

    /// Every incident since the last call, oldest first.
    pub fn take_incidents(&mut self) -> Vec<incident::Incident> {
        self.incidents.take()
    }

    /// Hidden targets: ids the game offers to attack that the room does not
    /// show.
    #[must_use]
    pub fn hidden_targets(&self) -> Vec<i64> {
        let known: Vec<i64> = self.creatures.in_room().map(|c| c.id).collect();
        self.targeting.hidden(&known).collect()
    }

    /// Fold one frame into the state.
    ///
    /// `true` when the frame closed a round trip: the prompt.
    pub fn apply(&mut self, frame: &Frame) -> bool {
        self.dialogs.read(frame);
        self.custom_timers.read(frame, self.game_time_now());
        match frame {
            Frame::RoomId { id } => self.arrive(id.as_deref()),
            Frame::StreamWindow { .. } => self.apply_stream_window(frame),
            Frame::Component { id, body } => self.apply_room_component(id, body),
            Frame::CreatureStatus { id, attrs } => {
                // The tag precedes the link it describes inside a `room objs`
                // body; the registry holds it until the body names the creature.
                let status = creature::status::CreatureStatus::from_attrs(
                    id,
                    attrs.iter().map(|(k, v)| (k.as_str(), v.as_str())),
                );
                // Seen at the game's time; a status it comes into starts
                // at the game's time now.
                let times = (self.game_time, self.game_time_now());
                self.creatures.note_status(status, times);
            }
            Frame::Compass { directions } => self.apply_compass(directions),
            Frame::Text(text) => {
                if text.content.trim() == IDLE_WARNING {
                    self.idle_warning = match self.game_time {
                        Some(at) => IdleWarning::At(at),
                        None => IdleWarning::Unstamped,
                    };
                }
                self.route_text(text);
            }
            Frame::Prompt { time, text } => {
                self.apply_prompt(time, text);
                return true;
            }
            Frame::StatusIndicator { id, active } => self.apply_indicator(id, *active),
            Frame::ClearDialogData { id } => self.clear_dialog(id),
            Frame::AppInfo { .. } | Frame::PlayerId { .. } | Frame::SettingsInfo { .. } => {
                self.character.identify(frame);
            }
            Frame::LeftHand { item, link } => {
                self.left_hand = Hand::read(item, link.as_ref());
                self.loot_holds(&self.left_hand.clone());
            }
            Frame::RightHand { item, link } => {
                self.right_hand = Hand::read(item, link.as_ref());
                self.loot_holds(&self.right_hand.clone());
            }
            Frame::RoundTime { value } => self.set_roundtime(*value),
            Frame::CastTime { value } => self.set_cast_time(*value),
            Frame::Container { .. }
            | Frame::ClearContainer { .. }
            | Frame::DeleteContainer { .. }
            | Frame::ContainerItem { .. } => self.apply_container(frame),
            Frame::Label {
                id,
                value,
                dialog: Some(dialog),
                ..
            } => self.character.apply_label(dialog, id, value),
            // Only the `injuries` dialog's images are body parts: most
            // `<image>` tags are `nomap.jpg` map tiles.
            Frame::InjuryImage {
                id, name, dialog, ..
            } => {
                if dialog.as_deref() == Some("injuries") {
                    self.character.apply_injury_image(id, name);
                }
            }
            Frame::ProgressBar(bar) => self.apply_progress_bar(bar),
            Frame::Spell { text, link } => {
                self.note_spell_let_go(text);
                self.prepared = Some(text.trim().to_owned());
                self.prepared_id = hands::object_id(link.as_ref());
            }
            Frame::DialogWidgets(widgets) => self.read_widgets(widgets),
            Frame::RoomMeta(meta) => self.room.meta = Some(meta.clone()),
            Frame::ObjectivesUpdate { action, entries } => {
                self.objectives.apply(*action, entries);
            }
            Frame::CmdListUpdate(update) => self.learned_commands.apply(&update.entries),
            Frame::CmdTimestamp { version } => self.learned_commands.set_version(version),
            Frame::InventoryManager(_) | Frame::InventoryViewItem(_) => {
                self.apply_inventory(frame);
            }
            Frame::ClearStream { id, .. } => self.stream_cleared(id),
            Frame::UnknownTag { name, raw } => self.record_unknown_tag(name, raw),
            Frame::StreamPush { id } => self.stream_opened(id),
            Frame::StreamPop { .. } => self.ship.stream_closed(),
            Frame::StreamPopForced { id } => self.list_torn(id),
            Frame::Pulse { mana, min, max } => {
                // A countdown starting now: from the game's time now, not
                // the last prompt's, which may be long before.
                self.world.pulsed(self.game_time_now(), *min, *max, *mana);
            }
            Frame::WorldEvent {
                realm,
                expires_min,
                text,
            } => self
                .world
                .announced(self.game_time, realm, *expires_min, text),
            // Minutes from now: from the game's time now, as a pulse's.
            Frame::EbonGateMerchant(said) => self.world.merchants.told(self.game_time_now(), said),
            _ => {}
        }
        false
    }

    /// `<nav>`: an arrival, unless it names the room already here.
    fn arrive(&mut self, id: Option<&str>) {
        let land = ship::aboard(&self.room)
            .is_none()
            .then(|| self.room.id.as_deref().and_then(|id| id.parse().ok()))
            .flatten();
        if self.room.arrive(id) {
            self.ship.left(land);
            // The creature roster is room contents too.
            self.creatures.on_nav();
            // So is a shop's `order` menu: its numbers are that shop's.
            self.order_menu = order_menu::OrderMenu::default();
            self.arrivals = self.arrivals.wrapping_add(1);
        }
    }

    /// The room window's subtitle names the room.
    fn name_room(&mut self, window: &str, subtitle: Option<&str>) {
        self.room.name(window, subtitle);
        self.ship.named(ship::aboard(&self.room).is_some());
    }

    /// A room component; a `room objs` body also rebuilds the creature
    /// roster from the bold links it just read.
    fn apply_room_component(&mut self, id: &str, body: &hydra_protocol::runs::Runs) {
        self.room.apply_component(id, body);
        if id == "room objs" {
            // The game's time, as the last prompt gave it: not the wall
            // clock, so a session and its replay keep the same creatures.
            let times = (self.game_time, self.game_time_now());
            self.creatures.apply_room_objs(&self.room.creatures, times);
        }
    }
}
