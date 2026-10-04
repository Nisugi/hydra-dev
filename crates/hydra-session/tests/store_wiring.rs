//! A running session keeps what the character learns: real bytes through a
//! real session actor, and what is on disk after. The stores' own rules are
//! their unit tests; this is the **wiring** -- read at `<app>`, written when
//! taught, written as the connection ends.

use std::path::PathBuf;

use hydra_model::state::character::snapshot::{CharacterSnapshot, Group};
use hydra_net::ReplaySource;
use hydra_session::{Session, SessionEnd, character_store, menu_store};

const APP: &str = "<app char=\"Ashryn\" game=\"Prime\" title=\"GemStone IV: Ashryn [Prime]\"/>\n";
const PROMPT: &str = "<prompt time=\"1\">&gt;</prompt>\n";

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hydra-wiring-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

async fn run(dir: &std::path::Path, wire: &str) -> SessionEnd {
    let session = Session::new(ReplaySource::from_bytes(wire.as_bytes())).with_store(dir.into());
    Box::pin(session.run()).await
}

#[tokio::test(flavor = "current_thread")]
async fn the_stored_facts_are_read_when_the_game_names_the_character() {
    let dir = scratch("read");
    let mut stored = CharacterSnapshot::new("Prime", "Ashryn");
    stored.currency.silver = Some(81);
    character_store::save(&dir, &stored).expect("stored");

    let end = run(&dir, &format!("{APP}{PROMPT}")).await;
    assert_eq!(end.state.character.currency.silver, Some(81));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "current_thread")]
async fn what_is_taught_is_written_when_the_connection_ends() {
    let dir = scratch("write");
    run(
        &dir,
        &format!("{APP}You have 12,345 silver with you.\n{PROMPT}"),
    )
    .await;
    let stored = character_store::load(&dir, "Prime", "Ashryn").expect("written");
    assert_eq!(stored.currency.silver, Some(12_345));
    assert!(stored.is_known(Group::Currency));
    assert!(
        !stored.is_known(Group::Skills),
        "only what was taught is stamped"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "current_thread")]
async fn nothing_is_kept_without_a_store() {
    let session = Session::new(ReplaySource::from_bytes(
        format!("{APP}You have 12,345 silver with you.\n{PROMPT}").as_bytes(),
    ));
    let end = Box::pin(session.run()).await;
    assert_eq!(end.state.character.currency.silver, Some(12_345));
}

/// A push the shipped table lacks is kept, and the next session starts
/// from it.
#[tokio::test(flavor = "current_thread")]
async fn a_menu_push_is_kept_and_the_next_session_reads_it() {
    let dir = scratch("menu");
    let push = concat!(
        r#"<cmdlist><cli coord="9999,1" menu="poke @" command="poke #" menu_cat="5_roleplay"/></cmdlist>"#,
        r#"<cmdtimestamp data='1788300900.1.1.2'/>"#,
        "\n",
    );
    run(&dir, &format!("{APP}{push}{PROMPT}")).await;
    let kept = menu_store::load(&dir).expect("read");
    assert_eq!(
        kept.entry("9999,1").map(|row| row.command.as_str()),
        Some("poke #")
    );
    assert_eq!(kept.version(), Some("1788300900.1.1.2"));

    let end = run(&dir, &format!("{APP}{PROMPT}")).await;
    assert_eq!(
        end.state
            .learned_commands
            .entry("9999,1")
            .map(|row| row.command.as_str()),
        Some("poke #")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A push is kept as itself: what this session read from the file when it
/// started is not written back over a newer row another session kept since.
#[tokio::test(flavor = "current_thread")]
async fn a_push_does_not_write_back_rows_another_session_changed() {
    use hydra_model::{LearnedCommands, MenuCommand};
    let dir = scratch("menu-two");
    let row = |coord: &str, command: &str| MenuCommand {
        coord: coord.to_owned(),
        label: "poke @".to_owned(),
        command: command.to_owned(),
        category: "5_roleplay".to_owned(),
    };
    let kept = |rows: &[MenuCommand]| {
        let mut learned = LearnedCommands::default();
        learned.absorb(rows);
        learned
    };
    menu_store::merge_and_save(&dir, &kept(&[row("9999,1", "poke old")])).expect("first");

    let (source, game) = hydra_net::AnsweringSource::logged_in(PROMPT.as_bytes());
    let session = Session::new(source).with_store(dir.clone());
    let handle = session.handle();
    let running = tokio::spawn(Box::pin(session.run()));
    game.say(format!("{APP}{PROMPT}").as_bytes());
    // The session has read the file's old meaning: what the fix must not
    // write back. Without it, this test would pass over nothing.
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let learned = handle.snapshot().await.and_then(|snapshot| {
            snapshot
                .state
                .learned_commands
                .entry("9999,1")
                .map(|row| row.command.clone())
        });
        if learned.as_deref() == Some("poke old") {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the store was never read"
        );
        tokio::task::yield_now().await;
    }

    // Another session keeps a newer meaning for that row meanwhile.
    menu_store::merge_and_save(&dir, &kept(&[row("9999,1", "poke new")])).expect("other");

    // This one hears a push about another row.
    let push = r#"<cmdlist><cli coord="9999,2" menu="prod @" command="prod #" menu_cat="5_roleplay"/></cmdlist>"#;
    game.say(
        format!(
            "{push}
{PROMPT}"
        )
        .as_bytes(),
    );
    // Saved: the push's own row is in the file.
    let file = loop {
        let file = menu_store::load(&dir).expect("read");
        if file.entry("9999,2").is_some() {
            break file;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the push was never saved"
        );
        tokio::task::yield_now().await;
    };
    assert_eq!(
        file.entry("9999,1").map(|row| row.command.as_str()),
        Some("poke new"),
        "the other session's row stands"
    );
    assert_eq!(
        file.entry("9999,2").map(|row| row.command.as_str()),
        Some("prod #")
    );
    running.abort();
    let _ = std::fs::remove_dir_all(&dir);
}

mod supervised {
    use std::collections::VecDeque;
    use std::time::Duration;

    use hydra_net::{AnsweringSource, TranscriptHandle};
    use hydra_session::{ConnectError, Connector, SupervisedSession};

    use super::*;

    struct Scripted {
        next: VecDeque<AnsweringSource>,
    }

    impl Connector for Scripted {
        type Source = AnsweringSource;

        async fn connect(&mut self) -> Result<AnsweringSource, ConnectError> {
            self.next
                .pop_front()
                .ok_or_else(|| ConnectError::fatal("test", "no more connections"))
        }
    }

    /// Games that say nothing until the test has them speak.
    fn games(n: usize) -> (Scripted, Vec<TranscriptHandle>) {
        let (sources, handles) = (0..n)
            .map(|_| AnsweringSource::new(PROMPT.as_bytes()))
            .unzip();
        (Scripted { next: sources }, handles)
    }

    /// Wait, in real time, for a save made off the task to land.
    fn landed(dir: &std::path::Path) -> Option<CharacterSnapshot> {
        (0..200).find_map(|_| {
            let read = character_store::load(dir, "Prime", "Ashryn").ok();
            if read.is_none() {
                std::thread::sleep(Duration::from_millis(10));
            }
            read
        })
    }

    /// Taught, then quiet for five minutes: written then, not before.
    #[tokio::test(start_paused = true)]
    async fn a_taught_group_is_written_five_minutes_after_it_stops_changing() {
        let dir = scratch("idle");
        let (connector, games) = games(1);
        let session = SupervisedSession::new(connector).with_store(dir.clone());
        let running = tokio::spawn(session.run());
        games[0].say(format!("{APP}You have 12,345 silver with you.\n{PROMPT}").as_bytes());
        tokio::time::sleep(Duration::from_mins(1)).await;
        assert!(
            character_store::load(&dir, "Prime", "Ashryn").is_err(),
            "not yet"
        );
        tokio::time::sleep(Duration::from_mins(5)).await;
        let stored = landed(&dir).expect("written");
        assert_eq!(stored.currency.silver, Some(12_345));
        running.abort();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `<app>` again on a reconnect does not put the file over what the
    /// session learned.
    #[tokio::test(start_paused = true)]
    async fn the_stored_facts_are_read_once_a_session_not_once_a_connection() {
        let dir = scratch("once");
        let (connector, games) = games(2);
        let session = SupervisedSession::new(connector).with_store(dir.clone());
        let handle = session.handle();
        let running = tokio::spawn(session.run());
        games[0].say(format!("{APP}You have 12,345 silver with you.\n{PROMPT}").as_bytes());
        tokio::time::sleep(Duration::from_millis(100)).await;
        games[0].hang_up();
        tokio::time::sleep(Duration::from_secs(5)).await;

        let mut older = CharacterSnapshot::new("Prime", "Ashryn");
        older.currency.silver = Some(5);
        character_store::save(&dir, &older).expect("written over");
        games[1].say(format!("{APP}{PROMPT}").as_bytes());
        tokio::time::sleep(Duration::from_millis(100)).await;
        let silver = handle
            .snapshot()
            .await
            .and_then(|snapshot| snapshot.state.character.currency.silver);
        assert_eq!(silver, Some(12_345));
        running.abort();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
