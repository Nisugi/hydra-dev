//! The highlights editor's window, and what it asks done: at once to the
//! highlights every story looks through, and to the file with the next
//! batch of saves, held as `.highlight` holds it.

use super::{App, TITLE};
use crate::highlight_editor::Asked;

/// The editor's key among the windows' places.
const HIGHLIGHTS: &str = "highlights";

impl App {
    /// The highlights editor, in a window of its own, while it is open.
    pub(super) fn highlight_window(&mut self, context: &egui::Context) {
        if !self.highlighter.open {
            return;
        }
        let file = self.sessions.highlights().file();
        let editor = &mut self.highlighter;
        let mut asked = Vec::new();
        let closed = self.placements.show(
            context,
            HIGHLIGHTS,
            egui::ViewportId::from_hash_of(HIGHLIGHTS),
            ([1000.0, 680.0], format!("Highlights — {TITLE}")),
            |ui| asked.extend(editor.show(ui, &file)),
        );
        if closed {
            self.highlighter.open = false;
        }
        for ask in asked {
            self.highlight_asked(ask);
        }
    }

    /// Do what the editor asked, and tell it what was done: to the
    /// highlights every story looks through at once, and to the file with
    /// the next batch of saves (`crate::store`), holding it as `.highlight`
    /// does.
    fn highlight_asked(&mut self, asked: Asked) {
        let (kept, removed) = match &asked {
            Asked::Save { name, .. } => (Some(name.clone()), None),
            Asked::Remove(name) => (None, Some(name.clone())),
            Asked::Switch(..) => (None, None),
        };
        let done = self
            .sessions
            .highlights()
            .change(&self.data, move |file| asked.made(file));
        match done {
            Ok(said) => {
                if let Some(name) = &kept {
                    self.highlighter.kept(name);
                }
                if let Some(name) = &removed {
                    self.highlighter.removed(name);
                }
                self.highlighter.said(said);
            }
            Err(why) => self.highlighter.said(why),
        }
    }
}
