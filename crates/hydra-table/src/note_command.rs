//! `.note`: the player's notes, named pieces of text kept for every
//! character and filed under the one that wrote each
//! (`hydra_session::notes`).
//!
//! A name is one word. The text after it is the note's, as typed. `clip`
//! adds what the player last copied in the story (Ctrl+C there), its
//! links kept; with nothing copied yet, the room as the game last showed
//! it.

use std::sync::Arc;

use hydra_session::claimant::Claimed;
use hydra_session::notes::{self, Clip, Found, Notes};
use hydra_session::{Notice, NoticeKind, SessionHandle};

use crate::commands::Handler;

/// What `.note help` says.
const HELP: &[&str] = &[
    "note                    every note, by who wrote it, each with its first line",
    "note <name>             one note; your own first, then anyone's",
    "note write <name> <text> make it say this, or make it",
    "note add <name> <text>   a line added to the end of it",
    "note clip <name>        what you last copied in the story added to it, links kept; nothing copied, the room",
    "note forget <name>      take it out, its text said back",
    "note find <word>        every line of every note holding the word",
    "A name is one word. Every note is everyone's to read; it is filed under the character that wrote it.",
];

/// What a `.note` line asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    /// Every note.
    List,
    /// What it does.
    Help,
    /// One note.
    Show(String),
    /// Make `name` say `text`.
    Write { name: String, text: String },
    /// Add `line` to `name`.
    Add { name: String, line: String },
    /// Add what was copied, or the room, to `name`.
    Clip(String),
    /// Take `name` out.
    Forget(String),
    /// Every line holding `word`.
    Find(String),
}

/// What `rest`, the line after `note`, asks; `Err` says why not.
pub(crate) fn parse(rest: &str) -> Result<Asked, String> {
    let rest = rest.trim();
    if rest.is_empty() {
        return Ok(Asked::List);
    }
    let (word, after) = rest
        .split_once(char::is_whitespace)
        .map_or((rest, ""), |(word, after)| (word, after.trim()));
    let named = |what: &str| -> Result<(String, String), String> {
        let (name, text) = after
            .split_once(char::is_whitespace)
            .map_or((after, ""), |(name, text)| (name, text.trim()));
        if name.is_empty() {
            return Err(format!("note {what} what? note {what} <name> <text>"));
        }
        if text.is_empty() {
            return Err(format!(
                "note {what} {name} what? the text comes after the name"
            ));
        }
        Ok((name.to_owned(), text.to_owned()))
    };
    match word.to_ascii_lowercase().as_str() {
        "help" => Ok(Asked::Help),
        "write" => named("write").map(|(name, text)| Asked::Write { name, text }),
        "add" => named("add").map(|(name, line)| Asked::Add { name, line }),
        "clip" if after.is_empty() => Err("note clip into what? note clip <name>".to_owned()),
        "clip" => Ok(Asked::Clip(after.to_owned())),
        "forget" if after.is_empty() => Err("note forget what? note forget <name>".to_owned()),
        "forget" => Ok(Asked::Forget(after.to_owned())),
        "find" if after.is_empty() => Err("note find what? note find <word>".to_owned()),
        "find" => Ok(Asked::Find(after.to_owned())),
        _ if after.is_empty() => Ok(Asked::Show(word.to_owned())),
        _ => Err(format!(
            "I do not know note {word}. note help lists what a note can do."
        )),
    }
}

/// The wall clock as a note's times are written.
fn now() -> String {
    notes::stamp()
}

/// Every note listed: who wrote it, its name, its first line.
fn listed(notes: &Notes) -> Vec<String> {
    let mut lines: Vec<String> = notes
        .all()
        .map(|(who, name, note)| {
            format!(
                "{:<10} {:<18} {}",
                notes::character_of(who),
                name,
                note.first_line()
            )
        })
        .collect();
    if lines.is_empty() {
        lines.push("No notes yet. note write <name> <text> makes one.".to_owned());
    }
    lines
}

/// One note shown: its name, who wrote it and when, then its text.
fn shown(found: &Found) -> Vec<String> {
    let mut lines = vec![format!(
        "{} ({}, {})",
        found.name,
        notes::character_of(&found.who),
        found.note.changed
    )];
    lines.extend(found.note.text.lines().map(str::to_owned));
    lines
}

/// What `asked` does for `character` (`instance`, `name`) under `dir`: the
/// lines to say, and whether they are a table.
pub(crate) fn answer(
    dir: &std::path::Path,
    (instance, name): (&str, &str),
    asked: &Asked,
) -> Result<(Vec<String>, bool), String> {
    let who = (instance, name);
    match asked {
        Asked::Help => Ok((HELP.iter().map(|l| (*l).to_owned()).collect(), true)),
        Asked::List => {
            let notes = notes::load(dir).map_err(|why| why.to_string())?;
            Ok((listed(&notes), true))
        }
        Asked::Show(wanted) => {
            let notes = notes::load(dir).map_err(|why| why.to_string())?;
            match notes
                .find(instance, name, wanted)
                .map_err(|why| why.to_string())?
            {
                Some(found) => Ok((shown(&found), false)),
                None => Err(format!("There is no note called {wanted}.")),
            }
        }
        Asked::Write { name, text } => {
            let note = notes::write(dir, who, name, text, &now()).map_err(|why| why.to_string())?;
            Ok((vec![format!("{name} says: {}", note.text)], false))
        }
        Asked::Add { name, line } => {
            let note = notes::add(dir, who, name, line, &now()).map_err(|why| why.to_string())?;
            Ok((
                vec![format!(
                    "{name} has {} lines now.",
                    note.text.lines().count()
                )],
                false,
            ))
        }
        // Answered with the clip in hand: `family` finds it first.
        Asked::Clip(name) => Err(format!("note clip {name}: nothing to clip.")),
        Asked::Forget(wanted) => {
            match notes::forget(dir, who, wanted).map_err(|why| why.to_string())? {
                Some(found) => {
                    let mut lines = vec![format!("{} forgotten. It said:", found.name)];
                    lines.extend(found.note.text.lines().map(str::to_owned));
                    Ok((lines, false))
                }
                None => Err(format!("There is no note called {wanted}.")),
            }
        }
        Asked::Find(word) => {
            let notes = notes::load(dir).map_err(|why| why.to_string())?;
            let found = notes.search(word);
            if found.is_empty() {
                return Ok((vec![format!("No note holds {word}.")], false));
            }
            Ok((
                found
                    .into_iter()
                    .map(|(who, name, line)| {
                        format!("{:<10} {:<18} {line}", notes::character_of(&who), name)
                    })
                    .collect(),
                true,
            ))
        }
    }
}

/// `clip` added to `character`'s note `name`: what to say.
pub(crate) fn clipped(
    dir: &std::path::Path,
    (instance, character): (&str, &str),
    name: &str,
    clip: &Clip,
    whence: &str,
) -> Result<Vec<String>, String> {
    if clip.lines.is_empty() {
        return Err(format!("note clip {name}: nothing to clip."));
    }
    let note = notes::add_lines(dir, (instance, character), name, clip, &now())
        .map_err(|why| why.to_string())?;
    Ok(vec![format!(
        "{} lines of {whence} clipped into {name}, which has {} now.",
        clip.lines.len(),
        note.text.lines().count()
    )])
}

/// What is said of `said`: a table, prose, or why not.
fn notice_of(said: Result<(Vec<String>, bool), String>) -> Notice {
    match said {
        Ok((lines, true)) => Notice::table(NoticeKind::Info, lines),
        Ok((lines, false)) => Notice::prose(NoticeKind::Info, lines),
        Err(why) => Notice::line(NoticeKind::Error, why),
    }
}

/// The family: `note`, for the character `roster_name` names on `handle`.
pub(crate) fn family(handle: SessionHandle, roster_name: String) -> Handler {
    Arc::new(move |line: &str, _| {
        let line = line.trim();
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        if !word.eq_ignore_ascii_case("note") && !word.eq_ignore_ascii_case("n") {
            return None;
        }
        let asked = match parse(rest) {
            Ok(asked) => asked,
            Err(why) => {
                handle.say_unlogged(Notice::line(NoticeKind::Error, why).answering());
                return Some(Claimed::Done);
            }
        };
        if let Asked::Clip(name) = asked {
            // The copy made in the story, else the room as the model holds
            // it, which a snapshot gives.
            let (handle, roster_name) = (handle.clone(), roster_name.clone());
            crate::commands::spawn(async move {
                let (clip, whence) = match handle.clip() {
                    Some(clip) => (clip, "what you copied"),
                    None => (
                        handle
                            .snapshot()
                            .await
                            .map(|snapshot| Clip::of_room(&snapshot.state.room))
                            .unwrap_or_default(),
                        "the room",
                    ),
                };
                let said = crate::pages::who(&roster_name).and_then(|(instance, character)| {
                    clipped(
                        &crate::account::data_dir(),
                        (instance, character),
                        &name,
                        &clip,
                        whence,
                    )
                });
                handle.say_unlogged(notice_of(said.map(|lines| (lines, false))).answering());
            });
            return Some(Claimed::Done);
        }
        let said = crate::pages::who(&roster_name).and_then(|(instance, name)| {
            answer(&crate::account::data_dir(), (instance, name), &asked)
        });
        handle.say_unlogged(notice_of(said).answering());
        Some(Claimed::Done)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each form is read, and a form missing its name or text says what it
    /// wanted.
    #[test]
    fn a_note_line_is_read_by_its_first_word() {
        assert_eq!(parse(""), Ok(Asked::List));
        assert_eq!(parse("help"), Ok(Asked::Help));
        assert_eq!(parse("bounty"), Ok(Asked::Show("bounty".into())));
        assert_eq!(
            parse("write bounty  troll skins  to Icemule"),
            Ok(Asked::Write {
                name: "bounty".into(),
                text: "troll skins  to Icemule".into()
            })
        );
        assert_eq!(
            parse("add bounty 12 of them"),
            Ok(Asked::Add {
                name: "bounty".into(),
                line: "12 of them".into()
            })
        );
        assert_eq!(parse("forget bounty"), Ok(Asked::Forget("bounty".into())));
        assert_eq!(parse("clip shop"), Ok(Asked::Clip("shop".into())));
        assert!(parse("clip").is_err());
        assert_eq!(parse("find icemule"), Ok(Asked::Find("icemule".into())));
        assert!(parse("write").is_err());
        assert!(parse("write bounty").is_err());
        assert!(parse("forget").is_err());
        assert!(parse("bounty extra words").is_err());
    }

    /// Written, listed, shown, added to, found and forgotten, through the
    /// file.
    #[test]
    fn a_note_goes_round_the_file() {
        let dir = std::env::temp_dir().join(format!("hydra-note-command-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a test folder");
        let who = ("Prime", "Nisugi");
        let (lines, table) = answer(&dir, who, &Asked::List).expect("list");
        assert!(table && lines[0].starts_with("No notes yet"));
        let asked = parse("write bounty troll skins to Icemule").expect("parsed");
        let (lines, _) = answer(&dir, who, &asked).expect("written");
        assert_eq!(lines, ["bounty says: troll skins to Icemule"]);
        answer(&dir, who, &parse("add bounty 12 of them").expect("p")).expect("added");
        let (lines, _) = answer(&dir, who, &Asked::Show("BOUNTY".into())).expect("shown");
        assert!(lines[0].starts_with("bounty (nisugi, "), "{}", lines[0]);
        assert_eq!(&lines[1..], ["troll skins to Icemule", "12 of them"]);
        let (lines, table) = answer(&dir, who, &Asked::List).expect("list");
        assert!(table && lines[0].contains("bounty") && lines[0].contains("troll skins"));
        let (lines, _) =
            answer(&dir, ("Prime", "Zoleta"), &Asked::Find("ICEMULE".into())).expect("f");
        assert_eq!(lines.len(), 1);
        let clip = Clip {
            lines: vec![hydra_session::notes::Clipped {
                text: "a line copied".to_owned(),
                links: Vec::new(),
            }],
        };
        let said = clipped(&dir, who, "bounty", &clip, "what you copied").expect("clipped");
        assert_eq!(
            said,
            ["1 lines of what you copied clipped into bounty, which has 3 now."]
        );
        assert!(clipped(&dir, who, "bounty", &Clip::default(), "the room").is_err());
        let (lines, _) = answer(&dir, who, &Asked::Forget("bounty".into())).expect("forgotten");
        assert_eq!(lines[0], "bounty forgotten. It said:");
        assert!(answer(&dir, who, &Asked::Show("bounty".into())).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
