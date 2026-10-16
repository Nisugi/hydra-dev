//! The Notes widget: every note the player keeps, by the character that
//! wrote each, with the one chosen shown beside the list and edited in
//! place. A note's clipped game text keeps its links, which a click takes
//! as the story's would; editing is of the words, and a line changed loses
//! its links while the lines left alone keep theirs.
//!
//! What is typed is saved when the field loses the focus, as the settings
//! pages save; a new note is made by its name, typed under the list.

use std::path::PathBuf;
use std::sync::Arc;

use egui::{Id, RichText};
use hydra_session::notes::{self, Clipped, Note, Notes};
use hydra_session::player_log::links::Does;
use hydra_ui::{RunLink, StyledRun};

use super::Clicked;

/// What a window's Notes widget shows.
#[derive(Clone, Debug)]
pub(crate) struct NotesView {
    /// Where the notes file lives.
    pub(crate) dir: PathBuf,
    /// The window's character, who new notes are written under.
    pub(crate) instance: String,
    /// Its name.
    pub(crate) name: String,
    /// Every note, as the disk last read them.
    pub(crate) notes: Arc<Notes>,
}

/// What the widget keeps between frames.
#[derive(Clone, Debug, Default)]
struct Kept {
    /// The note shown: its writer's key and its name.
    chosen: Option<(String, String)>,
    /// The words being edited, while the note is.
    draft: Option<String>,
    /// The name typed for a new note.
    new_name: String,
}

/// The width the list of names takes.
const LIST_WIDTH: f32 = 150.0;

/// Draw `view` into `ui`; `own` is false on another character's window,
/// which only shows. What a click on a clipped link asked.
pub(crate) fn notes(
    ui: &mut egui::Ui,
    id: Id,
    view: Option<&NotesView>,
    own: bool,
) -> Option<Clicked> {
    let Some(view) = view else {
        ui.weak("Notes show on a character's own window.");
        return None;
    };
    let kept_id = id.with("notes-kept");
    let mut kept: Kept = ui.data(|data| data.get_temp(kept_id)).unwrap_or_default();
    let mut clicked = None;
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(LIST_WIDTH);
            list(ui, id, view, &mut kept, own);
        });
        ui.separator();
        ui.vertical(|ui| {
            clicked = shown(ui, id, view, &mut kept, own);
        });
    });
    ui.data_mut(|data| data.insert_temp(kept_id, kept));
    clicked
}

/// The names, under the character that wrote each, and the field for a
/// new one.
fn list(ui: &mut egui::Ui, id: Id, view: &NotesView, kept: &mut Kept, own: bool) {
    egui::ScrollArea::vertical()
        .id_salt(id.with("notes-list"))
        .auto_shrink([false, true])
        .show(ui, |ui| {
            let mut writer: Option<&str> = None;
            for (who, name, note) in view.notes.all() {
                if writer != Some(who) {
                    ui.strong(notes::character_of(who));
                    writer = Some(who);
                }
                let is = kept
                    .chosen
                    .as_ref()
                    .is_some_and(|(w, n)| w == who && n == name);
                let label = ui
                    .selectable_label(is, name)
                    .on_hover_text(note.first_line());
                if label.clicked() && !is {
                    kept.chosen = Some((who.to_owned(), name.to_owned()));
                    kept.draft = None;
                }
            }
            if writer.is_none() {
                ui.weak("No notes yet.");
            }
        });
    if !own {
        return;
    }
    ui.add_space(4.0);
    let field = ui.add(
        egui::TextEdit::singleline(&mut kept.new_name)
            .hint_text("new note")
            .desired_width(LIST_WIDTH - 8.0),
    );
    let entered = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
    let name = kept.new_name.trim().to_owned();
    if entered && !name.is_empty() && !name.contains(char::is_whitespace) {
        let who = (view.instance.as_str(), view.name.as_str());
        if notes::write(&view.dir, who, &name, "", &notes::stamp()).is_ok()
            && let Some(key) = notes::key_for(who.0, who.1)
        {
            kept.chosen = Some((key, name));
            kept.draft = Some(String::new());
        }
        kept.new_name.clear();
    }
}

/// The note chosen: its name, who wrote it and when, Edit or Done, Forget,
/// and its lines, or the field it is edited in.
fn shown(
    ui: &mut egui::Ui,
    id: Id,
    view: &NotesView,
    kept: &mut Kept,
    own: bool,
) -> Option<Clicked> {
    let Some((who, name)) = kept.chosen.clone() else {
        ui.weak("Choose a note, or type a name for a new one.");
        return None;
    };
    let Some(note) = view.notes.get(&who, &name) else {
        ui.weak(format!("{name} is gone."));
        kept.chosen = None;
        kept.draft = None;
        return None;
    };
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.strong(&name);
        ui.weak(format!("{}, {}", notes::character_of(&who), note.changed));
        if !own {
            return;
        }
        match &kept.draft {
            None => {
                if ui.small_button("Edit").clicked() {
                    kept.draft = Some(note.text.clone());
                }
            }
            Some(draft) => {
                if ui.small_button("Done").clicked() {
                    save(view, &who, &name, note, draft);
                    kept.draft = None;
                }
            }
        }
        if ui
            .small_button("Forget")
            .on_hover_text("Take this note out")
            .clicked()
        {
            let _ = notes::remove(&view.dir, &who, &name);
            kept.chosen = None;
            kept.draft = None;
        }
    });
    ui.separator();
    egui::ScrollArea::vertical()
        .id_salt(id.with("notes-shown"))
        .auto_shrink([false, true])
        .show(ui, |ui| match &mut kept.draft {
            Some(draft) if own => {
                let field = ui.add(
                    egui::TextEdit::multiline(draft)
                        .desired_width(f32::INFINITY)
                        .desired_rows(8),
                );
                if field.lost_focus() {
                    save(view, &who, &name, note, draft);
                }
            }
            _ => {
                for line in note.clipped() {
                    clicked = clicked.take().or(drawn(ui, &line, own));
                }
            }
        });
    clicked
}

/// `draft` kept as the note's words, when it changed them.
fn save(view: &NotesView, who: &str, name: &str, note: &Note, draft: &str) {
    if draft != note.text {
        let _ = notes::rewrite(&view.dir, who, name, draft, &notes::stamp());
    }
}

/// One line of a note: plain words, or linked ones a click takes when the
/// window is the character's own.
fn drawn(ui: &mut egui::Ui, line: &Clipped, own: bool) -> Option<Clicked> {
    if line.links.is_empty() {
        ui.label(RichText::new(&line.text));
        return None;
    }
    let runs = runs_of(line);
    let job = crate::text::job(&runs, ui.style(), &crate::theme::palette(ui.ctx()));
    let acted = ui.scope(|ui| crate::text::linked(ui, job, &runs)).inner;
    if own { acted.map(Clicked::from) } else { None }
}

/// A clipped line as runs: each link its own run, the words between plain.
fn runs_of(line: &Clipped) -> Vec<StyledRun> {
    let mut runs = Vec::new();
    let mut at = 0;
    let mut links: Vec<_> = line.links.iter().collect();
    links.sort_by_key(|link| link.from);
    for link in links {
        if link.from < at || link.to > line.text.len() || link.from > link.to {
            continue;
        }
        if link.from > at {
            runs.push(StyledRun::plain(&line.text[at..link.from]));
        }
        let run = StyledRun {
            link: Some(match &link.does {
                Does::Object { exist, noun, coord } => RunLink::Object {
                    exist: exist.clone(),
                    noun: noun.clone(),
                    coord: coord.clone(),
                },
                Does::Command { command } => RunLink::Command {
                    command: command.clone(),
                },
                Does::Url { href } => RunLink::Url { href: href.clone() },
            }),
            ..StyledRun::plain(&line.text[link.from..link.to])
        };
        runs.push(run);
        at = link.to;
    }
    if at < line.text.len() {
        runs.push(StyledRun::plain(&line.text[at..]));
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;
    use hydra_session::player_log::links::LogLink;

    /// A clipped line becomes runs with each link its own, the words
    /// between plain, and a link past the words is passed over.
    #[test]
    fn a_clipped_line_is_runs_with_its_links() {
        let line = Clipped {
            text: "You also see a large sign and a stool.".to_owned(),
            links: vec![
                LogLink {
                    from: 13,
                    to: 25,
                    does: Does::Object {
                        exist: "7".to_owned(),
                        noun: "sign".to_owned(),
                        coord: None,
                    },
                },
                LogLink {
                    from: 30,
                    to: 37,
                    does: Does::Command {
                        command: "look stool".to_owned(),
                    },
                },
                LogLink {
                    from: 90,
                    to: 99,
                    does: Does::Url {
                        href: "https://example.invalid".to_owned(),
                    },
                },
            ],
        };
        let runs = runs_of(&line);
        let texts: Vec<&str> = runs.iter().map(|run| run.text.as_str()).collect();
        assert_eq!(
            texts,
            ["You also see ", "a large sign", " and ", "a stool", "."]
        );
        assert!(matches!(&runs[1].link, Some(RunLink::Object { noun, .. }) if noun == "sign"));
        assert!(
            matches!(&runs[3].link, Some(RunLink::Command { command }) if command == "look stool")
        );
        assert!(runs[0].link.is_none() && runs[4].link.is_none());
    }
}
