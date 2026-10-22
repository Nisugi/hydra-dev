//! The theme Hydra wears, as its own settings choose it, and what the theme
//! editor asks done, drawn on its page in Settings.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use hydra_ui::theme::{Theme, Themes};

use super::App;
use crate::theme_editor::Asked;

/// What `worn` holds while the editor's draft is worn: no theme's name.
const PREVIEW: &str = "\u{1}preview";

impl App {
    /// Wear the theme Hydra's own settings choose, once, and again after a
    /// change: the one chosen, or the light one while the computer is in
    /// light mode and the setting follows it; the editor's draft over
    /// either while it is worn. A theme that cannot be worn is said on
    /// Hydra's Hub page, and Despana is worn.
    pub(super) fn wear_theme(&mut self, context: &egui::Context) {
        self.read_themes_again();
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
    /// drawn from the next frame, when it is worn again. Each character's
    /// own look is worked out again over it.
    fn put_on(&mut self, context: &egui::Context, outfit: &hydra_ui::theme::Outfit) {
        self.hub_kind = outfit.kind.clone();
        self.looks.wear_again();
        self.give_fonts(context);
        crate::theme::wear(context, outfit);
        self.sessions.wore(outfit.palette.clone());
    }

    /// Give egui the fonts Hydra's theme and each character's own name.
    pub(super) fn give_fonts(&mut self, context: &egui::Context) {
        let kinds: Vec<&hydra_ui::theme::Type> = std::iter::once(&self.hub_kind)
            .chain(self.looks.outfits().map(|outfit| &outfit.kind))
            .collect();
        if self.fonts.give(context, &kinds) {
            context.request_repaint();
            if !self.fonts.missing.is_empty() && self.preview.is_none() {
                self.theme_problem = Some(format!(
                    "Not found, drawn in egui's own: {}",
                    self.fonts.missing.join(", ")
                ));
            }
        }
    }

    /// The theme Hydra wears, by name, for a character's own accent to go
    /// over: the one chosen while the editor's draft is worn.
    pub(super) fn hydras_theme(&self) -> String {
        self.worn
            .clone()
            .filter(|worn| worn != PREVIEW)
            .unwrap_or_else(|| self.own.theme().to_owned())
    }

    /// Read the themes folder again when a file in it has come, gone or
    /// changed, once a second at most, off the window's thread
    /// (`crate::disk`): a theme `.theme import` wrote, or one edited by
    /// hand, can be worn at once.
    fn read_themes_again(&mut self) {
        let folder = self.data.join("themes");
        let key = format!("themes:{}", folder.display());
        let disk = crate::disk::Disk::hydras();
        let had = self.theme_files.clone();
        // Shared, not copied: every theme would otherwise be copied out
        // every frame.
        let read = disk.kept(&key, &folder, None, move |folder| {
            let files = theme_files(folder);
            // Read whole only when what is there has changed.
            let themes = (files != had).then(|| Themes::load(folder));
            Some(std::sync::Arc::new((files, themes)))
        });
        // Listed again at each look, once a second: a file edited in place
        // does not change the folder's own time.
        disk.remake(&key);
        let Some((_, read)) = read else {
            return;
        };
        let (files, themes) = &*read;
        if *files == self.theme_files || crate::store::pending(&folder) {
            return;
        }
        let first = self.theme_files.is_empty() && self.worn.is_none();
        self.theme_files.clone_from(files);
        if !first && let Some(themes) = themes {
            self.themes = themes.clone();
            self.worn = None;
        }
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

    /// The Editors window opened at the theme editor, its draft starting
    /// from the theme named `name`, open as it was or not.
    pub(super) fn edit_theme(&mut self, name: &str) {
        self.editors.open(crate::editors_menu::Editor::Themes);
        if self.font_names.is_none() {
            self.font_names = Some(self.fonts.names());
        }
        self.themer.open();
        self.themer.start_from(&self.themes, name);
    }

    /// Do what the theme editor asked: a theme saved, its draft worn or
    /// put off, a Wrayth theme imported and opened in it.
    pub(super) fn theme_asked(&mut self, ask: Asked) {
        {
            match ask {
                Asked::Save(theme) => {
                    let said = self.save_theme(&theme);
                    self.themer.said(said);
                }
                Asked::Preview(outfit) => {
                    self.preview = outfit;
                    self.worn = None;
                }
                Asked::Import { file, name } => {
                    let folder = self.data.join("themes");
                    let name = (!name.is_empty()).then_some(name);
                    let said = hydra_ui::theme::import_wrayth(&folder, &file, name.as_deref());
                    let said = match said {
                        Ok((made, said)) => {
                            self.themes = Themes::load(&folder);
                            // Opened in the editor, to see and change.
                            self.themer.start_from(&self.themes, &made);
                            said
                        }
                        Err(why) => why,
                    };
                    self.themer.said(said);
                }
            }
        }
    }

    /// Write `theme` to the themes folder with the next batch of saves,
    /// and in use at once; what was done, for the editor.
    pub(super) fn save_theme(&mut self, theme: &Theme) -> String {
        let folder = self.data.join("themes");
        let stem = hydra_ui::theme::file_stem(&theme.name);
        let path = folder.join(format!("{stem}.toml"));
        // Two names may make one file name ("Storm 2.0", "Storm 2-0"): the
        // other theme is not written over.
        if let Some(there) = self
            .themes
            .names()
            .into_iter()
            .find(|name| hydra_ui::theme::file_stem(name) == stem && *name != theme.name)
        {
            return format!(
                "{} already holds the theme {there}: give this one another name.",
                path.display()
            );
        }
        crate::store::whole(&folder, &path, theme.to_toml().into_bytes());
        self.themes.add(theme.clone());
        self.worn = None;
        format!(
            "{} written. Choose it on Settings, Hydra's Hub page.",
            path.display()
        )
    }
}

/// The `.toml` files in the themes folder `folder`, each with when it was
/// last changed, in order.
fn theme_files(folder: &Path) -> Vec<(PathBuf, Option<SystemTime>)> {
    let mut files: Vec<(PathBuf, Option<SystemTime>)> = std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| {
                    let modified = entry.metadata().and_then(|m| m.modified()).ok();
                    (entry.path(), modified)
                })
                .filter(|(path, _)| path.extension().is_some_and(|ext| ext == "toml"))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    files
}
