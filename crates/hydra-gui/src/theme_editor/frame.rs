//! The editor's *Frame*: which recipe the theme draws round its windows,
//! from those in the frames folder and its packs, and what that recipe
//! holds.

use hydra_ui::theme::Shape;

/// Draw the frame's controls into `ui`, changing `frame` as the player
/// does: `None` takes the base's, an empty name none at all. The window's
/// own edge can be hidden through `shape`, since a frame replaces it.
pub(super) fn show(ui: &mut egui::Ui, frame: &mut Option<String>, shape: &mut Shape) {
    let recipes = crate::frames::listed(ui.ctx());
    let shown = match frame.as_deref() {
        None => "the base's".to_owned(),
        Some("") => "none".to_owned(),
        Some(name) => name.to_owned(),
    };
    ui.horizontal(|ui| {
        ui.label("Frame");
        egui::ComboBox::from_id_salt("theme-frame")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                ui.selectable_value(frame, None, "the base's");
                ui.selectable_value(frame, Some(String::new()), "none");
                for recipe in &recipes {
                    let twice = recipes.iter().filter(|r| r.name == recipe.name).count() > 1;
                    let label = match (&recipe.pack, twice) {
                        (Some(pack), true) => format!("{} ({pack})", recipe.name),
                        _ => recipe.name.clone(),
                    };
                    ui.selectable_value(frame, Some(recipe.name.clone()), label);
                }
            });
    })
    .response
    .on_hover_text(
        "A recipe in the data folder's frames, or a pack's, drawn round every window and card",
    );
    let chosen = frame.as_deref().filter(|name| !name.is_empty());
    if let Some(name) = chosen {
        match crate::frames::recipe(ui.ctx(), name) {
            Some(recipe) => {
                let parts: Vec<&str> = recipe
                    .images
                    .iter()
                    .map(|image| image.name.as_str())
                    .collect();
                let from = recipe
                    .pack
                    .as_deref()
                    .map_or(String::new(), |pack| format!(" from {pack}"));
                ui.weak(format!(
                    "{} points thick, stickers {} points{from}; {} part{}: {}",
                    recipe.thickness,
                    recipe.sticker_size,
                    parts.len(),
                    if parts.len() == 1 { "" } else { "s" },
                    parts.join(", ")
                ));
            }
            None => {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    format!("{name} does not read; see the frames folder."),
                );
            }
        }
        if shape.stroke > 0.0 {
            ui.horizontal(|ui| {
                ui.weak("The window's own edge is drawn outside the frame.");
                if ui.small_button("Hide it").clicked() {
                    shape.stroke = 0.0;
                }
            });
        }
    }
}
