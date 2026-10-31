//! The highlights editor, Settings' *Triggers* page: every highlight, by
//! category, on the left, each switched on or off where it is listed; the
//! one chosen, or a new one *New* made ready for its kind, in a form on the
//! right (`form.rs`), with a line to try it on.
//!
//! Nothing is written here: the editor asks the app ([`Asked`]), which
//! makes it to the highlights at once and to the file with the next batch
//! of saves.

mod form;
pub(crate) mod when;

use hydra_ui::highlight::{HighlightFile, Rule};

pub(crate) use form::Draft;
use form::Kind;

/// What the editor asks of the app.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Asked {
    /// Keep `rule` as `name`, in place of `was` when it was one.
    Save {
        /// The name it had; `None`, a new one.
        was: Option<String>,
        /// Its name.
        name: String,
        /// The highlight.
        rule: Box<Rule>,
    },
    /// Take the highlight called this away.
    Remove(String),
    /// Switch the highlight or category called this on or off.
    Switch(String, bool),
}

impl Asked {
    /// What it asks made to `file`: what to say of it.
    ///
    /// # Errors
    ///
    /// Why it cannot be made.
    pub(crate) fn made(&self, file: &mut HighlightFile) -> Result<String, String> {
        match self {
            Self::Save { was, name, rule } => file
                .put(was.as_deref(), name, (**rule).clone())
                .map(|()| format!("{name} saved.")),
            Self::Remove(name) => file.remove(name).map(|name| format!("{name} taken away.")),
            Self::Switch(name, on) => file.switch(name, *on),
        }
    }
}

/// The highlights editor.
#[derive(Debug, Default)]
pub(crate) struct Editor {
    /// Whether it is showing.
    pub(crate) open: bool,
    /// What the list is narrowed to.
    filter: String,
    /// The highlight in the form: its name as kept, or `None` for a new one.
    chosen: Option<String>,
    /// The form.
    draft: Draft,
    /// What the editor has to say: why a save did nothing, or that it did.
    notice: Option<String>,
    /// The highlights picked in the list, by name, to take away.
    picks: crate::picks::Picks<String>,
}

impl Editor {
    /// What is said under the form.
    pub(crate) fn said(&mut self, notice: String) {
        self.notice = Some(notice);
    }

    /// The form's highlight was kept as `name`: it is the one chosen now.
    pub(crate) fn kept(&mut self, name: &str) {
        self.chosen = Some(name.to_owned());
        name.clone_into(&mut self.draft.name);
    }

    /// The highlight called `name` was taken away: the form starts a new one.
    pub(crate) fn removed(&mut self, name: &str) {
        if self.chosen.as_deref() == Some(name) {
            self.chosen = None;
            self.draft = Draft::default();
        }
    }

    /// Draw the editor into `ui` over `file`. What it asks of the app.
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, file: &HighlightFile) -> Vec<Asked> {
        let mut asked = Vec::new();
        egui::Panel::left(egui::Id::new("highlights-list"))
            .resizable(true)
            .default_size(300.0)
            .show(ui, |ui| asked.extend(self.list(ui, file)));
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("highlight-form")
                .show(ui, |ui| {
                    let categories = file.category_names();
                    asked.extend(self.draft.show(ui, self.chosen.as_deref(), &categories));
                    if let Some(notice) = &self.notice {
                        ui.separator();
                        ui.label(notice.as_str());
                    }
                });
        });
        if asked
            .iter()
            .any(|ask| matches!(ask, Asked::Save { .. } | Asked::Remove(_)))
        {
            self.notice = None;
        }
        asked
    }

    /// The list: a filter, *New*, and each category with its highlights.
    fn list(&mut self, ui: &mut egui::Ui, file: &HighlightFile) -> Vec<Asked> {
        let mut asked = Vec::new();
        ui.horizontal(|ui| {
            ui.menu_button("New", |ui| {
                crate::form::hint(ui, "What should it do?");
                for kind in Kind::ALL {
                    let chose = ui
                        .horizontal(|ui| {
                            let chose = ui.button(kind.name()).clicked();
                            crate::form::hint(ui, kind.about());
                            chose
                        })
                        .inner;
                    if chose {
                        self.chosen = None;
                        self.picks.clear();
                        self.draft = Draft::new(kind);
                        self.notice = None;
                        ui.close();
                    }
                }
            });
            ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text("Find")
                    .desired_width(f32::INFINITY),
            );
        });
        ui.label(format!("{} trigger(s)", file.rules.len()));
        let filter = self.filter.trim().to_lowercase();
        // Every row the filter shows, category by category, as listed.
        let order: Vec<String> = file
            .category_names()
            .iter()
            .flat_map(|category| {
                file.rules
                    .iter()
                    .filter(|(name, rule)| rule.category == *category && shows(name, rule, &filter))
                    .map(|(name, _)| name.clone())
            })
            .collect();
        self.picks.keep(&order);
        asked.extend(
            self.picks
                .remove_bar(ui, "triggers")
                .into_iter()
                .map(Asked::Remove),
        );
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("highlights-scroll")
            .auto_shrink(false)
            .show(ui, |ui| {
                for category in file.category_names() {
                    let rules: Vec<(&String, &Rule)> = file
                        .rules
                        .iter()
                        .filter(|(_, rule)| rule.category == category)
                        .filter(|(name, rule)| shows(name, rule, &filter))
                        .collect();
                    if rules.is_empty() && !filter.is_empty() {
                        continue;
                    }
                    let mut on = file.category_on(&category);
                    let header =
                        egui::CollapsingHeader::new(format!("{category} ({})", rules.len()))
                            .id_salt(("highlight-category", &category))
                            .default_open(!filter.is_empty());
                    ui.horizontal(|ui| {
                        if ui
                            .checkbox(&mut on, "")
                            .on_hover_text("The whole category on or off")
                            .changed()
                        {
                            asked.push(Asked::Switch(category.clone(), on));
                        }
                        ui.vertical(|ui| {
                            header.show(ui, |ui| {
                                for (name, rule) in rules {
                                    asked.extend(self.row(ui, name, rule, &order));
                                }
                            });
                        });
                    });
                }
            });
        asked
    }

    /// The highlight `name` switched `on` or off in the list: asked of the
    /// app, and in the form too when it is the one there, so saving the form
    /// does not switch it back.
    fn switched(&mut self, name: &str, on: bool) -> Asked {
        if self.chosen.as_deref() == Some(name) {
            self.draft.set_off(!on);
        }
        Asked::Switch(name.to_owned(), on)
    }

    /// One highlight in the list: its switch, a swatch of its colours, and
    /// its name, which a click puts in the form.
    fn row(
        &mut self,
        ui: &mut egui::Ui,
        name: &str,
        rule: &Rule,
        order: &[String],
    ) -> Option<Asked> {
        let mut asked = None;
        ui.horizontal(|ui| {
            let mut on = !rule.off;
            if ui.checkbox(&mut on, "").changed() {
                asked = Some(self.switched(name, on));
            }
            let mut sample = egui::RichText::new(" Aa ");
            if let Some(color) = rule
                .color
                .as_deref()
                .and_then(|hex| egui::Color32::from_hex(hex).ok())
            {
                sample = sample.color(color);
            }
            if let Some(ground) = rule
                .background
                .as_deref()
                .and_then(|hex| egui::Color32::from_hex(hex).ok())
            {
                sample = sample.background_color(ground);
            }
            ui.label(sample);
            let chosen = self.chosen.as_deref() == Some(name);
            let key = name.to_owned();
            if ui
                .selectable_label(chosen || self.picks.has(&key), name)
                .clicked()
                && self.picks.click(ui, &key, order)
                && !chosen
            {
                self.chosen = Some(key);
                self.draft = Draft::of(name, rule);
                self.notice = None;
            }
        });
        asked
    }
}

/// Whether the highlight `name` shows under `filter` (lower case): its
/// name, category or words hold it.
fn shows(name: &str, rule: &Rule, filter: &str) -> bool {
    filter.is_empty()
        || [
            Some(name),
            Some(rule.category.as_str()),
            rule.text.as_deref(),
            rule.regex.as_deref(),
        ]
        .into_iter()
        .flatten()
        .any(|said| said.to_lowercase().contains(filter))
}

#[cfg(test)]
mod tests;
