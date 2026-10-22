//! `.theme`: the themes on the command line.
//!
//! - `.theme list`: every theme there is, and the one this character's
//!   window wears.
//! - `.theme mine <name>` and `.theme mine off`: this character's own theme,
//!   worn by its play window in place of Hydra's; `.theme accent <#rrggbb>`
//!   and `.theme accent off`: its own accent. Both through the *Theme*
//!   page's writer ([`crate::pages`]).
//! - `.theme import <file> [as <name>]`: the preset colours of a Wrayth
//!   settings file or skin (`.skn`) as a theme over Despana in the themes
//!   folder, named for the file unless said; a theme already there is never
//!   written over.
//!
//! Hydra's own theme is chosen on Hydra's *Hub* page; this does not reach
//! it.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hydra_session::claimant::Claimed;
use hydra_session::{Notice, NoticeKind, SessionHandle};
use hydra_ui::settings::Change;
use hydra_ui::theme::{Chosen, Themes};

/// What `.theme help` says.
const HELP: &[&str] = &[
    "theme list                       every theme, and the one this window wears",
    "theme mine <name> | off          this character's own theme, for its window",
    "theme accent <#rrggbb> | off     its own accent colour",
    "theme import <file> [as <name>]  a Wrayth settings file's or skin's colours as a theme",
    "Hydra's own theme is chosen in Settings, on Hydra's Hub page.",
];

/// What a line of `.theme` asks.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    Help,
    List,
    Mine(Option<String>),
    Accent(Option<String>),
    Import { file: PathBuf, name: Option<String> },
}

/// `line`, without its symbol, as `.theme`: `None` when it is not one, an
/// error when it says what it cannot.
fn parse(line: &str) -> Option<Result<Asked, String>> {
    let line = line.trim();
    let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    if !word.eq_ignore_ascii_case("theme") {
        return None;
    }
    let rest = rest.trim();
    let (verb, rest) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    let rest = rest.trim();
    let off = |what: &str| (!what.eq_ignore_ascii_case("off")).then(|| what.to_owned());
    Some(match verb.to_ascii_lowercase().as_str() {
        "" | "help" => Ok(Asked::Help),
        "list" => Ok(Asked::List),
        "mine" if rest.is_empty() => {
            Err("say which, as `theme mine <name>`, or `theme mine off`.".to_owned())
        }
        "mine" => Ok(Asked::Mine(off(rest))),
        "accent" if rest.is_empty() => {
            Err("say which colour, as `theme accent #c9733a`, or `theme accent off`.".to_owned())
        }
        "accent" => Ok(Asked::Accent(off(rest))),
        "import" if rest.is_empty() => Err("say which file, as `theme import <file>`.".to_owned()),
        "import" => {
            let (file, name) = match rest.rsplit_once(" as ") {
                Some((file, name)) if !name.trim().is_empty() => {
                    (file, Some(name.trim().to_owned()))
                }
                _ => (rest, None),
            };
            Ok(Asked::Import {
                file: PathBuf::from(file.trim().trim_matches('"')),
                name,
            })
        }
        other => Err(format!(
            "there is no `theme {other}`; `theme help` lists them."
        )),
    })
}

/// `.theme` on the command line of the character the roster calls
/// `roster_name` (`GAME:Name`), saying what it did on `handle`.
pub(crate) fn family(handle: SessionHandle, roster_name: String) -> crate::commands::Handler {
    Arc::new(move |line: &str, _| {
        let asked = parse(line)?;
        let dir = crate::account::data_dir();
        // The usage has columns; everything else is a sentence.
        let table = matches!(asked, Ok(Asked::Help));
        let said = asked.and_then(|asked| run(&dir, &roster_name, asked));
        let notice = match said {
            Ok(lines) if table => Notice::table(NoticeKind::Info, lines),
            Ok(lines) => Notice::prose(NoticeKind::Info, lines),
            Err(why) => Notice::line(NoticeKind::Error, format!("Theme: {why}")),
        };
        handle.say_unlogged(notice.answering());
        Some(Claimed::Done)
    })
}

/// Do what was `asked` for `character`, its files in `dir`, the data
/// folder. What to say, a line each.
fn run(dir: &Path, character: &str, asked: Asked) -> Result<Vec<String>, String> {
    let change = |key: &str, to: Option<String>| {
        let done = crate::pages::apply(
            dir,
            &Change {
                character: character.to_owned(),
                page: crate::pages::THEME.to_owned(),
                key: key.to_owned(),
                to,
            },
        );
        vec![format!("Theme: {}", done.said)]
    };
    Ok(match asked {
        Asked::Help => HELP.iter().map(|&line| line.to_owned()).collect(),
        Asked::List => vec![list(dir, character)],
        Asked::Mine(None) => change("theme", None),
        Asked::Mine(Some(wanted)) => {
            let name = Themes::load(&dir.join("themes"))
                .get(&wanted)
                .map(|theme| theme.name.clone())
                .ok_or_else(|| format!("there is no theme {wanted}; `theme list` names them."))?;
            change("theme", Some(name))
        }
        Asked::Accent(colour) => change("accent", colour),
        Asked::Import { file, name } => vec![format!(
            "Theme: {}",
            hydra_ui::theme::import_wrayth(&dir.join("themes"), &file, name.as_deref())?.1
        )],
    })
}

/// Every theme, and what `character`'s window wears.
fn list(dir: &Path, character: &str) -> String {
    let themes = Themes::load(&dir.join("themes"));
    let chosen: Chosen = crate::pages::chosen(dir, character);
    let mut said = format!("Theme: there are {}.", themes.names().join(", "));
    match &chosen.theme {
        Some(theme) => {
            let _ = write!(said, " This window wears {theme}.");
        }
        None => said.push_str(" This window wears Hydra's own."),
    }
    if let Some(accent) = &chosen.accent {
        let _ = write!(said, " Its accent is {accent}.");
    }
    for problem in &themes.problems {
        let _ = write!(said, " A file does not read: {problem}.");
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_parse() {
        assert_eq!(parse("look"), None);
        assert_eq!(parse("theme"), Some(Ok(Asked::Help)));
        assert_eq!(parse("Theme list"), Some(Ok(Asked::List)));
        assert_eq!(
            parse("theme mine Light"),
            Some(Ok(Asked::Mine(Some("Light".to_owned()))))
        );
        assert_eq!(parse("theme mine off"), Some(Ok(Asked::Mine(None))));
        assert_eq!(
            parse("theme accent #c9733a"),
            Some(Ok(Asked::Accent(Some("#c9733a".to_owned()))))
        );
        assert_eq!(
            parse("theme import \"E:/skins/storm.skn\" as Storm"),
            Some(Ok(Asked::Import {
                file: PathBuf::from("E:/skins/storm.skn"),
                name: Some("Storm".to_owned())
            }))
        );
        assert_eq!(
            parse("theme import C:/me/wrayth.xml"),
            Some(Ok(Asked::Import {
                file: PathBuf::from("C:/me/wrayth.xml"),
                name: None
            }))
        );
        for bad in ["theme mine", "theme accent", "theme import", "theme fly"] {
            assert!(matches!(parse(bad), Some(Err(_))), "{bad}");
        }
    }

    #[test]
    fn mine_and_accent_go_through_the_theme_page() {
        let dir = std::env::temp_dir().join(format!("hydra-theme-command-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let who = "GS3:Ashryn";
        assert!(run(&dir, who, Asked::Mine(Some("Nope".to_owned()))).is_err());
        let said = run(&dir, who, Asked::Mine(Some("light".to_owned()))).unwrap();
        assert_eq!(said, ["Theme: Ashryn's window wears Light."]);
        run(&dir, who, Asked::Accent(Some("#c9733a".to_owned()))).unwrap();
        let listed = list(&dir, who);
        assert!(listed.contains("wears Light"), "{listed}");
        assert!(listed.contains("#c9733a"), "{listed}");
        run(&dir, who, Asked::Mine(None)).unwrap();
        assert!(list(&dir, who).contains("Hydra's own"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
