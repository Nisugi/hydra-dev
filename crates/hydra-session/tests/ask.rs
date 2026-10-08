//! A line asked and its answer collected (`hydra_session::ask`): the lines
//! up to the prompt that closes them, the roundtime they cost, and
//! whether a prompt closed them at all.
//!
//! No test here reaches a live service: the game is an `AnsweringSource`,
//! and time is paused.

use std::time::Duration;

use hydra_net::AnsweringSource;
use hydra_session::{Listener, Lost, Origin, Session};
use tokio_util::sync::CancellationToken;

const PROMPT: &[u8] = b"<prompt time=\"100\">&gt;</prompt>\n";

/// The answer is the lines after the echo up to the prompt, with the
/// roundtime the game stated, and nothing said before the line.
#[tokio::test(start_paused = true)]
async fn the_answer_is_the_lines_to_the_prompt_with_its_roundtime() {
    let (source, game) = AnsweringSource::logged_in(PROMPT);
    let session = Session::new(source);
    let handle = session.handle();
    let running = tokio::spawn(session.run());
    tokio::time::sleep(Duration::from_millis(10)).await;
    game.say(b"A kobold arrives.\n<prompt time=\"100\">&gt;</prompt>\n");
    tokio::time::sleep(Duration::from_millis(10)).await;
    let mut listener = Listener::join(&handle, CancellationToken::new())
        .await
        .expect("a running session");
    game.answer(
        "forage sense",
        b"You sense a few herbs about.\nRoundtime: 3 sec.\n<roundTime value='103'/><prompt time=\"100\">&gt;</prompt>\n",
    );
    let reply = listener
        .ask("forage sense", Origin::Player, Duration::from_secs(3))
        .await
        .expect("asked");
    assert_eq!(
        reply.texts(),
        ["You sense a few herbs about.", "Roundtime: 3 sec."],
        "{reply:?}"
    );
    assert!(reply.prompt_closed);
    assert_eq!(reply.roundtime, Some(3));
    assert_eq!(reply.cast_time, None);
    assert!(!reply.arrived);
    assert_eq!(game.lines(), ["forage sense"]);
    running.abort();
}

/// A prompt the game sends for something else does not close the answer
/// when nothing has been said for the line yet; one that never comes
/// leaves the answer open, said so.
#[tokio::test(start_paused = true)]
async fn an_empty_prompt_does_not_close_it_and_no_prompt_leaves_it_open() {
    let (source, game) = AnsweringSource::logged_in(PROMPT);
    let session = Session::new(source);
    let handle = session.handle();
    let running = tokio::spawn(session.run());
    tokio::time::sleep(Duration::from_millis(10)).await;
    let mut listener = Listener::join(&handle, CancellationToken::new())
        .await
        .expect("a running session");
    // The game's own prompt for the line is empty; its words come late.
    game.answer("location", b"<prompt time=\"100\">&gt;</prompt>\n");
    let asking = listener.ask("location", Origin::Player, Duration::from_secs(3));
    tokio::pin!(asking);
    tokio::select! {
        _ = &mut asking => panic!("closed by an empty prompt"),
        () = tokio::time::sleep(Duration::from_millis(500)) => {}
    }
    game.say(b"You are somewhere near Wehnimer's Landing.\n");
    let reply = asking.await.expect("asked");
    assert_eq!(
        reply.texts(),
        ["You are somewhere near Wehnimer's Landing."]
    );
    assert!(!reply.prompt_closed, "{reply:?}");
    running.abort();
}

/// A move's answer says the character arrived; a stop ends the ask.
#[tokio::test(start_paused = true)]
async fn a_move_arrives_and_a_stop_ends_the_ask() {
    let (source, game) = AnsweringSource::logged_in(PROMPT);
    let session = Session::new(source);
    let handle = session.handle();
    let running = tokio::spawn(session.run());
    tokio::time::sleep(Duration::from_millis(10)).await;
    let stop = CancellationToken::new();
    let mut listener = Listener::join(&handle, stop.clone())
        .await
        .expect("a running session");
    game.answer(
        "north",
        b"<nav rm='1002'/>\n<streamWindow id='room' title='Room' subtitle=' - A Road'/>\nA road.\n<prompt time=\"100\">&gt;</prompt>\n",
    );
    let reply = listener
        .ask("north", Origin::Travel, Duration::from_secs(3))
        .await
        .expect("asked");
    assert!(reply.arrived, "{reply:?}");
    assert_eq!(listener.state().room.id.as_deref(), Some("1002"));
    stop.cancel();
    let lost = listener
        .ask("south", Origin::Travel, Duration::from_secs(3))
        .await;
    assert_eq!(lost, Err(Lost::Stopped));
    running.abort();
}

/// An answer in two bursts with a prompt after each, as an incant's
/// prepare and cast come, is one answer, and the next line asked gets
/// its own.
#[tokio::test(start_paused = true)]
async fn an_answer_in_two_bursts_is_one_answer() {
    let (source, game) = AnsweringSource::logged_in(PROMPT);
    let session = Session::new(source);
    let handle = session.handle();
    let running = tokio::spawn(session.run());
    tokio::time::sleep(Duration::from_millis(10)).await;
    let mut listener = Listener::join(&handle, CancellationToken::new())
        .await
        .expect("a running session");
    game.answer(
        "incant 101",
        b"Your spell is ready.
<prompt time=\"100\">&gt;</prompt>
You gesture.
A light blue glow surrounds you.
<castTime value='101'/><prompt time=\"100\">&gt;</prompt>
",
    );
    game.answer(
        "location",
        b"You guess Kraken's Fall.
<prompt time=\"100\">&gt;</prompt>
",
    );
    let reply = listener
        .ask("incant 101", Origin::Player, Duration::from_secs(3))
        .await
        .expect("asked");
    assert_eq!(
        reply.texts(),
        [
            "Your spell is ready.",
            "You gesture.",
            "A light blue glow surrounds you."
        ],
        "{reply:?}"
    );
    assert!(reply.prompt_closed);
    assert_eq!(reply.cast_time, Some(1));
    let reply = listener
        .ask("location", Origin::Player, Duration::from_secs(3))
        .await
        .expect("asked");
    assert_eq!(reply.texts(), ["You guess Kraken's Fall."], "{reply:?}");
    running.abort();
}

/// What the player's own command left in the stream is not taken for
/// the next line's answer: the ask waits for quiet first.
#[tokio::test(start_paused = true)]
async fn a_players_leftover_is_not_the_answer() {
    let (source, game) = AnsweringSource::logged_in(PROMPT);
    let session = Session::new(source);
    let handle = session.handle();
    let running = tokio::spawn(session.run());
    tokio::time::sleep(Duration::from_millis(10)).await;
    let mut listener = Listener::join(&handle, CancellationToken::new())
        .await
        .expect("a running session");
    game.say(
        b"A haze of black mist gathers around you as you prepare Rapid Fire...
Your spell is ready.
<prompt time=\"100\">&gt;</prompt>
",
    );
    game.answer(
        "splash",
        b"You just splashed yourself!
<prompt time=\"100\">&gt;</prompt>
",
    );
    let reply = listener
        .ask("splash", Origin::Player, Duration::from_secs(3))
        .await
        .expect("asked");
    assert_eq!(reply.texts(), ["You just splashed yourself!"], "{reply:?}");
    running.abort();
}
