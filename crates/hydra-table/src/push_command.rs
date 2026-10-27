//! `.push`: the phones paired for push to phone, a test banner sent to
//! them, and one forgotten or allowed again. A phone is paired from
//! HydraFE; a trigger's *Push to phone* is what sends to them in play.

use std::sync::Arc;

use hydra_session::claimant::Claimed;
use hydra_session::{Notice, NoticeKind, SessionHandle};

use crate::commands::Handler;

/// What `.push help` says.
const HELP: &[&str] = &[
    "push                 the phones paired for push to phone",
    "push test            a test banner sent to each of them",
    "push forget <name>   that phone gets no more pushes, though it connects again",
    "push allow <name>    a phone forgotten pairs again as it next connects",
    "A phone pairs from HydraFE. A trigger sends to every paired phone when its Push to phone is set.",
];

/// What a `.push` line asks.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Asked {
    List,
    Help,
    Test,
    Forget(String),
    Allow(String),
}

fn parse(rest: &str) -> Result<Asked, String> {
    let rest = rest.trim();
    let (word, after) = rest
        .split_once(char::is_whitespace)
        .map_or((rest, ""), |(word, after)| (word, after.trim()));
    match word.to_ascii_lowercase().as_str() {
        "" => Ok(Asked::List),
        "help" => Ok(Asked::Help),
        "test" => Ok(Asked::Test),
        "forget" if !after.is_empty() => Ok(Asked::Forget(after.to_owned())),
        "forget" => Err("Push: forget which phone? push lists them.".to_owned()),
        "allow" if !after.is_empty() => Ok(Asked::Allow(after.to_owned())),
        "allow" => Err("Push: allow which phone? push lists them.".to_owned()),
        _ => Err(format!(
            "Push: `{word}` is not something it does; push help."
        )),
    }
}

/// The phones kept, a line each, and those forgotten.
fn listed(kept: &hydra_board::push::Kept) -> Vec<String> {
    let mut lines = if kept.phones.is_empty() {
        vec!["Push: no phone is paired. Pair one from HydraFE.".to_owned()]
    } else {
        let mut lines = vec![format!(
            "Push: {} phone(s), through {}.",
            kept.phones.len(),
            kept.relay.as_deref().unwrap_or(hydra_board::push::RELAY)
        )];
        lines.extend(kept.phones.iter().map(|phone| {
            let sandbox = if phone.sandbox {
                " (a build from Xcode)"
            } else {
                ""
            };
            format!("  {}{sandbox}", phone.name)
        }));
        lines
    };
    if !kept.forgotten.is_empty() {
        let names: Vec<&str> = kept
            .forgotten
            .iter()
            .map(|gone| gone.name.as_str())
            .collect();
        lines.push(format!(
            "Forgotten, until push allow <name>: {}.",
            names.join(", ")
        ));
    }
    lines
}

/// What forgetting or allowing `name` came to, said.
fn changed(asked: &Asked, data: &std::path::Path) -> String {
    match asked {
        Asked::Forget(name) => match hydra_board::push::forget_named(data, name) {
            Ok(Some(name)) => {
                format!("Push: {name} gets no more pushes; push allow {name} lets it pair again.")
            }
            Ok(None) => format!("Push: no phone is called {name}; push lists them."),
            Err(why) => why,
        },
        Asked::Allow(name) => match hydra_board::push::allow(data, name) {
            Ok(Some(name)) => format!("Push: {name} pairs again the next time it connects."),
            Ok(None) => format!("Push: no phone forgotten is called {name}."),
            Err(why) => why,
        },
        _ => String::new(),
    }
}

pub(crate) fn family(handle: SessionHandle, roster_name: String) -> Handler {
    Arc::new(move |line: &str, _| {
        let line = line.trim();
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        if !word.eq_ignore_ascii_case("push") {
            return None;
        }
        let data = crate::account::data_dir();
        let say = |notice: Notice| handle.say(notice.answering());
        match parse(rest) {
            Ok(Asked::Help) => say(Notice::help_table(NoticeKind::Info, HELP)),
            Ok(Asked::List) => say(Notice::prose(
                NoticeKind::Info,
                listed(&hydra_board::push::read(&data)),
            )),
            Ok(asked @ (Asked::Forget(_) | Asked::Allow(_))) => {
                say(Notice::line(NoticeKind::Info, changed(&asked, &data)));
            }
            Ok(Asked::Test) => {
                let kept = hydra_board::push::read(&data);
                if kept.phones.is_empty() {
                    say(Notice::line(
                        NoticeKind::Error,
                        "Push: no phone is paired. Pair one from HydraFE.",
                    ));
                    return Some(Claimed::Done);
                }
                let (game, name) = roster_name
                    .split_once(':')
                    .map_or(("", roster_name.as_str()), |(game, name)| (game, name));
                let alert = hydra_board::push::Alert {
                    title: name.to_owned(),
                    body: "A test from Hydra: push to phone works.".to_owned(),
                    character: name.to_owned(),
                    game: game.to_owned(),
                    desktop: String::new(),
                };
                say(Notice::line(
                    NoticeKind::Info,
                    format!("Push: a test sent to {} phone(s).", kept.phones.len()),
                ));
                let handle = handle.clone();
                crate::commands::spawn(async move {
                    for why in hydra_board::push::send(&data, alert).await {
                        handle.say(Notice::line(NoticeKind::Warn, format!("Push: {why}")));
                    }
                });
            }
            Err(why) => say(Notice::line(NoticeKind::Error, why)),
        }
        Some(Claimed::Done)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_word_is_read() {
        assert_eq!(parse(""), Ok(Asked::List));
        assert_eq!(parse("TEST"), Ok(Asked::Test));
        assert_eq!(
            parse("forget my iPhone"),
            Ok(Asked::Forget("my iPhone".to_owned()))
        );
        assert!(parse("forget").is_err());
        assert_eq!(parse("allow iPhone"), Ok(Asked::Allow("iPhone".to_owned())));
        assert!(parse("loudly").is_err());
    }

    #[test]
    fn no_phone_says_how_to_pair_one() {
        let said = listed(&hydra_board::push::Kept::default());
        assert!(said[0].contains("Pair one from HydraFE"), "{said:?}");
    }

    #[test]
    fn a_forgotten_phone_is_listed_as_forgotten() {
        let kept = hydra_board::push::Kept {
            forgotten: vec![hydra_board::push::Forgotten {
                name: "iPad".to_owned(),
                key: String::new(),
            }],
            ..hydra_board::push::Kept::default()
        };
        let said = listed(&kept);
        assert_eq!(
            said.last().map(String::as_str),
            Some("Forgotten, until push allow <name>: iPad.")
        );
    }
}
