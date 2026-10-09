//! `.bestiary`: the creature codex Hydra carries, read on the command
//! line (`hydra_session::bestiary`, which the Bestiary widget reads too).

use std::sync::Arc;

use hydra_session::bestiary::{answered, asked, room_uid};
use hydra_session::claimant::Claimed;
use hydra_session::{Notice, NoticeKind, SessionHandle};

use crate::commands::Handler;

/// The `.bestiary` family.
pub(crate) fn family(handle: SessionHandle) -> Handler {
    Arc::new(move |line: &str, _| {
        let line = line.trim();
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        if !word.eq_ignore_ascii_case("bestiary") {
            return None;
        }
        let asked = asked(rest);
        let handle = handle.clone();
        crate::commands::spawn(async move {
            let notice = match asked {
                Err(why) => Notice::line(NoticeKind::Error, format!("Bestiary: {why}")),
                Ok(asked) => {
                    let snapshot = handle.snapshot().await;
                    let state = snapshot.as_ref().map(|snapshot| &snapshot.state);
                    let uid = state.and_then(room_uid);
                    let profession =
                        state.and_then(|state| state.character.identity.profession.as_deref());
                    answered(asked, uid, profession)
                }
            };
            handle.say_unlogged(notice.answering());
        });
        Some(Claimed::Done)
    })
}
