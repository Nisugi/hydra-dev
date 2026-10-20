//! One look for every form in Settings, so a page reads at a glance: a
//! page's head, a section's heading with a rule above it, and the small
//! print under a field, faint and smaller than what is typed.

use egui::{Response, RichText};

/// A page's head: its title, and a note under it in the small print, where
/// it is kept and when a change takes.
pub(crate) fn head(ui: &mut egui::Ui, title: &str, note: Option<&str>) {
    ui.heading(title);
    if let Some(note) = note {
        hint(ui, note);
    }
    ui.add_space(4.0);
}

/// A section's heading: a rule above it, then its title in bold.
pub(crate) fn section(ui: &mut egui::Ui, title: &str) -> Response {
    ui.add_space(8.0);
    ui.separator();
    ui.label(RichText::new(title).strong())
}

/// A section's heading with a word about it beside, in the small print.
pub(crate) fn section_with(ui: &mut egui::Ui, title: &str, about: &str) -> Response {
    ui.add_space(8.0);
    ui.separator();
    ui.horizontal(|ui| {
        let heading = ui.label(RichText::new(title).strong());
        hint(ui, about);
        heading
    })
    .inner
}

/// The small print: a note under or beside a field, faint and smaller
/// than what is typed, so it is read as a note and not as the thing.
pub(crate) fn hint(ui: &mut egui::Ui, text: impl Into<String>) -> Response {
    ui.label(RichText::new(text.into()).small().weak())
}

/// A table's column headings, in the small print.
pub(crate) fn column(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).small().weak());
}
