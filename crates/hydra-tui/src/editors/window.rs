//! One window of a character's layout edited as a form (`.editwindow`, or
//! `e` while arranging): its place and least and most sizes, its frame, its
//! title, its colours, whether it is locked or shown, and every setting of
//! its widget's own that the layout file holds as a single value.
//!
//! The form is drawn from the window as its layout file writes it, so each
//! setting is the file's own key. A change is made to that, read back as a
//! window, and handed to the screen, which keeps the layout; one that does
//! not read is refused, and why is said. What the file holds as a list of
//! tables (a window's tabs, a dashboard's indicators, a custom window's
//! cells) is not on the form.

use hydra_ui::settings::{Change, Page, Row, RowKind, Value};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::Context;
use crate::form::{Did, Form};
use crate::hits::Hits;
use crate::layout::vellum_schema::WindowDef;
use crate::overlay::{Next, Overlay};
use crate::theme::Colors;
use crate::wire::Key;

/// The settings every window has, in the form's order, under their
/// headings: each its key in the layout file, what a player calls it, and
/// how it is edited.
const SHARED: &[(&str, &str, Kind)] = &[
    ("", "Place", Kind::Heading),
    ("row", "Row", Kind::Whole),
    ("col", "Column", Kind::Whole),
    ("rows", "Height", Kind::Whole),
    ("cols", "Width", Kind::Whole),
    ("min_rows", "Least height", Kind::Whole),
    ("max_rows", "Most height", Kind::Whole),
    ("min_cols", "Least width", Kind::Whole),
    ("max_cols", "Most width", Kind::Whole),
    ("", "Frame", Kind::Heading),
    ("show_border", "Border", Kind::Toggle),
    ("border_style", "Border style", Kind::Style),
    ("border_sides", "Border sides", Kind::Sides),
    ("border_color", "Border colour", Kind::Colour),
    ("", "Title", Kind::Heading),
    ("show_title", "Title shown", Kind::Toggle),
    ("title", "Title", Kind::Words),
    ("title_position", "Title position", Kind::Position),
    ("", "Look", Kind::Heading),
    ("background_color", "Background", Kind::Colour),
    ("text_color", "Text colour", Kind::Colour),
    ("transparent_background", "See-through", Kind::Toggle),
    ("", "Window", Kind::Heading),
    ("name", "Name", Kind::Words),
    ("visible", "Shown", Kind::Toggle),
    ("locked", "Locked", Kind::Toggle),
];

/// How a setting of [`SHARED`] is edited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A heading over the rows after it.
    Heading,
    /// A whole number.
    Whole,
    /// On or off.
    Toggle,
    /// Words.
    Words,
    /// A colour, `#rrggbb`.
    Colour,
    /// A border's style.
    Style,
    /// The edges a border is drawn on.
    Sides,
    /// Where a title sits.
    Position,
}

/// Each of `words` as a choice, its value and what a player calls it.
fn choices(words: &[&str]) -> Vec<(String, String)> {
    words
        .iter()
        .map(|word| ((*word).to_owned(), (*word).to_owned()))
        .collect()
}

impl Kind {
    /// The form's kind of row for it.
    fn row_kind(self) -> RowKind {
        match self {
            Self::Heading => RowKind::Heading,
            Self::Whole => RowKind::Whole { min: 0, max: 1000 },
            Self::Toggle => RowKind::Toggle,
            Self::Words => RowKind::Text,
            Self::Colour => RowKind::Color,
            Self::Style => RowKind::Choice(choices(&["single", "rounded", "double", "thick"])),
            Self::Sides => RowKind::Buttons(choices(&["top", "bottom", "left", "right"])),
            Self::Position => RowKind::Choice(choices(&[
                "top-left",
                "top-center",
                "top-right",
                "bottom-left",
                "bottom-center",
                "bottom-right",
            ])),
        }
    }
}

/// The window editor.
#[derive(Debug)]
pub struct WindowEditor {
    /// The seat whose layout holds the window.
    seat: u32,
    /// The window's name in the layout, as it was when last handed over.
    name: String,
    /// The window as its layout file writes it.
    table: toml::Table,
    /// The form.
    form: Form,
}

impl WindowEditor {
    /// The editor of `def`, a window of seat `seat`'s layout; none when it
    /// does not write as a table.
    #[must_use]
    pub fn new(seat: u32, def: &WindowDef) -> Option<Self> {
        let toml::Value::Table(table) = toml::Value::try_from(def).ok()? else {
            return None;
        };
        Some(Self {
            seat,
            name: def.name().to_owned(),
            table,
            form: Form::default(),
        })
    }

    /// The window as a page of settings.
    fn page(&self) -> Page {
        let mut rows: Vec<Row> = SHARED
            .iter()
            .map(|(key, label, kind)| self.row(key, label, kind.row_kind()))
            .collect();
        let own: Vec<(&String, &toml::Value)> = self
            .table
            .iter()
            .filter(|(key, value)| {
                key.as_str() != "widget_type"
                    && !SHARED.iter().any(|(shared, _, _)| shared == key)
                    && own_kind(value).is_some()
            })
            .collect();
        if !own.is_empty() {
            rows.push(Row::heading("This widget's own"));
            for (key, value) in own {
                let kind = if key == "time_format" {
                    Some(RowKind::Choice(choices(&["vellum", "units", "clock"])))
                } else {
                    own_kind(value)
                };
                if let Some(kind) = kind {
                    rows.push(self.row(key, key, kind));
                }
            }
        }
        Page {
            id: format!("window:{}", self.name),
            title: format!("{} ({})", self.name, self.kind()),
            file: "the character's layout".to_owned(),
            takes: "at once".to_owned(),
            problem: None,
            rows,
        }
    }

    /// The window's kind, as the layout file names it.
    fn kind(&self) -> &str {
        self.table
            .get("widget_type")
            .and_then(toml::Value::as_str)
            .unwrap_or("window")
    }

    /// The row of setting `key`, called `label`, of `kind`.
    fn row(&self, key: &str, label: &str, kind: RowKind) -> Row {
        if matches!(kind, RowKind::Heading) {
            return Row::heading(label);
        }
        let value = self.table.get(key).map_or(Value::Unset, value_of);
        Row {
            key: key.to_owned(),
            label: label.to_owned(),
            help: format!("The layout file's `{key}`."),
            kind,
            here: value != Value::Unset,
            value,
            from: None,
            needs: None,
        }
    }

    /// `change` made: the window as it is then, or why it was refused.
    fn apply(&mut self, change: &Change) -> Result<WindowDef, String> {
        let mut table = self.table.clone();
        match &change.to {
            None => {
                table.remove(&change.key);
            }
            Some(to) => {
                let was = table.get(&change.key);
                table.insert(change.key.clone(), typed(was, &change.key, to)?);
            }
        }
        let def: WindowDef = toml::Value::Table(table.clone())
            .try_into()
            .map_err(|why: toml::de::Error| format!("{} cannot be that: {why}", change.key))?;
        self.table = table;
        Ok(def)
    }

    /// What `did` asks of the screen: the window changed handed over, or
    /// why it was refused said.
    fn did(&mut self, did: Did, key: Option<&Key>) -> Next {
        match did {
            Did::Change(change) => match self.apply(&change) {
                Ok(def) => {
                    let was = std::mem::replace(&mut self.name, def.name().to_owned());
                    self.form.note = None;
                    Next::Window {
                        seat: self.seat,
                        was,
                        def: Box::new(def),
                    }
                }
                Err(why) => {
                    self.form.note = Some(why);
                    Next::Stay
                }
            },
            Did::Not if key.is_some_and(|key| key.name == "Escape") => Next::Close,
            Did::Took | Did::Not => Next::Stay,
        }
    }
}

/// How a widget's own setting of `value` is edited; none for one the form
/// does not take (a list of tables, a table).
fn own_kind(value: &toml::Value) -> Option<RowKind> {
    match value {
        toml::Value::Boolean(_) => Some(RowKind::Toggle),
        toml::Value::Integer(_) => Some(RowKind::Whole {
            min: 0,
            max: 100_000,
        }),
        toml::Value::Float(_) => Some(RowKind::Number {
            min: -1_000_000.0,
            max: 1_000_000.0,
        }),
        toml::Value::String(_) => Some(RowKind::Text),
        toml::Value::Array(items) if items.iter().all(toml::Value::is_str) => Some(RowKind::Words),
        _ => None,
    }
}

/// `value` as the form shows it; a colour the file leaves unset (`-`) as
/// unset.
fn value_of(value: &toml::Value) -> Value {
    match value {
        toml::Value::Boolean(on) => Value::On(*on),
        toml::Value::String(text) if text.trim_matches('-').is_empty() => Value::Unset,
        toml::Value::String(text) => Value::Text(text.clone()),
        toml::Value::Array(items) => Value::List(
            items
                .iter()
                .filter_map(toml::Value::as_str)
                .map(str::to_owned)
                .collect(),
        ),
        other => Value::Text(other.to_string()),
    }
}

/// `to`, typed for setting `key`, as the file writes it: of the kind it
/// `was`, or, for one the file did not hold, as [`SHARED`] has it.
fn typed(was: Option<&toml::Value>, key: &str, to: &str) -> Result<toml::Value, String> {
    let whole = || {
        to.trim()
            .parse::<i64>()
            .map(toml::Value::Integer)
            .map_err(|_| format!("{key} is a whole number."))
    };
    let list = || {
        toml::Value::Array(
            to.split(',')
                .map(str::trim)
                .filter(|word| !word.is_empty())
                .map(|word| toml::Value::String(word.to_owned()))
                .collect(),
        )
    };
    let kind = SHARED
        .iter()
        .find(|(shared, _, _)| *shared == key)
        .map(|(_, _, kind)| *kind);
    Ok(match (was, kind) {
        (Some(toml::Value::Boolean(_)), _) | (None, Some(Kind::Toggle)) => {
            toml::Value::Boolean(to.trim() == "true")
        }
        (Some(toml::Value::Integer(_)), _) | (None, Some(Kind::Whole)) => whole()?,
        (Some(toml::Value::Float(_)), _) => to
            .trim()
            .parse::<f64>()
            .map(toml::Value::Float)
            .map_err(|_| format!("{key} is a number."))?,
        (Some(toml::Value::Array(_)), _) | (None, Some(Kind::Sides)) => list(),
        _ => toml::Value::String(to.to_owned()),
    })
}

impl Overlay for WindowEditor {
    fn title(&self) -> String {
        format!("Window: {}", self.name)
    }

    fn key(&mut self, key: &Key, _context: &Context) -> Next {
        let page = self.page();
        let did = self.form.key(key, &page);
        self.did(did, Some(key))
    }

    fn paste(&mut self, text: &str, _context: &Context) -> Next {
        let page = self.page();
        let did = self.form.paste(text, &page);
        self.did(did, None)
    }

    fn click(&mut self, col: u16, row: u16, _context: &Context) -> Next {
        let page = self.page();
        let did = self.form.click(col, row, &page);
        self.did(did, None)
    }

    fn wheel(&mut self, up: bool) {
        let page = self.page();
        self.form.wheel(up, &page);
    }

    fn draw(
        &mut self,
        buf: &mut Buffer,
        area: Rect,
        (_, colors, hits): (&Context, &Colors, &mut Hits),
    ) -> Option<(u16, u16)> {
        let page = self.page();
        self.form.draw(buf, area, &page, (colors, hits))
    }

    fn cells(&self) -> Option<(u16, u16)> {
        Some(crate::form::wants(&self.page()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Window;

    /// The editor of a text window at 2,3, 40 by 10.
    fn editor() -> WindowEditor {
        let window = Window::of_kind("text", "notes", Rect::new(2, 3, 40, 10)).expect("a kind");
        WindowEditor::new(1, &window.def).expect("an editor")
    }

    /// A change of `key` to `to`.
    fn change(key: &str, to: Option<&str>) -> Change {
        Change {
            character: String::new(),
            page: "window:notes".to_owned(),
            key: key.to_owned(),
            to: to.map(str::to_owned),
        }
    }

    /// The form holds the shared settings and the widget's own, each as
    /// the file has it.
    #[test]
    fn the_form_holds_a_windows_settings() {
        let page = editor().page();
        let value = |key: &str| {
            page.rows
                .iter()
                .find(|row| row.key == key)
                .map(|row| row.value.clone())
        };
        assert_eq!(value("cols"), Some(Value::Text("40".to_owned())));
        assert_eq!(value("show_border"), Some(Value::On(true)));
        assert!(page.rows.iter().any(|row| row.label == "This widget's own"));
        assert!(value("wordwrap").is_some(), "a text window's own");
    }

    /// The editor is as big as its rows and their values, not a share of
    /// the screen.
    #[test]
    fn the_editor_is_as_big_as_its_form() {
        let editor = editor();
        let (wide, tall) = editor.cells().expect("its own size");
        let rows = editor.page().rows.len();
        assert!((40..80).contains(&wide), "{wide} across");
        assert!(
            usize::from(tall) > rows && usize::from(tall) < rows + 12,
            "{tall} down"
        );
    }

    /// A change is made to the window handed over; a name changed is told
    /// by the name it had; one that does not read is refused.
    #[test]
    fn a_change_is_handed_over_or_refused() {
        let mut editor = editor();
        let Next::Window { was, def, .. } =
            editor.did(Did::Change(change("cols", Some("55"))), None)
        else {
            panic!("handed over");
        };
        assert_eq!(was, "notes");
        assert_eq!(def.base().cols.get(), 55);
        let Next::Window { was, def, .. } =
            editor.did(Did::Change(change("name", Some("log"))), None)
        else {
            panic!("handed over");
        };
        assert_eq!((was.as_str(), def.name()), ("notes", "log"));
        assert!(matches!(
            editor.did(Did::Change(change("rows", Some("tall"))), None),
            Next::Stay
        ));
        assert!(editor.form.note.is_some(), "why is said");
        let Next::Window { def, .. } =
            editor.did(Did::Change(change("border_sides", Some("top, left"))), None)
        else {
            panic!("handed over");
        };
        assert!(def.base().border_sides.top && !def.base().border_sides.bottom);
    }
}
