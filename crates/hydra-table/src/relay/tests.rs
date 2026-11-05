//! `.to` and `.all`'s tests: the two words, picking a character by name, and
//! the line reaching the game of the character it names.

use std::time::Duration;

use hydra_net::{AnsweringSource, ReplaySource};
use hydra_session::{Event, Session};

use super::*;

/// How long a test's typed line waits for its answer.
const DEADLINE: Duration = Duration::from_secs(10);

/// A handle with no session running behind it, for choosing among.
fn handle() -> SessionHandle {
    Session::new(ReplaySource::from_bytes(b"")).handle()
}

/// Characters running, each `GAME:Name`, or a name alone on ONE.
fn running(names: &[&str]) -> Vec<Running> {
    names
        .iter()
        .map(|named| {
            let (game, name) = named.split_once(':').unwrap_or(("ONE", named));
            Running {
                game: game.to_owned(),
                name: name.to_owned(),
                handle: handle(),
            }
        })
        .collect()
}

#[test]
fn the_two_words_and_what_they_carry() {
    assert_eq!(
        parse("to Baelor look at kobold"),
        Some(Ok(Relay::To {
            name: "Baelor".to_owned(),
            line: "look at kobold".to_owned()
        }))
    );
    assert_eq!(
        parse("ALL stand"),
        Some(Ok(Relay::All {
            who: Who::Everyone,
            line: "stand".to_owned()
        }))
    );
    assert_eq!(
        parse("all -Dicate, Maravel stand"),
        Some(Ok(Relay::All {
            who: Who::Except(vec!["Dicate".to_owned()]),
            line: "Maravel stand".to_owned()
        })),
        "a list is one word: a space ends it"
    );
    assert_eq!(
        parse("all +Nisugi,Dicate kneel"),
        Some(Ok(Relay::All {
            who: Who::Only(vec!["Nisugi".to_owned(), "Dicate".to_owned()]),
            line: "kneel".to_owned()
        }))
    );
    assert!(matches!(parse("all -Dicate"), Some(Err(_))), "no command");
    assert!(matches!(parse("all - stand"), Some(Err(_))), "no names");
    assert!(matches!(parse("to Baelor"), Some(Err(_))), "no command");
    assert!(matches!(parse("all"), Some(Err(_))), "no command");
    assert_eq!(parse("toast"), None, "another word");
    assert_eq!(parse("history tail"), None);
}

/// `.all` leaves out, or keeps only, the characters named, each picked as
/// `.to` picks one; a name that picks nobody refuses the whole line.
#[tokio::test]
async fn all_leaves_out_or_keeps_only_those_named() {
    let characters = running(&["Nisugi", "Dicate", "Maravel"]);
    let names = |who: Who| {
        chosen(&who, &characters)
            .map(|chosen| chosen.into_iter().map(|one| one.name).collect::<Vec<_>>())
    };
    assert_eq!(
        names(Who::Except(vec!["dic".to_owned()])),
        Ok(vec!["Nisugi".to_owned(), "Maravel".to_owned()])
    );
    assert_eq!(
        names(Who::Only(vec!["Maravel".to_owned(), "nisugi".to_owned()])),
        Ok(vec!["Nisugi".to_owned(), "Maravel".to_owned()])
    );
    let Err(why) = names(Who::Only(vec!["Lorwyn".to_owned()])) else {
        panic!("a name nobody has");
    };
    assert!(why.starts_with("All:"), "{why}");
}

/// A whole name wins, whatever the case; otherwise the start of one name.
/// A character named All is reached by `.to`, never by `.all`.
#[tokio::test]
async fn a_character_is_picked_by_its_name_or_its_start() {
    let characters = running(&["Ashryn", "Ashkar", "Baelor", "All"]);
    let picked = |name: &str| pick(name, &characters).map(|one| one.name.clone());
    assert_eq!(picked("baelor"), Ok("Baelor".to_owned()));
    assert_eq!(picked("Bae"), Ok("Baelor".to_owned()));
    assert_eq!(picked("all"), Ok("All".to_owned()));
    assert_eq!(picked("Ashk"), Ok("Ashkar".to_owned()));
    let Err(both) = picked("Ash") else {
        panic!("two fit");
    };
    assert!(both.contains("Ashryn or Ashkar"), "{both}");
    assert!(picked("Lorwyn").is_err());
    let nested = running(&["Ash", "Ashryn"]);
    assert_eq!(
        pick("ash", &nested).map(|one| one.name.clone()),
        Ok("Ash".to_owned()),
        "a whole name is never ambiguous"
    );
}

/// One name on two games is two characters: the name alone is refused,
/// saying how to name each, and `GAME:Name` picks one.
#[tokio::test]
async fn a_name_on_two_games_is_named_with_its_game() {
    let characters = running(&["ONE:Baelor", "TWO:Baelor", "ONE:Ashryn"]);
    let picked =
        |name: &str| pick(name, &characters).map(|one| format!("{}:{}", one.game, one.name));
    let Err(which) = picked("baelor") else {
        panic!("on two games");
    };
    assert!(
        which.contains("more than one game") && which.contains("ONE:Baelor or TWO:Baelor"),
        "{which}"
    );
    assert!(picked("Bae").is_err(), "nor by its start");
    assert_eq!(picked("two:baelor"), Ok("TWO:Baelor".to_owned()));
    assert_eq!(picked("ONE:Bae"), Ok("ONE:Baelor".to_owned()));
    assert_eq!(picked("Ash"), Ok("ONE:Ashryn".to_owned()));
    assert!(picked("TWO:Ashryn").is_err(), "not on that game");
}

/// What a character was told, as text.
fn told(events: &mut tokio::sync::broadcast::Receiver<Event>) -> Vec<String> {
    std::iter::from_fn(|| events.try_recv().ok())
        .filter_map(|event| match event {
            Event::Notice(notice) => Some(notice.lines().join(" ")),
            _ => None,
        })
        .collect()
}

/// Characters on scripted games: a line typed on Ashryn with `.to` goes to
/// Baelor's game and not Ashryn's; with `.all`, to every one.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_relay_sends_on_the_character_it_names() {
    let prompt = b"<prompt time=\"1\">&gt;</prompt>\n";
    let (a_source, a_game) = AnsweringSource::logged_in(prompt);
    let (b_source, b_game) = AnsweringSource::logged_in(prompt);
    let (ashryn, baelor) = (Session::new(a_source), Session::new(b_source));
    let (a, b) = (ashryn.handle(), baelor.handle());
    let mut heard = a.subscribe();
    let running = vec![
        Running {
            game: "ONE".to_owned(),
            name: "Ashryn".to_owned(),
            handle: a.clone(),
        },
        Running {
            game: "ONE".to_owned(),
            name: "Baelor".to_owned(),
            handle: b.clone(),
        },
    ];
    let characters: Characters = Arc::new(move || {
        let running = running.clone();
        Box::pin(async move { running })
    });
    let login = crate::account::Login {
        character: "Ashryn".to_owned(),
        account: "a".to_owned(),
        game_code: "GSX".to_owned(),
    };
    crate::commands::install(
        &a,
        &login,
        characters,
        &crate::lich_command::Lichs::default(),
        hydra_session::stream_rules::StreamRules::default(),
        hydra_board::Wake::default(),
    );
    tokio::spawn(ashryn.run());
    tokio::spawn(baelor.run());
    tokio::time::sleep(Duration::from_secs(1)).await;
    let typed = |line: &'static str| {
        let a = a.clone();
        async move {
            a.send(line, Origin::Player, DEADLINE).await;
            // The relay runs on by itself; let it send.
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    };
    typed(".to baelor look").await;
    assert_eq!(b_game.lines(), ["look"]);
    assert!(a_game.lines().is_empty(), "not on the one it was typed on");

    typed(".all stand").await;
    assert_eq!(a_game.lines(), ["stand"]);
    assert_eq!(b_game.lines(), ["look", "stand"]);
    assert!(
        told(&mut heard)
            .iter()
            .any(|said| said.contains("on Ashryn, Baelor")),
        "all says who"
    );
    typed(".to Lorwyn look").await;
    assert!(
        told(&mut heard)
            .iter()
            .any(|said| said.contains("no character named Lorwyn"))
    );

    // With Baelor's Lich running, a line relayed there is typed for Lich,
    // as a line typed at Baelor's window is: its aliases and hooks see it.
    let mut lich = b.lich_door().attach().expect("Baelor's Lich");
    typed(".to baelor stance defensive").await;
    assert_eq!(
        lich.typing.next().await.as_deref(),
        Some("stance defensive"),
        "to Lich, not past it"
    );
    assert_eq!(b_game.lines(), ["look", "stand"], "not to the game");
}

/// A line relayed with a symbol is relayed in the target's symbols: Hydra's
/// first, then Lich's; a plain line as it is.
#[test]
fn a_symbol_becomes_the_targets() {
    let typed_with = (Some('.'), ';');
    let target = (Some('/'), '#');
    assert_eq!(super::in_its_symbols(".stop", typed_with, target), "/stop");
    assert_eq!(
        super::in_its_symbols(";go2 bank", typed_with, target),
        "#go2 bank"
    );
    assert_eq!(super::in_its_symbols("look", typed_with, target), "look");
    assert_eq!(
        super::in_its_symbols(".stop", (None, ';'), target),
        ".stop",
        "no symbol of Hydra's is set where it was typed"
    );
}
