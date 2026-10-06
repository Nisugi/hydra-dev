//! The legend: the binds the controller file lists, drawn over the play
//! window's right edge, a chord's strong while its modifiers are held.

use std::collections::BTreeSet;

use super::Binds;

/// The legend over `context`'s window, of `binds` with `held` held.
pub(crate) fn legend(context: &egui::Context, binds: &Binds, held: &BTreeSet<&str>) {
    let lines = binds.legend(held);
    if lines.is_empty() {
        return;
    }
    egui::Area::new(egui::Id::new("controller-legend"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::RIGHT_CENTER, egui::vec2(-12.0, 0.0))
        .interactable(false)
        .show(context, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.strong("Controller");
                for (line, strong) in lines {
                    if strong {
                        ui.label(egui::RichText::new(line).strong());
                    } else {
                        ui.weak(line);
                    }
                }
            });
        });
}
