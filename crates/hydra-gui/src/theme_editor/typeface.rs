//! The editor's *Type*: the UI's, the story's and the fixed-width fonts
//! and their sizes, the story's line spacing, the fallbacks, and a face of
//! its own for a kind of widget.
//!
//! Blueprint: Cena's `cena-gui/src/theme_editor/look.rs`, its `kind`, with
//! the author's additions (2026-10-02): a font is picked from the data
//! folder's `fonts` or the computer's, found by typing part of its name.

use hydra_ui::theme::{Face, Type};

use crate::widget::Widget;

pub(crate) use crate::fonts::Names;

/// Draw the type's controls into `ui`, changing `kind` as the player does.
pub(super) fn show(ui: &mut egui::Ui, kind: &mut Type, names: &Names) {
    font(ui, "UI font", &mut kind.ui_font, names, "egui's own");
    ui.add(egui::Slider::new(&mut kind.ui_size, 6.0..=48.0).text("UI size"));
    font(ui, "Story font", &mut kind.story_font, names, "the UI's");
    ui.add(egui::Slider::new(&mut kind.story_size, 6.0..=48.0).text("Story size"));
    ui.add(egui::Slider::new(&mut kind.line_spacing, 0.0..=24.0).text("Story line spacing"))
        .on_hover_text("Points added between two lines of the story and its streams");
    font(
        ui,
        "Fixed-width font",
        &mut kind.mono_font,
        names,
        "egui's own",
    );
    ui.add(egui::Slider::new(&mut kind.mono_size, 6.0..=48.0).text("Fixed-width size"))
        .on_hover_text("Tables the game lines up, Hydra's tables, the log window");
    ui.separator();
    fallbacks(ui, &mut kind.fallbacks, names);
    ui.separator();
    widgets(ui, kind, names);
    if names.folder.is_empty() {
        ui.weak("A .ttf or .otf in the data folder's fonts folder is offered too.");
    }
}

/// The fallbacks: each in turn, taken out with a click, and one added.
fn fallbacks(ui: &mut egui::Ui, fallbacks: &mut Vec<String>, names: &Names) {
    ui.label("Fallbacks: tried in turn for a character a font lacks");
    let mut gone = None;
    for (at, name) in fallbacks.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(name);
            if ui.small_button("Take out").clicked() {
                gone = Some(at);
            }
        });
    }
    if let Some(at) = gone {
        fallbacks.remove(at);
    }
    let mut added = None;
    font(ui, "Add a fallback", &mut added, names, "choose...");
    if let Some(name) = added
        && !fallbacks.contains(&name)
    {
        fallbacks.push(name);
    }
}

/// A face for a kind of widget: each kind given one, its font and size,
/// taken out with a click; and a kind added.
fn widgets(ui: &mut egui::Ui, kind: &mut Type, names: &Names) {
    ui.label("A kind of widget's own font or size: Thoughts smaller, the Room in another font");
    let mut seen = std::collections::BTreeSet::new();
    let kinds: Vec<(String, String)> = Widget::all()
        .iter()
        .map(|widget| (widget.type_key(), widget.name().into_owned()))
        .filter(|(key, _)| seen.insert(key.clone()))
        .collect();
    let called = |key: &str| {
        kinds
            .iter()
            .find(|(known, _)| known == key)
            .map_or_else(|| key.to_owned(), |(_, name)| name.clone())
    };
    let mut gone = None;
    for (key, face) in &mut kind.widgets {
        ui.horizontal(|ui| {
            ui.strong(called(key));
            if ui.small_button("Take out").clicked() {
                gone = Some(key.clone());
            }
        });
        font(
            ui,
            &format!("{key} font"),
            &mut face.font,
            names,
            "the theme's",
        );
        let mut size = face.size.unwrap_or(0.0);
        if ui
            .add(egui::Slider::new(&mut size, 0.0..=48.0).text("size; 0 is the theme's"))
            .changed()
        {
            face.size = (size >= 6.0).then_some(size);
        }
    }
    if let Some(key) = gone {
        kind.widgets.remove(&key);
    }
    let mut chosen: Option<String> = None;
    egui::ComboBox::from_id_salt("theme-face-kind")
        .selected_text("Give a kind its own...")
        .height(300.0)
        .show_ui(ui, |ui| {
            for (key, name) in &kinds {
                if !kind.widgets.contains_key(key) && ui.selectable_label(false, name).clicked() {
                    chosen = Some(key.clone());
                }
            }
        });
    if let Some(key) = chosen {
        kind.widgets.insert(key, Face::default());
    }
}

/// One font's choice, labelled: [`crate::fonts::picker`], and a word when
/// the font named is not found.
fn font(ui: &mut egui::Ui, label: &str, chosen: &mut Option<String>, names: &Names, none: &str) {
    ui.horizontal(|ui| {
        ui.label(label);
        let id = ui.make_persistent_id(("theme-font", label));
        crate::fonts::picker(ui, id, chosen, names, none);
        if let Some(name) = chosen
            && !names.knows(name)
        {
            ui.weak(format!("{name} is not found; egui's own is drawn"));
        }
    });
}
