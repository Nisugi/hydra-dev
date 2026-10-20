//! The editor's *Frame*: which kit the theme draws round its windows, from
//! those installed in the frames folder, how thick, and what the kit
//! measures.

use hydra_ui::theme::Shape;

/// Draw the frame's controls into `ui`, changing `frame` as the player
/// does: `None` takes the base's, an empty name none at all. The thickness
/// is the shape's. A framed window wears the frame as its border, in place
/// of its own edge.
pub(super) fn show(ui: &mut egui::Ui, frame: &mut Option<String>, shape: &mut Shape) {
    let kits = crate::frames::listed(ui.ctx());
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
                for kit in &kits {
                    ui.selectable_value(frame, Some(kit.name.clone()), &kit.name);
                }
            });
    })
    .response
    .on_hover_text(
        "A frame kit from an installed pack, as pack/style, drawn round every window and card",
    );
    if kits.is_empty() {
        crate::form::hint(ui, "No frame kits installed: Settings, Packs, Frame kits.");
    }
    let chosen = frame.as_deref().filter(|name| !name.is_empty());
    let Some(name) = chosen else {
        return;
    };
    ui.add(
        egui::Slider::new(
            &mut shape.frame_thickness,
            hydra_ui::frame::LEAST_THICKNESS..=hydra_ui::frame::MOST_THICKNESS,
        )
        .text("Thickness"),
    )
    .on_hover_text("How far in from a window's edge its content keeps; the kit's decoration may reach further, over the content");
    match crate::frames::kit(ui.ctx(), name) {
        Some(kit) => {
            let measures = kit.measures;
            crate::form::hint(
                ui,
                format!(
                    "At {} pixels thick: corners {}, runs {} long, decoration {} further in",
                    measures.bar, measures.corner, measures.run, measures.overhang
                ),
            );
        }
        None => {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                format!("{name} does not read: is its pack installed?"),
            );
        }
    }
}
