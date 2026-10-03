//! The theme Hydra wears, as its own settings choose it, and the theme
//! editor's window.
//!
//! Blueprint: Cena's `cena-gui/src/app/theme_window.rs`.

use hydra_ui::theme::{Theme, Themes};

use super::{App, TITLE};
use crate::theme_editor::Asked;

/// The editor's key among the windows' places.
const THEME: &str = "theme";

/// What `worn` holds while the editor's draft is worn: no theme's name.
const PREVIEW: &str = "\u{1}preview";

impl App {
    /// Wear the theme Hydra's own settings choose, once, and again after a
    /// change: the one chosen, or the light one while the computer is in
    /// light mode and the setting follows it; the editor's draft over
    /// either while it is worn. A theme that cannot be worn is said on the
    /// Window page, and Despana is worn.
    pub(super) fn wear_theme(&mut self, context: &egui::Context) {
        // Fonts given last frame are egui's now: worn again, in them.
        let fonts = crate::fonts::loaded(context);
        if fonts != self.worn_fonts {
            self.worn_fonts = fonts;
            self.worn = None;
        }
        if let Some(outfit) = self.preview.clone() {
            if self.worn.as_deref() != Some(PREVIEW) {
                self.put_on(context, &outfit);
                self.worn = Some(PREVIEW.to_owned());
            }
            return;
        }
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
                self.themes.outfit(Theme::DEFAULT).unwrap_or_default()
            }
        };
        self.worn = Some(wanted.to_owned());
        self.put_on(context, &outfit);
    }

    /// Wear `outfit`, its fonts given to egui first: those new to it are
    /// drawn from the next frame, when it is worn again.
    fn put_on(&mut self, context: &egui::Context, outfit: &hydra_ui::theme::Outfit) {
        if self.fonts.give(context, &outfit.kind) {
            context.request_repaint();
        }
        if !self.fonts.missing.is_empty() && self.preview.is_none() {
            self.theme_problem = Some(format!(
                "Not found, drawn in egui's own: {}",
                self.fonts.missing.join(", ")
            ));
        }
        crate::theme::wear(context, outfit);
    }

    /// Open the theme editor, its draft starting from the theme worn.
    pub(super) fn open_theme_editor(&mut self) {
        if self.font_names.is_none() {
            self.font_names = Some(self.fonts.names());
        }
        if self.themer.open() {
            let worn = self
                .worn
                .clone()
                .filter(|worn| worn != PREVIEW)
                .unwrap_or_else(|| self.own.theme().to_owned());
            self.themer.start_from(&self.themes, &worn);
        }
    }

    /// The theme editor, in a window of its own, while it is open.
    pub(super) fn theme_window(&mut self, context: &egui::Context) {
        if !self.themer.open {
            if self.preview.take().is_some() {
                self.worn = None;
            }
            return;
        }
        let editor = &mut self.themer;
        let themes = &self.themes;
        let none = crate::theme_editor::Names::default();
        let names = self.font_names.as_ref().unwrap_or(&none);
        let mut asked = Vec::new();
        let closed = self.placements.show(
            context,
            THEME,
            egui::ViewportId::from_hash_of(THEME),
            ([1000.0, 700.0], format!("Theme — {TITLE}")),
            |ui| {
                egui::CentralPanel::default()
                    .show(ui, |ui| asked.extend(editor.show(ui, themes, names)));
            },
        );
        if closed {
            self.themer.open = false;
            asked.push(Asked::Preview(None));
        }
        for ask in asked {
            match ask {
                Asked::Save(theme) => {
                    let said = self.save_theme(&theme);
                    self.themer.said(said);
                }
                Asked::Preview(outfit) => {
                    self.preview = outfit;
                    self.worn = None;
                }
            }
        }
    }

    /// Write `theme` to the themes folder and read the themes again; what
    /// was done, for the editor.
    fn save_theme(&mut self, theme: &Theme) -> String {
        let folder = self.data.join("themes");
        let stem: String = theme
            .name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect();
        let path = folder.join(format!("{stem}.toml"));
        match crate::store::save_bytes(&folder, &path, theme.to_toml().as_bytes()) {
            Ok(()) => {
                self.themes = Themes::load(&folder);
                self.worn = None;
                format!(
                    "{} written. Choose it on Settings' Window page.",
                    path.display()
                )
            }
            Err(why) => format!("{} was not written: {why}.", path.display()),
        }
    }
}
