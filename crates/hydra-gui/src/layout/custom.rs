//! A custom window's inside: its widgets held bare, each in a cell -- a
//! free rect, kept from the inside's top left -- the play window's own model
//! one level down.
//!
//! When the window is resized its cells follow: across, each scales with the
//! inside's width, so a row of bars stays as wide as the window and two
//! clocks side by side stay halves; down, a cell on the bottom edge keeps to
//! it, so the last list takes the new room and a line stays a line. That is
//! the one anchor a custom window needs; no graph of anchors is solved per
//! frame.

use egui::{Pos2, Rect, Vec2, pos2};
use serde::{Deserialize, Serialize};

use super::{Holds, Layout, Placed, kept, rect};
use crate::widget::LINE;

/// How near the bottom edge a cell's bottom must be to keep to it.
const TOUCHING: f32 = 0.5;

/// The least a tab that shares the strip is given, when the widths given
/// the others leave it less: every tab is then narrowed alike.
const SHARING: f32 = 40.0;

/// The smallest a cell becomes, when its window shrinks or it is resized.
pub(crate) const SMALLEST: Vec2 = Vec2::new(20.0, LINE);

/// A custom window: its title, and its widgets in cells.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Custom {
    /// Its title bar's words.
    pub(crate) title: String,
    /// The inside's size the cells were laid in: width, height.
    inside: [f32; 2],
    /// Its cells, in the order they are drawn.
    pub(crate) cells: Vec<Cell>,
}

/// One place in a custom window: a widget, or a tab stack of several with
/// one showing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Cell {
    /// Its rect from the inside's top left: x, y, width, height.
    rect: [f32; 4],
    /// Its widgets: one, or a tab stack's.
    pub(crate) tabs: Vec<Placed>,
    /// Which of them shows.
    pub(crate) showing: usize,
    /// Which side its tab strip runs along.
    #[serde(default, skip_serializing_if = "Bar::is_top")]
    pub(crate) bar: Bar,
    /// How its tabs are drawn; `None`, as the theme says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) look: Option<hydra_ui::theme::TabStyle>,
    /// How tall each of its tabs is, in points; `None`, the theme's title
    /// bars' height.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) tab_height: Option<u8>,
}

/// Which side of a cell its tab strip runs along.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Bar {
    #[default]
    Top,
    Bottom,
    Left,
    Right,
}

/// How wide a strip down a side is, at most: a third of the cell when that
/// is less.
const SIDE_STRIP: f32 = 96.0;

impl Bar {
    pub(crate) const ALL: [Bar; 4] = [Bar::Top, Bar::Bottom, Bar::Left, Bar::Right];

    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's skip_serializing_if hands a reference"
    )]
    fn is_top(&self) -> bool {
        *self == Bar::Top
    }

    /// Down a side: the tabs run top to bottom.
    pub(crate) const fn vertical(self) -> bool {
        matches!(self, Bar::Left | Bar::Right)
    }

    /// Its key on a page.
    pub(crate) const fn key(self) -> &'static str {
        match self {
            Bar::Top => "top",
            Bar::Bottom => "bottom",
            Bar::Left => "left",
            Bar::Right => "right",
        }
    }

    /// What a player calls it.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Bar::Top => "Top",
            Bar::Bottom => "Bottom",
            Bar::Left => "Left",
            Bar::Right => "Right",
        }
    }

    /// The side `key` names.
    pub(crate) fn of_key(key: &str) -> Option<Bar> {
        Bar::ALL.into_iter().find(|bar| bar.key() == key.trim())
    }
}

impl Custom {
    /// An empty custom window titled `title`, whose inside is `inside`
    /// across.
    pub(crate) fn empty(title: &str, inside: Vec2) -> Self {
        Self {
            title: title.to_owned(),
            inside: [inside.x, inside.y],
            cells: Vec::new(),
        }
    }

    /// Take widget `placed` out: its cell goes, or, when the cell is a tab
    /// stack of others too, its tab.
    pub(crate) fn take(&mut self, placed: u32) -> Option<Placed> {
        let at = self
            .cells
            .iter()
            .position(|cell| cell.tabs.iter().any(|tab| tab.id == placed))?;
        let cell = &mut self.cells[at];
        let tab = cell.tabs.iter().position(|tab| tab.id == placed)?;
        let taken = cell.tabs.remove(tab);
        if cell.tabs.is_empty() {
            self.cells.remove(at);
        } else {
            cell.showing = cell.showing.min(cell.tabs.len() - 1);
        }
        Some(taken)
    }

    /// A custom window titled `title` of one cell filling its inside, `inside`
    /// across: a tab stack of `tabs`, `showing` the one shown.
    pub(crate) fn stack(title: &str, tabs: Vec<Placed>, showing: usize, inside: Vec2) -> Self {
        Self {
            title: title.to_owned(),
            inside: [inside.x, inside.y],
            cells: vec![Cell {
                rect: kept(Rect::from_min_size(Pos2::ZERO, inside)),
                tabs,
                showing,
                bar: Bar::default(),
                look: None,
                tab_height: None,
            }],
        }
    }

    /// Take out the whole cell showing or stacking widget `placed`.
    pub(crate) fn take_cell(&mut self, placed: u32) -> Option<Cell> {
        let at = self
            .cells
            .iter()
            .position(|cell| cell.tabs.iter().any(|tab| tab.id == placed))?;
        Some(self.cells.remove(at))
    }

    /// The cell whose stacking middle is at `at`, from the inside's top left
    /// (`stacks_at`): the one drawn last, on top, where cells overlap.
    pub(crate) fn stack_at(&self, at: Pos2) -> Option<usize> {
        self.cells
            .iter()
            .rposition(|cell| stacks_at(cell.rect(), at))
    }

    /// `tabs`, `showing` the one shown, let go at `at` inside: onto the
    /// middle of a cell, whose tab stack they join, or else in a cell of
    /// their own with its corner there, as big as the one shown asks and the
    /// inside allows, and kept inside.
    pub(crate) fn land(&mut self, tabs: Vec<Placed>, showing: usize, at: Pos2) {
        if let Some(onto) = self.stack_at(at)
            && stack_together(&tabs)
            && self.cells[onto].stacks()
        {
            self.cells[onto].tabs.extend(tabs);
            return;
        }
        let Some(shown) = tabs.get(showing).or_else(|| tabs.first()) else {
            return;
        };
        let inside = Vec2::new(self.inside[0], self.inside[1]);
        let strip = if tabs.len() > 1 { LINE } else { 0.0 };
        let size = (shown.widget.size() + Vec2::new(0.0, strip))
            .min(inside)
            .max(SMALLEST);
        let furthest = (inside - size).max(Vec2::ZERO).to_pos2();
        self.cells.push(Cell {
            rect: kept(Rect::from_min_size(at.clamp(Pos2::ZERO, furthest), size)),
            tabs,
            showing,
            bar: Bar::default(),
            look: None,
            tab_height: None,
        });
    }

    /// `from` -- a tab, or a whole cell -- taken out and joined to the tab
    /// stack of the cell holding widget `into`. Nothing moves when that is
    /// where it already is.
    pub(crate) fn stack_onto(&mut self, from: super::Taking, into: u32) {
        let holding = |cell: &Cell, placed: u32| cell.tabs.iter().any(|tab| tab.id == placed);
        // Only streams stack: neither side may hold anything else.
        let (super::Taking::Tab(moving) | super::Taking::Cell(moving)) = from;
        let stacks = self.cells.iter().all(|cell| {
            !(holding(cell, moving) || holding(cell, into))
                || match from {
                    super::Taking::Tab(_) if holding(cell, moving) && !holding(cell, into) => cell
                        .tabs
                        .iter()
                        .find(|tab| tab.id == moving)
                        .is_some_and(|tab| tab.widget.stacks()),
                    _ => cell.stacks(),
                }
        });
        if !stacks {
            return;
        }
        let already = match from {
            super::Taking::Tab(placed) | super::Taking::Cell(placed) => self
                .cells
                .iter()
                .any(|cell| holding(cell, placed) && holding(cell, into)),
        };
        if already {
            return;
        }
        let tabs = match from {
            super::Taking::Tab(placed) => self.take(placed).map(|tab| vec![tab]),
            super::Taking::Cell(placed) => self.take_cell(placed).map(|cell| cell.tabs),
        };
        if let (Some(tabs), Some(cell)) =
            (tabs, self.cells.iter_mut().find(|cell| holding(cell, into)))
        {
            cell.tabs.extend(tabs);
        }
    }

    /// A custom window titled `title` whose inside is `inside` across, its
    /// widgets in `rows`: a row's widgets side by side, sharing its width, as
    /// tall as its tallest asks, and the last row down to the bottom. When
    /// the rows ask more than the inside has, those taller than a line share
    /// what the one-line rows leave.
    pub(crate) fn rows(title: &str, rows: Vec<Vec<Placed>>, inside: Vec2) -> Self {
        let asked: Vec<f32> = rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|placed| placed.widget.size().y)
                    .fold(LINE, f32::max)
            })
            .collect();
        let total: f32 = asked.iter().sum();
        let heights: Vec<f32> = if total <= inside.y {
            asked
        } else {
            let lines: f32 = asked.iter().filter(|height| **height <= LINE).sum();
            let tall = asked.iter().filter(|height| **height > LINE).count();
            let share = (inside.y - lines) / f32::from(u16::try_from(tall.max(1)).unwrap_or(1));
            asked
                .iter()
                .map(|height| {
                    if *height <= LINE {
                        *height
                    } else {
                        share.max(LINE)
                    }
                })
                .collect()
        };
        let count = rows.len();
        let mut cells = Vec::new();
        let mut y = 0.0;
        for (at, (row, height)) in rows.into_iter().zip(heights).enumerate() {
            let height = if at + 1 == count {
                (inside.y - y).max(height)
            } else {
                height
            };
            let width = inside.x / f32::from(u16::try_from(row.len().max(1)).unwrap_or(1));
            let mut x = 0.0;
            for placed in row {
                cells.push(Cell {
                    rect: kept(Rect::from_min_size(pos2(x, y), Vec2::new(width, height))),
                    tabs: vec![placed],
                    showing: 0,
                    bar: Bar::default(),
                    look: None,
                    tab_height: None,
                });
                x += width;
            }
            y += height;
        }
        Self {
            title: title.to_owned(),
            inside: [inside.x, inside.y],
            cells,
        }
    }

    /// The inside's size its cells were last kept to.
    pub(crate) fn inside(&self) -> Vec2 {
        Vec2::new(self.inside[0], self.inside[1])
    }

    /// An inside now `inside`, its cells left their size: a window resized
    /// while arranging.
    pub(crate) fn keep(&mut self, inside: Vec2) {
        self.inside = [inside.x, inside.y];
    }

    /// Keep the cells to an inside now `inside` across, as the module says:
    /// scaled across, the bottom row kept to the bottom. Whether anything
    /// moved.
    pub(crate) fn fit(&mut self, inside: Vec2) -> bool {
        let [width, height] = self.inside;
        if (inside.x - width).abs() < TOUCHING && (inside.y - height).abs() < TOUCHING {
            return false;
        }
        let across = if width > 0.0 { inside.x / width } else { 1.0 };
        for cell in &mut self.cells {
            let mut at = cell.rect();
            at.min.x *= across;
            at.max.x = (at.max.x * across).max(at.min.x + SMALLEST.x);
            if at.max.y >= height - TOUCHING {
                at.max.y = inside.y.max(at.min.y + SMALLEST.y);
            }
            cell.rect = kept(at);
        }
        self.inside = [inside.x, inside.y];
        true
    }
}

impl Cell {
    /// Where it sits, from the inside's top left.
    pub(crate) fn rect(&self) -> Rect {
        rect(self.rect)
    }

    /// Whether every widget it holds may be a tab of a stack.
    pub(crate) fn stacks(&self) -> bool {
        stack_together(&self.tabs)
    }

    /// Tab `at` moved to `to` along the strip; the tab showing stays the
    /// one showing. Whether anything moved.
    pub(crate) fn move_tab(&mut self, at: usize, to: usize) -> bool {
        if at == to || at >= self.tabs.len() || to >= self.tabs.len() {
            return false;
        }
        let showing = self.tabs.get(self.showing).map(|tab| tab.id);
        let tab = self.tabs.remove(at);
        self.tabs.insert(to, tab);
        if let Some(showing) = showing {
            self.showing = self
                .tabs
                .iter()
                .position(|tab| tab.id == showing)
                .unwrap_or(0);
        }
        true
    }

    /// Put it at `at`, from the inside's top left.
    pub(crate) fn set(&mut self, at: Rect) {
        self.rect = kept(at);
    }

    /// The widget showing: the only one, or the tab chosen.
    pub(crate) fn shown(&self) -> Option<&Placed> {
        self.tabs.get(self.showing).or_else(|| self.tabs.first())
    }
}

/// Whether every one of `tabs` may be a tab of a stack.
pub(crate) fn stack_together(tabs: &[Placed]) -> bool {
    tabs.iter().all(|tab| tab.widget.stacks())
}

/// Where a tab is moved along its strip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shift {
    Left,
    Right,
    Front,
}

/// Which of the tab rects `tabs` (of `tabs_and_body`) the pointer at `at`
/// is over, along the strip alone (`vertical`, down a side): a tab dragged
/// along the strip is still over it a little off it.
pub(crate) fn tab_at(tabs: &[Rect], at: Pos2, vertical: bool) -> Option<usize> {
    let along = |rect: &Rect| {
        if vertical {
            rect.y_range().contains(at.y)
        } else {
            rect.x_range().contains(at.x)
        }
    };
    let past = |rect: &Rect| {
        if vertical {
            at.y >= rect.min.y
        } else {
            at.x >= rect.min.x
        }
    };
    tabs.iter()
        .position(along)
        .or_else(|| (!tabs.is_empty() && past(&tabs[0])).then_some(tabs.len() - 1))
}

/// Whether something let go at `at` stacks onto a cell at `rect`: over the
/// middle half of its width. Anywhere else over it, a cell is moved or
/// placed there instead, so a full custom window can still be rearranged.
pub(crate) fn stacks_at(rect: Rect, at: Pos2) -> bool {
    rect.shrink2(Vec2::new(rect.width() / 4.0, 0.0))
        .contains(at)
}

/// A cell drawn at `at` holding a tab of each of `widths`: a rect for each
/// tab, when it is a tab stack, in a strip along the side `bar` says -- one
/// line tall across the top or bottom, the tabs side by side, each as wide
/// as its width or sharing what is left ([`across`]); or down the left or
/// right, the tabs one under another, each a line tall -- and the rest,
/// which the widget shown fills.
pub(crate) fn tabs_and_body(
    at: Rect,
    widths: &[Option<f32>],
    height: f32,
    bar: Bar,
) -> (Vec<Rect>, Rect) {
    let tabs = widths.len();
    if tabs < 2 {
        return (Vec::new(), at);
    }
    let (strip, body) = match bar {
        Bar::Top => at.split_top_bottom_at_y(at.min.y + height),
        Bar::Bottom => {
            let (body, strip) = at.split_top_bottom_at_y(at.max.y - height);
            (strip, body)
        }
        Bar::Left => at.split_left_right_at_x(at.min.x + SIDE_STRIP.min(at.width() / 3.0)),
        Bar::Right => {
            let (body, strip) =
                at.split_left_right_at_x(at.max.x - SIDE_STRIP.min(at.width() / 3.0));
            (strip, body)
        }
    };
    let rects = if bar.vertical() {
        (0..tabs)
            .map(|n| {
                let y = strip.min.y + height * f32::from(u16::try_from(n).unwrap_or(u16::MAX));
                Rect::from_min_size(pos2(strip.min.x, y), Vec2::new(strip.width(), height))
            })
            .filter(|tab| tab.max.y <= strip.max.y + 0.5)
            .collect()
    } else {
        across(strip, widths, height)
    };
    (rects, body)
}

/// Tabs side by side along `strip`, `height` tall: each given a width
/// takes it, and those given none share what is left alike. Where that
/// would leave a sharing tab less than [`SHARING`], every tab is narrowed
/// alike to fit, a sharing one as if [`SHARING`] wide.
fn across(strip: Rect, widths: &[Option<f32>], height: f32) -> Vec<Rect> {
    let given: f32 = widths.iter().flatten().sum();
    let sharing = widths.iter().filter(|width| width.is_none()).count();
    let sharing = f32::from(u16::try_from(sharing).unwrap_or(u16::MAX));
    let room = strip.width();
    let (narrowed, share) = if given + sharing * SHARING > room {
        let wanted = given + sharing * SHARING;
        (room / wanted, SHARING * room / wanted)
    } else if sharing > 0.0 {
        (1.0, (room - given) / sharing)
    } else {
        (1.0, 0.0)
    };
    let mut x = strip.min.x;
    widths
        .iter()
        .map(|width| {
            let wide = width.map_or(share, |width| width * narrowed);
            let tab = Rect::from_min_size(pos2(x, strip.min.y), Vec2::new(wide, height));
            x += wide;
            tab
        })
        .collect()
}
/// Every widget placed in a layout, and its tabs turned.
impl Layout {
    /// Every widget showing, in the order the windows are drawn: a
    /// standalone one, and the tab showing in each cell.
    pub(crate) fn showing(&self) -> Vec<u32> {
        self.holders
            .iter()
            .flat_map(|holder| match &holder.holds {
                Holds::One(placed) => vec![placed.id],
                Holds::Custom(custom) => custom
                    .cells
                    .iter()
                    .filter_map(|cell| cell.shown().map(|placed| placed.id))
                    .collect(),
            })
            .collect()
    }

    /// The cell whose tabs hold widget `placed`, and where in them it is.
    fn cell_of(&mut self, placed: u32) -> Option<(&mut Cell, usize)> {
        self.holders
            .iter_mut()
            .filter_map(|holder| match &mut holder.holds {
                Holds::Custom(custom) => Some(custom),
                Holds::One(_) => None,
            })
            .flat_map(|custom| custom.cells.iter_mut())
            .find_map(|cell| {
                let at = cell.tabs.iter().position(|tab| tab.id == placed)?;
                Some((cell, at))
            })
    }

    /// The tab after widget `placed` in its stack shown, or the one before
    /// (`forward` or not), round from the last to the first: which shows
    /// now. `None` for a widget in no custom window.
    pub(crate) fn turn_tab(&mut self, placed: u32, forward: bool) -> Option<u32> {
        let (cell, at) = self.cell_of(placed)?;
        let tabs = cell.tabs.len();
        cell.showing = if forward {
            (at + 1) % tabs
        } else {
            (at + tabs - 1) % tabs
        };
        cell.shown().map(|shown| shown.id)
    }

    /// Show the tab that is widget `placed`; whether it is one.
    pub(crate) fn show_tab(&mut self, placed: u32) -> bool {
        let Some((cell, at)) = self.cell_of(placed) else {
            return false;
        };
        cell.showing = at;
        true
    }

    /// Tab `placed` moved along its strip: one left, one right, or to the
    /// front. The tab showing stays the one showing. Whether it moved.
    pub(crate) fn move_tab(&mut self, placed: u32, shift: Shift) -> bool {
        let Some((cell, at)) = self.cell_of(placed) else {
            return false;
        };
        let to = match shift {
            Shift::Left => at.checked_sub(1),
            Shift::Right => (at + 1 < cell.tabs.len()).then_some(at + 1),
            Shift::Front => (at != 0).then_some(0),
        };
        to.is_some_and(|to| cell.move_tab(at, to))
    }

    /// The cell holding tab `placed`, in whichever custom window; `None`
    /// for a widget in no cell.
    fn cell_holding(&self, placed: u32) -> Option<&Cell> {
        self.holders
            .iter()
            .filter_map(|holder| match &holder.holds {
                Holds::Custom(custom) => Some(custom),
                Holds::One(_) => None,
            })
            .flat_map(|custom| custom.cells.iter())
            .find(|cell| cell.tabs.iter().any(|tab| tab.id == placed))
    }

    /// Which side the strip of the cell holding tab `placed` runs along;
    /// `None` for a widget in no cell.
    pub(crate) fn tab_bar(&self, placed: u32) -> Option<Bar> {
        self.cell_holding(placed).map(|cell| cell.bar)
    }

    /// How the tabs of the cell holding tab `placed` are drawn, when the
    /// cell says; `None` as the theme says, or for a widget in no cell.
    pub(crate) fn tab_look(&self, placed: u32) -> Option<hydra_ui::theme::TabStyle> {
        self.cell_holding(placed).and_then(|cell| cell.look)
    }

    /// How tall the tabs of the cell holding tab `placed` are, when the cell
    /// says; `None` the theme's, or for a widget in no cell.
    pub(crate) fn tab_height(&self, placed: u32) -> Option<u8> {
        self.cell_holding(placed).and_then(|cell| cell.tab_height)
    }

    /// The tabs of the cell holding tab `placed` `height` tall, or the
    /// theme's for none. Whether there was such a cell.
    pub(crate) fn set_tab_height(&mut self, placed: u32, height: Option<u8>) -> bool {
        match self.cell_of(placed) {
            Some((cell, _)) => {
                cell.tab_height = height;
                true
            }
            None => false,
        }
    }

    /// The tabs of the cell holding tab `placed` drawn as `look`, or as the
    /// theme says for none. Whether there was such a cell.
    pub(crate) fn set_tab_look(
        &mut self,
        placed: u32,
        look: Option<hydra_ui::theme::TabStyle>,
    ) -> bool {
        match self.cell_of(placed) {
            Some((cell, _)) => {
                cell.look = look;
                true
            }
            None => false,
        }
    }

    /// The strip of the cell holding tab `placed` along `bar`. Whether
    /// there was such a cell.
    pub(crate) fn set_tab_bar(&mut self, placed: u32, bar: Bar) -> bool {
        match self.cell_of(placed) {
            Some((cell, _)) => {
                cell.bar = bar;
                true
            }
            None => false,
        }
    }

    /// Every widget placed here, standalone or in a custom window, showing
    /// or a tab behind another.
    pub(crate) fn placed(&self) -> Vec<&Placed> {
        self.holders
            .iter()
            .flat_map(|holder| holder.holds.placed())
            .collect()
    }
}

impl Holds {
    /// Every widget this holds: the one, or each cell's tabs in turn.
    pub(crate) fn placed(&self) -> Box<dyn Iterator<Item = &Placed> + '_> {
        match self {
            Self::One(placed) => Box::new(std::iter::once(placed)),
            Self::Custom(custom) => Box::new(custom.cells.iter().flat_map(|cell| cell.tabs.iter())),
        }
    }

    /// A custom window's title; a standalone window has its widget's.
    pub(crate) fn title(&self) -> Option<&str> {
        match self {
            Self::One(_) => None,
            Self::Custom(custom) => Some(custom.title.as_str()),
        }
    }
}
