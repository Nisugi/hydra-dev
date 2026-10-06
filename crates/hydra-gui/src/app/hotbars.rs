//! The hotbar editor's window, over the hotbars of the character whose
//! window has the keyboard (or the first there is), and what it asks done:
//! through that character's hotbars, which every other character reads
//! again within a second.

use std::sync::Arc;

use hydra_ui::hotbar::Bar;

use super::{App, TITLE};
use crate::hotbar_editor::{Asked, Folder, View};

/// The editor's key among the windows' places.
const HOTBARS: &str = "hotbars";

impl App {
    /// The character the editor works on: the one whose window has the
    /// keyboard, or the first.
    fn hotbar_session(&self) -> Option<u32> {
        self.focused
            .as_ref()
            .map(|(session, _)| *session)
            .filter(|session| self.characters.contains_key(session))
            .or_else(|| self.characters.keys().next().copied())
    }

    /// The hotbar editor, in a window of its own, while it is open.
    pub(super) fn hotbar_window(&mut self, context: &egui::Context) {
        if !self.hotbar_editor.open {
            return;
        }
        let session = self.hotbar_session();
        let (bars, seat, folder) =
            match session.and_then(|session| self.characters.get_mut(&session)) {
                Some(character) => {
                    let hotbars = character.play.hotbars_mut();
                    hotbars.fresh(Some(context));
                    let bars: Vec<(Bar, bool)> = hotbars
                        .file
                        .bars
                        .iter()
                        .map(|bar| (bar.clone(), hotbars.is_own(&bar.name)))
                        .collect();
                    let folder = Folder::read(hotbars.icons_dir(), hotbars.sheets.clone());
                    (bars, Some(Arc::clone(&character.seat)), folder)
                }
                None => (Vec::new(), None, Folder::default()),
            };
        let story = seat.as_ref().map(|seat| seat.story());
        let world = story.as_ref().and_then(|story| story.world());
        let view = View {
            bars,
            character: seat.as_ref().map(|seat| seat.name.as_str()),
            world: world.as_ref(),
            folder,
        };
        let editor = &mut self.hotbar_editor;
        let mut asked = Vec::new();
        let closed = self.placements.show(
            context,
            HOTBARS,
            egui::ViewportId::from_hash_of(HOTBARS),
            ([980.0, 720.0], format!("Hotbars — {TITLE}")),
            |ui| asked.extend(editor.show(ui, &view)),
        );
        drop(story);
        if closed {
            self.hotbar_editor.open = false;
        }
        for ask in asked {
            self.hotbar_asked(session, ask);
        }
    }

    /// Do what the editor asked, on `session`'s hotbars, and tell it what
    /// was done.
    fn hotbar_asked(&mut self, session: Option<u32>, asked: Asked) {
        let Some(character) = session.and_then(|session| self.characters.get_mut(&session)) else {
            self.hotbar_editor
                .said("Hotbars are kept with a character: start one first.".to_owned());
            return;
        };
        let hotbars = character.play.hotbars_mut();
        match asked {
            Asked::Save { bar, own, was } => {
                let was = was.as_ref().map(|(name, own)| (name.as_str(), *own));
                match hotbars.save_bar(&bar, own, was) {
                    Ok(()) => {
                        self.hotbar_editor.kept();
                        self.hotbar_editor.said(format!("{} saved.", bar.name));
                    }
                    Err(why) => self.hotbar_editor.said(format!("Not saved: {why}")),
                }
            }
            Asked::CopyIn(adding) => {
                let sheet = adding.sheet.trim();
                let sheet = (!sheet.is_empty()).then_some((sheet, adding.cell));
                match hotbars.copy_in(std::path::Path::new(adding.file.trim()), sheet) {
                    Ok(done) => {
                        self.hotbar_editor.copied();
                        self.hotbar_editor.said(done);
                    }
                    Err(why) => self.hotbar_editor.said(format!("Not copied in: {why}")),
                }
            }
            Asked::Remove { name, own } => match hotbars.remove_bar(&name, own) {
                Ok(()) => {
                    self.hotbar_editor.removed();
                    self.hotbar_editor.said(format!("{name} taken away."));
                }
                Err(why) => self.hotbar_editor.said(format!("Not taken away: {why}")),
            },
        }
    }

    /// `.hotbars`: the editor opened; `.hotbars reload`, every character's
    /// hotbars read again now.
    pub(super) fn hotbars_command(&mut self, rest: &str) -> Vec<String> {
        if rest.eq_ignore_ascii_case("reload") {
            for character in self.characters.values_mut() {
                character.play.hotbars_mut().reload();
            }
            return vec!["The hotbars files are read again.".to_owned()];
        }
        self.hotbar_editor.open = true;
        vec!["The hotbar editor is open.".to_owned()]
    }
}
