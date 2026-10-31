//! The hotbar editor (`.hotbars`): every bar on the left, marked as every
//! character's or this character's own; the bar chosen on the right -- its
//! name, where it is kept, its grid and its buttons' size, drawn as its
//! widget draws it against the character now -- and its buttons, one at a
//! time in a form below (`button.rs`).
//!
//! Nothing is written here: the editor asks the app ([`Asked`]), which
//! writes through the character's hotbars (`crate::hotbars`), the rest of
//! each file kept.

mod button;
pub(crate) mod icon;
mod said;

pub(crate) use button::{Caught, caught, countdown_ui, optional};
pub(crate) use icon::{Adding, Folder};

use std::collections::BTreeSet;

use hydra_ui::condition::World;
use hydra_ui::hotbar::Bar;

/// What the editor asks of the app.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Asked {
    /// Keep `bar` in the character's own file (`own`) or every
    /// character's, in place of the bar `was`: its name, and whether it was
    /// the character's own.
    Save {
        bar: Box<Bar>,
        own: bool,
        was: Option<(String, bool)>,
    },
    /// Take the bar called this out of the character's own file or every
    /// character's.
    Remove { name: String, own: bool },
    /// Copy a file into the icons folder: a sheet, named so, or an image.
    CopyIn(Adding),
    /// Lift a button's command into a macro of this name, in the
    /// character's own macros file, which the button then names.
    Lift {
        /// The macro's name: the button's id.
        name: String,
        /// Its chain: the button's command.
        chain: String,
    },
}

/// What the editor is drawn over: the character's bars, each with whether
/// it is the character's own; the character, and its state now.
pub(crate) struct View<'a, 'w> {
    pub(crate) bars: Vec<(Bar, bool)>,
    /// The macros a button may name, by name.
    pub(crate) macros: Vec<String>,
    /// The character, by name; none while no character is in Hydra.
    pub(crate) character: Option<&'a str>,
    pub(crate) world: Option<&'a World<'w>>,
    /// The icons folder: its sheets and images.
    pub(crate) folder: Folder,
}

/// The hotbar editor.
#[derive(Debug, Default)]
pub(crate) struct Editor {
    /// Whether it is showing.
    pub(crate) open: bool,
    /// The bar in the form as it is kept: its name, and whether it is the
    /// character's own; none for a new one.
    chosen: Option<(String, bool)>,
    /// The bar as the form has it.
    draft: Bar,
    /// The bar as it was when chosen or last kept: the form's changes are
    /// what differs.
    kept: Bar,
    /// Where the form's bar is kept: the character's own file.
    own: bool,
    /// A new bar is in the form: it stays there with its name cleared,
    /// until it is saved or another is chosen.
    begun: bool,
    /// The button chosen, and the state open, in the form.
    button: button::Form,
    /// The effects' names the character has had while the editor was open.
    names: BTreeSet<String>,
    /// What the editor has to say: why a save did nothing, or that it did.
    notice: Option<String>,
    /// A sheet or an image to copy into the icons folder.
    adding: Adding,
    /// The bars picked in the list, as name and whether own, to take away.
    picks: crate::picks::Picks<(String, bool)>,
}

impl Editor {
    /// What is said under the form.
    pub(crate) fn said(&mut self, notice: String) {
        self.notice = Some(notice);
    }

    /// The form's bar was kept, where the form said.
    pub(crate) fn kept(&mut self) {
        self.chosen = Some((self.draft.name.clone(), self.own));
        self.kept = self.draft.clone();
    }

    /// The bar in the form was taken away: the form starts a new one.
    pub(crate) fn removed(&mut self) {
        *self = Self {
            open: self.open,
            names: std::mem::take(&mut self.names),
            notice: self.notice.take(),
            ..Self::default()
        };
    }

    /// The bar `bar` in the form, kept in the character's own file when
    /// `own`.
    fn choose(&mut self, bar: &Bar, own: bool) {
        self.chosen = Some((bar.name.clone(), own));
        self.picks.only(&(bar.name.clone(), own));
        self.draft = bar.clone();
        self.kept = bar.clone();
        self.own = own;
        self.button = button::Form::default();
        self.notice = None;
    }

    /// Whether the form holds changes not kept.
    fn changed(&self) -> bool {
        self.draft != self.kept
            || self
                .chosen
                .as_ref()
                .is_some_and(|(_, own)| *own != self.own)
    }

    /// Draw the editor into `ui` over `view`. What it asks of the app.
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, view: &View<'_, '_>) -> Vec<Asked> {
        if let Some(world) = view.world {
            self.names.extend(
                world
                    .state
                    .effects
                    .iter()
                    .map(|(_, effect)| effect.text.trim().to_owned())
                    .filter(|name| !name.is_empty()),
            );
        }
        let mut asked = Vec::new();
        egui::Panel::left(egui::Id::new("hotbars-list"))
            .resizable(true)
            .default_size(200.0)
            .show(ui, |ui| asked.extend(self.list(ui, view)));
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("hotbar-form")
                .show(ui, |ui| asked.extend(self.form(ui, view)));
        });
        asked
    }

    /// The bars, each chosen by a click, several picked to take away; a
    /// new one begun.
    fn list(&mut self, ui: &mut egui::Ui, view: &View<'_, '_>) -> Vec<Asked> {
        ui.heading("Hotbars");
        let order: Vec<(String, bool)> = view
            .bars
            .iter()
            .map(|(bar, own)| (bar.name.clone(), *own))
            .collect();
        self.picks.keep(&order);
        let asked: Vec<Asked> = self
            .picks
            .remove_bar(ui, "bars")
            .into_iter()
            .map(|(name, own)| Asked::Remove { name, own })
            .collect();
        if view.bars.is_empty() {
            ui.weak("None yet.");
        }
        for (bar, own) in &view.bars {
            let key = (bar.name.clone(), *own);
            let chosen = self.chosen.as_ref() == Some(&key);
            let badge = if *own { "own" } else { "every" };
            let response = ui
                .selectable_label(
                    chosen || self.picks.has(&key),
                    format!("{}  [{badge}]", bar.name),
                )
                .on_hover_text(if *own {
                    "This character's own: it replaces every character's bar of its name"
                } else {
                    "Every character's"
                });
            if response.clicked() && self.picks.click(ui, &key, &order) {
                self.choose(bar, *own);
            }
        }
        ui.separator();
        if ui.button("+ New bar").clicked() {
            let mut name = "bar".to_owned();
            let mut n = 1;
            while view.bars.iter().any(|(bar, _)| bar.name == name) {
                n += 1;
                name = format!("bar{n}");
            }
            *self = Self {
                open: true,
                draft: Bar {
                    name,
                    ..Bar::default()
                },
                begun: true,
                names: std::mem::take(&mut self.names),
                ..Self::default()
            };
            self.kept = Bar::default();
        }
        asked
    }

    /// The bar's form, its preview, its buttons, and saving.
    fn form(&mut self, ui: &mut egui::Ui, view: &View<'_, '_>) -> Vec<Asked> {
        let mut asked = Vec::new();
        if self.chosen.is_none() && !self.begun {
            ui.weak("Choose a bar on the left, or begin a new one.");
            return asked;
        }
        self.bar_fields(ui, view);
        crate::form::section(ui, "As it looks now");
        let shown = crate::widget::hotbar::Shown {
            bar: Some(self.draft.clone()),
            ..crate::widget::hotbar::Shown::default()
        };
        let state = view.world.map(|world| world.state);
        let marks = view.world.map(|world| (world.flags, world.statuses));
        let _ = crate::widget::hotbar::hotbar(
            ui,
            &shown,
            (state, marks),
            false,
            egui::Id::new("hotbar-editor-preview"),
        );
        crate::form::section(ui, "Buttons");
        if let Some((name, chain)) = self.button.show(
            ui,
            &mut self.draft,
            view.world,
            (&self.names, &view.folder),
            &view.macros,
        ) {
            asked.push(Asked::Lift { name, chain });
        }
        ui.separator();
        ui.horizontal(|ui| {
            let changed = self.changed();
            if ui
                .add_enabled(changed, egui::Button::new("Save bar"))
                .clicked()
            {
                asked.push(Asked::Save {
                    bar: Box::new(self.draft.clone()),
                    own: self.own,
                    was: self.chosen.clone(),
                });
            }
            if changed {
                crate::form::hint(ui, "unsaved changes");
            }
            if let Some((name, own)) = &self.chosen
                && ui.button("Remove bar").clicked()
            {
                asked.push(Asked::Remove {
                    name: name.clone(),
                    own: *own,
                });
            }
        });
        if let Some(notice) = &self.notice {
            ui.label(notice);
        }
        ui.separator();
        // The icons folder is shared with the indicators: kept on a page of
        // its own.
        ui.horizontal(|ui| {
            ui.weak("Icon sheets and pictures are kept on the Icons page.");
            if ui.button("Icons page").clicked() {
                crate::editors_menu::ask_editor(ui.ctx(), crate::editors_menu::Editor::Icons);
            }
        });
        asked
    }

    /// The Icons page: the icons folder `folder`, its sheets, a sheet or an
    /// image copied in, and what the last copy did. What it asked.
    pub(crate) fn icons(&mut self, ui: &mut egui::Ui, folder: &Folder) -> Vec<Asked> {
        let mut asked = Vec::new();
        if let Some(adding) = icon::folder_ui(ui, folder, &mut self.adding) {
            asked.push(Asked::CopyIn(adding));
        }
        if let Some(notice) = &self.notice {
            ui.label(notice);
        }
        asked
    }

    /// The file asked to be copied into the icons folder was: the form is
    /// ready for another.
    pub(crate) fn copied(&mut self) {
        self.adding = Adding::default();
    }

    /// The bar's name, where it is kept, its grid and its buttons' size.
    fn bar_fields(&mut self, ui: &mut egui::Ui, view: &View<'_, '_>) {
        let grid = self.draft.grid();
        egui::Grid::new("hotbar-bar-fields")
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                ui.label("Name");
                ui.add(egui::TextEdit::singleline(&mut self.draft.name).desired_width(160.0))
                    .on_hover_text("What a Hotbar widget's page and .hotbar call it");
                ui.end_row();
                ui.label("Kept for");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.own, false, "every character");
                    match view.character {
                        Some(name) => {
                            ui.radio_value(&mut self.own, true, format!("{name} only"));
                        }
                        None => {
                            ui.add_enabled(false, egui::RadioButton::new(false, "one character"));
                        }
                    }
                });
                ui.end_row();
                ui.label("Grid");
                ui.horizontal(|ui| {
                    let mut rows = self.draft.rows.unwrap_or(grid.rows);
                    let mut columns = self.draft.columns.unwrap_or(grid.columns);
                    ui.add(
                        egui::DragValue::new(&mut rows)
                            .range(1..=hydra_ui::hotbar::MOST_ROWS)
                            .suffix(" rows"),
                    );
                    ui.add(
                        egui::DragValue::new(&mut columns)
                            .range(1..=hydra_ui::hotbar::MOST_COLUMNS)
                            .suffix(" columns"),
                    );
                    if Some(rows) != self.draft.rows.or(Some(grid.rows)) {
                        self.draft.rows = Some(rows);
                    }
                    if Some(columns) != self.draft.columns.or(Some(grid.columns)) {
                        self.draft.columns = Some(columns);
                    }
                    crate::form::hint(ui, "grows rows when its buttons need more slots");
                });
                ui.end_row();
                ui.label("Each button");
                ui.horizontal(|ui| {
                    let size =
                        |ui: &mut egui::Ui, value: &mut Option<u16>, default: u16, suffix: &str| {
                            let mut now = value.unwrap_or(default);
                            ui.add(
                                egui::DragValue::new(&mut now)
                                    .range(12..=400)
                                    .suffix(suffix),
                            );
                            if now != value.unwrap_or(default) {
                                *value = Some(now);
                            }
                        };
                    size(ui, &mut self.draft.button_width, 72, " wide");
                    size(ui, &mut self.draft.button_height, 28, " high");
                    crate::form::hint(ui, "points, whatever a button shows");
                });
                ui.end_row();
                ui.label("Icons");
                ui.horizontal(|ui| {
                    let mut set = self.draft.icon_size.is_some();
                    ui.checkbox(&mut set, "at most");
                    if set {
                        let mut edge = self.draft.icon_size.unwrap_or(24);
                        ui.add(
                            egui::DragValue::new(&mut edge)
                                .range(8..=400)
                                .suffix(" points"),
                        );
                        self.draft.icon_size = Some(edge);
                    } else {
                        self.draft.icon_size = None;
                        crate::form::hint(ui, "as big as a button allows, scaled to fit");
                    }
                });
                ui.end_row();
            });
    }
}

#[cfg(test)]
mod tests;
