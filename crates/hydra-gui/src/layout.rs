//! A play window's layout: the windows it holds -- a
//! standalone window around one widget, or a custom window of several held
//! bare -- where each sits, and the grid their edges snap to. It is kept by
//! the character's name, since a `SessionId` starts again at 0 every run
//! and a name does not.
//!
//! The model is free rects, with the grid as a snap target and its pitch
//! adjustable rather than fixed. A window's rect is kept from the play
//! area's top left, so a
//! play window moved across the screen keeps its layout; a custom window's
//! cells are kept from its inside's top left (`custom.rs`).
//!
//! The layout remembers the play area it was arranged for. Drawn in a play
//! window of another size, its windows are drawn at the share of their kept
//! size that the area is of the arranged one, so windows that tiled it
//! still tile it and none overlaps; what is kept is not changed, and the
//! window sized back shows the layout as it was. A press on a window drawn
//! so makes the size now the arranged one.
//!
//! Every window and every placed widget has an id of its own, given when it
//! is placed and never derived from what it shows, so two of
//! one kind can live side by side.

mod custom;
mod drawers;
mod kept;
mod moves;
mod preset;

use std::collections::BTreeMap;

use egui::{Rect, Vec2, pos2};
use serde::{Deserialize, Serialize};

use crate::widget::Widget;
pub(crate) use custom::{
    CellRect, CustomGeometry, SMALLEST as SMALLEST_CELL, Shift, stacks_at, tab_at, tabs_and_body,
};
pub(crate) use drawers::{CLEAR, Drawer, Drawers, Mode, THINNEST, Zone, Zones};
pub(crate) use hydra_board::card::{Bar, Cell, Custom, Placed};
#[cfg(test)]
use kept::file;
pub(crate) use kept::file as character_file;
pub(crate) use kept::named_layouts;
pub(crate) use moves::Taking;
pub(crate) use preset::{Library, Preset};

/// The smallest a window can be made.
pub(crate) const SMALLEST: Vec2 = Vec2::new(120.0, 60.0);

/// The highest layer a window may be on.
pub(crate) const LAYERS: u8 = 99;

/// Whether a window's layer is the ground, 0, left out of its file.
#[allow(clippy::trivially_copy_pass_by_ref)]
fn on_the_ground(layer: &u8) -> bool {
    *layer == 0
}

/// The grid a new layout starts with, in points.
pub(crate) const GRID: f32 = 10.0;

/// How a layout's arranging is drawn: the grid's pitch, how strongly its
/// lines show while a window or cell is dragged, and how much the wash over
/// a custom window's cells hides while it is arranged. The strengths are
/// percentages, 0 to 100.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Guides {
    /// The grid's pitch in points; 0 for none.
    pub(crate) grid: f32,
    /// The grid lines' opacity, in percent.
    pub(crate) lines: f32,
    /// The arranging wash's opacity, in percent.
    pub(crate) veil: f32,
}

impl Default for Guides {
    fn default() -> Self {
        Self {
            grid: GRID,
            lines: LINES,
            veil: VEIL,
        }
    }
}

/// How strongly the grid lines show, in percent, until the player chooses.
const LINES: f32 = 7.0;
/// How much the arranging wash hides, in percent, until the player chooses.
const VEIL: f32 = 67.0;
fn grid_lines() -> f32 {
    LINES
}
fn veil() -> f32 {
    VEIL
}

/// What a window's frame and title bar take from its rect, as measured in a
/// rendered play window: near enough for a first layout, since a custom
/// window's cells are kept to its real inside when it is first drawn
/// (`Custom::fit`).
const CHROME: Vec2 = Vec2::new(12.0, 44.0);

/// The version of the layout file this build writes and reads. A file of
/// version 1 is not read, and a fitted layout takes its place.
const VERSION: u32 = 2;

/// What a play window holds, and where.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Layout {
    /// This file's shape; a file of another is not read.
    version: u32,
    /// The grid's pitch in points; 0 for none.
    pub(crate) grid: f32,
    /// The grid lines' opacity while something is dragged, in percent.
    #[serde(default = "grid_lines")]
    pub(crate) grid_lines: f32,
    /// The wash over a custom window's cells while it is arranged, in
    /// percent: lower to see what the cells hold while aligning them.
    #[serde(default = "veil")]
    pub(crate) veil: f32,
    /// The id the next window or widget placed is given.
    next: u32,
    /// Its windows, in the order they are drawn.
    pub(crate) holders: Vec<Holder>,
    /// The character each widget follows, by the widget's id, when it is
    /// not its window's: chosen only in the Advanced place. A widget not
    /// here follows its window's character.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) follows: BTreeMap<u32, String>,
    /// How each bar widget draws its bar, by the widget's id, when the
    /// player picked it from its right-click menu. A bar not here draws as
    /// its kind says.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) looks: BTreeMap<u32, crate::bar::Look>,
    /// Its windows stay where they are: none is dragged or resized. A lock
    /// the player toggles.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) locked: bool,
    /// Its title bar: the system's or Hydra's own, and what it shows.
    #[serde(default)]
    pub(crate) title: crate::play::titlebar::TitleBar,
    /// Which parts each Room widget shows, by the widget's id, when the
    /// player chose on its page; one not here shows them all, joined.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) rooms: BTreeMap<u32, crate::widget::RoomParts>,
    /// How each story or stream widget draws its lines, by the widget's id,
    /// when the player chose on its page.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) lines: BTreeMap<u32, crate::widget::Lines>,
    /// The spell circles' colours the effect lists wear, when the player
    /// chose them; none, Hydra's palette (`hydra_ui::effects`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) circles: Option<hydra_ui::effects::Circles>,
    /// The indicator style every game indicator wears, its folder: each
    /// indicator's picture in it by name, drawn as its page says while off.
    /// An indicator with an icon of its own keeps it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) indicator_style: Option<String>,
    /// What every indicator follows where its own page leaves it unset: an
    /// icon's size, and hidden, faded and grey while off.
    #[serde(
        default,
        skip_serializing_if = "crate::widget::EveryIndicator::is_plain"
    )]
    pub(crate) every_indicator: crate::widget::EveryIndicator,
    /// What every effects window follows where its own page leaves it
    /// unset: how its rows are drawn, and its text's font and size.
    #[serde(
        default,
        skip_serializing_if = "crate::widget::effects::EveryEffects::is_plain"
    )]
    pub(crate) every_effects: crate::widget::effects::EveryEffects,
    /// How large its play window draws everything, this character's own;
    /// none, Hydra's zoom. Read by `Play::zoom`, held in Hydra's bounds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) zoom: Option<f32>,
    /// Each Injuries widget's picture, by the widget's id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) dolls: BTreeMap<u32, crate::widget::doll::DollLook>,
    /// Each Uberbar widget's rows, by the widget's id, when the player chose
    /// on its page.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) uberbars: BTreeMap<u32, hydra_board::uberbar::UberbarLook>,
    /// Each of a widget's rows' looks, by the widget's id, for a widget of
    /// several rows, when the player chose on its page.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) row_looks: BTreeMap<u32, hydra_board::rows::RowLooks>,
    /// Each Enhancive timers widget's look, by the widget's id, when the
    /// player chose on its page.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) enhancive_timers: BTreeMap<u32, hydra_board::enhancive_timers::EnhanciveTimersLook>,
    /// Each Aim widget's look, by the widget's id, when the player chose
    /// on its page.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) aims: BTreeMap<u32, crate::widget::aim::AimLook>,
    /// The label each hand, spell hand or reserve widget draws, by the
    /// widget's id, when the player wrote one.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) labels: BTreeMap<u32, crate::widget::labels::LabelLook>,
    /// Each tab's own, by the widget's id: its title, whether it is quiet,
    /// its unread mark and colours (`crate::widget::tab`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) tabs: BTreeMap<u32, crate::widget::tab::TabLook>,
    /// Each Targets or Players widget's own, by the widget's id: its arm
    /// count, its group marks.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) rosters: BTreeMap<u32, crate::widget::roster::RosterLook>,
    /// How each room list (creatures, objects, players) lays out its
    /// names, by the widget's id, when the player chose on its page.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) lists: BTreeMap<u32, crate::widget::Listing>,
    /// Each Quick widget's own links and page picked, by id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) quicks: BTreeMap<u32, hydra_ui::quick::QuickLook>,
    /// Each Hotbar widget's bar, by id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) hotbars: BTreeMap<u32, crate::widget::hotbar::HotbarLook>,
    /// Each Timers panel's lists, by id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) timers: BTreeMap<u32, crate::widget::effects::TimersLook>,
    /// Each effect list's own rows -- spells by number or name, the bars'
    /// height and gap -- by id, over every effects window's.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) effects: BTreeMap<u32, crate::widget::effects::OwnRows>,
    /// Each Chip widget's chip, by id: what it gathers and how it looks.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) chips: BTreeMap<u32, hydra_board::chips::Chip>,
    /// Each minimap's zooms and maps next door, by id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) minimaps: BTreeMap<u32, crate::widget::minimap::MinimapLook>,
    /// Each indicator widget's look, by id: a pill or an icon, hidden while
    /// off or not.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) indicators: BTreeMap<u32, crate::widget::IndicatorLook>,
    /// Each custom indicator's name, rule and look, by id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) customs: BTreeMap<u32, crate::widget::custom_indicator::CustomIndicator>,
    /// Each Compass widget's picture, words or a set, by id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) compasses: BTreeMap<u32, crate::compass_art::CompassLook>,
    /// A font or size of a widget's own, by id, over its kind's in the
    /// theme: chosen on its page.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) faces: BTreeMap<u32, hydra_ui::theme::Face>,
    /// Each widget's own colours, by the widget's id: its words, the
    /// ground behind it, a border; chosen on its page.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) colours: BTreeMap<u32, hydra_board::colours::Colours>,
    /// Its four drawers (`drawers.rs`).
    #[serde(default, skip_serializing_if = "Drawers::is_default")]
    pub(crate) drawers: Drawers,
    /// The play area it was arranged for, across and down: its windows are
    /// drawn at the share of their kept size the area now is of it. `None`
    /// in a file written before this was kept: the area it is first drawn
    /// in then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    arranged: Option<[f32; 2]>,
}

/// One window in a play window: a standalone window or a custom window.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Holder {
    /// Its own id.
    pub(crate) id: u32,
    /// The main area or the drawer it lives in.
    #[serde(default, skip_serializing_if = "Zone::is_main")]
    pub(crate) zone: Zone,
    /// Its rect from its zone's top left: x, y, width, height.
    rect: [f32; 4],
    /// What it holds.
    pub(crate) holds: Holds,
    /// Its title is hidden, except while the play
    /// window is arranged, when every window shows what it is. The
    /// window's own choice, not its widget's: its widgets draw the same in
    /// it either way.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) untitled: bool,
    /// How solid it is, 0 to 1: at 0 it has no frame, background or title,
    /// only its widgets drawn, and a click goes through it to what is
    /// under it. `None`, solid. While the play window is arranged every
    /// window is drawn whole, so a clear one can be found and moved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) background: Option<f32>,
    /// Its layer, 0 to [`LAYERS`] (`crate::play::stacking`): a higher
    /// layer always above a lower, and above 0 above the drawers' windows
    /// too; within a layer the last clicked on top. Read by
    /// [`Holder::layer`].
    #[serde(default, skip_serializing_if = "on_the_ground")]
    layer: u8,
    /// Kept above the others, as a layout said before windows had layers:
    /// read as layer 1, and written back as it was read until a layer is
    /// set, so a layout saved meanwhile keeps it.
    #[serde(default, rename = "on_top", skip_serializing_if = "std::ops::Not::not")]
    was_on_top: bool,
    /// Its title's colour, red, green and blue; none, the theme's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) title_color: Option<[u8; 3]>,
    /// Its title's size, in points; none, the theme's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) title_size: Option<f32>,
}

impl Holder {
    /// How solid it is drawn: `background`, held to 0 to 1; whole while
    /// the play window is `arranging`.
    /// Whether it is drawn with its title: unless the player hid it or it
    /// is clear. A title hidden stays hidden while the play window is
    /// `arranging`, so the window keeps its size between the two: it is
    /// dragged from anywhere, and its name is on its menu. A clear window
    /// is drawn whole while arranging, title and all, so it can be found.
    pub(crate) fn shows_title(&self, arranging: bool) -> bool {
        !self.untitled && self.solidity(arranging) > 0.0
    }

    pub(crate) fn solidity(&self, arranging: bool) -> f32 {
        match self.background {
            Some(background) if !arranging && background.is_finite() => background.clamp(0.0, 1.0),
            _ => 1.0,
        }
    }
}

/// What a window holds: chrome follows from it, never from
/// a setting of the widget's.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Holds {
    /// One widget, framed and titled: a standalone window.
    One(Placed),
    /// Widgets held bare, with one frame for all: a custom window.
    Custom(Custom),
}

impl Holder {
    /// Its title bar's words: its widget's name, or the custom window's own:
    /// for a test, which finds a window as a player does. The play window
    /// adds whose it is to a widget following another character
    /// (`play/draw.rs`, `title`).
    #[cfg(test)]
    pub(crate) fn title(&self) -> std::borrow::Cow<'_, str> {
        match &self.holds {
            Holds::One(placed) => placed.widget.name(),
            Holds::Custom(custom) => std::borrow::Cow::Borrowed(&custom.title),
        }
    }

    /// Where it sits, from its zone's top left: the play area's, for a
    /// window in the main area while no drawer pushes it.
    pub(crate) fn rect(&self) -> Rect {
        rect(self.rect)
    }

    /// Put it at `at`.
    pub(crate) fn set(&mut self, at: Rect) {
        self.rect = kept(at);
    }
}

impl Layout {
    /// How its arranging is drawn.
    pub(crate) fn guides(&self) -> Guides {
        Guides {
            grid: self.grid,
            lines: self.grid_lines,
            veil: self.veil,
        }
    }

    /// How its arranging is to be drawn from now on.
    pub(crate) fn set_guides(&mut self, guides: Guides) {
        self.grid = guides.grid;
        self.grid_lines = guides.lines;
        self.veil = guides.veil;
    }

    /// The first layout, for a play area `area` across: the story on the
    /// left, and down the right the vitals, what the hands hold and the
    /// clocks, the injuries, the room and Hydra's messages, their edges on the
    /// grid. The vitals, the hands and the room are custom windows of single
    /// widgets. The first three
    /// are as tall as what they hold; in a short area they give way, so the
    /// room and Hydra's messages keep the smallest a window can be.
    pub(crate) fn fitted(area: Vec2) -> Self {
        Self::fitted_as(area, false)
    }

    /// The same, but for its Room window: a custom window of the room's
    /// parts, each its own widget, as the default was before the Room
    /// widget; the tests of arranging cells arrange those.
    #[cfg(test)]
    pub(crate) fn with_room_parts(area: Vec2) -> Self {
        Self::fitted_as(area, true)
    }

    /// A layout with no windows yet, arranged for `area`.
    fn empty(area: Vec2) -> Self {
        Self {
            version: VERSION,
            grid: GRID,
            grid_lines: LINES,
            veil: VEIL,
            next: 1,
            holders: Vec::new(),
            follows: BTreeMap::new(),
            looks: BTreeMap::new(),
            locked: false,
            title: crate::play::titlebar::TitleBar::default(),
            rooms: BTreeMap::new(),
            lists: BTreeMap::new(),
            lines: BTreeMap::new(),
            dolls: BTreeMap::new(),
            uberbars: BTreeMap::new(),
            enhancive_timers: BTreeMap::new(),
            row_looks: BTreeMap::new(),
            circles: None,
            indicator_style: None,
            every_indicator: crate::widget::EveryIndicator::default(),
            every_effects: crate::widget::effects::EveryEffects::default(),
            zoom: None,
            aims: BTreeMap::new(),
            labels: BTreeMap::new(),
            tabs: BTreeMap::new(),
            rosters: BTreeMap::new(),
            quicks: BTreeMap::new(),
            hotbars: BTreeMap::new(),
            timers: BTreeMap::new(),
            effects: BTreeMap::new(),
            chips: BTreeMap::new(),
            minimaps: BTreeMap::new(),
            faces: BTreeMap::new(),
            colours: BTreeMap::new(),
            indicators: BTreeMap::new(),
            customs: BTreeMap::new(),
            compasses: BTreeMap::new(),
            drawers: Drawers::default(),
            arranged: Some([area.x, area.y]),
        }
    }

    /// [`Self::fitted`], its Room window the one Room widget, or with
    /// `parts` the room's parts in a custom window.
    fn fitted_as(area: Vec2, parts: bool) -> Self {
        let on_grid = |value: f32| (value / GRID).round() * GRID;
        let split = on_grid(area.x * 0.66).max(SMALLEST.x);
        let side = (area.x - split).max(SMALLEST.x);
        let fixed = [130.0, 110.0, 110.0];
        let left = area.y - 2.0 * SMALLEST.y;
        let scale = (left / fixed.iter().sum::<f32>()).clamp(0.0, 1.0);
        let [vitals, loadout, injuries] = fixed.map(|height| (height * scale).floor());
        let rest = area.y - vitals - loadout - injuries;
        let room = on_grid(rest * 0.6).clamp(SMALLEST.y, (rest - SMALLEST.y).max(SMALLEST.y));
        let hydra = (rest - room).max(SMALLEST.y);
        let mut layout = Self::empty(area);
        let story = layout.place(Widget::Story);
        layout.add(
            Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(split, area.y.max(SMALLEST.y))),
            Holds::One(story),
        );
        let mut y = 0.0;
        let mut next = |height: f32| {
            let at = Rect::from_min_size(pos2(split, y), Vec2::new(side, height));
            y += height;
            at
        };
        let vitals_at = next(vitals);
        layout.custom(
            vitals_at,
            "Vitals",
            &[
                &[Widget::Health],
                &[Widget::Mana],
                &[Widget::Stamina],
                &[Widget::Spirit],
            ],
        );
        let loadout_at = next(loadout);
        layout.custom(
            loadout_at,
            "Loadout",
            &[
                &[Widget::RightHand],
                &[Widget::LeftHand],
                &[Widget::Roundtime, Widget::CastTime],
            ],
        );
        let injuries_at = next(injuries);
        let injuries = layout.place(Widget::Injuries);
        layout.add(injuries_at, Holds::One(injuries));
        let room_at = next(room);
        if parts {
            layout.custom(
                room_at,
                "Room",
                &[
                    &[Widget::RoomTitle],
                    &[Widget::Creatures],
                    &[Widget::Objects],
                    &[Widget::Players],
                    &[Widget::Exits],
                ],
            );
        } else {
            let room = layout.place(Widget::Room);
            layout.add(room_at, Holds::One(room));
        }
        let hydra_at = next(hydra);
        let hydra = layout.place(Widget::Hydra);
        layout.add(hydra_at, Holds::One(hydra));
        layout
    }

    /// `widget`, given an id of its own.
    fn place(&mut self, widget: Widget) -> Placed {
        let id = self.next;
        self.next += 1;
        Placed { id, widget }
    }

    /// A window holding `holds` at `at`, on top of the rest; its id.
    fn add(&mut self, at: Rect, holds: Holds) -> u32 {
        let id = self.next;
        self.next += 1;
        self.holders.push(Holder {
            id,
            zone: Zone::Main,
            rect: kept(at),
            holds,
            untitled: false,
            background: None,
            layer: 0,
            was_on_top: false,
            title_color: None,
            title_size: None,
        });
        id
    }

    /// A custom window titled `title` at `at`, its widgets in `rows`.
    fn custom(&mut self, at: Rect, title: &str, rows: &[&[Widget]]) -> u32 {
        let rows: Vec<Vec<Placed>> = rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|widget| self.place(widget.clone()))
                    .collect()
            })
            .collect();
        let inside = (at.size() - CHROME).max(Vec2::ZERO);
        self.add(at, Holds::Custom(Custom::rows(title, rows, inside.into())))
    }

    /// The window `id`, if it is here.
    pub(crate) fn holder(&self, id: u32) -> Option<&Holder> {
        self.holders.iter().find(|holder| holder.id == id)
    }
}

impl Holder {
    /// Its layer, 0 to [`LAYERS`]: as set, or 1 for a window a layout once
    /// kept above the others.
    pub(crate) fn layer(&self) -> u8 {
        if self.layer == 0 && self.was_on_top {
            1
        } else {
            self.layer
        }
    }

    /// Put it on `layer`, no higher than [`LAYERS`].
    pub(crate) fn set_layer(&mut self, layer: u8) {
        self.layer = layer.min(LAYERS);
        self.was_on_top = false;
    }
}

/// A kept rect as a rect.
fn rect([x, y, width, height]: [f32; 4]) -> Rect {
    Rect::from_min_size(pos2(x, y), Vec2::new(width, height))
}

/// A rect as it is kept: x, y, width, height.
fn kept(at: Rect) -> [f32; 4] {
    [at.min.x, at.min.y, at.width(), at.height()]
}

#[cfg(test)]
mod tests;

impl Layout {
    /// The play area it was arranged for, once known.
    pub(crate) fn arranged(&self) -> Option<Vec2> {
        self.arranged.map(|[x, y]| Vec2::new(x, y))
    }

    /// It is arranged for a play area `area` across, its windows kept as
    /// they are: for a layout from a file that kept no area.
    pub(crate) fn arranged_for(&mut self, area: Vec2) {
        self.arranged = Some([area.x, area.y]);
    }

    /// Make the play area `area` across, which it is drawn in through
    /// `zones`, the one it is arranged for: each main-area window kept
    /// where it is drawn now, so nothing moves, and from now on it is drawn
    /// at its kept size there.
    pub(crate) fn fit_to(&mut self, area: Vec2, zones: &Zones) {
        for holder in &mut self.holders {
            if holder.zone != Zone::Main {
                continue;
            }
            if let Some(drawn) = zones.fit(holder.rect(), Zone::Main) {
                holder.set(zones.unsqueezed_by_drawers(drawn));
            }
        }
        self.arranged = Some([area.x, area.y]);
    }
}
