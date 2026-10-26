//! The palette's tokens: every colour Hydra draws, named by what it means,
//! and a palette holding a colour for each.
//!
//! A token names a meaning, never a screen: *health*, not *the bar in the
//! vitals window*. A frontend asks the palette for a token's colour and
//! draws with it; a theme fills the palette from its recipe and pins. Until
//! one does, [`Palette::bare`] holds Hydra's plain colours over egui's own
//! dark mode: not a theme, and never shipped as one.
//!
//! Beside the tokens: the harmony generator (`harmony.rs`, `oklch.rs`), theme
//! files (`file.rs`), a theme's shape (`shape.rs`) and type (`typeface.rs`),
//! a character's own theme ([`Chosen`]) and Wrayth's colours (`wrayth.rs`).

mod file;
mod harmony;
mod oklch;
mod shape;
mod typeface;
mod wrayth;

pub use file::{Chosen, Outfit, RecipeFile, Theme, Themes, file_stem};
pub use harmony::{Group, Recipe, Role, Scheme, generate, hue_variants, seed_swatches};
pub use oklch::{contrast, delta_e, hue_distance};
pub use shape::{Buttons, Corners, CornersFile, Density, Shape, ShapeFile, TabStyle, TitleAlign};
pub use typeface::{Face, Type, TypeFile};
pub use wrayth::{Skin, import as import_wrayth, pins_from_wrayth, read_skin, settings_presets};

/// A colour: red, green, blue, as a bar's look and the settings pages
/// already write one.
pub type Rgb = [u8; 3];

/// `#rrggbb` (or `#rgb`, or `#rrggbbaa` with the alpha ignored) as a colour.
#[must_use]
pub fn parse_hex(text: &str) -> Option<Rgb> {
    let digits = text.trim().strip_prefix('#')?;
    // Hex digits only, before anything is cut by bytes (UI-4).
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let expanded: String = match digits.len() {
        3 => digits.chars().flat_map(|c| [c, c]).collect(),
        6 | 8 => digits[..6].to_owned(),
        _ => return None,
    };
    let byte = |at: usize| u8::from_str_radix(expanded.get(at..at + 2)?, 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// A colour as `#rrggbb`.
#[must_use]
pub fn hex([red, green, blue]: Rgb) -> String {
    format!("#{red:02x}{green:02x}{blue:02x}")
}

/// A colour Hydra draws, by its meaning.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Token {
    // Surfaces and the text on them: what egui's own visuals are set from.
    /// The window's and every panel's ground.
    Canvas,
    /// A control's ground at rest: a button, a frame.
    Surface,
    /// A control's ground under the pointer or pressed.
    Raised,
    /// A ground sunk into the surface: a text field, a scroll trough.
    Inset,
    /// A separator, a frame's edge.
    Line,
    /// An edge with attention: the window's, a hovered control's.
    LineStrong,
    /// Text.
    Text,
    /// Weak text.
    Muted,
    /// Behind selected text.
    Selection,
    /// A tab's ground, where its style fills it.
    Tab,
    /// The shown tab's ground.
    TabShown,
    // Accents and Hydra's own text.
    /// The accent: what is chosen, a guide while arranging, a find's hit.
    Accent,
    /// A link's colour in the story, where it is not bold.
    Link,
    /// Hydra's own words among the game's: its answers.
    Hydra,
    /// A warning: roundtime, a bar's notice, an alert's ground.
    Warning,
    /// Something lost or wrong: an error, a stun, lines missed.
    Wrong,
    // The game's text.
    /// A room's name, the `roomName` preset.
    RoomName,
    /// The plate under a room's name, where one is drawn; no widget draws
    /// it yet.
    RoomPlate,
    /// A creature's name: `monsterbold`, the room window's creatures.
    Creature,
    /// A player's name in the room window.
    Player,
    /// An object's name in the room window.
    Object,
    /// A container in the Inventory panel: a bag, a pack, a sheath.
    Container,
    /// A container shut or locked, in the Inventory panel.
    Shut,
    /// The `speech` preset.
    Speech,
    /// The `whisper` preset.
    Whisper,
    /// The `thought` preset.
    Thought,
    /// A room's description, the `roomDesc` style.
    RoomDesc,
    /// The `watching` preset: what is seen of another through `watch`.
    Watching,
    /// A link that sends a command, the `command` preset: Lich's and the
    /// game's `<d cmd=>`.
    Command,
    /// A link under the pointer, the `selectedLink` preset.
    SelectedLink,
    /// A creature's death, the `creature_death` preset: its line as the
    /// bestiary has it.
    CreatureDeath,
    /// A fatal critical hit, the `fatal_crit` preset: the crit the combat
    /// reader read as a killing blow, which a creature immune to them never
    /// suffers. Drawn as the story's own text until a theme pins it.
    FatalCrit,
    /// A creature preparing a spell, the `creature_prep` preset: the warning
    /// before the cast lands.
    CreaturePrep,
    /// A creature about to land a special -- a bind, a web, a silence -- the
    /// `creature_trigger` preset.
    CreatureTrigger,
    /// A creature standing up or shaking off a stun, the `creature_recover`
    /// preset.
    CreatureRecover,
    /// A flare, the `flare` preset: a weapon's or armor's proc, as the
    /// combat reader read it.
    Flare,
    /// A status landing on the character -- stunned, webbed, knocked down --
    /// the `status_you` preset.
    StatusYou,
    /// A line the lookout found new, the `lookout` preset: where the story
    /// marks it, and always where its stat is absurd.
    Lookout,
    /// A line's time, where a widget shows it.
    Timestamp,
    // Channels: a line said on one, whole.
    /// The Merchant channel.
    ChannelMerchant,
    /// The General channel.
    ChannelGeneral,
    /// The Help channel.
    ChannelHelp,
    /// The Realm channel.
    ChannelRealm,
    /// The OOC channel.
    ChannelOoc,
    /// The Society channel.
    ChannelSociety,
    /// The House channel.
    ChannelHouse,
    // Vitals: each bar's fill.
    /// Health.
    Health,
    /// Mana.
    Mana,
    /// Stamina.
    Stamina,
    /// Spirit.
    Spirit,
    /// The betrayer's Blood Points.
    Blood,
    /// Stance.
    Stance,
    /// Encumbrance.
    Encumbrance,
    /// The mind, and field experience.
    Mind,
    /// The next level.
    Level,
    // Injuries: the doll's dots and its body.
    /// A part unhurt.
    Unhurt,
    /// A rank 1 wound.
    Wound1,
    /// A rank 2 wound.
    Wound2,
    /// A rank 3 wound.
    Wound3,
    /// A rank 1 scar.
    Scar1,
    /// A rank 2 scar.
    Scar2,
    /// A rank 3 scar.
    Scar3,
    /// The body drawn under the dots when no picture is chosen.
    Body,
    // Status: an indicator lit, and each list of effects.
    /// Stunned, webbed, bound, calmed.
    Stunned,
    /// Bleeding, dead, throat cut.
    Bleeding,
    /// Poisoned, diseased, thorned.
    Poisoned,
    /// Hidden, invisible.
    Hidden,
    /// Silenced, asleep.
    Silenced,
    /// Standing, kneeling, sitting, prone, grouped.
    Posture,
    /// The Active Spells list's bars.
    ActiveSpells,
    /// The Buffs list's bars.
    Buffs,
    /// The Debuffs list's bars.
    Debuffs,
    /// The Cooldowns list's bars.
    Cooldowns,
    /// The pulse's seconds.
    Pulse,
    // The map.
    /// The minimap's ground.
    MapBackground,
    /// A room's fill.
    MapRoom,
    /// A room's edge.
    MapRoomEdge,
    /// A line with a direction.
    MapLine,
    /// A line without one, dashed.
    MapConnector,
    /// A way in, and its place's name.
    MapDoor,
    /// You.
    MapYou,
    /// Muted text on the map, for what is waiting.
    MapMuted,
    /// A route.
    MapRoute,
    /// A bank's mark.
    MarkBank,
    /// A furrier's mark.
    MarkFurrier,
    /// A gemshop's mark.
    MarkGemshop,
    /// A pawnshop's mark.
    MarkPawnshop,
    /// The Adventurer's Guild's mark.
    MarkGuild,
    /// A locksmith's mark.
    MarkLocksmith,
    /// A healer's mark.
    MarkHealer,
    /// An herbalist's mark.
    MarkHerbalist,
    /// An alchemist's mark.
    MarkAlchemist,
    // Chrome.
    /// A veil over what is dimmed while arranging, drawn part clear.
    Veil,
    /// The arranging grid's faint lines, drawn part clear.
    Grid,
    /// The calibrator's mark on the doll's picture.
    Mark,
}

impl Token {
    /// Every token, in the order they are listed.
    pub const ALL: [Token; 95] = [
        Token::Canvas,
        Token::Surface,
        Token::Raised,
        Token::Inset,
        Token::Line,
        Token::LineStrong,
        Token::Text,
        Token::Muted,
        Token::Selection,
        Token::Tab,
        Token::TabShown,
        Token::Accent,
        Token::Link,
        Token::Hydra,
        Token::Warning,
        Token::Wrong,
        Token::RoomName,
        Token::RoomPlate,
        Token::Creature,
        Token::Player,
        Token::Object,
        Token::Container,
        Token::Shut,
        Token::Speech,
        Token::Whisper,
        Token::Thought,
        Token::RoomDesc,
        Token::Watching,
        Token::Command,
        Token::SelectedLink,
        Token::CreatureDeath,
        Token::FatalCrit,
        Token::CreaturePrep,
        Token::CreatureTrigger,
        Token::CreatureRecover,
        Token::Flare,
        Token::StatusYou,
        Token::Lookout,
        Token::Timestamp,
        Token::ChannelMerchant,
        Token::ChannelGeneral,
        Token::ChannelHelp,
        Token::ChannelRealm,
        Token::ChannelOoc,
        Token::ChannelSociety,
        Token::ChannelHouse,
        Token::Health,
        Token::Mana,
        Token::Stamina,
        Token::Spirit,
        Token::Blood,
        Token::Stance,
        Token::Encumbrance,
        Token::Mind,
        Token::Level,
        Token::Unhurt,
        Token::Wound1,
        Token::Wound2,
        Token::Wound3,
        Token::Scar1,
        Token::Scar2,
        Token::Scar3,
        Token::Body,
        Token::Stunned,
        Token::Bleeding,
        Token::Poisoned,
        Token::Hidden,
        Token::Silenced,
        Token::Posture,
        Token::ActiveSpells,
        Token::Buffs,
        Token::Debuffs,
        Token::Cooldowns,
        Token::Pulse,
        Token::MapBackground,
        Token::MapRoom,
        Token::MapRoomEdge,
        Token::MapLine,
        Token::MapConnector,
        Token::MapDoor,
        Token::MapYou,
        Token::MapMuted,
        Token::MapRoute,
        Token::MarkBank,
        Token::MarkFurrier,
        Token::MarkGemshop,
        Token::MarkPawnshop,
        Token::MarkGuild,
        Token::MarkLocksmith,
        Token::MarkHealer,
        Token::MarkHerbalist,
        Token::MarkAlchemist,
        Token::Veil,
        Token::Grid,
        Token::Mark,
    ];

    /// Whether a theme may leave it plain, a pin's `none`: a kind of line
    /// drawn, so, as the story's own text, as if it had no colour.
    #[must_use]
    pub const fn may_be_plain(self) -> bool {
        matches!(
            self,
            Token::CreatureDeath
                | Token::FatalCrit
                | Token::CreaturePrep
                | Token::CreatureTrigger
                | Token::CreatureRecover
                | Token::Flare
                | Token::StatusYou
                | Token::Lookout
                | Token::ChannelMerchant
                | Token::ChannelGeneral
                | Token::ChannelHelp
                | Token::ChannelRealm
                | Token::ChannelOoc
                | Token::ChannelSociety
                | Token::ChannelHouse
        )
    }

    /// Whether it is drawn as the story's own text until a theme pins it:
    /// a kind of line coloured only by those who ask.
    #[must_use]
    pub const fn plain_unless_pinned(self) -> bool {
        matches!(self, Token::FatalCrit)
    }

    /// Its name, as a theme file will write it: `health`, `map_room`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Token::Canvas => "canvas",
            Token::Surface => "surface",
            Token::Raised => "raised",
            Token::Inset => "inset",
            Token::Line => "line",
            Token::LineStrong => "line_strong",
            Token::Text => "text",
            Token::Muted => "muted",
            Token::Selection => "selection",
            Token::Tab => "tab",
            Token::TabShown => "tab_shown",
            Token::Accent => "accent",
            Token::Link => "link",
            Token::Hydra => "hydra",
            Token::Warning => "warning",
            Token::Wrong => "wrong",
            Token::RoomName => "room_name",
            Token::RoomPlate => "room_plate",
            Token::Creature => "creature",
            Token::Player => "player",
            Token::Object => "object",
            Token::Container => "container",
            Token::Shut => "shut",
            Token::Speech => "speech",
            Token::Whisper => "whisper",
            Token::Thought => "thought",
            Token::RoomDesc => "room_desc",
            Token::Watching => "watching",
            Token::Command => "command",
            Token::SelectedLink => "selected_link",
            Token::CreatureDeath => "creature_death",
            Token::FatalCrit => "fatal_crit",
            Token::CreaturePrep => "creature_prep",
            Token::CreatureTrigger => "creature_trigger",
            Token::CreatureRecover => "creature_recover",
            Token::Flare => "flare",
            Token::StatusYou => "status_you",
            Token::Lookout => "lookout",
            Token::Timestamp => "timestamp",
            Token::ChannelMerchant => "channel_merchant",
            Token::ChannelGeneral => "channel_general",
            Token::ChannelHelp => "channel_help",
            Token::ChannelRealm => "channel_realm",
            Token::ChannelOoc => "channel_ooc",
            Token::ChannelSociety => "channel_society",
            Token::ChannelHouse => "channel_house",
            Token::Health => "health",
            Token::Mana => "mana",
            Token::Stamina => "stamina",
            Token::Spirit => "spirit",
            Token::Blood => "blood",
            Token::Stance => "stance",
            Token::Encumbrance => "encumbrance",
            Token::Mind => "mind",
            Token::Level => "level",
            Token::Unhurt => "unhurt",
            Token::Wound1 => "wound1",
            Token::Wound2 => "wound2",
            Token::Wound3 => "wound3",
            Token::Scar1 => "scar1",
            Token::Scar2 => "scar2",
            Token::Scar3 => "scar3",
            Token::Body => "body",
            Token::Stunned => "stunned",
            Token::Bleeding => "bleeding",
            Token::Poisoned => "poisoned",
            Token::Hidden => "hidden",
            Token::Silenced => "silenced",
            Token::Posture => "posture",
            Token::ActiveSpells => "active_spells",
            Token::Buffs => "buffs",
            Token::Debuffs => "debuffs",
            Token::Cooldowns => "cooldowns",
            Token::Pulse => "pulse",
            Token::MapBackground => "map_background",
            Token::MapRoom => "map_room",
            Token::MapRoomEdge => "map_room_edge",
            Token::MapLine => "map_line",
            Token::MapConnector => "map_connector",
            Token::MapDoor => "map_door",
            Token::MapYou => "map_you",
            Token::MapMuted => "map_muted",
            Token::MapRoute => "map_route",
            Token::MarkBank => "mark_bank",
            Token::MarkFurrier => "mark_furrier",
            Token::MarkGemshop => "mark_gemshop",
            Token::MarkPawnshop => "mark_pawnshop",
            Token::MarkGuild => "mark_guild",
            Token::MarkLocksmith => "mark_locksmith",
            Token::MarkHealer => "mark_healer",
            Token::MarkHerbalist => "mark_herbalist",
            Token::MarkAlchemist => "mark_alchemist",
            Token::Veil => "veil",
            Token::Grid => "grid",
            Token::Mark => "mark",
        }
    }

    /// The token named `name`, if any.
    #[must_use]
    pub fn named(name: &str) -> Option<Token> {
        Token::ALL.into_iter().find(|token| token.name() == name)
    }

    /// How the harmony gives it a colour: a slot in the
    /// scheme where the hue is free, its own hue where the hue carries its
    /// meaning, and the rest as the role says.
    #[must_use]
    pub const fn role(self) -> Role {
        const fn free(slot: usize, dl: f64, dc: f64) -> Role {
            Role::Free { slot, dl, dc }
        }
        const fn anchored(dl: f64, dc: f64) -> Role {
            Role::Anchored { dl, dc }
        }
        match self {
            // Surfaces step up from the background; the text on them is the
            // seed's hue nearly greyed, lifted to read.
            Token::Canvas => Role::Surface { dl: 0.0 },
            // A tab's ground is a control's, the shown one the selection's.
            Token::Surface | Token::Tab => Role::Surface { dl: 0.05 },
            Token::Raised => Role::Surface { dl: 0.09 },
            Token::Inset => Role::Surface { dl: -0.02 },
            Token::Line => Role::Surface { dl: 0.14 },
            Token::LineStrong => free(0, -0.3, -0.05),
            Token::Text => Role::Onto {
                dl: 0.75,
                dc: -0.28,
            },
            // A line's time steps back as weak text does.
            Token::Muted | Token::Timestamp => Role::Onto {
                dl: 0.55,
                dc: -0.28,
            },
            Token::Selection | Token::TabShown => free(0, -0.2, 0.0),
            // Accents and Hydra's own text: the seed's own hue, and the next.
            Token::Accent => free(0, 0.0, 0.0),
            Token::Link => free(0, -0.06, 0.02),
            Token::Hydra => free(1, 0.06, -0.02),
            // The game's text.
            Token::RoomName => free(4, -0.04, -0.06),
            Token::RoomPlate => Role::Plate,
            Token::Creature => free(3, 0.02, 0.02),
            Token::Player => free(2, -0.04, 0.0),
            Token::Object => free(4, 0.08, -0.2),
            Token::Speech => free(1, 0.04, 0.0),
            Token::Whisper => free(1, -0.08, -0.03),
            Token::Thought => free(2, 0.06, 0.0),
            Token::RoomDesc => Role::Onto { dl: 0.7, dc: -0.28 },
            Token::Watching => free(2, -0.06, -0.02),
            Token::Command => free(0, -0.1, 0.02),
            Token::SelectedLink => free(0, 0.08, 0.04),
            // The channels: hues of their own, kept apart from each other.
            Token::ChannelMerchant => free(1, 0.02, 0.02),
            Token::ChannelGeneral => free(0, 0.04, -0.02),
            Token::ChannelHelp => free(3, 0.04, 0.0),
            Token::ChannelRealm => free(4, 0.0, 0.02),
            Token::ChannelOoc => free(2, 0.02, -0.04),
            Token::ChannelSociety => free(5, -0.02, 0.0),
            Token::ChannelHouse => free(1, -0.08, 0.0),
            // A creature's own lines: hues that carry their meaning in every
            // theme -- a death muted, a spell coming amber, a special about
            // to land red, a recovery teal.
            Token::CreatureDeath => anchored(-0.1, -0.08),
            Token::CreatureTrigger => anchored(0.04, 0.02),
            // A warning is amber and a wrong is red always; the vitals keep
            // their hues, blood darker than health; the pulse and a wrong a
            // little lighter; the map's door and route, and the marks, a
            // legend, keep their colours; a creature's spell coming and its
            // recovery keep theirs.
            Token::CreaturePrep
            | Token::CreatureRecover
            | Token::FatalCrit
            | Token::Flare
            | Token::StatusYou
            | Token::Warning
            | Token::Stunned
            | Token::Health
            | Token::Mana
            | Token::Stamina
            | Token::Spirit
            | Token::Stance
            | Token::Encumbrance
            | Token::Mind
            | Token::Level
            | Token::Poisoned
            | Token::ActiveSpells
            | Token::MapDoor
            | Token::MapRoute
            | Token::MarkBank
            | Token::MarkFurrier
            | Token::MarkGemshop
            | Token::MarkPawnshop
            | Token::MarkGuild
            | Token::MarkLocksmith
            | Token::MarkHealer
            | Token::MarkHerbalist
            | Token::MarkAlchemist
            | Token::Container
            | Token::Shut => anchored(0.0, 0.0),
            Token::Wrong | Token::Pulse | Token::Lookout => anchored(0.06, 0.0),
            Token::Blood => anchored(-0.15, 0.0),
            // Injuries: a wound's ramp is in its hues (brown, orange, red),
            // a scar's in lightness alone, greys.
            Token::Unhurt => anchored(-0.3, -0.3),
            Token::Wound1 => anchored(-0.08, 0.0),
            Token::Wound2 => anchored(0.0, 0.04),
            Token::Wound3 => anchored(0.0, 0.08),
            Token::Scar1 => anchored(0.12, -0.3),
            Token::Scar2 => anchored(0.0, -0.3),
            Token::Scar3 => anchored(-0.12, -0.3),
            Token::Body => Role::Surface { dl: 0.18 },
            // Status: each echoes the signal or the vital it means.
            Token::Bleeding | Token::Debuffs => anchored(-0.06, 0.0),
            Token::Hidden | Token::Cooldowns => anchored(0.0, -0.08),
            Token::Silenced => anchored(0.0, -0.02),
            Token::Posture => anchored(0.0, -0.04),
            Token::Buffs => anchored(0.04, 0.0),
            // The map: from the background and the seed; the route and a
            // door keep their colours.
            Token::MapBackground => Role::Surface { dl: 0.02 },
            Token::MapRoom => free(0, -0.1, 0.0),
            Token::MapRoomEdge => free(0, 0.15, -0.05),
            Token::MapLine => free(0, 0.0, -0.1),
            Token::MapConnector => free(0, -0.25, -0.1),
            Token::MapYou => Role::Onto { dl: 0.75, dc: -0.3 },
            Token::MapMuted => Role::Onto { dl: 0.5, dc: -0.3 },
            // Chrome is not a colour.
            Token::Veil | Token::Grid | Token::Mark => Role::Fixed,
        }
    }

    /// The group it keeps its distance within.
    #[must_use]
    pub const fn group(self) -> Group {
        match self {
            Token::Canvas
            | Token::Surface
            | Token::Raised
            | Token::Inset
            | Token::Line
            | Token::LineStrong
            | Token::Text
            | Token::Muted
            | Token::Selection
            | Token::Tab
            | Token::TabShown => Group::Surfaces,
            Token::Accent
            | Token::Link
            | Token::Hydra
            | Token::Warning
            | Token::Wrong
            | Token::RoomName
            | Token::RoomPlate
            | Token::Creature
            | Token::Player
            | Token::Object
            | Token::Container
            | Token::Shut
            | Token::Speech
            | Token::Whisper
            | Token::Thought
            | Token::RoomDesc
            | Token::Watching
            | Token::Command
            | Token::SelectedLink
            | Token::CreatureDeath
            | Token::FatalCrit
            | Token::CreaturePrep
            | Token::CreatureTrigger
            | Token::CreatureRecover
            | Token::Flare
            | Token::StatusYou
            | Token::Lookout
            | Token::Timestamp => Group::Text,
            Token::ChannelMerchant
            | Token::ChannelGeneral
            | Token::ChannelHelp
            | Token::ChannelRealm
            | Token::ChannelOoc
            | Token::ChannelSociety
            | Token::ChannelHouse => Group::Channels,
            Token::Health
            | Token::Mana
            | Token::Stamina
            | Token::Spirit
            | Token::Blood
            | Token::Stance
            | Token::Encumbrance
            | Token::Mind
            | Token::Level => Group::Vitals,
            Token::Unhurt
            | Token::Wound1
            | Token::Wound2
            | Token::Wound3
            | Token::Scar1
            | Token::Scar2
            | Token::Scar3
            | Token::Body => Group::Injuries,
            Token::Stunned
            | Token::Bleeding
            | Token::Poisoned
            | Token::Hidden
            | Token::Silenced
            | Token::Posture
            | Token::ActiveSpells
            | Token::Buffs
            | Token::Debuffs
            | Token::Cooldowns
            | Token::Pulse => Group::Status,
            Token::MapBackground
            | Token::MapRoom
            | Token::MapRoomEdge
            | Token::MapLine
            | Token::MapConnector
            | Token::MapDoor
            | Token::MapYou
            | Token::MapMuted
            | Token::MapRoute => Group::Map,
            Token::MarkBank
            | Token::MarkFurrier
            | Token::MarkGemshop
            | Token::MarkPawnshop
            | Token::MarkGuild
            | Token::MarkLocksmith
            | Token::MarkHealer
            | Token::MarkHerbalist
            | Token::MarkAlchemist => Group::Marks,
            Token::Veil | Token::Grid | Token::Mark => Group::Chrome,
        }
    }

    /// Its plain colour, worn when no theme is: most of them Despana's.
    #[must_use]
    pub const fn bare(self) -> Rgb {
        match self {
            // egui's dark visuals, which the window wore (`Visuals::dark`).
            Token::Canvas => [0x1b, 0x1b, 0x1b],
            Token::Surface | Token::Line | Token::Tab => [0x3c, 0x3c, 0x3c],
            Token::Raised => [0x46, 0x46, 0x46],
            Token::Inset => [0x0a, 0x0a, 0x0a],
            Token::LineStrong => [0x96, 0x96, 0x96],
            // Drawn as plain text before they had their own.
            // A fatal crit too, until a theme pins it.
            Token::Text | Token::RoomDesc | Token::Watching | Token::FatalCrit => {
                [0xb4, 0xb4, 0xb4]
            }
            Token::Muted | Token::Timestamp => [0x8c, 0x8c, 0x8c],
            Token::Selection | Token::TabShown => [0x00, 0x5c, 0x80],
            Token::Accent | Token::Warning | Token::RoomName => [0xd7, 0xad, 0x63],
            // A command's link was drawn as any link's.
            Token::Link | Token::Command => [0x47, 0x7a, 0xb3],
            Token::SelectedLink => [0x7a, 0xa8, 0xe0],
            Token::CreatureDeath => [0x9a, 0x86, 0xb8],
            Token::CreaturePrep => [0xe8, 0xa2, 0x4e],
            Token::CreatureTrigger => [0xf0, 0x6e, 0x50],
            Token::CreatureRecover => [0x6c, 0xc4, 0xb4],
            Token::Flare => [0xf2, 0xd2, 0x5a],
            Token::StatusYou => [0xe0, 0x6c, 0xd0],
            Token::Lookout => [0x5c, 0xe0, 0xe8],
            Token::ChannelMerchant => [0xe0, 0xb0, 0x5c],
            Token::ChannelGeneral => [0x8c, 0xc8, 0xe8],
            Token::ChannelHelp => [0x7c, 0xd0, 0x8c],
            Token::ChannelRealm => [0xc8, 0x96, 0xe8],
            Token::ChannelOoc => [0xe8, 0x96, 0x8c],
            Token::ChannelSociety => [0x6c, 0xc4, 0xc0],
            Token::ChannelHouse => [0xd8, 0xa8, 0xc8],
            Token::Hydra => [0x8f, 0xc9, 0xa8],
            Token::Wrong => [0xf0, 0x96, 0x8c],
            Token::Creature => [0xbd, 0x8c, 0xff],
            Token::Player => [0x8c, 0xa8, 0xff],
            Token::Object => [0xb7, 0xbd, 0xc3],
            Token::Container => [0x6c, 0xa6, 0xe0],
            Token::Shut => [0xe0, 0x8c, 0x3c],
            Token::Speech => [0xf0, 0xee, 0xe8],
            Token::Whisper | Token::Thought => [0xa9, 0xbb, 0xf5],
            Token::Health | Token::Bleeding | Token::Debuffs => [0xcd, 0x4d, 0x4d],
            Token::Mana | Token::ActiveSpells | Token::Pulse => [0x47, 0x84, 0xd9],
            Token::Stamina | Token::Buffs => [0x55, 0xb8, 0x6c],
            Token::Spirit => [0xcb, 0xa9, 0x42],
            Token::Blood => [0x8b, 0x1a, 0x1a],
            Token::Stance | Token::Posture => [0x4f, 0xa3, 0xa5],
            Token::Encumbrance => [0xb0, 0x7a, 0x3c],
            Token::Mind | Token::Silenced => [0x8e, 0x6b, 0xc9],
            Token::Level => [0xc9, 0xa2, 0x3c],
            Token::Unhurt => [0x33, 0x33, 0x33],
            Token::Wound1 => [0xaa, 0x55, 0x00],
            Token::Wound2 => [0xff, 0x88, 0x00],
            Token::Wound3 => [0xff, 0x00, 0x00],
            Token::Scar1 => [0x99, 0x99, 0x99],
            Token::Scar2 => [0x77, 0x77, 0x77],
            Token::Scar3 => [0x55, 0x55, 0x55],
            Token::Body => [0x4a, 0x4a, 0x50],
            Token::Stunned => [0xd8, 0xb4, 0x3a],
            Token::Poisoned => [0x6d, 0xa8, 0x3c],
            Token::Hidden | Token::Cooldowns => [0x7a, 0x86, 0xa8],
            Token::MapBackground | Token::RoomPlate => [0x11, 0x16, 0x1b],
            Token::MapRoom => [0x49, 0x7f, 0xa3],
            Token::MapRoomEdge => [0xa2, 0xc8, 0xdf],
            Token::MapLine => [0x6e, 0x99, 0xb5],
            Token::MapConnector => [0x38, 0x51, 0x64],
            Token::MapDoor => [0xff, 0xc7, 0x78],
            Token::MapYou => [0xdd, 0xdc, 0xd7],
            Token::MapMuted => [0x8e, 0x9f, 0xad],
            Token::MapRoute => [0x57, 0xf3, 0xcb],
            Token::MarkBank => [0xe5, 0xbe, 0x52],
            Token::MarkFurrier => [0xcf, 0xaa, 0x80],
            Token::MarkGemshop => [0x64, 0xda, 0xfa],
            Token::MarkPawnshop => [0xf3, 0xa2, 0x5c],
            Token::MarkGuild => [0x82, 0x9f, 0xff],
            Token::MarkLocksmith => [0xc4, 0xa0, 0xef],
            Token::MarkHealer => [0xf3, 0x8d, 0x99],
            Token::MarkHerbalist => [0x91, 0xd5, 0x78],
            Token::MarkAlchemist => [0x60, 0xd3, 0xbd],
            Token::Veil => [0x00, 0x00, 0x00],
            Token::Grid => [0xff, 0xff, 0xff],
            Token::Mark => [0xff, 0xff, 0x00],
        }
    }
}

/// How one character of the game's prompt is drawn: `R` for roundtime,
/// `!` bleeding, `S` stunned, `H` hiding. Either left out is the prompt's
/// own: faint, on the story's ground.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PromptLook {
    /// Its colour.
    pub fg: Option<Rgb>,
    /// Its ground.
    pub bg: Option<Rgb>,
}

/// The prompt characters every theme colours unless it says otherwise, each
/// in the colour of what it means: roundtime and bleeding as an error,
/// stunned as a warning, hiding as a link. `>` and the rest are faint.
#[must_use]
pub fn prompt_defaults(palette: &Palette) -> std::collections::BTreeMap<char, PromptLook> {
    [
        ('R', Token::Wrong),
        ('!', Token::Wrong),
        ('S', Token::Warning),
        ('H', Token::Link),
    ]
    .into_iter()
    .map(|(character, token)| {
        (
            character,
            PromptLook {
                fg: Some(palette.get(token)),
                bg: None,
            },
        )
    })
    .collect()
}

/// A colour for every token, and for each kind of line named one by one
/// that the theme colours on its own (`flare:acid`), and each prompt
/// character's look.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Palette {
    colors: [Rgb; Token::ALL.len()],
    /// A named line's colour by its preset, over its kind's.
    names: std::sync::Arc<std::collections::BTreeMap<String, Rgb>>,
    /// Each prompt character's look; one not here is faint.
    prompt: std::sync::Arc<std::collections::BTreeMap<char, PromptLook>>,
}

impl Palette {
    /// Hydra's plain colours, worn when no theme is: not a theme (see the
    /// module's doc).
    #[must_use]
    pub fn bare() -> Self {
        let mut colors = [[0; 3]; Token::ALL.len()];
        for (slot, token) in colors.iter_mut().zip(Token::ALL) {
            *slot = token.bare();
        }
        let mut palette = Self {
            colors,
            names: std::sync::Arc::default(),
            prompt: std::sync::Arc::default(),
        };
        palette.set_prompt(prompt_defaults(&palette));
        palette
    }

    /// How the prompt character `character` is drawn; `None`, faint.
    #[must_use]
    pub fn prompt(&self, character: char) -> Option<PromptLook> {
        self.prompt.get(&character).copied()
    }

    /// Every prompt character's look, by character.
    #[must_use]
    pub fn prompts(&self) -> &std::collections::BTreeMap<char, PromptLook> {
        &self.prompt
    }

    /// Draw the prompt characters as `looks` say.
    pub fn set_prompt(&mut self, looks: std::collections::BTreeMap<char, PromptLook>) {
        self.prompt = std::sync::Arc::new(looks);
    }

    /// `token`'s colour.
    #[must_use]
    pub fn get(&self, token: Token) -> Rgb {
        self.colors[Self::slot(token)]
    }

    /// Set `token`'s colour.
    pub fn set(&mut self, token: Token, color: Rgb) {
        self.colors[Self::slot(token)] = color;
    }

    /// The colour of a line named `preset` (`flare:acid`), where the theme
    /// gives that name one of its own; `None`, its kind's.
    #[must_use]
    pub fn named(&self, preset: &str) -> Option<Rgb> {
        self.names.get(preset).copied()
    }

    /// Every named line's colour, by its preset.
    #[must_use]
    pub fn names(&self) -> &std::collections::BTreeMap<String, Rgb> {
        &self.names
    }

    /// Give the lines named as `names`' keys their colours.
    pub fn set_names(&mut self, names: std::collections::BTreeMap<String, Rgb>) {
        self.names = std::sync::Arc::new(names);
    }

    /// Every token's colour by its name, as `#rrggbb`: what crosses the
    /// wire to a page.
    #[must_use]
    pub fn by_name(&self) -> std::collections::BTreeMap<String, String> {
        Token::ALL
            .into_iter()
            .map(|token| (token.name().to_owned(), hex(self.get(token))))
            .collect()
    }

    /// `token`'s index: its place in [`Token::ALL`].
    fn slot(token: Token) -> usize {
        Token::ALL
            .iter()
            .position(|t| *t == token)
            .unwrap_or_default()
    }
}

impl Default for Palette {
    fn default() -> Self {
        Self::bare()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn every_token_is_listed_once_with_its_own_name() {
        let names: BTreeSet<&str> = Token::ALL.iter().map(|t| t.name()).collect();
        assert_eq!(names.len(), Token::ALL.len(), "two tokens share a name");
        for token in Token::ALL {
            assert_eq!(Token::named(token.name()), Some(token));
        }
        assert_eq!(Token::named("no such"), None);
    }

    #[test]
    fn the_bare_palette_answers_each_token_with_its_literal() {
        let palette = Palette::bare();
        for token in Token::ALL {
            assert_eq!(palette.get(token), token.bare(), "{}", token.name());
        }
        assert_eq!(palette.get(Token::Health), [0xcd, 0x4d, 0x4d]);
    }

    #[test]
    fn hex_parses_its_three_forms_and_writes_one() {
        assert_eq!(parse_hex("#4a7ab3"), Some([0x4a, 0x7a, 0xb3]));
        assert_eq!(parse_hex("#abc"), Some([0xaa, 0xbb, 0xcc]));
        assert_eq!(parse_hex("#ad0d0dff"), Some([0xad, 0x0d, 0x0d]));
        assert_eq!(parse_hex("#12345"), None);
        assert_eq!(parse_hex("not a colour"), None);
        assert_eq!(hex([0x4a, 0x7a, 0xb3]), "#4a7ab3");
    }

    /// Eight bytes with a two-byte character in them would cut a character
    /// in half, and a theme file holding one would crash Hydra at every
    /// start. Anything not a hex digit is refused.
    #[test]
    fn a_colour_with_other_characters_is_refused_not_a_crash() {
        assert_eq!(parse_hex("#12345é1"), None);
        assert_eq!(parse_hex("#ééé"), None);
        assert_eq!(parse_hex("#ad0d0dzz"), None);
    }

    #[test]
    fn a_colour_set_is_the_one_read_back_and_no_other() {
        let mut palette = Palette::bare();
        palette.set(Token::Mana, [1, 2, 3]);
        assert_eq!(palette.get(Token::Mana), [1, 2, 3]);
        assert_eq!(palette.get(Token::Health), Token::Health.bare());
    }
}
