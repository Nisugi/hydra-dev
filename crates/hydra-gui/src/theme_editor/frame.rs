//! The editor's *Frame*: which recipe the theme draws round its windows,
//! from those in the frames folder and its packs, what that recipe holds,
//! and the packs offered, fetched on a click.

use hydra_ui::theme::Shape;

use crate::frames::packs::{self, Fetch, Listing};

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
    ui.separator();
    packs_section(ui);
}

/// The frame packs the studio's catalogue offers: each with its version
/// and size, installed or not, and a button to get, update or remove it.
fn packs_section(ui: &mut egui::Ui) {
    let Some(pool) = crate::frames::pool(ui.ctx()) else {
        return;
    };
    let repaint = {
        let ctx = ui.ctx().clone();
        move || ctx.request_repaint()
    };
    let (listing, fetches) = packs::snapshot();
    ui.horizontal(|ui| {
        ui.strong("Packs");
        let label = match listing {
            Listing::Idle => "Look for packs",
            Listing::Fetching => "Looking…",
            Listing::Ready(_) | Listing::Failed(_) => "Look again",
        };
        if ui
            .add_enabled(listing != Listing::Fetching, egui::Button::new(label))
            .on_hover_text(packs::catalogue_url())
            .clicked()
        {
            packs::list(repaint.clone());
        }
    });
    let have = packs::installed(&pool);
    let mut offered: Vec<&str> = Vec::new();
    match &listing {
        Listing::Idle => {
            if have.is_empty() {
                ui.weak(
                    "Packs of parts and recipes, fetched from the studio's catalogue on a click.",
                );
            }
        }
        Listing::Fetching => {}
        Listing::Failed(why) => {
            ui.colored_label(ui.visuals().warn_fg_color, why);
        }
        Listing::Ready(catalogue) => {
            if catalogue.frames().next().is_none() {
                ui.weak("No frame packs offered yet.");
            }
            for pack in catalogue.frames() {
                offered.push(&pack.id);
                ui.horizontal(|ui| {
                    ui.label(pack.shown()).on_hover_text(&pack.id);
                    ui.weak(format!("{} · {}", pack.version, packs::sized(pack.size)));
                    match (fetches.get(&pack.id), have.get(&pack.id)) {
                        (Some(Fetch::Fetching), _) => {
                            ui.weak("fetching…");
                        }
                        (Some(Fetch::Failed(why)), _) => {
                            if ui.small_button("Try again").clicked() {
                                packs::get(pack, &pool, repaint.clone());
                            }
                            ui.colored_label(ui.visuals().warn_fg_color, why);
                        }
                        (Some(Fetch::Landed(summary)), _) => {
                            ui.weak("installed").on_hover_text(summary);
                        }
                        (None, Some(version)) if *version == pack.version => {
                            ui.weak("installed");
                        }
                        (None, Some(version)) => {
                            if ui
                                .small_button("Update")
                                .on_hover_text(format!("{version} installed"))
                                .clicked()
                            {
                                packs::get(pack, &pool, repaint.clone());
                            }
                        }
                        (None, None) => {
                            if ui.small_button("Get").clicked() {
                                packs::get(pack, &pool, repaint.clone());
                            }
                        }
                    }
                    if have.contains_key(&pack.id) && ui.small_button("Remove").clicked() {
                        let said = packs::remove(&pool, &pack.id).unwrap_or_else(|why| why);
                        ui.weak(said);
                    }
                });
            }
        }
    }
    // What is installed and not offered any more.
    for (id, version) in &have {
        if offered.contains(&id.as_str()) {
            continue;
        }
        ui.horizontal(|ui| {
            ui.label(id);
            ui.weak(format!("{version} · installed"));
            if ui.small_button("Remove").clicked() {
                let said = packs::remove(&pool, id).unwrap_or_else(|why| why);
                ui.weak(said);
            }
        });
    }
}
