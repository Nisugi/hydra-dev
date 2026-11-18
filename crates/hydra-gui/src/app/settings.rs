//! The settings menu's window, and what the window does with what it asks:
//! a character's pages through the binary, Hydra's own here, and a widget's
//! page in its play window's layout; the web page's address is a page
//! drawn in it. The keys' and the controller's changes, asked by the
//! Editors window (`editors.rs`), are made here too.

use std::sync::Arc;

use super::{App, TITLE};
use crate::sessions::Glance;
use crate::settings_menu::{MenuAsked, MenuView, Tool};

/// The settings menu's key among the windows' places.
const SETTINGS: &str = "settings";

/// The settings menu's native window.
pub(super) fn viewport() -> egui::ViewportId {
    crate::settings_menu::viewport()
}

/// The character a custom indicator's rule is tried on as it is built, on
/// its page, and a hotbar button's look in the hotbar editor: its state,
/// its flags and custom statuses, and its effects' names to pick from.
#[derive(Default)]
pub(super) struct Tried {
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
    pub(super) fn of(seat: Option<&crate::seat::Seat>) -> Self {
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
    pub(super) fn world(&self) -> Option<hydra_ui::condition::World<'_>> {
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
    /// The settings menu, in a window of its own, while it is open.
    pub(super) fn settings_window(&mut self, context: &egui::Context, glance: &Glance) {
        if !self.settings.open {
            return;
        }
        if self.settings.take_raise() {
            context.send_viewport_cmd_to(viewport(), egui::ViewportCommand::Focus);
        }
        let gathered = self.gather();
        let (values, world) = (gathered.tried.values(), gathered.tried.world());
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
            widgets: &gathered.widgets,
            shelves: &gathered.shelves,
            values: &values,
            fonts,
            icons: &gathered.icons,
            live: crate::highlight_editor::when::Live {
                world: world.as_ref(),
                names: &gathered.tried.names,
            },
        };
        let menu = &mut self.settings;
        // What every pass asks, kept: a click is in the first pass alone.
        let mut asked = Vec::new();
        let closed = self.placements.show(
            context,
            SETTINGS,
            viewport(),
            ([1100.0, 760.0], format!("Settings — {TITLE}")),
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    asked.extend(menu.show(ui, &view));
                });
            },
        );
        self.settings_done(closed, asked);
    }

    /// The Settings window drawn: closed, when `closed`; what the menu
    /// asked, done.
    fn settings_done(&mut self, closed: bool, asked: Vec<MenuAsked>) {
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
    }

    /// What the menu draws from this frame that the window holds: Hydra's
    /// own page, the shown character's widget pages and its state, the
    /// icons folder.
    fn gather(&mut self) -> Gathered {
        let mut own = self
            .sessions
            .own()
            .pages(&self.themes.names(), self.theme_problem.as_deref());
        hydra_board::lookout::with_trigger_row(&mut own, &self.sessions.highlights());
        let pictures = self.pictures();
        // Asked each frame until the computer's fonts are read, which no
        // frame waits for; kept once they are.
        if self.font_names.as_ref().is_none_or(|names| !names.complete) {
            self.font_names = Some(self.fonts.names());
        }
        let icons = self.icon_folder(std::time::Instant::now());
        let shown = self
            .shown_play()
            .and_then(|session| self.characters.get(&session));
        let widgets = shown
            .map(|character| {
                let snapshot = character.seat.snapshot();
                let state = snapshot.as_deref().map(|snapshot| &snapshot.state);
                let now = state.and_then(hydra_model::GameState::game_time_now);
                character.play.widget_pages_at(&pictures, now, state)
            })
            .unwrap_or_default();
        let shelves = shown
            .map(|character| character.play.widget_shelves())
            .unwrap_or_default();
        Gathered {
            own,
            widgets,
            shelves,
            tried: Tried::of(shown.map(|character| &*character.seat)),
            icons,
        }
    }

    /// What the Menu was asked for, done: from `seat`'s play window, its
    /// settings opened, or an editor working for its character; from the
    /// hub, whoever's were shown, or for whomever it worked for.
    pub(super) fn menu_chosen(
        &mut self,
        choice: crate::main_menu::Choice,
        seat: Option<&crate::seat::Seat>,
    ) {
        use crate::main_menu::Choice;
        match (choice, seat) {
            (Choice::Settings, Some(seat)) => {
                let whose = format!("{}:{}", seat.game, seat.name);
                self.settings.open_at(Some(whose), None);
            }
            (Choice::Settings, None) => self.settings.open_at(None, None),
            (Choice::Pair, _) => self.pairing.open(),
            (Choice::Editor(editor), Some(seat)) => {
                let whose = format!("{}:{}", seat.game, seat.name);
                self.editors.open_at(Some(whose), editor);
            }
            (Choice::Editor(editor), None) => self.editors.open(editor),
            // From a play window, its own character's.
            (Choice::Open(Tool::Log), Some(seat)) => self.open_log(seat),
            (Choice::Open(Tool::Reports), Some(seat)) => self.open_reports(Some(seat)),
            (Choice::Open(tool), _) => self.open_tool(tool),
            // A play window's own, done by the window.
            (Choice::Layout(_), _) => {}
            (Choice::Performance(on), _) => self.hub.perf = on,
            // Done by the next frame, as the tray's and `.windows here` are.
            (Choice::Gather, _) => {
                let _ = self.sessions.wake().gather();
            }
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
            let playing = session
                .and_then(|session| self.characters.get(&session))
                .map(|character| {
                    let hotbars = character.play.hotbars();
                    crate::hotbar_editor::icon::Folder::read(
                        hotbars.icons_dir(),
                        hotbars.sheets.clone(),
                    )
                });
            // Not playing: the folder is everyone's, read through the
            // hotbars of whoever is shown, as the Icons page copies in.
            let folder = playing.unwrap_or_else(|| {
                let edited = self.edited();
                let hotbars = self.hotbars_of(&edited);
                hotbars.fresh(None);
                crate::hotbar_editor::icon::Folder::read(
                    hotbars.icons_dir(),
                    hotbars.sheets.clone(),
                )
            });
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
            MenuAsked::EditTheme(name) => {
                let name = if name.is_empty() {
                    self.sessions.own().theme().to_owned()
                } else {
                    name
                };
                self.edit_theme(&name);
                return;
            }
            MenuAsked::ReloadKeys => {
                self.read_keys();
                self.editors
                    .tell("The keybinds files are read again.".to_owned());
                return;
            }
            // The lookout's trigger is the highlights', which the window
            // holds.
            MenuAsked::Own { key, to } if key == hydra_board::lookout::TRIGGER_KEY => {
                hydra_board::lookout::set_trigger(
                    &self.data,
                    &self.sessions.highlights(),
                    to.as_deref() == Some("on"),
                )
            }
            MenuAsked::Own { key, to } => {
                let said = self.sessions.own().change(&key, to.as_deref());
                // Worn again at the next frame, as the change says.
                self.worn = None;
                let web = self.sessions.own().web();
                self.sessions.want_web(web);
                said
            }
            // The keys' and the controller's pages are the Editors
            // window's: it says what was done.
            MenuAsked::Key { character, change } => {
                let mine = character
                    .as_deref()
                    .and_then(|character| character.split_once(':'))
                    .map(|(game, name)| (self.mine_path_of(game, name), name.to_owned()));
                let said = self.key_change_for(mine.as_ref(), &change);
                self.editors.tell(said.unwrap_or_else(|why| why));
                return;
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
                    let said = self.pad.change(&self.data, own.as_deref(), &change);
                    self.editors.tell(said.unwrap_or_else(|why| why));
                    return;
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

    /// The game and name of the character the menu shows; `None` while it
    /// shows Hydra's own.
    pub(super) fn menu_whose(&self) -> Option<(String, String)> {
        let (game, name) = self.settings.character()?.split_once(':')?;
        Some((game.to_owned(), name.to_owned()))
    }

    /// The session of the character the menu shows, when it is seated.
    pub(super) fn shown_play(&self) -> Option<u32> {
        let (game, name) = self.menu_whose()?;
        self.playing_as(&game, &name)
    }

    /// The session of `game`'s character `name`, when it is seated.
    pub(super) fn playing_as(&self, game: &str, name: &str) -> Option<u32> {
        self.characters
            .values()
            .find(|character| {
                character.seat.game.eq_ignore_ascii_case(game)
                    && character.seat.name.eq_ignore_ascii_case(name)
            })
            .map(|character| character.seat.id)
    }
}

/// What the menu draws from this frame that the window holds
/// (`App::gather`).
struct Gathered {
    /// Hydra's own pages: *General* and *Hub*.
    own: Vec<hydra_ui::settings::Page>,
    /// The shown character's widget pages, while its window is open.
    widgets: Vec<hydra_ui::settings::Page>,
    /// Where each stands in the list.
    shelves: Vec<crate::play::Shelved>,
    /// Its state, as a condition's row tries it.
    tried: Tried,
    /// The icons folder an icon's row offers.
    icons: crate::hotbar_editor::icon::Folder,
}
