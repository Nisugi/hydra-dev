//! `.exp`: experience tracked, on the command line (`hydra_exp`). The
//! words are parsed and answered in the crate; this routes the line to it
//! and says the answer.

use std::sync::Arc;

use hydra_session::claimant::Claimed;
use hydra_session::{Notice, NoticeKind, SessionHandle};

use crate::commands::Handler;

/// The family: `exp`, for the character the roster calls `roster_name`.
pub(crate) fn family(handle: SessionHandle, roster_name: String) -> Handler {
    Arc::new(move |line: &str, _| {
        let line = line.trim();
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        if !word.eq_ignore_ascii_case("exp") {
            return None;
        }
        let rest = rest.to_owned();
        let handle = handle.clone();
        let roster_name = roster_name.clone();
        crate::commands::spawn(async move {
            let now = hydra_net::eastern::now();
            let said = who(&roster_name).and_then(|who| {
                let asked = hydra_exp::parse(&rest, now)?;
                let (ledger, writer) = crate::ledger::open()
                    .ok_or_else(|| "the ledger could not be opened.".to_owned())?;
                hydra_exp::answer(ledger, &writer, &who, &asked, now)
            });
            let notice = match said {
                Ok(lines) => crate::commands::table_or_help(lines, hydra_exp::HELP),
                Err(why) => Notice::line(NoticeKind::Error, format!("Exp: {why}")),
            };
            handle.say(notice.answering());
        });
        Some(Claimed::Done)
    })
}

/// The character the roster calls `roster_name`, as the ledger names it.
fn who(roster_name: &str) -> Result<hydra_ledger::Who, String> {
    let (game, name) = roster_name
        .split_once(':')
        .ok_or_else(|| format!("{roster_name} is not a character's name."))?;
    let instance = hydra_net::instance(game).ok_or_else(|| format!("{game} is not a game."))?;
    Ok(hydra_ledger::Who::new(instance, name))
}
