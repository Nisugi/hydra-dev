//! A page of settings as a form: each row as its kind draws it
//! (`hydra_ui::settings`), changed with the keys.
//!
//! Up and Down mark a row; a heading is passed by. On the row marked:
//!
//! - a toggle switches with Space or Enter;
//! - a choice steps with Left and Right, or Enter lists its choices;
//! - a whole number or a number steps with Left and Right (ten steps with
//!   Shift), Enter applying it, or is typed;
//! - a slider and a time of day change as they step, so what they set is
//!   seen at once; a time of day is typed too, `14:15`;
//! - words, a list, a colour (`#rrggbb`) and a font are typed: Enter, or a
//!   character typed, edits; Enter applies, Escape drops what was typed;
//! - a row of buttons marks one with Left and Right, Space switching it;
//! - a map and a table are shown, and changed with the commands their help
//!   names.
//!
//! Delete puts a setting the page's file holds back to its default. What
//! is typed that is not of its kind is refused here, before anything is
//! asked, and why is said under the rows.

use hydra_ui::settings::{Change, Page, Row, RowKind, Value};
use hydra_ui::theme::{Token, hex, parse_hex};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use unicode_width::UnicodeWidthStr;

use crate::edit::LineEdit;
use crate::hits::Hits;
use crate::menu::{Done, Entry, Menu};
use crate::text::{Piece, wrap};
use crate::theme::{Colors, rgb};
use crate::wire::{Key, Mods};

/// What a key or a click did to a form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Did {
    /// This change is asked; whose it is, the caller says.
    Change(Change),
    /// The form took it.
    Took,
    /// Not the form's: Escape with nothing being typed, Tab.
    Not,
}

/// A line of the form as drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Line {
    /// A heading over the rows after it.
    Heading(String),
    /// A row, by its place among the page's.
    Row(usize),
    /// A table row's headings, under it.
    Headings(usize),
    /// One of a table row's rows: the row's place, and the table row's.
    Cells(usize, usize),
}

/// A value being typed, and what it was when typing began.
#[derive(Clone, Debug)]
struct Typing {
    line: LineEdit,
    began: String,
}

/// How many rows Page Up and Page Down move when nothing has been drawn.
const PAGE: usize = 10;

/// How many lines under the rows say what the row marked is: its help on
/// two, and how it is changed or why a value was refused on the third.
const FOOT: u16 = 3;

/// A page shown as a form, and what is being done to the row marked.
#[derive(Debug, Default)]
pub struct Form {
    /// The page shown, by its id: another starts at its first row.
    page: Option<String>,
    /// The row marked, by its place among the page's rows.
    marked: usize,
    /// The first line in sight.
    top: usize,
    /// How many lines were in sight when last drawn.
    visible: usize,
    /// A value being typed for the row marked.
    typing: Option<Typing>,
    /// A number stepped to on the row marked, not yet applied.
    stepped: Option<String>,
    /// The button marked, on a row of buttons.
    button: usize,
    /// The row marked's choices, listed.
    choosing: Option<Menu<String>>,
    /// Why what was typed was refused.
    pub note: Option<String>,
    /// Where each row was drawn last, by its line, for a click.
    drawn: Vec<(u16, usize)>,
}

impl Form {
    /// The form over `page`: a page not shown before starts at its first
    /// row, and the row marked is always one that can be.
    fn sync(&mut self, page: &Page) {
        if self.page.as_deref() != Some(page.id.as_str()) {
            *self = Self {
                page: Some(page.id.clone()),
                ..Self::default()
            };
        }
        let rows = selectable(page);
        if !rows.contains(&self.marked) {
            self.marked = rows
                .iter()
                .copied()
                .find(|at| *at >= self.marked)
                .or_else(|| rows.last().copied())
                .unwrap_or(0);
        }
    }

    /// Whether something is open on the row marked: a value typed, a
    /// number stepped and not yet applied, or its choices listed.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.typing.is_some() || self.choosing.is_some() || self.stepped.is_some()
    }

    /// `key` pressed on the form over `page`.
    pub fn key(&mut self, key: &Key, page: &Page) -> Did {
        self.sync(page);
        if page.problem.is_some() {
            return Did::Not;
        }
        if let Some(menu) = &mut self.choosing {
            return match menu.key(key) {
                Done::Chose(to) => {
                    self.choosing = None;
                    self.asked(page, Some(to))
                }
                Done::Closed => {
                    self.choosing = None;
                    Did::Took
                }
                Done::Open => Did::Took,
            };
        }
        if self.typing.is_some() {
            return self.typing_key(key, page);
        }
        let step = match key.name.as_str() {
            "ArrowUp" => Some(Step::Back(1)),
            "ArrowDown" => Some(Step::On(1)),
            "PageUp" => Some(Step::Back(self.page_size())),
            "PageDown" => Some(Step::On(self.page_size())),
            "Home" => Some(Step::Back(usize::MAX)),
            "End" => Some(Step::On(usize::MAX)),
            _ => None,
        };
        if let Some(step) = step {
            self.step(page, step);
            return Did::Took;
        }
        let Some(row) = page.rows.get(self.marked) else {
            return Did::Not;
        };
        if key.name == "Delete" {
            if row.here {
                return self.asked(page, None);
            }
            self.note = Some(format!("{} is its default already.", row.label));
            return Did::Took;
        }
        self.row_key(key, page, row)
    }

    /// How far Page Up and Page Down move.
    fn page_size(&self) -> usize {
        if self.visible > 1 {
            self.visible - 1
        } else {
            PAGE
        }
    }

    /// The row marked moved by `step` among those that can be marked.
    fn step(&mut self, page: &Page, step: Step) {
        let rows = selectable(page);
        let Some(last) = rows.len().checked_sub(1) else {
            return;
        };
        let at = rows.iter().position(|at| *at == self.marked).unwrap_or(0);
        let to = match step {
            Step::Back(by) => at.saturating_sub(by),
            Step::On(by) => at.saturating_add(by).min(last),
        };
        if rows[to] != self.marked {
            self.marked = rows[to];
            self.stepped = None;
            self.button = 0;
            self.note = None;
        }
    }

    /// A key on the row marked, `row`, with nothing open on it.
    fn row_key(&mut self, key: &Key, page: &Page, row: &Row) -> Did {
        let name = key.name.as_str();
        let enter = matches!(name, "Enter" | "NumpadEnter");
        let space = name == "Space";
        let sideways = matches!(name, "ArrowLeft" | "ArrowRight");
        let up = name == "ArrowRight";
        let big = key.mods.has(Mods::SHIFT);
        match &row.kind {
            RowKind::Toggle if enter || space => {
                let on = matches!(row.value, Value::On(true));
                self.asked(page, Some(if on { "off" } else { "on" }.to_owned()))
            }
            RowKind::Choice(choices) if sideways => {
                let now = shown(&row.value);
                let Some(last) = choices.len().checked_sub(1) else {
                    return Did::Took;
                };
                let at = choices.iter().position(|(choice, _)| *choice == now);
                let to = match (at, up) {
                    (Some(at), true) if at < last => at + 1,
                    (Some(at), false) if at > 0 => at - 1,
                    (Some(_), true) | (None, _) => 0,
                    (Some(_), false) => last,
                };
                self.asked(page, Some(choices[to].0.clone()))
            }
            RowKind::Choice(choices) if enter || space => {
                let now = shown(&row.value);
                let entries = choices
                    .iter()
                    .map(|(choice, called)| Entry::new(called.clone(), choice.clone()))
                    .collect();
                let mut menu = Menu::new(row.label.clone(), entries, None);
                if let Some(at) = choices.iter().position(|(choice, _)| *choice == now) {
                    menu.marked = Some(at);
                }
                self.choosing = Some(menu);
                Did::Took
            }
            RowKind::Whole { .. } | RowKind::Number { .. } => self.number_key(key, page, row),
            RowKind::Slider { .. } | RowKind::TimeOfDay if sideways => {
                let now = shown(&row.value);
                let to = stepped(&row.kind, &now, up, big);
                if to == now {
                    return Did::Took;
                }
                self.asked(page, Some(to))
            }
            RowKind::TimeOfDay if enter => {
                let now = clock(hours(&row.value));
                self.begin(now.clone(), &now);
                Did::Took
            }
            RowKind::Text | RowKind::Numbers | RowKind::Words | RowKind::Color | RowKind::Font
                if enter || space =>
            {
                let now = shown(&row.value);
                self.begin(now.clone(), &now);
                Did::Took
            }
            RowKind::Text | RowKind::Numbers | RowKind::Words | RowKind::Color | RowKind::Font => {
                match key.text {
                    Some(c) if !key.mods.commands() => {
                        let now = shown(&row.value);
                        self.begin(now.clone(), &format!("{now}{c}"));
                        Did::Took
                    }
                    _ => Did::Not,
                }
            }
            RowKind::Buttons(words) => self.buttons_key(key, page, (row, words)),
            RowKind::Map | RowKind::Table(_) if enter || space => {
                self.note = Some(format!(
                    "{} is changed with its command: {}",
                    row.label, row.help
                ));
                Did::Took
            }
            _ => Did::Not,
        }
    }

    /// A key on a row of buttons, `words`: Left and Right mark one, Space
    /// or Enter switches it, the words on then asked.
    fn buttons_key(
        &mut self,
        key: &Key,
        page: &Page,
        (row, words): (&Row, &[(String, String)]),
    ) -> Did {
        match key.name.as_str() {
            "ArrowLeft" => self.button = self.button.saturating_sub(1),
            "ArrowRight" => self.button = (self.button + 1).min(words.len().saturating_sub(1)),
            "Space" | "Enter" | "NumpadEnter" => {
                let on: &[String] = match &row.value {
                    Value::List(on) => on,
                    _ => &[],
                };
                let Some((clicked, _)) = words.get(self.button) else {
                    return Did::Took;
                };
                // Each as it was, the one marked turned over.
                let now: Vec<&str> = words
                    .iter()
                    .map(|(word, _)| word.as_str())
                    .filter(|word| on.iter().any(|one| one == word) != (word == clicked))
                    .collect();
                let to = (!now.is_empty()).then(|| now.join(","));
                return self.asked(page, to);
            }
            _ => return Did::Not,
        }
        Did::Took
    }

    /// A key on a number's row: Left and Right step it, Enter applies the
    /// step or types it, a digit begins typing a new one.
    fn number_key(&mut self, key: &Key, page: &Page, row: &Row) -> Did {
        match key.name.as_str() {
            "ArrowLeft" | "ArrowRight" => {
                let from = self.stepped.clone().unwrap_or_else(|| shown(&row.value));
                let to = stepped(
                    &row.kind,
                    &from,
                    key.name == "ArrowRight",
                    key.mods.has(Mods::SHIFT),
                );
                self.stepped = (to != shown(&row.value)).then_some(to);
                Did::Took
            }
            "Enter" | "NumpadEnter" => {
                let Some(to) = self.stepped.take() else {
                    let now = shown(&row.value);
                    self.begin(now.clone(), &now);
                    return Did::Took;
                };
                match typed(&row.kind, &to) {
                    Ok(to) => self.asked(page, Some(to)),
                    Err(why) => {
                        self.note = Some(format!("{}: {why}", row.label));
                        Did::Took
                    }
                }
            }
            "Escape" if self.stepped.is_some() => {
                self.stepped = None;
                Did::Took
            }
            _ => match key.text {
                Some(c) if (c.is_ascii_digit() || c == '.' || c == '-') && !key.mods.commands() => {
                    self.stepped = None;
                    self.begin(shown(&row.value), &c.to_string());
                    Did::Took
                }
                _ => Did::Not,
            },
        }
    }

    /// Typing begun on the row marked: `text` in the field, what it was
    /// `began`.
    fn begin(&mut self, began: String, text: &str) {
        self.note = None;
        self.typing = Some(Typing {
            line: LineEdit::of(text),
            began,
        });
    }

    /// A key while a value is typed: Enter applies it, Escape drops it,
    /// the rest edit it.
    fn typing_key(&mut self, key: &Key, page: &Page) -> Did {
        match key.name.as_str() {
            "Escape" => {
                self.typing = None;
                self.note = None;
                Did::Took
            }
            "Enter" | "NumpadEnter" => self.apply_typed(page),
            _ => {
                if let Some(typing) = &mut self.typing {
                    typing.line.key(key);
                }
                Did::Took
            }
        }
    }

    /// Text pasted: into the value typed, or beginning one on a row that
    /// is typed.
    pub fn paste(&mut self, text: &str, page: &Page) -> Did {
        self.sync(page);
        if let Some(typing) = &mut self.typing {
            typing.line.insert(text);
            return Did::Took;
        }
        let Some(row) = page.rows.get(self.marked) else {
            return Did::Not;
        };
        match row.kind {
            RowKind::Text
            | RowKind::Numbers
            | RowKind::Words
            | RowKind::Color
            | RowKind::Font
            | RowKind::Whole { .. }
            | RowKind::Number { .. }
            | RowKind::TimeOfDay => {
                let now = shown(&row.value);
                self.begin(now, "");
                if let Some(typing) = &mut self.typing {
                    typing.line.insert(text);
                }
                Did::Took
            }
            _ => Did::Not,
        }
    }

    /// The value typed applied: the change it asks, or why it was refused.
    fn apply_typed(&mut self, page: &Page) -> Did {
        let (Some(typing), Some(row)) = (&self.typing, page.rows.get(self.marked)) else {
            self.typing = None;
            return Did::Took;
        };
        let text = typing.line.text().to_owned();
        if text.trim() == typing.began.trim() {
            self.typing = None;
            return Did::Took;
        }
        match value_typed(&row.kind, &text) {
            Ok(to) => {
                self.typing = None;
                self.asked(page, to)
            }
            Err(why) => {
                self.note = Some(format!("{}: {why}", row.label));
                Did::Took
            }
        }
    }

    /// The row marked on `page` asked to be `to`; `None`, its default.
    fn asked(&mut self, page: &Page, to: Option<String>) -> Did {
        self.stepped = None;
        self.note = None;
        let Some(row) = page.rows.get(self.marked) else {
            return Did::Took;
        };
        Did::Change(Change {
            character: String::new(),
            page: page.id.clone(),
            key: row.key.clone(),
            to,
        })
    }

    /// A click at `col`, `row` on the form over `page`: a row marked, or,
    /// on the row marked, what Enter does there.
    pub fn click(&mut self, col: u16, row: u16, page: &Page) -> Did {
        self.sync(page);
        if let Some(menu) = &mut self.choosing {
            return match menu.click(col, row) {
                Done::Chose(to) => {
                    self.choosing = None;
                    self.asked(page, Some(to))
                }
                Done::Closed => {
                    self.choosing = None;
                    Did::Took
                }
                Done::Open => Did::Took,
            };
        }
        let Some(&(_, at)) = self.drawn.iter().find(|(y, _)| *y == row) else {
            return Did::Not;
        };
        if at != self.marked {
            self.marked = at;
            self.typing = None;
            self.stepped = None;
            self.button = 0;
            self.note = None;
            return Did::Took;
        }
        if self.typing.is_some() {
            return Did::Took;
        }
        self.key(&Key::named("Enter"), page)
    }

    /// The wheel turned over the form: the row marked moved.
    pub fn wheel(&mut self, up: bool, page: &Page) {
        self.sync(page);
        if self.typing.is_none() && self.choosing.is_none() {
            self.step(page, if up { Step::Back(1) } else { Step::On(1) });
        }
    }

    /// Draw `page` as the form in `area`: where the cursor goes, while a
    /// value is typed.
    pub fn draw(
        &mut self,
        buf: &mut Buffer,
        area: Rect,
        page: &Page,
        (colors, hits): (&Colors, &mut Hits),
    ) -> Option<(u16, u16)> {
        self.sync(page);
        self.drawn.clear();
        if area.height < 2 || area.width < 4 {
            return None;
        }
        put(
            buf,
            area,
            0,
            &page.title,
            colors.text(Token::Accent).add_modifier(Modifier::BOLD),
        );
        put(
            buf,
            area,
            1,
            &format!(
                "Saved in {}; a change takes effect {}.",
                page.file, page.takes
            ),
            colors.muted(),
        );
        if let Some(problem) = &page.problem {
            put(buf, area, 3, problem, colors.text(Token::Wrong));
            return None;
        }
        let body = Rect::new(
            area.x,
            area.y + 3,
            area.width,
            area.height.saturating_sub(3 + FOOT),
        );
        let lines = lines(page);
        self.visible = usize::from(body.height).max(1);
        self.scroll_to_marked(&lines);
        let widths = Widths::of(page, area.width);
        let mut cursor = None;
        for (row_y, line) in lines.iter().skip(self.top).take(self.visible).enumerate() {
            let y = body.y + u16::try_from(row_y).unwrap_or(0);
            match line {
                Line::Heading(heading) => {
                    buf.set_stringn(
                        area.x,
                        y,
                        heading,
                        usize::from(area.width),
                        colors.text(Token::Accent).add_modifier(Modifier::BOLD),
                    );
                }
                Line::Row(at) => {
                    if let Some(row) = page.rows.get(*at) {
                        self.drawn.push((y, *at));
                        let drawn = self.row_drawn(buf, (area.x, y, widths), (*at, row), colors);
                        cursor = cursor.or(drawn);
                    }
                }
                Line::Headings(at) => {
                    if let Some(RowKind::Table(headings)) = page.rows.get(*at).map(|row| &row.kind)
                    {
                        let text = format!("  {}", headings.join(" │ "));
                        let x = area.x + widths.label;
                        buf.set_stringn(x, y, text, usize::from(widths.rest()), colors.muted());
                    }
                }
                Line::Cells(at, cells) => {
                    if let Some(Value::Table(rows)) = page.rows.get(*at).map(|row| &row.value)
                        && let Some(cells) = rows.get(*cells)
                    {
                        let text = format!("  {}", cells.join(" │ "));
                        let x = area.x + widths.label;
                        buf.set_stringn(x, y, text, usize::from(widths.rest()), colors.canvas());
                    }
                }
            }
        }
        self.foot(buf, area, page, colors);
        if let Some(menu) = &mut self.choosing {
            menu.draw(buf, area, colors, hits);
            return None;
        }
        cursor
    }

    /// The first line in sight moved so the row marked shows, with the
    /// heading over it when it is the first under one.
    fn scroll_to_marked(&mut self, lines: &[Line]) {
        let Some(at) = lines
            .iter()
            .position(|line| *line == Line::Row(self.marked))
        else {
            return;
        };
        if at < self.top {
            let headed = at > 0 && matches!(lines[at - 1], Line::Heading(_));
            self.top = at - usize::from(headed);
        } else if at >= self.top + self.visible {
            self.top = at + 1 - self.visible;
        }
        self.top = self.top.min(lines.len().saturating_sub(1));
    }

    /// One row drawn at `x`, `y`: its label, marked when it is; its value as
    /// its kind shows it, or the value typed; and where it came from. Where
    /// the cursor goes, while its value is typed.
    fn row_drawn(
        &self,
        buf: &mut Buffer,
        (x, y, widths): (u16, u16, Widths),
        (at, row): (usize, &Row),
        colors: &Colors,
    ) -> Option<(u16, u16)> {
        let marked = at == self.marked;
        let label = if marked {
            colors.chosen()
        } else {
            colors.canvas()
        };
        if marked {
            buf.set_style(Rect::new(x, y, widths.label, 1), label);
        }
        buf.set_stringn(
            x,
            y,
            format!(" {}", row.label),
            usize::from(widths.label.saturating_sub(1)),
            label,
        );
        let value_x = x + widths.label;
        let mut cursor = None;
        if let (Some(typing), true) = (&self.typing, marked) {
            let field = colors.text(Token::Text).bg(colors.color(Token::Inset));
            buf.set_style(Rect::new(value_x, y, widths.value, 1), field);
            let (text, col) = typing
                .line
                .shown(usize::from(widths.value.saturating_sub(1)));
            buf.set_stringn(value_x, y, &text, usize::from(widths.value), field);
            cursor = Some((value_x + u16::try_from(col).unwrap_or(0), y));
        } else {
            let mut col = 0u16;
            for (text, style) in self.value_pieces(row, marked, colors) {
                if col >= widths.value {
                    break;
                }
                let (end, _) = buf.set_stringn(
                    value_x + col,
                    y,
                    &text,
                    usize::from(widths.value - col),
                    style,
                );
                col = end.saturating_sub(value_x);
            }
        }
        let (from, style) = if row.here {
            ("set here".to_owned(), colors.text(Token::Accent))
        } else {
            (
                row.from.clone().unwrap_or_else(|| "default".to_owned()),
                colors.muted(),
            )
        };
        buf.set_stringn(
            value_x + widths.value,
            y,
            format!(" {from}"),
            usize::from(widths.from),
            style,
        );
        cursor
    }

    /// A row's value as its kind shows it, in pieces.
    fn value_pieces(&self, row: &Row, marked: bool, colors: &Colors) -> Vec<(String, Style)> {
        let text = colors.canvas();
        let muted = colors.muted();
        let accent = colors.text(Token::Accent);
        let or_none = |value: String, none: &str| {
            if value.is_empty() {
                vec![(none.to_owned(), muted)]
            } else {
                vec![(value, text)]
            }
        };
        match &row.kind {
            RowKind::Toggle => {
                if matches!(row.value, Value::On(true)) {
                    vec![("[x] on".to_owned(), accent)]
                } else {
                    vec![("[ ] off".to_owned(), muted)]
                }
            }
            RowKind::Choice(choices) => {
                let now = shown(&row.value);
                let called = choices
                    .iter()
                    .find(|(choice, _)| *choice == now)
                    .map_or(now.clone(), |(_, called)| called.clone());
                if marked {
                    vec![(format!("‹ {called} ›"), accent)]
                } else {
                    vec![(called, text)]
                }
            }
            RowKind::Whole { .. } | RowKind::Number { .. } => match (&self.stepped, marked) {
                (Some(stepped), true) => vec![
                    (format!("‹ {stepped} ›"), accent),
                    ("  Enter applies".to_owned(), muted),
                ],
                _ => or_none(shown(&row.value), "(none)"),
            },
            RowKind::Slider { min, max, .. } => {
                let now = shown(&row.value);
                let n = now.trim().parse::<f64>().unwrap_or(*min);
                let mut pieces = vec![(format!("{now} "), text)];
                pieces.extend(gauge((n - min) / (max - min), colors));
                pieces
            }
            RowKind::TimeOfDay => {
                let hours = hours(&row.value);
                let mut pieces = vec![(format!("{} ", clock(hours)), text)];
                pieces.extend(gauge(hours / 24.0, colors));
                pieces
            }
            RowKind::Text | RowKind::Numbers | RowKind::Words => {
                or_none(shown(&row.value), "(none)")
            }
            RowKind::Font => or_none(shown(&row.value), "(the theme's)"),
            RowKind::Map => or_none(shown(&row.value), "none"),
            RowKind::Color => {
                let now = shown(&row.value);
                match parse_hex(&now) {
                    Some(color) => vec![
                        ("██".to_owned(), Style::new().fg(rgb(color))),
                        (format!(" {}", hex(color)), text),
                    ],
                    None => or_none(now, "(none)"),
                }
            }
            RowKind::Table(_) => {
                let rows = match &row.value {
                    Value::Table(rows) => rows.len(),
                    _ => 0,
                };
                vec![(
                    match rows {
                        1 => "1 row".to_owned(),
                        n => format!("{n} rows"),
                    },
                    muted,
                )]
            }
            RowKind::Buttons(words) => self.buttons_pieces((row, words), marked, colors),
            RowKind::Heading => Vec::new(),
        }
    }

    /// A row of buttons, `words`, as pieces: each lit when it is on, the
    /// one marked chosen while the row is.
    fn buttons_pieces(
        &self,
        (row, words): (&Row, &[(String, String)]),
        marked: bool,
        colors: &Colors,
    ) -> Vec<(String, Style)> {
        let on: &[String] = match &row.value {
            Value::List(on) => on,
            _ => &[],
        };
        let mut pieces = Vec::new();
        for (at, (word, called)) in words.iter().enumerate() {
            let lit = on.contains(word);
            let style = if marked && at == self.button {
                colors.chosen()
            } else if lit {
                colors.text(Token::Accent)
            } else {
                colors.muted()
            };
            let mark = if lit { "[x]" } else { "[ ]" };
            if at > 0 {
                pieces.push(("  ".to_owned(), colors.canvas()));
            }
            pieces.push((format!("{mark} {called}"), style));
        }
        pieces
    }

    /// Under the rows: the row marked's help, and how it is changed or why
    /// a value was refused.
    fn foot(&self, buf: &mut Buffer, area: Rect, page: &Page, colors: &Colors) {
        let Some(row) = page.rows.get(self.marked) else {
            return;
        };
        let first = area.height.saturating_sub(FOOT);
        let help = wrap(&[Piece::new(row.help.clone(), colors.muted())], area.width);
        for (at, line) in help.iter().take(2).enumerate() {
            let y = first + u16::try_from(at).unwrap_or(0);
            let text: String = line.iter().map(|piece| piece.text.as_str()).collect();
            put(buf, area, y, &text, colors.muted());
        }
        let last = area.height.saturating_sub(1);
        match &self.note {
            Some(note) => put(buf, area, last, note, colors.text(Token::Wrong)),
            None => put(
                buf,
                area,
                last,
                &hint(row, self.typing.is_some(), self.stepped.is_some()),
                colors.text(Token::Link),
            ),
        }
    }
}

/// A move of the row marked.
#[derive(Clone, Copy, Debug)]
enum Step {
    /// Back this many rows.
    Back(usize),
    /// On this many.
    On(usize),
}

/// How wide each column of the rows is.
#[derive(Clone, Copy, Debug)]
struct Widths {
    label: u16,
    value: u16,
    from: u16,
}

impl Widths {
    /// The columns of `page`'s rows in `width`: the labels as wide as the
    /// widest, up to two fifths; where each came from at its right; the
    /// value between.
    fn of(page: &Page, width: u16) -> Self {
        let widest = page
            .rows
            .iter()
            .filter(|row| row.kind != RowKind::Heading)
            .map(|row| row.label.width() + 3)
            .max()
            .unwrap_or(8);
        let label = u16::try_from(widest)
            .unwrap_or(u16::MAX)
            .clamp(8.min(width), (width / 5 * 2).max(8.min(width)));
        let from = 14.min(width / 5);
        let value = width.saturating_sub(label + from);
        Self { label, value, from }
    }

    /// The value's and where-from's width together.
    const fn rest(self) -> u16 {
        self.value + self.from
    }
}

/// `page`'s lines: its headings, its rows, and a table row's rows under
/// it. Where a page's settings are in several tables (`table.key`), each
/// table's name heads its rows.
fn lines(page: &Page) -> Vec<Line> {
    let tables = page
        .rows
        .iter()
        .filter_map(|row| row.key.split_once('.').map(|(table, _)| table))
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    let mut lines = Vec::new();
    let mut table = None;
    for (at, row) in page.rows.iter().enumerate() {
        if row.kind == RowKind::Heading {
            lines.push(Line::Heading(row.label.clone()));
            continue;
        }
        let this = row.key.split_once('.').map(|(table, _)| table);
        if tables > 1
            && let Some(name) = this
            && this != table
        {
            lines.push(Line::Heading(name.to_owned()));
        }
        table = this;
        lines.push(Line::Row(at));
        if let (RowKind::Table(_), Value::Table(rows)) = (&row.kind, &row.value) {
            lines.push(Line::Headings(at));
            lines.extend((0..rows.len()).map(|cells| Line::Cells(at, cells)));
        }
    }
    lines
}

/// The rows of `page` that can be marked: all but its headings.
fn selectable(page: &Page) -> Vec<usize> {
    page.rows
        .iter()
        .enumerate()
        .filter(|(_, row)| row.kind != RowKind::Heading)
        .map(|(at, _)| at)
        .collect()
}

/// `text` on line `y` of `area`, cut at its edge.
fn put(buf: &mut Buffer, area: Rect, y: u16, text: &str, style: Style) {
    if y < area.height {
        buf.set_stringn(area.x, area.y + y, text, usize::from(area.width), style);
    }
}

/// How the row marked is changed, in a line.
fn hint(row: &Row, typing: bool, stepped: bool) -> String {
    let how = if typing {
        "Enter applies; Escape drops what was typed."
    } else if stepped {
        "Enter applies; Escape drops it."
    } else {
        match &row.kind {
            RowKind::Toggle => "Space switches it.",
            RowKind::Choice(_) => "Left and Right choose; Enter lists the choices.",
            RowKind::Whole { .. } | RowKind::Number { .. } => {
                "Left and Right step it (Shift: ten), or type a number."
            }
            RowKind::Slider { .. } => "Left and Right move it (Shift: ten steps).",
            RowKind::TimeOfDay => "Left and Right move it a quarter hour; Enter types a time.",
            RowKind::Text | RowKind::Font => "Enter, or typing, edits it.",
            RowKind::Numbers => "Enter edits it: whole numbers, commas between.",
            RowKind::Words => "Enter edits it: words, commas between.",
            RowKind::Color => "Enter edits it: a colour, #rrggbb.",
            RowKind::Map | RowKind::Table(_) => "Changed with its command: its help says which.",
            RowKind::Buttons(_) => "Left and Right mark a word; Space switches it.",
            RowKind::Heading => "",
        }
    };
    if row.here && !typing {
        format!("{how} Delete puts it back to its default.")
    } else {
        how.to_owned()
    }
}

/// A part from 0 to 1 as a bar ten cells long.
fn gauge(part: f64, colors: &Colors) -> [(String, Style); 2] {
    let part = if part.is_finite() {
        part.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let filled = (0..10u8)
        .filter(|cell| (f64::from(*cell) + 0.5) / 10.0 < part)
        .count();
    [
        ("━".repeat(filled), colors.text(Token::Accent)),
        ("─".repeat(10 - filled), colors.text(Token::Line)),
    ]
}

/// A value as a field shows it: a list's items joined by commas.
#[must_use]
fn shown(value: &Value) -> String {
    match value {
        Value::Unset => String::new(),
        Value::On(on) => on.to_string(),
        Value::Text(text) => text.clone(),
        Value::List(items) => items.join(", "),
        Value::Map(pairs) => pairs
            .iter()
            .map(|(name, value)| format!("{name} = {value}"))
            .collect::<Vec<_>>()
            .join(", "),
        Value::Table(rows) => rows
            .iter()
            .map(|cells| cells.join(" | "))
            .collect::<Vec<_>>()
            .join(", "),
    }
}

/// What was typed for a setting of `kind`, as the change writes it: a
/// colour `#rrggbb`, a font by its name or none for the theme's, a time of
/// day as hours, and the rest as [`typed`] writes them.
///
/// # Errors
///
/// What was typed is not of that kind, in words for the player.
fn value_typed(kind: &RowKind, text: &str) -> Result<Option<String>, String> {
    let text = text.trim();
    match kind {
        RowKind::Color => {
            let written = if text.starts_with('#') {
                text.to_owned()
            } else {
                format!("#{text}")
            };
            parse_hex(&written)
                .map(|color| Some(hex(color)))
                .ok_or_else(|| "a colour written #rrggbb".to_owned())
        }
        RowKind::Font => Ok((!text.is_empty()).then(|| text.to_owned())),
        RowKind::TimeOfDay => clock_read(text)
            .filter(|hours| (0.0..=24.0).contains(hours))
            .map(|hours| Some(written(hours, 0.0, 0.25)))
            .ok_or_else(|| "a time of day, as 14:15".to_owned()),
        kind => typed(kind, text).map(Some),
    }
}

/// What was typed for a setting of `kind`, written as it would be typed
/// after the setting's own command: a number as it is, words quoted, a list
/// in brackets.
///
/// # Errors
///
/// What was typed is not of that kind, in words for the player.
fn typed(kind: &RowKind, text: &str) -> Result<String, String> {
    let text = text.trim();
    let items = || {
        text.split([',', ' '])
            .map(str::trim)
            .filter(|item| !item.is_empty())
    };
    match kind {
        RowKind::Whole { min, max } => match text.parse::<u32>() {
            Ok(n) if (*min..=*max).contains(&n) => Ok(n.to_string()),
            _ => Err(format!("a whole number from {min} to {max}")),
        },
        RowKind::Number { min, max } | RowKind::Slider { min, max, .. } => {
            match text.parse::<f64>() {
                Ok(n) if (*min..=*max).contains(&n) => Ok(text.to_owned()),
                _ => Err(format!("a number from {min} to {max}")),
            }
        }
        RowKind::Text => Ok(quoted(text)),
        RowKind::Numbers => {
            let numbers: Result<Vec<u32>, _> = items().map(str::parse::<u32>).collect();
            numbers
                .map(|numbers| {
                    let listed: Vec<String> = numbers.iter().map(u32::to_string).collect();
                    format!("[{}]", listed.join(", "))
                })
                .map_err(|_| "whole numbers, separated by commas".to_owned())
        }
        RowKind::Words => {
            let words: Vec<String> = text
                .split(',')
                .map(str::trim)
                .filter(|word| !word.is_empty())
                .map(quoted)
                .collect();
            Ok(format!("[{}]", words.join(", ")))
        }
        RowKind::Toggle
        | RowKind::Map
        | RowKind::Choice(_)
        | RowKind::Color
        | RowKind::Font
        | RowKind::Table(_)
        | RowKind::TimeOfDay
        | RowKind::Buttons(_)
        | RowKind::Heading => Err("changed another way".to_owned()),
    }
}

/// `text` as a TOML string: in quotes, a quote or a backslash in it escaped.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// A number's value `from` moved a step up or down (`up`), ten steps when
/// `big`, kept from its least to its most, as the change writes it.
fn stepped(kind: &RowKind, from: &str, up: bool, big: bool) -> String {
    let (min, max, step) = match kind {
        RowKind::Whole { min, max } => {
            let n = from.trim().parse::<u32>().unwrap_or(*min);
            let by = if big { 10 } else { 1 };
            let n = if up {
                n.saturating_add(by)
            } else {
                n.saturating_sub(by)
            };
            return n.min(*max).max(*min).to_string();
        }
        RowKind::Number { min, max } => (*min, *max, number_step(*min, *max)),
        RowKind::Slider { min, max, step } => (*min, *max, *step),
        RowKind::TimeOfDay => (0.0, 24.0, 0.25),
        _ => return from.to_owned(),
    };
    let n = from
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
        .unwrap_or(min);
    let by = if big { step * 10.0 } else { step };
    let n = if up { n + by } else { n - by };
    written(n.min(max).max(min), min, step)
}

/// One step of a number from `min` to `max`: a power of ten near a tenth
/// of its span.
fn number_step(min: f64, max: f64) -> f64 {
    let span = max - min;
    if span.is_finite() && span > 0.0 {
        10f64.powf((span / 10.0).log10().floor())
    } else {
        1.0
    }
}

/// `n` on a step of `step` from `min`, as the change writes it: no more
/// figures than it needs.
fn written(n: f64, min: f64, step: f64) -> String {
    let n = if step > 0.0 {
        min + ((n - min) / step).round() * step
    } else {
        n
    };
    let text = format!("{n:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

/// A time of day's value: hours from midnight, noon for none.
fn hours(value: &Value) -> f64 {
    shown(value)
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|hours| hours.is_finite())
        .unwrap_or(12.0)
        .clamp(0.0, 24.0)
}

/// `hours` from midnight as a clock reads them: `14:15`.
fn clock(hours: f64) -> String {
    let whole = hours.floor();
    let minutes = ((hours - whole) * 60.0).round();
    format!("{whole:02.0}:{minutes:02.0}")
}

/// A time of day typed as a clock reads it (`14:15`) or as hours
/// (`14.25`): hours from midnight.
fn clock_read(text: &str) -> Option<f64> {
    let text = text.trim();
    match text.split_once(':') {
        Some((hours, minutes)) => {
            Some(hours.trim().parse::<f64>().ok()? + minutes.trim().parse::<f64>().ok()? / 60.0)
        }
        None => text.parse().ok(),
    }
    .filter(|hours| hours.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(key: &str, kind: RowKind, value: Value) -> Row {
        Row {
            key: key.to_owned(),
            label: key.to_owned(),
            help: format!("What {key} does."),
            kind,
            value,
            here: false,
            from: None,
        }
    }

    fn page(rows: Vec<Row>) -> Page {
        Page {
            id: "test".to_owned(),
            title: "Test".to_owned(),
            file: "test.toml".to_owned(),
            takes: "at once".to_owned(),
            problem: None,
            rows,
        }
    }

    fn text(value: &str) -> Value {
        Value::Text(value.to_owned())
    }

    /// The value of the change a form asks; what it did instead, when it
    /// asks none.
    fn to(did: Did) -> Result<Option<String>, Did> {
        match did {
            Did::Change(change) => Ok(change.to),
            other => Err(other),
        }
    }

    fn keys(form: &mut Form, page: &Page, keys: &[Key]) -> Did {
        let mut did = Did::Not;
        for key in keys {
            did = form.key(key, page);
        }
        did
    }

    fn typing(text: &str) -> Vec<Key> {
        text.chars().map(Key::typing).collect()
    }

    fn named(name: &str) -> Key {
        Key::named(name)
    }

    fn ctrl(name: &str) -> Key {
        Key {
            name: name.to_owned(),
            text: None,
            mods: Mods(Mods::CTRL),
        }
    }

    /// A toggle switches with Space; Up and Down pass a heading by.
    #[test]
    fn a_toggle_switches_and_a_heading_is_passed_by() {
        let page = page(vec![
            row("log", RowKind::Toggle, Value::On(true)),
            row("Sounds", RowKind::Heading, Value::Unset),
            row("loud", RowKind::Toggle, Value::On(false)),
        ]);
        let mut form = Form::default();
        assert_eq!(
            to(form.key(&named("Space"), &page)),
            Ok(Some("off".to_owned()))
        );
        assert_eq!(form.key(&named("ArrowDown"), &page), Did::Took);
        assert_eq!(form.marked, 2, "past the heading");
        let did = form.key(&named("Enter"), &page);
        let Did::Change(change) = did else {
            panic!("a change: {did:?}");
        };
        assert_eq!(
            (change.page.as_str(), change.key.as_str()),
            ("test", "loud")
        );
        assert_eq!(change.to.as_deref(), Some("on"));
        assert_eq!(form.key(&named("Escape"), &page), Did::Not, "the caller's");
    }

    /// A whole number steps and applies on Enter, or is typed; one out of
    /// its range is refused and said.
    #[test]
    fn a_whole_number_steps_or_is_typed() {
        let page = page(vec![row(
            "volume",
            RowKind::Whole { min: 0, max: 100 },
            text("50"),
        )]);
        let mut form = Form::default();
        let right = named("ArrowRight");
        assert_eq!(keys(&mut form, &page, &[right.clone(), right]), Did::Took);
        assert_eq!(form.stepped.as_deref(), Some("52"));
        assert_eq!(
            to(form.key(&named("Enter"), &page)),
            Ok(Some("52".to_owned()))
        );
        let mut typed = typing("75");
        typed.push(named("Enter"));
        assert_eq!(
            to(keys(&mut form, &page, &typed)),
            Ok(Some("75".to_owned()))
        );
        let mut typed = typing("150");
        typed.push(named("Enter"));
        assert_eq!(keys(&mut form, &page, &typed), Did::Took);
        assert!(
            form.note
                .as_deref()
                .is_some_and(|note| note.contains("0 to 100"))
        );
        assert_eq!(form.key(&named("Escape"), &page), Did::Took, "dropped");
        assert!(!form.busy());
    }

    /// Words are typed and quoted; a list of words is bracketed; Escape
    /// drops what was typed.
    #[test]
    fn words_and_lists_are_typed() {
        let page = page(vec![
            row("name", RowKind::Text, text("Ashryn")),
            row("loot", RowKind::Words, Value::List(vec!["gem".to_owned()])),
            row("spells", RowKind::Numbers, Value::List(Vec::new())),
        ]);
        let mut form = Form::default();
        let did = keys(
            &mut form,
            &page,
            &[named("Enter"), Key::typing('x'), named("Enter")],
        );
        assert_eq!(to(did), Ok(Some("\"Ashrynx\"".to_owned())));
        form.key(&named("ArrowDown"), &page);
        let mut typed = vec![named("Enter"), ctrl("KeyU")];
        typed.extend(typing("gem, box"));
        typed.push(named("Enter"));
        assert_eq!(
            to(keys(&mut form, &page, &typed)),
            Ok(Some(r#"["gem", "box"]"#.to_owned()))
        );
        form.key(&named("ArrowDown"), &page);
        let mut typed = typing("101 107");
        typed.push(named("Enter"));
        assert_eq!(
            to(keys(&mut form, &page, &typed)),
            Ok(Some("[101, 107]".to_owned()))
        );
        let did = keys(&mut form, &page, &[Key::typing('9'), named("Escape")]);
        assert_eq!(did, Did::Took);
        assert!(!form.busy(), "dropped");
    }

    /// A choice steps with Left and Right, round; Enter lists its choices,
    /// one chosen asked.
    #[test]
    fn a_choice_steps_or_is_listed() {
        let choices = vec![
            ("left".to_owned(), "Left".to_owned()),
            ("right".to_owned(), "Right".to_owned()),
            ("up".to_owned(), "Up".to_owned()),
        ];
        let page = page(vec![row("fill", RowKind::Choice(choices), text("up"))]);
        let mut form = Form::default();
        assert_eq!(
            to(form.key(&named("ArrowRight"), &page)),
            Ok(Some("left".to_owned())),
            "round"
        );
        assert_eq!(
            to(form.key(&named("ArrowLeft"), &page)),
            Ok(Some("right".to_owned()))
        );
        assert_eq!(form.key(&named("Enter"), &page), Did::Took);
        assert!(form.busy(), "listed");
        let did = keys(&mut form, &page, &[named("ArrowDown"), named("Enter")]);
        assert_eq!(to(did), Ok(Some("left".to_owned())), "from up, round");
        assert!(!form.busy());
    }

    /// A colour is typed `#rrggbb`, its `#` added; one that is no colour is
    /// refused. Delete puts a setting the file holds back to its default.
    #[test]
    fn a_colour_is_typed_and_a_default_put_back() {
        let mut accent = row("accent", RowKind::Color, text("#112233"));
        accent.here = true;
        let page = page(vec![accent]);
        let mut form = Form::default();
        let mut typed = vec![named("Enter"), ctrl("KeyU")];
        typed.extend(typing("FF8800"));
        typed.push(named("Enter"));
        assert_eq!(
            to(keys(&mut form, &page, &typed)),
            Ok(Some("#ff8800".to_owned()))
        );
        let mut typed = vec![named("Enter"), ctrl("KeyU")];
        typed.extend(typing("zz"));
        typed.push(named("Enter"));
        assert_eq!(keys(&mut form, &page, &typed), Did::Took);
        assert!(form.note.is_some());
        form.key(&named("Escape"), &page);
        assert_eq!(to(form.key(&named("Delete"), &page)), Ok(None));
    }

    /// A slider and a time of day change as they step; a time is typed as
    /// a clock reads it.
    #[test]
    fn a_slider_and_a_time_change_as_they_step() {
        let page = page(vec![
            row(
                "light",
                RowKind::Slider {
                    min: 0.0,
                    max: 1.0,
                    step: 0.1,
                },
                text("0.5"),
            ),
            row("dawn", RowKind::TimeOfDay, text("14")),
        ]);
        let mut form = Form::default();
        assert_eq!(
            to(form.key(&named("ArrowRight"), &page)),
            Ok(Some("0.6".to_owned()))
        );
        form.key(&named("ArrowDown"), &page);
        assert_eq!(
            to(form.key(&named("ArrowLeft"), &page)),
            Ok(Some("13.75".to_owned()))
        );
        let mut typed = vec![named("Enter"), ctrl("KeyU")];
        typed.extend(typing("6:30"));
        typed.push(named("Enter"));
        assert_eq!(
            to(keys(&mut form, &page, &typed)),
            Ok(Some("6.5".to_owned()))
        );
    }

    /// A row of buttons marks one with the arrows, Space switching it; a
    /// map is only shown.
    #[test]
    fn buttons_switch_and_a_map_is_shown() {
        let words = vec![
            ("stunned".to_owned(), "Stunned".to_owned()),
            ("webbed".to_owned(), "Webbed".to_owned()),
        ];
        let page = page(vec![
            row(
                "statuses",
                RowKind::Buttons(words),
                Value::List(vec!["stunned".to_owned()]),
            ),
            row(
                "targets",
                RowKind::Map,
                Value::Map(vec![("kobold".to_owned(), "1".to_owned())]),
            ),
        ]);
        let mut form = Form::default();
        let did = keys(&mut form, &page, &[named("ArrowRight"), named("Space")]);
        assert_eq!(to(did), Ok(Some("stunned,webbed".to_owned())));
        assert_eq!(to(form.key(&named("ArrowLeft"), &page)), Err(Did::Took));
        assert_eq!(to(form.key(&named("Space"), &page)), Ok(None), "none on");
        form.key(&named("ArrowDown"), &page);
        assert_eq!(form.key(&named("Enter"), &page), Did::Took);
        assert!(form.note.is_some(), "its command named");
    }

    /// A form drawn shows each row's label, its value and where it came
    /// from; a value typed puts the cursor in it.
    #[test]
    fn a_form_is_drawn() {
        let mut held = row("Theme", RowKind::Text, text("Despana"));
        held.here = true;
        let page = page(vec![row("log", RowKind::Toggle, Value::On(true)), held]);
        let area = Rect::new(0, 0, 60, 12);
        let mut buf = Buffer::empty(area);
        let mut form = Form::default();
        let colors = Colors::default();
        let cursor = form.draw(&mut buf, area, &page, (&colors, &mut Hits::default()));
        assert_eq!(cursor, None);
        let lines: Vec<String> = (0..area.height)
            .map(|y| {
                (0..area.width)
                    .map(|x| buf[(x, y)].symbol().to_owned())
                    .collect()
            })
            .collect();
        assert!(lines[0].starts_with("Test"), "{lines:?}");
        assert!(
            lines[3].contains("log") && lines[3].contains("[x] on"),
            "{lines:?}"
        );
        assert!(
            lines[4].contains("Despana") && lines[4].contains("set here"),
            "{lines:?}"
        );
        form.key(&named("ArrowDown"), &page);
        form.key(&named("Enter"), &page);
        let cursor = form.draw(&mut buf, area, &page, (&colors, &mut Hits::default()));
        assert_eq!(cursor.map(|(_, y)| y), Some(4));
        assert_eq!(
            form.click(2, 3, &page),
            Did::Took,
            "a click marks another row"
        );
        assert_eq!(form.marked, 0);
    }
}
