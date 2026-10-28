//! A menu over the screen: a game object's menu, or one of Hydra's own. Its
//! entries are chosen with the arrows and Enter or a click; Escape or a
//! click elsewhere closes it. An entry that cannot be chosen is shown dim,
//! and the arrows pass it by; a heading names the entries under it.
//!
//! An entry may hold a menu of its own, marked `>`: the mouse over it, a
//! click, Right or Enter opens it beside it, and its entries take the keys;
//! Left or Escape closes it again, and the mouse over another entry of the
//! menu it is in. Menus open within menus so, as deep as they go.
//!
//! A menu made to find in ([`Menu::finding`]) takes what is typed: the
//! entries whose words hold it, from every menu within, listed flat under
//! the names of the menus they are in; Backspace takes a letter back.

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
    /// The menu it opens, when it opens one.
    pub sub: Vec<Entry<T>>,
}

impl<T> Entry<T> {
    /// An entry saying `label` that does `does`.
    pub fn new(label: impl Into<String>, does: T) -> Self {
        Self {
            label: label.into(),
            does: Some(does),
            heading: false,
            sub: Vec::new(),
        }
    }

    /// An entry saying `label` that cannot be chosen.
    pub fn dim(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            does: None,
            heading: false,
            sub: Vec::new(),
        }
    }

    /// A heading saying `label`.
    pub fn heading(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            does: None,
            heading: true,
            sub: Vec::new(),
        }
    }

    /// An entry saying `label` that opens a menu of `entries`.
    pub fn sub(label: impl Into<String>, entries: Vec<Self>) -> Self {
        Self {
            label: label.into(),
            does: None,
            heading: false,
            sub: entries,
        }
    }

    /// Whether the arrows stop on it: it does something, or opens a menu.
    fn takes(&self) -> bool {
        self.does.is_some() || !self.sub.is_empty()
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
    /// The menu one of its entries opened, beside it.
    pub open: Option<Box<Menu<T>>>,
    /// It is a menu an entry opened: Left closes it.
    nested: bool,
    /// What is typed to find an entry, when it is a menu to find in.
    find: Option<String>,
    /// Every entry, while what is typed narrows those shown.
    every: Vec<Entry<T>>,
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
        let marked = entries.iter().position(Entry::takes);
        Self {
            title: title.into(),
            entries,
            marked,
            at,
            drawn: Rect::default(),
            open: None,
            nested: false,
            find: None,
            every: Vec::new(),
        }
    }

    /// It, taking what is typed to find an entry.
    #[must_use]
    pub fn finding(mut self) -> Self {
        self.find = Some(String::new());
        self.every = self.entries.clone();
        self
    }

    /// `key` typed into what is found, when it is a menu to find in and
    /// the key types or takes back: whether it did.
    fn typed(&mut self, key: &Key) -> bool {
        let Some(find) = &mut self.find else {
            return false;
        };
        if key.name == "Backspace" {
            if find.pop().is_none() {
                return false;
            }
        } else {
            let Some(letter) = key.text.filter(|letter| {
                !letter.is_control()
                    && (*letter != ' ' || !find.is_empty())
                    && !key.name.starts_with("Numpad")
                    && !key.mods.commands()
            }) else {
                return false;
            };
            find.push(letter);
        }
        let find = find.to_lowercase();
        self.open = None;
        self.entries = if find.is_empty() {
            self.every.clone()
        } else {
            found(&self.every, &find, None)
        };
        self.marked = self.entries.iter().position(Entry::takes);
        true
    }

    /// The menu of entry `at` opened beside it, its first entry level with
    /// it; nothing for an entry that opens none.
    fn open_at(&mut self, at: usize) {
        let Some(entry) = self.entries.get(at).filter(|entry| !entry.sub.is_empty()) else {
            return;
        };
        let row = u16::try_from(at.saturating_sub(self.skip())).unwrap_or(0);
        let mut menu = Self::new(
            entry.label.clone(),
            entry.sub.clone(),
            Some((self.drawn.right(), self.drawn.y + row)),
        );
        menu.nested = true;
        self.open = Some(Box::new(menu));
    }

    /// How many entries are scrolled past at the top, the marked one in
    /// sight.
    fn skip(&self) -> usize {
        let rows = usize::from(self.drawn.height.saturating_sub(2));
        self.marked
            .map_or(0, |marked| (marked + 1).saturating_sub(rows.max(1)))
    }

    /// Whether `col`, `row` is on it or a menu it opened.
    #[must_use]
    pub fn contains(&self, col: u16, row: u16) -> bool {
        let rect = self.drawn;
        (col >= rect.x && col < rect.right() && row >= rect.y && row < rect.bottom())
            || self
                .open
                .as_ref()
                .is_some_and(|open| open.contains(col, row))
    }

    /// The entry at screen row `row`, when it is on one.
    fn entry_at(&self, row: u16) -> Option<usize> {
        let at = usize::from(row.checked_sub(self.drawn.y + 1)?);
        (at < usize::from(self.drawn.height.saturating_sub(2)))
            .then(|| at + self.skip())
            .filter(|at| *at < self.entries.len())
    }

    /// The mouse over `col`, `row`: the entry under it marked, the menu it
    /// opens opened, and another closed.
    pub fn hover(&mut self, col: u16, row: u16) {
        if let Some(open) = &mut self.open
            && open.contains(col, row)
        {
            open.hover(col, row);
            return;
        }
        let rect = self.drawn;
        if col < rect.x || col >= rect.right() {
            return;
        }
        let Some(at) = self.entry_at(row).filter(|at| self.entries[*at].takes()) else {
            return;
        };
        if self.marked == Some(at) && self.open.is_some() {
            return;
        }
        self.marked = Some(at);
        self.open = None;
        self.open_at(at);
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
            if self.entries[at].takes() {
                self.marked = Some(at);
                return;
            }
        }
    }

    /// `key` done to the menu.
    pub fn key(&mut self, key: &Key) -> Done<T> {
        if self.typed(key) {
            return Done::Open;
        }
        if let Some(open) = &mut self.open {
            return match open.key(key) {
                Done::Closed => {
                    self.open = None;
                    Done::Open
                }
                done => done,
            };
        }
        match key.name.as_str() {
            "Escape" => Done::Closed,
            "ArrowLeft" | "Numpad4" if self.nested => Done::Closed,
            "ArrowRight" | "Numpad6" => {
                if let Some(at) = self.marked {
                    self.open_at(at);
                }
                Done::Open
            }
            "ArrowUp" | "Numpad8" => {
                self.step(false);
                Done::Open
            }
            "ArrowDown" | "Numpad2" | "Tab" => {
                self.step(true);
                Done::Open
            }
            "Enter" | "NumpadEnter" | "Space" => {
                let Some(at) = self.marked else {
                    return Done::Open;
                };
                if self
                    .entries
                    .get(at)
                    .is_some_and(|entry| !entry.sub.is_empty())
                {
                    self.open_at(at);
                    return Done::Open;
                }
                self.entries
                    .get(at)
                    .and_then(|entry| entry.does.clone())
                    .map_or(Done::Open, Done::Chose)
            }
            _ => Done::Open,
        }
    }

    /// A click at `col`, `row`: an entry chosen, or the menu closed when
    /// the click was outside it.
    pub fn click(&mut self, col: u16, row: u16) -> Done<T> {
        if let Some(open) = &mut self.open
            && open.contains(col, row)
        {
            return open.click(col, row);
        }
        if !self.contains(col, row) {
            return Done::Closed;
        }
        let Some(at) = self.entry_at(row) else {
            return Done::Open;
        };
        if !self.entries[at].sub.is_empty() {
            self.marked = Some(at);
            self.open_at(at);
            return Done::Open;
        }
        match self.entries[at].does.clone() {
            Some(does) => Done::Chose(does),
            None => Done::Open,
        }
    }

    /// Draw it within `screen`, near where it opens.
    pub fn draw(&mut self, buf: &mut Buffer, screen: Rect, colors: &Colors, hits: &mut Hits) {
        let widest = self
            .entries
            .iter()
            .map(|entry| {
                entry.label.width()
                    + match (entry.heading, entry.sub.is_empty()) {
                        (true, _) => 0,
                        (false, true) => 2,
                        (false, false) => 4,
                    }
            })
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
            .title(match self.find.as_deref() {
                Some(find) if !find.is_empty() => format!(" {}: {find} ", self.title),
                _ => format!(" {} ", self.title),
            })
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
        if let Some(open) = &mut self.open {
            open.draw(buf, screen, colors, hits);
        }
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
        let opens = |entry: &Entry<T>| if entry.sub.is_empty() { "" } else { " >" };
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
                (format!(" {}{}", entry.label, opens(entry)), colors.chosen())
            } else if entry.takes() {
                (format!(" {}{}", entry.label, opens(entry)), colors.canvas())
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

/// The entries of `entries` whose words hold `find`, from every menu
/// within, flat: each menu's found under a heading of its name, after
/// `under`, the names of those it is in.
fn found<T: Clone>(entries: &[Entry<T>], find: &str, under: Option<&str>) -> Vec<Entry<T>> {
    let mut list = Vec::new();
    let mut here = Vec::new();
    for entry in entries {
        if entry.sub.is_empty() {
            if !entry.heading && entry.label.to_lowercase().contains(find) {
                here.push(Entry {
                    sub: Vec::new(),
                    ..entry.clone()
                });
            }
            continue;
        }
        let name = under.map_or_else(
            || entry.label.clone(),
            |under| format!("{under} › {}", entry.label),
        );
        list.extend(found(&entry.sub, find, Some(&name)));
    }
    if !here.is_empty()
        && let Some(under) = under
    {
        here.insert(0, Entry::heading(under));
    }
    here.extend(list);
    here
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

    /// A menu of a verb, and a category holding two and one within it.
    fn nested() -> Menu<&'static str> {
        Menu::new(
            "a warrior",
            vec![
                Entry::new("look", "look"),
                Entry::sub(
                    "roleplay",
                    vec![
                        Entry::new("grin", "grin"),
                        Entry::sub("swear", vec![Entry::new("swear at", "swear at")]),
                    ],
                ),
            ],
            Some((0, 0)),
        )
    }

    /// Right or Enter opens an entry's menu, whose entries then take the
    /// keys; Left closes it; within it, another opens.
    #[test]
    fn the_keys_open_and_close_menus_within() {
        let mut menu = nested();
        let screen = Rect::new(0, 0, 80, 20);
        let mut buf = Buffer::empty(screen);
        let draw = |menu: &mut Menu<&'static str>, buf: &mut Buffer| {
            menu.draw(buf, screen, &Colors::default(), &mut Hits::default());
        };
        draw(&mut menu, &mut buf);
        menu.key(&Key::named("ArrowDown"));
        assert_eq!(menu.key(&Key::named("ArrowRight")), Done::Open);
        assert!(menu.open.is_some(), "roleplay opened");
        draw(&mut menu, &mut buf);
        assert_eq!(menu.key(&Key::named("ArrowDown")), Done::Open);
        assert_eq!(menu.key(&Key::named("Enter")), Done::Open, "swear opens");
        draw(&mut menu, &mut buf);
        assert_eq!(menu.key(&Key::named("Enter")), Done::Chose("swear at"));
        assert_eq!(menu.key(&Key::named("ArrowLeft")), Done::Open);
        assert_eq!(menu.key(&Key::named("ArrowLeft")), Done::Open);
        assert!(menu.open.is_none(), "back at the top");
        assert_eq!(
            menu.key(&Key::named("ArrowLeft")),
            Done::Open,
            "the top stays"
        );
    }

    /// The mouse over an entry opens its menu beside it, a click in that
    /// chooses, and the mouse over another entry closes it.
    #[test]
    fn the_mouse_opens_menus_within() {
        let mut menu = nested();
        let screen = Rect::new(0, 0, 80, 20);
        let mut buf = Buffer::empty(screen);
        menu.draw(&mut buf, screen, &Colors::default(), &mut Hits::default());
        let top = menu.drawn;
        menu.hover(top.x + 2, top.y + 2);
        let opened = menu.open.as_ref().expect("roleplay opened").at;
        assert_eq!(opened, Some((top.right(), top.y + 1)));
        menu.draw(&mut buf, screen, &Colors::default(), &mut Hits::default());
        let within = menu.open.as_ref().expect("open").drawn;
        assert!(within.x >= top.right(), "beside it");
        assert_eq!(menu.click(within.x + 2, within.y + 1), Done::Chose("grin"));
        menu.hover(top.x + 2, top.y + 1);
        assert!(menu.open.is_none(), "look closes roleplay");
    }

    /// What is typed finds entries in every menu within, under their
    /// menus' names; Backspace widens it again.
    #[test]
    fn typing_finds_in_every_menu_within() {
        let mut menu = nested().finding();
        let typed = |menu: &mut Menu<&'static str>, letter: char| {
            let mut key = Key::named("KeyA");
            key.text = Some(letter);
            menu.key(&key)
        };
        assert_eq!(typed(&mut menu, 's'), Done::Open);
        assert_eq!(typed(&mut menu, 'w'), Done::Open);
        let labels: Vec<&str> = menu
            .entries
            .iter()
            .map(|entry| entry.label.as_str())
            .collect();
        assert_eq!(labels, ["roleplay › swear", "swear at"]);
        assert_eq!(menu.key(&Key::named("Enter")), Done::Chose("swear at"));
        menu.key(&Key::named("Backspace"));
        menu.key(&Key::named("Backspace"));
        assert_eq!(menu.entries.len(), 2, "all again");
        assert_eq!(menu.key(&Key::named("Backspace")), Done::Open);
    }
}
