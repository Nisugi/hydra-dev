//! Into the Elemental Confluence, through the real driver and a stand-in
//! game: the element asked, `attune sense` read, the instability found,
//! looked at and pushed, and what was learned kept.
//!
//! Blueprint: `go2.lic:1609-1830`.

use std::collections::BTreeMap;
use std::time::Duration;

use cena_map::{Map, Room, RoomId};
use hydra_net::{AnsweringSource, TranscriptHandle};
use hydra_session::Session;
use hydra_travel::walk::drive::{ELEMENT, Ended, LAST_INSTABILITY, Setting, Walked, walk};
use hydra_travel::walk::instability::Into;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

const PROMPT: &[u8] = b"<prompt time=\"1\">&gt;</prompt>\n";

/// A town square and its gate, and a room of the plane, which no exit
/// reaches.
const TOWN: &str = r#"[
  {"id":1,"uid":[1001],"title":["[Town Square]"],"description":["A busy square."],
   "paths":["Obvious paths: east"],"location":"the town",
   "exits":[{"to":2,"kind":"cardinal","cmd":"east","cost":1}]},
  {"id":2,"uid":[1002],"title":["[Town Gate]"],"description":["A gate. Guards watch."],
   "paths":["Obvious paths: west"],"location":"the town",
   "exits":[{"to":1,"kind":"cardinal","cmd":"west","cost":1}]},
  {"id":23282,"uid":[9001],"title":["[Elemental Confluence]"]}
]"#;

fn map_of(rooms: &str) -> Option<Map> {
    Map::from_rooms(serde_json::from_str::<Vec<Room>>(rooms).ok()?).ok()
}

fn said(text: &str) -> Vec<u8> {
    format!("{text}\n<prompt time=\"2\">&gt;</prompt>\n").into_bytes()
}

fn arrival(uid: u32, instability: bool) -> Vec<u8> {
    let objects = if instability {
        "<component id='room objs'>You also see an <a exist=\"7\" noun=\"instability\">\
         instability</a>.</component>\n"
    } else {
        ""
    };
    format!("<nav rm='{uid}'/>\n{objects}<prompt time=\"2\">&gt;</prompt>\n").into_bytes()
}

const WATERY: &str = "The air is oddly warped and distorted here, almost as if something \
    unseen was trying to push through from the other side of an invisible barrier.  Every so \
    often a puff of mist is emitted from the anomaly, which quickly reseals itself.";

type Walking = JoinHandle<(Walked, Vec<BTreeMap<String, String>>)>;

/// A character in the square, `here_shows` an instability there or not,
/// set out into the plane.
async fn set_out(here_shows: bool) -> (Walking, TranscriptHandle) {
    let (source, game) = AnsweringSource::logged_in(PROMPT);
    game.say(&arrival(1001, here_shows));
    let session = Session::new(source);
    let handle = session.handle();
    tokio::spawn(session.run());
    tokio::time::sleep(Duration::from_millis(50)).await;
    let walking = tokio::spawn(async move {
        let Some(map) = map_of(TOWN) else {
            unreachable!("the fixture is a map");
        };
        let setting = Setting {
            into: Some(Into::Plane),
            now: 1_000_000,
            ..Setting::default()
        };
        let stop = CancellationToken::new();
        let mut wrote = Vec::new();
        let walked = walk(
            &handle,
            &map,
            RoomId(23282),
            setting,
            &stop,
            |_| {},
            |memories| wrote.push(memories.clone()),
        )
        .await;
        (walked, wrote)
    });
    (walking, game)
}

/// Standing in it: attuned, sensed here, looked at, pushed.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn an_instability_here_is_looked_at_and_pushed() {
    let (walking, game) = set_out(true).await;
    game.answer("attune", &said("You are attuned to the Element of Water."));
    game.answer(
        "attune sense",
        &said("You feel a strong sense of instability surround you!"),
    );
    game.answer("look instability", &said(WATERY));
    game.answer("push instability with my soulstone", &arrival(9001, false));
    let (walked, wrote) = walking.await.unwrap();
    assert_eq!(walked.ended, Ended::Arrived);
    assert_eq!(
        game.lines(),
        [
            "attune",
            "attune sense",
            "look instability",
            "push instability with my soulstone"
        ]
    );
    let kept = wrote.last().cloned().unwrap_or_default();
    assert_eq!(kept.get(ELEMENT).map(String::as_str), Some("water"));
    assert_eq!(kept.get(LAST_INSTABILITY).map(String::as_str), Some("1"));
    let seen = walked.instabilities.unwrap();
    assert_eq!((seen[0].room, seen[0].element.as_str()), (1, "water"));
}

/// Pulled towards the gate: walked there, and the one there pushed.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_pull_is_followed_to_the_room_it_names() {
    let (walking, game) = set_out(false).await;
    game.answer("attune", &said("You are attuned to the Element of Water."));
    game.answer(
        "attune sense",
        &said(
            "You feel your senses being pulled towards a strong fluctuation...\n[Town Gate]\n\
             Guards watch.\nObvious paths: west",
        ),
    );
    game.answer("east", &arrival(1002, true));
    game.answer("look instability", &said(WATERY));
    game.answer("push instability with my soulstone", &arrival(9001, false));
    let (walked, wrote) = walking.await.unwrap();
    assert_eq!(walked.ended, Ended::Arrived);
    assert_eq!(
        game.lines(),
        [
            "attune",
            "attune sense",
            "east",
            "look instability",
            "push instability with my soulstone"
        ]
    );
    let kept = wrote.last().cloned().unwrap_or_default();
    assert_eq!(kept.get(LAST_INSTABILITY).map(String::as_str), Some("2"));
}

/// Attuned to nothing: said, and nothing more sent.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn not_attuned_halts_and_says_why() {
    let (walking, game) = set_out(false).await;
    game.answer("attune", &said("ATTUNE SET <element>"));
    let (walked, _) = walking.await.unwrap();
    assert!(
        matches!(&walked.ended, Ended::Halted(why) if why.contains("not attuned")),
        "{:?}",
        walked.ended
    );
    assert_eq!(game.lines(), ["attune"]);
}
