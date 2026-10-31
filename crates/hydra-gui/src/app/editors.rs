//! The Editors window, and what the window does with what it asks: each
//! editor drawn on its page -- Triggers, Streams, Themes, Hotbars, Macros,
//! Cards, Packs and Icons -- and the Keybinds and Controller pages, whose
//! changes are made through the keys' and the controller's files. Those
//! kept for a character work for the one the window's picker names.

use std::sync::Arc;

use super::settings::Tried;
use super::{App, TITLE};
use crate::editors_menu::{Editor, EditorsView};
use crate::keys::page::KeysView;
use crate::sessions::Glance;
use crate::settings_menu::MenuAsked;

/// The Editors window's key among the windows' places.
const EDITORS: &str = "editors";

/// The character an editor works through, while its page shows.
type Shown = Option<super::hotbars::Edited>;

impl App {
    /// Whose aliases the Aliases page works for: the character the picker
    /// names, by its key in the aliases file.
    fn alias_for(&self) -> Option<crate::alias_editor::For> {
        let (game, name) = self.editors.character()?.split_once(':')?;
        let instance = hydra_net::instance(game)?;
        Some(crate::alias_editor::For {
            key: hydra_session::alias::character(instance, name),
            name: name.to_owned(),
        })
    }

    /// The Editors window, while it is open; the editor showing drawn in it.
    pub(super) fn editors_window(&mut self, context: &egui::Context, glance: &Glance) {
        self.editors.take_asked(context);
        let showing = self.editors.showing();
        self.editors_shown(showing);
        if !self.editors.open {
            return;
        }
        if self.editors.take_raise() {
            context.send_viewport_cmd_to(
                crate::editors_menu::viewport(),
                egui::ViewportCommand::Focus,
            );
        }
        // What the editor showing draws from, read before the window's view
        // holds the window's own.
        let (trigger_file, (hotbar_edited, macro_edited)) = self.editor_files(showing);
        let (bars, hotbar_seat, folder, macro_file) =
            self.hotbar_bars(context, hotbar_edited.as_ref());
        let (defs, macro_seat, icons) = self.macro_defs(context, macro_edited.as_ref());
        let stream_rules =
            (showing == Some(Editor::Streams)).then(|| self.sessions.stream_rules().current());
        let keyed = self.editors_keys();
        // The hotbar editor's character, copied: no story is held while the
        // window is drawn, since a page clicked to is drawn in the same
        // frame and may read any story (the card editor's widgets do).
        let hotbar_tried = Tried::of(hotbar_seat.as_deref());
        let hotbar_world = hotbar_tried.world();
        let hotbar_view = hotbar_edited
            .as_ref()
            .map(|edited| crate::hotbar_editor::View {
                bars,
                macros: macro_file,
                character: edited.own_name(),
                world: hotbar_world.as_ref(),
                folder,
            });
        let macro_tried = Tried::of(macro_seat.as_deref());
        let macro_world = macro_tried.world();
        let macro_view = macro_edited
            .as_ref()
            .map(|edited| crate::macro_editor::View {
                macros: defs,
                character: edited.own_name(),
                world: macro_world.as_ref(),
                folder: icons,
            });
        if self.font_names.is_none() {
            self.font_names = Some(self.fonts.names());
        }
        let none = crate::fonts::Names::default();
        let fonts = self.font_names.as_ref().unwrap_or(&none);
        let view = EditorsView {
            roster: &glance.roster,
            keys: KeysView {
                bound: &keyed.bound,
                numpad_always: self.keys.numpad_always(),
                said: &keyed.said,
                caught: self.caught_for_page.as_deref(),
                character: keyed.whose,
                chosen: keyed.chosen,
            },
            controller: crate::pad::ControllerView {
                file: &keyed.controller.0,
                beneath: keyed.whose.then_some(&keyed.controller.1),
                from: &keyed.controller.2,
                connected: self.pad.connected(),
                captured: keyed.captured,
                sticks: self.pad.stick_values(),
            },
        };
        let alias_for = self.alias_for();
        let menu = &mut self.editors;
        let mut editors = Editors {
            triggers: &mut self.highlighter,
            streams: (
                &mut self.stream_editor,
                stream_rules
                    .as_deref()
                    .map(hydra_session::stream_rules::Compiled::rules),
            ),
            themes: (&mut self.themer, &self.themes),
            lookout: (&mut self.lookout_editor, &self.data),
            aliases: (&mut self.alias_editor, &self.data, alias_for.as_ref()),
            hotbars: &mut self.hotbar_editor,
            macros: &mut self.macro_editor,
            cards: (&mut self.cards, &glance.seats),
            trigger_file: trigger_file.as_deref(),
            hotbar_view: hotbar_view.as_ref(),
            macro_view: macro_view.as_ref(),
            fonts,
            asked: EditorsAsked::default(),
        };
        // What every pass asks, kept: a click is in the first pass alone.
        let mut asked = Vec::new();
        let closed = self.placements.show(
            context,
            EDITORS,
            crate::editors_menu::viewport(),
            ([1100.0, 760.0], format!("Editors — {TITLE}")),
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    asked.extend(menu.show(ui, &view, &mut |ui, editor| editors.show(ui, editor)));
                });
            },
        );
        let editors_asked = editors.asked;
        self.editors_done(closed, asked, editors_asked, (hotbar_edited, macro_edited));
    }

    /// What the editor showing draws from: the triggers, once read, while
    /// their page shows; the character the hotbar editor and the macro
    /// editor each work through, while its page shows, the hotbar editor's
    /// while the Icons page does too; none for a page not showing.
    fn editor_files(
        &self,
        showing: Option<Editor>,
    ) -> (
        Option<Arc<hydra_ui::highlight::HighlightFile>>,
        (Shown, Shown),
    ) {
        let trigger_file =
            (showing == Some(Editor::Triggers)).then(|| self.sessions.highlights().file());
        // The Icons page lists the icons folder and copies in through the
        // hotbars of whoever the window works for, as the hotbar editor does.
        let hotbars =
            matches!(showing, Some(Editor::Hotbars | Editor::Icons)).then(|| self.edited());
        let macros = (showing == Some(Editor::Macros)).then(|| self.edited());
        (trigger_file, (hotbars, macros))
    }

    /// The Editors window drawn: closed, when `closed`; what its pages and
    /// the editors asked, done, the hotbar editor's through `hotbars` and
    /// the macro editor's through `macros`.
    fn editors_done(
        &mut self,
        closed: bool,
        asked: Vec<MenuAsked>,
        editors: EditorsAsked,
        (hotbars, macros): (Shown, Shown),
    ) {
        if closed {
            self.editors.open = false;
        }
        for asked in asked {
            self.menu_asked(asked);
        }
        for ask in editors.triggers {
            self.highlight_asked(ask);
        }
        for ask in editors.streams {
            self.stream_asked(&ask);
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

    /// What the Keybinds and Controller pages draw from: the keys and the
    /// controller file of whoever the window works for, or every
    /// character's.
    fn editors_keys(&mut self) -> Keyed {
        let whose = self.editors_whose();
        let controller = self.controller_files(whose.as_ref());
        let file = whose
            .as_ref()
            .map(|(game, name)| self.mine_path_of(game, name));
        self.load_mine(file.as_deref());
        let read = file.as_ref().and_then(|file| self.mine.get(file));
        let mine = read.map(|(mine, _)| mine);
        let set = self.editors.keys_set();
        let mut bound = self.keys.rows(set, mine);
        // A macro's key is on the page too, as `macro: <name>`, in the set
        // it names or every set, so a key two things claim is seen.
        if let Some((game, name)) = &whose
            && let Some(character) = self
                .characters
                .values()
                .find(|character| character.seat.game == *game && character.seat.name == *name)
        {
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
        let said = match &whose {
            Some((_, name)) => self.keys_said(read, name),
            None => self.keys_said.clone(),
        };
        let chosen = mine.map_or(0, |mine| mine.chosen);
        Keyed {
            whose: whose.is_some(),
            bound,
            said,
            chosen,
            controller,
            captured: self.pad_for_page.take(),
        }
    }

    /// The controller file the Controller page shows for `whose`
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

    /// The editors open as their pages show: the theme editor's draft worn
    /// only while *Themes* shows, put off as the page is left or the window
    /// closes.
    fn editors_shown(&mut self, showing: Option<Editor>) {
        let themes = showing == Some(Editor::Themes);
        if themes && !self.themer.open {
            self.open_theme_editor();
        }
        if !themes {
            self.themer.open = false;
            if self.preview.take().is_some() {
                self.worn = None;
            }
        }
        self.highlighter.open = showing == Some(Editor::Triggers);
        self.hotbar_editor.open = showing == Some(Editor::Hotbars);
        self.macro_editor.open = showing == Some(Editor::Macros);
        self.cards.editor.open = showing == Some(Editor::Cards);
    }

    /// Do what the Streams page asked, and tell it what was done: at once
    /// to the rules every session sorts by, and to their file with the next
    /// batch of saves.
    fn stream_asked(&mut self, ask: &crate::stream_editor::Asked) {
        let made = ask.clone();
        let done = hydra_board::stream_rules::change(
            &self.data,
            &self.sessions.stream_rules(),
            move |rules| made.made(rules),
        );
        match done {
            Ok(said) => {
                self.stream_editor.done(ask);
                self.stream_editor.said(said);
            }
            Err(why) => self.stream_editor.said(why),
        }
    }

    /// A rule made from a line, brought to the Streams page to be looked
    /// over and saved, the Editors window opened at it.
    pub(super) fn bring_rule(&mut self, brought: crate::stream_editor::Brought) {
        self.stream_editor.brought(brought);
        self.editors.open(Editor::Streams);
    }

    /// The game and name of the character the Editors window works for;
    /// `None` while it works for every character.
    pub(super) fn editors_whose(&self) -> Option<(String, String)> {
        let (game, name) = self.editors.character()?.split_once(':')?;
        Some((game.to_owned(), name.to_owned()))
    }

    /// The session of the character the Editors window works for, when it
    /// is seated.
    pub(super) fn editors_play(&self) -> Option<u32> {
        let (game, name) = self.editors_whose()?;
        self.playing_as(&game, &name)
    }
}

/// What the Keybinds and Controller pages draw from this frame
/// (`App::editors_keys`).
struct Keyed {
    /// A character is worked for, not every character.
    whose: bool,
    /// The keys' rows, and what the keys files said.
    bound: Vec<crate::keys::KeyRow>,
    said: Vec<String>,
    /// The macro set the character uses.
    chosen: u8,
    /// The controller file shown, everyone's beneath it, and where it is.
    controller: (
        crate::pad::ControllerFile,
        crate::pad::ControllerFile,
        String,
    ),
    /// A pad button caught for the Controller page.
    captured: Option<&'static str>,
}

/// What the editors asked as their pages were drawn, done once the window
/// is.
#[derive(Default)]
struct EditorsAsked {
    triggers: Vec<crate::highlight_editor::Asked>,
    streams: Vec<crate::stream_editor::Asked>,
    themes: Vec<crate::theme_editor::Asked>,
    hotbars: Vec<crate::hotbar_editor::Asked>,
    macros: Vec<crate::macro_editor::Asked>,
}

/// The editors the window draws on their pages, and what each draws from.
struct Editors<'a, 'w> {
    triggers: &'a mut crate::highlight_editor::Editor,
    /// The stream rules' editor, and the rules while its page shows.
    streams: (
        &'a mut crate::stream_editor::Editor,
        Option<&'a hydra_session::stream_rules::Rules>,
    ),
    themes: (
        &'a mut crate::theme_editor::Editor,
        &'a hydra_ui::theme::Themes,
    ),
    hotbars: &'a mut crate::hotbar_editor::Editor,
    macros: &'a mut crate::macro_editor::Editor,
    cards: (&'a mut crate::card::Cards, &'a [Arc<crate::seat::Seat>]),
    /// The lookout's ignore list's page, and the data folder it is kept in.
    lookout: (
        &'a mut crate::lookout_editor::LookoutEditor,
        &'a std::path::Path,
    ),
    /// The Aliases page, the data folder, and whose character it works for.
    aliases: (
        &'a mut crate::alias_editor::AliasEditor,
        &'a std::path::Path,
        Option<&'a crate::alias_editor::For>,
    ),
    /// The triggers, once read, while their page shows.
    trigger_file: Option<&'a hydra_ui::highlight::HighlightFile>,
    /// What the hotbar editor draws over, while its page or the Icons page
    /// shows.
    hotbar_view: Option<&'a crate::hotbar_editor::View<'a, 'w>>,
    /// What the macro editor draws over, while its page shows.
    macro_view: Option<&'a crate::macro_editor::View<'a, 'w>>,
    fonts: &'a crate::fonts::Names,
    asked: EditorsAsked,
}

impl Editors<'_, '_> {
    /// `editor` drawn in `ui`; the Keybinds and Controller pages are the
    /// window's own.
    fn show(&mut self, ui: &mut egui::Ui, editor: Editor) {
        match editor {
            Editor::Triggers => {
                if let Some(file) = self.trigger_file {
                    self.asked.triggers.extend(self.triggers.show(ui, file));
                }
            }
            Editor::Streams => {
                if let (editor, Some(rules)) = (&mut *self.streams.0, self.streams.1) {
                    self.asked.streams.extend(editor.show(ui, rules));
                }
            }
            Editor::Themes => {
                let (editor, themes) = (&mut *self.themes.0, self.themes.1);
                self.asked
                    .themes
                    .extend(editor.show(ui, themes, self.fonts));
            }
            Editor::Hotbars => match self.hotbar_view {
                Some(view) => self.asked.hotbars.extend(self.hotbars.show(ui, view)),
                None => {
                    ui.weak("Hotbars are kept with a character: there is none to work through.");
                }
            },
            Editor::Macros => match self.macro_view {
                Some(view) => self.asked.macros.extend(self.macros.show(ui, view)),
                None => {
                    ui.weak("Macros are kept with a character: there is none to work through.");
                }
            },
            Editor::Cards => self.cards.0.edit(ui, self.cards.1),
            Editor::Lookout => {
                let (editor, data) = (&mut *self.lookout.0, self.lookout.1);
                editor.show(ui, data);
            }
            Editor::Aliases => {
                let (editor, data, whose) = (&mut *self.aliases.0, self.aliases.1, self.aliases.2);
                editor.show(ui, data, whose);
            }
            // The editors above scroll themselves; these are scrolled here,
            // as a settings page is.
            Editor::Packs => scrolled(ui, editor, crate::theme_editor::packs::show),
            Editor::Icons => {
                if let Some(view) = self.hotbar_view {
                    let hotbars = &mut *self.hotbars;
                    let asked = &mut self.asked.hotbars;
                    scrolled(ui, editor, |ui| {
                        asked.extend(hotbars.icons(ui, &view.folder));
                    });
                }
            }
            Editor::Keybinds | Editor::Controller => {}
        }
    }
}

/// `editor`'s page drawn by `draw` in a scroll area filling what the window
/// has left, so a page taller than the window scrolls.
fn scrolled(ui: &mut egui::Ui, editor: Editor, draw: impl FnOnce(&mut egui::Ui)) {
    egui::ScrollArea::vertical()
        .id_salt(("editors-page", editor.title()))
        .auto_shrink([false, false])
        .show(ui, draw);
}
