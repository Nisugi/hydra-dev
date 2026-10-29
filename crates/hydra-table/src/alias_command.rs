//! `.alias`: the aliases on the command line (`hydra_session::alias`).
//!
//! - `add <trigger> = <target>` (or `set`), `--global` for everyone's: kept,
//!   or a trigger already there given the new target;
//! - `remove <trigger>` (or `rem`, `del`, `delete`), `--global` for
//!   everyone's;
//! - `list`: everyone's, then this character's.
//!
//! They live in `aliases.json` in the data folder, which each character's
//! session reads again whenever it changes: an alias kept is typed with at
//! once, on every character it is for.

use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;

use hydra_session::alias::{self, AliasFile, Whose};
use hydra_session::claimant::Claimed;
use hydra_session::{Notice, NoticeKind, SessionHandle};

/// What `.alias help` says.
const HELP: &[&str] = &[
    "alias add <trigger> = <target>            an alias of this character's; add --global for everyone's",
    "alias remove <trigger>                    take one away; remove --global for everyone's",
    "alias list                                everyone's and this character's",
    "alias edit [trigger]                      the Aliases editor, in a window, at the trigger",
    "A line typed that starts with a trigger is sent as its target instead:",
    "  a comma or \\r between two commands, s1.5 a wait of a second and a half, rt and ct the clock's, and \\? what was typed",
    "  after the trigger, \\1 \\2... its first, second... word. With no \\?, a one-command target has it put after it.",
    "Typed with Hydra's symbol too, .s sword back, when the word is not one of Hydra's commands.",
    "Examples: alias add ls = look    alias add zap = prep 901\\rcast \\?",
    "Aliases are kept in aliases.json in Hydra's data folder.",
];

/// What a line of `.alias` asks.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    Help,
    List,
    Add {
        global: bool,
        trigger: String,
        target: String,
    },
    Remove {
        global: bool,
        trigger: String,
    },
}

/// `words` less a leading `--global`, and whether it had one.
fn global(words: &str) -> (bool, &str) {
    let words = words.trim();
    match words.strip_prefix("--global") {
        Some(rest) if rest.is_empty() || rest.starts_with(char::is_whitespace) => {
            (true, rest.trim_start())
        }
        _ => (false, words),
    }
}

/// `line`, without its symbol, as `.alias`: `None` when it is not one, an
/// error when it says what it cannot.
fn parse(line: &str) -> Option<Result<Asked, String>> {
    let line = line.trim();
    let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    if !word.eq_ignore_ascii_case("alias") {
        return None;
    }
    // `--global` may come before the verb as well as after it.
    let (before, rest) = global(rest);
    let (verb, rest) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    let (after, rest) = global(rest);
    let global = before || after;
    Some(match verb.to_ascii_lowercase().as_str() {
        "" | "help" => Ok(Asked::Help),
        "list" => Ok(Asked::List),
        "add" | "set" => match rest.split_once('=') {
            Some((trigger, target)) if !trigger.trim().is_empty() && !target.trim().is_empty() => {
                Ok(Asked::Add {
                    global,
                    trigger: trigger.trim().to_owned(),
                    target: target.trim().to_owned(),
                })
            }
            _ => Err(format!("say it as `alias {verb} <trigger> = <target>`.")),
        },
        "remove" | "rem" | "del" | "delete" if rest.is_empty() => {
            Err(format!("say which, as `alias {verb} <trigger>`."))
        }
        "remove" | "rem" | "del" | "delete" => Ok(Asked::Remove {
            global,
            trigger: rest.to_owned(),
        }),
        other => Err(format!(
            "there is no `alias {other}`; `alias help` lists what there is."
        )),
    })
}

/// `.alias` on the command line of the character the roster calls
/// `roster_name` (`GAME:Name`), saying what it did on `handle`.
pub(crate) fn family(handle: SessionHandle, roster_name: String) -> crate::commands::Handler {
    Arc::new(move |line: &str, _| {
        let asked = parse(line)?;
        let table = matches!(asked, Ok(Asked::Help | Asked::List));
        let said = asked.and_then(|asked| {
            let own = own_key(&roster_name)?;
            run(&crate::account::data_dir(), &own, asked)
        });
        let notice = match said {
            Ok(lines) if table => crate::commands::table_or_help(lines, HELP),
            Ok(lines) => Notice::prose(NoticeKind::Info, lines),
            Err(why) => Notice::line(NoticeKind::Error, format!("Aliases: {why}")),
        };
        handle.say(notice.answering());
        Some(Claimed::Done)
    })
}

/// The aliases file's key of the character the roster calls `roster_name`.
pub(crate) fn own_key(roster_name: &str) -> Result<String, String> {
    let (game, name) = roster_name
        .split_once(':')
        .ok_or_else(|| format!("{roster_name} is not a character's name."))?;
    let instance = hydra_net::instance(game).ok_or_else(|| format!("{game} is not a game."))?;
    Ok(alias::character(instance, name))
}

/// Do what was `asked` for the character keyed `own`, the aliases file in
/// the data folder `dir`. What to say, a line each.
fn run(dir: &Path, own: &str, asked: Asked) -> Result<Vec<String>, String> {
    let whose = |global: bool| {
        if global {
            Whose::Everyone
        } else {
            Whose::Own(own)
        }
    };
    let one = |said: String| vec![format!("Aliases: {said}")];
    Ok(match asked {
        Asked::Help => HELP.iter().map(|&line| line.to_owned()).collect(),
        Asked::List => list(&AliasFile::load(dir)?, own),
        Asked::Add {
            global,
            trigger,
            target,
        } => {
            let was = alias::change(dir, |file| file.put(whose(global), &trigger, &target))?;
            let whose = if global {
                "everyone's"
            } else {
                "this character's"
            };
            one(match was {
                Some(was) => format!("{trigger} is now {target} (it was {was})."),
                None => format!("{trigger} is kept, {whose}: {target}."),
            })
        }
        Asked::Remove { global, trigger } => {
            let gone = alias::change(dir, |file| Ok(file.remove(whose(global), &trigger)))?;
            one(match gone {
                Some((trigger, target)) => format!("{trigger} ({target}) is taken away."),
                None if global => format!("No alias of everyone's is called {trigger}."),
                None => format!("No alias of this character's is called {trigger}."),
            })
        }
    })
}

/// Everyone's aliases, then the character keyed `own`'s, each trigger and
/// its target in columns.
fn list(file: &AliasFile, own: &str) -> Vec<String> {
    let mut lines = Vec::new();
    for (heading, whose) in [
        ("Everyone's aliases:", Whose::Everyone),
        ("This character's aliases:", Whose::Own(own)),
    ] {
        lines.push(heading.to_owned());
        let aliases = file.of(whose).filter(|aliases| !aliases.is_empty());
        let Some(aliases) = aliases else {
            lines.push("  (none)".to_owned());
            continue;
        };
        let wide = aliases
            .keys()
            .map(|trigger| trigger.chars().count())
            .max()
            .unwrap_or(0);
        for (trigger, target) in aliases {
            let mut line = String::new();
            let _ = write!(line, "  {trigger:wide$}  {target}");
            lines.push(line);
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_parse() {
        assert_eq!(parse("look"), None);
        assert_eq!(parse("alias"), Some(Ok(Asked::Help)));
        assert_eq!(parse("ALIAS list"), Some(Ok(Asked::List)));
        assert_eq!(
            parse("alias add zap = prep 901\\rcast \\?"),
            Some(Ok(Asked::Add {
                global: false,
                trigger: "zap".to_owned(),
                target: "prep 901\\rcast \\?".to_owned(),
            }))
        );
        for line in ["alias add --global ls = look", "alias --global set ls=look"] {
            assert_eq!(
                parse(line),
                Some(Ok(Asked::Add {
                    global: true,
                    trigger: "ls".to_owned(),
                    target: "look".to_owned(),
                })),
                "{line}"
            );
        }
        assert_eq!(
            parse("alias del --global ls"),
            Some(Ok(Asked::Remove {
                global: true,
                trigger: "ls".to_owned(),
            }))
        );
        assert!(matches!(parse("alias add ls"), Some(Err(_))));
        assert!(matches!(parse("alias add = look"), Some(Err(_))));
        assert!(matches!(parse("alias remove"), Some(Err(_))));
        assert!(matches!(parse("alias frob"), Some(Err(_))));
        assert_eq!(own_key("GS3:Ashryn"), Ok("Prime_Ashryn".to_owned()));
    }

    /// Kept, changed, listed and taken away, everyone's and the
    /// character's apart.
    #[test]
    fn aliases_are_kept_listed_and_taken_away() {
        let dir = std::env::temp_dir().join(format!("hydra-alias-cmd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let me = "Prime_Ashryn";
        let add = |global, trigger: &str, target: &str| {
            run(
                &dir,
                me,
                Asked::Add {
                    global,
                    trigger: trigger.to_owned(),
                    target: target.to_owned(),
                },
            )
        };
        assert_eq!(
            add(false, "zap", "cast \\?").unwrap(),
            ["Aliases: zap is kept, this character's: cast \\?."]
        );
        assert_eq!(
            add(false, "ZAP", "prep 901\\rcast \\?").unwrap(),
            ["Aliases: ZAP is now prep 901\\rcast \\? (it was cast \\?)."]
        );
        add(true, "ls", "look").unwrap();
        assert!(add(true, "slow", "look\\rs90").is_err(), "a wait too long");
        assert_eq!(
            run(&dir, me, Asked::List).unwrap(),
            [
                "Everyone's aliases:",
                "  ls  look",
                "This character's aliases:",
                "  zap  prep 901\\rcast \\?",
            ]
        );
        assert_eq!(
            run(&dir, "Prime_Other", Asked::List).unwrap()[3],
            "  (none)",
            "another's are its own"
        );
        let remove = |global, trigger: &str| {
            run(
                &dir,
                me,
                Asked::Remove {
                    global,
                    trigger: trigger.to_owned(),
                },
            )
        };
        assert_eq!(
            remove(false, "ls").unwrap(),
            ["Aliases: No alias of this character's is called ls."]
        );
        assert_eq!(
            remove(true, "ls").unwrap(),
            ["Aliases: ls (look) is taken away."]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
