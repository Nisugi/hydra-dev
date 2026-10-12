//! The settings menu, the one every way in opens: the main settings button,
//! and a widget's or window's right-click menu, which opens the same menu
//! at that setting's page.
//!
//! The menu around the pages: the picker of whose settings, the pages down the side, Hydra's own *Window*
//! and *Keys* pages, a character's pages from the binary, and the widgets'
//! own pages of the character's play window. The page drawing is
//! [`crate::menu::Menu`]'s.
//!
//! A character is picked from the roster, running or not. Its pages come
//! from the binary, which applies a change through the writer that
//! character's settings file has; the window makes the changes to its own
//! pages, to the keys and to a widget's page itself.

use hydra_ui::settings::Page;
use hydra_ui::{HubRequest, RosterCard};

use crate::keys::page::{KeyChange, KeysPage, KeysView};

/// The settings menu's native window: a window of its own, whose drags the
/// play windows also wait out before they write their layouts.
pub(crate) fn viewport() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("settings")
}

/// The *Keys* page's id.
pub(crate) const KEYS: &str = "keys";

/// The *Controller* page's id.
pub(crate) const CONTROLLER: &str = crate::pad::PAGE;

/// What the settings menu asks for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MenuAsked {
    /// Of the binary: a character's pages, or a change to one of them.
    Binary(HubRequest),
    /// A change to Hydra's own *Window* page.
    Own {
        /// The row's key.
        key: String,
        /// Its value as the menu writes it; `None` for its default.
        to: Option<String>,
    },
    /// A change to the keys: every character's (`None`), or a character's
    /// own, as the roster names it.
    Key {
        /// The character.
        character: Option<String>,
        /// The change.
        change: KeyChange,
    },
    /// Of the *Controller* page: every character's file (`None`), or a
    /// character's own, as the roster names it.
    Controller {
        character: Option<String>,
        asked: crate::pad::PageAsked,
    },
    /// A change on a widget's page, made by the character's play window.
    Widget {
        /// The page's id.
        page: String,
        /// The row's key.
        key: String,
        /// Its value; `None` for the kind's own.
        to: Option<String>,
    },
}

/// What the menu draws from this frame.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MenuView<'a> {
    /// Every character on the roster.
    pub(crate) roster: &'a [RosterCard],
    /// The pages the binary last gave, and whose.
    pub(crate) pages: Option<(&'a str, &'a [Page])>,
    /// What the binary answered the last request.
    pub(crate) said: Option<&'a str>,
    /// Hydra's own pages but the keys: the *Window* page.
    pub(crate) own: &'a [Page],
    /// The keybinds, for the *Keys* page.
    pub(crate) keys: KeysView<'a>,
    /// The controller file, for the *Controller* page.
    pub(crate) controller: crate::pad::ControllerView<'a>,
    /// The widgets' own pages, when the character shown has a play window.
    pub(crate) widgets: &'a [Page],
    /// The fonts a font's row offers.
    pub(crate) fonts: &'a crate::fonts::Names,
    /// The icons an icon's row offers: the shown character's icons folder.
    pub(crate) icons: &'a crate::hotbar_editor::icon::Folder,
    /// The shown character, whom a condition's row tries its tests on and
    /// a game value's row picks from.
    pub(crate) live: crate::highlight_editor::when::Live<'a, 'a>,
    /// The names the model works a value out by, for the title bar's game
    /// values (`GameState::value_names`).
    pub(crate) values: &'a [String],
}

impl MenuView<'_> {
    /// What the pages' picking rows offer.
    fn pickers(&self) -> crate::menu::Pickers<'_> {
        crate::menu::Pickers {
            fonts: self.fonts,
            icons: self.icons,
            live: self.live,
        }
    }
}

/// A roster character's name for the binary: `GAME:Name`.
pub(crate) fn roster_name(card: &RosterCard) -> String {
    format!("{}:{}", card.game, card.character)
}

/// The settings menu's state, which outlives a frame.
#[derive(Debug, Default)]
pub(crate) struct SettingsMenu {
    /// Whether its window is open.
    pub(crate) open: bool,
    /// Whose settings: a character as the roster names it, or `None` for
    /// Hydra's own.
    character: Option<String>,
    /// The page showing, by its id.
    page: Option<String>,
    /// The character whose pages were last asked for, since it opened.
    asked: Option<String>,
    /// What the menu last said: what a change did, or why it was refused.
    note: Option<String>,
    /// The pages' rows as they are being typed.
    rows: crate::menu::Menu,
    /// The *Title bar* page's own drawing (`crate::titlebar_page`).
    titlebar: crate::titlebar_page::TitleBarPage,
    /// The *Keys* page.
    keys: KeysPage,
    /// The *Controller* page.
    controller: crate::pad::ControllerPage,
}

impl SettingsMenu {
    /// Open on `character`'s settings (`GAME:Name`), or Hydra's own, at
    /// `page` when one is named: a page named by the start of its id is the
    /// first of its kind. A character's pages are asked for afresh.
    pub(crate) fn open_at(&mut self, character: Option<String>, page: Option<&str>) {
        self.open = true;
        self.asked = None;
        if self.character != character {
            self.note = None;
        }
        self.character = character;
        if let Some(page) = page {
            self.page = Some(page.to_owned());
        }
    }

    /// Whose settings are shown, as the roster names them; `None` for
    /// Hydra's own.
    pub(crate) fn character(&self) -> Option<&str> {
        self.character.as_deref()
    }

    /// The page showing, by its id.
    #[cfg(test)]
    pub(crate) fn page(&self) -> Option<&str> {
        self.page.as_deref()
    }

    /// Whether the *Keys* page waits for a key: the window then hands it
    /// every key the fork catches.
    pub(crate) fn waiting_for_key(&self) -> bool {
        self.open && self.page.as_deref() == Some(KEYS) && self.keys.waiting()
    }

    /// Whether the *Controller* page waits for a button pressed on the pad.
    pub(crate) fn waiting_for_button(&self) -> bool {
        self.open && self.page.as_deref() == Some(CONTROLLER) && self.controller.waiting()
    }

    /// The macro set the *Keys* page shows.
    pub(crate) fn keys_set(&self) -> u8 {
        self.keys.set()
    }

    /// Say `said` at the top of the menu.
    pub(crate) fn tell(&mut self, said: String) {
        self.note = Some(said);
    }

    /// Draw the menu over `view`: what it asks, when anything.
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, view: &MenuView<'_>) -> Option<MenuAsked> {
        self.picker(ui, view);
        if let Some(said) = self.note.as_deref().or(view.said) {
            ui.weak(said);
        }
        ui.separator();
        let Some(character) = self.character.clone() else {
            return self.hydra(ui, view);
        };
        let mut asked = None;
        if self.asked.as_deref() != Some(character.as_str()) {
            self.asked = Some(character.clone());
            asked = Some(MenuAsked::Binary(HubRequest::Settings(character.clone())));
        }
        let theirs = match view.pages {
            Some((whose, pages)) if whose == character => pages,
            _ => &[],
        };
        let mut titles: Vec<(&str, &str)> = theirs
            .iter()
            .map(|page| (page.id.as_str(), page.title.as_str()))
            .collect();
        titles.push((KEYS, "Keys"));
        titles.push((CONTROLLER, "Controller"));
        titles.extend(
            view.widgets
                .iter()
                .map(|page| (page.id.as_str(), page.title.as_str())),
        );
        // Its own pages come first, so the menu waits for them, unless it
        // was opened at its keys or a widget's page.
        let elsewhere = self.page.as_deref().is_some_and(|page| {
            page == KEYS || page == CONTROLLER || page.starts_with(crate::play::WIDGET_PAGE)
        });
        if theirs.is_empty() && !elsewhere {
            ui.weak("Reading the settings...");
            return asked;
        }
        ui.horizontal_top(|ui| {
            self.contents(ui, &titles);
            ui.separator();
            ui.vertical(|ui| {
                if self.page.as_deref() == Some(KEYS) {
                    if let Some(change) = self.keys.show(ui, &view.keys, &mut self.note) {
                        asked = Some(MenuAsked::Key {
                            character: Some(character.clone()),
                            change,
                        });
                    }
                    return;
                }
                if self.page.as_deref() == Some(CONTROLLER) {
                    if let Some(now) = self.controller.show(ui, &view.controller) {
                        asked = Some(MenuAsked::Controller {
                            character: Some(character.clone()),
                            asked: now,
                        });
                    }
                    return;
                }
                let page = theirs
                    .iter()
                    .chain(view.widgets)
                    .find(|page| self.page.as_deref() == Some(page.id.as_str()));
                let change = page.and_then(|page| {
                    egui::ScrollArea::vertical()
                        .id_salt("settings-page")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            // The title bar's page is drawn its own way:
                            // its sides as rows of pickers.
                            if page.id == crate::play::titlebar::PAGE {
                                self.titlebar.show(ui, page, view.values)
                            } else {
                                self.rows.page(ui, page, view.pickers())
                            }
                        })
                        .inner
                });
                if let (Some(page), Some(mut change)) = (page, change) {
                    self.note = None;
                    change.character.clone_from(&character);
                    asked = Some(if page.id.starts_with(crate::play::WIDGET_PAGE) {
                        MenuAsked::Widget {
                            page: change.page,
                            key: change.key,
                            to: change.to,
                        }
                    } else {
                        MenuAsked::Binary(HubRequest::Change(change))
                    });
                }
            });
        });
        asked
    }

    /// Whose settings: Hydra's own, or a roster character's.
    fn picker(&mut self, ui: &mut egui::Ui, view: &MenuView<'_>) {
        let called = |name: Option<&str>| {
            let Some(name) = name else {
                return "Hydra (every character)".to_owned();
            };
            view.roster
                .iter()
                .find(|card| roster_name(card) == name)
                .map_or_else(
                    || name.to_owned(),
                    |card| {
                        format!(
                            "{} ({})",
                            card.character,
                            crate::launch::game_name(&card.game)
                        )
                    },
                )
        };
        ui.horizontal(|ui| {
            let label = ui.label("Settings for");
            let before = self.character.clone();
            egui::ComboBox::from_id_salt("settings-character")
                .selected_text(called(self.character.as_deref()))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.character, None, called(None));
                    for card in view.roster {
                        let name = roster_name(card);
                        let shown = called(Some(&name));
                        ui.selectable_value(&mut self.character, Some(name), shown);
                    }
                })
                .response
                .labelled_by(label.id);
            if self.character != before {
                self.note = None;
            }
        });
    }

    /// The pages' titles down the side, one showing: the one asked for, by
    /// its id or the start of it, or the first.
    fn contents(&mut self, ui: &mut egui::Ui, titles: &[(&str, &str)]) {
        if self
            .page
            .as_deref()
            .is_none_or(|id| titles.iter().all(|(page, _)| *page != id))
        {
            let started = self.page.as_deref().and_then(|start| {
                titles
                    .iter()
                    .find(|(page, _)| page.starts_with(start))
                    .map(|(page, _)| *page)
            });
            self.page = started
                .or_else(|| titles.first().map(|(id, _)| *id))
                .map(str::to_owned);
        }
        // Grouped: the character's own pages, then its window's, then
        // each custom window's widgets under the window's name, folded;
        // and scrolled, so a long layout never asks for a taller menu.
        let groups = grouped(titles);
        let showing = self.page.clone();
        egui::ScrollArea::vertical()
            .id_salt("settings-contents")
            // As wide as its list, as tall as the menu.
            .auto_shrink([true, false])
            .max_width(176.0)
            .show(ui, |ui| {
                // Down the side, whatever the row around it lays out.
                ui.vertical(|ui| {
                    ui.set_width(170.0);
                    for group in &groups {
                        let Some(name) = &group.name else {
                            for (id, title) in &group.pages {
                                self.entry(ui, id, title, showing.as_deref());
                            }
                            continue;
                        };
                        let open = group
                            .pages
                            .iter()
                            .any(|(id, _)| showing.as_deref() == Some(id.as_str()));
                        egui::CollapsingHeader::new(name)
                            .id_salt(("settings-group", name))
                            .default_open(open)
                            .show(ui, |ui| {
                                for (id, title) in &group.pages {
                                    self.entry(ui, id, title, showing.as_deref());
                                }
                            });
                    }
                });
            });
    }

    /// One page's line in the contents.
    fn entry(&mut self, ui: &mut egui::Ui, id: &str, title: &str, showing: Option<&str>) {
        if ui.selectable_label(showing == Some(id), title).clicked() {
            self.page = Some(id.to_owned());
        }
    }

    /// Hydra's own pages: *Window*, drawn as any other page, and *Keys*,
    /// every character's.
    fn hydra(&mut self, ui: &mut egui::Ui, view: &MenuView<'_>) -> Option<MenuAsked> {
        let mut titles: Vec<(&str, &str)> = view
            .own
            .iter()
            .map(|page| (page.id.as_str(), page.title.as_str()))
            .collect();
        titles.push((KEYS, "Keys"));
        titles.push((CONTROLLER, "Controller"));
        let mut asked = None;
        ui.horizontal_top(|ui| {
            self.contents(ui, &titles);
            ui.separator();
            ui.vertical(|ui| {
                if self.page.as_deref() == Some(KEYS) {
                    asked = self
                        .keys
                        .show(ui, &view.keys, &mut self.note)
                        .map(|change| MenuAsked::Key {
                            character: None,
                            change,
                        });
                    return;
                }
                if self.page.as_deref() == Some(CONTROLLER) {
                    asked = self.controller.show(ui, &view.controller).map(|now| {
                        MenuAsked::Controller {
                            character: None,
                            asked: now,
                        }
                    });
                    return;
                }
                let page = view
                    .own
                    .iter()
                    .find(|page| self.page.as_deref() == Some(page.id.as_str()));
                if let Some(page) = page
                    && let Some(change) = self.rows.page(ui, page, view.pickers())
                {
                    self.note = None;
                    asked = Some(MenuAsked::Own {
                        key: change.key,
                        to: change.to,
                    });
                }
            });
        });
        asked
    }
}

/// A heading of the contents and the pages under it; no heading for the
/// character's own pages, which stand at the top.
struct Group {
    name: Option<String>,
    pages: Vec<(String, String)>,
}

/// `titles` grouped for the contents: the character's own pages first,
/// unheaded; then each window's widgets under the window's name, read off
/// a widget page's title, `Health (Vitals)`; widgets standing alone under
/// *Widgets*; the window's own pages, the title bar, under *Window*.
fn grouped(titles: &[(&str, &str)]) -> Vec<Group> {
    let mut own = Vec::new();
    let mut window = Vec::new();
    let mut alone = Vec::new();
    let mut windows: Vec<Group> = Vec::new();
    for (id, title) in titles {
        let (id, title) = ((*id).to_owned(), (*title).to_owned());
        if !id.starts_with(crate::play::WIDGET_PAGE) {
            own.push((id, title));
        } else if id == crate::play::titlebar::PAGE {
            window.push((id, title));
        } else if let Some((name, holder)) = title
            .rsplit_once(" (")
            .and_then(|(name, rest)| rest.strip_suffix(')').map(|holder| (name, holder)))
        {
            let holder = holder.to_owned();
            match windows
                .iter_mut()
                .find(|group| group.name.as_deref() == Some(&holder))
            {
                Some(group) => group.pages.push((id, name.to_owned())),
                None => windows.push(Group {
                    name: Some(holder),
                    pages: vec![(id, name.to_owned())],
                }),
            }
        } else {
            alone.push((id, title));
        }
    }
    let mut groups = vec![Group {
        name: None,
        pages: own,
    }];
    if !window.is_empty() {
        groups.push(Group {
            name: Some("Window".to_owned()),
            pages: window,
        });
    }
    if !alone.is_empty() {
        groups.push(Group {
            name: Some("Widgets".to_owned()),
            pages: alone,
        });
    }
    groups.extend(windows);
    groups
}
