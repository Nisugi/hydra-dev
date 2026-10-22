//! The hotbar editor's page in Settings: over the hotbars of the character
//! Settings shows, whether it plays or not, or everyone's while it shows
//! Hydra's own; and what the editor asks done, through that character's
//! hotbars, which every other character reads again within a second.
//!
//! A character that is not playing has no window keeping its hotbars
//! fresh: the editor keeps a cache of its own over the same files, read
//! and written the same way, with nothing live to try a state on.

use std::sync::Arc;

use hydra_ui::hotbar::Bar;

use super::App;
use crate::hotbar_editor::{Asked, Folder};
use crate::seat::Seat;

/// What the hotbar editor is drawn over: the bars, each with whether it is
/// the character's own; the seat, while the character plays; the icons
/// folder; the macros' names.
pub(super) type EditorBars = (Vec<(Bar, bool)>, Option<Arc<Seat>>, Folder, Vec<String>);

/// The character the hotbar and macro editors work through: whose files,
/// its session while it plays, and whether its own files are shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Edited {
    /// The game, by its code.
    pub(super) game: String,
    /// The character's name.
    pub(super) name: String,
    /// Its session, while it plays.
    pub(super) session: Option<u32>,
    /// Whether its own files are shown and written: with Hydra's own
    /// settings shown, everyone's alone are.
    pub(super) own: bool,
}

impl Edited {
    /// The game's instance, for the character's own file's name.
    fn instance(&self) -> Option<&'static str> {
        hydra_net::instance(&self.game)
    }

    /// The character's name, when its own files are shown.
    pub(super) fn own_name(&self) -> Option<&str> {
        self.own.then_some(self.name.as_str())
    }
}

impl App {
    /// The character the editors work through: the one the Editors
    /// window works for, playing or not; with every character's, the first
    /// that plays, its files everyone's alone; with nobody playing,
    /// everyone's files alone.
    pub(super) fn edited(&self) -> Edited {
        if let Some((game, name)) = self.editors_whose() {
            return Edited {
                game,
                name,
                session: self.editors_play(),
                own: true,
            };
        }
        self.characters.values().next().map_or_else(
            || Edited {
                game: String::new(),
                name: String::new(),
                session: None,
                own: false,
            },
            |character| Edited {
                game: character.seat.game.clone(),
                name: character.seat.name.clone(),
                session: Some(character.seat.id),
                own: false,
            },
        )
    }

    /// `edited`'s hotbars: its window's, while it plays; else a cache of
    /// the editors' own over its files.
    pub(super) fn hotbars_of(&mut self, edited: &Edited) -> &mut crate::hotbars::Hotbars {
        if let Some(session) = edited.session
            && self.characters.contains_key(&session)
            && let Some(character) = self.characters.get_mut(&session)
        {
            return character.play.hotbars_mut();
        }
        let key = (edited.game.clone(), edited.name.clone());
        if self
            .offline_hotbars
            .as_ref()
            .is_none_or(|(had, _)| *had != key)
        {
            let hotbars = crate::hotbars::Hotbars::load(
                &self.data.join("layouts"),
                edited.instance(),
                &edited.name,
            );
            self.offline_hotbars = Some((key.clone(), hotbars));
        }
        let (_, hotbars) = self
            .offline_hotbars
            .get_or_insert_with(|| (key, crate::hotbars::Hotbars::default()));
        hotbars
    }

    /// The seat of `edited`, while it plays.
    pub(super) fn seat_of(&self, edited: &Edited) -> Option<Arc<Seat>> {
        let session = edited.session?;
        self.characters
            .get(&session)
            .map(|character| Arc::clone(&character.seat))
    }

    /// The bars the editor shows from `edited`'s hotbars, read fresh: each
    /// with whether it is the character's own, and those alone that are
    /// everyone's when its own are not shown; its seat while it plays, and
    /// the icons folder.
    pub(super) fn hotbar_bars(
        &mut self,
        context: &egui::Context,
        edited: Option<&Edited>,
    ) -> EditorBars {
        let Some(edited) = edited else {
            return (Vec::new(), None, Folder::default(), Vec::new());
        };
        let own = edited.own;
        let hotbars = self.hotbars_of(edited);
        hotbars.fresh(Some(context));
        let macros: Vec<String> = hotbars
            .macros
            .macros
            .iter()
            .map(|made| made.name.clone())
            .collect();
        let bars: Vec<(Bar, bool)> = hotbars
            .file
            .bars
            .iter()
            .map(|bar| (bar.clone(), hotbars.is_own(&bar.name)))
            .filter(|(_, mine)| own || !mine)
            .collect();
        let seat = self.seat_of(edited);
        // The folder as last listed, once a second: not listed every frame.
        let folder = self.icon_folder_of(edited.session, std::time::Instant::now());
        (bars, seat, folder, macros)
    }

    /// Do what the editor asked, on `edited`'s hotbars, and tell it what
    /// was done.
    pub(super) fn hotbar_asked(&mut self, edited: Option<&Edited>, asked: Asked) {
        let Some(edited) = edited else {
            self.hotbar_editor
                .said("Hotbars are kept with a character: pick one first.".to_owned());
            return;
        };
        match asked {
            Asked::Lift { name, chain } => {
                let path = hydra_board::macros_paths(&self.data, edited.instance(), &edited.name)
                    [1]
                .clone();
                let made = hydra_ui::macros::MacroDef {
                    name: name.clone(),
                    chain,
                    ..hydra_ui::macros::MacroDef::default()
                };
                match hydra_board::keep_macro(&path, &made, Some(&name)) {
                    Ok(()) => {
                        self.hotbars_of(edited).reload();
                        self.hotbar_editor.said(format!(
                            "{name} is a macro now, in the character's own macros file: save the bar to have the button run it."
                        ));
                    }
                    Err(why) => self.hotbar_editor.said(format!("Not lifted: {why}")),
                }
            }
            Asked::Save { bar, own, was } => {
                let was = was.as_ref().map(|(name, own)| (name.as_str(), *own));
                match self.hotbars_of(edited).save_bar(&bar, own, was) {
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
                let copied = self
                    .hotbars_of(edited)
                    .copy_in(std::path::Path::new(adding.file.trim()), sheet);
                match copied {
                    Ok(done) => {
                        self.hotbar_editor.copied();
                        self.hotbar_editor.said(done);
                    }
                    Err(why) => self.hotbar_editor.said(format!("Not copied in: {why}")),
                }
            }
            Asked::Remove { name, own } => match self.hotbars_of(edited).remove_bar(&name, own) {
                Ok(()) => {
                    self.hotbar_editor.removed();
                    self.hotbar_editor.said(format!("{name} taken away."));
                }
                Err(why) => self.hotbar_editor.said(format!("Not taken away: {why}")),
            },
        }
    }

    /// `.hotbars` on `seat`'s window: Settings opened at its Hotbars page;
    /// `.hotbars reload`, every character's hotbars read again now.
    pub(super) fn hotbars_command(&mut self, seat: &Seat, rest: &str) -> Vec<String> {
        if rest.eq_ignore_ascii_case("reload") {
            for character in self.characters.values_mut() {
                character.play.hotbars_mut().reload();
            }
            if let Some((_, hotbars)) = &mut self.offline_hotbars {
                hotbars.reload();
            }
            return vec!["The hotbars files are read again.".to_owned()];
        }
        self.editors.open_at(
            Some(format!("{}:{}", seat.game, seat.name)),
            crate::editors_menu::Editor::Hotbars,
        );
        vec!["The Editors window is open at this character's hotbars.".to_owned()]
    }
}
