//! The Bestiary widget: the creature codex browsed in a window of the play
//! window, the same answers `.bestiary` gives (`hydra_session::bestiary`).
//!
//! A box takes what `.bestiary` takes -- a name, `here`, `level 29`,
//! `area graveyard`, `family Bear`, `undead`, `search manti` -- and the
//! answer is drawn under it as a linked table, as the story draws one. A
//! link that asks the bestiary again -- a level, a family, a name -- is
//! answered here, in the widget; a `[go2]` or `[map]` goes to the
//! character's command line as a click in the story would. *Here* and
//! *Undead* are a press each.

use egui::Id;
use hydra_model::GameState;
use hydra_session::Notice;
use hydra_session::bestiary;

use super::Clicked;

/// What the widget keeps between frames, in egui's memory under its id.
#[derive(Clone, Debug, Default)]
struct Kept {
    /// What is typed.
    typed: String,
    /// The last answer, and what was asked for it.
    answer: Option<(String, Notice)>,
}

/// Draw the widget: the box, the presses, and the answer. A link clicked
/// that is not the bestiary's own, as the story would send it.
pub(super) fn bestiary(
    ui: &mut egui::Ui,
    id: Id,
    state: Option<&GameState>,
    own: bool,
) -> Option<Clicked> {
    let kept_id = id.with("bestiary-kept");
    let mut kept: Kept = ui.data(|data| data.get_temp(kept_id)).unwrap_or_default();
    let mut ask: Option<String> = None;
    ui.horizontal(|ui| {
        let typed = ui.add(
            egui::TextEdit::singleline(&mut kept.typed)
                .hint_text("a creature, here, level 29, area, family, undead, search")
                .desired_width(ui.available_width() - 110.0),
        );
        if typed.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
            ask = Some(kept.typed.clone());
        }
        if ui
            .small_button("Here")
            .on_hover_text("What spawns around this room")
            .clicked()
        {
            ask = Some("here".to_owned());
        }
        if ui.small_button("Undead").clicked() {
            ask = Some("undead".to_owned());
        }
    });
    let mut clicked = None;
    if let Some((_, notice)) = &kept.answer {
        // A link that asks the bestiary again is answered here; the rest
        // goes to the character as a click in the story would.
        match super::lines::notice_lines(ui, notice) {
            Some(Clicked::Command(line)) if line.starts_with("bestiary") => {
                ask = Some(
                    line.strip_prefix("bestiary")
                        .unwrap_or_default()
                        .trim()
                        .to_owned(),
                );
            }
            Some(other) if own => clicked = Some(other),
            Some(_) | None => {}
        }
    } else {
        ui.weak("Ask the bestiary: a creature's name, here, level 29, undead.");
    }
    if let Some(words) = ask {
        kept.typed.clone_from(&words);
        let answer = match bestiary::asked(&words) {
            Ok(asked) => {
                let uid = state.and_then(bestiary::room_uid);
                let profession =
                    state.and_then(|state| state.character.identity.profession.as_deref());
                bestiary::answered(asked, uid, profession)
            }
            Err(why) => Notice::line(hydra_session::NoticeKind::Warn, why),
        };
        kept.answer = Some((words, answer));
    }
    ui.data_mut(|data| data.insert_temp(kept_id, kept));
    clicked
}
