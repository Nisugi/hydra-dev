//! A menu over the screen: a game object's menu, or one of Hydra's own. Its
//! entries are chosen with the arrows and Enter or a click; Escape or a
//! click elsewhere closes it. An entry that cannot be chosen is shown dim,
//! and the arrows pass it by; a heading names the entries under it.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::{Block, BorderType, Borders, Clear, Widget as _};
use unicode_width::UnicodeWidthStr;

use crate::hits::{Hits, Target};
use crate::text::{Piece, draw_row};
use crate::theme::Colors;
use crate::wire::Key;

/// One entry of a menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry<T> {
    /// What it says.
    pub label: String,
    /// What choosing it does; `None` for a heading, or one that cannot be
    /// chosen.
    pub does: Option<T>,
    /// A heading: the entries after it are under it.
    pub heading: bool,
}

impl<T> Entry<T> {
    /// An entry saying `label` that does `does`.
    pub fn new(label: impl Into<String>, does: T) -> Self {
        Self {
            label: label.into(),
            does: Some(does),
            heading: false,
        }
    }

    /// An entry saying `label` that cannot be chosen.
    pub fn dim(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            does: None,
            heading: false,
        }
    }

    /// A heading saying `label`.
    pub fn heading(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            does: None,
            heading: true,
        }
    }
}

/// A menu showing, by a place on the screen.
#[derive(Clone, Debug)]
pub struct Menu<T> {
    /// What it is a menu of.
    pub title: String,
    /// Its entries.
    pub entries: Vec<Entry<T>>,
    /// The entry marked, among all.
    pub marked: Option<usize>,
    /// Where it opens: the place clicked, or the screen's middle.
    pub at: Option<(u16, u16)>,
    /// Where it was drawn last, for a click.
    pub drawn: Rect,
}

/// What a key or a click did to a menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Done<T> {
    /// This entry was chosen: the menu closes.
    Chose(T),
    /// The menu is closed.
    Closed,
    /// It is still open.
    Open,
}

impl<T: Clone> Menu<T> {
    /// A menu of `entries` titled `title`, opening at `at`, its first entry
    /// that can be chosen marked.
    #[must_use]
    pub fn new(title: impl Into<String>, entries: Vec<Entry<T>>, at: Option<(u16, u16)>) -> Self {
        let marked = entries.iter().position(|entry| entry.does.is_some());
        Self {
            title: title.into(),
            entries,
            marked,
            at,
            drawn: Rect::default(),
        }
    }

    /// The marked entry moved by `step`, past those that cannot be chosen.
    fn step(&mut self, forward: bool) {
        let count = self.entries.len();
        if count == 0 {
            return;
        }
        let mut at = self.marked.unwrap_or(if forward { count - 1 } else { 0 });
        for _ in 0..count {
            at = if forward {
                (at + 1) % count
            } else {
                (at + count - 1) % count
            };
            if self.entries[at].does.is_some() {
                self.marked = Some(at);
                return;
            }
        }
    }

    /// `key` done to the menu.
    pub fn key(&mut self, key: &Key) -> Done<T> {
        match key.name.as_str() {
            "Escape" => Done::Closed,
            "ArrowUp" | "Numpad8" => {
                self.step(false);
                Done::Open
            }
            "ArrowDown" | "Numpad2" | "Tab" => {
                self.step(true);
                Done::Open
            }
            "Enter" | "NumpadEnter" | "Space" => self
                .marked
                .and_then(|at| self.entries.get(at))
                .and_then(|entry| entry.does.clone())
                .map_or(Done::Open, Done::Chose),
            _ => Done::Open,
        }
    }

    /// A click at `col`, `row`: an entry chosen, or the menu closed when
    /// the click was outside it.
    pub fn click(&mut self, col: u16, row: u16) -> Done<T> {
        let inside = |rect: Rect| {
            col >= rect.x
                && col < rect.x + rect.width
                && row >= rect.y
                && row < rect.y + rect.height
        };
        if !inside(self.drawn) {
            return Done::Closed;
        }
        let first = self.drawn.y + 1;
        let Some(at) = row.checked_sub(first).map(usize::from) else {
            return Done::Open;
        };
        let rows = usize::from(self.drawn.height.saturating_sub(2));
        let at = at
            + self
                .marked
                .map_or(0, |marked| (marked + 1).saturating_sub(rows));
        match self.entries.get(at).and_then(|entry| entry.does.clone()) {
            Some(does) => Done::Chose(does),
            None => Done::Open,
        }
    }

    /// Draw it within `screen`, near where it opens.
    pub fn draw(&mut self, buf: &mut Buffer, screen: Rect, colors: &Colors, hits: &mut Hits) {
        let widest = self
            .entries
            .iter()
            .map(|entry| entry.label.width() + if entry.heading { 0 } else { 2 })
            .chain(std::iter::once(self.title.width()))
            .max()
            .unwrap_or(0);
        let width = u16::try_from(widest + 4)
            .unwrap_or(u16::MAX)
            .clamp(12, screen.width.max(12));
        let height = u16::try_from(self.entries.len() + 2)
            .unwrap_or(u16::MAX)
            .min(screen.height);
        let (x, y) = self.at.unwrap_or((
            screen.x + screen.width.saturating_sub(width) / 2,
            screen.y + screen.height.saturating_sub(height) / 2,
        ));
        let x = x.min(screen.x + screen.width.saturating_sub(width));
        let y = y.min(screen.y + screen.height.saturating_sub(height));
        let area = Rect::new(x, y, width.min(screen.width), height);
        self.drawn = area;
        Clear.render(area, buf);
        Block::new()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(colors.border(true))
            .style(colors.canvas())
            .title(format!(" {} ", self.title))
            .render(area, buf);
        // The whole menu takes a click, so one on it never reaches what is
        // under it.
        hits.add(area, Target::Button("menu".to_owned()));
        let inner = Rect::new(
            area.x + 1,
            area.y + 1,
            area.width.saturating_sub(2),
            area.height.saturating_sub(2),
        );
        self.list(buf, inner, colors, hits);
    }

    /// Its entries drawn in `area`, with no frame of its own: in an overlay
    /// that has one. A click is found among them as in a framed menu.
    pub fn draw_list(&mut self, buf: &mut Buffer, area: Rect, colors: &Colors, hits: &mut Hits) {
        self.drawn = Rect::new(
            area.x.saturating_sub(1),
            area.y.saturating_sub(1),
            area.width + 2,
            area.height + 2,
        );
        self.list(buf, area, colors, hits);
    }

    /// The entries, from the top of `inner`, scrolled so the marked one
    /// shows.
    fn list(&self, buf: &mut Buffer, inner: Rect, colors: &Colors, hits: &mut Hits) {
        let rows = usize::from(inner.height);
        let skip = self
            .marked
            .map_or(0, |marked| (marked + 1).saturating_sub(rows));
        for (row, (at, entry)) in self
            .entries
            .iter()
            .enumerate()
            .skip(skip)
            .take(rows)
            .enumerate()
        {
            let y = inner.y + u16::try_from(row).unwrap_or(0);
            let (text, style) = if entry.heading {
                (
                    entry.label.clone(),
                    colors.text(hydra_ui::theme::Token::Accent),
                )
            } else if self.marked == Some(at) {
                (format!(" {}", entry.label), colors.chosen())
            } else if entry.does.is_some() {
                (format!(" {}", entry.label), colors.canvas())
            } else {
                (format!(" {}", entry.label), colors.muted())
            };
            if self.marked == Some(at) {
                buf.set_style(Rect::new(inner.x, y, inner.width, 1), style);
            }
            draw_row(
                buf,
                (inner.x, y, inner.width),
                &[Piece::new(text, style)],
                hits,
                None,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu() -> Menu<&'static str> {
        Menu::new(
            "a kobold",
            vec![
                Entry::heading("Attack"),
                Entry::new("attack", "attack #1"),
                Entry::dim("ask about"),
                Entry::new("look", "look at #1"),
            ],
            None,
        )
    }

    /// The arrows pass by what cannot be chosen; Enter chooses the marked.
    #[test]
    fn the_arrows_mark_what_can_be_chosen() {
        let mut menu = menu();
        assert_eq!(menu.marked, Some(1));
        assert_eq!(menu.key(&Key::named("ArrowDown")), Done::Open);
        assert_eq!(menu.marked, Some(3), "past the dim one");
        assert_eq!(menu.key(&Key::named("ArrowDown")), Done::Open);
        assert_eq!(menu.marked, Some(1), "round, past the heading");
        assert_eq!(menu.key(&Key::named("Enter")), Done::Chose("attack #1"));
        assert_eq!(menu.key(&Key::named("Escape")), Done::Closed);
    }

    /// A click on an entry chooses it; one outside closes the menu.
    #[test]
    fn a_click_chooses_or_closes() {
        let mut menu = menu();
        let screen = Rect::new(0, 0, 40, 20);
        let mut buf = Buffer::empty(screen);
        menu.draw(&mut buf, screen, &Colors::default(), &mut Hits::default());
        let drawn = menu.drawn;
        assert_eq!(
            menu.click(drawn.x + 2, drawn.y + 4),
            Done::Chose("look at #1")
        );
        assert_eq!(menu.click(0, 0), Done::Closed);
    }
}
