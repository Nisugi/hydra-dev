//! The Field widget: one value of the game state, wherever it is, on a line
//! of its own -- `level 42`, `silver 1,204`.
//!
//! A field is found by its path through the game state's print, the tree
//! the Game state widget shows (`state.rs`): each step a field's name, or an
//! item's place in a list, `[2]`. So any value the model holds can be
//! shown, and a field added to the model can be shown with no change here.
//! The print has no names of its own to keep a choice by: a field the model
//! renames is "not found" until it is picked again.
//!
//! What is shown is the value alone, as plainly as the print allows:
//! `Some(42)` is `42`, `None` is `—`, a quoted string its words; a list or a
//! record shows how many it holds. The field's name is in its hover text,
//! and names its cell in the cards' editor ([`name`]).
//!
//! [`pick`] is the picker the cards' editor offers: the tree to open and
//! choose from, and a filter that finds any line.

use egui::{Id, RichText};
use hydra_model::GameState;

use super::state::{EVERY, Line, printed, top};

/// The most fields the picker's filter lists.
const FOUND: usize = 200;

/// The field at `path` in `state`, drawn as its value alone; the print
/// kept under `key`, which every field drawn from one character shares.
pub(crate) fn draw(ui: &mut egui::Ui, state: Option<&GameState>, path: &[String], key: Id) {
    let value = match state {
        Some(state) => read(ui, state, path, key).unwrap_or_else(|| "not found".to_owned()),
        None => "—".to_owned(),
    };
    ui.horizontal(|ui| {
        ui.add(egui::Label::new(value.as_str()).truncate())
            .on_hover_text(format!("{}: {value}", path.join(" › ")));
    });
}

/// The value at `path` in `state`, said as [`draw`] shows it; none when
/// nothing is there. The print kept under `key`, and drawn again so what is
/// read is never older than the print.
pub(crate) fn read(ui: &egui::Ui, state: &GameState, path: &[String], key: Id) -> Option<String> {
    let printed = printed(ui, state, key);
    ui.ctx().request_repaint_after(EVERY);
    value(top(&printed.tree), path)
}

/// What a field at `path` is called: its last name, words apart, and the
/// place in its list when it is an item of one -- `effects 2`.
pub(crate) fn name(path: &[String]) -> String {
    let words = |step: &str| step.trim_matches('"').replace('_', " ");
    match path {
        [] => "Field".to_owned(),
        [.., named, last] if place(last).is_some() && place(named).is_none() => {
            format!("{} {}", words(named), place(last).unwrap_or_default())
        }
        [.., last] => match place(last) {
            Some(at) => format!("item {at}"),
            None => words(last),
        },
    }
}

/// A step that is an item's place in a list: its number.
fn place(step: &str) -> Option<usize> {
    step.strip_prefix('[')?.strip_suffix(']')?.parse().ok()
}

/// A line's name among its siblings, `at` being its place: what its print
/// says before `:` -- a field's name, or a map's quoted key -- or its place,
/// `[2]`, when it says none, as a list's items do.
fn step(text: &str, at: usize) -> String {
    named(text).map_or_else(|| format!("[{at}]"), str::to_owned)
}

/// The name a line's print gives it before `:`, if it gives one.
fn named(text: &str) -> Option<&str> {
    let text = text.trim();
    let end = if text.starts_with('"') {
        // A map's key: a quoted string, kept with its quotes.
        let mut escaped = false;
        let mut end = None;
        for (at, c) in text.char_indices().skip(1) {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                end = Some(at + 1);
                break;
            }
        }
        end?
    } else {
        text.find(|c: char| !(c.is_alphanumeric() || c == '_'))?
    };
    (end > 0 && text[end..].starts_with(':')).then(|| &text[..end])
}

/// What a line says after its name, if it has one.
fn said(text: &str) -> &str {
    let text = text.trim();
    match named(text) {
        Some(name) => text[name.len() + 1..].trim(),
        None => text,
    }
}

/// The value at `path` in `lines`, said plainly; `None` when nothing is
/// there.
pub(super) fn value(lines: &[Line], path: &[String]) -> Option<String> {
    let (first, rest) = path.split_first()?;
    let line = lines.iter().enumerate().find_map(|(at, line)| {
        let text = match line {
            Line::Leaf(text) | Line::Branch(text, _) => text,
        };
        (step(text, at) == *first).then_some(line)
    })?;
    match (line, rest) {
        (Line::Leaf(text), []) => Some(plain(said(text))),
        (Line::Branch(label, inside), []) => {
            let kind = said(label);
            Some(if kind.is_empty() {
                inside.len().to_string()
            } else {
                format!("{kind} ({})", inside.len())
            })
        }
        (Line::Branch(_, inside), rest) => value(inside, rest),
        (Line::Leaf(_), _) => None,
    }
}

/// A value as plainly as the print allows: `Some(42)` is `42`, `None` is
/// `—`, a quoted string its words.
fn plain(value: &str) -> String {
    let mut value = value.trim().trim_end_matches(',').trim();
    while let Some(inner) = value
        .strip_prefix("Some(")
        .and_then(|inner| inner.strip_suffix(')'))
    {
        value = inner.trim();
    }
    if value == "None" {
        return "—".to_owned();
    }
    if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
        value = &value[1..value.len() - 1];
    }
    value.to_owned()
}

/// The picker: `state`'s tree to open and choose a value from, or, with a
/// filter typed, every line it finds with where it is. The path chosen, if
/// one was. The print kept under `key`, as [`draw`]'s.
pub(crate) fn pick(ui: &mut egui::Ui, state: Option<&GameState>, key: Id) -> Option<Vec<String>> {
    let Some(state) = state else {
        ui.weak("Nobody is playing: a field is picked from a character's game state.");
        return None;
    };
    let printed = printed(ui, state, key);
    let filter_id = key.with("pick-filter");
    let mut filter = ui.data(|data| data.get_temp::<String>(filter_id).unwrap_or_default());
    ui.add(egui::TextEdit::singleline(&mut filter).hint_text("Find a field..."));
    ui.data_mut(|data| data.insert_temp(filter_id, filter.clone()));
    let lines = top(&printed.tree);
    let needle = filter.trim().to_lowercase();
    if needle.is_empty() {
        return branch(ui, lines, &mut Vec::new(), key.with("pick-tree"));
    }
    let mut found = Vec::new();
    finding(lines, &needle, &mut Vec::new(), &mut found);
    if found.is_empty() {
        ui.weak("Nothing matches.");
    }
    let mut chosen = None;
    for (path, text) in found {
        let shown = format!(
            "{} = {}",
            path.join(" › "),
            value(lines, &path).unwrap_or(text)
        );
        if ui
            .button(RichText::new(shown).monospace().small())
            .clicked()
        {
            chosen = Some(path);
        }
    }
    chosen
}

/// `lines` under `path` to open and choose from: a value chosen with a
/// click, a branch opened. The path chosen, if one was.
fn branch(
    ui: &mut egui::Ui,
    lines: &[Line],
    path: &mut Vec<String>,
    id: Id,
) -> Option<Vec<String>> {
    let mut chosen = None;
    for (at, line) in lines.iter().enumerate() {
        match line {
            Line::Leaf(text) => {
                path.push(step(text, at));
                if ui
                    .button(
                        RichText::new(text.trim_end_matches(','))
                            .monospace()
                            .small(),
                    )
                    .clicked()
                {
                    chosen = Some(path.clone());
                }
                path.pop();
            }
            Line::Branch(label, inside) => {
                path.push(step(label, at));
                let id = id.with(at);
                let opened = egui::CollapsingHeader::new(RichText::new(label).monospace().small())
                    .id_salt(id)
                    .show(ui, |ui| {
                        if ui
                            .small_button(format!("Pick this ({} in it)", inside.len()))
                            .clicked()
                        {
                            return Some(path.clone());
                        }
                        branch(ui, inside, path, id)
                    });
                chosen = chosen.or(opened.body_returned.flatten());
                path.pop();
            }
        }
    }
    chosen
}

/// Every line under `lines` whose print holds `needle`, with its path, at
/// most [`FOUND`].
fn finding(
    lines: &[Line],
    needle: &str,
    path: &mut Vec<String>,
    found: &mut Vec<(Vec<String>, String)>,
) {
    for (at, line) in lines.iter().enumerate() {
        if found.len() >= FOUND {
            return;
        }
        let (text, inside) = match line {
            Line::Leaf(text) => (text, None),
            Line::Branch(label, inside) => (label, Some(inside)),
        };
        path.push(step(text, at));
        if text.to_lowercase().contains(needle) {
            found.push((path.clone(), plain(said(text))));
        }
        if let Some(inside) = inside {
            finding(inside, needle, path, found);
        }
        path.pop();
    }
}

#[cfg(test)]
mod tests;
