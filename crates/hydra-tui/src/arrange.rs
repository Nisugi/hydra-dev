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
//! - `b` changes its frame; `f` fits the whole layout to this terminal, `r`
//!   lays it out afresh;
//! - Enter, Escape or F2 is done, and the layout is kept.
//!
//! With the mouse, a window's top edge drags it, and its bottom-right
//! corner sizes it.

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
}

/// A drag under way: the window, how, where it began and its place then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drag {
    /// The window dragged.
    pub window: usize,
    /// Moving it, or sizing it.
    pub sizing: bool,
    /// Where the mouse went down.
    pub from: (u16, u16),
    /// The window's place then.
    pub was: Rect,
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
        (_, Some('t')) if *focus < count => return Asked::AddTab,
        (_, Some('x')) => {
            if let Some(window) = layout.windows.get_mut(*focus)
                && window.tabs.len() > 1
            {
                let showing = window.showing.min(window.tabs.len() - 1);
                window.tabs.remove(showing);
                window.showing = showing.min(window.tabs.len() - 1);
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
                    .position(|border| *border == window.border)
                    .unwrap_or(0);
                window.border = Border::ALL[(at + 1) % Border::ALL.len()];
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
    let Some(window) = layout.windows.get_mut(drag.window) else {
        return;
    };
    let by = (
        i32::from(to.0) - i32::from(drag.from.0),
        i32::from(to.1) - i32::from(drag.from.1),
    );
    window.place(if drag.sizing {
        sized(drag.was, by, area)
    } else {
        moved(drag.was, by, area)
    });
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
    (sizing || moving).then_some(Drag {
        window,
        sizing,
        from: at,
        was: rect,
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
    Window::new((row, col), (height, width), vec![widget], border)
}

/// The catalog to choose a widget from: each group under its heading, the
/// streams the character has heard besides those Hydra names.
#[must_use]
pub fn catalog(streams: &[String]) -> Vec<Entry<Widget>> {
    let mut every: Vec<Widget> = Widget::all()
        .into_iter()
        .filter(|widget| !widget.is_hidden())
        .collect();
    for stream in streams {
        let widget = Widget::Stream(stream.clone());
        if !every.contains(&widget) {
            every.push(widget);
        }
    }
    let mut entries = Vec::new();
    for group in Group::ALL {
        let mut shown = every
            .iter()
            .filter(|widget| widget.group() == group)
            .peekable();
        if shown.peek().is_none() {
            continue;
        }
        entries.push(Entry::heading(group.name()));
        for widget in shown {
            entries.push(Entry::new(widget.name().into_owned(), widget.clone()));
        }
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
                Window::new((0, 0), (10, 40), vec![Widget::Story], Border::Rounded),
                Window::new((0, 40), (1, 20), vec![Widget::Health], Border::None),
            ],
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
        assert_eq!(layout.windows[0].col, 1);
        key(
            &mut layout,
            &mut focus,
            &with("ArrowLeft", Mods::CTRL),
            (80, 24),
        );
        assert_eq!(layout.windows[0].col, 0, "not off the screen");
        key(
            &mut layout,
            &mut focus,
            &with("ArrowDown", Mods::SHIFT),
            (80, 24),
        );
        assert_eq!(layout.windows[0].rows, 11);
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
        assert!(!moving.sizing);
        let sizing = drag_from(0, rect, (29, 12)).expect("a size");
        assert!(sizing.sizing);
        assert!(drag_from(0, rect, (15, 8)).is_none(), "inside is no drag");
        let mut layout = layout();
        layout.windows[0].place(rect);
        drag(&mut layout, &moving, (18, 7), (80, 24));
        assert_eq!((layout.windows[0].col, layout.windows[0].row), (13, 7));
        drag(&mut layout, &sizing, (34, 14), (80, 24));
        assert_eq!((layout.windows[0].cols, layout.windows[0].rows), (25, 10));
    }

    /// The catalog names every group the widgets are in, and the streams
    /// heard besides.
    #[test]
    fn the_catalog_holds_every_group_and_the_streams_heard() {
        let entries = catalog(&["loot".to_owned()]);
        assert!(
            entries
                .iter()
                .any(|entry| entry.heading && entry.label == "Streams")
        );
        assert!(
            entries
                .iter()
                .any(|entry| entry.does == Some(Widget::Stream("loot".to_owned())))
        );
        assert!(
            entries
                .iter()
                .all(|entry| entry.does != Some(Widget::Spellbook))
        );
    }
}
