//! The settings menu's window, and what the window does with what it asks:
//! a character's pages through the binary, Hydra's own and the keys here,
//! and a widget's page in its play window's layout. The editors are drawn
//! in it, each on its page: Triggers, Themes, Hotbars, Cards, and Packs,
//! and the web page's address.

use std::sync::Arc;

use super::{App, TITLE};
use crate::keys::page::KeysView;
use crate::sessions::Glance;
use crate::settings_menu::{MenuAsked, MenuView, Outside, Tool};

/// The settings menu's key among the windows' places.
const SETTINGS: &str = "settings";

/// The character an editor works through, while its page shows.
type Shown = Option<super::hotbars::Edited>;

/// The settings menu's native window.
pub(super) fn viewport() -> egui::ViewportId {
    crate::settings_menu::viewport()
}

/// The character a custom indicator's rule is tried on as it is built, on
/// its page, and a hotbar button's look in the hotbar editor: its state,
/// its flags and custom statuses, and its effects' names to pick from.
#[derive(Default)]
struct Tried {
    /// What it knows, once its feed has seen anything.
    snapshot: Option<std::sync::Arc<hydra_session::Snapshot>>,
    /// The flags its triggers set.
    flags: hydra_ui::condition::Flags,
    /// The custom statuses its triggers lit.
    statuses: hydra_ui::condition::Flags,
    /// Its effects' names, each once.
    names: Vec<String>,
}

impl Tried {
    /// `seat`'s, read now; nothing for none.
    fn of(seat: Option<&crate::seat::Seat>) -> Self {
        let Some(seat) = seat else {
            return Self::default();
        };
        let (flags, statuses) = {
            let story = seat.story();
            (story.flags.clone(), story.statuses.clone())
        };
        let snapshot = seat.snapshot();
        let names: std::collections::BTreeSet<String> = snapshot
            .iter()
            .flat_map(|snapshot| snapshot.state.effects.iter())
            .map(|(_, effect)| effect.text.trim().to_owned())
            .filter(|name| !name.is_empty())
            .collect();
        Self {
            snapshot,
            flags,
            statuses,
            names: names.into_iter().collect(),
        }
    }

    /// The names the title bar's game values are picked from: what the
    /// character's state can work out now.
    fn values(&self) -> Vec<String> {
        self.snapshot
            .as_ref()
            .map(|snapshot| snapshot.state.value_names())
            .unwrap_or_default()
    }

    /// The world a condition is tried in, once its state is known.
    fn world(&self) -> Option<hydra_ui::condition::World<'_>> {
        let unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| {
                i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
            });
        self.snapshot
            .as_ref()
            .map(|snapshot| hydra_ui::condition::World {
                state: &snapshot.state,
                flags: &self.flags,
                statuses: &self.statuses,
                unix,
            })
    }
}

impl App {
    /// The settings menu, in a window of its own, while it is open; the
    /// editor whose page shows drawn in it.
    pub(super) fn settings_window(&mut self, context: &egui::Context, glance: &Glance) {
        let showing = self.settings.outside();
        self.editors_shown(showing);
        if !self.settings.open {
            return;
        }
        if self.settings.take_raise() {
            context.send_viewport_cmd_to(viewport(), egui::ViewportCommand::Focus);
        }
        // What the editor showing draws from, read before the menu's view
        // holds the window's own.
        let (trigger_file, (hotbar_edited, macro_edited)) = self.editor_files(showing);
        let (bars, hotbar_seat, folder, macro_names) =
            self.hotbar_bars(context, hotbar_edited.as_ref());
        let (macro_defs, macro_seat) = self.macro_defs(context, macro_edited.as_ref());
        let gathered = self.gather();
        let (values, world) = (gathered.tried.values(), gathered.tried.world());
        // The hotbar editor's character, copied: no story is held while the
        // window is drawn, since a page clicked to is drawn in the same
        // frame and may read any story (the card editor's widgets do).
        let hotbar_tried = Tried::of(hotbar_seat.as_deref());
        let hotbar_world = hotbar_tried.world();
        let hotbar_view = hotbar_edited
            .as_ref()
            .map(|edited| crate::hotbar_editor::View {
                bars,
                macros: macro_names,
                character: edited.own_name(),
                world: hotbar_world.as_ref(),
                folder,
            });
        let macro_tried = Tried::of(macro_seat.as_deref());
        let macro_world = macro_tried.world();
        let macro_view = macro_edited
            .as_ref()
            .map(|edited| crate::macro_editor::View {
                macros: macro_defs,
                character: edited.own_name(),
                world: macro_world.as_ref(),
            });
        let none = crate::fonts::Names::default();
        let fonts = self.font_names.as_ref().unwrap_or(&none);
        let view = MenuView {
            roster: &glance.roster,
            pages: glance
                .settings
                .as_ref()
                .map(|(whose, pages)| (whose.as_str(), pages.as_slice())),
            said: glance.said.as_deref(),
            own: &gathered.own,
            keys: KeysView {
                bound: &gathered.bound,
                numpad_always: self.keys.numpad_always(),
                said: &gathered.keys_said,
                caught: self.caught_for_page.as_deref(),
                character: gathered.whose,
                chosen: gathered.chosen,
            },
            controller: crate::pad::ControllerView {
                file: &gathered.controller.0,
                beneath: gathered.whose.then_some(&gathered.controller.1),
                from: &gathered.controller.2,
                connected: self.pad.connected(),
                captured: gathered.captured,
                sticks: self.pad.stick_values(),
            },
            widgets: &gathered.widgets,
            values: &values,
            fonts,
            icons: &gathered.icons,
            live: crate::highlight_editor::when::Live {
                world: world.as_ref(),
                names: &gathered.tried.names,
            },
            perf: self.hub.perf,
            playing: gathered.playing,
        };
        let menu = &mut self.settings;
        let mut editors = Editors {
            triggers: &mut self.highlighter,
            themes: (&mut self.themer, &self.themes),
            hotbars: &mut self.hotbar_editor,
            macros: &mut self.macro_editor,
            cards: (&mut self.cards, &glance.seats),
            trigger_file: trigger_file.as_deref(),
            hotbar_view: hotbar_view.as_ref(),
            macro_view: macro_view.as_ref(),
            fonts,
            web_at: glance.web_at.as_ref(),
            asked: EditorsAsked::default(),
        };
        // What every pass asks, kept: a click is in the first pass alone.
        let mut asked = Vec::new();
        let closed = self.placements.show(
            context,
            SETTINGS,
            viewport(),
            ([1100.0, 760.0], format!("Settings — {TITLE}")),
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    asked.extend(menu.show(ui, &view, &mut |ui, page| editors.show(ui, page)));
                });
            },
        );
        let editors_asked = editors.asked;
        self.settings_done(closed, asked, editors_asked, (hotbar_edited, macro_edited));
    }

    /// What the editor showing draws from: the triggers, once read, while
    /// their page shows; the character the hotbar editor and the macro
    /// editor each work through, while its page shows; none for a page not
    /// showing.
    fn editor_files(
        &self,
        showing: Option<Outside>,
    ) -> (
        Option<Arc<hydra_ui::highlight::HighlightFile>>,
        (Shown, Shown),
    ) {
        let trigger_file =
            (showing == Some(Outside::Triggers)).then(|| self.sessions.highlights().file());
        let shown = |page| (showing == Some(page)).then(|| self.edited());
        (
            trigger_file,
            (shown(Outside::Hotbars), shown(Outside::Macros)),
        )
    }

    /// The Settings window drawn: closed, when `closed`; what the menu and
    /// the editors asked, done, the hotbar editor's through `hotbars` and
    /// the macro editor's through `macros`.
    fn settings_done(
        &mut self,
        closed: bool,
        asked: Vec<MenuAsked>,
        editors: EditorsAsked,
        (hotbars, macros): (Shown, Shown),
    ) {
        if closed {
            self.settings.open = false;
            // the statuses put on a puppet from its page come off with it
            for character in self.characters.values_mut() {
                character.play.forget_shown();
            }
        }
        for asked in asked {
            self.menu_asked(asked);
        }
        for ask in editors.triggers {
            self.highlight_asked(ask);
        }
        for ask in editors.themes {
            self.theme_asked(ask);
        }
        for ask in editors.hotbars {
            self.hotbar_asked(hotbars.as_ref(), ask);
        }
        for ask in editors.macros {
            self.macro_asked(macros.as_ref(), ask);
        }
    }

    /// What the menu draws from this frame that the window holds: Hydra's
    /// own page, the keys and the controller file of whoever is shown, the
    /// shown character's widget pages and its state, the icons folder.
    fn gather(&mut self) -> Gathered {
        let own = vec![
            self.own
                .page(&self.themes.names(), self.theme_problem.as_deref()),
        ];
        let whose = self.menu_whose();
        let controller = self.controller_files(whose.as_ref());
        let file = whose
            .as_ref()
            .map(|(game, name)| self.mine_path_of(game, name));
        self.load_mine(file.as_deref());
        let read = file.as_ref().and_then(|file| self.mine.get(file));
        let mine = read.map(|(mine, _)| mine);
        let mut bound = self.keys.rows(self.settings.keys_set(), mine);
        // A macro's key is on the page too, as `macro: <name>`, in the set
        // it names or every set, so a key two things claim is seen.
        if let Some((game, name)) = &whose
            && let Some(character) = self
                .characters
                .values()
                .find(|character| character.seat.game == *game && character.seat.name == *name)
        {
            let set = self.settings.keys_set();
            for made in &character.play.hotbars().macros.macros {
                if let Some(key) = &made.key
                    && made.set.is_none_or(|own| own == set)
                {
                    bound.push(crate::keys::KeyRow {
                        key: key.clone(),
                        does: Some(crate::keys::Macro::Run(made.name.clone())),
                        default: None,
                        from: Some(crate::keys::Whose::Character),
                        beneath: None,
                    });
                }
            }
        }
        let keys_said = match &whose {
            Some((_, name)) => self.keys_said(read, name),
            None => self.keys_said.clone(),
        };
        let chosen = mine.map_or(0, |mine| mine.chosen);
        let pictures = self.pictures();
        if self.font_names.is_none() {
            self.font_names = Some(self.fonts.names());
        }
        let icons = self.icon_folder(std::time::Instant::now());
        let shown = self
            .shown_play()
            .and_then(|session| self.characters.get(&session));
        let widgets = shown
            .map(|character| {
                let now = character
                    .seat
                    .snapshot()
                    .and_then(|snapshot| snapshot.state.game_time_now());
                character.play.widget_pages_at(&pictures, now)
            })
            .unwrap_or_default();
        Gathered {
            own,
            whose: whose.is_some(),
            bound,
            keys_said,
            chosen,
            controller,
            captured: self.pad_for_page.take(),
            widgets,
            playing: shown.is_some(),
            tried: Tried::of(shown.map(|character| &*character.seat)),
            icons,
        }
    }

    /// The editors open as their pages show: the theme editor's draft worn
    /// only while *Themes* shows, put off as the page is left or Settings
    /// closes.
    fn editors_shown(&mut self, showing: Option<Outside>) {
        let themes = showing == Some(Outside::Themes);
        if themes && !self.themer.open {
            self.open_theme_editor();
        }
        if !themes {
            self.themer.open = false;
            if self.preview.take().is_some() {
                self.worn = None;
            }
        }
        self.highlighter.open = showing == Some(Outside::Triggers);
        self.hotbar_editor.open = showing == Some(Outside::Hotbars);
        self.macro_editor.open = showing == Some(Outside::Macros);
        self.cards.editor.open = showing == Some(Outside::Cards);
    }

    /// What the Menu was asked for, done: from `seat`'s play window, its
    /// settings opened; from the hub, whoever's were shown.
    pub(super) fn menu_chosen(
        &mut self,
        choice: crate::main_menu::Choice,
        seat: Option<&crate::seat::Seat>,
    ) {
        use crate::main_menu::Choice;
        match (choice, seat) {
            (Choice::Settings(page), Some(seat)) => {
                let whose = format!("{}:{}", seat.game, seat.name);
                self.settings.open_at(Some(whose), page.map(Outside::id));
            }
            (Choice::Settings(Some(page)), None) => self.settings.open_page(page),
            (Choice::Settings(None), None) => self.settings.open_at(None, None),
            (Choice::Open(tool), _) => self.open_tool(tool),
            (Choice::Performance(on), _) => self.hub.perf = on,
        }
    }

    /// A window of its own a *Tools* entry asked for: the Map, the Survey,
    /// or the Log of the character the menu shows.
    fn open_tool(&mut self, tool: Tool) {
        match tool {
            Tool::Map => {
                self.explorer.open = true;
                self.mapped.wanted(&self.data);
            }
            Tool::Survey => self.surveyor.open = true,
            Tool::Log => {
                let seat = self
                    .shown_play()
                    .and_then(|session| self.characters.get(&session))
                    .map(|character| Arc::clone(&character.seat));
                if let Some(seat) = seat {
                    self.open_log(&seat);
                }
            }
            Tool::Reports => {
                let seat = self
                    .shown_play()
                    .and_then(|session| self.characters.get(&session))
                    .map(|character| Arc::clone(&character.seat));
                self.open_reports(seat.as_deref());
            }
        }
    }

    /// The icons folder as an icon's row offers it, its sheets the shown
    /// character's hotbars'; read again once a second at most, `now` being
    /// now, so a picture copied in is offered soon after.
    fn icon_folder(&mut self, now: std::time::Instant) -> crate::hotbar_editor::icon::Folder {
        let session = self.shown_play();
        self.icon_folder_of(session, now)
    }

    /// [`Self::icon_folder`], its sheets the hotbars' of `session`'s
    /// character: read again once a second, or when the character differs.
    pub(super) fn icon_folder_of(
        &mut self,
        session: Option<u32>,
        now: std::time::Instant,
    ) -> crate::hotbar_editor::icon::Folder {
        let fresh = self.icon_folder.as_ref().is_some_and(|(read, whose, _)| {
            *whose == session
                && now.saturating_duration_since(*read) < std::time::Duration::from_secs(1)
        });
        if !fresh {
            let folder = session
                .and_then(|session| self.characters.get(&session))
                .map(|character| {
                    let hotbars = character.play.hotbars();
                    crate::hotbar_editor::icon::Folder::read(
                        hotbars.icons_dir(),
                        hotbars.sheets.clone(),
                    )
                })
                .unwrap_or_default();
            self.icon_folder = Some((now, session, folder));
        }
        self.icon_folder
            .as_ref()
            .map(|(_, _, folder)| folder.clone())
            .unwrap_or_default()
    }

    /// Do what the menu asked: the binary's through it, the rest here,
    /// saying what was done.
    pub(super) fn menu_asked(&mut self, asked: MenuAsked) {
        let said = match asked {
            MenuAsked::Binary(request) => return self.sessions.ask(request, &self.runtime),
            MenuAsked::Open(tool) => return self.open_tool(tool),
            MenuAsked::Performance(on) => {
                self.hub.perf = on;
                return;
            }
            MenuAsked::Own { key, to } => {
                let said = self.own.change(&key, to.as_deref());
                // Worn again at the next frame, as the change says.
                self.worn = None;
                self.sessions.want_web(self.own.web());
                said
            }
            MenuAsked::Key { character, change } => {
                let mine = character
                    .as_deref()
                    .and_then(|character| character.split_once(':'))
                    .map(|(game, name)| (self.mine_path_of(game, name), name.to_owned()));
                self.key_change_for(mine.as_ref(), &change)
            }
            MenuAsked::Controller { character, asked } => match asked {
                crate::pad::PageAsked::Test(buzz) => {
                    self.pad.play(buzz, std::time::Instant::now());
                    return;
                }
                crate::pad::PageAsked::Change(change) => {
                    let own = character
                        .as_deref()
                        .and_then(|character| character.split_once(':'))
                        .map(|(game, name)| {
                            crate::pad::character_path(
                                &self.layouts,
                                hydra_net::instance(game),
                                name,
                            )
                        });
                    self.pad.change(&self.data, own.as_deref(), &change)
                }
            },
            MenuAsked::Widget { page, key, to } => self
                .shown_play()
                .and_then(|session| self.characters.get_mut(&session))
                .map_or_else(
                    || Err("That character has no window open to change.".to_owned()),
                    |character| character.play.widget_change(&page, &key, to.as_deref()),
                ),
        };
        self.settings.tell(said.unwrap_or_else(|why| why));
    }

    /// The controller file the *Controller* page shows for `whose`
    /// character, or every character's for none; every character's, beneath
    /// a character's; and where the file is.
    fn controller_files(
        &mut self,
        whose: Option<&(String, String)>,
    ) -> (
        crate::pad::ControllerFile,
        crate::pad::ControllerFile,
        String,
    ) {
        let (every, from_file) = self.pad.every_file();
        let every = every.clone();
        let file = self.data.join(crate::pad::FILE);
        let Some((game, name)) = whose else {
            let from = if from_file {
                format!("Every character's: {}", file.display())
            } else {
                format!("Hydra's own, until a change writes {}", file.display())
            };
            return (every.clone(), every, from);
        };
        let own = crate::pad::character_path(&self.layouts, hydra_net::instance(game), name);
        let from = format!("This character's own, over everyone's: {}", own.display());
        (self.pad.own_file(&own).clone(), every, from)
    }

    /// The game and name of the character the menu shows; `None` while it
    /// shows Hydra's own.
    pub(super) fn menu_whose(&self) -> Option<(String, String)> {
        let (game, name) = self.settings.character()?.split_once(':')?;
        Some((game.to_owned(), name.to_owned()))
    }

    /// The session of the character the menu shows, when it is seated.
    pub(super) fn shown_play(&self) -> Option<u32> {
        let (game, name) = self.menu_whose()?;
        self.characters
            .values()
            .find(|character| {
                character.seat.game.eq_ignore_ascii_case(&game)
                    && character.seat.name.eq_ignore_ascii_case(&name)
            })
            .map(|character| character.seat.id)
    }
}

/// What the menu draws from this frame that the window holds
/// (`App::gather`).
struct Gathered {
    /// Hydra's own *Window* page.
    own: Vec<hydra_ui::settings::Page>,
    /// A character is shown, not Hydra's own.
    whose: bool,
    /// The keys' rows, and what the keys files said.
    bound: Vec<crate::keys::KeyRow>,
    keys_said: Vec<String>,
    /// The macro set the character uses.
    chosen: u8,
    /// The controller file shown, everyone's beneath it, and where it is.
    controller: (
        crate::pad::ControllerFile,
        crate::pad::ControllerFile,
        String,
    ),
    /// A pad button caught for the *Controller* page.
    captured: Option<&'static str>,
    /// The shown character's widget pages, while its window is open.
    widgets: Vec<hydra_ui::settings::Page>,
    /// The shown character plays.
    playing: bool,
    /// Its state, as a condition's row tries it.
    tried: Tried,
    /// The icons folder an icon's row offers.
    icons: crate::hotbar_editor::icon::Folder,
}

/// What the editors asked as their pages were drawn, done once the window
/// is.
#[derive(Default)]
struct EditorsAsked {
    triggers: Vec<crate::highlight_editor::Asked>,
    themes: Vec<crate::theme_editor::Asked>,
    hotbars: Vec<crate::hotbar_editor::Asked>,
    macros: Vec<crate::macro_editor::Asked>,
}

/// The editors Settings draws on their pages, and what each draws from.
struct Editors<'a, 'w> {
    triggers: &'a mut crate::highlight_editor::Editor,
    themes: (
        &'a mut crate::theme_editor::Editor,
        &'a hydra_ui::theme::Themes,
    ),
    hotbars: &'a mut crate::hotbar_editor::Editor,
    macros: &'a mut crate::macro_editor::Editor,
    cards: (&'a mut crate::card::Cards, &'a [Arc<crate::seat::Seat>]),
    /// The triggers, once read, while their page shows.
    trigger_file: Option<&'a hydra_ui::highlight::HighlightFile>,
    /// What the hotbar editor draws over, while its page shows and a
    /// character it can work through plays.
    hotbar_view: Option<&'a crate::hotbar_editor::View<'a, 'w>>,
    /// What the macro editor draws over, while its page shows and a
    /// character it can work through plays.
    macro_view: Option<&'a crate::macro_editor::View<'a, 'w>>,
    fonts: &'a crate::fonts::Names,
    web_at: Option<&'a crate::WebAt>,
    asked: EditorsAsked,
}

impl Editors<'_, '_> {
    /// `page` drawn in `ui`.
    fn show(&mut self, ui: &mut egui::Ui, page: Outside) {
        match page {
            Outside::Triggers => {
                if let Some(file) = self.trigger_file {
                    self.asked.triggers.extend(self.triggers.show(ui, file));
                }
            }
            Outside::Themes => {
                let (editor, themes) = (&mut *self.themes.0, self.themes.1);
                self.asked
                    .themes
                    .extend(editor.show(ui, themes, self.fonts));
            }
            Outside::Hotbars => match self.hotbar_view {
                Some(view) => self.asked.hotbars.extend(self.hotbars.show(ui, view)),
                None => {
                    ui.weak(
                        "Hotbars are kept with a character: they are changed while it plays. \
                         Pick one that is playing, or start one.",
                    );
                }
            },
            Outside::Macros => match self.macro_view {
                Some(view) => self.asked.macros.extend(self.macros.show(ui, view)),
                None => {
                    ui.weak(
                        "Macros are kept with a character: they are changed while it plays. \
                         Pick one that is playing, or start one.",
                    );
                }
            },
            Outside::Cards => self.cards.0.edit(ui, self.cards.1),
            // The editors above scroll themselves; these two are scrolled
            // here, as the settings pages are.
            Outside::Packs => scrolled(ui, page, crate::theme_editor::packs::show),
            Outside::Web => scrolled(ui, page, |ui| match self.web_at {
                Some(at) => crate::hub::web_page(ui, at),
                None => {
                    ui.weak(
                        "The web page is not served: the Window page's Web page switch \
                         serves it.",
                    );
                }
            }),
        }
    }
}

/// `page` drawn by `draw` in a scroll area filling what Settings has left,
/// so a page taller than the window scrolls.
fn scrolled(ui: &mut egui::Ui, page: Outside, draw: impl FnOnce(&mut egui::Ui)) {
    egui::ScrollArea::vertical()
        .id_salt(("settings-outside", page.id()))
        .auto_shrink([false, false])
        .show(ui, draw);
}
