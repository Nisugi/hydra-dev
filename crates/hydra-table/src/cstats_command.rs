//! `.cstats`: combat recorded, on the command line (`hydra_combat_log`).
//! The words are parsed and answered in the crate; this routes the line to
//! it and says the answer. The recorder itself starts with the session
//! ([`start_recording`]) and says when a hunt closes, with the report a
//! click away.

use std::sync::Arc;

use hydra_session::claimant::Claimed;
use hydra_session::notice::Span;
use hydra_session::{Notice, NoticeKind, SessionHandle};

use crate::commands::Handler;

/// The family: `cstats`, for the character the roster calls `roster_name`.
pub(crate) fn family(handle: SessionHandle, roster_name: String) -> Handler {
    Arc::new(move |line: &str, _| {
        let line = line.trim();
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        if !word.eq_ignore_ascii_case("cstats") {
            return None;
        }
        let rest = rest.to_owned();
        let handle = handle.clone();
        let roster_name = roster_name.clone();
        crate::commands::spawn(async move {
            let said = who(&roster_name).and_then(|who| {
                // `both`: over the character's hunts on every instance.
                let (rest, who) = hydra_combat_log::command::on_both(&rest, &who);
                let asked = hydra_combat_log::parse(&rest)?;
                // Help in help's own columns, its quick actions after it.
                if matches!(asked, hydra_combat_log::Asked::Help) {
                    return Ok(None);
                }
                let (ledger, _) = crate::ledger::open()
                    .ok_or_else(|| "the ledger could not be opened.".to_owned())?;
                hydra_combat_log::answer(ledger, &who, &asked).map(Some)
            });
            let notice = match said {
                Ok(None) => {
                    handle.say(
                        Notice::help_table(NoticeKind::Info, hydra_combat_log::HELP).answering(),
                    );
                    let actions = hydra_combat_log::report::quick_actions(None);
                    Notice::linked(NoticeKind::Info, hydra_combat_log::linked(&actions))
                }
                Ok(Some(lines)) => {
                    Notice::linked(NoticeKind::Info, hydra_combat_log::linked(&lines))
                }
                Err(why) => Notice::line(NoticeKind::Error, format!("Combat: {why}")),
            };
            handle.say(notice.answering());
        });
        Some(Claimed::Done)
    })
}

/// Start recording the character's combat into the ledger. Each hunt that
/// closes is said with its report a click away.
pub(crate) fn start_recording(handle: &SessionHandle, who: hydra_ledger::Who) {
    let Some((ledger, _)) = crate::ledger::open() else {
        return;
    };
    let teller = handle.clone();
    let tell: hydra_combat_log::Teller = Arc::new(move |hunt| {
        teller.say(Notice::linked(
            NoticeKind::Info,
            vec![vec![
                Span::plain(format!("Hunt #{hunt} over. ")),
                Span::hydra("[report]", format!("cstats {hunt}")),
            ]],
        ));
    });
    if let Err(e) = hydra_combat_log::start(handle, ledger, who, tell) {
        handle.say(Notice::line(
            NoticeKind::Warn,
            format!("Combat is not being recorded: {e}"),
        ));
    }
}

/// The character the roster calls `roster_name`, as the ledger names it.
fn who(roster_name: &str) -> Result<hydra_ledger::Who, String> {
    let (game, name) = roster_name
        .split_once(':')
        .ok_or_else(|| format!("{roster_name} is not a character's name."))?;
    let instance = hydra_net::instance(game).ok_or_else(|| format!("{game} is not a game."))?;
    Ok(hydra_ledger::Who::new(instance, name))
}
