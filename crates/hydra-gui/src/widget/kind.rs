//! The catalog's kinds: what each is called, which of the Add-a-widget
//! list's groups it is in, and the size it would like. Kept apart from the
//! facade so a new kind is a variant and a line in each table here.

use std::borrow::Cow;

use egui::Vec2;
use serde::{Deserialize, Serialize};

use super::LINE;
use super::status::{Category, Indicator};

/// One kind of widget: what it shows.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Widget {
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
    /// (`widget/status.rs`).
    Statuses,
    /// One of the game's lists of effects.
    Effects(Category),
    /// The room's ways out, as a compass rose.
    Compass,
    /// The injury doll: each hurt part, wound over scar.
    Injuries,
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
    /// The Ebon Gate merchants at work (`widget/merchants.rs`).
    EbonGateMerchants,
    /// One of the game's own dialogs, by its id: the Betrayer panel, the
    /// combat panel, one an event adds; offered once the game has sent it.
    Dialog(String),
    /// The area the character is in, laid out, following it.
    Minimap,
    /// The places `.go2 save` keeps, to go to by a click (`widget/travel.rs`).
    Travel,
    /// The player's notes, read and edited in place (`widget/notes.rs`).
    Notes,
    /// The quick bar: the game's three bars and the player's own pages, one
    /// at a time (`widget/quick.rs`).
    Quick,
    /// One of the player's hotbars, its buttons restyled by the
    /// character's state (`widget/hotbar.rs`).
    Hotbar,
    /// Every tracked effect not up, in every list (`widget/effects.rs`).
    Missing,
    /// The Timers panel: the effect lists merged, or only the tracked
    /// effects among them (`widget/effects.rs`).
    Timers,
    /// One effect chip: a mark and a few words over the effects it
    /// gathers, with a popup listing them (`widget/chip.rs`).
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
    /// (`widget/field.rs`): offered by the cards' editor.
    Field(Vec<String>),
    /// An indicator the player makes, lit by a rule of their own
    /// (`widget/custom_indicator.rs`): its name, rule and look kept in the
    /// layout by its id, so any number may be placed.
    CustomIndicator,
}

/// A part of a hub card that is the hub's own, drawn by the hub from the
/// character's seat.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CardPart {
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
    pub(crate) const ALL: [CardPart; 5] = [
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
pub(crate) enum Group {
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
    pub(crate) const ALL: [Group; 12] = [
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
    pub(crate) fn name(self) -> &'static str {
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
pub(crate) enum Kin {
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
    pub(crate) fn all() -> Vec<Widget> {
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
    pub(crate) fn is_effects(&self) -> bool {
        matches!(
            self,
            Widget::Effects(_) | Widget::Missing | Widget::Timers | Widget::Chip
        )
    }

    /// An effects window: one of the lists, Missing or the Timers panel,
    /// each following what every effects window does where its own page
    /// leaves it unset.
    pub(crate) fn is_effects_window(&self) -> bool {
        matches!(self, Widget::Effects(_) | Widget::Missing | Widget::Timers)
    }

    /// One of the room's parts, listed with the Room.
    pub(crate) fn is_room_part(&self) -> bool {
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
    pub(crate) fn is_hidden(&self) -> bool {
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
    pub(crate) fn type_key(&self) -> String {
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
    pub(crate) fn name(&self) -> Cow<'static, str> {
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
            Widget::CustomIndicator => super::custom_indicator::UNNAMED,
            Widget::Effects(category) => category.name(),
            Widget::Stream(id) => return stream_name(id),
            Widget::Dialog(id) => return dialog_name(id),
            Widget::Card(CardPart::Name) => "Name and connection",
            Widget::Card(CardPart::Character) => "Name",
            Widget::Card(CardPart::Connection) => "Connection",
            Widget::Card(CardPart::Whereabouts) => "Room and group",
            Widget::Card(CardPart::Buttons) => "Buttons",
            Widget::Field(path) => return Cow::Owned(super::field::name(path)),
        })
    }

    /// Its category: in the Add-a-widget list, and in Settings' list of
    /// widgets.
    pub(crate) fn group(&self) -> Group {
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
    pub(crate) fn stacks(&self) -> bool {
        self.kin() == Kin::Text
    }

    /// Which kinds are alike for a stack's sake. Only the read ones stack
    /// ([`Self::stacks`]). Coarser than the categories, and unchanged by
    /// them.
    pub(crate) fn kin(&self) -> Kin {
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

    /// How it draws its bar unless the player picks otherwise, when it is
    /// one bar: a vital says its label, numbers and percent; the pulse its
    /// words. `None` for a widget that is not a bar.
    pub(crate) fn bar_look(&self) -> Option<crate::bar::Look> {
        use crate::bar::{Fills, Look, Place, Says, Threshold};
        let vital = Says {
            label: true,
            numbers: true,
            percent: true,
            words: false,
        };
        let worded = Says {
            label: true,
            numbers: false,
            percent: true,
            words: true,
        };
        let says = match self {
            Widget::Health
            | Widget::Mana
            | Widget::Stamina
            | Widget::Spirit
            | Widget::FieldExperience
            | Widget::BloodPoints => vital,
            // The game words these: the label, its word and the percent.
            Widget::Stance | Widget::Encumbrance | Widget::Mind | Widget::NextLevel => worded,
            Widget::Pulse => Says {
                label: true,
                numbers: false,
                percent: false,
                words: false,
            },
            // The stack says nothing inside: its page's rows for words are
            // not drawn.
            Widget::Vitals => Says {
                label: false,
                numbers: false,
                percent: false,
                words: false,
            },
            _ => return None,
        };
        Some(Look {
            // The stack's rings take its look: fills and tracks of a ring.
            fills: if *self == Widget::Vitals {
                Fills::Ring
            } else {
                Fills::Right
            },
            place: Place::Inside,
            says,
            color: None,
            overlay: None,
            background: None,
            track: crate::bar::Track::default(),
            fill_image: None,
            ring: Look::RING,
            clock: false,
            text_color: None,
            outline_color: None,
            outline: Look::OUTLINE,
            second_emblem: false,
            stat: None,
            // Encumbrance grades itself: green to 20, yellow to 40, red
            // from 41. No other bar has thresholds unless the player sets
            // them.
            thresholds: if *self == Widget::Encumbrance {
                vec![
                    Threshold {
                        from: 0,
                        color: [0x40, 0xa0, 0x40],
                    },
                    Threshold {
                        from: 21,
                        color: [0xd0, 0xb0, 0x00],
                    },
                    Threshold {
                        from: 41,
                        color: [0xc0, 0x30, 0x30],
                    },
                ]
            } else {
                Vec::new()
            },
        })
    }

    /// The name of its emblem in an emblem style, when it is a stat's bar:
    /// `health`, `field_experience`; `second`, stamina's lungs and the
    /// pulse's bell in place of the winged boot and the watch.
    pub(crate) fn emblem(&self, second: bool) -> Option<&'static str> {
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
    pub(crate) fn emblems(&self) -> Option<(&'static str, &'static str)> {
        match self {
            Widget::Stamina => Some(("Winged boot", "Lungs")),
            Widget::Pulse => Some(("Pocket watch", "Bell")),
            _ => None,
        }
    }

    /// The palette's token its bar fills with, when it is one bar.
    pub(crate) fn bar_token(&self) -> Option<crate::theme::T> {
        use crate::theme::T;
        Some(match self {
            Widget::Health => T::Health,
            Widget::Mana => T::Mana,
            Widget::Stamina => T::Stamina,
            Widget::Spirit | Widget::Vitals => T::Spirit,
            Widget::FieldExperience | Widget::Mind => T::Mind,
            Widget::BloodPoints => T::Blood,
            Widget::Stance => T::Stance,
            Widget::Encumbrance => T::Encumbrance,
            Widget::NextLevel => T::Level,
            Widget::Pulse => T::Pulse,
            _ => return None,
        })
    }

    /// Whether it draws lines the Find bar looks through: the story, or a
    /// stream.
    pub(crate) fn has_lines(&self) -> bool {
        matches!(self, Self::Story | Self::Stream(_))
    }

    /// Whether it is one character's story, which never follows another
    /// character: no window mixes two characters' story. Hydra's messages count as its story, and
    /// so does each of its streams.
    pub(crate) fn is_story(&self) -> bool {
        matches!(self, Widget::Story | Widget::Hydra | Widget::Stream(_))
    }

    /// The size it would like, when nothing else says: a bar or a hand is
    /// one line, a list a few, the story as much as it is given
    /// (its geometry is the widget's to say).
    pub(crate) fn size(&self) -> Vec2 {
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
        Vec2::new(width, height)
    }
}

/// The streams read alongside the story, in the list's order: id, name.
pub(crate) use hydra_ui::story::STREAMS;

/// The game's listing streams, each a whole window: id, name.
pub(crate) const PANEL_STREAMS: [(&str, &str); 5] = [
    ("bounty", "Bounty"),
    ("society", "Society"),
    ("Spells", "Spells"),
    ("inv", "Worn items"),
    ("reserve", "Reserved items"),
];

/// Game dialogs the list never offers: Hydra's own widgets show them better.
const HIDDEN_DIALOGS: [&str; 8] = [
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
pub(crate) fn stream_name(id: &str) -> Cow<'static, str> {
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
pub(crate) fn dialog_name(id: &str) -> Cow<'static, str> {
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
