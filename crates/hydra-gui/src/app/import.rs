//! `.keys import`: a Wrayth key set into this character's keys, or every
//! character's. Typed in a play window and done there, since the keys are
//! the window's; answered in the story, as a command is.
//!
//! Blueprint: Cena's `cena-gui/src/app/import.rs`.

use std::path::Path;

use hydra_session::claimant;
use hydra_session::{Event, Notice, NoticeKind};

use super::App;
use crate::keys::page::{KeyChange, Place};
use crate::keys::{Whose, wrayth, write};
use crate::seat::Seat;

/// What `.keys` says when it is not given `import` and a file.
const USAGE: &str = "keys import <Wrayth settings file>: its key sets into this character's \
                     keys; keys import global <file>: into every character's.";

impl App {
    /// `line`, typed on `seat`'s window, done here when it is `.keys` with
    /// the character's own command symbol: whether it was.
    pub(super) fn keys_command(&mut self, seat: &Seat, line: &str) -> bool {
        let line = line.trim();
        let Some(rest) = line.strip_prefix(self.symbol_of(seat)) else {
            return false;
        };
        let (word, rest) = rest
            .trim_start()
            .split_once(char::is_whitespace)
            .unwrap_or((rest.trim_start(), ""));
        if !word.eq_ignore_ascii_case("keys") {
            return false;
        }
        let rest = rest.trim();
        let said = match rest.strip_prefix("import") {
            Some(file) if !file.trim().is_empty() => {
                let file = file.trim();
                let (every, file) = match file.strip_prefix("global") {
                    Some(after) if after.starts_with(char::is_whitespace) => (true, after.trim()),
                    _ => (false, file),
                };
                self.import(seat, Path::new(file.trim_matches('"')), every)
            }
            _ => vec![USAGE.to_owned()],
        };
        let kind = if said.len() > 1 {
            NoticeKind::Warn
        } else {
            NoticeKind::Info
        };
        let mut story = seat.story();
        story.hear(&Event::Claimed(line.to_owned()));
        story.push(hydra_ui::Shown::Said(Notice::prose(kind, said).answering()));
        true
    }

    /// `seat`'s character's command symbol, as its settings file says.
    fn symbol_of(&self, seat: &Seat) -> char {
        seat.instance
            .as_deref()
            .and_then(|instance| {
                hydra_session::settings_store::load(&self.data, instance, &seat.name).ok()
            })
            .and_then(|file| file.section::<claimant::Settings>(claimant::SECTION).ok())
            .map_or(claimant::DEFAULT_SYMBOL, |settings| settings.symbol())
    }

    /// The Wrayth key sets in `file` into `seat`'s character's keys, or
    /// every character's (`every`); what was done, a line at a time.
    fn import(&mut self, seat: &Seat, file: &Path, every: bool) -> Vec<String> {
        let text = match std::fs::read_to_string(file) {
            Ok(text) => text,
            Err(why) => return vec![format!("Keys: {} could not be read: {why}", file.display())],
        };
        let (imported, mut said) = wrayth::read(&text);
        let (path, whose, whom) = if every {
            (
                self.keys_file.clone(),
                Whose::Every,
                "every character's keys".to_owned(),
            )
        } else {
            (
                self.mine_path(seat),
                Whose::Character,
                format!("{}'s keys", seat.name),
            )
        };
        // A key already doing what it would is left as it is.
        let (mut changes, mut already, mut moved) = (Vec::new(), 0, Vec::new());
        for key in &imported {
            let beneath = self.keys.beneath(whose, &key.chord);
            if key.set == 0 && beneath == Some(&key.does) {
                already += 1;
                continue;
            }
            if key.set == 0 && beneath.is_some() {
                moved.push(key.chord.written());
            }
            changes.push(KeyChange::Bind {
                key: key.chord.written(),
                does: key.does.clone(),
                was: None,
                place: Place {
                    set: key.set,
                    every,
                },
            });
        }
        let (made, mut refused) =
            match write::apply_all((&path, whose), &changes, (&self.keys, "Keys")) {
                Ok(done) => done,
                Err(why) => return vec![why],
            };
        self.read_keys();
        let name = file
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let mut lines = vec![format!(
            "Keys: {made} imported from {name} into {whom}; {already} already so."
        )];
        if !moved.is_empty() {
            lines.push(format!(
                "These now do what Wrayth had them do, not Hydra's: {}. Restore one on the Keys page for Hydra's.",
                moved.join(", ")
            ));
        }
        said.append(&mut refused);
        if !said.is_empty() {
            lines.push("Not imported:".to_owned());
            lines.append(&mut said);
        }
        lines
    }
}
