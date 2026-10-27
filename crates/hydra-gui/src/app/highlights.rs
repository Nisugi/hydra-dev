//! What the triggers' editor asks done, drawn on its page in Settings: at
//! once to the triggers every story looks through, and to the file with the
//! next batch of saves, held as `.trigger` holds it.

use super::App;
use crate::highlight_editor::Asked;

impl App {
    /// Do what the editor asked, and tell it what was done: to the
    /// triggers every story looks through at once, and to the file with
    /// the next batch of saves (`crate::store`), holding it as `.trigger`
    /// does.
    pub(super) fn highlight_asked(&mut self, asked: Asked) {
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
