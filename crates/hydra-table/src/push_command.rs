//! `.push`: the phones paired for push to phone, a test banner sent to
//! them, and one forgotten. A phone is paired from HydraFE; a trigger's
//! *Push to phone* is what sends to them in play.

use std::sync::Arc;

use hydra_session::claimant::Claimed;
use hydra_session::{Notice, NoticeKind, SessionHandle};

use crate::commands::Handler;

/// What `.push help` says.
const HELP: &[&str] = &[
    "push                 the phones paired for push to phone",
    "push test            a test banner sent to each of them",
    "push forget <name>   that phone gets no more pushes",
    "A phone pairs from HydraFE. A trigger sends to every paired phone when its Push to phone is set.",
];

/// What a `.push` line asks.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Asked {
    List,
    Help,
    Test,
    Forget(String),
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
        _ => Err(format!(
            "Push: `{word}` is not something it does; push help."
        )),
    }
}

/// The phones kept, a line each.
fn listed(kept: &hydra_board::push::Kept) -> Vec<String> {
    if kept.phones.is_empty() {
        return vec!["Push: no phone is paired. Pair one from HydraFE.".to_owned()];
    }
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
            Ok(Asked::Forget(name)) => {
                let kept = hydra_board::push::read(&data);
                let found = kept
                    .phones
                    .iter()
                    .find(|phone| phone.name.eq_ignore_ascii_case(&name));
                let text = match found {
                    None => format!("Push: no phone is called {name}; push lists them."),
                    Some(phone) => match hydra_board::push::forget(&data, &phone.device) {
                        Ok(_) => format!("Push: {} gets no more pushes.", phone.name),
                        Err(why) => why,
                    },
                };
                say(Notice::line(NoticeKind::Info, text));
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
        assert!(parse("loudly").is_err());
    }

    #[test]
    fn no_phone_says_how_to_pair_one() {
        let said = listed(&hydra_board::push::Kept::default());
        assert!(said[0].contains("Pair one from HydraFE"), "{said:?}");
    }
}
