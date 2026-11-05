//! `.quick <page>`: the quick bar switched to a page by its name, from a
//! macro, a Lich alias or a script as well as typed.
//!
//! The game's bar -- `main`, `combat`, `information`, or its id -- is asked
//! of the game, `_qlink change <id>`, which sends it afresh. A script's bar
//! that is open is switched to here. Any other name is one of the player's
//! own pages, which the Quick widget keeps: the switch is folded into the
//! character's state, where every Quick widget reads which bar to show, as
//! a script's own `<switchQuickBar>` is.

use std::sync::Arc;
use std::time::Duration;

use hydra_model::GameState;
use hydra_protocol::Frame;
use hydra_session::claimant::Claimed;
use hydra_session::{Notice, NoticeKind, Origin, SessionHandle};

use crate::commands::Handler;

/// What `.quick` with no page says.
const HELP: &str = "quick <page>: the quick bar shows that page: the game's main, combat or \
                    information, a script's bar, or one of your own pages.";

/// How long the game is given to answer a switch.
const ANSWER: Duration = Duration::from_secs(5);

/// The bar a name asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Bar {
    /// One of the game's, by its id: asked of the game.
    Game(String),
    /// A script's that is open, by its id: switched to here.
    Script(String),
    /// One of the player's own pages, by the name given.
    Own(String),
}

/// The bar `name` asks for, among the quick bars `state` holds: the game's
/// or an open script's by its id or its title, either case; else the
/// player's own page of that name.
pub(crate) fn bar(state: &GameState, name: &str) -> Bar {
    let found = state.dialogs.iter().find(|(id, dialog)| {
        let quick = dialog.location() == Some("quickBar") || id.starts_with("quick");
        let named = id.eq_ignore_ascii_case(name)
            || dialog
                .title
                .as_deref()
                .is_some_and(|title| title.eq_ignore_ascii_case(name));
        quick && named && (dialog.open || !dialog.scripted)
    });
    match found {
        Some((id, dialog)) if dialog.scripted => Bar::Script(id.to_owned()),
        Some((id, _)) => Bar::Game(id.to_owned()),
        None => Bar::Own(name.to_owned()),
    }
}

/// The `.quick` family.
pub(crate) fn family(handle: SessionHandle) -> Handler {
    Arc::new(move |line: &str, _| {
        let line = line.trim();
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        if !word.eq_ignore_ascii_case("quick") {
            return None;
        }
        let name = rest.trim().to_owned();
        if name.is_empty() || name.eq_ignore_ascii_case("help") {
            handle.say(Notice::line(NoticeKind::Info, HELP).answering());
            return Some(Claimed::Done);
        }
        let handle = handle.clone();
        crate::commands::spawn(async move {
            let Some(snapshot) = handle.snapshot().await else {
                return;
            };
            match bar(&snapshot.state, &name) {
                Bar::Game(id) => {
                    let _ = handle
                        .send(&format!("_qlink change {id}"), Origin::Player, ANSWER)
                        .await;
                }
                Bar::Script(id) | Bar::Own(id) => {
                    if !handle.fold_in(vec![Frame::QuickbarSwitch { id }]) {
                        handle.say(
                            Notice::line(NoticeKind::Warn, "The quick bar could not be switched.")
                                .answering(),
                        );
                    }
                }
            }
        });
        Some(Claimed::Done)
    })
}

#[cfg(test)]
mod tests {
    use hydra_protocol::Parser;

    use super::*;

    fn state_with(markup: &str, scripted: bool) -> GameState {
        let mut state = GameState::default();
        for frame in Parser::new().push_bytes(markup.as_bytes()) {
            state.apply(&frame);
            if scripted {
                state.dialogs.scripted(&frame);
            }
        }
        state
    }

    /// The game's bars by title or id, a script's open bar, and the rest
    /// the player's own pages.
    #[test]
    fn a_name_is_the_games_bar_a_scripts_or_the_players() {
        let mut state = state_with(
            concat!(
                "<openDialog id='quick-combat' location='quickBar' title='combat'>",
                "<dialogData id='quick-combat' clear='t'><link id='1' value='a' cmd='a'/></dialogData></openDialog>\n",
            ),
            false,
        );
        for frame in Parser::new().push_bytes(
            b"<openDialog id=\"quick-foreach-1\" location=\"quickBar\" title=\"foreach\"><dialogData id=\"quick-foreach-1\"><label id=\"s\" value=\"Running\"/></dialogData></openDialog>\n",
        ) {
            state.apply(&frame);
            state.dialogs.scripted(&frame);
        }
        assert_eq!(bar(&state, "Combat"), Bar::Game("quick-combat".to_owned()));
        assert_eq!(
            bar(&state, "quick-combat"),
            Bar::Game("quick-combat".to_owned())
        );
        assert_eq!(
            bar(&state, "foreach"),
            Bar::Script("quick-foreach-1".to_owned())
        );
        assert_eq!(bar(&state, "Hunt"), Bar::Own("Hunt".to_owned()));
        for frame in Parser::new().push_bytes(b"<closeDialog id=\"quick-foreach-1\"/>\n") {
            state.apply(&frame);
        }
        assert_eq!(
            bar(&state, "foreach"),
            Bar::Own("foreach".to_owned()),
            "a script's closed bar is gone"
        );
    }

    /// `.quick Hunt`, typed or put by a script, switches the bar every
    /// Quick widget reads; nothing reaches the game.
    #[tokio::test(start_paused = true)]
    async fn quick_switches_the_bar_the_widgets_read() {
        use hydra_net::AnsweringSource;
        use hydra_session::Session;
        let (source, game) = AnsweringSource::new(
            b"<prompt time=\"1\">&gt;</prompt>
",
        );
        let session = Session::new(source);
        let handle = session.handle();
        let login = crate::account::Login {
            character: "Ashryn".to_owned(),
            account: "a".to_owned(),
            game_code: "GSX".to_owned(),
        };
        let alone = crate::relay::alone(&handle, &login.game_code, &login.character);
        crate::commands::install(
            &handle,
            &login,
            alone,
            &crate::lich_command::Lichs::default(),
            hydra_session::stream_rules::StreamRules::default(),
            hydra_board::Wake::default(),
        );
        let running = tokio::spawn(session.run());
        tokio::time::sleep(Duration::from_millis(10)).await;
        for origin in [Origin::Player, Origin::Lich] {
            let _ = handle.send(".quick Hunt", origin, ANSWER).await;
            tokio::time::sleep(Duration::from_millis(10)).await;
            let state = handle.snapshot().await.expect("a snapshot").state;
            assert_eq!(
                state.dialogs.quick_bar.as_deref(),
                Some("Hunt"),
                "{origin:?}"
            );
        }
        assert!(game.lines().is_empty(), "{:?}", game.lines());
        running.abort();
    }
}
