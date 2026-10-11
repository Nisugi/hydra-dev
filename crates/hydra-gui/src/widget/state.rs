//! The Game state widget: everything in `GameState`, live, for
//! troubleshooting.
//!
//! It shows everything the model holds for the character, as the model
//! prints itself (`GameState`'s `Debug`, read as a tree by
//! `hydra_ui::printed`). So no field is left off, and a field added to the
//! model shows here with no change to this file. It is a tree, closed below
//! its top; a filter finds any line and shows where it is; and *Copy* takes
//! the whole print for a report.
//!
//! The committed fixtures, folded together, print about 600 KB: 15,676
//! lines, formatted in 6 ms in a debug build. So the print is taken at most
//! twice a second, not every frame, and kept where whatever reads it finds
//! it by one key ([`printed`]): a hub card's fields share their character's
//! (`field.rs`).

use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{Id, RichText};
use hydra_model::GameState;
use hydra_ui::printed::{Line, top, tree};

/// How often the print is taken again: often enough to watch, rarely
/// enough to cost nothing.
pub(super) const EVERY: Duration = Duration::from_millis(500);

/// The most lines the filter lists.
const FOUND: usize = 500;

/// The print, as text and as a tree, and when it was taken.
pub(super) struct Printed {
    at: Instant,
    text: String,
    pub(super) tree: Vec<Line>,
}

/// `state`'s print, kept under `key` and taken again once it is [`EVERY`]
/// old.
pub(super) fn printed(ui: &egui::Ui, state: &GameState, key: Id) -> Arc<Printed> {
    let now = Instant::now();
    let kept = ui
        .data(|data| data.get_temp::<Arc<Printed>>(key))
        .filter(|printed| now.saturating_duration_since(printed.at) < EVERY);
    kept.unwrap_or_else(|| {
        let text = format!("{state:#?}");
        let printed = Arc::new(Printed {
            at: now,
            tree: tree(&text),
            text,
        });
        ui.data_mut(|data| data.insert_temp(key, Arc::clone(&printed)));
        printed
    })
}

/// Every line whose text holds `needle` (ignoring case), each with the
/// branches it is under, at most [`FOUND`].
pub(super) fn found(lines: &[Line], needle: &str) -> Vec<String> {
    fn walk<'a>(lines: &'a [Line], needle: &str, under: &mut Vec<&'a str>, out: &mut Vec<String>) {
        for line in lines {
            if out.len() >= FOUND {
                return;
            }
            let (text, inside) = match line {
                Line::Leaf(text) => (text.as_str(), None),
                Line::Branch(label, lines) => (label.as_str(), Some(lines)),
            };
            if text.to_lowercase().contains(needle) {
                let mut path = under.join(" › ");
                if !path.is_empty() {
                    path.push_str(" › ");
                }
                out.push(format!("{path}{text}"));
            }
            if let Some(inside) = inside {
                under.push(text);
                walk(inside, needle, under, out);
                under.pop();
            }
        }
    }
    let mut out = Vec::new();
    walk(lines, &needle.to_lowercase(), &mut Vec::new(), &mut out);
    out
}

/// The widget: the state's print, a filter, and Copy.
pub(super) fn game_state(ui: &mut egui::Ui, state: Option<&GameState>, who: Option<&str>, id: Id) {
    if let Some(who) = who {
        ui.weak(who);
    }
    let Some(state) = state else {
        ui.weak("Nothing seen yet.");
        return;
    };
    let printed = printed(ui, state, id);
    // Drawn again while open, so what it shows is never older than EVERY.
    ui.ctx().request_repaint_after(EVERY);
    let filter_id = id.with("filter");
    let mut filter = ui.data(|data| data.get_temp::<String>(filter_id).unwrap_or_default());
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut filter)
                .hint_text("Find in the game state...")
                .desired_width((ui.available_width() - 60.0).max(80.0)),
        );
        if ui
            .button("Copy")
            .on_hover_text("The whole game state, as text, for a report")
            .clicked()
        {
            ui.ctx().copy_text(printed.text.clone());
        }
    });
    ui.data_mut(|data| data.insert_temp(filter_id, filter.clone()));
    egui::ScrollArea::both()
        .id_salt(id.with("scroll"))
        .auto_shrink(false)
        .show(ui, |ui| {
            let needle = filter.trim();
            if needle.is_empty() {
                draw(ui, top(&printed.tree), id.with("tree"));
                return;
            }
            let found = found(&printed.tree, needle);
            if found.is_empty() {
                ui.weak("Nothing matches.");
            }
            for line in found {
                ui.label(RichText::new(line).monospace());
            }
        });
}

/// `lines`, each branch closed until opened.
fn draw(ui: &mut egui::Ui, lines: &[Line], id: Id) {
    for (at, line) in lines.iter().enumerate() {
        match line {
            Line::Leaf(text) => {
                ui.label(RichText::new(text).monospace());
            }
            Line::Branch(label, inside) => {
                let id = id.with(at);
                egui::CollapsingHeader::new(RichText::new(label).monospace())
                    .id_salt(id)
                    .show(ui, |ui| draw(ui, inside, id));
            }
        }
    }
}

#[cfg(test)]
mod tests;
