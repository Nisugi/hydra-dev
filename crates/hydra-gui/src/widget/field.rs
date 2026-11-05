//! The Field widget: one value of the game state, wherever it is, on a line
//! of its own -- `level 42`, `silver 1,204`.
//!
//! A field is found by its path through the game state's print, the tree
//! the Game state widget shows (`state.rs`, `hydra_ui::printed`): each step
//! a field's name, or an item's place in a list, `[2]`. So any value the
//! model holds can be shown, and a field added to the model can be shown
//! with no change here. The print has no names of its own to keep a choice
//! by: a field the model renames is "not found" until it is picked again.
//!
//! What is shown is the value alone, as plainly as the print allows:
//! `Some(42)` is `42`, `None` is `—`, a quoted string its words; a list or a
//! record shows how many it holds. The field's path is in its hover text,
//! and its name names its cell in the cards' editor
//! (`hydra_ui::widget::field_name`).
//!
//! [`pick`] is the picker the cards' editor offers: the tree to open and
//! choose from, and a filter that finds any line.

use egui::{Id, RichText};
use hydra_model::GameState;
use hydra_ui::printed::{EVERY, Line, step, top, value};

use super::state::printed;

/// The most fields the picker's filter lists.
const FOUND: usize = 200;

/// The field at `path` in `state`, drawn as its value alone, in `color`
/// when one is given; the print kept under `key`, which every field drawn
/// from one character shares.
pub(crate) fn draw(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    path: &[String],
    key: Id,
    color: Option<egui::Color32>,
) {
    let value = match state {
        Some(state) => read(ui, state, path, key).unwrap_or_else(|| "not found".to_owned()),
        None => "—".to_owned(),
    };
    ui.horizontal(|ui| {
        let mut text = RichText::new(value.as_str());
        if let Some(color) = color {
            text = text.color(color);
        }
        ui.add(egui::Label::new(text).truncate())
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
    let found = hydra_ui::printed::found(lines, &needle, FOUND);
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
