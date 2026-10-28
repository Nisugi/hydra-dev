//! What the terminal's widgets lean on, besides the layout format: their
//! colours read from a `#rrggbb` or a colour's name (truecolor only), the
//! sides a border is on, where content sits in a borderless window, and the
//! state some of them are filled from.

use std::collections::HashMap;

use ratatui::style::Color;
use ratatui::widgets::Borders;

use crate::layout::vellum_schema::BorderSides;

/// A colour from a window's or widget's settings, `#rrggbb` or a colour's
/// name; none for none or a word that is neither.
#[must_use]
pub fn parse_color_to_ratatui(input: &str) -> Option<Color> {
    let hex = parse_color_flexible(input)?;
    let hex = hex.trim_start_matches('#');
    let byte = |at: usize| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok();
    Some(Color::Rgb(byte(0)?, byte(2)?, byte(4)?))
}

/// A colour from its red, green and blue.
#[must_use]
pub const fn rgb_to_ratatui_color(r: u8, g: u8, b: u8) -> Color {
    Color::Rgb(r, g, b)
}

/// A theme's colour, as it is drawn.
#[must_use]
pub const fn to_ratatui_color(color: Color) -> Color {
    color
}

/// The sides a border is on, as ratatui draws them.
#[must_use]
pub fn to_ratatui_borders(sides: &BorderSides) -> Borders {
    crate::chrome::borders(sides)
}

/// The colours a widget falls back to with none of its own: the window's
/// background, border and title.
#[derive(Clone, Copy, Debug)]
pub struct AppTheme {
    /// Behind everything.
    pub window_background: Color,
    /// A border.
    pub window_border: Color,
    /// The border of the window with the keyboard.
    pub window_border_focused: Color,
    /// A title.
    pub window_title: Color,
    /// A menu's or dialog's text.
    pub menu_item_normal: Color,
    /// Behind a menu or dialog.
    pub menu_background: Color,
    /// The item picked.
    pub menu_item_selected: Color,
    /// The item with the keyboard.
    pub menu_item_focused: Color,
    /// A menu's or dialog's border.
    pub menu_border: Color,
    /// Behind what is picked.
    pub background_selected: Color,
    /// Behind a second plane, as a bar's empty part.
    pub background_secondary: Color,
    /// The main text.
    pub text_primary: Color,
}

impl Default for AppTheme {
    fn default() -> Self {
        Self {
            window_background: Color::Reset,
            window_border: Color::White,
            window_border_focused: Color::Yellow,
            window_title: Color::White,
            menu_item_normal: Color::White,
            menu_background: Color::Black,
            menu_item_selected: Color::Black,
            menu_item_focused: Color::Yellow,
            menu_border: Color::White,
            background_selected: Color::DarkGray,
            background_secondary: Color::Black,
            text_primary: Color::White,
        }
    }
}

impl AppTheme {
    /// The theme as a character's colours give it.
    #[must_use]
    pub fn of(colors: &crate::theme::Colors) -> Self {
        use hydra_ui::theme::Token;
        Self {
            window_background: colors.color(Token::Canvas),
            window_border: colors.color(Token::Line),
            window_border_focused: colors.color(Token::Accent),
            window_title: colors.color(Token::Text),
            menu_item_normal: colors.color(Token::Text),
            menu_background: colors.color(Token::Raised),
            menu_item_selected: colors.color(Token::Canvas),
            menu_item_focused: colors.color(Token::Accent),
            menu_border: colors.color(Token::LineStrong),
            background_selected: colors.color(Token::Selection),
            background_secondary: colors.color(Token::Inset),
            text_primary: colors.color(Token::Text),
        }
    }
}

/// What a run of text is, as the game marked it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SpanType {
    /// Plain text.
    #[default]
    Normal,
    /// A link to a thing.
    Link,
    /// A creature, as the game names one.
    Monsterbold,
    /// A spell.
    Spell,
    /// A player speaking.
    Speech,
    /// A title before a linked player's name, itself no link.
    PlayerTitle,
    /// Hydra's own words: never highlighted.
    System,
}

/// A highlight a list's rows may be coloured by: none are taken yet.
#[derive(Clone, Debug, Default)]
pub struct HighlightPattern;

/// What colours a list's rows by their words: none yet, every row its own
/// colour.
#[derive(Clone, Debug, Default)]
pub struct HighlightEngine;

impl HighlightEngine {
    /// One with no highlights.
    #[must_use]
    pub const fn empty() -> Self {
        Self
    }

    /// The colour `text` takes from the first highlight it matches.
    #[must_use]
    pub const fn get_first_match_color(&self, _text: &str) -> Option<String> {
        None
    }

    /// Whether a highlight's replacement words are put in.
    pub const fn set_replace_enabled(&mut self, _enabled: bool) {}

    /// The highlights taken, when they changed: whether they had.
    pub fn update_if_changed(&mut self, _highlights: Vec<HighlightPattern>) -> bool {
        false
    }

    /// `segments` with the highlights laid over them; none when none apply.
    #[must_use]
    pub fn apply_highlights_to_segments(
        &self,
        _segments: &[TextSegment],
        _stream: &str,
    ) -> Option<Vec<TextSegment>> {
        None
    }
}

/// Content alignment within widget area (used when borders are removed)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentAlign {
    /// In the top left corner.
    TopLeft,
    /// At the top, in the middle.
    Top,
    /// In the top right corner.
    TopRight,
    /// At the left, in the middle.
    Left,
    /// In the middle.
    Center,
    /// At the right, in the middle.
    Right,
    /// In the bottom left corner.
    BottomLeft,
    /// At the bottom, in the middle.
    Bottom,
    /// In the bottom right corner.
    BottomRight,
}

impl ContentAlign {
    /// The alignment a setting names, `top-left`, `center`, `bottom` and so
    /// on; the top left when it names none.
    #[must_use]
    pub fn parse(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "top" | "top-center" | "topcenter" => ContentAlign::Top,
            "top-right" | "topright" => ContentAlign::TopRight,
            "left" | "center-left" | "centerleft" => ContentAlign::Left,
            "center" => ContentAlign::Center,
            "right" | "center-right" | "centerright" => ContentAlign::Right,
            "bottom-left" | "bottomleft" => ContentAlign::BottomLeft,
            "bottom" | "bottom-center" | "bottomcenter" => ContentAlign::Bottom,
            "bottom-right" | "bottomright" => ContentAlign::BottomRight,
            _ => ContentAlign::TopLeft,
        }
    }

    /// Calculate offset for rendering content within a larger area
    /// Returns (`row_offset`, `col_offset`)
    #[must_use]
    pub fn calculate_offset(
        &self,
        content_width: u16,
        content_height: u16,
        area_width: u16,
        area_height: u16,
    ) -> (u16, u16) {
        let row_offset = match self {
            ContentAlign::TopLeft | ContentAlign::Top | ContentAlign::TopRight => 0,
            ContentAlign::Left | ContentAlign::Center | ContentAlign::Right => {
                (area_height.saturating_sub(content_height)) / 2
            }
            ContentAlign::BottomLeft | ContentAlign::Bottom | ContentAlign::BottomRight => {
                area_height.saturating_sub(content_height)
            }
        };

        let col_offset = match self {
            ContentAlign::TopLeft | ContentAlign::Left | ContentAlign::BottomLeft => 0,
            ContentAlign::Top | ContentAlign::Center | ContentAlign::Bottom => {
                (area_width.saturating_sub(content_width)) / 2
            }
            ContentAlign::TopRight | ContentAlign::Right | ContentAlign::BottomRight => {
                area_width.saturating_sub(content_width)
            }
        };

        (row_offset, col_offset)
    }
}

/// A colour written as `#rrggbb`, as `rrggbb`, or by a colour's common name
/// (`red`, `navy`, `gold`), as `#rrggbb`; none when it is none of those.
#[must_use]
pub fn parse_color_flexible(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed == "-" {
        return None;
    }

    // Try hex code first
    let hex_input = trimmed.trim_start_matches('#');
    if hex_input.len() == 6 && hex_input.chars().all(|c| c.is_ascii_hexdigit()) {
        return Some(format!("#{}", hex_input.to_lowercase()));
    }

    // Try standard color names (case-insensitive)
    let color_lower = trimmed.to_lowercase();
    let rgb = match color_lower.as_str() {
        // Basic ANSI colors
        "black" => Some((0, 0, 0)),
        "red" => Some((205, 0, 0)),
        "green" => Some((0, 205, 0)),
        "yellow" => Some((205, 205, 0)),
        "blue" | "mediumblue" | "medium_blue" => Some((0, 0, 205)),
        "magenta" | "purple" => Some((205, 0, 205)),
        "cyan" => Some((0, 205, 205)),
        "gray" | "grey" | "silver" => Some((192, 192, 192)),
        "white" => Some((255, 255, 255)),

        // Light variants
        "darkgray" | "darkgrey" | "dark_gray" | "dark_grey" => Some((128, 128, 128)),
        "lightred" | "light_red" => Some((255, 102, 102)),
        "lightgreen" | "light_green" | "lime" => Some((144, 238, 144)),
        "lightyellow" | "light_yellow" => Some((255, 255, 102)),
        "lightblue" | "light_blue" => Some((173, 216, 230)),
        "lightmagenta" | "light_magenta" | "pink" => Some((255, 119, 255)),
        "lightcyan" | "light_cyan" => Some((224, 255, 255)),

        // Extended web colors
        "orange" => Some((255, 165, 0)),
        "brown" => Some((165, 42, 42)),
        "maroon" => Some((128, 0, 0)),
        "olive" => Some((128, 128, 0)),
        "navy" => Some((0, 0, 128)),
        "teal" => Some((0, 128, 128)),
        "aqua" => Some((0, 255, 255)),
        "fuchsia" => Some((255, 0, 255)),
        "gold" => Some((255, 215, 0)),
        "coral" => Some((255, 127, 80)),
        "salmon" => Some((250, 128, 114)),
        "violet" => Some((238, 130, 238)),
        "indigo" => Some((75, 0, 130)),
        "crimson" => Some((220, 20, 60)),
        "turquoise" => Some((64, 224, 208)),
        "tan" => Some((210, 180, 140)),
        "khaki" => Some((240, 230, 140)),
        "beige" => Some((245, 245, 220)),
        "ivory" => Some((255, 255, 240)),
        "azure" => Some((240, 255, 255)),
        "lavender" => Some((230, 230, 250)),
        "plum" => Some((221, 160, 221)),
        "orchid" => Some((218, 112, 214)),
        "peru" => Some((205, 133, 63)),
        "sienna" => Some((160, 82, 45)),
        "chocolate" => Some((210, 105, 30)),
        "tomato" => Some((255, 99, 71)),
        "firebrick" => Some((178, 34, 34)),
        "darkred" | "dark_red" => Some((139, 0, 0)),
        "darkgreen" | "dark_green" => Some((0, 100, 0)),
        "darkblue" | "dark_blue" => Some((0, 0, 139)),
        "darkcyan" | "dark_cyan" => Some((0, 139, 139)),
        "darkmagenta" | "dark_magenta" => Some((139, 0, 139)),
        "darkorange" | "dark_orange" => Some((255, 140, 0)),
        "darkviolet" | "dark_violet" => Some((148, 0, 211)),
        "deeppink" | "deep_pink" => Some((255, 20, 147)),
        "deepskyblue" | "deep_sky_blue" => Some((0, 191, 255)),
        "dodgerblue" | "dodger_blue" => Some((30, 144, 255)),
        "forestgreen" | "forest_green" => Some((34, 139, 34)),
        "hotpink" | "hot_pink" => Some((255, 105, 180)),
        "limegreen" | "lime_green" => Some((50, 205, 50)),
        "mediumvioletred" | "medium_violet_red" => Some((199, 21, 133)),
        "midnightblue" | "midnight_blue" => Some((25, 25, 112)),
        "royalblue" | "royal_blue" => Some((65, 105, 225)),
        "seagreen" | "sea_green" => Some((46, 139, 87)),
        "skyblue" | "sky_blue" => Some((135, 206, 235)),
        "slateblue" | "slate_blue" => Some((106, 90, 205)),
        "slategray" | "slate_gray" | "slategrey" | "slate_grey" => Some((112, 128, 144)),
        "springgreen" | "spring_green" => Some((0, 255, 127)),
        "steelblue" | "steel_blue" => Some((70, 130, 180)),
        "yellowgreen" | "yellow_green" => Some((154, 205, 50)),
        _ => None,
    };

    rgb.map(|(r, g, b)| format!("#{r:02x}{g:02x}{b:02x}"))
}

/// A single vital entry with full data for `MiniVitals` widget
#[derive(Clone, Debug, Default)]
pub struct VitalEntry {
    /// Its value now.
    pub value: u32,
    /// Its most.
    pub max: u32,
    /// The words on its bar: `health 226/226`.
    pub text: String,
}

/// `MiniVitals` state - stores full vital data for GS4 horizontal bar display
#[derive(Clone, Debug, Default)]
pub struct MiniVitalsState {
    /// Health.
    pub health: VitalEntry,
    /// Mana.
    pub mana: VitalEntry,
    /// Stamina.
    pub stamina: VitalEntry,
    /// Spirit.
    pub spirit: VitalEntry,
    /// Counted up at each change, so a widget redraws only on one.
    pub generation: u64,
}

/// Encumbrance state (from `<openDialog id='encum'>`)
/// Composite of: encumlevel progress bar + encumblurb label
#[derive(Clone, Debug, Default)]
pub struct EncumbranceState {
    /// Encumbrance percentage (0-100)
    pub value: u32,
    /// Encumbrance level text (e.g., "None", "Light", "Moderate")
    pub text: String,
    /// Descriptive blurb (e.g., "You are not encumbered enough to notice.")
    pub blurb: String,
    /// Generation counter for change detection
    pub generation: u64,
}

/// Link metadata for clickable text
///
/// Two `exist_id` values mark links that are not to objects: `_direct_`
/// for a command (`<d>`), its `noun` the command, and `_url_` for a page
/// (`<a href>`), its `noun` the address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkData {
    /// The object's id; `_direct_` for a command, `_url_` for a page.
    pub exist_id: String,
    /// The object's noun; the command or the page for those.
    pub noun: String,
    /// The words linked.
    pub text: String,
    /// The place a movement link goes to: `2524,1864`.
    pub coord: Option<String>,
}

/// Injuries popup state for viewing another player's injuries
#[derive(Clone, Debug)]
pub struct InjuriesPopupState {
    /// Dialog ID (e.g., "injuries-10154507")
    pub dialog_id: String,
    /// Player name from dialog title (e.g., "Zoleta")
    pub player_name: String,
    /// Map of body part to injury level (0=none, 1-3=injury, 4-6=scar)
    pub injuries: std::collections::HashMap<String, u8>,
}

/// Target list widget configuration.
#[derive(Debug, Clone)]
pub struct TargetListConfig {
    /// Status display position: "start" or "end"
    pub status_position: String,
    /// Truncation mode: "full" or "noun"
    pub truncation_mode: String,
    /// Map of full status names to 3-character abbreviations
    pub status_abbrev: HashMap<String, String>,
    /// Nouns to exclude from room objs parsing (e.g., "arm", "coal")
    pub excluded_nouns: Vec<String>,
    /// Text color for AscensionBoss/MiniBoss creatures (from `<crtrStatus>`)
    pub boss_color: Option<String>,
    /// Text color for "challenging" creatures (from `<crtrStatus>`)
    pub challenging_color: Option<String>,
    /// Text color for dead players (room roster `the body of <name>`) and,
    /// by extension, any entry flagged dead. Dim by default so corpses read
    /// as faded rather than competing with living players.
    pub dead_color: Option<String>,
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "the default of a setting that may be unset"
)]
fn default_boss_color() -> Option<String> {
    Some("#ff5555".to_string())
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "the default of a setting that may be unset"
)]
fn default_challenging_color() -> Option<String> {
    Some("#ffaa55".to_string())
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "the default of a setting that may be unset"
)]
fn default_dead_color() -> Option<String> {
    Some("#888888".to_string())
}

fn default_target_status_position() -> String {
    "end".to_string()
}

fn default_target_truncation_mode() -> String {
    "noun".to_string()
}

fn default_status_abbrev() -> HashMap<String, String> {
    let mut map = HashMap::new();
    map.insert("stunned".to_string(), "stu".to_string());
    map.insert("frozen".to_string(), "frz".to_string());
    map.insert("dead".to_string(), "ded".to_string());
    map.insert("sitting".to_string(), "sit".to_string());
    map.insert("kneeling".to_string(), "kne".to_string());
    map.insert("prone".to_string(), "prn".to_string());
    map.insert("webbed".to_string(), "web".to_string());
    map.insert("immobilized".to_string(), "imm".to_string());
    map.insert("bleeding".to_string(), "ble".to_string());
    map.insert("standing".to_string(), "std".to_string());
    map.insert("sleeping".to_string(), "slp".to_string());
    map.insert("poisoned".to_string(), "poi".to_string());
    map.insert("diseased".to_string(), "dis".to_string());
    map.insert("bound".to_string(), "bnd".to_string());
    map.insert("calmed".to_string(), "cal".to_string());
    map
}

fn default_excluded_nouns() -> Vec<String> {
    vec!["arm".to_string(), "coal".to_string()]
}

impl Default for TargetListConfig {
    fn default() -> Self {
        Self {
            status_position: default_target_status_position(),
            truncation_mode: default_target_truncation_mode(),
            status_abbrev: default_status_abbrev(),
            excluded_nouns: default_excluded_nouns(),
            boss_color: default_boss_color(),
            challenging_color: default_challenging_color(),
            dead_color: default_dead_color(),
        }
    }
}

/// A creature in the target list
#[derive(Clone, Debug)]
pub struct Creature {
    /// Creature display name
    pub name: String,
    /// Creature noun (short identifier, e.g., "hog" from "muddy hog")
    pub noun: Option<String>,
    /// Creature ID (e.g., "#146101714")
    pub id: String,
    /// Creature status parsed from the "(stunned)" text after the bold name.
    /// Legacy single-status fallback; `flags` is authoritative when present.
    pub status: Option<String>,
    /// Structured status snapshot from the `<crtrStatus>` XML tag.
    /// None when the feed hasn't sent one for this creature.
    pub flags: Option<CreatureFlags>,
}

impl Creature {
    /// Its statuses as shown: those `<crtrStatus>` gave when it has given
    /// any, else the one status its name in the room said.
    #[must_use]
    pub fn display_statuses(&self) -> Vec<String> {
        if let Some(flags) = &self.flags {
            let mut out = Vec::new();
            if flags.dead {
                out.push("dead".to_string());
            }
            // Extended feed extras lead: per-creature health percentage,
            // then the condition string, then the status flags.
            if let Some(pct) = flags.health_percent() {
                out.push(format!("{pct}%"));
            }
            if let Some(cond) = &flags.condition {
                out.push(cond.clone());
            }
            out.extend(flags.statuses.iter().cloned());
            out
        } else {
            self.status.clone().into_iter().collect()
        }
    }

    /// Appendage "creatures": limbs that erupt from the ground and attack,
    /// as Grasp of the Dead (709) and its like summon. They can be targeted
    /// but not hurt, so target lists leave them out. The kraken tentacles
    /// are real creatures despite their noun.
    #[must_use]
    pub fn is_body_part(&self) -> bool {
        const LIMBS: [&str; 6] = ["arm", "appendage", "claw", "limb", "pincer", "tentacle"];
        const KRAKENS: [&str; 4] = ["amaranthine", "ghostly", "grizzled", "ancient"];
        let limb = |noun: &str| {
            let noun = noun.to_ascii_lowercase();
            let single = noun.strip_suffix('s').unwrap_or(&noun);
            LIMBS.contains(&noun.as_str())
                || LIMBS.contains(&single)
                || noun == "palpus"
                || noun == "palpi"
        };
        let name = self.name.to_ascii_lowercase();
        let kraken = KRAKENS
            .iter()
            .any(|kind| name.contains(&format!("{kind} kraken tentacle")));
        self.noun
            .as_deref()
            .is_some_and(|noun| limb(noun) && !kraken)
    }

    /// Whether this creature is listed as a target: not dead, not an
    /// animated decoy, not an appendage, and not one of `excluded_nouns`.
    /// Hostility is a separate gate and is not checked here.
    #[must_use]
    pub fn is_valid_target(&self, excluded_nouns: &[String]) -> bool {
        // Dead or gone, as `<crtrStatus>` says, else as its name said.
        if self.is_dead() {
            return false;
        }
        // Animated decoys, except "animated slush".
        let name_lower = self.name.to_ascii_lowercase();
        if name_lower.starts_with("animated") && !name_lower.starts_with("animated slush") {
            return false;
        }
        // Severed appendages (arm, tentacle, …), except the kraken variants.
        if self.is_body_part() {
            return false;
        }
        // User-configured noun exclusions (case-insensitive).
        if let Some(noun) = self.noun.as_deref() {
            let noun_lower = noun.to_ascii_lowercase();
            if excluded_nouns
                .iter()
                .any(|e| e.eq_ignore_ascii_case(&noun_lower))
            {
                return false;
            }
        }
        true
    }

    /// Dead as `<crtrStatus>` says, or, before it has said, as its name in
    /// the room said ("dead", "gone").
    #[must_use]
    pub fn is_dead(&self) -> bool {
        if let Some(flags) = &self.flags {
            return flags.dead;
        }
        self.status.as_deref().is_some_and(|s| {
            let lower = s.to_lowercase();
            lower.contains("dead") || lower.contains("gone")
        })
    }

    /// Fingerprint for widget change detection: id plus everything that
    /// affects how the entry renders.
    #[must_use]
    pub fn cache_key(&self) -> String {
        let boss_bits = self.flags.as_ref().map_or(0u8, |f| {
            u8::from(f.ascension_boss)
                | (u8::from(f.mini_boss) << 1)
                | (u8::from(f.challenging) << 2)
        });
        format!(
            "{}:{}:{}",
            self.id,
            self.display_statuses().join("+"),
            boss_bits
        )
    }
}

/// Structured creature status from the `<crtrStatus>` XML tag (a full
/// snapshot: absent or "0" flags mean inactive, not unknown).
///
/// Two kinds: passing statuses, kept in `statuses` by the names the room's
/// text uses for them, and what the creature is, each a flag of its own.
#[derive(Clone, Debug, Default, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is one of the game's own flags on the creature"
)]
pub struct CreatureFlags {
    /// Active transient statuses in feed order ("stunned", "prone", ...).
    /// Any other attribute set to `1` is kept here too, so a status the game
    /// adds shows without a change here.
    pub statuses: Vec<String>,
    /// It attacks.
    pub hostile: bool,
    /// It has left the fight.
    pub disengaged: bool,
    /// It is dead.
    pub dead: bool,
    /// It is under Sympathy.
    pub sympathetic: bool,
    /// It is ascended.
    pub ascended: bool,
    /// It is far below the character's level.
    pub inferior: bool,
    /// It is an Ascension boss.
    pub ascension_boss: bool,
    /// It is a mini-boss.
    pub mini_boss: bool,
    /// It is a challenge at the character's level.
    pub challenging: bool,
    /// It rides a mount.
    pub rider: bool,
    /// It is ridden.
    pub mount: bool,
    /// Current hit points, when the extended feed reports them
    pub health: Option<u32>,
    /// Maximum hit points
    pub max_health: Option<u32>,
    /// True when the reporter flagged max HP as an estimate (`hpest="1"`,
    /// no bestiary template behind it) — bars render dimmed.
    pub hp_estimated: bool,
    /// Per-part wound ranks from the extended feed's `injuries` attribute
    /// (`"head:2,rightLeg:3"`). Part names are canonicalized to the doll
    /// vocabulary at parse; ranks are `CritRanks` R1-R3 (rank 3 on a limb is
    /// a severance — same vocabulary, no extra states).
    pub injuries: Vec<(String, u8)>,
    /// Its condition in words, as the game gives it.
    pub condition: Option<String>,
}

impl CreatureFlags {
    /// The flags `<crtrStatus>`'s attributes give, `exist` aside: each `1`
    /// or `0`, and a name not known here, set to `1`, kept as a status.
    pub fn from_xml_attrs<'a>(attrs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        let mut flags = Self::default();
        for (name, value) in attrs {
            // Numeric/text extras ride alongside the "1" flags (extended
            // feed): per-creature hit points and a condition string.
            match name {
                "health" => {
                    flags.health = value.trim().parse().ok();
                    continue;
                }
                "maxhealth" => {
                    flags.max_health = value.trim().parse().ok();
                    continue;
                }
                "hpest" => {
                    flags.hp_estimated = value.trim() == "1";
                    continue;
                }
                "injuries" => {
                    // "head:2,rightLeg:3" — canonicalize parts (feet fold
                    // into legs, so keep the worse rank on collision),
                    // clamp ranks to the R1-R3 vocabulary, drop unknowns.
                    for entry in value.split(',') {
                        let Some((part, rank)) = entry.trim().split_once(':') else {
                            continue;
                        };
                        let Some(canonical) = canonical_part(part.trim()) else {
                            continue;
                        };
                        let Ok(rank) = rank.trim().parse::<u8>() else {
                            continue;
                        };
                        let rank = rank.min(3);
                        if rank == 0 {
                            continue;
                        }
                        match flags.injuries.iter_mut().find(|(p, _)| p == canonical) {
                            Some((_, existing)) => *existing = (*existing).max(rank),
                            None => flags.injuries.push((canonical.to_string(), rank)),
                        }
                    }
                    continue;
                }
                "condition" => {
                    let v = value.trim();
                    if !v.is_empty() {
                        flags.condition = Some(v.to_string());
                    }
                    continue;
                }
                _ => {}
            }
            let active = value == "1";
            if !active {
                continue;
            }
            if let Some((_, canonical)) = CRTR_STATUS_FLAGS.iter().find(|(xml, _)| *xml == name) {
                flags.statuses.push(canonical.to_string());
                continue;
            }
            match name {
                "hostile" => flags.hostile = true,
                "disengaged" => flags.disengaged = true,
                "dead" => flags.dead = true,
                "sympathetic" => flags.sympathetic = true,
                "ascended" => flags.ascended = true,
                "inferior" => flags.inferior = true,
                "AscensionBoss" => flags.ascension_boss = true,
                "MiniBoss" => flags.mini_boss = true,
                "challenging" => flags.challenging = true,
                "rider" => flags.rider = true,
                "mount" => flags.mount = true,
                // Any other attribute set to 1 is a status by its own name,
                // so one the game adds shows without a change here.
                other => {
                    flags.statuses.push(other.to_string());
                }
            }
        }
        flags
    }

    /// Health percentage 0..=100 when both numbers are known and sane.
    #[must_use]
    pub fn health_percent(&self) -> Option<u32> {
        let (h, m) = (self.health?, self.max_health?);
        if m == 0 {
            return None;
        }
        Some(((h * 100) / m).min(100))
    }

    /// Boss-tier creature (`AscensionBoss` or `MiniBoss`).
    #[must_use]
    pub fn is_boss(&self) -> bool {
        self.ascension_boss || self.mini_boss
    }

    /// Whether a named status/classification flag is active, for
    /// `Condition::CrtrStatus`. Accepts the canonical status names
    /// ("immobilized"), the feed's raw spellings ("immobile", "`MiniBoss`"),
    /// and any open-vocabulary status the server sent, case-insensitively.
    /// Unknown names read false — same fail-closed shape as indicators.
    #[must_use]
    pub fn has_flag(&self, name: &str) -> bool {
        // Feed spelling -> canonical, so authors can use either.
        let name = CRTR_STATUS_FLAGS
            .iter()
            .find(|(xml, _)| xml.eq_ignore_ascii_case(name))
            .map_or(name, |(_, canonical)| canonical);
        match name.to_ascii_lowercase().as_str() {
            "hostile" => self.hostile,
            "disengaged" => self.disengaged,
            "dead" => self.dead,
            "sympathetic" => self.sympathetic,
            "ascended" => self.ascended,
            "inferior" => self.inferior,
            "ascensionboss" => self.ascension_boss,
            "miniboss" => self.mini_boss,
            "challenging" => self.challenging,
            "rider" => self.rider,
            "mount" => self.mount,
            _ => self.statuses.iter().any(|s| s.eq_ignore_ascii_case(name)),
        }
    }
}

/// A player in the room (from room players component)
#[derive(Clone, Debug)]
pub struct Player {
    /// Player display name
    pub name: String,
    /// Player ID from exist attribute (e.g., "-10154507")
    pub id: String,
    /// Primary status (prepended, e.g., "stunned" from "a stunned Player")
    pub primary_status: Option<String>,
    /// Secondary status (appended, e.g., "prone" from "Player (prone)" or
    /// "prone" from the verbose clause "Player who is lying down")
    pub secondary_status: Option<String>,
    /// True when the room roster shows the player as a corpse, i.e. the
    /// segment is prefixed with "the body of " before the link: marked
    /// `[ded]` and drawn in the dim `dead_color`.
    pub dead: bool,
}

/// A room object (non-creature item) from room objs component
/// These are items on the ground that can be picked up, examined, etc.
#[derive(Clone, Debug)]
pub struct RoomObject {
    /// Object display name (e.g., "a silver ring")
    pub name: String,
    /// Object noun (e.g., "ring")
    pub noun: Option<String>,
    /// Object ID from exist attribute (e.g., "123456789")
    pub id: String,
}

/// GS4 Experience dialog state (from `<openDialog id='expr'>`)
/// Composite of: yourLvl label + mindState progress + nextLvlPB progress
#[derive(Clone, Debug, Default)]
pub struct GS4ExperienceState {
    /// Current level text (e.g., "Level 100")
    pub level_text: String,
    /// Mind state percentage (0-100)
    pub mind_state_value: u32,
    /// Mind state display text (e.g., "clear as a bell")
    pub mind_state_text: String,
    /// Experience to next level percentage (0-100)
    pub next_level_value: u32,
    /// Experience to next level text (e.g., "43904921 experience")
    pub next_level_text: String,
    /// Exact field (unabsorbed) experience, from mindState bar attributes.
    /// All the exact numbers below are None until the game first sends them.
    pub field_exp: Option<u64>,
    /// Field experience capacity
    pub max_field_exp: Option<u64>,
    /// Total absorbed experience
    pub exp: Option<u64>,
    /// Total ascension experience
    pub ascension_exp: Option<u64>,
    /// Experience remaining until next level
    pub until_next: Option<u64>,
    /// Fash'lonae orb: 1 = redeemed (inactive), 2 = active; None = no orb
    pub fashlonae: Option<u8>,
    /// Lumnis bonus; only present while active
    pub lumnis: Option<u8>,
    /// RPA bonus multiplier (can be fractional); only present while active
    pub rpa: Option<f32>,
    /// Physical training points (raw label text, e.g. "23")
    pub ptps: Option<String>,
    /// Mental training points
    pub mtps: Option<String>,
    /// Ascension training points
    pub atps: Option<String>,
    /// Physical-to-mental conversion rate label
    pub p2m: Option<String>,
    /// Mental-to-physical conversion rate label
    pub m2p: Option<String>,
    /// Generation counter for change detection
    pub generation: u64,
}

/// A segment of text with styling
#[derive(Clone, Debug, PartialEq, Default)]
pub struct TextSegment {
    /// The words.
    pub text: String,
    /// Their colour, `#rrggbb`.
    pub fg: Option<String>,
    /// The colour behind them, `#rrggbb`.
    pub bg: Option<String>,
    /// Whether they are bold.
    pub bold: bool,
    /// Whether it is in the game's monospace font; a terminal's every font
    /// is.
    pub mono: bool,
    /// What they are, which decides whose colour wins.
    pub span_type: SpanType,
    /// Where they link to.
    pub link_data: Option<LinkData>,
    /// A custom emoji's name, without its colons, when `text` is one:
    /// `:VibeCat:`. It has no character of its own, so the terminal shows its
    /// `:name:` text.
    pub custom_emoji: Option<String>,
    /// A picture the segment stands for; the terminal shows `text` in its
    /// place, `[img:name]`.
    pub inline_image: Option<InlineImage>,
}

/// Quickbar entry data (links, menu links, separators)
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuickbarEntry {
    /// Words alone.
    Label {
        /// The entry's id.
        id: String,
        /// Its words.
        value: String,
    },
    /// A link that types a command.
    Link {
        /// The entry's id.
        id: String,
        /// Its words.
        value: String,
        /// What it types.
        cmd: String,
        /// What is shown in the story when it is pressed; the command when none.
        echo: Option<String>,
    },
    /// A link to an object, which opens the object's menu.
    MenuLink {
        /// The entry's id.
        id: String,
        /// Its words.
        value: String,
        /// The object's id.
        exist: String,
        /// The object's noun.
        noun: String,
    },
    /// A mark between entries.
    Separator,
}

/// An inline picture a run stands in for: the terminal shows its words.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InlineImage;

/// A colour from `#rrggbb`.
///
/// # Errors
///
/// It is not one.
pub fn parse_hex_color(hex: &str) -> Result<Color, String> {
    let digits = hex.trim_start_matches('#');
    let byte = |at: usize| {
        digits
            .get(at..at + 2)
            .and_then(|pair| u8::from_str_radix(pair, 16).ok())
    };
    match (digits.len(), byte(0), byte(2), byte(4)) {
        (6, Some(r), Some(g), Some(b)) => Ok(Color::Rgb(r, g, b)),
        _ => Err(format!("`{hex}` is not a colour")),
    }
}

/// Maps `<crtrStatus>` transient-status attribute names to the canonical
/// status names used by the text parse and the `status_abbrev` config
/// (e.g. the feed says "immobile", everything else says "immobilized").
pub const CRTR_STATUS_FLAGS: [(&str, &str); 12] = [
    ("immobile", "immobilized"),
    ("webbed", "webbed"),
    ("sleeping", "sleeping"),
    ("disoriented", "disoriented"),
    ("stunned", "stunned"),
    ("rooted", "rooted"),
    ("calmed", "calmed"),
    ("kneeling", "kneeling"),
    ("prone", "prone"),
    ("sitting", "sitting"),
    ("flying", "flying"),
    ("hovering", "hovering"),
];

/// The parts of the body an injury is on, as the doll names them.
pub const INJURY_AREAS: &[&str] = &[
    "head",
    "neck",
    "chest",
    "abdomen",
    "back",
    "leftArm",
    "rightArm",
    "leftHand",
    "rightHand",
    "leftLeg",
    "rightLeg",
    "leftEye",
    "rightEye",
    "nsys",
];

/// A part's name as the doll names it: `nerves` is `nsys`, and a foot's
/// wound is its leg's. None for a part the doll has none of.
#[must_use]
pub fn canonical_part(name: &str) -> Option<&'static str> {
    let folded = match name.to_ascii_lowercase().as_str() {
        "nerves" => "nsys",
        "leftfoot" => "leftLeg",
        "rightfoot" => "rightLeg",
        other => {
            return INJURY_AREAS
                .iter()
                .find(|part| part.eq_ignore_ascii_case(other))
                .copied();
        }
    };
    Some(folded)
}

/// A whole number as a float: a weight in pounds, a pixel place or a
/// count of rows, each far inside the whole numbers `f32` holds exactly.
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    reason = "weights, pixel places and row counts are far below 2^24"
)]
pub fn whole(value: i32) -> f32 {
    value as f32
}

/// The colour behind every cell of `area` set to `color`, the cells off the
/// buffer left alone.
pub fn paint(area: ratatui::layout::Rect, buf: &mut ratatui::buffer::Buffer, color: Color) {
    let area = area.intersection(buf.area);
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            buf[(x, y)].set_bg(color);
        }
    }
}
