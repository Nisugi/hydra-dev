//! The player's notes on the page: every note, by the character that wrote
//! each, with its lines as runs so a clipped line's links are taps, as the
//! window's Notes widget shows them (`hydra_session::notes`).

use std::path::Path;

use hydra_session::notes::{self, Clipped, Notes};
use hydra_session::player_log::links::Does;
use hydra_ui::RunLink;
use serde::Serialize;

use crate::wire::Run;

/// Every note, as the page shows them.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NotesOut {
    /// The notes, by writer and then by name.
    pub notes: Vec<NoteOut>,
    /// Why they could not be read, when they could not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// One note.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NoteOut {
    /// Its writer's key, which a change names it by: `prime_nisugi`.
    pub who: String,
    /// Its writer, as the page says it: `nisugi`.
    pub character: String,
    /// Its name.
    pub name: String,
    /// When it last changed, as the wall clock read.
    pub changed: String,
    /// Its words, to edit.
    pub text: String,
    /// Its lines, each as runs: a clipped line's links are taps.
    pub lines: Vec<Vec<Run>>,
}

/// A clipped line as runs: each link its own, the words between plain.
fn runs_of(line: &Clipped) -> Vec<Run> {
    let plain = |text: &str| Run {
        text: text.to_owned(),
        token: None,
        color: None,
        named: None,
        background: None,
        bold: false,
        mono: false,
        link: None,
        prompt: false,
    };
    let mut runs = Vec::new();
    let mut at = 0;
    let mut links: Vec<_> = line.links.iter().collect();
    links.sort_by_key(|link| link.from);
    for link in links {
        if link.from < at || link.to > line.text.len() || link.from > link.to {
            continue;
        }
        if link.from > at {
            runs.push(plain(&line.text[at..link.from]));
        }
        let mut run = plain(&line.text[link.from..link.to]);
        run.link = Some(match &link.does {
            Does::Object { exist, noun, coord } => RunLink::Object {
                exist: exist.clone(),
                noun: noun.clone(),
                coord: coord.clone(),
            },
            Does::Command { command } => RunLink::Command {
                command: command.clone(),
            },
            Does::Url { href } => RunLink::Url { href: href.clone() },
        });
        runs.push(run);
        at = link.to;
    }
    if at < line.text.len() {
        runs.push(plain(&line.text[at..]));
    }
    runs
}

/// `notes` as the page shows them.
#[must_use]
pub fn out(notes: &Notes) -> NotesOut {
    NotesOut {
        notes: notes
            .all()
            .map(|(who, name, note)| NoteOut {
                who: who.to_owned(),
                character: notes::character_of(who).to_owned(),
                name: name.to_owned(),
                changed: note.changed.clone(),
                text: note.text.clone(),
                lines: note.clipped().iter().map(runs_of).collect(),
            })
            .collect(),
        problem: None,
    }
}

/// The notes under `data`, as the page shows them; the problem said when
/// the file cannot be read.
#[must_use]
pub fn read(data: &Path) -> NotesOut {
    match notes::load(data) {
        Ok(notes) => out(&notes),
        Err(why) => NotesOut {
            notes: Vec::new(),
            problem: Some(why.to_string()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hydra_session::player_log::links::LogLink;

    /// A clipped line is sent as runs with each link its own.
    #[test]
    fn a_clipped_line_is_runs_with_its_links() {
        let line = Clipped {
            text: "You also see a large sign.".to_owned(),
            links: vec![LogLink {
                from: 13,
                to: 25,
                does: Does::Object {
                    exist: "7".to_owned(),
                    noun: "sign".to_owned(),
                    coord: None,
                },
            }],
        };
        let runs = runs_of(&line);
        let texts: Vec<&str> = runs.iter().map(|run| run.text.as_str()).collect();
        assert_eq!(texts, ["You also see ", "a large sign", "."]);
        assert!(matches!(&runs[1].link, Some(RunLink::Object { noun, .. }) if noun == "sign"));
        assert!(runs[0].link.is_none());
    }
}
