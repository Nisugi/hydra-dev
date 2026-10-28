//! Arranging a character's screen: its windows moved, sized, added, taken
//! away, their tabs and frames changed, by keys or by the mouse.
//!
//! While arranging, the layout is fitted to the terminal, so a cell moved is
//! a cell on the screen. The window with the focus is the one arranged:
//!
//! - the arrows move it, Ctrl with them by five; Shift with them sizes it
//!   from its right and bottom edges;
//! - Tab and Shift+Tab give the focus to the next window and the one
//!   before;
//! - `a` adds a window, `t` a tab to this one, chosen from the catalog;
//!   `x` takes away the tab shown, `d` or Delete the window;
//! - `e` edits its settings (`.editwindow`); `b` changes its frame; `f` fits the whole layout to this terminal, `r`
//!   lays it out afresh;
//! - Enter, Escape or F2 is done, and the layout is kept.
//!
//! With the mouse, a window's top edge drags it, and its bottom-right
//! corner sizes it. Out of arranging, any edge with its border drawn sizes
//! the window and its top edge moves it, unless the window is locked; with
//! the layout's shared edges on, a window whose edge met the one sized is
//! sized with it.

use hydra_ui::widget::{Group, Widget};
use ratatui::layout::Rect;

use crate::layout::{Border, Layout, Window};
use crate::menu::Entry;
use crate::wire::{Key, Mods};

/// What arranging asked of the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// Nothing more.
    Nothing,
    /// Arranging is done: keep the layout.
    Done,
    /// Show the catalog, to add a window.
    AddWindow,
    /// Show the catalog, to add a tab to the window with the focus.
    AddTab,
    /// Edit the window with the focus.
    Edit,
}

/// The edges of a window a drag sizes; none when it moves the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each edge is sized or not on its own"
)]
pub struct Edges {
    /// Its left edge.
    pub left: bool,
    /// Its right edge.
    pub right: bool,
    /// Its top edge.
    pub top: bool,
    /// Its bottom edge.
    pub bottom: bool,
}

impl Edges {
    /// Whether any is sized: else the window is moved.
    #[must_use]
    pub const fn any(self) -> bool {
        self.left || self.right || self.top || self.bottom
    }
}

/// A drag under way: the window, how, where it began and its place then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drag {
    /// The window dragged.
    pub window: usize,
    /// The edges sized; none, a move.
    pub edges: Edges,
    /// Where the mouse went down.
    pub from: (u16, u16),
    /// The window's place then.
    pub was: Rect,
    /// The windows sized with it, their edge meeting one sized: each its
    /// number, its place then, and its edges that move.
    pub sharing: Vec<(usize, Rect, Edges)>,
}

/// `rect` moved by `dx`, `dy` and kept within `cols` by `rows`.
fn moved(rect: Rect, (dx, dy): (i32, i32), (cols, rows): (u16, u16)) -> Rect {
    let clamp = |at: u16, by: i32, size: u16, most: u16| {
        let at = i32::from(at) + by;
        let most = i32::from(most.saturating_sub(size));
        u16::try_from(at.clamp(0, most.max(0))).unwrap_or(0)
    };
    Rect::new(
        clamp(rect.x, dx, rect.width, cols),
        clamp(rect.y, dy, rect.height, rows),
        rect.width,
        rect.height,
    )
}

/// `rect` with `edges` moved by `dx`, `dy`: at least a cell, and kept
/// within `cols` by `rows`.
fn sized_by(rect: Rect, edges: Edges, (dx, dy): (i32, i32), (cols, rows): (u16, u16)) -> Rect {
    let (mut left, mut top) = (i32::from(rect.x), i32::from(rect.y));
    let mut right = left + i32::from(rect.width);
    let mut bottom = top + i32::from(rect.height);
    if edges.left {
        left = (left + dx).clamp(0, right - 1);
    }
    if edges.right {
        right = (right + dx).clamp(left + 1, i32::from(cols).max(left + 1));
    }
    if edges.top {
        top = (top + dy).clamp(0, bottom - 1);
    }
    if edges.bottom {
        bottom = (bottom + dy).clamp(top + 1, i32::from(rows).max(top + 1));
    }
    let cell = |at: i32| u16::try_from(at.max(0)).unwrap_or(u16::MAX);
    Rect::new(
        cell(left),
        cell(top),
        cell(right - left),
        cell(bottom - top),
    )
}

/// `rect` sized by `dw`, `dh` from its right and bottom edges, at least a
/// cell, and kept within `cols` by `rows`.
fn sized(rect: Rect, (dw, dh): (i32, i32), (cols, rows): (u16, u16)) -> Rect {
    let size = |size: u16, by: i32, at: u16, most: u16| {
        let size = i32::from(size) + by;
        let most = i32::from(most.saturating_sub(at));
        u16::try_from(size.clamp(1, most.max(1))).unwrap_or(1)
    };
    Rect::new(
        rect.x,
        rect.y,
        size(rect.width, dw, rect.x, cols),
        size(rect.height, dh, rect.y, rows),
    )
}

/// `key` done to `layout` while arranging, the window `focus` the one
/// arranged; the layout fitted to `area`, `cols` by `rows`.
pub fn key(layout: &mut Layout, focus: &mut usize, key: &Key, area: (u16, u16)) -> Asked {
    let count = layout.windows.len();
    let step = if key.mods.has(Mods::CTRL) { 5 } else { 1 };
    let sizing = key.mods.has(Mods::SHIFT);
    let by = match key.name.as_str() {
        "ArrowLeft" => Some((-step, 0)),
        "ArrowRight" => Some((step, 0)),
        "ArrowUp" => Some((0, -step)),
        "ArrowDown" => Some((0, step)),
        _ => None,
    };
    if let (Some(by), Some(window)) = (by, layout.windows.get_mut(*focus)) {
        let rect = window.rect();
        window.place(if sizing {
            sized(rect, by, area)
        } else {
            moved(rect, by, area)
        });
        return Asked::Nothing;
    }
    match (key.name.as_str(), key.text) {
        ("Enter" | "Escape" | "F2", _) => return Asked::Done,
        ("Tab", _) if count > 0 => {
            *focus = if sizing {
                (*focus + count - 1) % count
            } else {
                (*focus + 1) % count
            };
        }
        (_, Some('a')) => return Asked::AddWindow,
        (_, Some('e')) if *focus < count => return Asked::Edit,
        (_, Some('t')) if *focus < count => return Asked::AddTab,
        (_, Some('x')) => {
            if let Some(window) = layout.windows.get_mut(*focus) {
                let showing = window.showing.min(window.tabs.len().saturating_sub(1));
                window.remove_tab(showing);
            }
        }
        ("Delete", _) | (_, Some('d')) if *focus < count => {
            layout.windows.remove(*focus);
            *focus = (*focus).min(layout.windows.len().saturating_sub(1));
        }
        (_, Some('b')) => {
            if let Some(window) = layout.windows.get_mut(*focus) {
                let at = Border::ALL
                    .iter()
                    .position(|border| *border == window.border())
                    .unwrap_or(0);
                window.set_border(Border::ALL[(at + 1) % Border::ALL.len()]);
            }
        }
        (_, Some('f')) => layout.fit(area),
        (_, Some('r')) => {
            *layout = Layout::default_for(area);
            *focus = 0;
        }
        _ => {}
    }
    Asked::Nothing
}

/// A drag to `to`, the mouse at it now: the window it moves or sizes,
/// placed.
pub fn drag(layout: &mut Layout, drag: &Drag, to: (u16, u16), area: (u16, u16)) {
    let by = (
        i32::from(to.0) - i32::from(drag.from.0),
        i32::from(to.1) - i32::from(drag.from.1),
    );
    if let Some(window) = layout.windows.get_mut(drag.window) {
        window.place(if drag.edges.any() {
            sized_by(drag.was, drag.edges, by, area)
        } else {
            moved(drag.was, by, area)
        });
    }
    for (at, was, edges) in &drag.sharing {
        if let Some(window) = layout.windows.get_mut(*at) {
            window.place(sized_by(*was, *edges, by, area));
        }
    }
}

/// Where a press at `at` begins a drag of window `window`, placed at
/// `rect`, out of arranging: on an edge whose border is drawn (`sides`),
/// that edge sized, two at a corner; on the top edge but its corners, a
/// move.
#[must_use]
pub fn grab(window: usize, rect: Rect, at: (u16, u16), sides: Edges) -> Option<Drag> {
    let (col, row) = at;
    let right = rect.x + rect.width.saturating_sub(1);
    let bottom = rect.y + rect.height.saturating_sub(1);
    let edges = Edges {
        left: sides.left && col == rect.x,
        right: sides.right && col == right,
        top: sides.top && row == rect.y,
        bottom: sides.bottom && row == bottom,
    };
    if !edges.any() {
        return None;
    }
    // The top edge moves the window; at a corner, it sizes.
    let edges = if edges.top && !edges.left && !edges.right {
        Edges::default()
    } else {
        edges
    };
    Some(Drag {
        window,
        edges,
        from: at,
        was: rect,
        sharing: Vec::new(),
    })
}

/// The windows of `layout` sized with window `window` when its `edges`
/// are: each whose opposite edge met one of them, beside it along it.
#[must_use]
pub fn sharing(layout: &Layout, window: usize, edges: Edges) -> Vec<(usize, Rect, Edges)> {
    let Some(this) = layout.windows.get(window).map(Window::rect) else {
        return Vec::new();
    };
    let beside = |a: Rect, b: Rect| a.y < b.bottom() && b.y < a.bottom();
    let over = |a: Rect, b: Rect| a.x < b.right() && b.x < a.right();
    layout
        .windows
        .iter()
        .enumerate()
        .filter(|(at, _)| *at != window)
        .filter_map(|(at, other)| {
            let rect = other.rect();
            let meets = Edges {
                left: edges.right && rect.x == this.right() && beside(rect, this),
                right: edges.left && rect.right() == this.x && beside(rect, this),
                top: edges.bottom && rect.y == this.bottom() && over(rect, this),
                bottom: edges.top && rect.bottom() == this.y && over(rect, this),
            };
            meets.any().then_some((at, rect, meets))
        })
        .collect()
}

/// Where a press at `at` begins a drag of window `window`, placed at
/// `rect`: on its top edge, a move; on its bottom-right corner, a size.
#[must_use]
pub fn drag_from(window: usize, rect: Rect, at: (u16, u16)) -> Option<Drag> {
    let (col, row) = at;
    let right = rect.x + rect.width.saturating_sub(1);
    let bottom = rect.y + rect.height.saturating_sub(1);
    let sizing = col >= right.saturating_sub(1) && col <= right && row == bottom;
    let moving = row == rect.y && col >= rect.x && col <= right;
    (sizing || moving).then(|| Drag {
        window,
        edges: Edges {
            right: sizing,
            bottom: sizing,
            ..Edges::default()
        },
        from: at,
        was: rect,
        sharing: Vec::new(),
    })
}

/// A new window of `widget` placed at `at` in an area `cols` by `rows`, as
/// big as it would like within it.
#[must_use]
pub fn new_window(widget: Widget, at: (u16, u16), (cols, rows): (u16, u16)) -> Window {
    let [width, height] = widget.size();
    let one_line = height <= hydra_ui::widget::LINE;
    let (border, chrome) = if one_line {
        (Border::None, 0)
    } else {
        (Border::Rounded, 2)
    };
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a widget's wished size in points, a few hundred at most, as cells"
    )]
    let (want_cols, want_rows) = (
        (width / 8.0).round() as u16 + chrome,
        (height / hydra_ui::widget::LINE).round() as u16 + chrome,
    );
    let col = at.0.min(cols.saturating_sub(1));
    let row = at.1.min(rows.saturating_sub(1));
    let width = want_cols.clamp(4, cols.saturating_sub(col).max(1));
    let height = want_rows.clamp(1, rows.saturating_sub(row).max(1));
    Window::new((row, col), (height, width), &[widget], border)
}

/// What the catalog adds: a widget, and the character it follows, by its
/// roster name, when another than the screen's own.
pub type Pick = (Widget, Option<String>);

/// The catalog to choose a widget from: each group a menu of its widgets,
/// opened beside it, the streams the character has heard besides those
/// Hydra names among the streams, and each kind `shown` already marked.
/// Last, *Advanced*: each of the `others`, by roster name, a menu of the
/// same, added following that character; a story is the screen's own.
#[must_use]
pub fn catalog(streams: &[String], shown: &[Widget], others: &[String]) -> Vec<Entry<Pick>> {
    let mut entries = groups(streams, shown, None);
    if !others.is_empty() {
        let followed = others
            .iter()
            .map(|name| {
                Entry::sub(
                    format!("Following {name}"),
                    groups(streams, &[], Some(name)),
                )
            })
            .collect();
        entries.push(Entry::sub("Advanced", followed));
    }
    entries
}

/// The catalog's groups, each a menu of its widgets, those `shown` marked,
/// added following `whose` when another's: no story then.
fn groups(streams: &[String], shown: &[Widget], whose: Option<&String>) -> Vec<Entry<Pick>> {
    let mut every: Vec<Widget> = Widget::all()
        .into_iter()
        .filter(|widget| !widget.is_hidden())
        .filter(|widget| whose.is_none() || !widget.is_story())
        .collect();
    for stream in streams.iter().filter(|_| whose.is_none()) {
        let widget = Widget::Stream(stream.clone());
        if !every.contains(&widget) {
            every.push(widget);
        }
    }
    let mut entries = Vec::new();
    for group in Group::ALL {
        let mut in_group = every
            .iter()
            .filter(|widget| widget.group() == group)
            .peekable();
        if in_group.peek().is_none() {
            continue;
        }
        let widgets = in_group
            .map(|widget| {
                let mut label = widget.name().into_owned();
                if shown.contains(widget) {
                    label.push_str(" (shown)");
                }
                Entry::new(label, (widget.clone(), whose.cloned()))
            })
            .collect();
        entries.push(Entry::sub(group.name(), widgets));
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> Layout {
        Layout {
            cols: 80,
            rows: 24,
            windows: vec![
                Window::new((0, 0), (10, 40), &[Widget::Story], Border::Rounded),
                Window::new((0, 40), (1, 20), &[Widget::Health], Border::None),
            ],
            kept: crate::layout::Kept::default(),
        }
    }

    fn with(name: &str, mods: u8) -> Key {
        Key {
            name: name.to_owned(),
            text: None,
            mods: Mods(mods),
        }
    }

    /// The arrows move the window arranged, Shift sizes it, both within the
    /// screen; Tab arranges the next.
    #[test]
    fn the_arrows_move_and_size() {
        let mut layout = layout();
        let mut focus = 0;
        key(&mut layout, &mut focus, &with("ArrowRight", 0), (80, 24));
        assert_eq!(layout.windows[0].rect().x, 1);
        key(
            &mut layout,
            &mut focus,
            &with("ArrowLeft", Mods::CTRL),
            (80, 24),
        );
        assert_eq!(layout.windows[0].rect().x, 0, "not off the screen");
        key(
            &mut layout,
            &mut focus,
            &with("ArrowDown", Mods::SHIFT),
            (80, 24),
        );
        assert_eq!(layout.windows[0].rect().height, 11);
        key(&mut layout, &mut focus, &with("Tab", 0), (80, 24));
        assert_eq!(focus, 1);
        assert_eq!(
            key(&mut layout, &mut focus, &Key::typing('d'), (80, 24)),
            Asked::Nothing
        );
        assert_eq!(layout.windows.len(), 1);
        assert_eq!(
            key(&mut layout, &mut focus, &with("Enter", 0), (80, 24)),
            Asked::Done
        );
    }

    /// A press on a window's top edge moves it; on its bottom-right
    /// corner, sizes it.
    #[test]
    fn a_window_is_dragged_by_its_edges() {
        let rect = Rect::new(10, 5, 20, 8);
        let moving = drag_from(0, rect, (15, 5)).expect("a move");
        assert!(!moving.edges.any());
        let sizing = drag_from(0, rect, (29, 12)).expect("a size");
        assert!(sizing.edges.right && sizing.edges.bottom);
        assert!(drag_from(0, rect, (15, 8)).is_none(), "inside is no drag");
        let mut layout = layout();
        layout.windows[0].place(rect);
        drag(&mut layout, &moving, (18, 7), (80, 24));
        let at = layout.windows[0].rect();
        assert_eq!((at.x, at.y), (13, 7));
        drag(&mut layout, &sizing, (34, 14), (80, 24));
        let at = layout.windows[0].rect();
        assert_eq!((at.width, at.height), (25, 10));
    }

    /// Out of arranging, a drawn edge sizes, the top edge moves, an
    /// undrawn edge does nothing; a window whose edge met the one sized is
    /// sized with it when asked.
    #[test]
    fn any_drawn_edge_sizes_and_a_shared_one_sizes_both() {
        let all = Edges {
            left: true,
            right: true,
            top: true,
            bottom: true,
        };
        let rect = Rect::new(10, 5, 20, 8);
        assert!(!grab(0, rect, (15, 5), all).expect("a move").edges.any());
        let left = grab(0, rect, (10, 8), all).expect("a size");
        assert!(left.edges.left && !left.edges.top);
        let corner = grab(0, rect, (29, 5), all).expect("a corner");
        assert!(corner.edges.right && corner.edges.top);
        let no_left = Edges { left: false, ..all };
        assert!(grab(0, rect, (10, 8), no_left).is_none(), "no border there");
        assert!(grab(0, rect, (15, 8), all).is_none(), "inside");

        let mut layout = layout();
        layout.windows.truncate(1);
        layout.windows[0].place(Rect::new(0, 0, 10, 8));
        let mut other = layout.windows[0].clone();
        other.place(Rect::new(10, 0, 10, 8));
        layout.windows.push(other);
        let right = Edges {
            right: true,
            ..Edges::default()
        };
        let mut sized = grab(0, Rect::new(0, 0, 10, 8), (9, 4), right).expect("a size");
        sized.sharing = sharing(&layout, 0, sized.edges);
        assert_eq!(sized.sharing.len(), 1);
        drag(&mut layout, &sized, (12, 4), (80, 24));
        assert_eq!(layout.windows[0].rect(), Rect::new(0, 0, 13, 8));
        assert_eq!(layout.windows[1].rect(), Rect::new(13, 0, 7, 8));
    }

    /// The catalog names every group the widgets are in, and the streams
    /// heard besides.
    #[test]
    fn the_catalog_holds_every_group_and_the_streams_heard() {
        let entries = catalog(
            &["loot".to_owned()],
            &[Widget::Room],
            &["GS3:Kaelith".to_owned()],
        );
        let streams = entries
            .iter()
            .find(|entry| entry.label == "Streams")
            .expect("a group of its own");
        assert!(
            streams
                .sub
                .iter()
                .any(|entry| entry.does == Some((Widget::Stream("loot".to_owned()), None)))
        );
        let room = entries
            .iter()
            .flat_map(|entry| &entry.sub)
            .find(|entry| entry.does == Some((Widget::Room, None)))
            .expect("the room");
        assert_eq!(room.label, "Room (shown)");
        let advanced = entries.last().expect("Advanced");
        assert_eq!(advanced.label, "Advanced");
        let theirs = &advanced.sub[0];
        assert_eq!(theirs.label, "Following GS3:Kaelith");
        let followed: Vec<&Pick> = theirs
            .sub
            .iter()
            .flat_map(|group| &group.sub)
            .filter_map(|entry| entry.does.as_ref())
            .collect();
        assert!(followed.contains(&&(Widget::Room, Some("GS3:Kaelith".to_owned()))));
        assert!(
            !followed.iter().any(|(widget, _)| widget.is_story()),
            "no story"
        );
        assert!(entries.iter().flat_map(|entry| &entry.sub).all(|entry| {
            entry
                .does
                .as_ref()
                .is_none_or(|(widget, _)| *widget != Widget::Spellbook)
        }));
    }
}
