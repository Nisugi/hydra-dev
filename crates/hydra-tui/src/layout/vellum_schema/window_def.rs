//! `WindowDef` - the tagged enum tying widget types to their config data.
//!
//! Each variant pairs `WindowBase` geometry with a widget-specific data
//! struct from `widgets.rs`; serialized into layout.toml with
//! `widget_type` as the serde tag.

use super::{
    ActiveEffectsWidgetData, BestiaryViewWidgetData, BetrayerWidgetData, CommandInputWidgetData,
    CompassWidgetData, ContainerWidgetData, ContainersWidgetData, CountdownWidgetData,
    CreatureFieldWidgetData, CustomWidgetData, DashboardWidgetData, Deserialize,
    DialogPanelWidgetData, EncumbranceWidgetData, ExperienceWidgetData, GS4ExperienceWidgetData,
    HandWidgetData, HotkeybarWidgetData, HydraWidgetData, IndicatorWidgetData,
    InjuryDollWidgetData, InventoryWidgetData, ItemsWidgetData, MapWidgetData,
    MiniVitalsWidgetData, MissingSpellsWidgetData, MultiAccountWidgetData, PerceptionWidgetData,
    PerformanceWidgetData, PlayersWidgetData, ProgressWidgetData, QuickbarWidgetData,
    RoomWidgetData, Serialize, SortDirection, SpacerWidgetData, SpellsWidgetData,
    TabbedTextWidgetData, TargetsWidgetData, TextWidgetData, TimeFormat, WebUiWidgetData,
    WindowBase,
};

/// The lines a blank text window keeps: what a text window read from a file
/// without a `buffer_size` keeps.
const DEFAULT_BUFFER_SIZE: usize = 10_000;

/// Window definition - enum with widget-specific variants
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "widget_type")]
pub enum WindowDef {
    /// Lines of one or more streams.
    #[serde(rename = "text")]
    Text {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: TextWidgetData,
    },

    /// Several streams, one shown at a time under tabs.
    #[serde(rename = "tabbedtext")]
    TabbedText {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: TabbedTextWidgetData,
    },

    /// The room: its name, description, what and who is there, and the ways out.
    #[serde(rename = "room")]
    Room {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: RoomWidgetData,
    },

    /// The inventory stream.
    #[serde(rename = "inventory")]
    Inventory {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: InventoryWidgetData,
    },

    /// The reserve stream.
    #[serde(rename = "reserve")]
    Reserve {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: InventoryWidgetData,
    },

    /// The command line.
    #[serde(rename = "command_input")]
    CommandInput {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: CommandInputWidgetData,
    },

    /// A bar: a vital, the stance, the mind.
    #[serde(rename = "progress")]
    Progress {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: ProgressWidgetData,
    },

    /// A countdown: the roundtime, the cast time, the stun.
    #[serde(rename = "countdown")]
    Countdown {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: CountdownWidgetData,
    },

    /// The ways out, as a compass.
    #[serde(rename = "compass")]
    Compass {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: CompassWidgetData,
    },

    /// The map around the room.
    #[serde(rename = "map")]
    Map {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: MapWidgetData,
    },

    /// The wounds and scars, on a figure.
    #[serde(rename = "injury_doll")]
    InjuryDoll {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: InjuryDollWidgetData,
    },

    /// One indicator, on or off.
    #[serde(rename = "indicator")]
    Indicator {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: IndicatorWidgetData,
    },

    /// Several indicators together.
    #[serde(rename = "dashboard")]
    Dashboard {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: DashboardWidgetData,
    },

    /// What is in a hand, or the spell prepared.
    #[serde(rename = "hand")]
    Hand {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: HandWidgetData,
    },

    /// One list of effects and their time left.
    #[serde(rename = "active_effects")]
    ActiveEffects {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: ActiveEffectsWidgetData,
    },
    /// How fast the screen is drawn.
    #[serde(rename = "performance")]
    Performance {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: PerformanceWidgetData,
    },

    /// The quest panel: the objectives the game lists.
    #[serde(rename = "quests")]
    Quests {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
    },

    /// The creatures in the room.
    #[serde(rename = "targets")]
    Targets {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: TargetsWidgetData,
    },

    /// A creature field, kept as the file has it: the room's hostiles as
    /// cards on a floor in perspective.
    #[serde(rename = "creaturefield")]
    CreatureField {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: CreatureFieldWidgetData,
    },

    /// Who else is in the room.
    #[serde(rename = "players")]
    Players {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: PlayersWidgetData,
    },

    /// What else is in the room.
    #[serde(rename = "items")]
    Items {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: ItemsWidgetData,
    },

    /// Container window for displaying contents of bags, backpacks, etc.
    #[serde(rename = "container")]
    Container {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: ContainerWidgetData,
    },

    /// Resident dialog panel (combat, befriend, ...) rendered from the
    /// accumulated dialog store by id.
    #[serde(rename = "dialogpanel")]
    DialogPanel {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: DialogPanelWidgetData,
    },

    /// Empty space.
    #[serde(rename = "spacer")]
    Spacer {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: SpacerWidgetData,
    },

    /// The game's quick bar.
    #[serde(rename = "quickbar")]
    Quickbar {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: QuickbarWidgetData,
    },

    /// Hotkey bar (buttons bound to game commands with condition-driven
    /// states; definitions live in hotbars.toml, referenced by name)
    #[serde(rename = "hotkeybar")]
    Hotkeybar {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: HotkeybarWidgetData,
    },

    /// The spells stream.
    #[serde(rename = "spells")]
    Spells {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: SpellsWidgetData,
    },

    /// The tracked effects that are missing.
    #[serde(rename = "missingspells")]
    MissingSpells {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: MissingSpellsWidgetData,
    },

    /// Everything carried, as a tree.
    #[serde(rename = "containers")]
    Containers {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: ContainersWidgetData,
    },

    /// The bestiary's entry for a creature.
    #[serde(rename = "bestiaryview")]
    BestiaryView {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: BestiaryViewWidgetData,
    },

    /// Every character, a card each.
    #[serde(rename = "multiaccount")]
    MultiAccount {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: MultiAccountWidgetData,
    },

    /// The perception stream, shortened.
    #[serde(rename = "perception")]
    Perception {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: PerceptionWidgetData,
    },

    /// `DragonRealms` experience window (shows skill training status)
    #[serde(rename = "experience")]
    Experience {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: ExperienceWidgetData,
    },

    /// GS4 Experience window (shows level, mind state, experience)
    #[serde(rename = "gs4_experience")]
    GS4Experience {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: GS4ExperienceWidgetData,
    },

    /// Encumbrance window (shows progress bar + optional label)
    #[serde(rename = "encum")]
    Encumbrance {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: EncumbranceWidgetData,
    },

    /// `MiniVitals` window (horizontal 4-bar layout) - GS4 only
    #[serde(rename = "minivitals")]
    MiniVitals {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: MiniVitalsWidgetData,
    },

    /// Betrayer window (blood pool progress bar + item list) - GS4 only
    #[serde(rename = "betrayer")]
    Betrayer {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: BetrayerWidgetData,
    },

    /// A web view of a page a Lich script registered, kept as the file has it.
    #[serde(rename = "webui")]
    WebUi {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: WebUiWidgetData,
    },
    /// Hydra's own: one of its widgets Vellum has none of.
    #[serde(rename = "hydra")]
    Hydra {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its widget's own settings.
        #[serde(flatten)]
        data: HydraWidgetData,
    },
    /// Hydra's own: several windows in one, each in a cell of it.
    #[serde(rename = "custom")]
    Custom {
        /// Its place and chrome.
        #[serde(flatten)]
        base: WindowBase,
        /// Its cells.
        #[serde(flatten)]
        data: CustomWidgetData,
    },
}

impl WindowDef {
    /// A new window of the widget type named, placed as `base` says, its
    /// widget's settings what a window read from a file without them has.
    /// None for a type there is none of.
    #[must_use]
    pub fn blank(widget_type_str: &str, base: WindowBase) -> Option<WindowDef> {
        let kind = widget_type_str.to_lowercase();
        let def = match kind.as_str() {
            "text" => WindowDef::Text {
                base,
                data: TextWidgetData {
                    streams: vec![],
                    buffer_size: DEFAULT_BUFFER_SIZE,
                    wordwrap: true,
                    show_timestamps: false,
                    timestamp_position: None,
                    compact: false,
                },
            },
            "tabbedtext" => WindowDef::TabbedText {
                base,
                data: TabbedTextWidgetData {
                    tabs: vec![],
                    buffer_size: DEFAULT_BUFFER_SIZE,
                    tab_bar_position: "top".to_string(),
                    tab_separator: false,
                    tab_active_color: None,
                    tab_inactive_color: None,
                    tab_unread_color: None,
                    tab_unread_prefix: None,
                },
            },
            "room" => WindowDef::Room {
                base,
                data: RoomWidgetData {
                    buffer_size: 0,
                    show_desc: true,
                    show_objs: true,
                    show_players: true,
                    show_exits: true,
                    show_name: false,
                },
            },
            "inventory" => WindowDef::Inventory {
                base,
                data: InventoryWidgetData {
                    streams: vec!["inv".to_string()],
                    buffer_size: 0,
                    wordwrap: true,
                    show_timestamps: false,
                },
            },
            "reserve" => WindowDef::Reserve {
                base,
                data: InventoryWidgetData {
                    streams: vec!["reserve".to_string()],
                    buffer_size: 0,
                    wordwrap: true,
                    show_timestamps: false,
                },
            },
            "command_input" | "commandinput" => WindowDef::CommandInput {
                base,
                data: CommandInputWidgetData::default(),
            },
            "progress" => WindowDef::Progress {
                base,
                data: ProgressWidgetData {
                    id: None,
                    label: None,
                    color: None,
                    numbers_only: false,
                    current_only: false,
                },
            },
            "countdown" => WindowDef::Countdown {
                base,
                data: CountdownWidgetData {
                    id: None,
                    label: None,
                    icon: None,
                    color: None,
                    countdown_background_color: None,
                    show_when_zero: None,
                    count_past_zero: None,
                },
            },
            "compass" => WindowDef::Compass {
                base,
                data: CompassWidgetData {
                    active_color: None,
                    inactive_color: None,
                },
            },
            _ => return Self::blank_figures(&kind, base),
        };
        Some(def)
    }

    /// A blank window of one of the figures: the map, the doll, an indicator,
    /// a dashboard, a hand, the effects or the performance.
    fn blank_figures(kind: &str, base: WindowBase) -> Option<WindowDef> {
        let def = match kind {
            "map" => WindowDef::Map {
                base,
                data: MapWidgetData::default(),
            },
            "injury_doll" | "injuries" => WindowDef::InjuryDoll {
                base,
                data: InjuryDollWidgetData {
                    injury_default_color: None,
                    injury1_color: None,
                    injury2_color: None,
                    injury3_color: None,
                    scar1_color: None,
                    scar2_color: None,
                    scar3_color: None,
                    doll_set: None,
                },
            },
            "indicator" => WindowDef::Indicator {
                base,
                data: IndicatorWidgetData {
                    icon: None,
                    indicator_id: None,
                    inactive_color: Some("#555555".to_string()),
                    active_color: Some("#00ff00".to_string()),
                    default_status: None,
                    default_color: None,
                },
            },
            "dashboard" => WindowDef::Dashboard {
                base,
                data: DashboardWidgetData {
                    layout: "horizontal".to_string(),
                    spacing: 1,
                    // A new dashboard shows only what is on; its settings
                    // can show the rest.
                    hide_inactive: true,
                    indicators: vec![],
                },
            },
            "hand" => WindowDef::Hand {
                base,
                data: HandWidgetData {
                    icon: None,
                    icon_color: None,
                    hand_text_color: None,
                    states: Vec::new(),
                    hand: None,
                },
            },
            "active_effects" => WindowDef::ActiveEffects {
                base,
                data: ActiveEffectsWidgetData {
                    category: "Buffs".to_string(),
                    time_format: TimeFormat::default(),
                },
            },
            "performance" => WindowDef::Performance {
                base,
                data: PerformanceWidgetData {
                    enabled: true,
                    show_fps: true,
                    show_render_times: true,
                    show_ui_times: true,
                    show_wrap_times: true,
                    show_net: true,
                    show_parse: true,
                    show_events: true,
                    show_cpu: true,
                    show_memory: true,
                    show_lines: true,
                    show_uptime: true,
                    show_spike_log: true,
                    show_per_window: true,
                    sparklines: true,
                },
            },
            _ => return Self::blank_lists(kind, base),
        };
        Some(def)
    }

    /// A blank window of one of the lists: the quests, the room's creatures,
    /// players and objects, a container, the quick bar or a hotkey bar.
    fn blank_lists(kind: &str, base: WindowBase) -> Option<WindowDef> {
        let def = match kind {
            "quests" => WindowDef::Quests { base },
            "targets" => WindowDef::Targets {
                base,
                data: TargetsWidgetData {
                    entity_id: "targetcount".to_string(),
                    show_body_part_count: false,
                    status_position: None,
                },
            },
            "creaturefield" => WindowDef::CreatureField {
                base,
                data: CreatureFieldWidgetData::default(),
            },
            "players" => WindowDef::Players {
                base,
                data: PlayersWidgetData {
                    entity_id: "playercount".to_string(),
                },
            },
            "items" => WindowDef::Items {
                base,
                data: ItemsWidgetData {
                    entity_id: "items".to_string(),
                },
            },
            "container" => WindowDef::Container {
                base,
                data: ContainerWidgetData {
                    container_title: String::new(),
                },
            },
            "spacer" => WindowDef::Spacer {
                base,
                data: SpacerWidgetData {},
            },
            "quickbar" => WindowDef::Quickbar {
                base,
                data: QuickbarWidgetData {},
            },
            "hotkeybar" => {
                // A new hotkey bar shows the bar named as its window is.
                let bar = base.name.clone();
                WindowDef::Hotkeybar {
                    base,
                    data: HotkeybarWidgetData {
                        bar,
                        orientation: "horizontal".to_string(),
                    },
                }
            }
            _ => return Self::blank_panels(kind, base),
        };
        Some(def)
    }

    /// A blank window of one of the panels: the spells, the missing effects,
    /// the inventory tree, the bestiary, the cards, perception, experience,
    /// encumbrance, the vitals, the Betrayer, the web view or a dialog.
    fn blank_panels(kind: &str, base: WindowBase) -> Option<WindowDef> {
        let def = match kind {
            "spells" => WindowDef::Spells {
                base,
                data: SpellsWidgetData {},
            },
            "missingspells" => WindowDef::MissingSpells {
                base,
                data: MissingSpellsWidgetData {},
            },
            "containers" => WindowDef::Containers {
                base,
                data: ContainersWidgetData {},
            },
            "bestiaryview" => WindowDef::BestiaryView {
                base,
                data: BestiaryViewWidgetData {},
            },
            "multiaccount" => WindowDef::MultiAccount {
                base,
                data: MultiAccountWidgetData::default(),
            },
            "perception" => WindowDef::Perception {
                base,
                data: PerceptionWidgetData {
                    stream: "percWindow".to_string(),
                    buffer_size: 100,
                    sort_direction: SortDirection::default(),
                    text_replacements: vec![],
                    use_short_spell_names: false,
                },
            },
            "experience" => WindowDef::Experience {
                base,
                data: ExperienceWidgetData::default(),
            },
            "gs4_experience" => WindowDef::GS4Experience {
                base,
                data: GS4ExperienceWidgetData::default(),
            },
            "encum" => WindowDef::Encumbrance {
                base,
                data: EncumbranceWidgetData::default(),
            },
            "minivitals" => WindowDef::MiniVitals {
                base,
                data: MiniVitalsWidgetData::default(),
            },
            "betrayer" => WindowDef::Betrayer {
                base,
                data: BetrayerWidgetData::default(),
            },
            "webui" | "lichui" => WindowDef::WebUi {
                base,
                data: WebUiWidgetData::default(),
            },
            "dialogpanel" | "dialog_panel" => WindowDef::DialogPanel {
                base,
                data: DialogPanelWidgetData::default(),
            },
            "custom" => WindowDef::Custom {
                base,
                data: CustomWidgetData::default(),
            },
            _ => return None,
        };
        Some(def)
    }

    /// Get the window name
    #[must_use]
    pub fn name(&self) -> &str {
        &self.base().name
    }

    /// Get the widget type as a string
    #[must_use]
    pub fn widget_type(&self) -> &str {
        match self {
            WindowDef::Text { .. } => "text",
            WindowDef::TabbedText { .. } => "tabbedtext",
            WindowDef::Room { .. } => "room",
            WindowDef::Inventory { .. } => "inventory",
            WindowDef::Reserve { .. } => "reserve",
            WindowDef::CommandInput { .. } => "command_input",
            WindowDef::Progress { .. } => "progress",
            WindowDef::Countdown { .. } => "countdown",
            WindowDef::Compass { .. } => "compass",
            WindowDef::Map { .. } => "map",
            WindowDef::Indicator { .. } => "indicator",
            WindowDef::Dashboard { .. } => "dashboard",
            WindowDef::InjuryDoll { .. } => "injury_doll",
            WindowDef::Hand { .. } => "hand",
            WindowDef::ActiveEffects { .. } => "active_effects",
            WindowDef::Performance { .. } => "performance",
            WindowDef::Quests { .. } => "quests",
            WindowDef::Targets { .. } => "targets",
            WindowDef::CreatureField { .. } => "creaturefield",
            WindowDef::Players { .. } => "players",
            WindowDef::Items { .. } => "items",
            WindowDef::Container { .. } => "container",
            WindowDef::DialogPanel { .. } => "dialogpanel",
            WindowDef::Spacer { .. } => "spacer",
            WindowDef::Quickbar { .. } => "quickbar",
            WindowDef::Hotkeybar { .. } => "hotkeybar",
            WindowDef::Spells { .. } => "spells",
            WindowDef::MissingSpells { .. } => "missingspells",
            WindowDef::Containers { .. } => "containers",
            WindowDef::BestiaryView { .. } => "bestiaryview",
            WindowDef::MultiAccount { .. } => "multiaccount",
            WindowDef::Perception { .. } => "perception",
            WindowDef::Experience { .. } => "experience",
            WindowDef::GS4Experience { .. } => "gs4_experience",
            WindowDef::Encumbrance { .. } => "encum",
            WindowDef::MiniVitals { .. } => "minivitals",
            WindowDef::Betrayer { .. } => "betrayer",
            WindowDef::WebUi { .. } => "webui",
            WindowDef::Hydra { .. } => "hydra",
            WindowDef::Custom { .. } => "custom",
        }
    }

    /// Get a reference to the base configuration
    #[must_use]
    pub fn base(&self) -> &WindowBase {
        match self {
            WindowDef::Text { base, .. }
            | WindowDef::TabbedText { base, .. }
            | WindowDef::Room { base, .. }
            | WindowDef::Inventory { base, .. }
            | WindowDef::Reserve { base, .. }
            | WindowDef::CommandInput { base, .. }
            | WindowDef::Progress { base, .. }
            | WindowDef::Countdown { base, .. }
            | WindowDef::Compass { base, .. }
            | WindowDef::Map { base, .. }
            | WindowDef::Indicator { base, .. }
            | WindowDef::Dashboard { base, .. }
            | WindowDef::InjuryDoll { base, .. }
            | WindowDef::Hand { base, .. }
            | WindowDef::ActiveEffects { base, .. }
            | WindowDef::Performance { base, .. }
            | WindowDef::Quests { base, .. }
            | WindowDef::Targets { base, .. }
            | WindowDef::CreatureField { base, .. }
            | WindowDef::Players { base, .. }
            | WindowDef::Items { base, .. }
            | WindowDef::Container { base, .. }
            | WindowDef::DialogPanel { base, .. }
            | WindowDef::Spacer { base, .. }
            | WindowDef::Quickbar { base, .. }
            | WindowDef::Hotkeybar { base, .. }
            | WindowDef::Spells { base, .. }
            | WindowDef::MissingSpells { base, .. }
            | WindowDef::Containers { base, .. }
            | WindowDef::BestiaryView { base, .. }
            | WindowDef::MultiAccount { base, .. }
            | WindowDef::Perception { base, .. }
            | WindowDef::Experience { base, .. }
            | WindowDef::GS4Experience { base, .. }
            | WindowDef::Encumbrance { base, .. }
            | WindowDef::MiniVitals { base, .. }
            | WindowDef::Betrayer { base, .. }
            | WindowDef::WebUi { base, .. }
            | WindowDef::Hydra { base, .. }
            | WindowDef::Custom { base, .. } => base,
        }
    }

    /// Get a mutable reference to the base configuration
    pub fn base_mut(&mut self) -> &mut WindowBase {
        match self {
            WindowDef::Text { base, .. }
            | WindowDef::TabbedText { base, .. }
            | WindowDef::Room { base, .. }
            | WindowDef::Inventory { base, .. }
            | WindowDef::Reserve { base, .. }
            | WindowDef::CommandInput { base, .. }
            | WindowDef::Progress { base, .. }
            | WindowDef::Countdown { base, .. }
            | WindowDef::Compass { base, .. }
            | WindowDef::Map { base, .. }
            | WindowDef::Indicator { base, .. }
            | WindowDef::Dashboard { base, .. }
            | WindowDef::InjuryDoll { base, .. }
            | WindowDef::Hand { base, .. }
            | WindowDef::ActiveEffects { base, .. }
            | WindowDef::Performance { base, .. }
            | WindowDef::Quests { base, .. }
            | WindowDef::Targets { base, .. }
            | WindowDef::CreatureField { base, .. }
            | WindowDef::Players { base, .. }
            | WindowDef::Items { base, .. }
            | WindowDef::Container { base, .. }
            | WindowDef::DialogPanel { base, .. }
            | WindowDef::Spacer { base, .. }
            | WindowDef::Quickbar { base, .. }
            | WindowDef::Hotkeybar { base, .. }
            | WindowDef::Spells { base, .. }
            | WindowDef::MissingSpells { base, .. }
            | WindowDef::Containers { base, .. }
            | WindowDef::BestiaryView { base, .. }
            | WindowDef::MultiAccount { base, .. }
            | WindowDef::Perception { base, .. }
            | WindowDef::Experience { base, .. }
            | WindowDef::GS4Experience { base, .. }
            | WindowDef::Encumbrance { base, .. }
            | WindowDef::MiniVitals { base, .. }
            | WindowDef::Betrayer { base, .. }
            | WindowDef::WebUi { base, .. }
            | WindowDef::Hydra { base, .. }
            | WindowDef::Custom { base, .. } => base,
        }
    }
}

#[cfg(test)]
mod blank_tests {
    use super::*;
    use crate::layout::vellum_schema::{BorderSides, WindowVisibility};

    fn sample_base() -> WindowBase {
        WindowBase {
            name: "test".to_string(),
            row: crate::layout::vellum_schema::geometry::Row::new(0),
            col: crate::layout::vellum_schema::geometry::Col::new(0),
            rows: crate::layout::vellum_schema::geometry::Height::new(3),
            cols: crate::layout::vellum_schema::geometry::Width::new(20),
            show_border: true,
            border_style: "single".to_string(),
            border_sides: BorderSides::default(),
            border_color: None,
            show_title: true,
            title: Some("test".to_string()),
            title_position: "top-left".to_string(),
            background_color: None,
            text_color: None,
            transparent_background: false,
            locked: false,
            min_rows: None,
            max_rows: None,
            min_cols: None,
            max_cols: None,
            visibility: WindowVisibility::Shown,
            binding: None,
            content_align: None,
            tts_speak: false,
            text_size: None,
            font_family: None,
            follows: None,
        }
    }

    #[test]
    fn blank_returns_none_for_unknown_type() {
        assert!(WindowDef::blank("definitely_not_a_widget", sample_base()).is_none());
    }

    /// A command line and a hand, their own text colours set, written and
    /// read back as JSON and as TOML: their colours are named apart from the
    /// window's `text_color`, which is written to the same table, so neither
    /// writes a key twice.
    #[test]
    fn command_input_and_hand_round_trip_without_duplicate_text_color() {
        #[derive(Serialize, Deserialize)]
        struct Windows {
            windows: Vec<WindowDef>,
        }
        fn named_base(name: &str) -> WindowBase {
            let mut b = sample_base();
            b.name = name.to_string();
            // Also set the base text_color to prove base + widget colors coexist.
            b.text_color = Some("#111111".to_string());
            b
        }

        let windows = vec![
            WindowDef::CommandInput {
                base: named_base("command_input"),
                data: CommandInputWidgetData {
                    input_text_color: Some("#222222".to_string()),
                    ..Default::default()
                },
            },
            WindowDef::Hand {
                base: named_base("left"),
                data: HandWidgetData {
                    icon: Some("L:".to_string()),
                    icon_color: None,
                    hand_text_color: Some("#333333".to_string()),
                    states: Vec::new(),
                    hand: None,
                },
            },
            // Countdown had the same latent collision: its `background_color`
            // clashed with `WindowBase.background_color`. Renamed to
            // `countdown_background_color`; include a set value to prove it.
            WindowDef::Countdown {
                base: named_base("roundtime"),
                data: CountdownWidgetData {
                    id: Some("roundtime".to_string()),
                    label: None,
                    icon: None,
                    color: None,
                    countdown_background_color: Some("#444444".to_string()),
                    show_when_zero: None,
                    count_past_zero: None,
                },
            },
        ];
        let layout = Windows {
            windows: windows.clone(),
        };

        // As JSON.
        let json = serde_json::to_string_pretty(&layout).expect("serialize layout to JSON");
        let from_json: Windows =
            serde_json::from_str(&json).expect("the layout's JSON must read back (no key twice)");
        assert_eq!(
            from_json.windows, windows,
            "JSON round-trip must preserve the windows"
        );

        // TOML path (TUI layout.toml).
        let toml_text = toml::to_string(&layout).expect("serialize layout to TOML");
        let from_toml: Windows =
            toml::from_str(&toml_text).expect("TUI layout TOML must round-trip");
        assert_eq!(
            from_toml.windows, windows,
            "TOML round-trip must preserve the windows"
        );
    }

    /// A file naming these colours `text_color` or `background_color`, as some
    /// layout files do, reads them into the widget's own colours.
    #[test]
    fn legacy_text_color_alias_still_reads() {
        let cmd: CommandInputWidgetData =
            toml::from_str("text_color = \"#abcdef\"").expect("legacy command_input color parses");
        assert_eq!(cmd.input_text_color.as_deref(), Some("#abcdef"));

        let hand: HandWidgetData =
            toml::from_str("text_color = \"#fedcba\"").expect("legacy hand color parses");
        assert_eq!(hand.hand_text_color.as_deref(), Some("#fedcba"));

        let countdown: CountdownWidgetData = toml::from_str("background_color = \"#010203\"")
            .expect("legacy countdown background color parses");
        assert_eq!(
            countdown.countdown_background_color.as_deref(),
            Some("#010203")
        );
    }
}
