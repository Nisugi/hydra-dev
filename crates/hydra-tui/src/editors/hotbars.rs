//! The hotbars editor, over a terminal's screen: over a character's, its
//! bars -- every character's with its own over them, each marked whose --
//! and over the hub's, every character's alone. A bar's name, whose it is,
//! its grid and its buttons; a button's label, command, nickname, key and
//! id. A bar is saved whole to the file it is kept in, the rest of that
//! file as it was, and written at once, so a key pressing it sends what
//! was saved. A button's icon is a picture, named here by its file.
//!
//! In the bars the arrows choose; Enter opens one; `n` begins a new one;
//! Delete takes one away once `y` says so.
//!
//! In a bar the arrows and Tab go between its rows -- its name, whose it
//! is, its rows and columns, then each button and *Add a button*; Enter on
//! a button opens it, on *Add a button* adds one; Delete takes the button
//! chosen off; Space or the left and right arrows turn whose it is; Ctrl+S
//! saves the bar; Escape goes back to the bars, what was not saved let go.
//!
//! In a button the arrows and Tab go between its rows, each typed into,
//! `\r` between two lines of its command; Enter or Escape goes back to the
//! bar, Ctrl+S saves it.

use std::path::{Path, PathBuf};

use hydra_board::hotbars::{hotbars_paths, put_bar, remove_bar, save_bar, take_bar};
use hydra_ui::hotbar::{Art, Bar, Button, HotbarFile};
use hydra_ui::theme::Token;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::Context;
use crate::edit::LineEdit;
use crate::hits::Hits;
use crate::overlay::{Next, Overlay, say};
use crate::text::{Piece, draw_row};
use crate::theme::Colors;
use crate::wire::{Key, Mods};

/// The hotbars editor opened over seat `seat`'s screen, for its
/// character's bars, or the hub's, for every character's.
#[must_use]
pub fn open(seat: Option<u32>, context: &Context) -> Next {
    let seats = context.sessions.seats();
    let found = seat.and_then(|id| crate::seat::find(&seats, id));
    let editor = match found {
        Some(seat) => {
            let [every, own] = hotbars_paths(&context.data, seat.instance.as_deref(), &seat.name);
            Editor::new(every, Some((seat.name.clone(), own)))
        }
        None => Editor::new(context.data.join(hydra_ui::hotbar::FILE), None),
    };
    Next::Instead(Box::new(editor))
}

/// The columns a row's label takes.
const LABEL: usize = 14;

/// A bar's own rows, before its buttons.
const BAR_ROWS: [&str; 4] = ["Name", "Kept for", "Rows", "Columns"];

/// A button's rows.
const BUTTON_ROWS: [&str; 5] = ["Label", "Command", "Nickname", "Key", "Id"];

/// A hotbars file, and its bars as read and as saved here since.
#[derive(Debug)]
struct Kept {
    path: PathBuf,
    bars: Result<HotbarFile, String>,
}

impl Kept {
    fn read(path: PathBuf) -> Self {
        let bars = HotbarFile::load(&path);
        Self { path, bars }
    }
}

/// A button as its form edits it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ButtonForm {
    /// The button's place in the bar's list.
    index: usize,
    /// The row chosen.
    at: usize,
    /// Its label, command, nickname, key and id.
    fields: [LineEdit; 5],
}

impl ButtonForm {
    /// The button `button`, at `index` in its bar, in the form.
    fn of(index: usize, button: &Button) -> Self {
        Self {
            index,
            at: 0,
            fields: [
                LineEdit::of(&button.label),
                LineEdit::of(&button.command.replace('\r', "\\r")),
                LineEdit::of(button.nickname.as_deref().unwrap_or_default()),
                LineEdit::of(button.hotkey.as_deref().unwrap_or_default()),
                LineEdit::of(&button.id),
            ],
        }
    }

    /// `button` as the form says.
    fn apply(&self, button: &mut Button) {
        let given = |edit: &LineEdit| {
            let text = edit.text().trim();
            (!text.is_empty()).then(|| text.to_owned())
        };
        let [label, command, nickname, hotkey, id] = &self.fields;
        label.text().clone_into(&mut button.label);
        button.command = command.text().replace("\\r", "\r");
        button.nickname = given(nickname);
        button.hotkey = given(hotkey);
        if let Some(id) = given(id) {
            button.id = id;
        }
    }
}

/// A bar as its form edits it.
#[derive(Clone, Debug, PartialEq)]
struct BarForm {
    /// The bar as kept: its name, and whether it is the character's own;
    /// `None` for a new one.
    was: Option<(String, bool)>,
    /// The bar as it was when chosen or last saved, and whose.
    kept: (Bar, bool),
    /// The bar, its buttons as the form has them.
    draft: Bar,
    name: LineEdit,
    /// Kept in the character's own file.
    own: bool,
    rows: LineEdit,
    columns: LineEdit,
    /// The row chosen: the bar's own, then each button, then adding one.
    at: usize,
    /// The button open, while one is.
    button: Option<ButtonForm>,
}

impl BarForm {
    /// `bar`, the character's own when `own`, in the form; `kept` when it
    /// is in a file.
    fn of(bar: &Bar, own: bool, kept: bool) -> Self {
        let count =
            |count: Option<u16>| LineEdit::of(&count.map_or_else(String::new, |n| n.to_string()));
        Self {
            was: kept.then(|| (bar.name.clone(), own)),
            kept: (if kept { bar.clone() } else { Bar::default() }, own),
            draft: bar.clone(),
            name: LineEdit::of(&bar.name),
            own,
            rows: count(bar.rows),
            columns: count(bar.columns),
            at: 0,
            button: None,
        }
    }

    /// How many rows it has.
    const fn count(&self) -> usize {
        BAR_ROWS.len() + self.draft.buttons.len() + 1
    }

    /// The button open written into the bar.
    fn commit(&mut self) {
        if let Some(form) = &self.button
            && let Some(button) = self.draft.buttons.get_mut(form.index)
        {
            form.apply(button);
        }
    }

    /// The bar as the form says.
    ///
    /// # Errors
    ///
    /// A count that is not one, or two buttons with one id.
    fn bar(&self) -> Result<Bar, String> {
        let mut bar = self.draft.clone();
        if let Some(form) = &self.button
            && let Some(button) = bar.buttons.get_mut(form.index)
        {
            form.apply(button);
        }
        self.name.text().trim().clone_into(&mut bar.name);
        bar.rows = count_of(&self.rows, "Rows")?;
        bar.columns = count_of(&self.columns, "Columns")?;
        for (at, button) in bar.buttons.iter().enumerate() {
            if bar.buttons[..at]
                .iter()
                .any(|other| other.id.eq_ignore_ascii_case(&button.id))
            {
                return Err(format!("Two buttons have the id {}.", button.id));
            }
        }
        Ok(bar)
    }

    /// Whether it holds changes not saved.
    fn changed(&self) -> bool {
        self.bar().map_or(true, |bar| (bar, self.own) != self.kept)
    }

    /// A new button added, and opened.
    fn add_button(&mut self) {
        let id = unique_id(&self.draft, "button");
        self.draft.buttons.push(Button {
            id,
            label: "New".to_owned(),
            ..Button::default()
        });
        let index = self.draft.buttons.len() - 1;
        self.at = BAR_ROWS.len() + index;
        self.button = Some(ButtonForm::of(index, &self.draft.buttons[index]));
    }
}

/// A number of rows or columns as typed: none for nothing typed.
fn count_of(edit: &LineEdit, what: &str) -> Result<Option<u16>, String> {
    let text = edit.text().trim();
    if text.is_empty() {
        return Ok(None);
    }
    text.parse::<u16>()
        .ok()
        .filter(|count| (1..=40).contains(count))
        .map(Some)
        .ok_or_else(|| format!("{what} is a number from 1 to 40, or none."))
}

/// An id for a button labelled `label`, none of `bar`'s already.
fn unique_id(bar: &Bar, label: &str) -> String {
    let base: String = label
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_owned();
    let base = if base.is_empty() {
        "button".to_owned()
    } else {
        base
    };
    let mut id = base.clone();
    let mut n = 1;
    while bar.buttons.iter().any(|button| button.id == id) {
        n += 1;
        id = format!("{base}-{n}");
    }
    id
}

/// A button's icon, named by its file.
fn icon_name(button: &Button) -> String {
    match button.icon.as_ref().map(|icon| &icon.art) {
        Some(Art::Image(path)) => Path::new(path)
            .file_name()
            .map_or_else(|| path.clone(), |name| name.to_string_lossy().into_owned()),
        Some(Art::Cell { sheet, cell }) => format!("{sheet}, cell {cell}"),
        Some(Art::None) | None => "none".to_owned(),
    }
}

/// The hotbars editor.
#[derive(Debug)]
pub struct Editor {
    /// Every character's file.
    every: Kept,
    /// The character's own file, and its name, over a character.
    own: Option<(String, Kept)>,
    /// The bar chosen in the list, by its place there.
    marked: usize,
    /// The bar open, while one is.
    bar: Option<BarForm>,
    /// The bar asked about before it is taken away, and whether it is the
    /// character's own.
    removing: Option<(String, bool)>,
    /// What was done, or why not, in its colour.
    notice: Option<(String, Token)>,
}

impl Editor {
    /// The editor over every character's file at `every`, and a
    /// character's own, by its name, when there is one.
    fn new(every: PathBuf, own: Option<(String, PathBuf)>) -> Self {
        let mut editor = Self {
            every: Kept::read(every),
            own: own.map(|(name, path)| (name, Kept::read(path))),
            marked: 0,
            bar: None,
            removing: None,
            notice: None,
        };
        let problems: Vec<String> = [
            Some(&editor.every),
            editor.own.as_ref().map(|(_, kept)| kept),
        ]
        .into_iter()
        .flatten()
        .filter_map(|kept| kept.bars.as_ref().err().cloned())
        .collect();
        if !problems.is_empty() {
            editor.notice = Some((problems.join("; "), Token::Wrong));
        }
        editor
    }

    /// The bars, each with whether it is the character's own: every
    /// character's, the character's own in place of one of its name, or
    /// after.
    fn bars(&self) -> Vec<(Bar, bool)> {
        let mut bars: Vec<(Bar, bool)> = self
            .every
            .bars
            .as_ref()
            .map(|file| file.bars.iter().map(|bar| (bar.clone(), false)).collect())
            .unwrap_or_default();
        if let Some((_, Kept { bars: Ok(own), .. })) = &self.own {
            for bar in &own.bars {
                match bars.iter_mut().find(|(had, _)| had.name == bar.name) {
                    Some(had) => *had = (bar.clone(), true),
                    None => bars.push((bar.clone(), true)),
                }
            }
        }
        bars
    }

    /// The file kept for the character (`own`) or every character.
    fn kept_mut(&mut self, own: bool) -> Option<&mut Kept> {
        if own {
            self.own.as_mut().map(|(_, kept)| kept)
        } else {
            Some(&mut self.every)
        }
    }

    /// `bar` kept in the character's own file (`own`) or every
    /// character's, in place of the bar `was`, and taken out of the other
    /// file when it moved: here at once, and written now.
    fn keep(&mut self, bar: &Bar, own: bool, was: Option<&(String, bool)>) -> Result<(), String> {
        let replacing = was
            .filter(|(_, was_own)| *was_own == own)
            .map(|(name, _)| name.as_str());
        let kept = self
            .kept_mut(own)
            .ok_or("There is no character to keep it for.")?;
        let file = match &mut kept.bars {
            Ok(file) => file,
            Err(why) => return Err(why.clone()),
        };
        let mut changed = file.clone();
        put_bar(&mut changed, bar.clone(), replacing)?;
        *file = changed;
        save_bar(&kept.path, bar, replacing);
        if let Some((name, was_own)) = was.filter(|(_, was_own)| *was_own != own)
            && let Some(other) = self.kept_mut(*was_own)
        {
            if let Ok(file) = &mut other.bars {
                take_bar(file, name);
            }
            remove_bar(&other.path, name);
        }
        hydra_board::store::flush();
        Ok(())
    }

    /// The bar open saved.
    fn save(&mut self) {
        let Some(form) = &mut self.bar else {
            return;
        };
        form.commit();
        let (own, was) = (form.own, form.was.clone());
        let saved = form.bar().and_then(|bar| {
            self.keep(&bar, own, was.as_ref())?;
            Ok(bar)
        });
        match saved {
            Ok(bar) => {
                self.notice = Some((format!("{} saved.", bar.name), Token::Text));
                if let Some(form) = &mut self.bar {
                    form.was = Some((bar.name.clone(), own));
                    form.kept = (bar, own);
                }
            }
            Err(why) => self.notice = Some((format!("Not saved: {why}"), Token::Wrong)),
        }
    }

    /// The bar `name`, the character's own when `own`, taken away.
    fn remove(&mut self, name: &str, own: bool) {
        let Some(kept) = self.kept_mut(own) else {
            return;
        };
        let said = match &mut kept.bars {
            Ok(file) => {
                take_bar(file, name);
                remove_bar(&kept.path, name);
                hydra_board::store::flush();
                (format!("{name} taken away."), Token::Text)
            }
            Err(why) => (format!("Not taken away: {why}"), Token::Wrong),
        };
        self.notice = Some(said);
    }

    /// `key` pressed: asked whether to take a bar away, in the bar open, or
    /// in the list.
    fn pressed(&mut self, key: &Key) -> Next {
        if let Some((name, own)) = self.removing.take() {
            match key.text {
                Some('y' | 'Y') => self.remove(&name, own),
                Some('n' | 'N') => {}
                _ if key.name == "Escape" => {}
                _ => self.removing = Some((name, own)),
            }
            return Next::Stay;
        }
        if self.bar.is_some() {
            return self.bar_key(key);
        }
        self.list_key(key)
    }

    /// A key in the list of bars.
    fn list_key(&mut self, key: &Key) -> Next {
        let bars = self.bars();
        let last = bars.len().saturating_sub(1);
        let marked = bars.get(self.marked.min(last));
        match key.name.as_str() {
            "Escape" => return Next::Close,
            "ArrowUp" => self.marked = self.marked.saturating_sub(1),
            "ArrowDown" => self.marked = (self.marked + 1).min(last),
            "Enter" | "NumpadEnter" => {
                if let Some((bar, own)) = marked {
                    self.bar = Some(BarForm::of(bar, *own, true));
                    self.notice = None;
                }
            }
            "Delete" => {
                self.removing = marked.map(|(bar, own)| (bar.name.clone(), *own));
            }
            _ if matches!(key.text, Some('n' | 'N')) => {
                let mut name = "bar".to_owned();
                let mut n = 1;
                while bars
                    .iter()
                    .any(|(bar, _)| bar.name.eq_ignore_ascii_case(&name))
                {
                    n += 1;
                    name = format!("bar{n}");
                }
                let bar = Bar {
                    name,
                    ..Bar::default()
                };
                self.bar = Some(BarForm::of(&bar, false, false));
                self.notice = None;
            }
            _ => {}
        }
        Next::Stay
    }

    /// A key in the bar open.
    fn bar_key(&mut self, key: &Key) -> Next {
        if key.name == "KeyS" && key.mods == Mods(Mods::CTRL) {
            self.save();
            return Next::Stay;
        }
        let character = self.own.is_some();
        let Some(form) = &mut self.bar else {
            return Next::Stay;
        };
        if let Some(button) = &mut form.button {
            if button_key(button, key) {
                form.commit();
                form.button = None;
            }
            return Next::Stay;
        }
        let count = form.count();
        let shift = key.mods.has(Mods::SHIFT);
        let button = form.at.checked_sub(BAR_ROWS.len());
        match key.name.as_str() {
            "Escape" => {
                self.bar = None;
                self.notice = None;
            }
            "ArrowUp" => form.at = (form.at + count - 1) % count,
            "Tab" if shift => form.at = (form.at + count - 1) % count,
            "ArrowDown" | "Tab" => form.at = (form.at + 1) % count,
            "Enter" | "NumpadEnter" => match button {
                Some(index) if index < form.draft.buttons.len() => {
                    form.button = Some(ButtonForm::of(index, &form.draft.buttons[index]));
                }
                Some(_) => form.add_button(),
                None => form.at = (form.at + 1) % count,
            },
            "Delete" if button.is_some_and(|index| index < form.draft.buttons.len()) => {
                if let Some(index) = button {
                    form.draft.buttons.remove(index);
                }
            }
            _ => match form.at {
                0 => {
                    form.name.key(key);
                }
                1 => {
                    let turns = matches!(key.name.as_str(), "Space" | "ArrowLeft" | "ArrowRight")
                        || key.text == Some(' ');
                    if turns && character {
                        form.own = !form.own;
                    }
                }
                2 => {
                    form.rows.key(key);
                }
                3 => {
                    form.columns.key(key);
                }
                _ => {}
            },
        }
        Next::Stay
    }

    /// The list of bars drawn in `area`.
    fn draw_list(&mut self, buf: &mut Buffer, area: Rect, colors: &Colors) {
        let bars = self.bars();
        self.marked = self.marked.min(bars.len().saturating_sub(1));
        let whose = self.own.as_ref().map_or_else(
            || "Every character's hotbars.".to_owned(),
            |(name, _)| format!("{name}'s hotbars: every character's, and {name}'s own over them."),
        );
        say(buf, area, 0, &whose, colors, Token::Muted);
        if bars.is_empty() {
            say(
                buf,
                area,
                2,
                "No bars yet: n begins one.",
                colors,
                Token::Muted,
            );
        }
        let height = usize::from(area.height.saturating_sub(3));
        let skip = (self.marked + 1).saturating_sub(height);
        for (row, (at, (bar, own))) in bars.iter().enumerate().skip(skip).take(height).enumerate() {
            let y = area.y + 2 + u16::try_from(row).unwrap_or(0);
            let chosen = at == self.marked;
            let style = if chosen {
                colors.chosen()
            } else {
                colors.canvas()
            };
            if chosen {
                buf.set_style(Rect::new(area.x, y, area.width, 1), style);
            }
            let badge = if *own { "own" } else { "every" };
            let buttons = bar.buttons.len();
            let plural = if buttons == 1 { "" } else { "s" };
            let pieces = [
                Piece::new(format!(" {:<20} ", bar.name), style),
                Piece::new(
                    format!("[{badge}]  "),
                    style.fg(colors.color(Token::Accent)),
                ),
                Piece::new(
                    format!("{buttons} button{plural}"),
                    style.fg(colors.color(Token::Muted)),
                ),
            ];
            draw_row(
                buf,
                (area.x, y, area.width),
                &pieces,
                &mut Hits::default(),
                None,
            );
        }
        let foot = area.height.saturating_sub(1);
        match (&self.removing, &self.notice) {
            (Some((name, _)), _) => {
                let asked = format!("Take the bar {name} away? y: yes   n: no");
                say(buf, area, foot, &asked, colors, Token::Warning);
            }
            (None, Some((said, token))) => say(buf, area, foot, said, colors, *token),
            (None, None) => say(
                buf,
                area,
                foot,
                "Enter opens · n a new bar · Del takes one away · Esc closes",
                colors,
                Token::Muted,
            ),
        }
    }

    /// The bar open drawn in `area`: where the cursor goes, on a row of
    /// words.
    fn draw_bar(&mut self, buf: &mut Buffer, area: Rect, colors: &Colors) -> Option<(u16, u16)> {
        let character = self.own.as_ref().map(|(name, _)| name.clone());
        let notice = self.notice.clone();
        let form = self.bar.as_ref()?;
        if let Some(button) = &form.button {
            let on = form.draft.buttons.get(button.index);
            return draw_button(
                buf,
                area,
                (button, on, &form.draft.name),
                (notice.as_ref(), colors),
            );
        }
        let mut cursor = None;
        let room = area
            .width
            .saturating_sub(u16::try_from(LABEL).unwrap_or(0) + 1);
        let lines = form.lines(character.as_deref(), room, colors);
        let height = usize::from(area.height.saturating_sub(1));
        let line_of = lines
            .iter()
            .position(|(row, _)| *row == Some(form.at))
            .unwrap_or(0);
        let skip = (line_of + 1).saturating_sub(height);
        for (row, (at, pieces)) in lines.iter().skip(skip).take(height).enumerate() {
            let y = area.y + u16::try_from(row).unwrap_or(0);
            draw_row(
                buf,
                (area.x, y, area.width),
                pieces,
                &mut Hits::default(),
                None,
            );
            let edit = match at {
                Some(0) => Some(&form.name),
                Some(2) => Some(&form.rows),
                Some(3) => Some(&form.columns),
                _ => None,
            };
            if *at == Some(form.at)
                && let Some(edit) = edit
            {
                let (_, col) = edit.shown(usize::from(room.saturating_sub(2)));
                let x = area.x
                    + u16::try_from(LABEL + 1).unwrap_or(0)
                    + u16::try_from(col).unwrap_or(0);
                cursor = Some((x, y));
            }
        }
        let foot = area.height.saturating_sub(1);
        if let Some((said, token)) = &notice {
            say(buf, area, foot, said, colors, *token);
        } else {
            let unsaved = if form.changed() { "unsaved · " } else { "" };
            let hint = format!(
                "{unsaved}Ctrl+S saves · Enter opens a button · Del takes it off · Esc back"
            );
            say(buf, area, foot, &hint, colors, Token::Muted);
        }
        cursor
    }
}

impl BarForm {
    /// Its lines as drawn, `room` columns left for a row's value, over the
    /// character called `character` when there is one: each with the row it
    /// is, when it is one.
    fn lines(
        &self,
        character: Option<&str>,
        room: u16,
        colors: &Colors,
    ) -> Vec<(Option<usize>, Vec<Piece>)> {
        let form = self;
        let mut lines: Vec<(Option<usize>, Vec<Piece>)> = Vec::new();
        for (at, label) in BAR_ROWS.iter().enumerate() {
            let chosen = form.at == at;
            let label_style = if chosen {
                colors.chosen()
            } else {
                colors.muted()
            };
            let mut pieces = vec![Piece::new(format!(" {label:<LABEL$}"), label_style)];
            let field = colors.text(Token::Text).bg(colors.color(Token::Inset));
            let text = |edit: &LineEdit, hint: &str| {
                let (shown, _) = edit.shown(usize::from(room.saturating_sub(2)));
                vec![
                    Piece::new(
                        format!("{shown:<width$}", width = usize::from(room) / 2),
                        field,
                    ),
                    Piece::new(format!(" {hint}"), colors.muted()),
                ]
            };
            match at {
                0 => pieces.extend(text(&form.name, "")),
                1 => {
                    let whose = match (&character, form.own) {
                        (Some(name), true) => format!("‹ {name} only ›"),
                        (Some(_), false) => "‹ every character ›".to_owned(),
                        (None, _) => "every character".to_owned(),
                    };
                    pieces.push(Piece::new(whose, colors.text(Token::Accent)));
                }
                2 => pieces.extend(text(&form.rows, "none: one, more as the buttons need")),
                _ => pieces.extend(text(&form.columns, "none: as many as it has buttons")),
            }
            lines.push((Some(at), pieces));
        }
        lines.push((
            None,
            vec![Piece::new(" Buttons:", colors.text(Token::Accent))],
        ));
        for (index, button) in form.draft.buttons.iter().enumerate() {
            let at = BAR_ROWS.len() + index;
            let style = if form.at == at {
                colors.chosen()
            } else {
                colors.canvas()
            };
            let mut said = format!(
                "   {} — {}",
                button.label,
                button.command.replace('\r', " \\r ")
            );
            if let Some(hotkey) = &button.hotkey {
                said = format!("{said}  ({hotkey})");
            }
            lines.push((Some(at), vec![Piece::new(said, style)]));
        }
        let add = form.count() - 1;
        let style = if form.at == add {
            colors.chosen()
        } else {
            colors.text(Token::Link)
        };
        lines.push((Some(add), vec![Piece::new("   + Add a button", style)]));
        lines
    }
}

/// `key` in a button's form: whether it goes back to the bar.
fn button_key(form: &mut ButtonForm, key: &Key) -> bool {
    let count = BUTTON_ROWS.len();
    match key.name.as_str() {
        "Escape" | "Enter" | "NumpadEnter" => return true,
        "ArrowUp" => form.at = (form.at + count - 1) % count,
        "Tab" if key.mods.has(Mods::SHIFT) => form.at = (form.at + count - 1) % count,
        "ArrowDown" | "Tab" => form.at = (form.at + 1) % count,
        _ => {
            form.fields[form.at].key(key);
        }
    }
    false
}

/// A button's form drawn in `area`, `button` the button as the bar has
/// it, on the bar `bar`: where the cursor goes.
fn draw_button(
    buf: &mut Buffer,
    area: Rect,
    (form, button, bar): (&ButtonForm, Option<&Button>, &str),
    (notice, colors): (Option<&(String, Token)>, &Colors),
) -> Option<(u16, u16)> {
    let title = format!("A button of {bar}");
    say(buf, area, 0, &title, colors, Token::Accent);
    let label_width = u16::try_from(LABEL + 1).unwrap_or(0);
    let room = area.width.saturating_sub(label_width + 1);
    let field = colors.text(Token::Text).bg(colors.color(Token::Inset));
    let mut cursor = None;
    for (at, label) in BUTTON_ROWS.iter().enumerate() {
        let y = area.y + 2 + u16::try_from(at).unwrap_or(0);
        if y >= area.y + area.height {
            break;
        }
        let chosen = at == form.at;
        let label_style = if chosen {
            colors.chosen()
        } else {
            colors.muted()
        };
        buf.set_stringn(
            area.x,
            y,
            format!(" {label:<LABEL$}"),
            usize::from(label_width),
            label_style,
        );
        let (shown, col) = form.fields[at].shown(usize::from(room));
        buf.set_style(Rect::new(area.x + label_width, y, room, 1), field);
        buf.set_stringn(area.x + label_width, y, shown, usize::from(room), field);
        if chosen {
            cursor = Some((area.x + label_width + u16::try_from(col).unwrap_or(0), y));
        }
    }
    let after = 3 + u16::try_from(BUTTON_ROWS.len()).unwrap_or(0);
    if let Some(button) = button {
        let slot = button
            .slot
            .map_or_else(|| "the first free".to_owned(), |slot| slot.to_string());
        say(
            buf,
            area,
            after,
            &format!(" Slot          {slot}"),
            colors,
            Token::Muted,
        );
        let icon = format!(" Icon          {}", icon_name(button));
        say(buf, area, after + 1, &icon, colors, Token::Muted);
    }
    let foot = area.height.saturating_sub(1);
    match notice {
        Some((said, token)) => say(buf, area, foot, said, colors, *token),
        None => say(
            buf,
            area,
            foot,
            "Enter or Esc back to the bar · Ctrl+S saves · \\r between two lines of a command",
            colors,
            Token::Muted,
        ),
    }
    cursor
}

impl Overlay for Editor {
    fn title(&self) -> String {
        match &self.bar {
            Some(form) if form.name.text().trim().is_empty() => "A new hotbar".to_owned(),
            Some(form) => format!("Hotbar: {}", form.name.text().trim()),
            None => "Hotbars".to_owned(),
        }
    }

    fn key(&mut self, key: &Key, _context: &Context) -> Next {
        self.pressed(key)
    }

    fn paste(&mut self, text: &str, _context: &Context) -> Next {
        if let Some(form) = &mut self.bar {
            if let Some(button) = &mut form.button {
                button.fields[button.at].insert(text);
            } else if form.at == 0 {
                form.name.insert(text);
            }
        }
        Next::Stay
    }

    fn wheel(&mut self, up: bool) {
        match &mut self.bar {
            Some(form) if form.button.is_none() => {
                let count = form.count();
                form.at = if up {
                    form.at.saturating_sub(1)
                } else {
                    (form.at + 1).min(count - 1)
                };
            }
            Some(_) => {}
            None if up => self.marked = self.marked.saturating_sub(1),
            None => self.marked += 1,
        }
    }

    fn size(&self) -> (u16, u16) {
        (80, 80)
    }

    fn draw(
        &mut self,
        buf: &mut Buffer,
        area: Rect,
        (_, colors, _): (&Context, &Colors, &mut Hits),
    ) -> Option<(u16, u16)> {
        if self.bar.is_some() {
            self.draw_bar(buf, area, colors)
        } else {
            self.draw_list(buf, area, colors);
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("hydra-tui-hotbars-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("layouts")).expect("made");
        dir
    }

    fn typed(editor: &mut Editor, text: &str) {
        for c in text.chars() {
            editor.on(&Key::typing(c));
        }
    }

    impl Editor {
        /// `key` pressed.
        fn on(&mut self, key: &Key) -> Next {
            self.pressed(key)
        }
    }

    /// The character's own bar is listed over every character's of its
    /// name; a button changed and saved is written to the file it is kept
    /// in, the other file untouched; a bar moved to every character's is
    /// taken out of the character's own; one taken away is gone.
    #[test]
    fn a_bar_is_edited_saved_moved_and_taken_away() {
        let dir = folder("save");
        let [every, own] = hotbars_paths(&dir, Some("GS3"), "Ashryn");
        std::fs::write(
            &every,
            "[[bars]]\nname = 'combat'\n[[bars.buttons]]\nid = 'hide'\nlabel = 'Hide'\ncommand = 'hide'\n\
             [[bars]]\nname = 'travel'\n",
        )
        .expect("written");
        std::fs::create_dir_all(own.parent().expect("a folder")).expect("made");
        std::fs::write(
            &own,
            "[[bars]]\nname = 'combat'\n[[bars.buttons]]\nid = 'ambush'\nlabel = 'Ambush'\ncommand = 'ambush'\n\
             icon = { image = 'icons/sword.png' }\n",
        )
        .expect("written");
        let mut editor = Editor::new(every.clone(), Some(("Ashryn".to_owned(), own.clone())));
        let listed: Vec<(String, bool)> = editor
            .bars()
            .into_iter()
            .map(|(bar, own)| (bar.name, own))
            .collect();
        assert_eq!(
            listed,
            [("combat".to_owned(), true), ("travel".to_owned(), false)]
        );
        // Open the own combat bar, and its button.
        editor.on(&Key::named("Enter"));
        for _ in 0..BAR_ROWS.len() {
            editor.on(&Key::named("ArrowDown"));
        }
        editor.on(&Key::named("Enter"));
        let opened = editor
            .bar
            .as_ref()
            .and_then(|form| form.button.clone())
            .expect("open");
        assert_eq!(
            icon_name(&editor.bar.as_ref().expect("open").draft.buttons[0]),
            "sword.png"
        );
        assert_eq!(opened.fields[0].text(), "Ambush");
        editor.on(&Key::named("ArrowDown"));
        typed(&mut editor, "\\rhide");
        editor.on(&Key::named("ArrowDown"));
        typed(&mut editor, "sneak");
        editor.on(&Key::named("Enter"));
        let ctrl_s = Key {
            name: "KeyS".to_owned(),
            text: None,
            mods: Mods(Mods::CTRL),
        };
        editor.on(&ctrl_s);
        assert_eq!(
            editor.notice.as_ref().map(|(said, _)| said.as_str()),
            Some("combat saved.")
        );
        let kept = HotbarFile::load(&own).expect("reads");
        let ambush = &kept.bars[0].buttons[0];
        assert_eq!(ambush.command, "ambush\rhide");
        assert_eq!(ambush.nickname.as_deref(), Some("sneak"));
        assert!(ambush.icon.is_some(), "the icon kept");
        let others = HotbarFile::load(&every).expect("reads");
        assert_eq!(
            others.bars[0].buttons[0].id, "hide",
            "every character's untouched"
        );
        // Kept for every character now: moved out of the character's own.
        editor.on(&Key::named("ArrowUp"));
        while editor.bar.as_ref().is_some_and(|form| form.at != 1) {
            editor.on(&Key::named("ArrowUp"));
        }
        editor.on(&Key::named("Space"));
        editor.on(&ctrl_s);
        assert!(HotbarFile::load(&own).expect("reads").bars.is_empty());
        let every_now = HotbarFile::load(&every).expect("reads");
        assert_eq!(
            every_now.bars[0].buttons[0].id, "ambush",
            "in place of its name"
        );
        assert_eq!(every_now.bars.len(), 2);
        // Back to the bars; travel taken away.
        editor.on(&Key::named("Escape"));
        editor.on(&Key::named("ArrowDown"));
        editor.on(&Key::named("Delete"));
        editor.on(&Key::typing('y'));
        let names: Vec<String> = HotbarFile::load(&every)
            .expect("reads")
            .bars
            .into_iter()
            .map(|bar| bar.name)
            .collect();
        assert_eq!(names, ["combat"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A new bar takes a name no other has; a button added is given an id
    /// of its own; two buttons on one id, or a count that is not one, are
    /// refused, saying why.
    #[test]
    fn a_new_bar_and_what_is_refused() {
        let dir = folder("new");
        let every = dir.join(hydra_ui::hotbar::FILE);
        let mut editor = Editor::new(every.clone(), None);
        typed(&mut editor, "n");
        assert_eq!(editor.title(), "Hotbar: bar");
        let form = editor.bar.as_mut().expect("open");
        form.add_button();
        form.button = None;
        form.add_button();
        form.button = None;
        let ids: Vec<&str> = form
            .draft
            .buttons
            .iter()
            .map(|button| button.id.as_str())
            .collect();
        assert_eq!(ids, ["button", "button-2"]);
        form.draft.buttons[1].id = "BUTTON".to_owned();
        editor.save();
        let (said, _) = editor.notice.clone().expect("told");
        assert_eq!(said, "Not saved: Two buttons have the id BUTTON.");
        let form = editor.bar.as_mut().expect("open");
        form.draft.buttons[1].id = "look".to_owned();
        form.rows = LineEdit::of("none");
        editor.save();
        let (said, _) = editor.notice.clone().expect("told");
        assert!(said.contains("Rows is a number"), "{said}");
        editor.bar.as_mut().expect("open").rows = LineEdit::of("2");
        editor.save();
        let kept = HotbarFile::load(&every).expect("reads");
        assert_eq!(kept.bars[0].name, "bar");
        assert_eq!(kept.bars[0].rows, Some(2));
        assert_eq!(kept.bars[0].buttons.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
