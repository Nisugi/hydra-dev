//! The highlights editor's window, and what it asks done: each through the
//! one writer `.highlight` shares, read again at once so the list and every
//! character's story follow.

use hydra_ui::highlight::change;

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

    /// Do what the editor asked, and tell it what was done.
    fn highlight_asked(&mut self, asked: Asked) {
        let dir = self.data.clone();
        let done = match asked {
            Asked::Save { was, name, rule } => {
                change(&dir, |file| file.put(was.as_deref(), &name, *rule)).map(|()| {
                    self.highlighter.kept(&name);
                    format!("{name} saved.")
                })
            }
            Asked::Remove(name) => change(&dir, |file| file.remove(&name)).map(|name| {
                self.highlighter.removed(&name);
                format!("{name} taken away.")
            }),
            Asked::Switch(name, on) => change(&dir, |file| file.switch(&name, on)),
        };
        match done {
            Ok(said) => {
                self.highlighter.said(said);
                // Read at once, not within the second.
                self.highlights = crate::highlights::Watched::default();
            }
            Err(why) => self.highlighter.said(why),
        }
    }
}
