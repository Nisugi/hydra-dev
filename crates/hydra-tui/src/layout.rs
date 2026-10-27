//! A character's screen in a terminal, laid out in Vellum's layout format: a
//! Vellum `layout.toml` reads as it is, and Hydra's is one.
//!
//! Each window ([`vellum_schema::WindowDef`], tagged by `widget_type`) has
//! its place by row and column, its chrome (border sides and style, title
//! and where it sits, colours) and the widget it shows with that widget's
//! own settings. Hydra adds to the format only what Vellum has none of: a
//! `hydra` window of one of its own widgets, a window that `follows`
//! another character, and which `hand` a hand window shows. A window's
//! defaults are its widget kind's: there are no window templates.
//!
//! The layout keeps the size of terminal it was arranged for
//! (`terminal_width`, `terminal_height`). A terminal of another size draws
//! it scaled, every edge where it falls in proportion, so windows that
//! touched still touch; a window a row or three tall keeps its height.
//! A window this build does not know is kept and written back as it was.
//!
//! Kept beside the character's other files as `<instance>_<name>.tui.toml`
//! in the data folder's `layouts`, and by name for any character in
//! `layouts/tui/`. A file that does not read is kept aside, not written
//! over, and the screen starts from the default, Vellum's sidebar layout.
//! A layout Hydra wrote in its earlier form is read and written in this one.

mod resize;
pub mod vellum_schema;

use std::path::{Path, PathBuf};

use hydra_ui::widget::{Category, Indicator, Widget};
use ratatui::layout::Rect;
use serde::{Deserialize, Serialize};

use vellum_schema::geometry::{Col, Height, Row, Width};
use vellum_schema::{
    BorderSides, HydraWidgetData, TabbedTextTab, WindowBase, WindowDef, WindowVisibility,
};

/// The layout new characters start from: Vellum's sidebar.
const SIDEBAR: &str = include_str!("layout/sidebar.toml");

/// A window's frame, as arranging steps through them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Border {
    /// None: a bar or a line, the whole of its place its widget's.
    None,
    /// Square corners: Vellum's `single`.
    #[default]
    Plain,
    /// Round corners.
    Rounded,
    /// Doubled lines.
    Double,
    /// Thick lines.
    Thick,
}

impl Border {
    /// Every frame, in the order offered.
    pub const ALL: [Self; 5] = [
        Self::None,
        Self::Plain,
        Self::Rounded,
        Self::Double,
        Self::Thick,
    ];

    /// As a player reads it.
    #[must_use]
    pub const fn said(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Plain => "plain",
            Self::Rounded => "rounded",
            Self::Double => "double",
            Self::Thick => "thick",
        }
    }

    /// As the layout file writes it.
    const fn style(self) -> &'static str {
        match self {
            Self::None | Self::Plain => "single",
            Self::Rounded => "rounded",
            Self::Double => "double",
            Self::Thick => "thick",
        }
    }
}

/// One window of the layout: its definition as the file has it, the
/// widgets it shows worked out from it, and the tab shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    /// As the file has it.
    pub def: WindowDef,
    /// Its widgets: one, or several as tabs.
    pub tabs: Vec<Widget>,
    /// The tab shown.
    pub showing: usize,
    /// A custom window's cells, each a window placed inside it.
    pub cells: Vec<Window>,
}

impl Window {
    /// The window `def` defines.
    #[must_use]
    pub fn of(def: WindowDef) -> Self {
        let cells = match &def {
            WindowDef::Custom { data, .. } => data.cells.iter().cloned().map(Self::of).collect(),
            _ => Vec::new(),
        };
        Self {
            tabs: widgets_of(&def),
            def,
            showing: 0,
            cells,
        }
    }

    /// A window of `tabs` at `row`, `col`, `rows` by `cols`, framed so.
    #[must_use]
    pub fn new(
        (row, col): (u16, u16),
        (rows, cols): (u16, u16),
        tabs: &[Widget],
        border: Border,
    ) -> Self {
        let name = tabs
            .first()
            .map_or_else(|| "window".to_owned(), Widget::type_key);
        let mut base = base(&name, Rect::new(col, row, cols, rows));
        set_border(&mut base, border);
        Self::of(def_of(tabs, base))
    }

    /// A new window of the kind the layout file names `kind` (`text`,
    /// `compass`, `progress`...), named `name`, at `rect`, with that kind's
    /// defaults; none for a kind there is none of.
    #[must_use]
    pub fn of_kind(kind: &str, name: &str, rect: Rect) -> Option<Self> {
        WindowDef::blank(kind, base(name, rect)).map(Self::of)
    }

    /// Its place and chrome.
    #[must_use]
    pub fn base(&self) -> &WindowBase {
        self.def.base()
    }

    /// The widget shown.
    #[must_use]
    pub fn shown(&self) -> Option<&Widget> {
        self.tabs.get(self.showing).or_else(|| self.tabs.first())
    }

    /// Whether it is drawn: neither hidden nor a window with nothing a
    /// terminal draws (a spacer, the command line, which is at the foot).
    /// A custom window is drawn for its frame, its cells after it.
    #[must_use]
    pub fn drawn(&self) -> bool {
        self.base().visibility != WindowVisibility::Hidden
            && (!self.tabs.is_empty()
                || matches!(
                    self.def,
                    WindowDef::Custom { .. } | WindowDef::CommandInput { .. }
                ))
    }

    /// The edges its border is drawn on.
    #[must_use]
    pub fn sides(&self) -> crate::arrange::Edges {
        let base = self.base();
        let sides = &base.border_sides;
        let shown = base.show_border;
        crate::arrange::Edges {
            left: shown && sides.left,
            right: shown && sides.right,
            top: shown && sides.top,
            bottom: shown && sides.bottom,
        }
    }

    /// How it writes an effect's time left: an effects window's choice,
    /// else the default.
    #[must_use]
    pub fn times(&self) -> vellum_schema::TimeFormat {
        match &self.def {
            WindowDef::ActiveEffects { data, .. } => data.time_format,
            _ => vellum_schema::TimeFormat::default(),
        }
    }

    /// Where its widgets go when it is at `rect`: inside its frame.
    #[must_use]
    pub fn inside(&self, rect: Rect) -> Rect {
        let base = self.base();
        if base.show_border {
            ratatui::widgets::Block::default()
                .borders(crate::chrome::borders(&base.border_sides))
                .inner(rect)
        } else {
            rect
        }
    }

    /// Whether its widgets are drawn side by side, each its share: a
    /// dashboard of indicators, or the four vitals in one.
    #[must_use]
    pub const fn across(&self) -> bool {
        matches!(
            self.def,
            WindowDef::Dashboard { .. } | WindowDef::MiniVitals { .. }
        )
    }

    /// Its frame.
    #[must_use]
    pub fn border(&self) -> Border {
        let base = self.base();
        if !base.show_border {
            return Border::None;
        }
        match base.border_style.as_str() {
            "rounded" => Border::Rounded,
            "double" => Border::Double,
            "thick" => Border::Thick,
            _ => Border::Plain,
        }
    }

    /// Framed as `border` now.
    pub fn set_border(&mut self, border: Border) {
        set_border(self.def.base_mut(), border);
    }

    /// Its title, when it is shown and set: else its tabs name it.
    #[must_use]
    pub fn title(&self) -> Option<&str> {
        let base = self.base();
        base.show_title.then_some(base.title.as_deref()).flatten()
    }

    /// Another character it shows, by its roster name.
    #[must_use]
    pub fn follows(&self) -> Option<&str> {
        self.base().follows.as_deref()
    }

    /// Its place as arranged.
    #[must_use]
    pub fn rect(&self) -> Rect {
        let base = self.base();
        Rect::new(
            base.col.get(),
            base.row.get(),
            base.cols.get(),
            base.rows.get(),
        )
    }

    /// Its place, moved and sized to `rect`.
    pub fn place(&mut self, rect: Rect) {
        let base = self.def.base_mut();
        base.col = Col::new(rect.x);
        base.row = Row::new(rect.y);
        base.cols = Width::new(rect.width);
        base.rows = Height::new(rect.height);
    }

    /// `widget` as a tab of it, shown: its widgets made one window of
    /// tabs, its place and chrome kept.
    pub fn push_tab(&mut self, widget: Widget) {
        let mut tabs = self.tabs.clone();
        tabs.push(widget);
        self.showing = tabs.len() - 1;
        self.retab(&tabs);
    }

    /// Its tab `at` taken away; whether it was.
    pub fn remove_tab(&mut self, at: usize) -> bool {
        if at >= self.tabs.len() || self.tabs.len() < 2 {
            return false;
        }
        let mut tabs = self.tabs.clone();
        tabs.remove(at);
        self.showing = self.showing.min(tabs.len() - 1);
        self.retab(&tabs);
        true
    }

    /// Made a window of `tabs`, its place and chrome kept.
    fn retab(&mut self, tabs: &[Widget]) {
        let base = self.base().clone();
        let showing = self.showing;
        *self = Self::of(def_of(tabs, base));
        self.showing = showing.min(self.tabs.len().saturating_sub(1));
    }
}

/// A window's place and chrome, named `name`, at `rect`: Vellum's defaults.
fn base(name: &str, rect: Rect) -> WindowBase {
    WindowBase {
        name: name.to_owned(),
        row: Row::new(rect.y),
        col: Col::new(rect.x),
        rows: Height::new(rect.height),
        cols: Width::new(rect.width),
        show_border: true,
        border_style: "single".to_owned(),
        border_sides: BorderSides::default(),
        border_color: None,
        show_title: true,
        title: None,
        title_position: "top-left".to_owned(),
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

/// `base` framed as `border`.
fn set_border(base: &mut WindowBase, border: Border) {
    base.show_border = border != Border::None;
    border.style().clone_into(&mut base.border_style);
}

/// Whether `widget` is text read as a stream: the story, or a stream.
const fn is_text(widget: &Widget) -> bool {
    matches!(widget, Widget::Story | Widget::Stream(_))
}

/// The stream a text widget reads.
fn stream_of(widget: &Widget) -> String {
    match widget {
        Widget::Stream(id) => id.clone(),
        _ => "main".to_owned(),
    }
}

/// The window showing `tabs`, with `base`'s place and chrome: text tabs as
/// Vellum's tabbed text, one widget as Vellum's widget of the same kind,
/// and one Vellum has none of as Hydra's own.
fn def_of(tabs: &[Widget], base: WindowBase) -> WindowDef {
    if tabs.len() > 1 && tabs.iter().all(is_text) {
        let tabs = tabs
            .iter()
            .map(|widget| TabbedTextTab {
                name: widget.name().into_owned(),
                stream: Some(stream_of(widget)),
                streams: Vec::new(),
                show_timestamps: None,
                ignore_activity: None,
                timestamp_position: None,
            })
            .collect();
        let mut def = blank("tabbedtext", base);
        if let WindowDef::TabbedText { data, .. } = &mut def {
            data.tabs = tabs;
        }
        return def;
    }
    match tabs.first() {
        Some(widget) => def_of_widget(widget, base),
        None => blank("spacer", base),
    }
}

/// Vellum's blank window of `kind`; Hydra knows every kind it names.
fn blank(kind: &str, base: WindowBase) -> WindowDef {
    WindowDef::blank(kind, base.clone()).unwrap_or(WindowDef::Hydra {
        base,
        data: HydraWidgetData {
            widget: Widget::Story,
        },
    })
}

/// The window showing `widget`, with `base`'s place and chrome.
fn def_of_widget(widget: &Widget, base: WindowBase) -> WindowDef {
    let id = |kind: &str, id: &str, base: WindowBase| {
        let mut def = blank(kind, base);
        match &mut def {
            WindowDef::Progress { data, .. } => data.id = Some(id.to_owned()),
            WindowDef::Countdown { data, .. } => data.id = Some(id.to_owned()),
            _ => {}
        }
        def
    };
    match widget {
        Widget::Story => text(vec!["main".to_owned()], base),
        Widget::Stream(stream) => text(vec![stream.clone()], base),
        Widget::Health => id("progress", "health", base),
        Widget::Mana => id("progress", "mana", base),
        Widget::Stamina => id("progress", "stamina", base),
        Widget::Spirit => id("progress", "spirit", base),
        Widget::Encumbrance => id("progress", "encumlevel", base),
        Widget::Stance => id("progress", "pbarStance", base),
        Widget::Mind => id("progress", "mindState", base),
        Widget::NextLevel => id("progress", "nextLvlPB", base),
        Widget::Roundtime => id("countdown", "roundtime", base),
        Widget::CastTime => id("countdown", "casttime", base),
        Widget::Stun => id("countdown", "stun", base),
        Widget::LeftHand | Widget::RightHand | Widget::Prepared => hand(widget, base),
        Widget::Indicator(indicator) => {
            let mut def = blank("indicator", base);
            if let WindowDef::Indicator { data, .. } = &mut def {
                data.indicator_id = Some(indicator.id().to_owned());
            }
            def
        }
        Widget::Effects(category) => {
            let mut def = blank("active_effects", base);
            if let WindowDef::ActiveEffects { data, .. } = &mut def {
                data.category = category.game_id().replace(' ', "");
            }
            def
        }
        Widget::Dialog(id) => {
            let mut def = blank("dialogpanel", base);
            if let WindowDef::DialogPanel { data, .. } = &mut def {
                data.dialog_id.clone_from(id);
            }
            def
        }
        other => match vellums_kind(other) {
            Some(kind) => blank(kind, base),
            None => WindowDef::Hydra {
                base,
                data: HydraWidgetData {
                    widget: other.clone(),
                },
            },
        },
    }
}

/// The kind of Vellum's window that shows `widget` with no setting of its
/// own; none for one Vellum has no window for.
const fn vellums_kind(widget: &Widget) -> Option<&'static str> {
    Some(match widget {
        Widget::Room => "room",
        Widget::Compass => "compass",
        Widget::Injuries => "injury_doll",
        Widget::Missing => "missingspells",
        Widget::Creatures => "targets",
        Widget::Players => "players",
        Widget::Objects => "items",
        Widget::Quick => "quickbar",
        Widget::Reserve => "reserve",
        Widget::Objectives => "quests",
        Widget::Bestiary => "bestiaryview",
        Widget::Minimap => "map",
        Widget::EncumbranceDetail => "encum",
        Widget::ExperienceTotals => "gs4_experience",
        _ => return None,
    })
}

/// A hand window showing `widget`, which hand written out.
fn hand(widget: &Widget, base: WindowBase) -> WindowDef {
    let mut def = blank("hand", base);
    if let WindowDef::Hand { data, .. } = &mut def {
        data.hand = Some(
            match widget {
                Widget::LeftHand => "left",
                Widget::Prepared => "spell",
                _ => "right",
            }
            .to_owned(),
        );
    }
    def
}

/// A text window of `streams`, with `base`'s place and chrome.
fn text(streams: Vec<String>, base: WindowBase) -> WindowDef {
    let mut def = blank("text", base);
    if let WindowDef::Text { data, .. } = &mut def {
        data.streams = streams;
    }
    def
}

/// The widget showing what a text window of `streams` shows.
fn text_widget(streams: &[String]) -> Widget {
    match streams.first().map(String::as_str) {
        None | Some("main") => Widget::Story,
        Some(stream) => Widget::Stream(stream.to_owned()),
    }
}

/// The indicator Vellum names `id`.
fn indicator(id: &str) -> Option<Indicator> {
    let id = id.to_ascii_lowercase();
    let id = id.strip_prefix("icon").unwrap_or(&id);
    Indicator::ALL
        .into_iter()
        .find(|indicator| indicator.id() == id || indicator.name().eq_ignore_ascii_case(id))
}

/// What a window of `def` shows, as Hydra's widgets: none for what a
/// terminal draws nothing of here (a spacer, the command line at the foot,
/// another program's panel).
fn widgets_of(def: &WindowDef) -> Vec<Widget> {
    let one = |widget: Widget| vec![widget];
    match def {
        WindowDef::Text { data, .. } => one(text_widget(&data.streams)),
        WindowDef::TabbedText { data, .. } => {
            let tabs: Vec<Widget> = data
                .tabs
                .iter()
                .map(|tab| match &tab.stream {
                    Some(stream) => text_widget(std::slice::from_ref(stream)),
                    None => text_widget(&tab.streams),
                })
                .collect();
            if tabs.is_empty() {
                one(Widget::Story)
            } else {
                tabs
            }
        }
        WindowDef::Hand { base, data } => {
            let hand = data.hand.as_deref().unwrap_or(&base.name);
            one(match hand.to_ascii_lowercase().as_str() {
                "left" => Widget::LeftHand,
                "spell" => Widget::Prepared,
                _ => Widget::RightHand,
            })
        }
        WindowDef::Countdown { data, .. } => one(match data.id.as_deref() {
            Some("casttime") => Widget::CastTime,
            Some("stun" | "stuntime") => Widget::Stun,
            _ => Widget::Roundtime,
        }),
        WindowDef::Progress { base, data } => progress(data.id.as_deref().unwrap_or(&base.name))
            .map(one)
            .unwrap_or_default(),
        WindowDef::Indicator { base, data } => data
            .indicator_id
            .as_deref()
            .or(Some(base.name.as_str()))
            .and_then(indicator)
            .map(|which| one(Widget::Indicator(which)))
            .unwrap_or_default(),
        WindowDef::Dashboard { data, .. } => data
            .indicators
            .iter()
            .filter_map(|each| indicator(&each.id))
            .map(Widget::Indicator)
            .collect(),
        WindowDef::MiniVitals { .. } => vec![
            Widget::Health,
            Widget::Mana,
            Widget::Stamina,
            Widget::Spirit,
        ],
        WindowDef::ActiveEffects { data, .. } => {
            one(Widget::Effects(match data.category.as_str() {
                "Buffs" => Category::Buffs,
                "Debuffs" => Category::Debuffs,
                "Cooldowns" => Category::Cooldowns,
                _ => Category::ActiveSpells,
            }))
        }
        WindowDef::DialogPanel { data, .. } => one(Widget::Dialog(data.dialog_id.clone())),
        WindowDef::Hydra { data, .. } => one(data.widget.clone()),
        other => fixed_widget(other).map(one).unwrap_or_default(),
    }
}

/// The bar a progress window of `id` shows.
fn progress(id: &str) -> Option<Widget> {
    Some(match id {
        "health" => Widget::Health,
        "mana" => Widget::Mana,
        "stamina" => Widget::Stamina,
        "spirit" => Widget::Spirit,
        "encumlevel" | "encumbrance" => Widget::Encumbrance,
        "pbarStance" | "stance" => Widget::Stance,
        "mindState" | "mind" => Widget::Mind,
        "nextLvlPB" => Widget::NextLevel,
        _ => return None,
    })
}

/// The one widget a window of a kind with no setting to choose shows; none
/// for a kind a terminal draws nothing of here.
fn fixed_widget(def: &WindowDef) -> Option<Widget> {
    Some(match def {
        WindowDef::Room { .. } => Widget::Room,
        WindowDef::Compass { .. } => Widget::Compass,
        WindowDef::InjuryDoll { .. } => Widget::Injuries,
        WindowDef::Targets { .. } | WindowDef::CreatureField { .. } => Widget::Creatures,
        WindowDef::Players { .. } => Widget::Players,
        WindowDef::Items { .. } => Widget::Objects,
        WindowDef::Container { .. } => Widget::Containers,
        WindowDef::Containers { .. } => Widget::Inventory,
        WindowDef::Quickbar { .. } => Widget::Quick,
        WindowDef::Hotkeybar { .. } => Widget::Hotbar,
        WindowDef::Spells { .. } => Widget::Stream("Spells".to_owned()),
        WindowDef::MissingSpells { .. } => Widget::Missing,
        WindowDef::Inventory { .. } => Widget::Stream("inv".to_owned()),
        WindowDef::Reserve { .. } => Widget::Reserve,
        WindowDef::Quests { .. } => Widget::Objectives,
        WindowDef::BestiaryView { .. } => Widget::Bestiary,
        WindowDef::Map { .. } => Widget::Minimap,
        WindowDef::GS4Experience { .. } => Widget::ExperienceTotals,
        WindowDef::Encumbrance { .. } => Widget::EncumbranceDetail,
        WindowDef::Betrayer { .. } => Widget::Dialog("BetrayerPanel".to_owned()),
        WindowDef::Performance { .. } => Widget::Lag,
        WindowDef::Perception { .. } => Widget::Stream("perception".to_owned()),
        WindowDef::Experience { .. } => Widget::Stream("experience".to_owned()),
        _ => return None,
    })
}

/// What a layout keeps besides its windows, written back as it was read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kept {
    /// The layout it was made from, as Vellum names it.
    pub base_layout: Option<String>,
    /// The theme it was saved with, as Vellum names it.
    pub theme: Option<String>,
    /// Windows taken away, kept so they can be put back as they were.
    pub deleted_windows: Vec<WindowDef>,
    /// Windows of a kind this build does not know, written back unread.
    pub unknown_windows: Vec<toml::Value>,
    /// Whether sizing a window by the mouse sizes with it each window
    /// whose edge met the one moved. Hydra's own.
    pub shared_edges: bool,
}

/// A character's screen, laid out.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    /// The columns of the terminal it was arranged for.
    pub cols: u16,
    /// Its rows.
    pub rows: u16,
    /// Its windows, the later drawn over the earlier.
    pub windows: Vec<Window>,
    /// What the file holds besides.
    pub kept: Kept,
}

/// The file, as Vellum writes it.
#[derive(Serialize)]
struct File<'a> {
    windows: Vec<&'a WindowDef>,
    terminal_width: u16,
    terminal_height: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    base_layout: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    theme: Option<&'a str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    deleted_windows: Vec<&'a WindowDef>,
    #[serde(skip_serializing_if = "is_off")]
    shared_edges: bool,
}

/// Whether `on` is off: a choice written only when on.
#[expect(clippy::trivially_copy_pass_by_ref, reason = "serde asks a reference")]
const fn is_off(on: &bool) -> bool {
    !*on
}

impl Layout {
    /// Every window drawn, in order: the layout's own, then each custom
    /// window's cells. A window's number in [`Self::placed`] is its place
    /// here; a cell's is past the layout's own.
    #[must_use]
    pub fn drawn(&self) -> Vec<&Window> {
        self.windows
            .iter()
            .chain(self.windows.iter().flat_map(|window| &window.cells))
            .collect()
    }

    /// Whether a window of its own holds the command line; else the line
    /// is at the screen's foot.
    #[must_use]
    pub fn has_command_line(&self) -> bool {
        self.windows.iter().any(|window| {
            window.base().visibility != WindowVisibility::Hidden
                && matches!(window.def, WindowDef::CommandInput { .. })
        })
    }

    /// Each window's place in an area `cols` by `rows`, as [`Self::drawn`]
    /// orders them: the layout's own fitted ([`Self::fitted`]), then each
    /// custom window's cells where they sit inside it, cut to it.
    #[must_use]
    pub fn placed(&self, size: (u16, u16)) -> Vec<Rect> {
        let mut placed = self.fitted(size);
        let cells: Vec<Rect> = self
            .windows
            .iter()
            .zip(&placed)
            .flat_map(|(window, rect)| {
                let inside = window.inside(*rect);
                let arranged = window.inside(window.rect());
                window
                    .cells
                    .iter()
                    .map(move |cell| cell_placed(cell, arranged, inside))
            })
            .collect();
        placed.extend(cells);
        placed
    }

    /// Each of the layout's own windows' place in an area `cols` by `rows`,
    /// in order: fitted from what it was arranged for as Vellum fits it,
    /// the difference shared out (`resize.rs`), and none outside the area.
    #[must_use]
    pub fn fitted(&self, (cols, rows): (u16, u16)) -> Vec<Rect> {
        let mut defs: Vec<WindowDef> = self
            .windows
            .iter()
            .map(|window| window.def.clone())
            .collect();
        resize::resize(&mut defs, (self.cols, self.rows), (cols, rows));
        defs.iter()
            .map(|def| {
                let base = def.base();
                let left = base.col.get().min(cols.saturating_sub(1));
                let top = base.row.get().min(rows.saturating_sub(1));
                Rect::new(
                    left,
                    top,
                    base.cols.get().clamp(1, (cols - left).max(1)),
                    base.rows.get().clamp(1, (rows - top).max(1)),
                )
            })
            .collect()
    }

    /// The layout fitted to an area `cols` by `rows`: every window placed
    /// as it is drawn there, and that size taken as what it is arranged for.
    pub fn fit(&mut self, (cols, rows): (u16, u16)) {
        let placed = self.fitted((cols, rows));
        for (window, rect) in self.windows.iter_mut().zip(placed) {
            window.place(rect);
        }
        self.cols = cols;
        self.rows = rows;
    }

    /// The layout a character starts from, Vellum's sidebar, whatever the
    /// size: it is drawn scaled to the terminal.
    #[must_use]
    pub fn default_for(_size: (u16, u16)) -> Self {
        Self::parse(SIDEBAR).unwrap_or_else(|_| Self {
            cols: 120,
            rows: 40,
            windows: vec![Window::new(
                (0, 0),
                (40, 120),
                &[Widget::Story],
                Border::Plain,
            )],
            kept: Kept::default(),
        })
    }

    /// Read from `text`, in Vellum's layout format or the earlier form
    /// Hydra wrote.
    ///
    /// # Errors
    ///
    /// It is not a layout.
    pub fn parse(text: &str) -> Result<Self, String> {
        let table: toml::Table = toml::from_str(text).map_err(|why| why.to_string())?;
        if table.contains_key("window") {
            return earlier::read(text);
        }
        let mut kept = Kept {
            base_layout: str_of(&table, "base_layout"),
            theme: str_of(&table, "theme"),
            shared_edges: table
                .get("shared_edges")
                .and_then(toml::Value::as_bool)
                .unwrap_or(false),
            ..Kept::default()
        };
        if let Some(deleted) = table.get("deleted_windows") {
            kept.deleted_windows = deleted
                .clone()
                .try_into()
                .map_err(|why: toml::de::Error| why.to_string())?;
        }
        let mut windows = Vec::new();
        for each in table
            .get("windows")
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
        {
            match each.clone().try_into::<WindowDef>() {
                Ok(def) => windows.push(Window::of(def)),
                Err(_) => kept.unknown_windows.push(each.clone()),
            }
        }
        let number = |key: &str| {
            table
                .get(key)
                .and_then(toml::Value::as_integer)
                .and_then(|n| u16::try_from(n).ok())
        };
        // With no size said, the size its windows reach.
        let reach = |edge: fn(&Window) -> u16| windows.iter().map(edge).max().unwrap_or(0);
        let cols = number("terminal_width")
            .unwrap_or_else(|| reach(|window| window.rect().right()))
            .max(1);
        let rows = number("terminal_height")
            .unwrap_or_else(|| reach(|window| window.rect().bottom()))
            .max(1);
        Ok(Self {
            cols,
            rows,
            windows,
            kept,
        })
    }

    /// As its file holds it, in Vellum's layout format.
    #[must_use]
    pub fn to_toml(&self) -> String {
        let file = File {
            windows: self.windows.iter().map(|window| &window.def).collect(),
            terminal_width: self.cols,
            terminal_height: self.rows,
            base_layout: self.kept.base_layout.as_deref(),
            theme: self.kept.theme.as_deref(),
            deleted_windows: self.kept.deleted_windows.iter().collect(),
            shared_edges: self.kept.shared_edges,
        };
        let Ok(mut value) = toml::Value::try_from(&file) else {
            return String::new();
        };
        if !self.kept.unknown_windows.is_empty()
            && let Some(windows) = value
                .as_table_mut()
                .and_then(|table| table.get_mut("windows"))
                .and_then(toml::Value::as_array_mut)
        {
            windows.extend(self.kept.unknown_windows.iter().cloned());
        }
        toml::to_string(&value).unwrap_or_default()
    }
}

/// Where `cell` of a custom window goes, the window's inside `arranged` as
/// the layout has it and `inside` as drawn: from the inside's top left, a
/// cell that reaches the inside's right or bottom edge and grows
/// (`resize::stretches`) kept to it, and none outside it.
fn cell_placed(cell: &Window, arranged: Rect, inside: Rect) -> Rect {
    let at = cell.rect();
    let grows = resize::stretches(&cell.def);
    let kept = |start: u16, size: u16, was: u16, now: u16| {
        if grows && start.saturating_add(size) >= was {
            now.saturating_sub(start).max(1)
        } else {
            size
        }
    };
    Rect::new(
        inside.x.saturating_add(at.x),
        inside.y.saturating_add(at.y),
        kept(at.x, at.width, arranged.width, inside.width),
        kept(at.y, at.height, arranged.height, inside.height),
    )
    .intersection(inside)
}

/// A text field of `table`, when it has one.
fn str_of(table: &toml::Table, key: &str) -> Option<String> {
    table
        .get(key)
        .and_then(toml::Value::as_str)
        .map(str::to_owned)
}

/// The form Hydra wrote its terminal layouts in before it took Vellum's,
/// read once and written in Vellum's from then on.
mod earlier {
    use hydra_ui::widget::Widget;
    use ratatui::layout::Rect;
    use serde::Deserialize;

    use super::{Border, Kept, Layout, Window, base, def_of, set_border};

    /// A window as Hydra wrote it.
    #[derive(Deserialize)]
    struct Was {
        row: u16,
        col: u16,
        rows: u16,
        cols: u16,
        tabs: Vec<Widget>,
        #[serde(default)]
        showing: usize,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        border: Border,
        #[serde(default)]
        follows: Option<String>,
    }

    /// A layout as Hydra wrote it.
    #[derive(Deserialize)]
    struct Earlier {
        cols: u16,
        rows: u16,
        #[serde(default)]
        window: Vec<Was>,
    }

    /// The layout in `text`, in the earlier form: each window kept, its
    /// text tabs one window of tabs and any other its first tab.
    pub(super) fn read(text: &str) -> Result<Layout, String> {
        let earlier: Earlier = toml::from_str(text).map_err(|why| why.to_string())?;
        let windows = earlier
            .window
            .into_iter()
            .map(|was| {
                let name = was
                    .tabs
                    .first()
                    .map_or_else(|| "window".to_owned(), Widget::type_key);
                let mut base = base(&name, Rect::new(was.col, was.row, was.cols, was.rows));
                set_border(&mut base, was.border);
                base.title = was.title;
                base.follows = was.follows;
                let mut window = Window::of(def_of(&was.tabs, base));
                window.showing = was.showing.min(window.tabs.len().saturating_sub(1));
                window
            })
            .collect();
        Ok(Layout {
            cols: earlier.cols,
            rows: earlier.rows,
            windows,
            kept: Kept::default(),
        })
    }
}

/// The layout file of the character `name` on `instance`, under the data
/// folder `data`.
#[must_use]
pub fn path(data: &Path, instance: Option<&str>, name: &str) -> PathBuf {
    hydra_board::kept::file(&data.join("layouts"), instance, name).with_extension("tui.toml")
}

/// Where layouts kept by name are, under the data folder `data`.
#[must_use]
pub fn named_dir(data: &Path) -> PathBuf {
    data.join("layouts").join("tui")
}

/// The file of the layout named `name`, under the data folder `data`: its
/// name in lower case, letters, digits and dashes only.
#[must_use]
pub fn named_path(data: &Path, name: &str) -> PathBuf {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    named_dir(data).join(format!("{}.toml", clean.trim_matches('-')))
}

/// The names of the layouts kept by name, in order.
#[must_use]
pub fn named(data: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(named_dir(data))
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
                .filter_map(|path| Some(path.file_stem()?.to_string_lossy().into_owned()))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// The layout in the file at `path`: `None` for no file.
///
/// # Errors
///
/// Why it does not read, the file kept aside so it is not written over.
pub fn load(path: &Path) -> Result<Option<Layout>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(why) => return Err(format!("{} cannot be read: {why}", path.display())),
    };
    match Layout::parse(&text) {
        Ok(layout) => Ok(Some(layout)),
        Err(why) => {
            let kept = hydra_board::kept::keep_unread(path, |text| Layout::parse(text).is_ok());
            Err(match kept {
                Ok(()) => format!(
                    "{} does not read, and is kept as {}: {why}",
                    path.display(),
                    hydra_board::kept::unread(path).display()
                ),
                Err(moved) => format!("{} does not read ({why}); {moved}", path.display()),
            })
        }
    }
}

/// `layout` written to `path` with the next batch of saves.
pub fn save(path: &Path, layout: &Layout) {
    if let Some(dir) = path.parent() {
        hydra_board::store::whole(dir, path, layout.to_toml().into_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The default is Vellum's sidebar: the room and the effect lists among
    /// it, all inside the size it was arranged for.
    #[test]
    fn the_default_is_vellums_sidebar() {
        let layout = Layout::default_for((120, 40));
        assert_eq!((layout.cols, layout.rows), (122, 69));
        let shown: Vec<&Widget> = layout.windows.iter().filter_map(Window::shown).collect();
        assert!(shown.contains(&&Widget::Room));
        assert!(shown.contains(&&Widget::Effects(Category::Buffs)));
        for rect in layout.placed((122, 69)) {
            assert!(rect.right() <= 122 && rect.bottom() <= 69, "{rect:?}");
        }
    }

    /// Drawn in another size, the difference is shared out: windows that
    /// touched still touch, and a bar keeps its height.
    #[test]
    fn another_size_scales_every_edge() {
        let layout = Layout {
            cols: 100,
            rows: 40,
            windows: vec![
                Window::new((0, 0), (30, 70), &[Widget::Story], Border::Rounded),
                Window::new((0, 70), (30, 30), &[Widget::Room], Border::Rounded),
                Window::new((30, 0), (1, 100), &[Widget::Health], Border::None),
            ],
            kept: Kept::default(),
        };
        let placed = layout.placed((150, 60));
        assert_eq!(placed[0].right(), placed[1].left(), "still touching");
        assert_eq!(placed[1].right(), 150);
        assert_eq!(placed[2].height, 1, "a bar keeps its height");
        assert_eq!(placed[2].y, placed[0].bottom(), "under the story still");
    }

    /// A layout goes to its file in Vellum's format and comes back as it
    /// was: Vellum's kinds for what Vellum has, Hydra's own for the rest, a
    /// window of an unknown kind written back unread.
    #[test]
    fn a_layout_reads_back_as_written() {
        let mut layout = Layout::default_for((100, 30));
        layout.windows.push(Window::new(
            (0, 0),
            (5, 20),
            &[Widget::Travel],
            Border::Rounded,
        ));
        layout.windows.push(Window::new(
            (5, 0),
            (5, 20),
            &[Widget::Story, Widget::Stream("thoughts".to_owned())],
            Border::Plain,
        ));
        layout.kept.unknown_windows.push(
            toml::from_str::<toml::Value>("widget_type = \"hologram\"\nname = \"future\"")
                .expect("a window"),
        );
        let text = layout.to_toml();
        assert!(text.contains("widget_type = \"hydra\""), "{text}");
        assert!(text.contains("widget_type = \"tabbedtext\""), "{text}");
        assert!(text.contains("hologram"), "{text}");
        assert_eq!(Layout::parse(&text), Ok(layout));
    }

    /// A Vellum layout reads as it is, each window its kind, a hand by its
    /// name when it does not say which.
    #[test]
    fn a_vellum_layout_reads_as_it_is() {
        let text = r#"
terminal_width = 80
terminal_height = 24

[[windows]]
widget_type = "hand"
name = "left"
row = 0
col = 0
rows = 1
cols = 20
title_position = "top-right"
border_sides = ["left", "right"]

[[windows]]
widget_type = "progress"
name = "health"
id = "health"
row = 1
col = 0
rows = 1
cols = 20
"#;
        let layout = Layout::parse(text).expect("reads");
        assert_eq!(layout.windows[0].tabs, [Widget::LeftHand]);
        assert_eq!(layout.windows[0].base().title_position, "top-right");
        assert!(!layout.windows[0].base().border_sides.top);
        assert_eq!(layout.windows[1].tabs, [Widget::Health]);
    }

    /// A layout in the form Hydra wrote before reads, each window kept.
    #[test]
    fn an_earlier_layout_reads() {
        let text = r#"
cols = 100
rows = 30

[[window]]
row = 0
col = 0
rows = 20
cols = 70
tabs = ["story", { stream = "thoughts" }]
showing = 1

[[window]]
row = 0
col = 70
rows = 1
cols = 30
tabs = ["health"]
border = "none"
"#;
        let layout = Layout::parse(text).expect("reads");
        assert_eq!(layout.windows[0].tabs.len(), 2);
        assert_eq!(layout.windows[0].showing, 1);
        assert_eq!(layout.windows[1].tabs, [Widget::Health]);
        assert_eq!(layout.windows[1].border(), Border::None);
        assert!(
            layout.to_toml().contains("widget_type = \"progress\""),
            "written in Vellum's form"
        );
    }

    /// A name kept is a file name anywhere.
    #[test]
    fn a_kept_name_is_a_plain_file_name() {
        let path = named_path(Path::new("data"), "Hunting: Wide!");
        assert_eq!(
            path.file_name().and_then(|name| name.to_str()),
            Some("hunting--wide.toml")
        );
    }
}
