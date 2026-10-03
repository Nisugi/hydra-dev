//! Hydra's own command line: every line that starts with the command symbol,
//! `.` (`hydra_session::claimant`).
//!
//! Blueprint: Cena's `crates/cena/src/commands.rs`, its routing alone: the
//! starters, stoppers and batches it carried come with the families that
//! start something (`.multi`, travel). **Installed when the session is
//! built, before it connects** (the author, 2026-09-23: the command line is
//! *"something loaded on startup by default"*).
//!
//! The symbol decides and the word routes: a line marked as Hydra's goes to
//! the first family that knows its word, and a word nobody knows is answered
//! "I do not know" by the session. It never reaches the game either way.
//!
//! The families so far: `help`, `history`, `theme`, `targetid`, `highlight`,
//! `to` and `all` (`relay`), and `lich`. `.stop` comes with step 8b, where it
//! stops Lich's scripts.

use std::sync::Arc;

use hydra_session::claimant::{Claimed, Desk, Runner};
use hydra_session::{Notice, NoticeKind, Origin, SessionHandle};

/// What `.help` says: a line for each family, its word first.
pub(crate) const HELP: &[&str] = &[
    "Hydra's commands start with . and none of them reaches the game.",
    "help             this list",
    "history help     read back what you saw: history tail, history last 15m, history search <text>",
    "theme help       this window's theme and accent, and importing Wrayth's colours",
    "highlight help   highlights: importing Wrayth's highlights, names and ignores",
    "to <name> <line>     send a line on another character, as if typed there",
    "all <line>           on every character; all -A,B <line> on all but A and B; all +A,B <line> on A and B",
    "targetid [on|off]    a short tag after each creature's name in the room, to tell them apart",
    "doll face <deg>      turn this window's doll; doll import <folder>, your VellumFE dolls into Hydra's",
    "keys import <file>   a Wrayth settings file's macros into this character's keys; keys import global <file>, into everyone's",
    "lich help        your own Lich for this character: lich on, lich off, lich folder <folder>",
];

/// A family of commands: `Some` when the line was its own, `None` when the
/// word is not one it knows.
pub(crate) type Handler = Arc<dyn Fn(&str, Origin) -> Option<Claimed> + Send + Sync>;

/// Install the command line on `handle`, for `login`'s character, with the
/// symbol its settings choose; `.to` and `.all` reach the characters
/// `characters` lists, and `.lich` runs its Lich among `lichs`.
pub(crate) fn install(
    handle: &SessionHandle,
    login: &crate::account::Login,
    characters: crate::relay::Characters,
    lichs: &crate::lich_command::Lichs,
) {
    let roster_name = format!("{}:{}", login.game_code, login.character);
    let (symbol, lich) = crate::pages::symbols(&crate::account::data_dir(), &roster_name);
    let families: Vec<Handler> = vec![
        help(handle.clone()),
        crate::history::family(handle.clone(), &login.character, roster_name.clone()),
        crate::theme_command::family(handle.clone(), roster_name.clone()),
        crate::targetid_command::family(handle.clone(), roster_name.clone()),
        crate::highlight_command::family(handle.clone()),
        crate::relay::family(handle.clone(), characters),
        crate::lich_command::family(handle.clone(), roster_name, lichs.clone()),
    ];
    let runner: Runner = Arc::new(move |line: &str, origin: Origin| {
        families
            .iter()
            .find_map(|family| family(line, origin))
            .unwrap_or(Claimed::Unknown)
    });
    let desk = Desk::new(Some(symbol), runner);
    desk.set_lich_symbol(lich);
    // Once, as the session is built: nothing else installs one.
    let _ = handle.set_desk(desk);
}

/// `.help` and `.?`: the families, a line each.
fn help(handle: SessionHandle) -> Handler {
    Arc::new(move |line: &str, _| {
        let line = line.trim();
        if !(line.eq_ignore_ascii_case("help") || line == "?") {
            return None;
        }
        let lines = HELP.iter().map(|&line| line.to_owned()).collect();
        handle.say_unlogged(Notice::prose(NoticeKind::Info, lines).answering());
        Some(Claimed::Done)
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use hydra_net::ReplaySource;
    use hydra_session::{Event, Outcome, Session};

    use super::*;

    /// A command typed is echoed and answered, and never written to the
    /// game; a word nobody knows is answered too; a line without the symbol
    /// is the game's.
    #[tokio::test(start_paused = true)]
    async fn the_symbol_keeps_a_line_from_the_game() {
        let session = Session::new(ReplaySource::from_bytes(b""));
        let handle = session.handle();
        let login = crate::account::Login {
            character: "Ashryn".to_owned(),
            account: "a".to_owned(),
            game_code: "GSX".to_owned(),
        };
        let alone = crate::relay::alone(&handle, &login.game_code, &login.character);
        install(
            &handle,
            &login,
            alone,
            &crate::lich_command::Lichs::default(),
        );
        let mut events = handle.subscribe();
        let deadline = Duration::from_secs(1);
        assert_eq!(
            handle.send(".help", Origin::Player, deadline).await,
            Outcome::Claimed
        );
        assert_eq!(
            handle.send(".hepl", Origin::Player, deadline).await,
            Outcome::Claimed
        );
        let heard: Vec<String> = std::iter::from_fn(|| events.try_recv().ok())
            .map(|event| match event {
                Event::Claimed(line) => format!("typed {line}"),
                Event::Notice(notice) => notice.lines()[0].clone(),
                other => format!("{other:?}"),
            })
            .collect();
        assert_eq!(
            heard,
            [
                "typed .help",
                HELP[0],
                "typed .hepl",
                "I do not know .hepl. .help lists Hydra's commands."
            ]
        );
        drop(session);
        assert_eq!(
            handle.send("look", Origin::Player, deadline).await,
            Outcome::Dead,
            "a line without the symbol goes to the session as ever"
        );
    }
}
