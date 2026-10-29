//! The Editors window: every editor Hydra has, each a page of one window of
//! its own -- Keybinds, Macros, Aliases, Hotbars, Themes, Triggers,
//! Streams, Lookout, Controller, Packs, Icons and Cards -- picked down its
//! side.
//!
//! Settings chooses how things behave; an editor makes things: keys, bars,
//! macros, themes, triggers, stream rules, cards. Keybinds, Macros, Hotbars and the
//! Controller are kept for every character and for each one over that, so
//! those pages work *for* the character the window's picker names, or for
//! every character; the rest are Hydra's, whoever is picked. The window
//! draws the editors it holds itself (`app/editors.rs`); the Keybinds and
//! Controller pages are drawn here.

use hydra_ui::RosterCard;

use crate::keys::page::{KeysPage, KeysView};
use crate::settings_menu::{MenuAsked, roster_name};

/// The Editors window's native window.
pub(crate) fn viewport() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("editors")
}

/// One editor: a page of the Editors window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Editor {
    /// The keys and what each does.
    #[default]
    Keybinds,
    /// Chains of commands with the logic.
    Macros,
    /// Bars of buttons.
    Hotbars,
    /// Themes: their colours and their shape.
    Themes,
    /// What the game says, coloured, hidden or answered.
    Triggers,
    /// Which stream a line goes to: the stream rules.
    Streams,
    /// The lines the lookout leaves out.
    Lookout,
    /// The game controller's buttons.
    Controller,
    /// Pictures to fetch from the studio's catalogue.
    Packs,
    /// The icons folder: sheets and pictures for buttons and indicators.
    Icons,
    /// What every character's card on the hub shows.
    Cards,
    /// Words typed in place of commands.
    Aliases,
}

impl Editor {
    /// Every editor, in the side list's order.
    pub(crate) const ALL: [Editor; 12] = [
        Editor::Keybinds,
        Editor::Macros,
        Editor::Aliases,
        Editor::Hotbars,
        Editor::Themes,
        Editor::Triggers,
        Editor::Streams,
        Editor::Lookout,
        Editor::Controller,
        Editor::Packs,
        Editor::Icons,
        Editor::Cards,
    ];

    /// What it is called.
    pub(crate) const fn title(self) -> &'static str {
        match self {
            Editor::Keybinds => "Keybinds",
            Editor::Macros => "Macros",
            Editor::Aliases => "Aliases",
            Editor::Hotbars => "Hotbars",
            Editor::Themes => "Themes",
            Editor::Triggers => "Triggers",
            Editor::Streams => "Streams",
            Editor::Lookout => "Lookout",
            Editor::Controller => "Controller",
            Editor::Packs => "Packs",
            Editor::Icons => "Icons",
            Editor::Cards => "Cards",
        }
    }

    /// A line of what it makes, as a menu's hover says it.
    pub(crate) const fn hover(self) -> &'static str {
        match self {
            Editor::Keybinds => "The keys, and what each one does",
            Editor::Macros => "Chains of commands with the logic, each a key, a word and a button",
            Editor::Aliases => {
                "Words typed in place of commands, with waits and the words typed after"
            }
            Editor::Hotbars => "Your own bars of buttons, restyled by the character's state",
            Editor::Themes => "Make a theme: its colours and its shape",
            Editor::Triggers => {
                "What the game says, coloured, hidden or answered: a sound, a banner, a timer, \
                 a command sent"
            }
            Editor::Streams => {
                "Which stream a line goes to: a line the game misfiles, and streams of your own"
            }
            Editor::Lookout => "The lines the lookout leaves out: the ones it never shows",
            Editor::Controller => "The game controller's buttons, and what each one does",
            Editor::Packs => "Pictures to fetch: frames, the Injuries doll, compasses",
            Editor::Icons => "Sheets and pictures for hotbar buttons and indicators",
            Editor::Cards => "What every character's card on the hub shows, and how it is laid out",
        }
    }

    /// Whether it is kept for every character and for each one over that,
    /// so it works for the character the window's picker names.
    pub(crate) const fn for_a_character(self) -> bool {
        matches!(
            self,
            Editor::Keybinds
                | Editor::Macros
                | Editor::Aliases
                | Editor::Hotbars
                | Editor::Controller
        )
    }
}

/// Where egui keeps an editor asked for with [`ask_editor`].
fn asked_id() -> egui::Id {
    egui::Id::new("editors-asked")
}

/// Ask the Editors window to show `editor` from its next frame on: from
/// within another editor's drawing, which cannot reach the window.
pub(crate) fn ask_editor(ctx: &egui::Context, editor: Editor) {
    ctx.data_mut(|data| data.insert_temp(asked_id(), editor));
    ctx.request_repaint();
}

/// What the Editors window draws from this frame.
#[derive(Clone, Copy)]
pub(crate) struct EditorsView<'a> {
    /// Every character on the roster, for the picker.
    pub(crate) roster: &'a [RosterCard],
    /// The keybinds, for the Keybinds page.
    pub(crate) keys: KeysView<'a>,
    /// The controller file, for the Controller page.
    pub(crate) controller: crate::pad::ControllerView<'a>,
}

/// The Editors window's state, which outlives a frame.
#[derive(Debug, Default)]
pub(crate) struct EditorsMenu {
    /// Whether its window is open.
    pub(crate) open: bool,
    /// Its window is to be brought to the front, as it was opened.
    raise: bool,
    /// The editor showing.
    showing: Editor,
    /// Whom the editors kept for a character work for, as the roster names
    /// them: `GAME:Name`; `None` for every character.
    character: Option<String>,
    /// What the window last said: what a change did, or why it was refused.
    note: Option<String>,
    /// The Keybinds page.
    keys: KeysPage,
    /// The Controller page.
    controller: crate::pad::ControllerPage,
}

impl EditorsMenu {
    /// Open at `editor`, working for `character` (`GAME:Name`), or for every
    /// character.
    pub(crate) fn open_at(&mut self, character: Option<String>, editor: Editor) {
        if self.character != character {
            self.note = None;
        }
        self.character = character;
        self.open(editor);
    }

    /// Open at `editor`, for whomever it worked for.
    pub(crate) fn open(&mut self, editor: Editor) {
        self.open = true;
        self.raise = true;
        self.showing = editor;
    }

    /// Whether its window is to be brought to the front: once, as it was
    /// opened.
    pub(crate) fn take_raise(&mut self) -> bool {
        std::mem::take(&mut self.raise)
    }

    /// The editor asked for with [`ask_editor`] shown, if one was.
    pub(crate) fn take_asked(&mut self, ctx: &egui::Context) {
        if let Some(editor) = ctx.data_mut(|data| data.remove_temp::<Editor>(asked_id())) {
            self.showing = editor;
        }
    }

    /// The editor showing, while the window is open.
    pub(crate) fn showing(&self) -> Option<Editor> {
        self.open.then_some(self.showing)
    }

    /// Whom the editors kept for a character work for, as the roster names
    /// them; `None` for every character.
    pub(crate) fn character(&self) -> Option<&str> {
        self.character.as_deref()
    }

    /// Whether the Keybinds page waits for a key: the window then hands it
    /// every key the fork catches.
    pub(crate) fn waiting_for_key(&self) -> bool {
        self.showing() == Some(Editor::Keybinds) && self.keys.waiting()
    }

    /// Whether the Controller page waits for a button pressed on the pad.
    pub(crate) fn waiting_for_button(&self) -> bool {
        self.showing() == Some(Editor::Controller) && self.controller.waiting()
    }

    /// The macro set the Keybinds page shows.
    pub(crate) fn keys_set(&self) -> u8 {
        self.keys.set()
    }

    /// Say `said` at the top of the page.
    pub(crate) fn tell(&mut self, said: String) {
        self.note = Some(said);
    }

    /// Draw the window over `view`: the editors as tabs along the top,
    /// whom a character's editor works for at the row's end, and under them
    /// the one showing, the Keybinds and Controller pages here and the rest by
    /// `outside`. What the Keybinds or Controller page asked, when either
    /// did.
    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        view: &EditorsView<'_>,
        outside: &mut dyn FnMut(&mut egui::Ui, Editor),
    ) -> Option<MenuAsked> {
        let mut asked = None;
        // The editors along the top, so a page's own list and form below
        // have the window's whole width.
        // One row that wraps when the window is too narrow for it.
        ui.horizontal_wrapped(|ui| {
            self.tabs(ui);
            if self.showing.for_a_character() {
                ui.add_space(24.0);
                self.picker(ui, view.roster);
            }
        });
        ui.separator();
        if let Some(said) = &self.note {
            ui.weak(said);
        }
        let character = self.character.clone();
        match self.showing {
            Editor::Keybinds => {
                // Over the page, which scrolls in all the height
                // there is.
                if ui
                    .button("Read the keybinds again")
                    .on_hover_text("The keybinds files, changed outside Hydra, read again")
                    .clicked()
                {
                    asked = Some(MenuAsked::ReloadKeys);
                }
                let changed = self.keys.show(ui, &view.keys, &mut self.note);
                if let Some(change) = changed {
                    asked = Some(MenuAsked::Key { character, change });
                }
            }
            Editor::Controller => {
                asked =
                    self.controller
                        .show(ui, &view.controller)
                        .map(|now| MenuAsked::Controller {
                            character,
                            asked: now,
                        });
            }
            editor => outside(ui, editor),
        }
        asked
    }

    /// The editors as tabs in a row, the one showing marked.
    fn tabs(&mut self, ui: &mut egui::Ui) {
        for editor in Editor::ALL {
            if ui
                .selectable_label(self.showing == editor, editor.title())
                .on_hover_text(editor.hover())
                .clicked()
            {
                self.showing = editor;
            }
        }
    }

    /// Whom an editor kept for a character works for: every character, or
    /// one of the roster's.
    fn picker(&mut self, ui: &mut egui::Ui, roster: &[RosterCard]) {
        let called = |name: Option<&str>| {
            let Some(name) = name else {
                return "Every character".to_owned();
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
        };
        ui.horizontal(|ui| {
            let label = ui.label("For");
            let before = self.character.clone();
            egui::ComboBox::from_id_salt("editors-character")
                .selected_text(called(self.character.as_deref()))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.character, None, called(None));
                    for card in roster {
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
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An editor asked for from within another's drawing -- the Icons page,
    /// from an icon's row -- shows from the window's next frame, once.
    #[test]
    fn an_editor_asked_for_from_another_shows_next() {
        let ctx = egui::Context::default();
        let mut menu = EditorsMenu::default();
        menu.open(Editor::Hotbars);
        menu.take_asked(&ctx);
        assert_eq!(menu.showing(), Some(Editor::Hotbars), "none asked");
        ask_editor(&ctx, Editor::Icons);
        menu.take_asked(&ctx);
        assert_eq!(menu.showing(), Some(Editor::Icons));
        menu.open(Editor::Packs);
        menu.take_asked(&ctx);
        assert_eq!(menu.showing(), Some(Editor::Packs), "taken once");
    }

    /// Opened for a character, the window keeps it for the editors kept
    /// for one; opened again at another editor it still works for it; and
    /// shut, nothing shows.
    #[test]
    fn the_window_works_for_the_character_it_was_opened_for() {
        let mut menu = EditorsMenu::default();
        assert_eq!(menu.showing(), None, "shut");
        menu.open_at(Some("GS3:Ashryn".to_owned()), Editor::Macros);
        assert_eq!(menu.character(), Some("GS3:Ashryn"));
        assert!(menu.take_raise());
        assert!(!menu.take_raise(), "once");
        menu.open(Editor::Themes);
        assert_eq!(menu.character(), Some("GS3:Ashryn"));
        assert_eq!(menu.showing(), Some(Editor::Themes));
        assert!(Editor::Macros.for_a_character());
        assert!(!Editor::Themes.for_a_character());
    }
}
