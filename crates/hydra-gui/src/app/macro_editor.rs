//! The macro editor's page in Settings: over the macros of the character
//! Settings shows, whether it plays or not, or everyone's while it shows
//! Hydra's own; and what the editor asks done, through that character's
//! macros files, which every character reads again within a second.

use std::sync::Arc;

use hydra_ui::macros::MacroDef;

use super::App;
use super::hotbars::Edited;
use crate::macro_editor::Asked;
use crate::seat::Seat;

impl App {
    /// The macros the editor shows from `edited`'s, read fresh: each with
    /// whether it is the character's own, and those alone that are
    /// everyone's when its own are not shown; and its seat while it plays.
    pub(super) fn macro_defs(
        &mut self,
        context: &egui::Context,
        edited: Option<&Edited>,
    ) -> (
        Vec<(MacroDef, bool)>,
        Option<Arc<Seat>>,
        crate::hotbar_editor::Folder,
    ) {
        let Some(edited) = edited else {
            return (Vec::new(), None, crate::hotbar_editor::Folder::default());
        };
        let own = edited.own;
        let hotbars = self.hotbars_of(edited);
        hotbars.fresh(Some(context));
        let macros: Vec<(MacroDef, bool)> = hotbars
            .macros
            .macros
            .iter()
            .map(|made| (made.clone(), hotbars.macros_own.named(&made.name).is_some()))
            .filter(|(_, mine)| own || !mine)
            .collect();
        // The folder as last listed, once a second: not listed every frame.
        let folder = self.icon_folder_of(edited.session, std::time::Instant::now());
        (macros, self.seat_of(edited), folder)
    }

    /// Do what the editor asked, on `edited`'s macros, and tell it what
    /// was done.
    pub(super) fn macro_asked(&mut self, edited: Option<&Edited>, asked: Asked) {
        let Some(edited) = edited else {
            self.macro_editor
                .said("Macros are kept with a character: pick one first.".to_owned());
            return;
        };
        let instance = hydra_net::instance(&edited.game);
        let paths = hydra_board::macros_paths(&self.data, instance, &edited.name);
        let path = |own: bool| &paths[usize::from(own)];
        match asked {
            Asked::Save { made, own, was } => {
                let was_name = was.as_ref().map(|(name, _)| name.as_str());
                // Moved between the files: taken out of the one it was in.
                let moved = was
                    .as_ref()
                    .filter(|(_, was_own)| *was_own != own)
                    .map(|(name, was_own)| (name.clone(), *was_own));
                let kept =
                    hydra_board::keep_macro(path(own), &made, was_name.filter(|_| moved.is_none()))
                        .and_then(|()| match &moved {
                            Some((name, was_own)) => {
                                hydra_board::remove_macro(path(*was_own), name)
                            }
                            None => Ok(()),
                        });
                match kept {
                    Ok(()) => {
                        let mut said = format!("{} saved.", made.name);
                        if let Some(word) = made
                            .alias
                            .as_deref()
                            .map(str::trim)
                            .filter(|word| !word.is_empty())
                        {
                            let line = self
                                .macro_alias(edited, &made.name, word)
                                .unwrap_or_else(std::convert::identity);
                            said.push(' ');
                            said.push_str(&line);
                        }
                        self.hotbars_of(edited).reload();
                        self.macro_editor.kept();
                        self.macro_editor.said(said);
                    }
                    Err(why) => self.macro_editor.said(format!("Not saved: {why}")),
                }
            }
            Asked::Remove { name, own } => match hydra_board::remove_macro(path(own), &name) {
                Ok(()) => {
                    self.hotbars_of(edited).reload();
                    self.macro_editor.removed();
                    self.macro_editor.said(format!("{name} taken away."));
                }
                Err(why) => self.macro_editor.said(format!("Not taken away: {why}")),
            },
            Asked::Try(chain) => match self.seat_of(edited) {
                Some(seat) => {
                    Self::run_chain(&seat, &chain);
                    self.macro_editor
                        .said("Tried: see the character's story.".to_owned());
                }
                None => self
                    .macro_editor
                    .said("Try needs the character to be playing.".to_owned()),
            },
        }
    }

    /// `word` made `edited`'s alias that runs the macro `name`, as `.macro
    /// alias` makes one: what to say. A word that is an alias for
    /// something else is left as it is, and said.
    fn macro_alias(&self, edited: &Edited, name: &str, word: &str) -> Result<String, String> {
        use hydra_session::alias::{self, Whose};
        let instance = hydra_net::instance(&edited.game)
            .ok_or_else(|| format!("{word} not made an alias: the game is not known."))?;
        let own = alias::character(instance, &edited.name);
        let symbol = self
            .seat_of(edited)
            .and_then(|seat| seat.handle().and_then(hydra_session::SessionHandle::symbol))
            .unwrap_or('.');
        let target = format!("{symbol}macro {name}");
        let was = alias::change(&self.data, |file| {
            let taken = file
                .of(Whose::Own(&own))
                .and_then(|aliases| aliases.get(word))
                .cloned();
            if let Some(taken) = taken
                && taken != target
            {
                return Err(format!(
                    "{word} is an alias already, for {taken}: .alias set {word} {target} overwrites it."
                ));
            }
            file.put(Whose::Own(&own), word, &target)
        })?;
        Ok(match was {
            Some(_) => format!("{word} runs it from the command line."),
            None => format!("{word} runs it from the command line: an alias, this character's."),
        })
    }
}
