//! The *Title bar* page as the settings menu draws it: not rows of
//! settings, but the bar's three sides, each a row of pickers.
//!
//! Each side -- left, centre, right -- shows a picker for every item on it,
//! in order, and one more at the end to add. A picker lists everything the
//! bar can show and *Remove*; the add picker lists the same and *Game
//! value...*, which opens a search box under the row: type part of a
//! name the model knows (`GameState::value_names`), pick one, and it joins
//! the side. The switch for Hydra's own bar stands above.
//!
//! The page's rows carry what is shown (`play::titlebar::TitleBar::page`);
//! a change writes a side back as its keys, one a line.

use hydra_ui::settings::{Change, Page, Value};

use crate::play::titlebar::{self, Item, PAGE, Side, written};

/// What the page keeps between frames: the search under way.
#[derive(Debug, Default)]
pub(crate) struct TitleBarPage {
    /// The side a game value is being found for, while the search box
    /// shows.
    adding: Option<Side>,
    /// What is typed in the search box.
    search: String,
}

/// The picker's choice that takes an item off its side.
const REMOVE: &str = "remove";
/// The add picker's choice that opens the search.
const GAME_VALUE: &str = "game-value";

impl TitleBarPage {
    /// Draw `page`, `values` the names the model knows for a game value.
    /// A change asked for, when one was.
    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        page: &Page,
        values: &[String],
    ) -> Option<Change> {
        let mut change = None;
        crate::form::head(
            ui,
            &page.title,
            Some(&format!(
                "Saved in {}; a change takes effect {}.",
                page.file, page.takes
            )),
        );
        crate::form::section(ui, "Title bar");
        if let Some(own) = page.rows.iter().find(|row| row.key == titlebar::OWN) {
            let mut on = matches!(own.value, Value::On(true));
            if ui
                .checkbox(&mut on, &own.label)
                .on_hover_text(&own.help)
                .changed()
            {
                change = Some(Change {
                    character: String::new(),
                    page: PAGE.to_owned(),
                    key: titlebar::OWN.to_owned(),
                    to: Some(if on { "on" } else { "off" }.to_owned()),
                });
            }
        }
        ui.add_space(6.0);
        for side in Side::ALL {
            let Some(row) = page.rows.iter().find(|row| row.key == side.key()) else {
                continue;
            };
            let items = match &row.value {
                Value::Text(text) => titlebar::read(text).unwrap_or_default(),
                _ => Vec::new(),
            };
            crate::form::section(ui, side.label());
            if let Some(now) = self.side(ui, side, &items, values) {
                change = Some(Change {
                    character: String::new(),
                    page: PAGE.to_owned(),
                    key: side.key().to_owned(),
                    to: Some(written(&now)),
                });
            }
            ui.add_space(8.0);
        }
        change
    }

    /// One side: a picker an item, one to add, and the search when a game
    /// value is being found. The side as it is to be, when it changed.
    fn side(
        &mut self,
        ui: &mut egui::Ui,
        side: Side,
        items: &[Item],
        values: &[String],
    ) -> Option<Vec<Item>> {
        let mut now: Option<Vec<Item>> = None;
        // Pickers run on to the next line when the row is full, never off
        // the page's edge.
        let width = ui.available_width();
        ui.set_max_width(width);
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(width);
            for (at, item) in items.iter().enumerate() {
                let picked = picker(ui, (side.key(), at), &item.label(), true, |ui| {
                    choices(ui, Some(item))
                });
                match picked.as_deref() {
                    Some(REMOVE) => {
                        let mut changed = items.to_vec();
                        changed.remove(at);
                        now = Some(changed);
                    }
                    Some(key) => {
                        if let Some(chosen) = Item::of_key(key) {
                            let mut changed = items.to_vec();
                            changed[at] = chosen;
                            now = Some(changed);
                        }
                    }
                    None => {}
                }
            }
            let added = picker(ui, (side.key(), usize::MAX), "Add...", false, |ui| {
                let mut picked = choices(ui, None);
                if ui.selectable_label(false, "Game value...").clicked() {
                    picked = Some(GAME_VALUE.to_owned());
                }
                picked
            });
            match added.as_deref() {
                Some(GAME_VALUE) => {
                    self.adding = Some(side);
                    self.search.clear();
                }
                Some(key) => {
                    if let Some(chosen) = Item::of_key(key) {
                        let mut changed = items.to_vec();
                        changed.push(chosen);
                        now = Some(changed);
                    }
                }
                None => {}
            }
        });
        if self.adding == Some(side)
            && let Some(name) = self.search(ui, values)
        {
            let mut changed = items.to_vec();
            changed.push(Item::Value(name));
            now = Some(changed);
            self.adding = None;
        }
        now
    }

    /// The search box and what matches: the name picked, when one was.
    fn search(&mut self, ui: &mut egui::Ui, values: &[String]) -> Option<String> {
        let mut picked = None;
        ui.horizontal(|ui| {
            ui.label("Game value");
            let typed = ui
                .add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text("part of a name, Stats.level")
                        .desired_width(220.0),
                )
                .on_hover_text("Part of a value's name; Enter takes what is typed");
            if typed.lost_focus()
                && ui.input(|input| input.key_pressed(egui::Key::Enter))
                && !self.search.trim().is_empty()
            {
                picked = Some(self.search.trim().to_owned());
            }
            if ui
                .button("Cancel")
                .on_hover_text("Stop adding a game value")
                .clicked()
            {
                self.adding = None;
            }
        });
        let wanted = self.search.trim().to_lowercase();
        let found: Vec<&String> = values
            .iter()
            .filter(|name| wanted.is_empty() || name.to_lowercase().contains(&wanted))
            .take(12)
            .collect();
        if found.is_empty() {
            crate::form::hint(
                ui,
                "No name the game has told matches; Enter takes what is typed.",
            );
        }
        ui.horizontal_wrapped(|ui| {
            for name in found {
                if ui.selectable_label(false, name).clicked() {
                    picked = Some(name.clone());
                }
            }
        });
        picked
    }
}

/// A picker showing `shown`, `salt` its own among the page's; `removable`
/// adds *Remove* after `list` lists the choices. What was picked.
fn picker(
    ui: &mut egui::Ui,
    salt: (&str, usize),
    shown: &str,
    removable: bool,
    list: impl FnOnce(&mut egui::Ui) -> Option<String>,
) -> Option<String> {
    let mut picked = None;
    egui::ComboBox::from_id_salt(("titlebar-item", salt))
        .selected_text(shown)
        .show_ui(ui, |ui| {
            picked = list(ui);
            if removable {
                ui.separator();
                if ui.selectable_label(false, "Remove").clicked() {
                    picked = Some(REMOVE.to_owned());
                }
            }
        })
        .response
        .on_hover_text(if removable {
            "What shows at this place in the title bar: pick another, or Remove it"
        } else {
            "What to add to the title bar; Game value... for any value of the game state"
        });
    picked
}

/// Every fixed item as a choice, `now` marked. The key picked, when one.
fn choices(ui: &mut egui::Ui, now: Option<&Item>) -> Option<String> {
    let mut picked = None;
    for item in Item::FIXED {
        if ui
            .selectable_label(now == Some(&item), item.label())
            .clicked()
        {
            picked = Some(item.key());
        }
    }
    picked
}
