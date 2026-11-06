//! The catalog of widgets, with no toolkit in it: each kind a player can
//! place, what it is called, which of the Add-a-widget list's groups it is
//! in, the size it would like and the palette's token its bar fills with.
//! A new kind is a variant and a line in each table here.
//!
//! Widgets are individual things: a bar for health is a widget, a bar for
//! stamina is another, and each hand is its own. A layout keeps them by
//! these names, so a variant's serde name never changes.
//!
//! The status indicators and the game's lists of effects, each a widget of
//! its own ([`Indicator`], [`Category`]), and the clocks they and the pulse
//! say, are here too.

use std::borrow::Cow;

use hydra_model::state::world::Pulse;
use serde::{Deserialize, Serialize};

use crate::story::STREAMS;
use crate::theme::Token;

/// One line of text, or a bar: what a one-line widget asks for, in points.
pub const LINE: f32 = 20.0;

/// What a custom indicator is called until the player names it.
pub const UNNAMED_INDICATOR: &str = "Custom indicator";

/// One kind of widget: what it shows.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Widget {
    /// The game's text: the main stream, and the streams whose window is
    /// closed, where the game declared they go.
    Story,
    /// Health, as a bar.
    Health,
    /// Mana, as a bar.
    Mana,
    /// Stamina, as a bar.
    Stamina,
    /// Spirit, as a bar.
    Spirit,
    /// The vitals stacked: a spirit orb with health, mana and stamina rings
    /// round it.
    Vitals,
    /// What the right hand holds.
    RightHand,
    /// What the left hand holds.
    LeftHand,
    /// The roundtime left.
    Roundtime,
    /// The cast time left.
    CastTime,
    /// Field experience against its most, as a bar.
    FieldExperience,
    /// The betrayer's Blood Points, out of 100, as a bar.
    BloodPoints,
    /// The stun left, by the rounds the game gave.
    Stun,
    /// Where the character aims: the right eye, the left leg.
    Aim,
    /// The room as the game describes it, joined: its name and number, its
    /// description with what is here, who else is, and the ways out; its
    /// parts chosen on its own page.
    Room,
    /// The room's name.
    RoomTitle,
    /// The room's description.
    RoomDescription,
    /// The creatures in the room, each with its status.
    Creatures,
    /// The room's creatures that were not hostile when first seen.
    Npcs,
    /// What else is in the room.
    Objects,
    /// The players in the room, painted by the character's triggers.
    Players,
    /// The ways out.
    Exits,
    /// Hydra's own messages, never in the game's text.
    Hydra,
    /// The command line, where it is placed; with none placed, it is the
    /// bar at the foot of the window.
    Input,
    /// What the hunt is doing, and why it waits.
    Hunt,
    /// The stance, as a bar.
    Stance,
    /// Encumbrance, as a bar.
    Encumbrance,
    /// Encumbrance, in the game's sentence.
    EncumbranceDetail,
    /// The mind's fill of experience, as a bar.
    Mind,
    /// How near the next level, as a bar.
    NextLevel,
    /// The level.
    Level,
    /// Physical and mental training points.
    TrainingPoints,
    /// Physical training points converted to mental, as the `skills`
    /// table's footer says.
    ConvertedTrainingPoints,
    /// The experience numbers: total, field, ascension, long-term, deeds.
    ExperienceTotals,
    /// The spell prepared.
    Prepared,
    /// The society and rank.
    Society,
    /// The profession's resource, and its kin.
    Resources,
    /// Quests and bounties the game lists.
    Objectives,
    /// One status indicator: stunned, hidden, poisoned, ...
    Indicator(Indicator),
    /// The custom statuses the triggers lit, each with its time left
    ///.
    Statuses,
    /// One of the game's lists of effects.
    Effects(Category),
    /// The room's ways out, as a compass rose.
    Compass,
    /// The injury doll: each hurt part, wound over scar.
    Injuries,
    /// The Uberbar: the doll, the day's numbers beside it and the bars
    /// under them, each row chosen on its page.
    Uberbar,
    /// Each time-charged enhancive item as a bar counting down to its
    /// charged-until time, turning a warning colour as the end nears.
    EnhanciveTimers,
    /// Who is fighting in the room: friends and foes.
    Combat,
    /// One of the game's streams, by its id: thoughts, speech, logons, ...
    /// or any other the character has received.
    Stream(String),
    /// The spells the model has learned. Not offered in the Add-a-widget
    /// list (the game's own Spells window does its work); kept so layouts
    /// holding one still load.
    Spellbook,
    /// What the character keeps in reserve.
    Reserve,
    /// The containers the game has shown, and what each holds.
    Containers,
    /// The whole inventory, as the game's inventory manager gives it:
    /// every container, open or not, with weights and capacities.
    Inventory,
    /// The skill trainer: the character's skills and goals, from the
    /// play.net skill manager `goals` opens, changed and applied here.
    Trainer,
    /// The creature codex, browsed: what `.bestiary` answers.
    Bestiary,
    /// When the next pulse comes.
    Pulse,
    /// The world events under way.
    WorldEvents,
    /// The Ebon Gate merchants at work.
    EbonGateMerchants,
    /// One of the game's own dialogs, by its id: the Betrayer panel, the
    /// combat panel, one an event adds; offered once the game has sent it.
    Dialog(String),
    /// The area the character is in, laid out, following it.
    Minimap,
    /// The places `.go2 save` keeps, to go to by a click.
    Travel,
    /// The player's notes, read and edited in place.
    Notes,
    /// The quick bar: the game's three bars and the player's own pages, one
    /// at a time.
    Quick,
    /// One of the player's hotbars, its buttons restyled by the
    /// character's state.
    Hotbar,
    /// Every tracked effect not up, in every list.
    Missing,
    /// The Timers panel: the effect lists merged, or only the tracked
    /// effects among them.
    Timers,
    /// One effect chip: a mark and a few words over the effects it
    /// gathers, with a popup listing them.
    Chip,
    /// Everything the model holds for the character, as it prints itself:
    /// for troubleshooting.
    GameState,
    /// Lag: how long the game takes to answer what is typed, the network's
    /// time and its own.
    Lag,
    /// A part of a hub card that is the hub's own (`crate::card`): offered
    /// by the cards' editor alone, never on a play window's list.
    Card(CardPart),
    /// One value of the game state, by its path through the state's print
    ///: offered by the cards' editor.
    Field(Vec<String>),
    /// An indicator the player makes, lit by a rule of their own
    ///: its name, rule and look kept in the
    /// layout by its id, so any number may be placed.
    CustomIndicator,
}

/// A part of a hub card that is the hub's own, drawn by the hub from the
/// character's seat.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardPart {
    /// Its name, and how it is connected.
    Name,
    /// Its name alone.
    Character,
    /// How it is connected alone: connecting, logging in, connected,
    /// reconnecting, or closed.
    Connection,
    /// Where it is and who with: round time, the room, the group; once it
    /// has closed, why.
    Whereabouts,
    /// Window, Log and Quit; Reconnect, Remove and Log once it has closed.
    Buttons,
}

impl CardPart {
    /// Every part, in the editor's order.
    pub const ALL: [CardPart; 5] = [
        CardPart::Name,
        CardPart::Character,
        CardPart::Connection,
        CardPart::Whereabouts,
        CardPart::Buttons,
    ];
}

/// A widget's category: its heading in the Add-a-widget list, and its
/// shelf in Settings' list of widgets, in the order both show them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    /// The story and the streams read beside it, Hydra's own among them.
    Streams,
    /// The bars that fill: the vitals, the mind, the stance, the burden.
    ProgressBars,
    /// The clocks that run down: round time, cast time, stun, the pulse.
    Countdowns,
    /// Spells and effects on the character, by kind.
    Effects,
    /// The status indicators, one a widget.
    Indicators,
    /// What is held and readied: the hands, the spell, the aim.
    Hands,
    /// The room, whole or by its parts, and who is fighting in it.
    Room,
    /// Where the character is: the compass, the minimap, travel.
    Map,
    /// What the game says of the character: experience, its level, its
    /// injuries.
    Character,
    /// The windows the game sends: its listings and its dialogs.
    GamePanels,
    /// What the player works with: bars of buttons, the command line,
    /// containers, the spellbook, notes.
    Tools,
    /// What Hydra adds about itself: the game state, the lag.
    Hydra,
    /// The hub card's own parts: the cards' editor's list alone.
    Card,
}

impl Group {
    /// Every category, in the order the lists show them.
    pub const ALL: [Group; 12] = [
        Group::Streams,
        Group::ProgressBars,
        Group::Countdowns,
        Group::Effects,
        Group::Indicators,
        Group::Hands,
        Group::Room,
        Group::Map,
        Group::Character,
        Group::GamePanels,
        Group::Tools,
        Group::Hydra,
    ];

    /// Its heading in the lists.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Group::Streams => "Streams",
            Group::ProgressBars => "Progress bars",
            Group::Countdowns => "Countdowns",
            Group::Effects => "Effects",
            Group::Indicators => "Indicators",
            Group::Hands => "Hands",
            Group::Room => "Room",
            Group::Map => "Map",
            Group::Character => "Character",
            Group::GamePanels => "Game panels",
            Group::Tools => "Tools",
            Group::Hydra => "Hydra",
            Group::Card => "The card's own",
        }
    }
}

/// Which kinds are alike for a stack's sake (`Widget::kin`): text with
/// text, lists and panels with each other, bars and clocks with each other,
/// indicators together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kin {
    /// Read: the story, the streams, Hydra's own messages.
    Text,
    /// The status indicators.
    Indicators,
    /// Seen at a glance: bars, clocks, hands, the doll.
    Glance,
    /// Lists and panels.
    Panels,
}

impl Widget {
    /// Every kind the list always offers, in its order. Streams and dialogs
    /// the game sends besides are added by the list as they arrive.
    #[must_use]
    pub fn all() -> Vec<Widget> {
        let stream = |id: &str| Widget::Stream(id.to_owned());
        let dialog = |id: &str| Widget::Dialog(id.to_owned());
        let mut every = vec![Widget::Story];
        every.extend(STREAMS.iter().map(|(id, _)| stream(id)));
        every.extend(Category::ALL.map(Widget::Effects));
        every.extend([Widget::Missing, Widget::Timers, Widget::Chip]);
        every.extend(PANEL_STREAMS.iter().map(|(id, _)| stream(id)));
        every.extend([
            Widget::Containers,
            Widget::Inventory,
            Widget::Bestiary,
            Widget::Trainer,
            Widget::Compass,
            Widget::Quick,
            Widget::Hotbar,
            Widget::Room,
            Widget::RoomTitle,
            Widget::RoomDescription,
            Widget::Creatures,
            Widget::Npcs,
            Widget::Objects,
            Widget::Players,
            Widget::Exits,
            Widget::Minimap,
            Widget::Travel,
            Widget::Notes,
            // Character
            Widget::Health,
            Widget::Mana,
            Widget::Stamina,
            Widget::Spirit,
            Widget::Vitals,
            Widget::Stance,
            Widget::Encumbrance,
            Widget::BloodPoints,
            Widget::FieldExperience,
            Widget::RightHand,
            Widget::LeftHand,
            Widget::Prepared,
            Widget::Reserve,
            Widget::Aim,
            Widget::Roundtime,
            Widget::CastTime,
            Widget::Stun,
            Widget::Pulse,
            Widget::Injuries,
            Widget::Uberbar,
            Widget::EnhanciveTimers,
            // Info
            Widget::Resources,
            Widget::Objectives,
            Widget::WorldEvents,
            Widget::EbonGateMerchants,
            dialog("BetrayerPanel"),
            dialog("befriend"),
            Widget::Society,
            Widget::EncumbranceDetail,
            Widget::Mind,
            Widget::NextLevel,
            Widget::Level,
            Widget::TrainingPoints,
            Widget::ConvertedTrainingPoints,
            Widget::ExperienceTotals,
            dialog("combat"),
            Widget::Combat,
            // Hydra
            Widget::Hydra,
            Widget::Input,
            Widget::Lag,
            Widget::GameState,
        ]);
        every.extend(Indicator::ALL.map(Widget::Indicator));
        every.extend([Widget::Statuses, Widget::CustomIndicator]);
        every
    }

    /// One of the effect widgets, which show the tracked effects.
    #[must_use]
    pub fn is_effects(&self) -> bool {
        matches!(
            self,
            Widget::Effects(_) | Widget::Missing | Widget::Timers | Widget::Chip
        )
    }

    /// An effects window: one of the lists, Missing or the Timers panel,
    /// each following what every effects window does where its own page
    /// leaves it unset.
    #[must_use]
    pub fn is_effects_window(&self) -> bool {
        matches!(self, Widget::Effects(_) | Widget::Missing | Widget::Timers)
    }

    /// One of the room's parts, listed with the Room.
    #[must_use]
    pub fn is_room_part(&self) -> bool {
        matches!(
            self,
            Widget::RoomTitle
                | Widget::RoomDescription
                | Widget::Creatures
                | Widget::Npcs
                | Widget::Objects
                | Widget::Players
                | Widget::Exits
        )
    }

    /// Not offered by the list at all: kept so a layout that holds one still
    /// loads (Spellbook, whose work the game's Spells window does; the hunt
    /// pane, which waits on Lich), or a
    /// game dialog Hydra already shows better as its own widget.
    #[must_use]
    pub fn is_hidden(&self) -> bool {
        match self {
            // The hub's cards' own, offered by their editor.
            Widget::Spellbook | Widget::Hunt | Widget::Card(_) | Widget::Field(_) => true,
            // The quick bars are the Quick widget's pages.
            Widget::Dialog(id) => HIDDEN_DIALOGS.contains(&id.as_str()) || id.starts_with("quick"),
            _ => false,
        }
    }

    /// The key a theme gives a kind of widget its own face by: its name,
    /// lowercase, words joined by `_` -- `story`, `room`, `thoughts`,
    /// `round_time`.
    #[must_use]
    pub fn type_key(&self) -> String {
        let mut key = String::new();
        for c in self.name().chars() {
            if c.is_alphanumeric() {
                key.extend(c.to_lowercase());
            } else if !key.is_empty() && !key.ends_with('_') {
                key.push('_');
            }
        }
        key.trim_end_matches('_').to_owned()
    }

    /// What a player calls it: a standalone window's title, and its name in
    /// a list.
    #[must_use]
    pub fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed(match self {
            Widget::Story => "Story",
            Widget::Health => "Health",
            Widget::Mana => "Mana",
            Widget::Stamina => "Stamina",
            Widget::Spirit => "Spirit",
            Widget::Vitals => "Vitals stack",
            Widget::RightHand => "Right hand",
            Widget::LeftHand => "Left hand",
            Widget::Roundtime => "Round time",
            Widget::FieldExperience => "Field experience",
            Widget::BloodPoints => "Blood points",
            Widget::Stun => "Stun time",
            Widget::CastTime => "Cast time",
            Widget::Aim => "Aim",
            Widget::Room => "Room",
            Widget::RoomTitle => "Room name",
            Widget::RoomDescription => "Room description",
            Widget::Creatures => "Targets",
            Widget::Npcs => "NPCs",
            Widget::Objects => "Objects",
            Widget::Players => "Players",
            Widget::Exits => "Exits",
            Widget::Hydra => "Hydra",
            Widget::Input => "Command line",
            Widget::Hunt => "Hunt",
            Widget::Minimap => "Minimap",
            Widget::Travel => "Travel",
            Widget::Notes => "Notes",
            Widget::Quick => "Quick",
            Widget::Hotbar => "Hotbar",
            Widget::Missing => "Missing",
            Widget::Timers => "Custom timers",
            Widget::Chip => "Chip",
            Widget::GameState => "Game state",
            Widget::Lag => "Lag",
            Widget::Stance => "Stance",
            Widget::Encumbrance => "Encumbrance",
            Widget::EncumbranceDetail => "Encumbrance, in words",
            Widget::Mind => "Mind",
            Widget::NextLevel => "Next level",
            Widget::Level => "Level",
            Widget::TrainingPoints => "Training points",
            Widget::ConvertedTrainingPoints => "Converted training points",
            Widget::ExperienceTotals => "Experience",
            Widget::Prepared => "Spell hand",
            Widget::Society => "Society rank",
            Widget::Resources => "Resources",
            Widget::Objectives => "Objectives",
            Widget::Compass => "Compass",
            Widget::Injuries => "Injuries",
            Widget::Uberbar => "Uberbar",
            Widget::EnhanciveTimers => "Enhancive timers",
            Widget::Combat => "Combat",
            Widget::Spellbook => "Spellbook",
            Widget::Reserve => "Reserve slots",
            Widget::Containers => "Containers",
            Widget::Inventory => "Inventory",
            Widget::Trainer => "Skill trainer",
            Widget::Bestiary => "Bestiary",
            Widget::Pulse => "Pulse timer",
            Widget::WorldEvents => "World events",
            Widget::EbonGateMerchants => "Ebon Gate merchants",
            Widget::Indicator(indicator) => indicator.name(),
            Widget::Statuses => "Custom statuses",
            Widget::CustomIndicator => UNNAMED_INDICATOR,
            Widget::Effects(category) => category.name(),
            Widget::Stream(id) => return stream_name(id),
            Widget::Dialog(id) => return dialog_name(id),
            Widget::Card(CardPart::Name) => "Name and connection",
            Widget::Card(CardPart::Character) => "Name",
            Widget::Card(CardPart::Connection) => "Connection",
            Widget::Card(CardPart::Whereabouts) => "Room and group",
            Widget::Card(CardPart::Buttons) => "Buttons",
            Widget::Field(path) => return Cow::Owned(field_name(path)),
        })
    }

    /// Its category: in the Add-a-widget list, and in Settings' list of
    /// widgets.
    #[must_use]
    pub fn group(&self) -> Group {
        match self {
            // A stream is read, the story's kin, but for the game's listings.
            Widget::Stream(id) if PANEL_STREAMS.iter().any(|(known, _)| known == id) => {
                Group::GamePanels
            }
            Widget::Story | Widget::Hydra | Widget::Hunt | Widget::Stream(_) => Group::Streams,
            Widget::Dialog(_) => Group::GamePanels,
            Widget::Health
            | Widget::Mana
            | Widget::Stamina
            | Widget::Spirit
            | Widget::Vitals
            | Widget::BloodPoints
            | Widget::FieldExperience
            | Widget::Mind
            | Widget::NextLevel
            | Widget::Encumbrance
            | Widget::Stance => Group::ProgressBars,
            Widget::Roundtime | Widget::CastTime | Widget::Stun | Widget::Pulse => {
                Group::Countdowns
            }
            Widget::Effects(_) | Widget::Missing | Widget::Timers | Widget::Chip => Group::Effects,
            Widget::Indicator(_) | Widget::Statuses | Widget::CustomIndicator => Group::Indicators,
            Widget::RightHand
            | Widget::LeftHand
            | Widget::Prepared
            | Widget::Reserve
            | Widget::Aim => Group::Hands,
            kind if kind.is_room_part() => Group::Room,
            // (the room's parts, listed with the Room above; named here so
            // every kind is)
            Widget::Room
            | Widget::Combat
            | Widget::RoomTitle
            | Widget::RoomDescription
            | Widget::Creatures
            | Widget::Npcs
            | Widget::Objects
            | Widget::Players
            | Widget::Exits => Group::Room,
            Widget::Compass | Widget::Minimap | Widget::Travel => Group::Map,
            Widget::Injuries
            | Widget::Uberbar
            | Widget::EnhanciveTimers
            | Widget::ExperienceTotals
            | Widget::Level
            | Widget::TrainingPoints
            | Widget::ConvertedTrainingPoints
            | Widget::EncumbranceDetail
            | Widget::Society
            | Widget::Resources => Group::Character,
            Widget::Objectives | Widget::WorldEvents | Widget::EbonGateMerchants => {
                Group::GamePanels
            }
            Widget::Hotbar
            | Widget::Quick
            | Widget::Input
            | Widget::Containers
            | Widget::Inventory
            | Widget::Spellbook
            | Widget::Trainer
            | Widget::Notes
            | Widget::Bestiary => Group::Tools,
            Widget::GameState | Widget::Lag => Group::Hydra,
            Widget::Card(_) | Widget::Field(_) => Group::Card,
        }
    }

    /// Whether it may be a tab of a stack: the story, the streams and
    /// Hydra's own messages, which are read; nothing else stacks.
    #[must_use]
    pub fn stacks(&self) -> bool {
        self.kin() == Kin::Text
    }

    /// Which kinds are alike for a stack's sake. Only the read ones stack
    /// ([`Self::stacks`]). Coarser than the categories, and unchanged by
    /// them.
    #[must_use]
    pub fn kin(&self) -> Kin {
        match self {
            Widget::Story | Widget::Stream(_) | Widget::Hydra | Widget::Hunt => Kin::Text,
            Widget::Indicator(_) | Widget::Statuses | Widget::CustomIndicator => Kin::Indicators,
            Widget::Health
            | Widget::Mana
            | Widget::Stamina
            | Widget::Spirit
            | Widget::Vitals
            | Widget::RightHand
            | Widget::LeftHand
            | Widget::Roundtime
            | Widget::Stun
            | Widget::FieldExperience
            | Widget::BloodPoints
            | Widget::CastTime
            | Widget::Aim
            | Widget::Mind
            | Widget::NextLevel
            | Widget::Level
            | Widget::TrainingPoints
            | Widget::ConvertedTrainingPoints
            | Widget::ExperienceTotals
            | Widget::Prepared
            | Widget::Compass
            | Widget::Injuries
            | Widget::Combat
            | Widget::Reserve
            | Widget::Pulse
            | Widget::Lag => Kin::Glance,
            _ => Kin::Panels,
        }
    }

    /// The name of its emblem in an emblem style, when it is a stat's bar:
    /// `health`, `field_experience`; `second`, stamina's lungs and the
    /// pulse's bell in place of the winged boot and the watch.
    #[must_use]
    pub fn emblem(&self, second: bool) -> Option<&'static str> {
        Some(match self {
            Widget::Health => "health",
            Widget::Mana => "mana",
            Widget::Stamina if second => "stamina_lungs",
            Widget::Stamina => "stamina",
            Widget::Spirit => "spirit",
            Widget::Stance => "stance",
            Widget::Encumbrance => "encumbrance",
            Widget::Mind => "mind",
            Widget::FieldExperience => "field_experience",
            Widget::NextLevel => "next_level",
            Widget::Pulse if second => "pulse_bell",
            Widget::Pulse => "pulse",
            Widget::BloodPoints => "blood_points",
            _ => return None,
        })
    }

    /// What its two emblems are called, when its stat has a second.
    #[must_use]
    pub fn emblems(&self) -> Option<(&'static str, &'static str)> {
        match self {
            Widget::Stamina => Some(("Winged boot", "Lungs")),
            Widget::Pulse => Some(("Pocket watch", "Bell")),
            _ => None,
        }
    }

    /// The palette's token its bar fills with, when it is one bar.
    #[must_use]
    pub fn bar_token(&self) -> Option<Token> {
        Some(match self {
            Widget::Health => Token::Health,
            // A cast's roundtime in the mana's colour: a cast spends it.
            Widget::Mana | Widget::CastTime => Token::Mana,
            Widget::Stamina => Token::Stamina,
            Widget::Spirit | Widget::Vitals => Token::Spirit,
            Widget::FieldExperience | Widget::Mind => Token::Mind,
            Widget::BloodPoints => Token::Blood,
            Widget::Stance => Token::Stance,
            Widget::Encumbrance => Token::Encumbrance,
            Widget::NextLevel => Token::Level,
            Widget::Pulse => Token::Pulse,
            Widget::Roundtime => Token::Warning,
            Widget::Stun => Token::Wrong,
            _ => return None,
        })
    }

    /// Whether it draws lines the Find bar looks through: the story, or a
    /// stream.
    #[must_use]
    pub fn has_lines(&self) -> bool {
        matches!(self, Self::Story | Self::Stream(_))
    }

    /// Whether it is one character's story, which never follows another
    /// character: no window mixes two characters' story. Hydra's messages count as its story, and
    /// so does each of its streams.
    #[must_use]
    pub fn is_story(&self) -> bool {
        matches!(self, Widget::Story | Widget::Hydra | Widget::Stream(_))
    }

    /// The size it would like, across and down in points, when nothing else
    /// says: a bar or a hand is one line, a list a few, the story as much as
    /// it is given (its geometry is the widget's to say).
    #[must_use]
    pub fn size(&self) -> [f32; 2] {
        let (width, height) = match self {
            Widget::Story => (480.0, 320.0),
            Widget::Hydra | Widget::Stream(_) => (320.0, 120.0),
            Widget::Hunt => (260.0, 90.0),
            Widget::GameState => (380.0, 420.0),
            Widget::Minimap => (260.0, 220.0),
            Widget::Travel => (240.0, 160.0),
            Widget::Notes => (460.0, 260.0),
            Widget::Quick => (480.0, 26.0),
            Widget::Hotbar => (320.0, 40.0),
            Widget::RoomDescription => (320.0, 80.0),
            Widget::Room => (320.0, 160.0),
            Widget::Creatures | Widget::Npcs | Widget::Objects | Widget::Players => (260.0, 40.0),
            Widget::ExperienceTotals | Widget::Resources | Widget::Reserve => (260.0, 60.0),
            Widget::Spellbook | Widget::Containers | Widget::Inventory => (280.0, 200.0),
            Widget::Trainer => (460.0, 380.0),
            Widget::Bestiary => (420.0, 320.0),
            Widget::WorldEvents => (300.0, 80.0),
            Widget::EbonGateMerchants => (300.0, 200.0),
            Widget::Objectives | Widget::Effects(_) | Widget::Missing | Widget::Timers => {
                (300.0, 100.0)
            }
            Widget::Chip => (160.0, LINE + 8.0),
            Widget::Indicator(_) | Widget::CustomIndicator | Widget::Card(CardPart::Connection) => {
                (100.0, LINE)
            }
            Widget::Statuses => (220.0, 60.0),
            Widget::Compass => (160.0, 120.0),
            Widget::Injuries => (180.0, 240.0),
            Widget::Uberbar => (300.0, 420.0),
            Widget::EnhanciveTimers => (240.0, 100.0),
            Widget::Vitals => (240.0, 240.0),
            Widget::Combat | Widget::Dialog(_) => (260.0, 140.0),
            Widget::Roundtime | Widget::CastTime | Widget::Stun | Widget::Aim | Widget::Lag => {
                (110.0, LINE)
            }
            Widget::FieldExperience
            | Widget::BloodPoints
            | Widget::Health
            | Widget::Mana
            | Widget::Stamina
            | Widget::Spirit
            | Widget::RightHand
            | Widget::LeftHand
            | Widget::RoomTitle
            | Widget::Exits
            | Widget::Stance
            | Widget::Encumbrance
            | Widget::EncumbranceDetail
            | Widget::Mind
            | Widget::NextLevel
            | Widget::Level
            | Widget::TrainingPoints
            | Widget::ConvertedTrainingPoints
            | Widget::Prepared
            | Widget::Society
            | Widget::Input
            | Widget::Pulse => (260.0, LINE),
            Widget::Card(CardPart::Name) => (200.0, LINE),
            Widget::Card(CardPart::Character) => (120.0, LINE),
            Widget::Card(CardPart::Whereabouts) => (312.0, LINE),
            Widget::Card(CardPart::Buttons) => (200.0, 24.0),
            Widget::Field(_) => (220.0, LINE),
        };
        [width, height]
    }
}

/// The game's listing streams, each a whole window: id, name.
pub const PANEL_STREAMS: [(&str, &str); 5] = [
    ("bounty", "Bounty"),
    ("society", "Society"),
    ("Spells", "Spells"),
    ("inv", "Worn items"),
    ("reserve", "Reserved items"),
];

/// Game dialogs the list never offers: Hydra's own widgets show them better.
pub const HIDDEN_DIALOGS: [&str; 8] = [
    "Active Spells",
    "Buffs",
    "Debuffs",
    "Cooldowns",
    "minivitals",
    "expr",
    "encum",
    "stance",
];

/// A stream's name: the one it is known by, or its id with a capital.
#[must_use]
pub fn stream_name(id: &str) -> Cow<'static, str> {
    if let Some((_, name)) = STREAMS
        .iter()
        .chain(PANEL_STREAMS.iter())
        .find(|(known, _)| *known == id)
    {
        return Cow::Borrowed(name);
    }
    let mut chars = id.chars();
    Cow::Owned(
        chars
            .next()
            .map(|first| first.to_uppercase().chain(chars).collect())
            .unwrap_or_default(),
    )
}

/// A dialog's name, from its id: `BetrayerPanel` is "Betrayer panel",
/// `combat` "Combat".
#[must_use]
pub fn dialog_name(id: &str) -> Cow<'static, str> {
    match id {
        "combat" => return Cow::Borrowed("Combat actions"),
        "BetrayerPanel" => return Cow::Borrowed("Betrayer panel"),
        "quick" => return Cow::Borrowed("Quick"),
        "quick-combat" => return Cow::Borrowed("Quick: combat"),
        "quick-simu" => return Cow::Borrowed("Quick: simu"),
        _ => {}
    }
    let mut name = String::new();
    let mut last_lower = false;
    for c in id.chars() {
        if c.is_uppercase() && last_lower {
            name.push(' ');
            name.extend(c.to_lowercase());
        } else if name.is_empty() {
            name.extend(c.to_uppercase());
        } else {
            name.push(c);
        }
        last_lower = c.is_lowercase();
    }
    Cow::Owned(name)
}

/// What a Field at `path` is called: its last name, words apart, and the
/// place in its list when it is an item of one -- `effects 2`. It names
/// the field's cell in the cards' editor and its hover text; the card shows
/// the value alone.
#[must_use]
pub fn field_name(path: &[String]) -> String {
    let words = |step: &str| step.trim_matches('"').replace('_', " ");
    match path {
        [] => "Field".to_owned(),
        [.., named, last] if place(last).is_some() && place(named).is_none() => {
            format!("{} {}", words(named), place(last).unwrap_or_default())
        }
        [.., last] => match place(last) {
            Some(at) => format!("item {at}"),
            None => words(last),
        },
    }
}

/// A step that is an item's place in a list: its number.
fn place(step: &str) -> Option<usize> {
    step.strip_prefix('[')?.strip_suffix(']')?.parse().ok()
}

/// One status indicator, as the game names it
/// (`crates/hydra-model/src/status.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Indicator {
    /// Standing.
    Standing,
    /// Kneeling.
    Kneeling,
    /// Sitting.
    Sitting,
    /// Lying down.
    Prone,
    /// Stunned.
    Stunned,
    /// Bleeding.
    Bleeding,
    /// Hidden.
    Hidden,
    /// Invisible.
    Invisible,
    /// Webbed.
    Webbed,
    /// In a group.
    Joined,
    /// Dead.
    Dead,
    /// Bound.
    Bound,
    /// Calmed.
    Calmed,
    /// Throat cut.
    Cutthroat,
    /// Silenced.
    Silenced,
    /// Asleep.
    Sleeping,
    /// Thorned.
    Thorned,
    /// Poisoned.
    Poisoned,
    /// Diseased.
    Diseased,
    /// Leading a group with members: the model's own status, from the
    /// group's lines.
    Leader,
}

impl Indicator {
    /// Every indicator, in the order the model lists them.
    pub const ALL: [Indicator; 20] = [
        Indicator::Standing,
        Indicator::Kneeling,
        Indicator::Sitting,
        Indicator::Prone,
        Indicator::Stunned,
        Indicator::Bleeding,
        Indicator::Hidden,
        Indicator::Invisible,
        Indicator::Webbed,
        Indicator::Joined,
        Indicator::Dead,
        Indicator::Bound,
        Indicator::Calmed,
        Indicator::Cutthroat,
        Indicator::Silenced,
        Indicator::Sleeping,
        Indicator::Thorned,
        Indicator::Poisoned,
        Indicator::Diseased,
        Indicator::Leader,
    ];

    /// The model's id for it (`StatusInfo`), which is its name there.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Indicator::Standing => "standing",
            Indicator::Kneeling => "kneeling",
            Indicator::Sitting => "sitting",
            Indicator::Prone => "prone",
            Indicator::Stunned => "stunned",
            Indicator::Bleeding => "bleeding",
            Indicator::Hidden => "hidden",
            Indicator::Invisible => "invisible",
            Indicator::Webbed => "webbed",
            Indicator::Joined => "joined",
            Indicator::Dead => "dead",
            Indicator::Bound => "bound",
            Indicator::Calmed => "calmed",
            Indicator::Cutthroat => "cutthroat",
            Indicator::Silenced => "silenced",
            Indicator::Sleeping => "sleeping",
            Indicator::Thorned => "thorned",
            Indicator::Poisoned => "poisoned",
            Indicator::Diseased => "diseased",
            Indicator::Leader => "leader",
        }
    }

    /// What a player calls it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Indicator::Standing => "Standing",
            Indicator::Kneeling => "Kneeling",
            Indicator::Sitting => "Sitting",
            Indicator::Prone => "Prone",
            Indicator::Stunned => "Stunned",
            Indicator::Bleeding => "Bleeding",
            Indicator::Hidden => "Hidden",
            Indicator::Invisible => "Invisible",
            Indicator::Webbed => "Webbed",
            Indicator::Joined => "Grouped",
            Indicator::Dead => "Dead",
            Indicator::Bound => "Bound",
            Indicator::Calmed => "Calmed",
            Indicator::Cutthroat => "Throat cut",
            Indicator::Silenced => "Silenced",
            Indicator::Sleeping => "Asleep",
            Indicator::Thorned => "Thorned",
            Indicator::Poisoned => "Poisoned",
            Indicator::Diseased => "Diseased",
            Indicator::Leader => "Group leader",
        }
    }

    /// The palette's token for it when on: the dangers warm, the postures
    /// and the rest cool.
    #[must_use]
    pub fn token(self) -> Token {
        match self {
            Indicator::Stunned | Indicator::Webbed | Indicator::Bound | Indicator::Calmed => {
                Token::Stunned
            }
            Indicator::Bleeding | Indicator::Dead | Indicator::Cutthroat => Token::Bleeding,
            Indicator::Poisoned | Indicator::Diseased | Indicator::Thorned => Token::Poisoned,
            Indicator::Hidden | Indicator::Invisible => Token::Hidden,
            Indicator::Silenced | Indicator::Sleeping => Token::Silenced,
            Indicator::Standing
            | Indicator::Kneeling
            | Indicator::Sitting
            | Indicator::Prone
            | Indicator::Joined
            | Indicator::Leader => Token::Posture,
        }
    }
}

/// One of the game's lists of effects, as it names its dialogs
/// (`crates/hydra-model/src/effects.rs`, `EFFECT_DIALOGS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    /// Active Spells.
    ActiveSpells,
    /// Buffs.
    Buffs,
    /// Debuffs.
    Debuffs,
    /// Cooldowns.
    Cooldowns,
}

impl Category {
    /// Every list, in the order the game's dialogs name them.
    pub const ALL: [Category; 4] = [
        Category::ActiveSpells,
        Category::Buffs,
        Category::Debuffs,
        Category::Cooldowns,
    ];

    /// The game's dialog id for it, as the model files its effects: exact,
    /// because effects are looked up by it.
    #[must_use]
    pub fn game_id(self) -> &'static str {
        match self {
            Category::ActiveSpells => "Active Spells",
            Category::Buffs => "Buffs",
            Category::Debuffs => "Debuffs",
            Category::Cooldowns => "Cooldowns",
        }
    }

    /// What a player calls it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Category::ActiveSpells => "Active spells",
            Category::Buffs => "Buffs",
            Category::Debuffs => "Debuffs",
            Category::Cooldowns => "Cooldowns",
        }
    }

    /// The palette's token its bars fill with.
    #[must_use]
    pub fn token(self) -> Token {
        match self {
            Category::ActiveSpells => Token::ActiveSpells,
            Category::Buffs => Token::Buffs,
            Category::Debuffs => Token::Debuffs,
            Category::Cooldowns => Token::Cooldowns,
        }
    }
}

/// The line that targets the creature after `current` in `ids`, the
/// game's list of ones to attack, or before it (`forward` or not), round
/// from the last to the first: the first, or the last, when none of them is
/// targeted. None while the game lists nothing.
#[must_use]
pub fn target(ids: &[i64], current: Option<i64>, forward: bool) -> Option<String> {
    let last = ids.len().checked_sub(1)?;
    let at = current.and_then(|current| ids.iter().position(|id| *id == current));
    let next = match (at, forward) {
        (Some(at), true) if at < last => at + 1,
        (_, true) => 0,
        (Some(at), false) if at > 0 => at - 1,
        (_, false) => last,
    };
    Some(format!("target #{}", ids[next]))
}

/// Seconds as a clock: `1:59`, or `1:02:03` past the hour.
#[must_use]
pub fn clock(seconds: u32) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// What the pulse bar says at server second `now`, and how full it is: a
/// countdown from the pulse to the earliest the next can come, 45 seconds,
/// which goes on below zero until it does -- *"Pulse 20s"*, *"Pulse 0s"*,
/// *"Pulse -12s"*, the next coming by -30 -- and a mark, `✦`, when the next
/// brings mana; the bar filling as it nears and full once it is due;
/// `name` asking before the first pulse or the game's clock.
#[must_use]
pub fn pulse_said(pulse: Option<&Pulse>, now: Option<u32>, name: &str) -> (String, Option<u32>) {
    let clock = pulse
        .zip(now)
        .and_then(|(pulse, now)| pulse_clock(pulse, now).map(|left| (pulse, left)));
    match clock {
        None => (format!("{name} ?"), None),
        Some((pulse, left)) => {
            let min = i64::from(pulse.min.max(1));
            let passed = (min - left).clamp(0, min);
            let full = u32::try_from(passed * 100 / min).unwrap_or(100);
            let mana = if pulse.mana { " \u{2726}" } else { "" };
            (format!("{name} {left}s{mana}"), Some(full))
        }
    }
}

/// The pulse as a clock at server second `now`: seconds to its earliest,
/// then below zero, how late it is, until it comes and the clock starts
/// again: 20 counting down to 0, then -1, -2, -3, until the pulse comes.
#[must_use]
pub fn pulse_clock(pulse: &Pulse, now: u32) -> Option<i64> {
    let at = pulse.at?;
    Some(i64::from(pulse.min) - i64::from(now.saturating_sub(at)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(steps: &[&str]) -> Vec<String> {
        steps.iter().map(|step| (*step).to_owned()).collect()
    }

    /// The name is for the editor and the hover text; the card shows the value
    /// alone.
    #[test]
    fn a_field_is_named_by_its_last_step() {
        assert_eq!(field_name(&path(&["character", "level"])), "level");
        assert_eq!(
            field_name(&path(&["character", "silver_coins"])),
            "silver coins"
        );
        assert_eq!(field_name(&path(&["effects", "[1]"])), "effects 1");
        assert_eq!(field_name(&path(&["effects", "[1]", "name"])), "name");
        assert_eq!(field_name(&path(&["tags", "\"rm\""])), "rm");
    }

    /// The next creature after the one targeted, round; the one before;
    /// the first or the last with none targeted; nothing with none listed.
    #[test]
    fn targets_go_round_the_games_list() {
        let ids = [11, 22, 33];
        let next = |current, forward| target(&ids, current, forward);
        assert_eq!(next(Some(11), true).as_deref(), Some("target #22"));
        assert_eq!(next(Some(33), true).as_deref(), Some("target #11"), "round");
        assert_eq!(next(Some(22), false).as_deref(), Some("target #11"));
        assert_eq!(
            next(Some(11), false).as_deref(),
            Some("target #33"),
            "round back"
        );
        assert_eq!(next(None, true).as_deref(), Some("target #11"));
        assert_eq!(
            next(Some(99), false).as_deref(),
            Some("target #33"),
            "gone: the last"
        );
        assert_eq!(target(&[], Some(11), true), None);
        assert_eq!(
            target(&[-5], None, true).as_deref(),
            Some("target #-5"),
            "a player's id is negative"
        );
    }
}
