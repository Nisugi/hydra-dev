//! The hotbar editor's page in Settings: over the hotbars of the character
//! Settings shows, or everyone's while it shows Hydra's own; and what the
//! editor asks done, through that character's hotbars, which every other
//! character reads again within a second.

use std::sync::Arc;

use hydra_ui::hotbar::Bar;

use super::App;
use crate::hotbar_editor::{Asked, Folder};
use crate::seat::Seat;

/// What the hotbar editor is drawn over: the bars, each with whether it is
/// the character's own; the seat; the icons folder; the macros' names.
pub(super) type EditorBars = (Vec<(Bar, bool)>, Option<Arc<Seat>>, Folder, Vec<String>);

impl App {
    /// The character the editor works through, and whether its own bars
    /// are shown: the character Settings shows, while it plays; with
    /// Hydra's own shown, the first that plays, its bars everyone's alone.
    /// None while no character it could work through plays.
    pub(super) fn hotbar_session(&self) -> Option<(u32, bool)> {
        match self.settings.character() {
            Some(_) => self.shown_play().map(|session| (session, true)),
            None => self
                .characters
                .keys()
                .next()
                .map(|session| (*session, false)),
        }
    }

    /// The bars the editor shows from `session`'s hotbars, read fresh: each
    /// with whether it is the character's own, and those alone that are
    /// everyone's when its own are not shown; its seat, and the icons
    /// folder.
    pub(super) fn hotbar_bars(
        &mut self,
        context: &egui::Context,
        session: Option<(u32, bool)>,
    ) -> EditorBars {
        let Some((session, own)) = session else {
            return (Vec::new(), None, Folder::default(), Vec::new());
        };
        let Some(character) = self.characters.get_mut(&session) else {
            return (Vec::new(), None, Folder::default(), Vec::new());
        };
        let hotbars = character.play.hotbars_mut();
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
        let seat = Arc::clone(&character.seat);
        // The folder as last listed, once a second: not listed every frame.
        let folder = self.icon_folder_of(Some(session), std::time::Instant::now());
        (bars, Some(seat), folder, macros)
    }

    /// Do what the editor asked, on `session`'s hotbars, and tell it what
    /// was done.
    pub(super) fn hotbar_asked(&mut self, session: Option<u32>, asked: Asked) {
        let Some(character) = session.and_then(|session| self.characters.get_mut(&session)) else {
            self.hotbar_editor
                .said("Hotbars are kept with a character: start one first.".to_owned());
            return;
        };
        let hotbars = character.play.hotbars_mut();
        match asked {
            Asked::Lift { name, chain } => {
                let path = hydra_board::macros_paths(
                    &self.data,
                    character.seat.instance.as_deref(),
                    &character.seat.name,
                )[1]
                .clone();
                let kept = hydra_ui::macros::MacroFile::load(&path).and_then(|mut file| {
                    let made = hydra_ui::macros::MacroDef {
                        name: name.clone(),
                        chain,
                        ..hydra_ui::macros::MacroDef::default()
                    };
                    match file
                        .macros
                        .iter_mut()
                        .find(|had| had.name.eq_ignore_ascii_case(&name))
                    {
                        Some(had) => *had = made,
                        None => file.macros.push(made),
                    }
                    let folder = path
                        .parent()
                        .map(std::path::Path::to_path_buf)
                        .unwrap_or_default();
                    hydra_session::store::save_bytes(&folder, &path, file.to_toml().as_bytes())
                        .map_err(|why| why.to_string())
                });
                match kept {
                    Ok(()) => {
                        hotbars.reload();
                        self.hotbar_editor.said(format!(
                            "{name} is a macro now, in the character's own macros file: save the bar to have the button run it."
                        ));
                    }
                    Err(why) => self.hotbar_editor.said(format!("Not lifted: {why}")),
                }
            }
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

    /// `.hotbars` on `seat`'s window: Settings opened at its Hotbars page;
    /// `.hotbars reload`, every character's hotbars read again now.
    pub(super) fn hotbars_command(&mut self, seat: &Seat, rest: &str) -> Vec<String> {
        if rest.eq_ignore_ascii_case("reload") {
            for character in self.characters.values_mut() {
                character.play.hotbars_mut().reload();
            }
            return vec!["The hotbars files are read again.".to_owned()];
        }
        self.settings.open_at(
            Some(format!("{}:{}", seat.game, seat.name)),
            Some(crate::settings_menu::Outside::Hotbars.id()),
        );
        vec!["Settings is open at this character's hotbars.".to_owned()]
    }
}
