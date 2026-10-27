//! The settings menu, the one every way in opens: the main settings button,
//! and a widget's or window's right-click menu, which opens the same menu
//! at that setting's page.
//!
//! The menu around the pages: the pages down the side -- Hydra's own,
//! *General* and *Hub*, always; under them the character the picker names,
//! its pages from the binary and its play window's own, *Drawers* and
//! *Window*; then, under *Widgets*, the widgets' own pages by category, a
//! custom window's under its name with its own *Window* page first
//! (`crate::play::Shelved`). The page drawing is [`crate::menu::Menu`]'s.
//!
//! Settings chooses how things behave; the editors, which make things, are
//! a window of their own (`crate::editors_menu`), and the windows of their
//! own -- the Map, the Log, the Reports, Pair -- are the Menu's.
//!
//! A character is picked from the roster, running or not. Its pages come
//! from the binary, which applies a change through the writer that
//! character's settings file has; the window makes the changes to its own
//! pages and to a widget's page itself.

use hydra_ui::settings::{Change, Page, RowKind, Value};
use hydra_ui::{HubRequest, RosterCard};

use crate::keys::page::KeyChange;

/// The settings menu's native window: a window of its own, whose drags the
/// play windows also wait out before they write their layouts.
pub(crate) fn viewport() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("settings")
}

/// A window of its own the Menu opens.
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
    /// A change to one of Hydra's own pages, *General* or *Hub*.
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
    /// The keybinds files read again, from the Keybinds page: changed
    /// outside Hydra.
    ReloadKeys,
    /// The theme editor opened on the theme a character's *Theme* page
    /// names; empty for Hydra's, which the character wears when it names
    /// none.
    EditTheme(String),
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
    /// Hydra's own pages: *General* and *Hub*.
    pub(crate) own: &'a [Page],
    /// The widgets' own pages, when the character shown has a play window.
    pub(crate) widgets: &'a [Page],
    /// Where each of them stands in the list.
    pub(crate) shelves: &'a [crate::play::Shelved],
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
    /// Its window is to be brought to the front, as it was opened.
    raise: bool,
    /// What the menu last said: what a change did, or why it was refused.
    note: Option<String>,
    /// The pages' rows as they are being typed.
    rows: crate::menu::Menu,
    /// The *Title bar* page's own drawing (`crate::titlebar_page`).
    titlebar: crate::titlebar_page::TitleBarPage,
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

    /// Whether its window is to be brought to the front: once, as it was
    /// opened.
    pub(crate) fn take_raise(&mut self) -> bool {
        std::mem::take(&mut self.raise)
    }

    /// Whose settings are shown, as the roster names them; `None` for
    /// Hydra's own.
    pub(crate) fn character(&self) -> Option<&str> {
        self.character.as_deref()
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
        let character = self.character.clone();
        let mut asked = None;
        if let Some(character) = &character
            && self.asked.as_deref() != Some(character.as_str())
        {
            self.asked = Some(character.clone());
            asked = Some(MenuAsked::Binary(HubRequest::Settings(character.clone())));
        }
        let theirs: &[Page] = match (&character, view.pages) {
            (Some(character), Some((whose, pages))) if whose == character => pages,
            _ => &[],
        };
        let groups = groups(view, character.as_deref(), theirs);
        self.choose_page(&groups, character.is_some(), theirs);
        ui.horizontal_top(|ui| {
            self.contents(ui, &groups);
            ui.separator();
            ui.vertical(|ui| {
                if let Some(page) = view
                    .own
                    .iter()
                    .find(|page| self.page.as_deref() == Some(page.id.as_str()))
                {
                    if let Some(change) = self.rows.page(ui, page, view.pickers()) {
                        self.note = None;
                        asked = Some(MenuAsked::Own {
                            key: change.key,
                            to: change.to,
                        });
                    }
                    return;
                }
                let Some(character) = &character else {
                    return;
                };
                let page = theirs
                    .iter()
                    .chain(view.widgets)
                    .find(|page| self.page.as_deref() == Some(page.id.as_str()));
                let Some(page) = page else {
                    ui.weak("Reading the settings...");
                    return;
                };
                let mut edit = false;
                let change = egui::ScrollArea::vertical()
                    .id_salt("settings-page")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // The Window page's title bar is drawn its own way,
                        // its sides as rows of pickers; its other rows under
                        // it as any page's are.
                        if page.id == crate::play::titlebar::PAGE {
                            let bar = self.titlebar.show(ui, page, view.values);
                            let rest = Page {
                                rows: page
                                    .rows
                                    .iter()
                                    .filter(|row| !crate::play::titlebar::is_bar_key(&row.key))
                                    .cloned()
                                    .collect(),
                                ..page.clone()
                            };
                            bar.or(self.rows.rows(ui, &rest, view.pickers()))
                        } else if page.id == THEME {
                            // The editor offered under the rows, in the
                            // page's scroll.
                            let change = self.rows.headed(ui, page, view.pickers());
                            ui.add_space(8.0);
                            edit = ui
                                .button("Edit this theme...")
                                .on_hover_text(
                                    "Open the theme editor on this theme, in the Editors \
                                     window",
                                )
                                .clicked();
                            change
                        } else {
                            self.rows.page(ui, page, view.pickers())
                        }
                    })
                    .inner;
                if edit {
                    asked = Some(MenuAsked::EditTheme(theme_named(page)));
                }
                if let Some(mut change) = change {
                    self.note = None;
                    change.character.clone_from(character);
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

    /// The page to show, when the one asked for is not among `groups`: one
    /// named by the start of its id, the first of its kind; else, with a
    /// `character` shown, its *General* page, or nothing while `theirs`, its
    /// pages, are still being read; else Hydra's first.
    fn choose_page(&mut self, groups: &[Group], character: bool, theirs: &[Page]) {
        let pages = || groups.iter().flat_map(Group::every);
        let listed = |id: &str| pages().any(|(page, _)| page == id);
        if self.page.as_deref().is_some_and(listed) {
            return;
        }
        let started = self.page.as_deref().and_then(|start| {
            pages()
                .find(|(page, _)| page.starts_with(start))
                .map(|(page, _)| page.clone())
        });
        let default = if character {
            (!theirs.is_empty()).then(|| {
                theirs
                    .iter()
                    .find(|page| page.id == GENERAL)
                    .or_else(|| theirs.first())
                    .map(|page| page.id.clone())
            })
        } else {
            Some(pages().next().map(|(page, _)| page.clone()))
        };
        // While its pages are read, the page asked for waits for them.
        if started.is_none() && default.is_none() {
            return;
        }
        self.page = started.or(default.flatten());
    }

    /// Whose settings, under Hydra's own: none, or a roster character's.
    fn picker(&mut self, ui: &mut egui::Ui, view: &MenuView<'_>) {
        let roster = view.roster;
        ui.horizontal(|ui| {
            let label = ui.label("Settings for");
            let before = self.character.clone();
            egui::ComboBox::from_id_salt("settings-character")
                .selected_text(called(roster, self.character.as_deref()))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.character, None, called(roster, None));
                    for card in roster {
                        let name = roster_name(card);
                        let shown = called(roster, Some(&name));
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

    /// The pages' titles down the side, `groups` each under its heading,
    /// one showing.
    fn contents(&mut self, ui: &mut egui::Ui, groups: &[Group]) {
        let showing = self.page.clone();
        // Scrolled, so a long layout never asks for a taller menu.
        egui::ScrollArea::vertical()
            .id_salt("settings-contents")
            // As wide as its list, as tall as the menu.
            .auto_shrink([true, false])
            .max_width(176.0)
            .show(ui, |ui| {
                // Down the side, whatever the row around it lays out.
                ui.vertical(|ui| {
                    ui.set_width(170.0);
                    for group in groups {
                        self.group(ui, group, &group.name, showing.as_deref());
                    }
                });
            });
    }

    /// `group`, its pages and then the groups under it, open at first when
    /// it says or when the page `showing` is in it; `path` its headings
    /// down to it, which name its fold.
    fn group(&mut self, ui: &mut egui::Ui, group: &Group, path: &str, showing: Option<&str>) {
        let open = group.open || group.every().any(|(id, _)| showing == Some(id.as_str()));
        egui::CollapsingHeader::new(&group.name)
            .id_salt(("settings-group", path))
            .default_open(open)
            .show(ui, |ui| {
                for (id, title) in &group.pages {
                    self.entry(ui, id, title, showing);
                }
                for under in &group.groups {
                    let path = format!("{path} › {}", under.name);
                    self.group(ui, under, &path, showing);
                }
            });
    }

    /// One page's line in the contents.
    fn entry(&mut self, ui: &mut egui::Ui, id: &str, title: &str, showing: Option<&str>) {
        if ui.selectable_label(showing == Some(id), title).clicked() {
            self.page = Some(id.to_owned());
        }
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

/// A heading of the contents, the pages under it, and whether it stands
/// open unless one of its pages shows.
struct Group {
    name: String,
    pages: Vec<(String, String)>,
    /// The headings under it, after its pages.
    groups: Vec<Group>,
    open: bool,
}

impl Group {
    /// A heading `name` over `pages`, open at first when `open`.
    fn of(name: &str, pages: Vec<(String, String)>, open: bool) -> Self {
        Self {
            name: name.to_owned(),
            pages,
            groups: Vec::new(),
            open,
        }
    }

    /// Every page under it, its own and its headings' in turn.
    fn every(&self) -> Box<dyn Iterator<Item = &(String, String)> + '_> {
        Box::new(
            self.pages
                .iter()
                .chain(self.groups.iter().flat_map(Group::every)),
        )
    }

    /// The heading `path` names under it, made folded where it is not.
    fn under(&mut self, path: &[String]) -> &mut Group {
        let Some((first, rest)) = path.split_first() else {
            return self;
        };
        let at = self
            .groups
            .iter()
            .position(|group| group.name == *first)
            .unwrap_or_else(|| {
                self.groups.push(Group::of(first, Vec::new(), false));
                self.groups.len() - 1
            });
        self.groups[at].under(rest)
    }
}

/// The id the binary gives a character's macros page, which the macro
/// editor stands for in the Editors window.
const MACROS: &str = "macros";

/// The id the binary gives a character's *General* page, which Settings
/// opens on for a character.
const GENERAL: &str = "general";

/// The id the binary gives a character's *Theme* page, under which
/// Settings offers the theme editor.
const THEME: &str = "theme";

/// The theme a character's *Theme* `page` names: its *Theme* row's, empty
/// for Hydra's.
fn theme_named(page: &Page) -> String {
    page.rows
        .iter()
        .find(|row| row.key == "theme")
        .and_then(|row| match &row.value {
            Value::Text(name) => Some(name.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

/// What the picker calls the character the roster names `name`; none,
/// none.
fn called(roster: &[RosterCard], name: Option<&str>) -> String {
    let Some(name) = name else {
        return "No character".to_owned();
    };
    roster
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
}

/// The contents' groups: Hydra's own pages, open; then, with a `character`
/// shown, its own, open -- `theirs`, the binary's, but the macros, and its
/// play window's own, *Drawers* and *Window*, by title -- then *Widgets*,
/// folded: each widget's page where the play window shelves it, under its
/// category and its custom window's name.
fn groups(view: &MenuView<'_>, character: Option<&str>, theirs: &[Page]) -> Vec<Group> {
    let titled = |page: &Page| (page.id.clone(), page.title.clone());
    let mut groups = vec![Group::of(
        "Hydra",
        view.own.iter().map(titled).collect(),
        true,
    )];
    let Some(character) = character else {
        return groups;
    };
    let window = |page: &&Page| {
        page.id == crate::play::titlebar::PAGE || page.id == crate::play::DRAWERS_PAGE
    };
    let mut own: Vec<(String, String)> = theirs
        .iter()
        .filter(|page| page.id != MACROS)
        .chain(view.widgets.iter().filter(window))
        .map(titled)
        .collect();
    own.sort_by_key(|(_, title)| title.to_lowercase());
    groups.push(Group::of(&called(view.roster, Some(character)), own, true));
    // The widgets' pages, each where the play window shelves it; one it
    // does not, under *Widgets* itself.
    let mut widgets = Group::of("Widgets", Vec::new(), false);
    for shelved in view.shelves {
        if view.widgets.iter().any(|page| page.id == shelved.page) {
            widgets
                .under(&shelved.path)
                .pages
                .push((shelved.page.clone(), shelved.title.clone()));
        }
    }
    for page in view.widgets.iter().filter(|page| !window(page)) {
        if !view.shelves.iter().any(|shelved| shelved.page == page.id) {
            widgets.pages.push(titled(page));
        }
    }
    if widgets.every().next().is_some() {
        groups.push(widgets);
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
            needs: None,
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
