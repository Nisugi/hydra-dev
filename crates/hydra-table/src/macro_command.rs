//! `.macro`: the player's macros (`hydra_ui::macros`), from the command
//! line, a Lich script or a key.
//!
//! `.macro <name>` runs one: the line is claimed here and never reaches
//! the game, and the window, which hears every line claimed, runs the
//! macro on its character with the character's world in view, as it
//! presses a hotbar's button. `.macro` alone lists them, `.macro show
//! <name>` says one, and `.macro alias <name> <word>` makes `<word>` an
//! alias that runs it, saying so when the word is taken.

use std::sync::Arc;

use hydra_session::alias::{self, Whose};
use hydra_session::claimant::Claimed;
use hydra_session::{Notice, NoticeKind, SessionHandle};

use crate::commands::Handler;

/// What `.macro help` says.
const HELP: &[&str] = &[
    "macro <name>            run it: its commands, when its condition holds",
    "macro                   every macro, with its commands, key and alias word",
    "macro show <name>       one macro, whole",
    "macro alias <name> <word>  a word that runs it from the command line, kept as an alias",
    "Macros are kept in macros.toml in Hydra's data folder, and beside a character's layout for its own.",
    "The commands: a comma or a line between them, s1.5 a wait, rt and ct the clock's, and the behaviour words. Settings, on the Macros page, is the editor.",
];

/// What a `.macro` line asks of the command line itself; a run is the
/// window's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    /// What it does.
    Help,
    /// Every macro.
    List,
    /// One macro.
    Show(String),
    /// An alias word for one.
    Alias { name: String, word: String },
    /// Run one: the window's.
    Run,
}

/// What `rest`, the line after `macro`, asks.
pub(crate) fn parse(rest: &str) -> Asked {
    let rest = rest.trim();
    if rest.is_empty() {
        return Asked::List;
    }
    let (word, after) = rest
        .split_once(char::is_whitespace)
        .map_or((rest, ""), |(word, after)| (word, after.trim()));
    match word.to_ascii_lowercase().as_str() {
        "help" => Asked::Help,
        "list" => Asked::List,
        "show" if !after.is_empty() => Asked::Show(after.to_owned()),
        "alias" => match after.split_once(char::is_whitespace) {
            Some((name, word)) if !word.trim().is_empty() => Asked::Alias {
                name: name.to_owned(),
                word: word.trim().to_owned(),
            },
            _ => Asked::Help,
        },
        _ => Asked::Run,
    }
}

/// The lines `.macro` says of `file`, every macro in a line.
fn listed(file: &hydra_ui::macros::MacroFile) -> Vec<String> {
    if file.macros.is_empty() {
        return vec!["No macros yet: macros.toml in the data folder holds them.".to_owned()];
    }
    file.macros
        .iter()
        .map(|made| {
            let mut said = format!("{:<14} {}", made.name, made.chain);
            if let Some(key) = &made.key {
                use std::fmt::Write as _;
                let _ = write!(said, "  [{key}");
                if let Some(set) = made.set {
                    let _ = write!(said, " in set {set}");
                }
                said.push(']');
            }
            if let Some(word) = &made.alias {
                use std::fmt::Write as _;
                let _ = write!(said, "  alias {word}");
            }
            said
        })
        .collect()
}

/// One macro, whole.
fn shown(made: &hydra_ui::macros::MacroDef) -> Vec<String> {
    let mut lines = vec![format!("{}: {}", made.name, made.chain)];
    if let Some(key) = &made.key {
        lines.push(match made.set {
            Some(set) => format!("  key {key}, in set {set}"),
            None => format!("  key {key}, in every set"),
        });
    }
    if let Some(word) = &made.alias {
        lines.push(format!("  alias {word}"));
    }
    if let Some(when) = &made.when {
        let when = serde_json::to_string(when).unwrap_or_default();
        lines.push(format!("  runs only when {when}"));
    }
    if let Some(after) = made.repeat_after {
        lines.push(format!("  runs again after {after:.0} s"));
    }
    if made.once_per_room {
        lines.push("  runs once a room".to_owned());
    }
    for state in &made.states {
        let does = if state.unavailable {
            "not available".to_owned()
        } else {
            state.chain.as_deref().map_or_else(
                || "its own commands".to_owned(),
                |chain| format!("runs {chain}"),
            )
        };
        let when = serde_json::to_string(&state.when).unwrap_or_default();
        lines.push(format!("  while {when}: {does}"));
    }
    lines
}

/// The family: `macro`, for the character `roster_name` names on `handle`.
pub(crate) fn family(handle: SessionHandle, roster_name: String) -> Handler {
    Arc::new(move |line: &str, _| {
        let line = line.trim();
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        if !word.eq_ignore_ascii_case("macro") {
            return None;
        }
        let asked = parse(rest);
        if asked == Asked::Run {
            // The window's: it hears the line claimed and runs the macro.
            return Some(Claimed::Done);
        }
        let said = answer(&handle, &roster_name, &asked);
        let notice = match said {
            Ok(lines) => Notice::table(NoticeKind::Info, lines),
            Err(why) => Notice::line(NoticeKind::Error, why),
        };
        handle.say_unlogged(notice.answering());
        Some(Claimed::Done)
    })
}

/// What `asked` says, for the character `roster_name` names.
fn answer(handle: &SessionHandle, roster_name: &str, asked: &Asked) -> Result<Vec<String>, String> {
    let dir = crate::account::data_dir();
    let (instance, name) = crate::pages::who(roster_name)?;
    let (file, problems) = hydra_board::macros_for(&dir, Some(instance), name);
    match asked {
        Asked::Help => Ok(HELP.iter().map(|l| (*l).to_owned()).collect()),
        Asked::List => {
            let mut lines = listed(&file);
            lines.extend(problems);
            Ok(lines)
        }
        Asked::Show(wanted) => file
            .named(wanted)
            .map(shown)
            .ok_or_else(|| format!("There is no macro {wanted}.")),
        Asked::Alias { name, word } => {
            let made = file
                .named(name)
                .ok_or_else(|| format!("There is no macro {name}."))?;
            let symbol = handle.symbol().unwrap_or('.');
            let target = format!("{symbol}macro {}", made.name);
            let own = crate::alias_command::own_key(roster_name)?;
            let was = alias::change(&dir, |file| {
                let taken = file
                    .of(Whose::Own(&own))
                    .and_then(|aliases| aliases.get(word.as_str()))
                    .cloned();
                if let Some(taken) = taken
                    && taken != target
                {
                    return Err(format!(
                        "{word} is an alias already, for {taken}. .alias set {word} {target} overwrites it."
                    ));
                }
                file.put(Whose::Own(&own), word, &target)
            })?;
            Ok(vec![match was {
                Some(_) => format!("{word} runs the macro {} now.", made.name),
                None => format!(
                    "{word} runs the macro {}: an alias, this character's.",
                    made.name
                ),
            }])
        }
        Asked::Run => Ok(Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bare `.macro` lists, a word runs, and the rest are the command
    /// line's own.
    #[test]
    fn a_macro_line_is_read_by_its_first_word() {
        assert_eq!(parse(""), Asked::List);
        assert_eq!(parse("help"), Asked::Help);
        assert_eq!(parse("list"), Asked::List);
        assert_eq!(parse("show barrage"), Asked::Show("barrage".into()));
        assert_eq!(
            parse("alias barrage wb"),
            Asked::Alias {
                name: "barrage".into(),
                word: "wb".into()
            }
        );
        assert_eq!(parse("alias barrage"), Asked::Help);
        assert_eq!(parse("barrage"), Asked::Run);
    }

    /// The listing and the showing say a macro's commands, key and word.
    #[test]
    fn a_macro_is_listed_and_shown() {
        let file = hydra_ui::macros::MacroFile::parse(
            "[[macros]]\nname = \"barrage\"\nchain = \"stance off, rt, weapon barrage\"\nkey = \"F5\"\nset = 1\nalias = \"wb\"\n",
        )
        .expect("reads");
        let lines = listed(&file);
        assert_eq!(lines.len(), 1);
        assert!(
            lines[0].contains("[F5 in set 1]") && lines[0].contains("alias wb"),
            "{}",
            lines[0]
        );
        let one = shown(file.named("barrage").expect("named"));
        assert_eq!(one[0], "barrage: stance off, rt, weapon barrage");
        assert_eq!(one[1], "  key F5, in set 1");
        assert!(listed(&hydra_ui::macros::MacroFile::default())[0].starts_with("No macros"));
    }
}
