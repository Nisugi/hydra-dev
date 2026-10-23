//! The hub's Chat card: what every character hears on the shared streams,
//! merged so a line two characters both heard shows once, tagged with who
//! heard it (`hydra_ui::merge`). Above or below the character cards on the
//! Live tab, or hidden; its ⚙ chooses which streams feed it, which
//! characters are left out, where it sits, and each character's nickname,
//! which its tags use -- `[Nisu, A, Dic]` in the room `[Nisugi, Ashryn,
//! Dicate]` would take.
//!
//! What it shows is kept in the data folder's [`FILE`]; the nicknames are
//! the roster's, kept by the binary.

use std::path::{Path, PathBuf};

use egui::Id;
use hydra_ui::merge::MergedHistory;
use hydra_ui::{HubRequest, RosterCard};
use serde::{Deserialize, Serialize};

use crate::hub::{HubAction, HubView};
use crate::theme;

/// The card's file, in the data folder.
pub(crate) const FILE: &str = "chat.json";

/// The file's version.
const VERSION: u32 = 1;

/// The streams the card starts with.
const FIRST_STREAMS: [&str; 5] = ["thoughts", "speech", "logons", "death", "announcements"];

/// How tall the card starts.
const FIRST_HEIGHT: f32 = 160.0;

/// Where the card sits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Place {
    Top,
    #[default]
    Bottom,
    Hidden,
}

/// What the card shows, as its file holds it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Kept {
    version: u32,
    /// The streams that feed it, by id.
    streams: Vec<String>,
    /// The characters left out, by key, `GAME:Name`.
    excluded: Vec<String>,
    place: Place,
    height: f32,
}

impl Default for Kept {
    fn default() -> Self {
        Self {
            version: VERSION,
            streams: FIRST_STREAMS.iter().map(|id| (*id).to_owned()).collect(),
            excluded: Vec::new(),
            place: Place::default(),
            height: FIRST_HEIGHT,
        }
    }
}

/// The Chat card, and where it is kept.
#[derive(Debug, Default)]
pub(crate) struct Chat {
    kept: Kept,
    /// Where it is written; `None`, and it is only held.
    file: Option<PathBuf>,
    /// The writes, off the window's thread.
    saves: crate::store::Later,
    /// The nickname being typed for each character, by key.
    typing: std::collections::BTreeMap<String, String>,
    /// The streams of the player's own the stream rules make, offered beside
    /// the game's.
    offered: Vec<String>,
}

impl Chat {
    /// The card as kept in `data`, the data folder; as it starts with no
    /// file, or one that does not read.
    #[must_use]
    pub(crate) fn load(data: &Path) -> Self {
        let file = data.join(FILE);
        let kept = std::fs::read_to_string(&file)
            .ok()
            .and_then(|text| serde_json::from_str::<Kept>(&text).ok())
            .filter(|kept| kept.version == VERSION)
            .unwrap_or_default();
        Self {
            kept,
            file: Some(file),
            ..Self::default()
        }
    }

    /// Offer `streams`, those the stream rules make, beside the game's: the
    /// player's own among them.
    pub(crate) fn offer_streams(&mut self, streams: Vec<String>) {
        self.offered = streams
            .into_iter()
            .filter(|id| {
                !hydra_ui::story::STREAMS
                    .iter()
                    .any(|(known, _)| known == id)
            })
            .collect();
    }

    /// The streams it shows: what the merge must take.
    pub(crate) fn streams(&self) -> &[String] {
        &self.kept.streams
    }

    fn save(&mut self) {
        let Some(file) = &self.file else { return };
        let Some(data) = file.parent() else { return };
        if let Ok(text) = serde_json::to_string_pretty(&self.kept) {
            // A file there that `load` could not read is kept beside, not
            // written over: a hand edit that broke it, or a later build's.
            self.saves
                .write_keeping_unread(data, file.clone(), text.into_bytes(), Self::reads);
        }
    }

    /// Whether `text` reads as the card this build keeps.
    fn reads(text: &str) -> bool {
        serde_json::from_str::<Kept>(text).is_ok_and(|kept| kept.version == VERSION)
    }

    /// Where it sits.
    #[cfg(test)]
    fn place(&self) -> Place {
        self.kept.place
    }

    /// Draw the card as a panel of `ui`, at the top or the bottom as kept,
    /// over `view` and `merged`; what the player asked for goes in `asked`.
    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        view: &HubView<'_>,
        merged: &MergedHistory,
        asked: &mut Option<HubAction>,
    ) {
        let id = Id::new("hub-chat");
        let panel = match self.kept.place {
            Place::Top => egui::Panel::top(id),
            Place::Bottom => egui::Panel::bottom(id),
            Place::Hidden => return,
        };
        panel
            .resizable(true)
            .default_size(self.kept.height)
            .show(ui, |ui| {
                let before = self.kept.clone();
                ui.horizontal(|ui| {
                    ui.strong("Chat");
                    ui.weak(self.kept.streams.join(", "));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.menu_button("⚙", |ui| self.menu(ui, view, asked));
                    });
                });
                self.lines(ui, view, merged);
                if self.kept != before {
                    self.save();
                }
            });
    }

    /// The lines, newest at the bottom: each tagged with who heard it.
    fn lines(&self, ui: &mut egui::Ui, view: &HubView<'_>, merged: &MergedHistory) {
        let shown: Vec<&hydra_ui::merge::MergedLine> = merged
            .lines()
            .filter(|line| self.kept.streams.contains(&line.stream))
            .filter(|line| {
                line.from.iter().any(|key| {
                    !self
                        .kept
                        .excluded
                        .iter()
                        .any(|gone| gone.eq_ignore_ascii_case(key))
                })
            })
            .collect();
        if shown.is_empty() {
            ui.weak("Nothing yet.");
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("hub-chat-lines")
            .stick_to_bottom(true)
            .auto_shrink(false)
            .show(ui, |ui| {
                for line in shown {
                    let who: Vec<String> = line
                        .from
                        .iter()
                        .filter(|key| {
                            !self
                                .kept
                                .excluded
                                .iter()
                                .any(|gone| gone.eq_ignore_ascii_case(key))
                        })
                        .map(|key| tag(view.roster, key))
                        .collect();
                    let mut runs = vec![hydra_ui::StyledRun {
                        text: format!("[{}] ", who.join(", ")),
                        bold: true,
                        ..hydra_ui::StyledRun::default()
                    }];
                    runs.extend(line.runs.iter().cloned());
                    ui.label(crate::text::job(
                        &runs,
                        ui.style(),
                        &theme::palette(ui.ctx()),
                    ));
                }
            });
    }

    /// The ⚙ menu: the streams, where it sits, and each character's
    /// nickname and whether it is left out.
    fn menu(&mut self, ui: &mut egui::Ui, view: &HubView<'_>, asked: &mut Option<HubAction>) {
        ui.strong("Streams");
        let own = self.offered.iter().map(|id| (id.as_str(), id.as_str()));
        for (id, name) in hydra_ui::story::STREAMS.into_iter().chain(own) {
            let mut on = self.kept.streams.iter().any(|kept| kept == id);
            if ui.checkbox(&mut on, name).changed() {
                self.kept.streams.retain(|kept| kept != id);
                if on {
                    self.kept.streams.push(id.to_owned());
                }
            }
        }
        ui.separator();
        ui.strong("Where");
        for (place, name) in [
            (Place::Top, "Above the cards"),
            (Place::Bottom, "Below the cards"),
            (Place::Hidden, "Hidden"),
        ] {
            ui.radio_value(&mut self.kept.place, place, name);
        }
        ui.separator();
        ui.strong("Characters");
        ui.weak("Heard: whether a character's lines show. The nickname is what its tag says.");
        let mut characters: Vec<(String, String, Option<String>)> = view
            .roster
            .iter()
            .map(|card| {
                (
                    key(&card.game, &card.character),
                    card.character.clone(),
                    card.nickname.clone(),
                )
            })
            .collect();
        for seat in view.seats {
            let seat_key = key(&seat.game, &seat.name);
            if !characters
                .iter()
                .any(|(known, ..)| known.eq_ignore_ascii_case(&seat_key))
            {
                characters.push((seat_key, seat.name.clone(), None));
            }
        }
        characters.sort_by_key(|(_, name, _)| name.to_lowercase());
        egui::Grid::new("hub-chat-characters")
            .num_columns(3)
            .show(ui, |ui| {
                for (character, name, nickname) in characters {
                    let mut heard = !self
                        .kept
                        .excluded
                        .iter()
                        .any(|gone| gone.eq_ignore_ascii_case(&character));
                    if ui.checkbox(&mut heard, &name).changed() {
                        self.kept
                            .excluded
                            .retain(|gone| !gone.eq_ignore_ascii_case(&character));
                        if !heard {
                            self.kept.excluded.push(character.clone());
                        }
                    }
                    let typed = self
                        .typing
                        .entry(character.clone())
                        .or_insert_with(|| nickname.clone().unwrap_or_default());
                    let field = ui.add(
                        egui::TextEdit::singleline(typed)
                            .hint_text("Nickname")
                            .desired_width(90.0),
                    );
                    let changed = typed.trim() != nickname.as_deref().unwrap_or("");
                    if ui.add_enabled(changed, egui::Button::new("Keep")).clicked()
                        || (field.lost_focus() && changed)
                    {
                        *asked = Some(HubAction::Ask(HubRequest::Nickname(
                            character.clone(),
                            typed.trim().to_owned(),
                        )));
                    }
                    ui.end_row();
                }
            });
    }
}

/// A character's key, `GAME:Name`, as the chat tags it.
pub(crate) fn key(game: &str, name: &str) -> String {
    format!("{game}:{name}")
}

/// What `key`'s tag says: its roster nickname, else its name.
fn tag(roster: &[RosterCard], key: &str) -> String {
    let name = key.split_once(':').map_or(key, |(_, name)| name);
    roster
        .iter()
        .find(|card| self::key(&card.game, &card.character).eq_ignore_ascii_case(key))
        .and_then(|card| card.nickname.clone())
        .filter(|nick| !nick.is_empty())
        .unwrap_or_else(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tag is the roster's nickname when there is one, else the name.
    #[test]
    fn a_tag_is_the_nickname_or_the_name() {
        let roster = [
            RosterCard {
                character: "Nisugi".to_owned(),
                account: "A".to_owned(),
                game: "GS3".to_owned(),
                kept: true,
                favourite: false,
                nickname: Some("Nisu".to_owned()),
            },
            RosterCard {
                character: "Ashryn".to_owned(),
                account: "A".to_owned(),
                game: "GS3".to_owned(),
                kept: true,
                favourite: false,
                nickname: None,
            },
        ];
        assert_eq!(tag(&roster, "GS3:Nisugi"), "Nisu");
        assert_eq!(tag(&roster, "gs3:nisugi"), "Nisu", "whatever the case");
        assert_eq!(tag(&roster, "GS3:Ashryn"), "Ashryn");
        assert_eq!(tag(&roster, "GS3:Dicate"), "Dicate", "not on the roster");
    }

    /// With no file the card starts with Cena's five streams, below the
    /// cards; a file of another version is left aside.
    #[test]
    fn the_card_starts_as_it_did_and_keeps_what_it_is_told() {
        let data = std::env::temp_dir().join(format!("hydra-chat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).expect("a folder");
        let chat = Chat::load(&data);
        assert_eq!(chat.kept, Kept::default());
        assert_eq!(chat.place(), Place::Bottom);
        std::fs::write(
            data.join(FILE),
            r#"{"version":99,"streams":[],"excluded":[],"place":"top","height":1.0}"#,
        )
        .expect("written");
        assert_eq!(
            Chat::load(&data).kept,
            Kept::default(),
            "another version is left aside"
        );
        let _ = std::fs::remove_dir_all(&data);
    }
}

#[cfg(test)]
mod unread_tests {
    use super::*;

    /// A chat file that does not read is kept beside as `.unread` when the
    /// next save lands, never written over.
    #[test]
    fn a_chat_file_that_does_not_read_is_kept_aside() {
        let data = std::env::temp_dir().join(format!("hydra-chat-unread-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).expect("its folder");
        std::fs::write(data.join(FILE), "not json").expect("broken");
        let mut chat = Chat::load(&data);
        chat.save();
        crate::store::flush();
        let aside = hydra_board::kept::unread(&data.join(FILE));
        assert_eq!(
            std::fs::read_to_string(&aside).ok().as_deref(),
            Some("not json")
        );
        let _ = std::fs::remove_dir_all(&data);
    }
}
