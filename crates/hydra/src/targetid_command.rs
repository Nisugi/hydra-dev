//! `.targetid`: whether each creature's tag is shown after its name (the
//! author, 2026-10-02: *"targetid, just the switch for now"*). `.targetid`
//! alone switches it; `.targetid on`, `off` and `status`. Kept in the
//! character's settings file through its General page's writer
//! ([`crate::pages`]), which the window reads.
//!
//! Blueprint: Cena's `crates/cena/src/targetid.rs`, its switch alone.

use std::path::Path;
use std::sync::Arc;

use hydra_session::claimant::Claimed;
use hydra_session::{Notice, NoticeKind, SessionHandle};
use hydra_ui::settings::Change;

/// What `.targetid` asks.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    /// Switch it the other way.
    Flip,
    /// On or off.
    Set(bool),
    /// Say which.
    Status,
}

/// `line`, without its symbol, as `.targetid`: `None` when it is not one,
/// an error when it says what it cannot.
fn parse(line: &str) -> Option<Result<Asked, String>> {
    let mut words = line.split_whitespace();
    if !words.next()?.eq_ignore_ascii_case("targetid") {
        return None;
    }
    Some(
        match (words.next().map(str::to_ascii_lowercase), words.next()) {
            (None, _) => Ok(Asked::Flip),
            (Some(word), None) => match word.as_str() {
                "on" => Ok(Asked::Set(true)),
                "off" => Ok(Asked::Set(false)),
                "status" => Ok(Asked::Status),
                _ => Err(format!(
                    "`{word}` is not a word it knows: targetid [on|off|status]."
                )),
            },
            _ => Err("targetid takes one word: on, off or status.".to_owned()),
        },
    )
}

/// `.targetid` on the command line of the character the roster calls
/// `roster_name` (`GAME:Name`), saying what it did on `handle`.
pub(crate) fn family(handle: SessionHandle, roster_name: String) -> crate::commands::Handler {
    Arc::new(move |line: &str, _| {
        let said =
            parse(line)?.and_then(|asked| run(&crate::account::data_dir(), &roster_name, &asked));
        let notice = match said {
            Ok(said) => Notice::line(NoticeKind::Info, format!("Targetid: {said}")),
            Err(why) => Notice::line(NoticeKind::Error, format!("Targetid: {why}")),
        };
        handle.say_unlogged(notice.answering());
        Some(Claimed::Done)
    })
}

/// Do what was `asked` for `character`, its file in `dir`, the data folder.
fn run(dir: &Path, character: &str, asked: &Asked) -> Result<String, String> {
    let shown = crate::pages::targetid(dir, character)
        .enabled
        .unwrap_or(false);
    let on = match asked {
        Asked::Status => {
            return Ok(if shown {
                "creature tags are shown.".to_owned()
            } else {
                "creature tags are not shown.".to_owned()
            });
        }
        Asked::Flip => !shown,
        Asked::Set(on) => *on,
    };
    let done = crate::pages::apply(
        dir,
        &Change {
            character: character.to_owned(),
            page: crate::pages::GENERAL.to_owned(),
            key: "targetid".to_owned(),
            to: Some(if on { "on" } else { "off" }.to_owned()),
        },
    );
    let now = crate::pages::targetid(dir, character).enabled == Some(on);
    if now {
        Ok(done.said.to_lowercase())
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
        assert_eq!(parse("targetid"), Some(Ok(Asked::Flip)));
        assert_eq!(parse("TargetID on"), Some(Ok(Asked::Set(true))));
        assert_eq!(parse("targetid off"), Some(Ok(Asked::Set(false))));
        assert_eq!(parse("targetid status"), Some(Ok(Asked::Status)));
        assert!(matches!(parse("targetid maybe"), Some(Err(_))));
        assert!(matches!(parse("targetid on now"), Some(Err(_))));
    }

    /// Off until asked; switched, set and said, and kept in the
    /// character's file.
    #[test]
    fn the_switch_is_kept_in_the_characters_file() {
        let dir = std::env::temp_dir().join(format!("hydra-targetid-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let who = "GS3:Ashryn";
        assert_eq!(
            run(&dir, who, &Asked::Status).unwrap(),
            "creature tags are not shown."
        );
        assert_eq!(
            run(&dir, who, &Asked::Flip).unwrap(),
            "creature tags are shown."
        );
        assert!(crate::pages::targetid(&dir, who).style().is_some());
        assert_eq!(
            run(&dir, who, &Asked::Set(false)).unwrap(),
            "creature tags are not shown."
        );
        assert_eq!(
            run(&dir, who, &Asked::Flip).unwrap(),
            "creature tags are shown."
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
