//! `.sorter`: whether a look in or on a container is shown sorted by item
//! type, and how wide its columns are. `.sorter` alone switches it;
//! `.sorter on`, `off` and `status`; `.sorter width=<n>` lays the sorted
//! look out in columns `n` characters wide, `width=nil` (or `0`) as a
//! list; `.sorter long` names each thing in full, its article and what
//! follows its name, and `.sorter short` by its name alone. Kept in the
//! character's settings file through its General page's
//! writer ([`crate::pages`]), which the window reads.

use std::path::Path;
use std::sync::Arc;

use hydra_session::claimant::Claimed;
use hydra_session::{Notice, NoticeKind, SessionHandle};
use hydra_ui::settings::Change;
use hydra_ui::sorter::{Layout, Sorted};

/// What `.sorter` asks.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    /// Switch it the other way.
    Flip,
    /// On or off.
    Set(bool),
    /// Say which.
    Status,
    /// Columns this wide; 0, a list.
    Width(u16),
    /// Long names, or short.
    Long(bool),
}

/// `line`, without its symbol, as `.sorter`: `None` when it is not one,
/// an error when it says what it cannot.
fn parse(line: &str) -> Option<Result<Asked, String>> {
    let mut words = line.split_whitespace();
    if !words.next()?.eq_ignore_ascii_case("sorter") {
        return None;
    }
    Some(
        match (words.next().map(str::to_ascii_lowercase), words.next()) {
            (None, _) => Ok(Asked::Flip),
            (Some(word), None) => match word.as_str() {
                "on" => Ok(Asked::Set(true)),
                "off" => Ok(Asked::Set(false)),
                "status" => Ok(Asked::Status),
                "long" => Ok(Asked::Long(true)),
                "short" => Ok(Asked::Long(false)),
                _ => match word.strip_prefix("width=") {
                    Some("nil" | "none" | "off") => Ok(Asked::Width(0)),
                    Some(width) => width.parse::<u16>().map(Asked::Width).map_err(|_| {
                        format!("`{width}` is not a width: a whole number of characters, or nil.")
                    }),
                    None => Err(format!(
                        "`{word}` is not a word it knows: sorter [on|off|status|long|short|width=<n>]."
                    )),
                },
            },
            _ => {
                Err("sorter takes one word: on, off, status, long, short or width=<n>.".to_owned())
            }
        },
    )
}

/// `.sorter` on the command line of the character the roster calls
/// `roster_name` (`GAME:Name`), saying what it did on `handle`.
pub(crate) fn family(handle: SessionHandle, roster_name: String) -> crate::commands::Handler {
    Arc::new(move |line: &str, _| {
        let said =
            parse(line)?.and_then(|asked| run(&crate::account::data_dir(), &roster_name, &asked));
        let notice = match said {
            Ok(said) => Notice::line(NoticeKind::Info, format!("Sorter: {said}")),
            Err(why) => Notice::line(NoticeKind::Error, format!("Sorter: {why}")),
        };
        handle.say_unlogged(notice.answering());
        Some(Claimed::Done)
    })
}

/// How the sorter stands for `character`, in words.
fn status(dir: &Path, character: &str) -> String {
    let Some(Sorted { layout, long_names }) = crate::pages::sorting(dir, character).sorted() else {
        return "container looks are shown as the game sends them.".to_owned();
    };
    let names = if long_names { "long" } else { "short" };
    match layout {
        Layout::List => format!("container looks are sorted, as a list, names {names}."),
        Layout::Columns(width) => format!(
            "container looks are sorted, in columns {width} characters wide, names {names}."
        ),
    }
}

/// Do what was `asked` for `character`, its file in `dir`, the data folder.
fn run(dir: &Path, character: &str, asked: &Asked) -> Result<String, String> {
    let was = crate::pages::sorting(dir, character);
    let switch = |on: bool| ("sorter", if on { "on" } else { "off" }.to_owned());
    let (key, to) = match asked {
        Asked::Status => return Ok(status(dir, character)),
        Asked::Flip => switch(!was.enabled.unwrap_or(false)),
        Asked::Set(on) => switch(*on),
        Asked::Width(width) => ("sorter_width", width.to_string()),
        Asked::Long(long) => ("sorter_long", if *long { "on" } else { "off" }.to_owned()),
    };
    let done = crate::pages::apply(
        dir,
        &Change {
            character: character.to_owned(),
            page: crate::pages::GENERAL.to_owned(),
            key: key.to_owned(),
            to: Some(to),
        },
    );
    let now = crate::pages::sorting(dir, character);
    let kept = match asked {
        Asked::Status => true,
        Asked::Flip => now.enabled == Some(!was.enabled.unwrap_or(false)),
        Asked::Set(on) => now.enabled == Some(*on),
        Asked::Width(width) => now.width.unwrap_or(0) == *width,
        Asked::Long(long) => now.long_names.unwrap_or(true) == *long,
    };
    if kept {
        Ok(status(dir, character))
    } else {
        Err(done.said)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_parse() {
        assert_eq!(parse("look"), None);
        assert_eq!(parse("sorter"), Some(Ok(Asked::Flip)));
        assert_eq!(parse("Sorter on"), Some(Ok(Asked::Set(true))));
        assert_eq!(parse("sorter off"), Some(Ok(Asked::Set(false))));
        assert_eq!(parse("sorter status"), Some(Ok(Asked::Status)));
        assert_eq!(parse("sorter width=80"), Some(Ok(Asked::Width(80))));
        assert_eq!(parse("sorter short"), Some(Ok(Asked::Long(false))));
        assert_eq!(parse("sorter long"), Some(Ok(Asked::Long(true))));
        assert_eq!(parse("sorter width=nil"), Some(Ok(Asked::Width(0))));
        assert!(matches!(parse("sorter width=wide"), Some(Err(_))));
        assert!(matches!(parse("sorter maybe"), Some(Err(_))));
        assert!(matches!(parse("sorter on now"), Some(Err(_))));
    }

    /// Off until asked; switched, set, widened and said, and kept in the
    /// character's file.
    #[test]
    fn the_switch_and_width_are_kept_in_the_characters_file() {
        let dir = std::env::temp_dir().join(format!("hydra-sorter-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let who = "GS3:Ashryn";
        assert_eq!(
            run(&dir, who, &Asked::Status).unwrap(),
            "container looks are shown as the game sends them."
        );
        assert_eq!(
            run(&dir, who, &Asked::Flip).unwrap(),
            "container looks are sorted, as a list, names long."
        );
        assert_eq!(
            run(&dir, who, &Asked::Width(80)).unwrap(),
            "container looks are sorted, in columns 80 characters wide, names long."
        );
        assert_eq!(
            run(&dir, who, &Asked::Set(false)).unwrap(),
            "container looks are shown as the game sends them."
        );
        assert_eq!(
            run(&dir, who, &Asked::Flip).unwrap(),
            "container looks are sorted, in columns 80 characters wide, names long."
        );
        assert_eq!(
            run(&dir, who, &Asked::Width(0)).unwrap(),
            "container looks are sorted, as a list, names long."
        );
        assert_eq!(
            run(&dir, who, &Asked::Long(false)).unwrap(),
            "container looks are sorted, as a list, names short."
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
