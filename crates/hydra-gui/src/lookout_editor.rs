//! The Editors window's Lookout page: the lines the lookout leaves out, one
//! pattern a line, kept in `lookout.toml` (`hydra_lookout::settings`).
//!
//! The list as written is the whole list: the built-in one is there to
//! edit until a save, and *The built-in list* brings it back. Each pattern
//! that does not read is named under the list and left out when it is used.

use std::path::Path;

use hydra_lookout::Settings;

/// The page's state, which outlives a frame.
#[derive(Debug, Default)]
pub(crate) struct LookoutEditor {
    /// The list as typed, one pattern a line; read from the file the first
    /// time the page shows.
    text: Option<String>,
    /// What the last save said.
    said: Option<String>,
}

impl LookoutEditor {
    /// The page drawn in `ui`, the file kept in `data`.
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, data: &Path) {
        crate::form::hint(
            ui,
            "Lines the lookout leaves out, one pattern a line (Rust's regex: no look-around). \
             The commonest first: a line is left at the first pattern that takes it.",
        );
        let text = self.text.get_or_insert_with(|| {
            let settings = Settings::read(data).unwrap_or_default();
            settings.ignore_list().join("\n")
        });
        egui::ScrollArea::vertical()
            .id_salt("lookout-ignore")
            .max_height(ui.available_height() - 90.0)
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(text)
                        .code_editor()
                        .desired_rows(20)
                        .desired_width(f32::INFINITY),
                );
            });
        let unread: Vec<String> = patterns(text)
            .into_iter()
            .filter_map(|pattern| {
                regex::Regex::new(&hydra_model::pattern::ascii(&pattern))
                    .err()
                    .map(|why| format!("{pattern}: {why}"))
            })
            .collect();
        for why in &unread {
            ui.colored_label(ui.visuals().warn_fg_color, why);
        }
        let (mut saved, mut built_in) = (false, false);
        ui.horizontal(|ui| {
            saved = ui.button("Save").clicked();
            built_in = ui
                .button("The built-in list")
                .on_hover_text("The list Hydra comes with, saved in place of this one")
                .clicked();
        });
        if saved {
            self.said = Some(save(data, Some(patterns(text))));
        }
        if built_in {
            self.said = Some(save(data, None));
            self.text = None;
        }
        if let Some(said) = &self.said {
            ui.weak(said);
        }
    }
}

/// The patterns `text` holds, a line each, blank lines left out.
fn patterns(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `ignore` saved as the list, `None` the built-in one, and every lookout
/// told: what was done.
fn save(data: &Path, ignore: Option<Vec<String>>) -> String {
    let mut settings = match Settings::read(data) {
        Ok(settings) => settings,
        Err(why) => return format!("Not saved: {why}"),
    };
    let built_in: Vec<String> = hydra_lookout::settings::IGNORE
        .iter()
        .map(|pattern| (*pattern).to_owned())
        .collect();
    settings.ignore = ignore.filter(|ignore| *ignore != built_in);
    match settings.write(data) {
        Ok(()) => {
            hydra_lookout::reload(data);
            match &settings.ignore {
                Some(ignore) => format!("Saved: {} patterns.", ignore.len()),
                None => "Saved: the built-in list.".to_owned(),
            }
        }
        Err(why) => format!("Not saved: {why}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_is_saved_and_the_built_in_one_is_none() {
        let dir = std::env::temp_dir().join(format!("hydra-gui-lookout-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(
            save(&dir, Some(vec!["^Hello".to_owned()])),
            "Saved: 1 patterns."
        );
        assert_eq!(
            Settings::read(&dir).unwrap().ignore,
            Some(vec!["^Hello".to_owned()])
        );
        assert_eq!(save(&dir, None), "Saved: the built-in list.");
        assert_eq!(Settings::read(&dir).unwrap().ignore, None);
        assert_eq!(patterns("a\n\n  b  \n"), ["a", "b"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
