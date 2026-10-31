//! The walk over a real session: a stand-in game that answers each move
//! with the room it lands in.

use std::time::Duration;

use cena_map::{Map, Room, RoomId};
use hydra_net::{AnsweringSource, TranscriptHandle};
use hydra_session::{Origin, Session, SessionHandle};
use hydra_travel::walk::Why;
use hydra_travel::walk::drive::{Ended, Setting, Walked, walk};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

/// What the game says to a command nothing was scripted for: a prompt.
const PROMPT: &[u8] = b"<prompt time=\"1\">&gt;</prompt>\n";

/// ```text
///   1 --north-- 2 --north-- 3 --north-- 4
/// ```
/// The game's numbers are the ids plus a thousand, so a test that confused
/// the two would not find its room.
const ROOMS: &str = r#"[
  {"id":1,"uid":[1001],"exits":[{"to":2,"kind":"cardinal","cmd":"north","cost":1}]},
  {"id":2,"uid":[1002],"exits":[{"to":3,"kind":"cardinal","cmd":"north","cost":1}]},
  {"id":3,"uid":[1003],"exits":[{"to":4,"kind":"cardinal","cmd":"north","cost":1}]},
  {"id":4,"uid":[1004]}
]"#;

fn map() -> Option<Map> {
    let rooms: Vec<Room> = serde_json::from_str(ROOMS).ok()?;
    Map::from_rooms(rooms).ok()
}

/// The game putting the character in `uid`'s room.
fn arrival(uid: u32) -> Vec<u8> {
    format!("<nav rm='{uid}'/>\n<prompt time=\"2\">&gt;</prompt>\n").into_bytes()
}

/// A character in room 1, its session running; the walk to room 4 set out,
/// with every route it was shown. The login says nothing of its posture.
async fn set_out(
    stop: &CancellationToken,
) -> (
    JoinHandle<(Walked, Vec<Vec<u32>>)>,
    TranscriptHandle,
    SessionHandle,
) {
    set_out_after(stop, b"").await
}

/// What the login burst says of a character standing.
const STANDING: &[u8] = b"<indicator id=\"IconSTANDING\" visible=\"y\"/>\n";

/// [`set_out`], the game having said `login` first.
async fn set_out_after(
    stop: &CancellationToken,
    login: &[u8],
) -> (
    JoinHandle<(Walked, Vec<Vec<u32>>)>,
    TranscriptHandle,
    SessionHandle,
) {
    let (source, game) = AnsweringSource::logged_in(PROMPT);
    game.say(login);
    game.say(&arrival(1001));
    let session = Session::new(source);
    let handle = session.handle();
    tokio::spawn(session.run());
    // The login burst and the first room, folded before the walk joins.
    tokio::time::sleep(Duration::from_millis(50)).await;
    let (walking, stop) = (handle.clone(), stop.clone());
    let walk = tokio::spawn(async move {
        let Some(map) = map() else {
            return (
                Walked {
                    ended: Ended::Failed(Why::NoRoute),
                    last_room: None,
                    typeahead: None,
                    wrong_for_the_map: Vec::new(),
                    still_stored: Vec::new(),
                    stance_before: None,
                    speech_before: None,
                    still_out: Vec::new(),
                    instabilities: None,
                    took: Duration::ZERO,
                },
                Vec::new(),
            );
        };
        let mut shown = Vec::new();
        let walked = walk(
            &walking,
            &map,
            RoomId(4),
            Setting::default(),
            &stop,
            |route| {
                shown.push(route.to_vec());
            },
            |_| {},
        )
        .await;
        (walked, shown)
    });
    (walk, game, handle)
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_plain_way_is_walked_to_the_goal_and_shown_as_it_goes() {
    let stop = CancellationToken::new();
    let (walk, game, _handle) = set_out(&stop).await;
    for uid in [1002, 1003, 1004] {
        game.answer("north", &arrival(uid));
    }
    let (walked, shown) = walk.await.unwrap();
    assert_eq!(walked.ended, Ended::Arrived);
    assert_eq!(walked.last_room, Some(RoomId(4)));
    assert_eq!(game.lines(), ["north", "north", "north"]);
    // The route shortens as it is walked.
    assert_eq!(shown.first(), Some(&vec![1, 2, 3, 4]));
    assert!(shown.contains(&vec![3, 4]), "{shown:?}");
}

/// A stop ends the walk at once, and nothing is sent after it.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_stop_ends_the_walk_and_sends_nothing_more() {
    let stop = CancellationToken::new();
    let (walk, game, _handle) = set_out(&stop).await;
    game.answer("north", &arrival(1002));
    game.hold_replies();
    tokio::time::sleep(Duration::from_millis(100)).await;
    let sent = game.lines().len();
    stop.cancel();
    let (walked, _) = walk.await.unwrap();
    assert_eq!(walked.ended, Ended::Stopped);
    assert_eq!(game.lines().len(), sent, "nothing after the stop");
}

/// One of the player's Lich scripts moves the character: Hydra lets go,
/// rather than walk against a script that will go on moving the character.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_lich_script_that_moves_takes_the_walk_over() {
    let stop = CancellationToken::new();
    let (walk, game, handle) = set_out(&stop).await;
    game.hold_replies();
    tokio::time::sleep(Duration::from_millis(100)).await;
    // Lich's lines reach the game as Lich's.
    assert!(handle.write("go gate", Origin::Lich).await);
    let (walked, _) = walk.await.unwrap();
    assert_eq!(walked.ended, Ended::HandedToLich("go gate".to_owned()));
}

/// A Lich script that only looks does not take the walk over.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_lich_script_that_only_looks_leaves_the_walk_alone() {
    let stop = CancellationToken::new();
    let (walk, game, handle) = set_out(&stop).await;
    for uid in [1002, 1003, 1004] {
        game.answer("north", &arrival(uid));
    }
    assert!(handle.write("look", Origin::Lich).await);
    let (walked, _) = walk.await.unwrap();
    assert_eq!(walked.ended, Ended::Arrived);
}

/// A move the game never answers is sent again, twice, and the exit given
/// up; from the first room, with no other way, the trip has no route.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn silence_is_tried_again_and_then_given_up() {
    let stop = CancellationToken::new();
    let (walk, game, _handle) = set_out(&stop).await;
    let (walked, _) = walk.await.unwrap();
    assert_eq!(walked.ended, Ended::Failed(Why::NoRoute));
    assert_eq!(game.lines(), ["north", "north", "north"]);
}

/// The connection drops under the walk: it ends, and does not outlive it.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_dropped_connection_ends_the_walk() {
    let stop = CancellationToken::new();
    let (walk, game, _handle) = set_out(&stop).await;
    game.hold_replies();
    tokio::time::sleep(Duration::from_millis(100)).await;
    game.hang_up();
    let (walked, _) = walk.await.unwrap();
    assert_eq!(walked.ended, Ended::Lost);
}

/// A character that dies on the way stops walking at once, and says why:
/// a dead character's moves go nowhere, and sending them on for minutes
/// would only fill the story.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_dead_character_stops_walking() {
    let stop = CancellationToken::new();
    let (walk, game, _handle) = set_out(&stop).await;
    game.answer(
        "north",
        b"<nav rm='1002'/>\n<indicator id='IconDEAD' visible='y'/>\n<prompt time=\"2\">&gt;</prompt>\n",
    );
    let (walked, _) = walk.await.unwrap();
    assert!(
        matches!(&walked.ended, Ended::Halted(why) if why.contains("dead")),
        "{:?}",
        walked.ended
    );
    assert_eq!(game.lines(), ["north"]);
}

/// A character the game says is standing has its plain moves sent ahead:
/// after the first lands, the rest go out without waiting on each answer.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_standing_walker_sends_its_moves_ahead() {
    let stop = CancellationToken::new();
    let (walk, game, _handle) = set_out_after(&stop, STANDING).await;
    // Only the first move is answered: the others have only a prompt.
    game.answer("north", &arrival(1002));
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(
        game.lines(),
        ["north", "north", "north"],
        "the last two sent ahead, not waiting on room 3"
    );
    stop.cancel();
    let _ = walk.await;
}
