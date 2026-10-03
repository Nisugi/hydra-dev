//! The theme Hydra wears, as its own settings choose it.
//!
//! Blueprint: Cena's `cena-gui/src/app/theme_window.rs`, its `wear_theme`;
//! the editor's draft comes with the editor (step 6d).

use super::App;

impl App {
    /// Wear the theme Hydra's own settings choose, once, and again after a
    /// change: the one chosen, or the light one while the computer is in
    /// light mode and the setting follows it. A theme that cannot be worn
    /// is said on the Window page, and Despana is worn.
    pub(super) fn wear_theme(&mut self, context: &egui::Context) {
        let light =
            self.own.follow_computer() && context.system_theme() == Some(egui::Theme::Light);
        let wanted = if light {
            self.own.light_theme()
        } else {
            self.own.theme()
        };
        if self.worn.as_deref() == Some(wanted) {
            return;
        }
        let outfit = match self.themes.outfit(wanted) {
            Ok(outfit) => {
                self.theme_problem = None;
                outfit
            }
            Err(why) => {
                self.theme_problem = Some(format!("{wanted} is not worn: {why}"));
                self.themes
                    .outfit(hydra_ui::theme::Theme::DEFAULT)
                    .unwrap_or_default()
            }
        };
        crate::theme::wear(context, &outfit);
        self.worn = Some(wanted.to_owned());
    }
}
