//! `.lookout`: the lookout's counts and choices, and a line it showed
//! forgotten or always shown (`hydra_lookout`).
//!
//! A line forgotten or always shown is named by words in it: the newest
//! line the lookout showed this character that holds them, or the newest of
//! all with none.

use std::sync::Arc;

use hydra_session::claimant::Claimed;
use hydra_session::{Notice, NoticeKind, SessionHandle};

use crate::commands::Handler;

/// What `.lookout help` says.
const HELP: &[&str] = &[
    "lookout                 how much it has learned, and its choices",
    "lookout forget [words]  the newest line it showed holding the words learned now: not shown again",
    "lookout always [words]  the newest line it showed holding the words shown always, however often it comes",
    "lookout pause           nothing read or shown, for every character, until resume",
    "lookout resume          watching again",
    "lookout off             this character's lines not read; lookout on reads them again",
    "lookout save            what it has learned written now",
    "lookout clear yes       everything it has learned forgotten: it starts again",
    "Its lines are in the lookout stream: add a window or a tab of it. Settings > Lookout has its choices; Editors > Lookout, the lines it leaves out.",
];

/// What a `.lookout` line asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    /// Its counts and choices.
    Status,
    /// What it does.
    Help,
    /// The newest line holding the words learned now.
    Forget(String),
    /// The newest line holding the words shown always.
    Always(String),
    /// Paused, or watching.
    Pause(bool),
    /// This character read, or not.
    Reads(bool),
    /// Written now.
    Save,
    /// Everything forgotten, when `yes`.
    Clear(bool),
}

/// What `rest`, the line after `lookout`, asks; `Err` says why not.
pub(crate) fn parse(rest: &str) -> Result<Asked, String> {
    let rest = rest.trim();
    let (word, after) = rest
        .split_once(char::is_whitespace)
        .map_or((rest, ""), |(word, after)| (word, after.trim()));
    Ok(match word.to_ascii_lowercase().as_str() {
        "" => Asked::Status,
        "help" => Asked::Help,
        "forget" => Asked::Forget(after.to_owned()),
        "always" => Asked::Always(after.to_owned()),
        "pause" => Asked::Pause(true),
        "resume" => Asked::Pause(false),
        "on" => Asked::Reads(true),
        "off" => Asked::Reads(false),
        "save" => Asked::Save,
        "clear" => Asked::Clear(after.eq_ignore_ascii_case("yes")),
        _ => {
            return Err(format!(
                "I do not know lookout {word}. lookout help lists what it can do."
            ));
        }
    })
}

/// What `asked` does for `name`, a character of `instance`, its lookout
/// kept in `dir`: the lines to say.
///
/// # Errors
///
/// Why it could not be done.
pub(crate) fn answer(
    dir: &std::path::Path,
    (instance, name): (&str, &str),
    asked: &Asked,
) -> Result<Vec<String>, String> {
    let shared = hydra_lookout::open(dir, instance);
    match asked {
        Asked::Help => Ok(HELP.iter().map(|line| (*line).to_owned()).collect()),
        Asked::Status => {
            let lookout = hydra_lookout::lock(&shared);
            let counts = lookout.counts();
            let settings = lookout.settings();
            let mut lines = vec![format!(
                "{} learned, {} still learning; learned after {} occasions.",
                counts.learned, counts.learning, settings.occasions
            )];
            if settings.paused {
                lines.push("Paused: lookout resume to watch again.".to_owned());
            } else if !lookout.reads(name) {
                lines.push(format!(
                    "{name}'s lines are not read: lookout on reads them."
                ));
            } else {
                lines.push(format!("Watching {name}'s lines."));
            }
            Ok(lines)
        }
        Asked::Forget(words) => {
            let forgotten = hydra_lookout::lock(&shared).forget(name, words);
            forgotten
                .map(|line| vec![format!("Not shown again: {line}")])
                .ok_or_else(|| shown_none(words))
        }
        Asked::Always(words) => {
            let always = hydra_lookout::lock(&shared).always(name, words)?;
            always
                .map(|line| vec![format!("Shown always: {line}")])
                .ok_or_else(|| shown_none(words))
        }
        Asked::Pause(paused) => {
            let said = hydra_board::lookout::change(
                dir,
                "paused",
                Some(if *paused { "on" } else { "off" }),
            )?;
            Ok(vec![said])
        }
        Asked::Reads(reads) => {
            let mut settings = hydra_lookout::Settings::read(dir)?;
            settings.set_reads(name, *reads);
            settings.write(dir)?;
            hydra_lookout::reload(dir);
            Ok(vec![if *reads {
                format!("{name}'s lines are read.")
            } else {
                format!("{name}'s lines are not read.")
            }])
        }
        Asked::Save => {
            hydra_lookout::lock(&shared).write()?;
            Ok(vec!["What the lookout has learned is written.".to_owned()])
        }
        Asked::Clear(false) => Ok(vec![
            "That forgets everything the lookout has learned, for every character of this game: \
             lookout clear yes to do it."
                .to_owned(),
        ]),
        Asked::Clear(true) => {
            let mut lookout = hydra_lookout::lock(&shared);
            lookout.clear();
            lookout.write()?;
            Ok(vec![
                "The lookout has forgotten everything: it learns again.".to_owned(),
            ])
        }
    }
}

/// Why nothing was named by `words`.
fn shown_none(words: &str) -> String {
    if words.trim().is_empty() {
        "The lookout has shown this character no line lately.".to_owned()
    } else {
        format!("The lookout has shown this character no line lately holding {words}.")
    }
}

/// The family: `lookout`, for the character `roster_name` names on `handle`.
pub(crate) fn family(handle: SessionHandle, roster_name: String) -> Handler {
    Arc::new(move |line: &str, _| {
        let line = line.trim();
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        if !word.eq_ignore_ascii_case("lookout") {
            return None;
        }
        let said = parse(rest).and_then(|asked| {
            let who = crate::pages::who(&roster_name)?;
            answer(&crate::account::data_dir(), who, &asked).map(|lines| (asked, lines))
        });
        let notice = match said {
            Ok((Asked::Help, lines)) => crate::commands::table_or_help(lines, HELP),
            Ok((_, lines)) => Notice::prose(NoticeKind::Info, lines),
            Err(why) => Notice::line(NoticeKind::Error, why),
        };
        handle.say(notice.answering());
        Some(Claimed::Done)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_word_is_read() {
        assert_eq!(parse(""), Ok(Asked::Status));
        assert_eq!(
            parse("forget the squirrel"),
            Ok(Asked::Forget("the squirrel".to_owned()))
        );
        assert_eq!(parse("always"), Ok(Asked::Always(String::new())));
        assert_eq!(parse("pause"), Ok(Asked::Pause(true)));
        assert_eq!(parse("off"), Ok(Asked::Reads(false)));
        assert_eq!(parse("clear"), Ok(Asked::Clear(false)));
        assert_eq!(parse("clear yes"), Ok(Asked::Clear(true)));
        assert!(parse("dance").is_err());
    }

    #[test]
    fn a_character_turned_off_and_on_is_kept() {
        let dir = std::env::temp_dir().join(format!("hydra-table-lookout-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let who = ("tablecommand", "Zoleta");
        assert!(answer(&dir, who, &Asked::Reads(false)).is_ok());
        assert!(
            hydra_lookout::Settings::read(&dir)
                .unwrap()
                .is_off("Zoleta")
        );
        assert!(answer(&dir, who, &Asked::Reads(true)).is_ok());
        assert!(
            !hydra_lookout::Settings::read(&dir)
                .unwrap()
                .is_off("Zoleta")
        );
        assert!(
            answer(&dir, who, &Asked::Forget("nothing".to_owned())).is_err(),
            "no line shown to name"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
