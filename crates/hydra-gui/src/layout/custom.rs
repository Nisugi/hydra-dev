//! A custom window's inside: its widgets held bare, each in a cell -- a
//! free rect, kept from the inside's top left -- the play window's own model
//! one level down. The model and its file are `hydra_board::card`'s; here it
//! is measured as egui measures, and arranged.
//!
//! When the window is resized its cells follow: across, each scales with the
//! inside's width, so a row of bars stays as wide as the window and two
//! clocks side by side stay halves; down, a cell on the bottom edge keeps to
//! it, so the last list takes the new room and a line stays a line. That is
//! the one anchor a custom window needs; no graph of anchors is solved per
//! frame.

use egui::{Pos2, Rect, Vec2, pos2};
use hydra_board::card::stack_together;

use super::{Bar, Cell, Custom, Holds, Layout, Placed, kept, rect};
use crate::widget::LINE;

/// How near the bottom edge a cell's bottom must be to keep to it.
const TOUCHING: f32 = 0.5;

/// The least a tab that shares the strip is given, when the widths given
/// the others leave it less: every tab is then narrowed alike.
const SHARING: f32 = 40.0;

/// The smallest a cell becomes, when its window shrinks or it is resized.
pub(crate) const SMALLEST: Vec2 = Vec2::new(20.0, LINE);

/// How wide a strip down a side is, at most: a third of the cell when that
/// is less.
const SIDE_STRIP: f32 = 96.0;

/// A custom window's inside as the window measures it: its size, where a
/// cell or tab lands, and its cells kept to a new size; and a tab or cell
/// stacked onto another.
pub(crate) trait CustomGeometry: Sized {
    /// An empty custom window titled `title`, whose inside is `inside`
    /// across.
    fn empty(title: &str, inside: Vec2) -> Self;

    /// A custom window titled `title` of one cell filling its inside, `inside`
    /// across: a tab stack of `tabs`, `showing` the one shown.
    fn stack(title: &str, tabs: Vec<Placed>, showing: usize, inside: Vec2) -> Self;

    /// The cell whose stacking middle is at `at`, from the inside's top left
    /// (`stacks_at`): the one drawn last, on top, where cells overlap.
    fn stack_at(&self, at: Pos2) -> Option<usize>;

    /// `tabs`, `showing` the one shown, let go at `at` inside: onto the
    /// middle of a cell, whose tab stack they join, or else in a cell of
    /// their own with its corner there, as big as the one shown asks and the
    /// inside allows, and kept inside.
    fn land(&mut self, tabs: Vec<Placed>, showing: usize, at: Pos2);

    /// `from` -- a tab, or a whole cell -- taken out and joined to the tab
    /// stack of the cell holding widget `into`. Nothing moves when that is
    /// where it already is.
    fn stack_onto(&mut self, from: super::Taking, into: u32);

    /// The inside's size its cells were last kept to.
    fn inside(&self) -> Vec2;

    /// An inside now `inside`, its cells left their size: a window resized
    /// while arranging. An inside smaller than the smallest window
    /// ([`super::SMALLEST`]) is a minimized window's, not a size: nothing
    /// is kept.
    fn keep(&mut self, inside: Vec2);

    /// Keep the cells to an inside now `inside` across, as the module says:
    /// scaled across, the bottom row kept to the bottom. Whether anything
    /// moved. An inside smaller than the smallest window is a minimized
    /// window's, not a size: nothing moves, so the window restored finds
    /// its cells where they were.
    fn fit(&mut self, inside: Vec2) -> bool;
}

impl CustomGeometry for Custom {
    fn empty(title: &str, inside: Vec2) -> Self {
        Self {
            title: title.to_owned(),
            inside: [inside.x, inside.y],
            cells: Vec::new(),
        }
    }

    fn stack(title: &str, tabs: Vec<Placed>, showing: usize, inside: Vec2) -> Self {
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
                text: None,
                fill: None,
            }],
        }
    }

    fn stack_at(&self, at: Pos2) -> Option<usize> {
        self.cells
            .iter()
            .rposition(|cell| stacks_at(cell.rect(), at))
    }

    fn land(&mut self, tabs: Vec<Placed>, showing: usize, at: Pos2) {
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
        let size = (Vec2::from(shown.widget.size()) + Vec2::new(0.0, strip))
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
            text: None,
            fill: None,
        });
    }

    fn stack_onto(&mut self, from: super::Taking, into: u32) {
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

    fn inside(&self) -> Vec2 {
        Vec2::new(self.inside[0], self.inside[1])
    }

    fn keep(&mut self, inside: Vec2) {
        if !drawable(inside) {
            return;
        }
        self.inside = [inside.x, inside.y];
    }

    fn fit(&mut self, inside: Vec2) -> bool {
        if !drawable(inside) {
            return false;
        }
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

/// Whether `inside` is one a window can be drawn at: at least the smallest
/// window. A minimized window's play area is nothing, and the insides it
/// hands out are no size to keep cells to.
fn drawable(inside: Vec2) -> bool {
    inside.x >= super::SMALLEST.x && inside.y >= super::SMALLEST.y
}

/// A cell's place as the window measures it.
pub(crate) trait CellRect {
    /// Where it sits, from the inside's top left.
    fn rect(&self) -> Rect;

    /// Put it at `at`, from the inside's top left.
    fn set(&mut self, at: Rect);
}

impl CellRect for Cell {
    fn rect(&self) -> Rect {
        rect(self.rect)
    }

    fn set(&mut self, at: Rect) {
        self.rect = kept(at);
    }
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
