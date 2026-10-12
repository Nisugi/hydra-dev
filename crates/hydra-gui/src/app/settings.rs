//! The settings menu's window, and what the window does with what it asks:
//! a character's pages through the binary, Hydra's own and the keys here,
//! and a widget's page in its play window's layout.

use super::{App, TITLE};
use crate::keys::page::KeysView;
use crate::sessions::Glance;
use crate::settings_menu::{MenuAsked, MenuView};

/// The settings menu's key among the windows' places.
const SETTINGS: &str = "settings";

/// The settings menu's native window.
pub(super) fn viewport() -> egui::ViewportId {
    crate::settings_menu::viewport()
}

/// The character a custom indicator's rule is tried on as it is built, on
/// its page: its state, its flags and custom statuses, and its effects'
/// names to pick from.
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
    /// `character`'s, read now; nothing for none.
    fn of(character: Option<&super::Character>) -> Self {
        let Some(character) = character else {
            return Self::default();
        };
        let (flags, statuses) = {
            let story = character.seat.story();
            (story.flags.clone(), story.statuses.clone())
        };
        let snapshot = character.seat.snapshot();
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
    /// The settings menu, in a window of its own, while it is open.
    pub(super) fn settings_window(&mut self, context: &egui::Context, glance: &Glance) {
        if !self.settings.open {
            return;
        }
        let own = [self
            .own
            .page(&self.themes.names(), self.theme_problem.as_deref())];
        let whose = self.menu_whose();
        let (controller_file, every_controller, from) = self.controller_files(whose.as_ref());
        let file = whose
            .as_ref()
            .map(|(game, name)| self.mine_path_of(game, name));
        self.load_mine(file.as_deref());
        let read = file.as_ref().and_then(|file| self.mine.get(file));
        let mine = read.map(|(mine, _)| mine);
        let bound = self.keys.rows(self.settings.keys_set(), mine);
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
        let none = crate::fonts::Names::default();
        let fonts = self.font_names.as_ref().unwrap_or(&none);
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
        let tried = Tried::of(shown);
        let (values, world) = (tried.values(), tried.world());
        let beneath = whose.is_some().then_some(&every_controller);
        let captured = self.pad_for_page.take();
        let view = MenuView {
            roster: &glance.roster,
            pages: glance
                .settings
                .as_ref()
                .map(|(whose, pages)| (whose.as_str(), pages.as_slice())),
            said: glance.said.as_deref(),
            own: &own,
            keys: KeysView {
                bound: &bound,
                numpad_always: self.keys.numpad_always(),
                said: &keys_said,
                caught: self.caught_for_page.as_deref(),
                character: whose.is_some(),
                chosen,
            },
            controller: crate::pad::ControllerView {
                file: &controller_file,
                beneath,
                from: &from,
                connected: self.pad.connected(),
                captured,
                sticks: self.pad.stick_values(),
            },
            widgets: &widgets,
            values: &values,
            fonts,
            icons: &icons,
            live: crate::highlight_editor::when::Live {
                world: world.as_ref(),
                names: &tried.names,
            },
        };
        let menu = &mut self.settings;
        // What every pass asks, kept: a click is in the first pass alone.
        let mut asked = Vec::new();
        let closed = self.placements.show(
            context,
            SETTINGS,
            viewport(),
            ([760.0, 560.0], format!("Settings — {TITLE}")),
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| asked.extend(menu.show(ui, &view)));
            },
        );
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

    /// The icons folder as an icon's row offers it, its sheets the shown
    /// character's hotbars'; read again once a second at most, `now` being
    /// now, so a picture copied in is offered soon after.
    fn icon_folder(&mut self, now: std::time::Instant) -> crate::hotbar_editor::icon::Folder {
        let fresh = self.icon_folder.as_ref().is_some_and(|(read, _)| {
            now.saturating_duration_since(*read) < std::time::Duration::from_secs(1)
        });
        if !fresh {
            let folder = self
                .shown_play()
                .and_then(|session| self.characters.get(&session))
                .map(|character| {
                    let hotbars = character.play.hotbars();
                    crate::hotbar_editor::icon::Folder::read(
                        hotbars.icons_dir(),
                        hotbars.sheets.clone(),
                    )
                })
                .unwrap_or_default();
            self.icon_folder = Some((now, folder));
        }
        self.icon_folder
            .as_ref()
            .map(|(_, folder)| folder.clone())
            .unwrap_or_default()
    }

    /// Do what the menu asked: the binary's through it, the rest here,
    /// saying what was done.
    pub(super) fn menu_asked(&mut self, asked: MenuAsked) {
        let said = match asked {
            MenuAsked::Binary(request) => return self.sessions.ask(request, &self.runtime),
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
    fn menu_whose(&self) -> Option<(String, String)> {
        let (game, name) = self.settings.character()?.split_once(':')?;
        Some((game.to_owned(), name.to_owned()))
    }

    /// The session of the character the menu shows, when it is seated.
    fn shown_play(&self) -> Option<u32> {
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
