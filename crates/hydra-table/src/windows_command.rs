//! `.windows here`: every window brought back on the screen, at its
//! corner, one step in from the last. For a window left off the screen by
//! a monitor that is not there today, or lost. The windows do it by their
//! next frame, or their first once they open.

use std::sync::Arc;

use hydra_board::Wake;
use hydra_session::claimant::Claimed;
use hydra_session::{Notice, NoticeKind, SessionHandle};

use crate::commands::Handler;

/// What `.windows help` says.
pub const HELP: &[&str] = &[
    "windows here       every window to the corner of the screen, one step in from the last, none maximised; a window not open comes back where the system puts it",
    "The Menu's Bring windows back on screen and the tray's entry do the same.",
];

/// The family: `windows`, asking `wake`.
pub(crate) fn family(handle: SessionHandle, wake: Wake) -> Handler {
    Arc::new(move |line: &str, _| {
        let line = line.trim();
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        if !word.eq_ignore_ascii_case("windows") {
            return None;
        }
        let notice = match rest.trim().to_ascii_lowercase().as_str() {
            "here" => {
                if wake.gather() {
                    Notice::line(NoticeKind::Info, "Windows: brought back on screen.")
                } else {
                    Notice::line(
                        NoticeKind::Info,
                        "Windows: not open; they come back on screen as they open.",
                    )
                }
            }
            "help" | "" => Notice::help_table(NoticeKind::Info, HELP),
            other => Notice::line(
                NoticeKind::Error,
                format!("Windows: `{other}` is not a windows word; windows help lists them."),
            ),
        };
        handle.say(notice.answering());
        Some(Claimed::Done)
    })
}
