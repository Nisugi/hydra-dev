//! The caster on a session: typed casts become the game's commands, and the
//! game's answers are acted on.
//!
//! The connection is an `AnsweringSource` (a stand-in for the game that
//! answers what is written to it), and time is paused.
#![expect(
    clippy::expect_used,
    reason = "a test's own setup failing fails the test, as a test does"
)]

use std::path::PathBuf;
use std::time::Duration;

use hydra_cast::CasterSettings;
use hydra_net::{AnsweringSource, TranscriptHandle};
use hydra_session::{Session, SessionHandle, settings_store};

const PROMPT: &[u8] = b"<prompt time=\"100\">&gt;</prompt>\n";

/// A data folder of its own for `name`, the caster's settings as `set`
/// leaves them, the caster on.
fn data(name: &str, set: impl FnOnce(&mut CasterSettings)) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hydra-cast-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut settings = CasterSettings::default();
    settings.switch(true);
    set(&mut settings);
    let mut file = settings_store::SettingsFile::new("Prime", "Ashryn");
    file.set_section(CasterSettings::SECTION, &settings)
        .expect("a section");
    settings_store::save(&dir, &file).expect("saved");
    dir
}

/// A running session over the answering game, its caster's settings from
/// `dir`.
fn session(dir: PathBuf) -> (SessionHandle, TranscriptHandle) {
    let (source, game) = AnsweringSource::new(PROMPT);
    let session = Session::new(source);
    let handle = session.handle();
    let taker = hydra_cast::start(&handle, dir, ("Prime".to_owned(), "Ashryn".to_owned()));
    assert!(handle.set_taker(taker));
    tokio::spawn(session.run());
    (handle, game)
}

/// Until the game has been sent `count` lines, or a minute.
async fn sent(game: &TranscriptHandle, count: usize) -> Vec<String> {
    for _ in 0..600 {
        if game.lines().len() >= count {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    game.lines()
}

/// The game's reply: `lines`, then a prompt.
fn reply(lines: &str) -> Vec<u8> {
    format!("{lines}\n<prompt time=\"100\">&gt;</prompt>\n").into_bytes()
}

const CAST: &str = "Cast Roundtime 3 Seconds.";

#[tokio::test(start_paused = true)]
async fn a_cast_at_a_target_prepares_then_casts() {
    let (handle, game) = session(data("target", |_| {}));
    game.answer("prepare 901", &reply("Your spell is ready."));
    game.answer(
        "cast kobold",
        &reply(&format!("You gesture at a kobold.\n{CAST}")),
    );
    handle.send_typed("901 kobold").await;
    assert_eq!(sent(&game, 2).await, ["prepare 901", "cast kobold"]);
}

#[tokio::test(start_paused = true)]
async fn the_caster_off_sends_what_was_typed() {
    let (handle, game) = session(data("off", |settings| {
        settings.switch(false);
    }));
    handle.send_typed("901").await;
    assert_eq!(sent(&game, 1).await, ["901"]);
}

#[tokio::test(start_paused = true)]
async fn a_wait_is_waited_and_the_cast_sent_again() {
    let (handle, game) = session(data("wait", |_| {}));
    game.answer("incant 101", &reply("...wait 1 seconds."));
    game.answer("incant 101", &reply(CAST));
    handle.send_typed("101").await;
    assert_eq!(sent(&game, 2).await, ["incant 101", "incant 101"]);
}

#[tokio::test(start_paused = true)]
async fn a_spell_that_cannot_be_channeled_is_cast_plainly() {
    let (handle, game) = session(data("plain", |settings| {
        settings.set_verb("101", "channel").expect("a verb");
    }));
    game.answer(
        "incant 101 channel",
        &reply("You can only channel certain spells for extra power."),
    );
    game.answer("incant 101", &reply(CAST));
    handle.send_typed("101").await;
    assert_eq!(sent(&game, 2).await, ["incant 101 channel", "incant 101"]);
}

#[tokio::test(start_paused = true)]
async fn a_stance_spell_goes_to_its_stance_and_back_to_guarded() {
    let (handle, game) = session(data("stance", |settings| {
        settings.set_stance("901", "offensive").expect("a stance");
    }));
    game.answer(
        "stance offensive",
        &reply("You are now in an offensive stance."),
    );
    game.answer("incant 901", &reply(CAST));
    game.answer("stance guarded", &reply("You are now in a guarded stance."));
    handle.send_typed("901").await;
    assert_eq!(
        sent(&game, 3).await,
        ["stance offensive", "incant 901", "stance guarded"]
    );
}

/// A stance spell that fails -- no mana to prepare it -- still goes back to
/// guarded: the character is not left standing offensive.
#[tokio::test(start_paused = true)]
async fn a_stance_spell_that_fails_still_goes_back_to_guarded() {
    let (handle, game) = session(data("stance-failed", |settings| {
        settings.set_stance("901", "offensive").expect("a stance");
    }));
    game.answer(
        "stance offensive",
        &reply("You are now in an offensive stance."),
    );
    game.answer("prepare 901", &reply("But you don't have any mana!"));
    game.answer("stance guarded", &reply("You are now in a guarded stance."));
    handle.send_typed("901 kobold").await;
    assert_eq!(
        sent(&game, 3).await,
        ["stance offensive", "prepare 901", "stance guarded"]
    );
}

#[tokio::test(start_paused = true)]
async fn hide_follows_a_spell_on_the_hide_list() {
    let (handle, game) = session(data("hide", |settings| {
        settings.toggle_hide("101").expect("listed");
        settings.set_option("hide", "on").expect("on");
    }));
    game.answer("incant 101", &reply(CAST));
    handle.send_typed("101").await;
    assert_eq!(sent(&game, 2).await, ["incant 101", "hide"]);
}

#[tokio::test(start_paused = true)]
async fn casts_typed_together_run_in_order() {
    let (handle, game) = session(data("order", |_| {}));
    game.answer("incant 101", &reply(CAST));
    game.answer("incant 103", &reply(CAST));
    handle.send_typed("101").await;
    handle.send_typed("103").await;
    assert_eq!(sent(&game, 2).await, ["incant 101", "incant 103"]);
}

/// A cast waiting out cast roundtime is stopped by stopping everything, and
/// the cast typed after it is dropped too.
#[tokio::test(start_paused = true)]
async fn stopping_everything_stops_a_waiting_cast() {
    let (handle, game) = session(data("stop", |_| {}));
    game.say(b"<castTime value='120'/>\n<prompt time=\"100\">&gt;</prompt>\n");
    tokio::time::sleep(Duration::from_millis(200)).await;
    handle.send_typed("101").await;
    handle.send_typed("103").await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    handle.clear_queue().await;
    tokio::time::sleep(Duration::from_secs(40)).await;
    assert_eq!(game.lines(), Vec::<String>::new());
}

#[tokio::test(start_paused = true)]
async fn a_line_that_is_no_spell_goes_on_as_typed() {
    let (handle, game) = session(data("other", |_| {}));
    handle.send_typed("look").await;
    handle.send_typed("1234").await;
    assert_eq!(sent(&game, 2).await, ["look", "1234"]);
}
