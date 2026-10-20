//! The settings menu, the one every way in opens: the main settings button,
//! and a widget's or window's right-click menu, which opens the same menu
//! at that setting's page.
//!
//! The menu around the pages: the picker of whose settings, the pages down
//! the side, Hydra's own *Window* and *Keys* pages, a character's pages from
//! the binary, and the widgets' own pages of the character's play window.
//! The page drawing is [`crate::menu::Menu`]'s.
//!
//! **Every editor is a page here**, whoever's settings are shown: Triggers,
//! Themes, Cards and Packs under *Editors*, and Hotbars among Hydra's or the
//! character's own, its bars and everyone's. The window draws those pages
//! itself ([`Outside`]), as it holds the editors. Under *Tools*, the web
//! page's address is a page too, and the Map, the Survey and the
//! character's Log are windows of their own, opened from here; the
//! *Performance* switch is here as well.
//!
//! A character is picked from the roster, running or not. Its pages come
//! from the binary, which applies a change through the writer that
//! character's settings file has; the window makes the changes to its own
//! pages, to the keys and to a widget's page itself.

use hydra_ui::settings::{Change, Page, RowKind};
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

/// A page the window draws itself, not the menu: an editor it holds, or the
/// web page's address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outside {
    /// The triggers' editor.
    Triggers,
    /// The theme editor: making themes.
    Themes,
    /// The hotbar editor, over the character's bars and everyone's.
    Hotbars,
    /// The macro editor, over the character's macros and everyone's.
    Macros,
    /// The cards' editor.
    Cards,
    /// The packs the studio's catalogue offers.
    Packs,
    /// The web page's address and its code.
    Web,
}

impl Outside {
    /// The editors, in the side list's order.
    const EDITORS: [Outside; 4] = [
        Outside::Triggers,
        Outside::Themes,
        Outside::Cards,
        Outside::Packs,
    ];

    /// Its page's id.
    pub(crate) const fn id(self) -> &'static str {
        match self {
            Outside::Triggers => "triggers",
            Outside::Themes => "themes",
            Outside::Hotbars => "hotbars",
            Outside::Macros => "macros",
            Outside::Cards => "cards",
            Outside::Packs => "packs",
            Outside::Web => "web",
        }
    }

    /// Its page's title.
    pub(crate) const fn title(self) -> &'static str {
        match self {
            Outside::Triggers => "Triggers",
            Outside::Themes => "Themes",
            Outside::Hotbars => "Hotbars",
            Outside::Macros => "Macros",
            Outside::Cards => "Cards",
            Outside::Packs => "Packs",
            Outside::Web => "Web page",
        }
    }

    /// The page whose id is `id`, when it is one of these.
    pub(crate) fn of(id: &str) -> Option<Self> {
        [
            Outside::Triggers,
            Outside::Themes,
            Outside::Hotbars,
            Outside::Macros,
            Outside::Cards,
            Outside::Packs,
            Outside::Web,
        ]
        .into_iter()
        .find(|page| page.id() == id)
    }
}

/// A window of its own a *Tools* entry opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tool {
    /// The Map Explorer.
    Map,
    /// The Survey.
    Survey,
    /// The Log of the character shown.
    Log,
    /// The Reports, at the character shown.
    Reports,
}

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
    /// A window of its own opened: the Log, the shown character's.
    Open(Tool),
    /// The *Performance* switch flipped: each live card shows how quick its
    /// window is, and it is logged.
    Performance(bool),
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
    /// The *Performance* switch: each live card shows how quick its window
    /// is.
    pub(crate) perf: bool,
    /// The character shown is playing: its Log is there to open.
    pub(crate) playing: bool,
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
    /// Its window is to be brought to the front, as it was opened.
    raise: bool,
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
        self.raise = true;
        self.asked = None;
        if self.character != character {
            self.note = None;
        }
        self.character = character;
        if let Some(page) = page {
            self.page = Some(page.to_owned());
        }
    }

    /// Open at `page`, whoever's settings were shown.
    pub(crate) fn open_page(&mut self, page: Outside) {
        self.open = true;
        self.raise = true;
        self.page = Some(page.id().to_owned());
    }

    /// Whether its window is to be brought to the front: once, as it was
    /// opened.
    pub(crate) fn take_raise(&mut self) -> bool {
        std::mem::take(&mut self.raise)
    }

    /// The page the window draws itself that is showing, if one is.
    pub(crate) fn outside(&self) -> Option<Outside> {
        self.page
            .as_deref()
            .filter(|_| self.open)
            .and_then(Outside::of)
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

    /// Draw the menu over `view`, `outside` drawing a page the window draws
    /// itself ([`Outside`]): what it asks, when anything.
    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        view: &MenuView<'_>,
        outside: &mut dyn FnMut(&mut egui::Ui, Outside),
    ) -> Option<MenuAsked> {
        self.picker(ui, view);
        if let Some(said) = self.note.as_deref().or(view.said) {
            ui.weak(said);
        }
        ui.separator();
        let Some(character) = self.character.clone() else {
            return self.hydra(ui, view, outside);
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
        titles.push((Outside::Hotbars.id(), Outside::Hotbars.title()));
        // The binary lists the Macros page among the character's; while its
        // pages are not read yet, the window lists it, so it can be opened.
        if !titles.iter().any(|(id, _)| *id == Outside::Macros.id()) {
            titles.push((Outside::Macros.id(), Outside::Macros.title()));
        }
        titles.extend(
            view.widgets
                .iter()
                .map(|page| (page.id.as_str(), page.title.as_str())),
        );
        titles.extend(everyones());
        // Its own pages come first, so the menu waits for them, unless it
        // was opened at its keys, a widget's page or the window's own.
        let elsewhere = self.page.as_deref().is_some_and(|page| {
            page == KEYS
                || page == CONTROLLER
                || page.starts_with(crate::play::WIDGET_PAGE)
                || Outside::of(page).is_some()
        });
        if theirs.is_empty() && !elsewhere {
            ui.weak("Reading the settings...");
            return asked;
        }
        ui.horizontal_top(|ui| {
            asked = asked.take().or(self.contents(ui, &titles, view));
            ui.separator();
            ui.vertical(|ui| {
                if let Some(page) = self.page.as_deref().and_then(Outside::of) {
                    outside(ui, page);
                    return;
                }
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
                        widget_asked(page, change)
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
    /// its id or the start of it, or the first; under them the *Tools*.
    /// What a tool asked, when one did.
    fn contents(
        &mut self,
        ui: &mut egui::Ui,
        titles: &[(&str, &str)],
        view: &MenuView<'_>,
    ) -> Option<MenuAsked> {
        // The web page's address is a page, though it stands among the
        // tools.
        if self
            .page
            .as_deref()
            .is_none_or(|id| id != Outside::Web.id() && titles.iter().all(|(page, _)| *page != id))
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
        let mut asked = None;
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
                            .default_open(open || name == EDITORS)
                            .show(ui, |ui| {
                                for (id, title) in &group.pages {
                                    self.entry(ui, id, title, showing.as_deref());
                                }
                            });
                    }
                    asked = self.tools(ui, view, showing.as_deref());
                });
            });
        asked
    }

    /// The *Tools*: the web page's address, a page; the Map, the Survey and
    /// the shown character's Log, windows of their own; the *Performance*
    /// switch. What one asked, when one did.
    fn tools(
        &mut self,
        ui: &mut egui::Ui,
        view: &MenuView<'_>,
        showing: Option<&str>,
    ) -> Option<MenuAsked> {
        let mut asked = None;
        egui::CollapsingHeader::new("Tools")
            .id_salt("settings-tools")
            .default_open(true)
            .show(ui, |ui| {
                let web = Outside::Web;
                self.entry(ui, web.id(), web.title(), showing);
                let windows = [
                    (
                        Tool::Map,
                        "Map",
                        "The whole map, and where every character stands",
                        true,
                    ),
                    (
                        Tool::Survey,
                        "Survey",
                        "The map a survey is making, drawn as its rooms are walked",
                        true,
                    ),
                    (
                        Tool::Log,
                        "Log",
                        "What this character read, kept a file a day",
                        view.playing,
                    ),
                    (
                        Tool::Reports,
                        "Reports",
                        "Every report the ledger answers, for any character",
                        true,
                    ),
                ];
                for (tool, name, hover, can) in windows {
                    let opened = ui
                        .add_enabled(can, egui::Button::selectable(false, format!("{name} ↗")))
                        .on_hover_text(hover)
                        .on_disabled_hover_text("Pick a character that is playing to see its Log.");
                    if opened.clicked() {
                        asked = Some(MenuAsked::Open(tool));
                    }
                }
                let mut perf = view.perf;
                if ui
                    .checkbox(&mut perf, "Performance")
                    .on_hover_text(
                        "How quick each character's window is, stage by stage, on its hub \
                         card; logged every 10 seconds while on, in the data folder's perf \
                         folder",
                    )
                    .changed()
                {
                    asked = Some(MenuAsked::Performance(perf));
                }
            });
        asked
    }

    /// One page's line in the contents.
    fn entry(&mut self, ui: &mut egui::Ui, id: &str, title: &str, showing: Option<&str>) {
        if ui.selectable_label(showing == Some(id), title).clicked() {
            self.page = Some(id.to_owned());
        }
    }

    /// Hydra's own pages: *Window*, drawn as any other page, *Keys* and
    /// *Controller*, every character's, and everyone's hotbars; then the
    /// editors, which `outside` draws.
    fn hydra(
        &mut self,
        ui: &mut egui::Ui,
        view: &MenuView<'_>,
        outside: &mut dyn FnMut(&mut egui::Ui, Outside),
    ) -> Option<MenuAsked> {
        let mut titles: Vec<(&str, &str)> = view
            .own
            .iter()
            .map(|page| (page.id.as_str(), page.title.as_str()))
            .collect();
        titles.push((KEYS, "Keys"));
        titles.push((CONTROLLER, "Controller"));
        titles.push((Outside::Hotbars.id(), Outside::Hotbars.title()));
        titles.push((Outside::Macros.id(), Outside::Macros.title()));
        titles.extend(everyones());
        let mut asked = None;
        ui.horizontal_top(|ui| {
            asked = self.contents(ui, &titles, view);
            ui.separator();
            ui.vertical(|ui| {
                if let Some(page) = self.page.as_deref().and_then(Outside::of) {
                    outside(ui, page);
                    return;
                }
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

/// What `change` on a widget's `page` asks of the widget: a text row's
/// words as typed, for the widget keeps them so, where a character's
/// settings file takes them quoted.
fn widget_asked(page: &Page, change: Change) -> MenuAsked {
    let words = page
        .rows
        .iter()
        .any(|row| row.key == change.key && row.kind == RowKind::Text);
    MenuAsked::Widget {
        page: change.page,
        key: change.key,
        to: change.to.map(|to| {
            if words {
                crate::menu::unquoted(&to)
            } else {
                to
            }
        }),
    }
}

/// A heading of the contents and the pages under it; no heading for the
/// character's own pages, which stand at the top.
struct Group {
    name: Option<String>,
    pages: Vec<(String, String)>,
}

/// The heading the editors stand under.
const EDITORS: &str = "Editors";

/// The editors' pages, which every scope lists.
fn everyones<'a>() -> impl Iterator<Item = (&'a str, &'a str)> {
    Outside::EDITORS
        .into_iter()
        .map(|page| -> (&'a str, &'a str) { (page.id(), page.title()) })
}

/// `titles` grouped for the contents: the character's own pages first,
/// unheaded; then each window's widgets under the window's name, read off
/// a widget page's title, `Health (Vitals)`; widgets standing alone under
/// *Widgets*; the window's own pages, the title bar, under *Window*; and
/// the editors under *Editors*, last.
fn grouped(titles: &[(&str, &str)]) -> Vec<Group> {
    let mut own = Vec::new();
    let mut window = Vec::new();
    let mut alone = Vec::new();
    let mut editors = Vec::new();
    let mut windows: Vec<Group> = Vec::new();
    for (id, title) in titles {
        let (id, title) = ((*id).to_owned(), (*title).to_owned());
        if Outside::of(&id).is_some_and(|page| Outside::EDITORS.contains(&page)) {
            editors.push((id, title));
        } else if !id.starts_with(crate::play::WIDGET_PAGE) {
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
    if !editors.is_empty() {
        groups.push(Group {
            name: Some(EDITORS.to_owned()),
            pages: editors,
        });
    }
    groups
}

#[cfg(test)]
mod tests {
    use hydra_ui::settings::{Change, Page, Row, RowKind, Value};

    use super::{MenuAsked, widget_asked};

    /// Words typed on a widget's page reach the widget as typed, not in the
    /// quotes a character's settings file takes them in; a number as it is.
    #[test]
    fn a_widgets_words_are_kept_as_typed() {
        let row = |key: &str, kind| Row {
            key: key.to_owned(),
            label: String::new(),
            help: String::new(),
            kind,
            value: Value::Unset,
            here: false,
            from: None,
        };
        let page = Page {
            id: "widget:3".to_owned(),
            title: "Right hand".to_owned(),
            file: String::new(),
            takes: String::new(),
            problem: None,
            rows: vec![
                row("label", RowKind::Text),
                row("size", RowKind::Whole { min: 1, max: 9 }),
            ],
        };
        let asked = |key: &str, typed: &str| {
            let kind = &page
                .rows
                .iter()
                .find(|row| row.key == key)
                .expect("its row")
                .kind;
            let change = Change {
                character: String::new(),
                page: page.id.clone(),
                key: key.to_owned(),
                to: Some(crate::menu::typed(kind, typed).expect("typed")),
            };
            let MenuAsked::Widget { to, .. } = widget_asked(&page, change) else {
                panic!("a widget's change");
            };
            to
        };
        assert_eq!(asked("label", "[R]").as_deref(), Some("[R]"));
        let quoting = r#"say "hi" \o/"#;
        assert_eq!(asked("label", quoting).as_deref(), Some(quoting));
        assert_eq!(asked("size", "4").as_deref(), Some("4"));
    }
}
