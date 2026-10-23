//! A settings page, as a play window draws a widget's own: its rows, each
//! edited as its kind is -- a toggle, a choice, a colour, a number, words, a
//! table of rows.
//!
//! The menu around the pages is `settings_menu.rs`.
//!
//! A text setting is typed and committed on Enter, or when the field is
//! left; a value that is not of its kind is refused here, before anything is
//! sent. *Use default* is offered where the page sets a value.

use std::collections::HashMap;

use hydra_ui::settings::{Cell, Change, Column, Page, Row, RowKind, Value};

/// What a row asks for.
enum Wanted {
    /// This value, as the command would type it.
    Set(String),
    /// The setting's default: taken out of the file.
    Default,
}

/// A table's rows, each its cells.
type Rows = Vec<Vec<String>>;

/// A table being edited.
#[derive(Debug, Default)]
struct TableEdit {
    /// Its rows as last read from the page.
    read: Rows,
    /// The rows last sent, until the page shows them.
    sent: Option<Rows>,
    /// The rows as they are now, with any new row not yet filled in.
    draft: Rows,
}

/// A page's state, which outlives a frame.
#[derive(Debug, Default)]
pub(crate) struct Menu {
    /// What is typed into a field, by page and key, while it has the focus.
    typed: HashMap<(String, String), String>,
    /// A table being edited, by page and key.
    tables: HashMap<(String, String), TableEdit>,
    /// What the page last said: why a value was not sent.
    note: Option<String>,
    /// The folded headings opened, by page and key.
    unfolded: std::collections::HashSet<(String, String)>,
}

/// What a row that picks from what there is offers: the fonts, the icons
/// folder's sheets and pictures, and the shown character as a condition's
/// row and a game value's try them.
#[derive(Clone, Copy)]
pub(crate) struct Pickers<'a> {
    /// The fonts a font's row offers.
    pub(crate) fonts: &'a crate::fonts::Names,
    /// The icons an icon's row offers.
    pub(crate) icons: &'a crate::hotbar_editor::icon::Folder,
    /// The shown character, whose state a condition's row marks each test
    /// against and a game value's row picks from; its effects' names.
    pub(crate) live: crate::highlight_editor::when::Live<'a, 'a>,
}

/// `page`'s head: its title, where it is kept and when a change takes
/// effect, and why it cannot be read when it cannot. Whether its rows are
/// to be drawn under it.
fn head(ui: &mut egui::Ui, page: &Page) -> bool {
    crate::form::head(
        ui,
        &page.title,
        Some(&format!(
            "Saved in {}; a change takes effect {}.",
            page.file, page.takes
        )),
    );
    if let Some(problem) = &page.problem {
        ui.colored_label(ui.visuals().error_fg_color, problem);
        return false;
    }
    true
}

impl Menu {
    /// Draw `page`, and what it last said; the change asked, if one was.
    pub(crate) fn page(
        &mut self,
        ui: &mut egui::Ui,
        page: &Page,
        pickers: Pickers<'_>,
    ) -> Option<Change> {
        let change = self.page_drawn(ui, "", page, pickers);
        if let Some(note) = &self.note {
            ui.colored_label(ui.visuals().error_fg_color, note);
        }
        change
    }

    /// `page` as [`Self::page`] draws it, but with no scroll of its own:
    /// for a caller that scrolls it and draws more under it. The change
    /// asked, if one was.
    pub(crate) fn headed(
        &mut self,
        ui: &mut egui::Ui,
        page: &Page,
        pickers: Pickers<'_>,
    ) -> Option<Change> {
        if !head(ui, page) {
            return None;
        }
        let change = self.grid(ui, "", page, pickers);
        if let Some(note) = &self.note {
            ui.colored_label(ui.visuals().error_fg_color, note);
        }
        change
    }

    /// `page`'s rows alone, under what its caller drew: no head, and no
    /// scroll of their own. The change asked, if one was.
    pub(crate) fn rows(
        &mut self,
        ui: &mut egui::Ui,
        page: &Page,
        pickers: Pickers<'_>,
    ) -> Option<Change> {
        self.grid(ui, "", page, pickers)
    }

    /// One page: where it is kept, when a change takes effect, and its rows.
    fn page_drawn(
        &mut self,
        ui: &mut egui::Ui,
        character: &str,
        page: &Page,
        pickers: Pickers<'_>,
    ) -> Option<Change> {
        if !head(ui, page) {
            return None;
        }
        egui::ScrollArea::vertical()
            .id_salt(("settings-page", &page.id))
            .auto_shrink(false)
            .show(ui, |ui| self.grid(ui, character, page, pickers))
            .inner
    }

    /// `page`'s rows in their grid, headed in sections, and its rows of
    /// buttons under them across the page. The change asked, if one was.
    fn grid(
        &mut self,
        ui: &mut egui::Ui,
        character: &str,
        page: &Page,
        pickers: Pickers<'_>,
    ) -> Option<Change> {
        let mut wanted = None;
        let lines = self.lines(page);
        // A band behind every other setting, from the first under each
        // heading; none behind a heading, which reads as a heading so.
        let mut since = 0;
        let banded: Vec<bool> = lines
            .iter()
            .map(|line| {
                if let Line::Setting(..) = line {
                    since += 1;
                    since % 2 == 0
                } else {
                    since = 0;
                    false
                }
            })
            .collect();
        let width = ui.available_width();
        let change = |asked: Wanted, row: &Row| Change {
            character: character.to_owned(),
            page: page.id.clone(),
            key: row.key.clone(),
            to: match asked {
                Wanted::Set(value) => Some(value),
                Wanted::Default => None,
            },
        };
        egui::Grid::new(("settings-rows", &page.id))
            .num_columns(3)
            .with_row_color(move |row, style| {
                banded
                    .get(row)
                    .copied()
                    .unwrap_or(false)
                    .then_some(style.visuals.faint_bg_color)
            })
            .show(ui, |ui| {
                for line in &lines {
                    match line {
                        Line::Air => {
                            ui.label("");
                        }
                        Line::Heading(label) => {
                            heading(ui, label, width, None);
                        }
                        Line::Fold(row, open) => {
                            if heading(ui, &row.label, width, Some(*open)).clicked() {
                                let key = fold_key(page, row);
                                if *open {
                                    self.unfolded.remove(&key);
                                } else {
                                    self.unfolded.insert(key);
                                }
                            }
                        }
                        Line::Setting(row, under) => {
                            if let Some(asked) = self.row(ui, page, row, pickers, *under) {
                                wanted = Some(change(asked, row));
                            }
                        }
                    }
                    ui.end_row();
                }
            });
        // Its rows of buttons, under the rest and across the page.
        let mut first = true;
        for row in &page.rows {
            let RowKind::Buttons(words) = &row.kind else {
                continue;
            };
            if first {
                ui.separator();
                first = false;
            }
            if let Some(asked) = buttons_row(ui, page, row, words) {
                wanted = Some(change(asked, row));
            }
        }
        wanted
    }

    /// `page`'s grid, line by line: air above each heading, a heading for
    /// each, a page's own or a table's where its settings are in several
    /// (a hunt profile's), and each setting, under a heading or not; a
    /// fold's settings only while it is open.
    fn lines<'a>(&self, page: &'a Page) -> Vec<Line<'a>> {
        let tables = page
            .rows
            .iter()
            .filter_map(|row| row.key.split_once('.').map(|(table, _)| table))
            .collect::<std::collections::BTreeSet<_>>()
            .len();
        let mut lines = Vec::new();
        let (mut table, mut folded, mut under) = (None, false, false);
        for row in &page.rows {
            // (a row of buttons is drawn under the rest, across the page)
            match row.kind {
                RowKind::Buttons(_) => continue,
                RowKind::Heading => {
                    folded = false;
                    under = true;
                    lines.extend([Line::Air, Line::Heading(row.label.as_str())]);
                    continue;
                }
                RowKind::Fold => {
                    let open = self.unfolded.contains(&fold_key(page, row));
                    folded = !open;
                    under = true;
                    lines.extend([Line::Air, Line::Fold(row, open)]);
                    continue;
                }
                _ => {}
            }
            if folded {
                continue;
            }
            let this = row.key.split_once('.').map(|(table, _)| table);
            if tables > 1
                && let Some(named) = this.filter(|named| Some(*named) != table)
            {
                under = true;
                lines.extend([Line::Air, Line::Heading(named)]);
            }
            table = this;
            lines.push(Line::Setting(row, under));
        }
        lines
    }

    /// One row: its name, its value to change, and *Use default* when the
    /// file sets it. What it asks, when anything.
    #[expect(
        clippy::too_many_lines,
        reason = "one row drawn in order: its name, its value by kind, its default"
    )]
    fn row(
        &mut self,
        ui: &mut egui::Ui,
        page: &Page,
        row: &Row,
        pickers: Pickers<'_>,
        under: bool,
    ) -> Option<Wanted> {
        // Under a heading, set in from it, so the section reads as one.
        let label = ui
            .horizontal(|ui| {
                if under {
                    ui.add_space(INDENT);
                }
                ui.label(&row.label)
            })
            .inner
            .on_hover_text(&row.help);
        let mut wanted = None;
        // The help on the control too, not the name alone: a checkbox, a
        // list or a field is what a player points at.
        // Greyed and still while the setting it rests on is off.
        let drawn = ui.scope(|ui| {
            if row.needs.is_some() {
                ui.disable();
            }
            match (&row.kind, &row.value) {
                (RowKind::Toggle, value) => {
                    let mut on = matches!(value, Value::On(true));
                    let toggled = ui.add(egui::Checkbox::without_text(&mut on));
                    // Its own label is empty; a screen reader hears the row's.
                    toggled.widget_info(|| {
                        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, on, &row.label)
                    });
                    if toggled.changed() {
                        wanted = Some(Wanted::Set(if on { "on" } else { "off" }.to_owned()));
                    }
                }
                (RowKind::Choice(choices), value) => {
                    // A list that drops down: the choices side by side would wrap
                    // in the value's narrow column, a letter to a line.
                    let now = shown(value);
                    let called = choices
                        .iter()
                        .find(|(choice, _)| *choice == now)
                        .map_or(now.as_str(), |(_, called)| called.as_str());
                    let dropped =
                        egui::ComboBox::from_id_salt(("settings-choice", &page.id, &row.key))
                            .selected_text(called)
                            .show_ui(ui, |ui| {
                                for (choice, called) in choices {
                                    if ui.selectable_label(now == *choice, called).clicked()
                                        && now != *choice
                                    {
                                        wanted = Some(Wanted::Set(choice.clone()));
                                    }
                                }
                            });
                    // It shows its choice; a screen reader hears the row's name.
                    dropped.response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, true, &row.label)
                    });
                }
                (RowKind::Color, value) => {
                    let mut rgb = rgb(&shown(value)).unwrap_or(GREY);
                    let picked = ui.color_edit_button_srgb(&mut rgb);
                    picked.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::ColorButton, true, &row.label)
                    });
                    if picked.changed() {
                        wanted = Some(Wanted::Set(hex(rgb)));
                    }
                }
                (RowKind::Slider { min, max, step }, value) => {
                    wanted = slider_row(ui, row, value, (*min, *max, *step));
                }
                (RowKind::TimeOfDay, value) => wanted = clock_row(ui, row, value),
                // (drawn by the page: `page_drawn`)
                (RowKind::Buttons(_) | RowKind::Heading | RowKind::Fold, _) => {}
                (RowKind::Font, value) => wanted = font_row(ui, page, row, value, pickers.fonts),
                (RowKind::Icon, value) => wanted = icon_row(ui, page, row, value, pickers.icons),
                (RowKind::IconLook, value) => wanted = icon_look_row(ui, page, row, value),
                (RowKind::Condition, value) => {
                    wanted = condition_row(ui, page, row, value, pickers.live);
                }
                (RowKind::GameValue, value) => {
                    let state = pickers.live.world.map(|world| world.state);
                    wanted = game_value_row(ui, page, row, value, state);
                }
                (RowKind::Map, value) => {
                    // Read-only, whatever the value: a hunt page shows a
                    // character's own setting, or a table of targets, as words.
                    // Only nothing is "none": a non-map value read as none would
                    // hide the setting in effect.
                    let words = shown(value);
                    let words = if words.is_empty() {
                        "none".to_owned()
                    } else {
                        words
                    };
                    ui.label(words).on_hover_text(&row.help);
                }
                (RowKind::Table(columns), value) => {
                    wanted = self.table(ui, &(page.id.clone(), row.key.clone()), columns, value);
                }
                (kind, value) => {
                    let shown = shown(value);
                    let key = (page.id.clone(), row.key.clone());
                    let mut text = self
                        .typed
                        .get(&key)
                        .cloned()
                        .unwrap_or_else(|| shown.clone());
                    // Sized outright: a grid gives a field only its column's
                    // width from the last frame, which would never grow. As wide
                    // as what is in it, within reason: a short word takes a short
                    // field.
                    #[expect(clippy::cast_precision_loss, reason = "a count of letters")]
                    let width = (text.chars().count() as f32)
                        .mul_add(8.0, 36.0)
                        .clamp(90.0, 220.0);
                    let size = egui::vec2(width, ui.spacing().interact_size.y);
                    let field = ui
                        .add_sized(size, egui::TextEdit::singleline(&mut text))
                        .labelled_by(label.id);
                    if field.has_focus() {
                        self.typed.insert(key, text);
                    } else {
                        self.typed.remove(&key);
                        if field.lost_focus() && text != shown {
                            match typed(kind, &text) {
                                Ok(to) => {
                                    self.note = None;
                                    wanted = Some(Wanted::Set(to));
                                }
                                Err(why) => self.note = Some(format!("{}: {why}", row.label)),
                            }
                        }
                    }
                }
            }
        });
        if let Some(needs) = &row.needs {
            drawn.response.on_disabled_hover_text(needs);
        } else if !row.help.is_empty() {
            drawn.response.on_hover_text(&row.help);
        }
        // Set here: a mark to put it back. Not set: where its value comes
        // from, when there is more than one place; else nothing, so the page
        // is not a column of the word *default*.
        if row.here {
            if ui
                .add_enabled(row.needs.is_none(), egui::Button::new("\u{21ba}").small())
                .on_hover_text("Back to the default: take this setting out of the file")
                .clicked()
            {
                wanted = Some(Wanted::Default);
            }
        } else if let Some(from) = &row.from {
            ui.weak(from);
        } else {
            ui.label("");
        }
        wanted
    }

    /// A table's rows to edit, each cell as its column holds it (words
    /// typed, a colour picked, one of a list chosen), with buttons to move a
    /// row up or down, one to take it out and one to add a row. The rows to
    /// send when a cell is changed (words when left) or a row moved or taken
    /// out; a row with nothing in it but what a new row starts with is not
    /// sent.
    fn table(
        &mut self,
        ui: &mut egui::Ui,
        key: &(String, String),
        columns: &[Column],
        value: &Value,
    ) -> Option<Wanted> {
        let rows = match value {
            Value::Table(rows) => rows.clone(),
            _ => Vec::new(),
        };
        let edit = self.tables.entry(key.clone()).or_insert_with(|| TableEdit {
            read: rows.clone(),
            sent: None,
            draft: rows.clone(),
        });
        // The page changed: by this table's own edit coming back, which
        // keeps the draft (and any row not yet filled in), or from elsewhere,
        // which wins.
        if edit.read != rows {
            if edit.sent.as_ref() != Some(&rows) {
                edit.draft.clone_from(&rows);
            }
            edit.sent = None;
            edit.read = rows;
        }
        let draft = &mut edit.draft;
        let mut edited = false;
        let mut gone = None;
        let mut moved = None;
        let count = draft.len();
        let widths = widths(ui, columns);
        ui.vertical(|ui| {
            egui::Grid::new(("settings-table", &key.0, &key.1))
                .striped(true)
                .show(ui, |ui| {
                    for column in columns {
                        ui.strong(&column.heading);
                    }
                    ui.end_row();
                    for (at, cells) in draft.iter_mut().enumerate() {
                        cells.resize(columns.len(), String::new());
                        for (column_at, (column, cell)) in
                            columns.iter().zip(cells.iter_mut()).enumerate()
                        {
                            let id = egui::Id::new((&key.0, &key.1, at, column_at));
                            edited |= table_cell(ui, id, column, cell, widths[column_at]);
                        }
                        if ui
                            .add_enabled(at > 0, egui::Button::new("\u{25b4}").small())
                            .on_hover_text("Move this row up")
                            .clicked()
                        {
                            moved = Some((at, at - 1));
                        }
                        if ui
                            .add_enabled(at + 1 < count, egui::Button::new("\u{25be}").small())
                            .on_hover_text("Move this row down")
                            .clicked()
                        {
                            moved = Some((at, at + 1));
                        }
                        if ui
                            .small_button("✕")
                            .on_hover_text("Take this row out")
                            .clicked()
                        {
                            gone = Some(at);
                        }
                        ui.end_row();
                    }
                });
            if ui.small_button("Add").clicked() {
                draft.push(columns.iter().map(Column::blank).collect());
            }
        });
        if let Some((from, to)) = moved {
            draft.swap(from, to);
            edited = true;
        }
        if let Some(at) = gone {
            draft.remove(at);
            edited = true;
        }
        let filled: Vec<Vec<String>> = draft
            .iter()
            .filter(|cells| {
                cells.iter().zip(columns).any(|(cell, column)| {
                    let cell = cell.trim();
                    !cell.is_empty() && cell != column.blank()
                })
            })
            .map(|cells| cells.iter().map(|cell| cell.trim().to_owned()).collect())
            .collect();
        let last = edit.sent.as_ref().unwrap_or(&edit.read);
        if !edited || filled == *last {
            return None;
        }
        edit.sent = Some(filled.clone());
        serde_json::to_string(&filled).ok().map(Wanted::Set)
    }
}

/// Each of `columns`' cells' width, in points: words a field's, the last
/// column's wider; a list's, its longest choice's and the arrow's; a
/// colour's, its own.
fn widths(ui: &egui::Ui, columns: &[Column]) -> Vec<f32> {
    columns
        .iter()
        .enumerate()
        .map(|(at, column)| match &column.cell {
            Cell::Words if at + 1 == columns.len() => 180.0,
            Cell::Words => 100.0,
            Cell::Colour { .. } => 0.0,
            Cell::Choice(choices) => {
                let widest = choices
                    .iter()
                    .map(|(_, called)| {
                        egui::WidgetText::from(called.as_str())
                            .into_galley(
                                ui,
                                Some(egui::TextWrapMode::Extend),
                                f32::INFINITY,
                                egui::TextStyle::Button,
                            )
                            .size()
                            .x
                    })
                    .fold(60.0_f32, f32::max);
                widest + ui.spacing().icon_width + ui.spacing().button_padding.x * 3.0
            }
        })
        .collect()
}

/// A table's `cell` under `column`, `width` points wide where its kind
/// takes one: words in a field, a colour by its swatch, one of a list
/// from it. Whether it changed: words when the field is left.
fn table_cell(
    ui: &mut egui::Ui,
    id: egui::Id,
    column: &Column,
    cell: &mut String,
    width: f32,
) -> bool {
    match &column.cell {
        Cell::Words => {
            let size = egui::vec2(width, ui.spacing().interact_size.y);
            ui.add_sized(size, egui::TextEdit::singleline(cell))
                .lost_focus()
        }
        Cell::Colour { none } => colour_cell(ui, cell, *none, &column.heading),
        Cell::Choice(choices) => {
            let before = cell.clone();
            let shown = choices
                .iter()
                .find(|(value, _)| value == cell.trim())
                .map_or_else(
                    || {
                        if cell.trim().is_empty() {
                            "pick one".to_owned()
                        } else {
                            cell.clone()
                        }
                    },
                    |(_, called)| called.clone(),
                );
            egui::ComboBox::from_id_salt(id)
                .selected_text(shown.clone())
                .width(width)
                .show_ui(ui, |ui| {
                    for (value, called) in choices {
                        ui.selectable_value(cell, value.clone(), called);
                    }
                })
                .response
                .widget_info(|| {
                    let mut info = egui::WidgetInfo::labeled(
                        egui::WidgetType::ComboBox,
                        true,
                        &column.heading,
                    );
                    info.current_text_value = Some(shown.clone());
                    info
                });
            *cell != before
        }
    }
}

/// A table's colour `cell` by its swatch, which opens the colour picker;
/// with `none`, a cell may be left without one, and says so. Whether it
/// changed.
fn colour_cell(ui: &mut egui::Ui, cell: &mut String, none: bool, heading: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        if none && cell.trim().is_empty() {
            if ui
                .small_button("none")
                .on_hover_text("No colour of its own: click to give it one")
                .clicked()
            {
                *cell = hex(GREY);
                changed = true;
            }
            return;
        }
        let mut picked = rgb(cell).unwrap_or(GREY);
        let swatch = ui.color_edit_button_srgb(&mut picked);
        swatch.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::ColorButton, true, heading)
        });
        if swatch.changed() {
            *cell = hex(picked);
            changed = true;
        }
        if none
            && ui
                .small_button("\u{2715}")
                .on_hover_text("No colour of its own")
                .clicked()
        {
            cell.clear();
            changed = true;
        }
    });
    changed
}

/// The grey a colour starts from when there is none to show.
const GREY: [u8; 3] = [0x80, 0x80, 0x80];

/// A value as a field shows it: a list's items joined by commas.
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

/// What was typed for a setting of `kind`, written as it would be typed after
/// `;heal set <key>`: a number as it is, words quoted, a list in brackets.
///
/// # Errors
///
/// What was typed is not of that kind, in words for the player.
pub(crate) fn typed(kind: &RowKind, text: &str) -> Result<String, String> {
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
        | RowKind::Heading
        | RowKind::Fold
        | RowKind::Icon
        | RowKind::IconLook
        | RowKind::Condition
        | RowKind::GameValue => Err("changed another way".to_owned()),
    }
}

/// A slider's row: its value from `min` to `max` in steps of `step`,
/// changed as it moves, so what it sets is seen at once. What it asks.
fn slider_row(
    ui: &mut egui::Ui,
    row: &Row,
    value: &Value,
    (min, max, step): (f64, f64, f64),
) -> Option<Wanted> {
    let mut n = shown(value).parse::<f64>().unwrap_or(min).clamp(min, max);
    let slid = ui.add(egui::Slider::new(&mut n, min..=max).step_by(step));
    slid.widget_info(|| egui::WidgetInfo::slider(true, n, &row.label));
    moved(&slid).then(|| Wanted::Set(n.to_string()))
}

/// Whether the player moved `slid`, a slider: dragged, clicked, or typed
/// or stepped with keys while it has the focus. A slider also reports a
/// change when it only snaps the value it was given to its step -- 19:07 to
/// 19:00 -- every frame, which is no change of the player's, and would be
/// sent in place of the one they made on another row.
fn moved(slid: &egui::Response) -> bool {
    slid.changed()
        && (slid.dragged()
            || slid.drag_stopped()
            || slid.clicked()
            || slid.has_focus()
            || slid.lost_focus())
}

/// How wide a button of a row of them is at least, points: four to six
/// fit across a page.
const BUTTON_WIDTH: f32 = 96.0;

/// A row of buttons to toggle ([`RowKind::Buttons`]): its label a heading,
/// its buttons in columns across the page, as many as fit (four to six),
/// each as wide; a button on is lit, as the hub's *Performance* is. The
/// words on after a click, when one was.
fn buttons_row(
    ui: &mut egui::Ui,
    page: &Page,
    row: &Row,
    words: &[(String, String)],
) -> Option<Wanted> {
    let on: &[String] = match &row.value {
        Value::List(on) => on,
        _ => &[],
    };
    ui.add_space(ui.spacing().item_spacing.y);
    ui.strong(&row.label).on_hover_text(&row.help);
    let gap = ui.spacing().item_spacing.x;
    let width = ui.available_width();
    let mut columns: u8 = 6;
    while columns > 4 && (BUTTON_WIDTH + gap) * f32::from(columns) - gap > width {
        columns -= 1;
    }
    let each =
        ((width - gap * f32::from(columns - 1)) / f32::from(columns)).max(BUTTON_WIDTH * 0.5);
    let size = egui::vec2(each, ui.spacing().interact_size.y);
    let mut clicked = None;
    egui::Grid::new(("settings-buttons", &page.id, &row.key))
        .num_columns(usize::from(columns))
        .show(ui, |ui| {
            for (at, (word, called)) in words.iter().enumerate() {
                let lit = on.contains(word);
                let button = ui
                    .add_sized(size, egui::Button::selectable(lit, called.as_str()))
                    .on_hover_text(&row.help);
                if button.clicked() {
                    clicked = Some(word.as_str());
                }
                if (at + 1) % usize::from(columns) == 0 {
                    ui.end_row();
                }
            }
        });
    let clicked = clicked?;
    // each as it was, the one clicked turned over
    let now: Vec<&str> = words
        .iter()
        .map(|(word, _)| word.as_str())
        .filter(|word| on.iter().any(|one| one.as_str() == *word) != (*word == clicked))
        .collect();
    Some(if now.is_empty() {
        Wanted::Default
    } else {
        Wanted::Set(now.join(","))
    })
}

/// A time of day's row ([`RowKind::TimeOfDay`]): a slider over the day, a
/// quarter hour a step, its value shown as a clock reads it. What it asks.
fn clock_row(ui: &mut egui::Ui, row: &Row, value: &Value) -> Option<Wanted> {
    let mut hours = shown(value).parse::<f64>().unwrap_or(12.0).clamp(0.0, 24.0);
    let slid = ui.add(
        egui::Slider::new(&mut hours, 0.0..=24.0)
            .step_by(0.25)
            .custom_formatter(|hours, _| clock(hours))
            .custom_parser(clock_read),
    );
    slid.widget_info(|| egui::WidgetInfo::slider(true, hours, &row.label));
    moved(&slid).then(|| Wanted::Set(hours.to_string()))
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

/// A font's row: its value chosen from the fonts there are
/// ([`crate::fonts::picker`]); none, the default. What it asks.
fn font_row(
    ui: &mut egui::Ui,
    page: &Page,
    row: &Row,
    value: &Value,
    fonts: &crate::fonts::Names,
) -> Option<Wanted> {
    let mut chosen = match value {
        Value::Text(name) if !name.is_empty() => Some(name.clone()),
        _ => None,
    };
    let id = ui.make_persistent_id(("settings-font", &page.id, &row.key));
    crate::fonts::picker(ui, id, &mut chosen, fonts, "the theme's")
        .then(|| chosen.map_or(Wanted::Default, Wanted::Set))
}

/// How far a setting under a heading is set in from it, in points.
const INDENT: f32 = 12.0;

/// One line of a page's grid ([`Menu::lines`]).
enum Line<'a> {
    /// Air above a heading.
    Air,
    /// A heading over the settings after it.
    Heading(&'a str),
    /// A fold's heading, and whether it is open.
    Fold(&'a Row, bool),
    /// A setting, and whether a heading stands over it.
    Setting(&'a Row, bool),
}

/// What a fold is kept open by: its key, or its name for one that has none.
fn fold_key(page: &Page, row: &Row) -> (String, String) {
    let key = if row.key.is_empty() {
        &row.label
    } else {
        &row.key
    };
    (page.id.clone(), key.clone())
}

/// A heading `label` in its grid row: larger than a setting's name, in the
/// theme's accent, over a line `width` across, so it reads as a heading
/// and not a setting; a fold's with its mark, `open` or shut. It takes no
/// width of the names' column. Its response, for a fold to be clicked.
fn heading(ui: &mut egui::Ui, label: &str, width: f32, open: Option<bool>) -> egui::Response {
    let accent = crate::theme::color(ui.ctx(), crate::theme::T::Accent);
    let mut font = egui::TextStyle::Body.resolve(ui.style());
    font.size *= 1.15;
    let text = match open {
        Some(true) => format!("\u{25be} {label}"),
        Some(false) => format!("\u{25b8} {label}"),
        None => label.to_owned(),
    };
    let galley = ui.painter().layout_no_wrap(text, font, accent);
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(0.0, galley.size().y + 4.0), egui::Sense::hover());
    let at = egui::Rect::from_min_size(rect.min, galley.size());
    let sense = if open.is_some() {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let response = ui.interact(at, ui.id().with(("settings-heading", label)), sense);
    let kind = if open.is_some() {
        egui::WidgetType::Button
    } else {
        egui::WidgetType::Label
    };
    response.widget_info(|| egui::WidgetInfo::labeled(kind, true, label));
    ui.painter().galley(at.min, galley, accent);
    ui.painter().hline(
        rect.left()..=rect.left() + width,
        rect.bottom(),
        egui::Stroke::new(1.0, accent.gamma_multiply(0.5)),
    );
    if open.is_some() {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// An icon's row: what it shows, picked as a hotbar button's icon is, from
/// the icons folder's sheets and pictures (`hotbar_editor::icon::source_ui`);
/// none, the default. How it is drawn is its look's row. What it asks: the
/// icon in JSON, as the row holds it.
fn icon_row(
    ui: &mut egui::Ui,
    page: &Page,
    row: &Row,
    value: &Value,
    icons: &crate::hotbar_editor::icon::Folder,
) -> Option<Wanted> {
    let before: Option<hydra_ui::hotbar::Icon> = match value {
        Value::Text(written) => serde_json::from_str(written).ok(),
        _ => None,
    };
    let mut icon = before.clone();
    ui.vertical(|ui| {
        let salt = format!("{}/{}", page.id, row.key);
        crate::hotbar_editor::icon::source_ui(ui, &mut icon, icons, &salt);
    });
    if icon == before {
        return None;
    }
    match icon.filter(|icon| icon.art != hydra_ui::hotbar::Art::None) {
        Some(icon) => serde_json::to_string(&icon).ok().map(Wanted::Set),
        None => Some(Wanted::Default),
    }
}

/// An icon's look's row: grey, and its border, over the icon the row's
/// value holds. What it asks: the whole icon, in JSON, changed; nothing
/// with no icon to draw.
fn icon_look_row(ui: &mut egui::Ui, page: &Page, row: &Row, value: &Value) -> Option<Wanted> {
    let Value::Text(written) = value else {
        return None;
    };
    let before: hydra_ui::hotbar::Icon = serde_json::from_str(written).ok()?;
    let mut icon = before.clone();
    let salt = format!("{}/{}", page.id, row.key);
    crate::hotbar_editor::icon::look_ui(ui, &mut icon, &salt);
    (icon != before)
        .then(|| serde_json::to_string(&icon).ok().map(Wanted::Set))
        .flatten()
}

/// A condition's row: the highlight editor's *When* builder over the
/// condition it holds, each test marked as it holds now for the character
/// `live` tries it on. What it asks: the condition in JSON, as the row
/// holds it; none built, the default.
fn condition_row(
    ui: &mut egui::Ui,
    page: &Page,
    row: &Row,
    value: &Value,
    live: crate::highlight_editor::when::Live<'_, '_>,
) -> Option<Wanted> {
    let before: Option<hydra_ui::condition::Condition> = match value {
        Value::Text(written) => serde_json::from_str(written).ok(),
        _ => None,
    };
    let mut when = before.clone();
    ui.push_id(("settings-condition", &page.id, &row.key), |ui| {
        ui.vertical(|ui| crate::highlight_editor::when::when_live(ui, &mut when, live));
    });
    if when == before {
        return None;
    }
    match when {
        Some(when) => serde_json::to_string(&when).ok().map(Wanted::Set),
        None => Some(Wanted::Default),
    }
}

/// A game value's row: the value picked and what it is now in `state`, and
/// the Field widget's picker, closed until opened, to pick another. What it
/// asks: the path picked in JSON, as the row holds it.
fn game_value_row(
    ui: &mut egui::Ui,
    page: &Page,
    row: &Row,
    value: &Value,
    state: Option<&hydra_model::GameState>,
) -> Option<Wanted> {
    let path: Vec<String> = match value {
        Value::Text(written) => serde_json::from_str(written).unwrap_or_default(),
        _ => Vec::new(),
    };
    let key = egui::Id::new(("settings-game-value", &page.id, &row.key));
    let mut picked = None;
    ui.vertical(|ui| {
        if path.is_empty() {
            ui.weak("None picked yet.");
        } else {
            let now = state.and_then(|state| crate::widget::field::read(ui, state, &path, key));
            ui.label(format!(
                "{} = {}",
                path.join(" › "),
                now.as_deref().unwrap_or("not found")
            ));
        }
        egui::CollapsingHeader::new("Pick a value")
            .id_salt(key.with("open"))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(key.with("scroll"))
                    .max_height(280.0)
                    .show(ui, |ui| picked = crate::widget::field::pick(ui, state, key));
            });
    });
    picked
        .filter(|picked| *picked != path)
        .and_then(|picked| serde_json::to_string(&picked).ok())
        .map(Wanted::Set)
}

/// A colour written `#rrggbb`, as a colour row holds it.
#[must_use]
pub(crate) fn rgb(written: &str) -> Option<[u8; 3]> {
    let digits = written.trim().strip_prefix('#')?;
    if digits.len() != 6 {
        return None;
    }
    let byte = |at: usize| u8::from_str_radix(digits.get(at..at + 2)?, 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// A colour as a colour row writes it: `#rrggbb`.
#[must_use]
pub(crate) fn hex([red, green, blue]: [u8; 3]) -> String {
    format!("#{red:02x}{green:02x}{blue:02x}")
}

/// `text` as a TOML string: in quotes, a quote or a backslash in it escaped.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Words [`typed`] quoted, as they were typed; anything not in quotes, as
/// it is.
pub(crate) fn unquoted(written: &str) -> String {
    let Some(inner) = written
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    else {
        return written.to_owned();
    };
    let mut words = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        words.push(match c {
            '\\' => chars.next().unwrap_or(c),
            _ => c,
        });
    }
    words
}

#[cfg(test)]
mod icon_tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use hydra_ui::hotbar::{Art, Icon};
    use hydra_ui::settings::{Page, Row, RowKind, Value};

    use super::{Wanted, icon_row};

    /// An icon's row draws the hotbar editor's picker over the icon it
    /// holds; choosing none asks for the default, taking the icon away.
    #[test]
    fn an_icon_row_offers_the_icon_picker() {
        let icon = Icon::of(Art::Image("sword.png".to_owned()));
        let row = Row {
            key: "indicator_icon".to_owned(),
            label: "Icon".to_owned(),
            help: String::new(),
            kind: RowKind::Icon,
            value: Value::Text(serde_json::to_string(&icon).unwrap()),
            here: true,
            from: None,
            needs: None,
        };
        let page = Page {
            id: "widget:1".to_owned(),
            title: "Stunned".to_owned(),
            file: "layout".to_owned(),
            takes: "at once".to_owned(),
            problem: None,
            rows: vec![row.clone()],
        };
        let folder = crate::hotbar_editor::icon::Folder::default();
        let mut harness = Harness::builder().with_size((500.0, 200.0)).build_ui_state(
            move |ui, asked: &mut Option<bool>| {
                if let Some(wanted) = icon_row(ui, &page, &row, &row.value, &folder) {
                    *asked = Some(matches!(wanted, Wanted::Default));
                }
            },
            None,
        );
        harness.run();
        assert!(harness.query_by_label("an image").is_some(), "the picker");
        harness.get_by_label("none").click();
        harness.run();
        assert_eq!(harness.state(), &Some(true), "none: the default");
    }
}

#[cfg(test)]
mod rule_tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use hydra_ui::condition::{Condition, Flags, World};
    use hydra_ui::settings::{Page, Row, RowKind, Value};

    use super::{Wanted, condition_row, game_value_row};
    use crate::highlight_editor::when::Live;

    /// A page of one row, `kind`, holding `value`.
    fn one_row(kind: RowKind, value: Value) -> (Page, Row) {
        let row = Row {
            key: "custom_rule".to_owned(),
            label: "Rule".to_owned(),
            help: String::new(),
            kind,
            value,
            here: true,
            from: None,
            needs: None,
        };
        let page = Page {
            id: "widget:1".to_owned(),
            title: "Low mana".to_owned(),
            file: "layout".to_owned(),
            takes: "at once".to_owned(),
            problem: None,
            rows: vec![row.clone()],
        };
        (page, row)
    }

    /// What a row asked: the value set, or `None` for its default.
    type Asked = Option<Option<String>>;

    fn asked(wanted: Wanted) -> Option<String> {
        match wanted {
            Wanted::Set(value) => Some(value),
            Wanted::Default => None,
        }
    }

    /// A condition's row draws the When builder over the condition it
    /// holds, tried on the character; a test added asks for the condition
    /// in JSON.
    #[test]
    fn a_condition_row_builds_with_the_when_builder() {
        let held = Condition::All {
            conditions: vec![Condition::Indicator {
                id: "stunned".to_owned(),
                active: true,
            }],
        };
        let json = serde_json::to_string(&held).unwrap();
        let (page, row) = one_row(RowKind::Condition, Value::Text(json));
        let mut state = crate::fixture::snapshot().state;
        state.status.set("stunned", true);
        let flags = Flags::default();
        let mut harness = Harness::builder().with_size((700.0, 240.0)).build_ui_state(
            move |ui, said: &mut Asked| {
                let world = World {
                    state: &state,
                    flags: &flags,
                    statuses: &flags,
                    unix: 0,
                };
                let live = Live {
                    world: Some(&world),
                    names: &[],
                };
                if let Some(wanted) = condition_row(ui, &page, &row, &row.value, live) {
                    *said = Some(asked(wanted));
                }
            },
            None,
        );
        harness.run();
        assert!(
            harness.query_by_label("+ condition").is_some(),
            "the builder"
        );
        assert_eq!(harness.state(), &None, "nothing asked while untouched");
        harness.get_by_label("+ condition").click();
        harness.run();
        let built: Option<Condition> = harness
            .state()
            .clone()
            .flatten()
            .and_then(|written| serde_json::from_str(&written).ok());
        let Some(Condition::All { conditions }) = built else {
            panic!("a condition in JSON: {:?}", harness.state());
        };
        assert_eq!(conditions.len(), 2, "a test added");
    }

    /// A game value's row says the value picked and what it is now, and
    /// offers the Field widget's picker; a value picked asks for its path.
    #[test]
    fn a_game_value_row_picks_from_the_state() {
        let (page, row) = one_row(
            RowKind::GameValue,
            Value::Text(r#"["prepared"]"#.to_owned()),
        );
        let mut state = crate::fixture::snapshot().state;
        state.prepared = Some("Spirit Shield".to_owned());
        state.right_hand = hydra_model::Hand::Empty;
        let mut harness = Harness::builder().with_size((700.0, 400.0)).build_ui_state(
            move |ui, said: &mut Asked| {
                if let Some(wanted) = game_value_row(ui, &page, &row, &row.value, Some(&state)) {
                    *said = Some(asked(wanted));
                }
            },
            None,
        );
        harness.run();
        assert!(
            harness.query_by_label("prepared = Spirit Shield").is_some(),
            "what it is now"
        );
        harness.get_by_label("Pick a value").click();
        harness.run();
        // The state's tree, each value a button.
        harness.get_by_label("right_hand: Empty").click();
        harness.run();
        let picked: Option<Vec<String>> = harness
            .state()
            .clone()
            .flatten()
            .and_then(|written| serde_json::from_str(&written).ok());
        assert_eq!(
            picked.and_then(|path| path.first().cloned()).as_deref(),
            Some("right_hand"),
            "its path asked"
        );
    }
}

#[cfg(test)]
mod table_tests {
    use egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use hydra_ui::settings::{Column, Value};

    use super::{Menu, Wanted};

    /// A table row as the menu draws it, and what it last asked for.
    struct Table {
        menu: Menu,
        value: Value,
        asked: Option<String>,
    }

    fn harness(value: Value) -> Harness<'static, Table> {
        harness_of(Column::all_words(&["Page", "Name", "Command"]), value)
    }

    /// A table of `columns` holding `value`.
    fn harness_of(columns: Vec<Column>, value: Value) -> Harness<'static, Table> {
        Harness::builder().with_size((700.0, 300.0)).build_ui_state(
            move |ui, table: &mut Table| {
                let key = ("widget:1".to_owned(), "links".to_owned());
                let value = table.value.clone();
                if let Some(Wanted::Set(to)) = table.menu.table(ui, &key, &columns, &value) {
                    table.asked = Some(to);
                }
            },
            Table {
                menu: Menu::default(),
                value,
                asked: None,
            },
        )
    }

    /// A row added and filled in is sent when its last cell is left; a row
    /// left empty is not; a row taken out is sent without it.
    #[test]
    fn a_row_is_added_filled_in_and_taken_out() {
        let mut harness = harness(Value::Table(Vec::new()));
        harness.run();
        harness.get_by_label("Add").click();
        harness.run();
        assert_eq!(harness.query_all_by_role(Role::TextInput).count(), 3);
        harness.get_by_label("Add").click();
        harness.run();
        for (at, words) in ["Hunt", "hide", "hide"].iter().enumerate() {
            let field = harness
                .query_all_by_role(Role::TextInput)
                .nth(at)
                .expect("a cell");
            field.click();
            harness.run();
            harness
                .query_all_by_role(Role::TextInput)
                .nth(at)
                .expect("a cell")
                .type_text(words);
            harness.run();
        }
        // Leaving the last cell sends the filled row, not the empty one.
        harness
            .query_all_by_role(Role::TextInput)
            .nth(3)
            .expect("the next row")
            .click();
        harness.run();
        assert_eq!(
            harness.state().asked.as_deref(),
            Some(r#"[["Hunt","hide","hide"]]"#)
        );

        let sent = harness.state().asked.clone().unwrap_or_default();
        let rows: Vec<Vec<String>> = serde_json::from_str(&sent).unwrap_or_default();
        harness.state_mut().value = Value::Table(rows);
        harness.run();
        harness
            .get_all_by_label("✕")
            .next()
            .expect("a row's ✕")
            .click();
        harness.run();
        assert_eq!(harness.state().asked.as_deref(), Some("[]"));
    }

    /// A list's cell is picked from its choices and shows what a player
    /// calls the one picked; a colour's cell is its swatch, no field to
    /// type in. A row added starts grey and is not sent until its choice is
    /// picked.
    #[test]
    fn a_cell_is_picked_as_its_column_holds() {
        let columns = vec![
            Column::choice(
                "Circle",
                vec![
                    ("1".to_owned(), "Minor Spirit (100s)".to_owned()),
                    ("9".to_owned(), "Wizard (900s)".to_owned()),
                ],
            ),
            Column::colour("Colour"),
        ];
        let wizard = vec!["9".to_owned(), "#d07040".to_owned()];
        let mut harness = harness_of(columns, Value::Table(vec![wizard]));
        harness.run();
        assert_eq!(harness.query_all_by_role(Role::TextInput).count(), 0);
        assert_eq!(harness.query_all_by_role(Role::ColorWell).count(), 1);
        let shown: Vec<Option<String>> = harness
            .query_all_by_role(Role::ComboBox)
            .map(|combo| combo.value())
            .collect();
        assert_eq!(shown, [Some("Wizard (900s)".to_owned())]);

        harness.get_by_label("Add").click();
        harness.run();
        assert_eq!(harness.query_all_by_role(Role::ColorWell).count(), 2);
        assert_eq!(harness.state().asked, None, "nothing but grey: not sent");
        harness
            .query_all_by_role(Role::ComboBox)
            .nth(1)
            .expect("the new row's")
            .click();
        harness.run();
        harness.get_by_label("Minor Spirit (100s)").click();
        harness.run();
        assert_eq!(
            harness.state().asked.as_deref(),
            Some(r##"[["9","#d07040"],["1","#808080"]]"##)
        );
    }
}

#[cfg(test)]
mod heading_tests {
    use egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use hydra_ui::settings::{Page, Row, RowKind, Value};

    use super::{INDENT, Line, Menu, Pickers, fold_key};

    fn setting(label: &str) -> Row {
        Row {
            key: label.to_lowercase(),
            label: label.to_owned(),
            help: String::new(),
            kind: RowKind::Toggle,
            value: Value::On(false),
            here: false,
            from: None,
            needs: None,
        }
    }

    fn page(rows: Vec<Row>) -> Page {
        Page {
            id: "widget:1".to_owned(),
            title: "Stunned".to_owned(),
            file: "layout".to_owned(),
            takes: "at once".to_owned(),
            problem: None,
            rows,
        }
    }

    /// A page's grid, line by line: air over each heading; a setting
    /// under a heading set in, one above every heading not; a fold's
    /// settings only while it is open, two folds with no key of their own
    /// kept apart by their names.
    #[test]
    fn a_pages_lines_are_its_headings_and_their_settings() {
        let page = page(vec![
            setting("Alone"),
            Row::heading("First"),
            setting("Under"),
            Row::fold("Shut"),
            setting("Folded"),
            Row::fold("Other"),
            setting("Also folded"),
        ]);
        let said = |menu: &Menu| -> Vec<String> {
            menu.lines(&page)
                .iter()
                .map(|line| match line {
                    Line::Air => "air".to_owned(),
                    Line::Heading(label) => format!("# {label}"),
                    Line::Fold(row, open) => {
                        format!("{} {}", if *open { "v" } else { ">" }, row.label)
                    }
                    Line::Setting(row, under) => {
                        format!("{}{}", if *under { "  " } else { "" }, row.label)
                    }
                })
                .collect()
        };
        let mut menu = Menu::default();
        assert_eq!(
            said(&menu),
            [
                "Alone", "air", "# First", "  Under", "air", "> Shut", "air", "> Other"
            ]
        );
        menu.unfolded.insert(fold_key(&page, &page.rows[3]));
        assert_eq!(
            said(&menu),
            [
                "Alone", "air", "# First", "  Under", "air", "v Shut", "  Folded", "air", "> Other"
            ],
            "the one opened alone"
        );
    }

    /// Drawn, a heading is taller than a setting's name, and the setting
    /// under it is set in from one above every heading; a click on a fold
    /// opens it.
    #[test]
    fn a_heading_stands_out_and_its_settings_are_set_in() {
        let page = page(vec![
            setting("Alone"),
            Row::heading("First"),
            setting("Under"),
            Row::fold("Shut"),
            setting("Folded"),
        ]);
        let fonts = crate::fonts::Names::default();
        let icons = crate::hotbar_editor::icon::Folder::default();
        let mut harness = Harness::builder().with_size((500.0, 300.0)).build_ui_state(
            move |ui, menu: &mut Menu| {
                let pickers = Pickers {
                    fonts: &fonts,
                    icons: &icons,
                    live: crate::highlight_editor::when::Live {
                        world: None,
                        names: &[],
                    },
                };
                let _ = menu.page(ui, &page, pickers);
            },
            Menu::default(),
        );
        harness.run();
        let label = |name: &str| harness.get_by_role_and_label(Role::Label, name).rect();
        let (alone, under, first) = (label("Alone"), label("Under"), label("First"));
        assert!(first.height() > alone.height(), "{first:?} {alone:?}");
        assert!(
            (under.min.x - alone.min.x - INDENT).abs() < 0.5,
            "set in: {under:?} {alone:?}"
        );
        let folded = |harness: &Harness<'_, Menu>| {
            harness
                .query_by_role_and_label(Role::Label, "Folded")
                .is_some()
        };
        assert!(!folded(&harness), "folded");
        harness.get_by_role_and_label(Role::Button, "Shut").click();
        harness.run();
        assert!(folded(&harness), "opened");
    }

    /// A setting that rests on another, off, is greyed: a click on it
    /// sends nothing, where a click on one free sends its change.
    #[test]
    fn a_setting_resting_on_one_off_is_greyed_and_sends_nothing() {
        let page = page(vec![
            setting("Free"),
            Row {
                needs: Some("Turn on Free first.".to_owned()),
                ..setting("Resting")
            },
        ]);
        let fonts = crate::fonts::Names::default();
        let icons = crate::hotbar_editor::icon::Folder::default();
        let mut harness = Harness::builder().with_size((500.0, 200.0)).build_ui_state(
            move |ui, (menu, sent): &mut (Menu, Vec<String>)| {
                let pickers = Pickers {
                    fonts: &fonts,
                    icons: &icons,
                    live: crate::highlight_editor::when::Live {
                        world: None,
                        names: &[],
                    },
                };
                if let Some(change) = menu.page(ui, &page, pickers) {
                    sent.push(change.key);
                }
            },
            (Menu::default(), Vec::new()),
        );
        harness.run();
        harness
            .get_by_role_and_label(Role::CheckBox, "Resting")
            .click();
        harness.run();
        assert!(harness.state().1.is_empty(), "greyed: nothing sent");
        harness
            .get_by_role_and_label(Role::CheckBox, "Free")
            .click();
        harness.run();
        assert_eq!(harness.state().1, ["free"], "free: sent");
    }
}

#[cfg(test)]
mod clock_tests {
    use egui_kittest::Harness;
    use hydra_ui::settings::{Row, RowKind, Value};

    use super::clock_row;

    /// A time off the slider's quarter hours -- the login reward's 19:07 --
    /// is drawn at the nearest step and never sent until the player moves
    /// it: a snap sent every frame took the place of a click on the row
    /// above, so *Claim the login reward* would not stay on.
    #[test]
    fn a_time_off_the_step_is_not_sent_unmoved() {
        let row = Row {
            key: "time".to_owned(),
            label: "Claim at".to_owned(),
            help: String::new(),
            kind: RowKind::TimeOfDay,
            value: Value::Text((f64::from(19 * 60 + 7) / 60.0).to_string()),
            here: false,
            from: None,
            needs: None,
        };
        let mut harness = Harness::builder().with_size((400.0, 80.0)).build_ui_state(
            move |ui, sent: &mut usize| {
                if clock_row(ui, &row, &row.value).is_some() {
                    *sent += 1;
                }
            },
            0,
        );
        harness.run();
        harness.run();
        assert_eq!(harness.state(), &0, "nothing sent while untouched");
    }
}
