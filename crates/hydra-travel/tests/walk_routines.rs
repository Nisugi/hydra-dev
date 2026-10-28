//! Named routines, through the real driver and a stand-in game. What each
//! solver decides is tested by table beside it; this is the loop that runs
//! them: a routine's moves going back through the trip, its answers
//! reaching it, and the trip looking at where it landed -- and the
//! pre-flight around them.

use std::time::Duration;

use cena_map::{Map, Room, RoomId};
use hydra_net::{AnsweringSource, TranscriptHandle};
use hydra_session::Session;
use hydra_travel::settings::TravelSettings;
use hydra_travel::walk::drive::{Ended, Setting, Walked, walk};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

const PROMPT: &[u8] = b"<prompt time=\"1\">&gt;</prompt>\n";

fn arrival(uid: u32) -> Vec<u8> {
    format!("<nav rm='{uid}'/>\n<prompt time=\"2\">&gt;</prompt>\n").into_bytes()
}

/// An arrival in a room that shows a thing.
fn arrival_showing(uid: u32, noun: &str) -> Vec<u8> {
    format!(
        "<nav rm='{uid}'/>\n<component id='room objs'>You also see a <a exist=\"5\" \
         noun=\"{noun}\">{noun}</a>.</component>\n<prompt time=\"2\">&gt;</prompt>\n"
    )
    .into_bytes()
}

/// What a test sets out with: the Travel page's settings and the memories.
#[derive(Default)]
struct TravelNotes {
    settings: std::collections::BTreeMap<String, String>,
    memories: std::collections::BTreeMap<String, String>,
}

/// `rooms` as a map; `None` is a broken fixture, which a test unwraps.
fn map_of(rooms: &str) -> Option<Map> {
    Map::from_rooms(serde_json::from_str::<Vec<Room>>(rooms).ok()?).ok()
}

/// A character in room 1 (the game's 1001), walking to `goal`.
async fn set_out_on(
    map: Map,
    goal: u32,
    notes: TravelNotes,
) -> (JoinHandle<Walked>, TranscriptHandle, CancellationToken) {
    set_out_from(&arrival(1001), map, goal, notes).await
}

/// [`set_out_on`], the walker standing where `start` tells the game it is.
async fn set_out_from(
    start: &[u8],
    map: Map,
    goal: u32,
    notes: TravelNotes,
) -> (JoinHandle<Walked>, TranscriptHandle, CancellationToken) {
    let (source, transcript) = AnsweringSource::logged_in(PROMPT);
    transcript.say(start);
    let session = Session::new(source);
    let handle = session.handle();
    let session_cancel = session.cancel_token();
    tokio::spawn(session.run());
    tokio::time::sleep(Duration::from_millis(50)).await;
    let walking = tokio::spawn(async move {
        let setting = Setting {
            settings: TravelSettings(notes.settings),
            memories: notes.memories,
            ..Setting::default()
        };
        let stop = CancellationToken::new();
        Box::pin(walk(
            &handle,
            &map,
            RoomId(goal),
            setting,
            &stop,
            |_| {},
            |_| {},
        ))
        .await
    });
    (walking, transcript, session_cancel)
}

/// [`set_out_on`], with the session's events to watch.
async fn set_out_watching(
    map: Map,
    goal: u32,
) -> (
    JoinHandle<Walked>,
    TranscriptHandle,
    CancellationToken,
    tokio::sync::broadcast::Receiver<hydra_session::Event>,
) {
    let (source, transcript) = AnsweringSource::logged_in(PROMPT);
    transcript.say(&arrival(1001));
    let session = Session::new(source);
    let handle = session.handle();
    let events = handle.subscribe();
    let session_cancel = session.cancel_token();
    tokio::spawn(session.run());
    tokio::time::sleep(Duration::from_millis(50)).await;
    let walking = tokio::spawn(async move {
        let stop = CancellationToken::new();
        Box::pin(walk(
            &handle,
            &map,
            RoomId(goal),
            Setting::default(),
            &stop,
            |_| {},
            |_| {},
        ))
        .await
    });
    (walking, transcript, session_cancel, events)
}

/// A routine that cannot cross says so, by name, as the walk goes round.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_routine_that_cannot_cross_is_named_to_the_player() {
    let (walk, transcript, session, mut events) = set_out_watching(map_of(DOOR).unwrap(), 2).await;
    transcript.answer("east", &arrival(1003));
    transcript.answer("north", &arrival(1002));
    let travelled = walk.await.expect("the walk must not panic");
    assert_eq!(travelled.ended, Ended::Arrived);
    let said: Vec<String> = std::iter::from_fn(|| events.try_recv().ok())
        .filter_map(|event| match event {
            hydra_session::Event::Notice(notice) => Some(notice.lines().join(" ")),
            _ => None,
        })
        .collect();
    assert!(
        said.iter()
            .any(|line| line.contains("the guild password could not be crossed")),
        "{said:?}"
    );
    session.cancel();
}

/// The guild door 1 -> 2, and a long way round by 3.
const DOOR: &str = r#"[
  {"id":1,"uid":[1001],"exits":[
     {"to":2,"kind":"scripted","routine":{"name":"guild_password"},"cost":1},
     {"to":3,"kind":"cardinal","cmd":"east","cost":50}]},
  {"id":3,"uid":[1003],"exits":[{"to":2,"kind":"cardinal","cmd":"north","cost":50}]},
  {"id":2,"uid":[1002]}
]"#;

fn with_password() -> TravelNotes {
    let mut notes = TravelNotes::default();
    notes
        .settings
        .insert("rogue_password".into(), "kick, slap".into());
    notes
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_routine_is_run_and_the_trip_walks_on_from_where_it_landed() {
    let (walk, transcript, session) = set_out_on(map_of(DOOR).unwrap(), 2, with_password()).await;
    transcript.answer("go door", &arrival(1002));
    let travelled = walk.await.expect("the walk must not panic");
    assert_eq!(travelled.ended, Ended::Arrived);
    assert_eq!(
        transcript.lines(),
        ["lean door", "kick door", "slap door", "go door"]
    );
    session.cancel();
}

/// The door does not open: the routine ran and the walker never moved, so
/// the exit is given up for the trip -- not tried twenty times.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_routine_that_moved_nobody_is_not_tried_again() {
    let (walk, transcript, session) = set_out_on(map_of(DOOR).unwrap(), 2, with_password()).await;
    transcript.answer("east", &arrival(1003));
    transcript.answer("north", &arrival(1002));
    let travelled = walk.await.expect("the walk must not panic");
    assert_eq!(travelled.ended, Ended::Arrived);
    let lines = transcript.lines();
    assert_eq!(
        lines.iter().filter(|line| *line == "lean door").count(),
        1,
        "{lines:?}"
    );
    assert_eq!(lines[lines.len() - 2..], ["east", "north"]);
    session.cancel();
}

/// A circuit 1 -> 4 -> 1, and a thread that shows in 4 and leads to 2 --
/// though the map's exit says 9, because nobody knows where a thread lands.
const RIFT: &str = r#"[
  {"id":1,"uid":[1001],"exits":[
     {"to":9,"kind":"scripted","cost":1,"routine":{"name":"patrol",
        "starts":[1,4],"dirs":["north","south"],
        "landmarks":[{"noun":"thread","enter":"climb thread"}],"after":["stand"]}}]},
  {"id":4,"uid":[1004]},
  {"id":2,"uid":[1002],"exits":[{"to":9,"kind":"cardinal","cmd":"out","cost":1}]},
  {"id":9,"uid":[1009]}
]"#;

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_patrol_goes_round_until_it_sees_the_way_out_and_then_plans_again() {
    let (walk, transcript, session) =
        set_out_on(map_of(RIFT).unwrap(), 9, TravelNotes::default()).await;
    transcript.answer("north", &arrival_showing(1004, "thread"));
    transcript.answer("climb thread", &arrival(1002));
    transcript.answer("out", &arrival(1009));
    let travelled = walk.await.expect("the walk must not panic");
    assert_eq!(travelled.ended, Ended::Arrived);
    assert_eq!(
        transcript.lines(),
        ["north", "climb thread", "stand", "out"]
    );
    session.cancel();
}

/// Batched there: 1 -east- 2 -east- 3 -east- 4, and the patrol at 4.
const BATCHED_RIFT: &str = r#"[
  {"id":1,"uid":[1001],"exits":[{"to":2,"kind":"cardinal","cmd":"east","cost":1}]},
  {"id":2,"uid":[1002],"exits":[{"to":3,"kind":"cardinal","cmd":"east","cost":1}]},
  {"id":3,"uid":[1003],"exits":[{"to":4,"kind":"cardinal","cmd":"east","cost":1}]},
  {"id":4,"uid":[1004],"exits":[
     {"to":9,"kind":"scripted","cost":1,"routine":{"name":"patrol",
        "starts":[4,5],"dirs":["north","south"],
        "landmarks":[{"noun":"thread","enter":"climb thread"}]}}]},
  {"id":5,"uid":[1005]},
  {"id":6,"uid":[1006],"exits":[{"to":9,"kind":"cardinal","cmd":"out","cost":1}]},
  {"id":9,"uid":[1009]}
]"#;

/// A routine that reads the room is not asked before the room is told:
/// arriving by a batch, the move lands at `<nav>`, and the room's things
/// come after it. The patrol here waits for them, and sees the thread.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_routine_waits_for_the_room_it_arrived_in_to_be_told() {
    let (walk, transcript, session) =
        set_out_on(map_of(BATCHED_RIFT).unwrap(), 9, TravelNotes::default()).await;
    transcript
        .say(b"<indicator id=\"IconSTANDING\" visible=\"y\"/>\n<prompt time=\"1\">&gt;</prompt>\n");
    transcript.answer("east", &arrival(1002));
    transcript.answer("east", &arrival(1003));
    // The last east: the room changes, and is told a moment later.
    transcript.answer("east", b"<nav rm='1004'/>\n");
    transcript.answer("climb thread", &arrival(1006));
    transcript.answer("out", &arrival(1009));
    tokio::time::sleep(Duration::from_secs(1)).await;
    transcript.say(
        b"<component id='room objs'>You also see a <a exist=\"5\" noun=\"thread\">thread</a>.\
          </component>\n<prompt time=\"2\">&gt;</prompt>\n",
    );
    let travelled = walk.await.expect("the walk must not panic");
    assert_eq!(travelled.ended, Ended::Arrived);
    let lines = transcript.lines();
    assert_eq!(lines[..3], ["east", "east", "east"], "{lines:?}");
    assert_eq!(
        lines.get(3).map(String::as_str),
        Some("climb thread"),
        "{lines:?}"
    );
    session.cancel();
}

/// A search that walks: 1 -east- 2 -east- 3 -east- 4, the portal sought
/// in 4, and through it to 9.
const SEARCHED: &str = r#"[
  {"id":1,"uid":[1001],"exits":[
     {"to":2,"kind":"cardinal","cmd":"east","cost":50},
     {"to":9,"kind":"scripted","cost":1,"routine":{"name":"search_rooms",
        "rooms":[4],"sees":"portal","enter":"go portal"}}]},
  {"id":2,"uid":[1002],"exits":[{"to":3,"kind":"cardinal","cmd":"east","cost":1}]},
  {"id":3,"uid":[1003],"exits":[{"to":4,"kind":"cardinal","cmd":"east","cost":1}]},
  {"id":4,"uid":[1004]},
  {"id":9,"uid":[1009]}
]"#;

/// A routine's walk to a room ends when the room is told, not at its
/// `<nav>`: sent ahead, the last move lands before the room's things come,
/// and the search here waits for them and sees the portal.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_routines_walk_ends_when_the_room_is_told() {
    let (walk, transcript, session) =
        set_out_on(map_of(SEARCHED).unwrap(), 9, TravelNotes::default()).await;
    transcript
        .say(b"<indicator id=\"IconSTANDING\" visible=\"y\"/>\n<prompt time=\"1\">&gt;</prompt>\n");
    transcript.answer("east", &arrival(1002));
    transcript.answer("east", &arrival(1003));
    // The last east: the room changes, and is told a moment later.
    transcript.answer("east", b"<nav rm='1004'/>\n");
    transcript.answer("go portal", &arrival(1009));
    tokio::time::sleep(Duration::from_secs(1)).await;
    transcript.say(
        b"<component id='room objs'>You also see a <a exist=\"5\" noun=\"portal\">portal</a>.\
          </component>\n<prompt time=\"2\">&gt;</prompt>\n",
    );
    let travelled = walk.await.expect("the walk must not panic");
    let lines = transcript.lines();
    assert_eq!(travelled.ended, Ended::Arrived, "{lines:?}");
    assert_eq!(lines, ["east", "east", "east", "go portal"]);
    session.cancel();
}

/// 1 --north, fifty silver--> 2, and a bank east of 1.
const FERRY: &str = r#"[
  {"id":1,"uid":[1001],"tags":["silver-cost:2:50"],"exits":[
     {"to":2,"kind":"cardinal","cmd":"north","cost":5},
     {"to":3,"kind":"cardinal","cmd":"east","cost":1}]},
  {"id":3,"uid":[1003],"tags":["bank"],"exits":[{"to":1,"kind":"cardinal","cmd":"west","cost":1}]},
  {"id":2,"uid":[1002]}
]"#;

fn wealth(silver: u32) -> Vec<u8> {
    format!("You have {silver} silver with you.\n<prompt time=\"2\">&gt;</prompt>\n").into_bytes()
}

fn with(settings: &[&str]) -> TravelNotes {
    let mut notes = TravelNotes::default();
    for setting in settings {
        notes.settings.insert((*setting).into(), "true".into());
    }
    notes
}

/// Short of the fare and allowed the bank, the trip
/// goes there first, withdraws the difference, and then sets out.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_walker_short_of_the_fare_goes_by_the_bank() {
    let (walk, transcript, session) =
        set_out_on(map_of(FERRY).unwrap(), 2, with(&["get_silvers"])).await;
    transcript.answer("wealth quiet", &wealth(10));
    transcript.answer("east", &arrival(1003));
    transcript.answer("wealth quiet", &wealth(10));
    transcript.answer("wealth quiet", &wealth(50));
    transcript.answer("west", &arrival(1001));
    transcript.answer("north", &arrival(1002));
    let travelled = walk.await.expect("the walk must not panic");
    assert_eq!(travelled.ended, Ended::Arrived);
    assert_eq!(
        transcript.lines(),
        [
            "wealth quiet",
            "east",
            "bank account",
            "wealth quiet",
            "withdraw 40 silvers",
            "wealth quiet",
            "west",
            "north"
        ]
    );
    session.cancel();
}

/// The bank has not enough: the trip stops, saying why.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_bank_that_cannot_cover_the_fare_stops_the_trip() {
    let (walk, transcript, session) =
        set_out_on(map_of(FERRY).unwrap(), 2, with(&["get_silvers"])).await;
    transcript.answer("wealth quiet", &wealth(10));
    transcript.answer("east", &arrival(1003));
    transcript.answer("wealth quiet", &wealth(10));
    transcript.answer("wealth quiet", &wealth(10));
    let travelled = walk.await.expect("the walk must not panic");
    assert!(
        matches!(&travelled.ended, Ended::Halted(why) if why.contains("not enough silver")),
        "{:?}",
        travelled.ended
    );
    assert_eq!(
        transcript.lines().last().map(String::as_str),
        Some("wealth quiet")
    );
    session.cancel();
}

/// The FERRY map with a second bank south of the first, on the Isle of
/// Four Winds.
const TWO_BANKS: &str = r#"[
  {"id":1,"uid":[1001],"tags":["silver-cost:2:50"],"exits":[
     {"to":2,"kind":"cardinal","cmd":"north","cost":5},
     {"to":3,"kind":"cardinal","cmd":"east","cost":1}]},
  {"id":3,"uid":[1003],"location":"Wehnimer's Landing","tags":["bank"],"exits":[
     {"to":1,"kind":"cardinal","cmd":"west","cost":1},
     {"to":4,"kind":"cardinal","cmd":"south","cost":1}]},
  {"id":4,"uid":[1004],"location":"the Isle of Four Winds","tags":["bank"],"exits":[
     {"to":3,"kind":"cardinal","cmd":"north","cost":1}]},
  {"id":2,"uid":[1002]}
]"#;

/// A `bank account` listing: the Landing's account and Four Winds'.
fn listing(landing: u32, four_winds: u32) -> Vec<u8> {
    format!(
        "You currently have the following amounts on deposit:\n\
         \x20    First Elanith Secured Bank: {landing}\n\
         \x20              Four Winds Bank: {four_winds}\n\
         \x20                       Total: {}\n\
         <prompt time=\"2\">&gt;</prompt>\n",
        landing + four_winds
    )
    .into_bytes()
}

/// The listing says the nearest bank holds too little and another that
/// the walker can reach holds enough: the withdrawal is made there.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_bank_too_poor_sends_the_walker_to_one_that_can_pay() {
    let (walk, transcript, session) =
        set_out_on(map_of(TWO_BANKS).unwrap(), 2, with(&["get_silvers"])).await;
    transcript.answer("wealth quiet", &wealth(10));
    transcript.answer("east", &arrival(1003));
    transcript.answer("bank account", &listing(5, 1000));
    transcript.answer("wealth quiet", &wealth(10));
    transcript.answer("south", &arrival(1004));
    transcript.answer("wealth quiet", &wealth(10));
    transcript.answer("wealth quiet", &wealth(50));
    transcript.answer("north", &arrival(1003));
    transcript.answer("west", &arrival(1001));
    transcript.answer("north", &arrival(1002));
    let travelled = walk.await.expect("the walk must not panic");
    assert_eq!(travelled.ended, Ended::Arrived);
    assert_eq!(
        transcript.lines(),
        [
            "wealth quiet",
            "east",
            "bank account",
            "wealth quiet",
            "south",
            "wealth quiet",
            "withdraw 40 silvers",
            "wealth quiet",
            "north",
            "west",
            "north"
        ]
    );
    session.cancel();
}

/// The listing says the nearest bank holds enough: no other is walked to.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_bank_that_can_pay_is_the_one_asked() {
    let (walk, transcript, session) =
        set_out_on(map_of(TWO_BANKS).unwrap(), 2, with(&["get_silvers"])).await;
    transcript.answer("wealth quiet", &wealth(10));
    transcript.answer("east", &arrival(1003));
    transcript.answer("bank account", &listing(100, 1000));
    transcript.answer("wealth quiet", &wealth(10));
    transcript.answer("wealth quiet", &wealth(50));
    transcript.answer("west", &arrival(1001));
    transcript.answer("north", &arrival(1002));
    let travelled = walk.await.expect("the walk must not panic");
    assert_eq!(travelled.ended, Ended::Arrived);
    assert_eq!(
        transcript.lines(),
        [
            "wealth quiet",
            "east",
            "bank account",
            "wealth quiet",
            "withdraw 40 silvers",
            "wealth quiet",
            "west",
            "north"
        ]
    );
    session.cancel();
}

/// No bank the walker can reach holds enough: the trip stops at the
/// listing, asking no teller.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn no_bank_that_can_pay_stops_the_trip() {
    let (walk, transcript, session) =
        set_out_on(map_of(TWO_BANKS).unwrap(), 2, with(&["get_silvers"])).await;
    transcript.answer("wealth quiet", &wealth(10));
    transcript.answer("east", &arrival(1003));
    transcript.answer("bank account", &listing(5, 7));
    transcript.answer("wealth quiet", &wealth(10));
    let travelled = walk.await.expect("the walk must not panic");
    assert!(
        matches!(&travelled.ended, Ended::Halted(why) if why.contains("no bank you can reach")),
        "{:?}",
        travelled.ended
    );
    assert_eq!(
        transcript.lines(),
        ["wealth quiet", "east", "bank account", "wealth quiet"]
    );
    session.cancel();
}

/// Enough in hand: the bank is never visited and nothing is withdrawn.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_walker_with_the_fare_just_goes() {
    let (walk, transcript, session) =
        set_out_on(map_of(FERRY).unwrap(), 2, with(&["get_silvers"])).await;
    transcript.answer("wealth quiet", &wealth(50));
    transcript.answer("north", &arrival(1002));
    let travelled = walk.await.expect("the walk must not panic");
    assert_eq!(travelled.ended, Ended::Arrived);
    assert_eq!(transcript.lines(), ["wealth quiet", "north"]);
    session.cancel();
}

/// `wealth quiet` answered with nothing the model can read: how much is
/// carried is **unknown**, not nothing. The walker says so and goes, as it
/// does with `get_silvers` off -- no bank, no withdrawal. Taking unknown for
/// none would send the walker `east` to the bank for nothing.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn silver_nobody_stated_is_not_taken_for_none() {
    let (walk, transcript, session) =
        set_out_on(map_of(FERRY).unwrap(), 2, with(&["get_silvers"])).await;
    // `wealth quiet` is left to the source's own reply: a bare prompt.
    transcript.answer("north", &arrival(1002));
    let travelled = walk.await.expect("the walk must not panic");
    assert_eq!(travelled.ended, Ended::Arrived);
    assert_eq!(transcript.lines(), ["wealth quiet", "north"]);
    session.cancel();
}

/// A caravan: ordered at 1, it carries the walker through a sleigh no map
/// knows, and the game says when it stops, at 2.
const CARAVAN: &str = r#"[
  {"id":1,"uid":[1001],"exits":[
     {"to":2,"kind":"scripted","cost":3600,"steps":[
        {"put":"inquire"},{"put":"order 3"},{"put":"order confirm"},
        {"await_any":["The wagon comes to a halt","the caravan comes to a stop"]}]}]},
  {"id":2,"uid":[1002]}
]"#;

/// Boarding lands the walker in a room the map does not know, and the ride
/// takes far longer than a lost walker is given: the crossing is waiting
/// for the game's word, so the walk waits with it, and goes on from where
/// the caravan stops.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_ride_through_rooms_off_the_map_is_waited_out() {
    let (walk, transcript, session) =
        set_out_on(map_of(CARAVAN).unwrap(), 2, TravelNotes::default()).await;
    transcript.answer("inquire", PROMPT);
    transcript.answer("order 3", PROMPT);
    transcript.answer("order confirm", &arrival(9_999_999));
    let game = transcript.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(150)).await;
        game.say(b"With a groan and a creak, the caravan comes to a stop.\n");
        game.say(&arrival(1002));
    });
    let travelled = walk.await.expect("the walk must not panic");
    assert_eq!(travelled.ended, Ended::Arrived);
    assert_eq!(transcript.lines(), ["inquire", "order 3", "order confirm"]);
    session.cancel();
}

/// North is five seconds; the urchins' way is one, for a walker who has them.
const URCHINS: &str = r#"[
  {"id":1,"uid":[1001],"exits":[
     {"to":2,"kind":"cardinal","cmd":"north","cost":5},
     {"to":2,"kind":"other","cmd":"urchin guide 2","cost":{"when":{"flag":"urchin_access"},"then":1}}]},
  {"id":2,"uid":[1002]}
]"#;

/// `urchin_access` is a fact the map asks for and only the game can give:
/// asked once, before the first plan, and only of a profile that uses them.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn urchin_access_is_asked_before_the_plan_and_prices_it() {
    let (walk, transcript, session) =
        set_out_on(map_of(URCHINS).unwrap(), 2, with(&["use_urchins"])).await;
    transcript.answer(
        "urchin status",
        b"You have permanent access to the urchin guides.\n<prompt time=\"2\">&gt;</prompt>\n",
    );
    transcript.answer("urchin guide 2", &arrival(1002));
    let travelled = walk.await.expect("the walk must not panic");
    assert_eq!(travelled.ended, Ended::Arrived);
    assert_eq!(transcript.lines(), ["urchin status", "urchin guide 2"]);
    session.cancel();
}

/// The answer is kept: the same walker's next trip does not ask again. A
/// hunt walks to every room as a trip of its own, so asking each time would
/// ask in every room.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn urchin_access_already_known_is_not_asked_again() {
    let (source, transcript) = AnsweringSource::logged_in(PROMPT);
    // The game said so before the walk: the model keeps it.
    transcript.say(
        b"You have permanent access to the urchin guides.\n<prompt time=\"1\">&gt;</prompt>\n",
    );
    transcript.say(&arrival(1001));
    let session = Session::new(source);
    let handle = session.handle();
    let session_cancel = session.cancel_token();
    tokio::spawn(session.run());
    transcript.answer("urchin guide 2", &arrival(1002));
    tokio::time::sleep(Duration::from_millis(50)).await;
    let map = map_of(URCHINS).unwrap();
    let notes = with(&["use_urchins"]);
    let setting = Setting {
        settings: TravelSettings(notes.settings),
        ..Setting::default()
    };
    let stop = CancellationToken::new();
    let travelled = Box::pin(walk(
        &handle,
        &map,
        RoomId(2),
        setting,
        &stop,
        |_| {},
        |_| {},
    ))
    .await;
    assert_eq!(travelled.ended, Ended::Arrived);
    assert_eq!(transcript.lines(), ["urchin guide 2"]);
    session_cancel.cancel();
}

/// Voln's symbol, 1 -> 2, where 2 is the Red Forest.
const SEEKING: &str = r#"[
  {"id":1,"uid":[1001],"exits":[
     {"to":2,"kind":"scripted","routine":{"name":"seeking"},"cost":1}]},
  {"id":2,"uid":[1002],"title":["[Red Forest, Path]"]}
]"#;

fn vision(name: &str) -> Vec<u8> {
    format!(
        "Your vision is pulled away from you...\n<style id=\"roomName\" />{name}\n\
         <style id=\"\"/>Tall trees crowd the path.\n<prompt time=\"2\">&gt;</prompt>\n"
    )
    .into_bytes()
}

/// The vision's room name is told by its markup, through the real parser:
/// the wrong place is asked past, and the right one confirmed.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn seeking_reads_the_visions_room_name_off_the_wire() {
    let (walk, transcript, session) =
        set_out_on(map_of(SEEKING).unwrap(), 2, TravelNotes::default()).await;
    transcript.answer("symbol of seeking", &vision("[Icemule Trace, South Gate]"));
    transcript.answer("symbol of seeking", &vision("[Red Forest, Path] (24715)"));
    let mut fog = b"Your surroundings blur into a white fog.\n".to_vec();
    fog.extend(arrival(1002));
    transcript.answer("symbol of seeking confirm", &fog);
    let travelled = walk.await.expect("the walk must not panic");
    assert_eq!(travelled.ended, Ended::Arrived);
    assert_eq!(
        transcript.lines(),
        [
            "symbol of seeking",
            "symbol of seeking",
            "symbol of seeking confirm"
        ]
    );
    session.cancel();
}

/// A stranger's prompt can come before the vision. Were it taken to end the
/// symbol's answer, the vision would land in the next offer's and the walker
/// be taken one offer late. The offer is read from its own vision on,
/// whatever prompts came first.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn seeking_waits_past_a_strangers_prompt_for_its_own_vision() {
    let (walk, transcript, session) =
        set_out_on(map_of(SEEKING).unwrap(), 2, TravelNotes::default()).await;
    transcript.answer(
        "symbol of seeking",
        b"Bob just arrived.\n<prompt time=\"2\">&gt;</prompt>\n",
    );
    // What a second offer would show, if one were made.
    transcript.answer("symbol of seeking", &vision("[Icemule Trace, South Gate]"));
    let mut fog = b"Your surroundings blur into a white fog.\n".to_vec();
    fog.extend(arrival(1002));
    transcript.answer("symbol of seeking confirm", &fog);
    // A bracketed line that is not a vision, and then the first offer's own.
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    transcript.say(b"[Announcement: the gates close at dusk.]\n<prompt time=\"3\">&gt;</prompt>\n");
    tokio::time::sleep(std::time::Duration::from_millis(700)).await;
    transcript.say(&vision("[Red Forest, Path]"));
    let travelled = walk.await.expect("the walk must not panic");
    assert_eq!(travelled.ended, Ended::Arrived);
    assert_eq!(
        transcript.lines(),
        ["symbol of seeking", "symbol of seeking confirm"]
    );
    session.cancel();
}

/// 1 -> 2 -> 3, plainly.
const ROAD: &str = r#"[
  {"id":1,"uid":[1001],"exits":[{"to":2,"kind":"cardinal","cmd":"north","cost":1}]},
  {"id":2,"uid":[1002],"exits":[{"to":3,"kind":"cardinal","cmd":"north","cost":1}]},
  {"id":3,"uid":[1003]}
]"#;

/// With `stop_for_dead` on, a body in the room stops the trip, saying why;
/// with it off, the walk goes on.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_body_on_the_road_stops_a_trip_that_was_asked_to() {
    let beside_the_dead = b"<nav rm='1002'/>\n<component id='room players'>Also here: \
        <a exist=\"-1\" noun=\"Demandred\">Demandred</a> who appears dead.</component>\n\
        <prompt time=\"2\">&gt;</prompt>\n";
    for (settings, halts, sent) in [
        (with(&["stop_for_dead"]), true, vec!["north"]),
        (TravelNotes::default(), false, vec!["north", "north"]),
    ] {
        let (walk, transcript, session) = set_out_on(map_of(ROAD).unwrap(), 3, settings).await;
        transcript.answer("north", beside_the_dead);
        transcript.answer("north", &arrival(1003));
        let travelled = walk.await.expect("the walk must not panic");
        if halts {
            assert!(
                matches!(travelled.ended, Ended::Halted(_)),
                "{:?}",
                travelled.ended
            );
        } else {
            assert_eq!(travelled.ended, Ended::Arrived);
        }
        assert_eq!(transcript.lines(), sent);
        session.cancel();
    }
}

/// A walk that sets out in a player's shop, which no map holds, steps out
/// of it first, and then walks: by `out` where the shop has one, and by its
/// first exit and then `out` where it has not.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_walk_from_a_players_shop_steps_out_first() {
    let shop = |exits: &str| {
        format!(
            "<nav rm='631005'/>\n<streamWindow id='room' title='Room' \
             subtitle=\" - [Lirdena's Outfitting]\"/>\n<compass>{exits}</compass>\n\
             <prompt time=\"2\">&gt;</prompt>\n"
        )
        .into_bytes()
    };
    for (exits, sent) in [
        ("<dir value=\"out\"/>", vec!["out", "north", "north"]),
        ("<dir value=\"w\"/>", vec!["w", "out", "north", "north"]),
    ] {
        let (walk, transcript, session) = set_out_from(
            &shop(exits),
            map_of(ROAD).unwrap(),
            3,
            TravelNotes::default(),
        )
        .await;
        transcript.answer("w", &shop("<dir value=\"out\"/>"));
        transcript.answer("out", &arrival(1001));
        transcript.answer("north", &arrival(1002));
        transcript.answer("north", &arrival(1003));
        let travelled = walk.await.expect("the walk must not panic");
        assert_eq!(travelled.ended, Ended::Arrived);
        assert_eq!(transcript.lines(), sent);
        session.cancel();
    }
}

/// The `delay` setting is waited after each move.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn delay_is_waited_in_every_room_walked_into() {
    let mut notes = TravelNotes::default();
    notes.settings.insert("delay".into(), "7".into());
    let began = tokio::time::Instant::now();
    let (walk, transcript, session) = set_out_on(map_of(ROAD).unwrap(), 3, notes).await;
    transcript.answer("north", &arrival(1002));
    transcript.answer("north", &arrival(1003));
    let travelled = walk.await.expect("the walk must not panic");
    assert_eq!(travelled.ended, Ended::Arrived);
    // Two rooms walked into, seven seconds each, in virtual time.
    let took = began.elapsed();
    assert!(
        took >= std::time::Duration::from_secs(14) && took < std::time::Duration::from_secs(20),
        "{took:?}"
    );
    session.cancel();
}

/// The long way to the Hinterwilds passes the encampment (29860); the Abbey's
/// teleporter is a step from the start.
const HINTERWILDS: &str = r#"[
  {"id":1,"uid":[1001],"location":"Icemule Trace","exits":[
     {"to":29860,"kind":"cardinal","cmd":"north","cost":500},
     {"to":31064,"kind":"cardinal","cmd":"east","cost":1}]},
  {"id":31064,"uid":[4132054],"location":"the Abbey","title":["[Abbey, Teleportation Chamber]"]},
  {"id":29860,"uid":[7503001],"location":"the Hinterwilds","exits":[
     {"to":29876,"kind":"cardinal","cmd":"south","cost":1}]},
  {"id":29876,"uid":[7503253],"location":"the Hinterwilds","exits":[
     {"to":29860,"kind":"cardinal","cmd":"out","cost":1}]}
]"#;

fn fragments(count: u32) -> Vec<u8> {
    format!(
        "You are carrying {count} gigas artifact fragments.\n<prompt time=\"2\">&gt;</prompt>\n"
    )
    .into_bytes()
}

/// With enough gigas fragments, the teleporter; without, the walk.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn the_hinterwilds_are_reached_by_fragments_when_there_are_enough() {
    let (walk, transcript, session) = set_out_on(
        map_of(HINTERWILDS).unwrap(),
        29860,
        with(&["use_gigas_hwtravel"]),
    )
    .await;
    transcript.answer("wealth gigas", &fragments(6));
    transcript.answer("east", &arrival(4_132_054));
    transcript.answer("go sliver", &arrival(7_503_253));
    transcript.answer("out", &arrival(7_503_001));
    let travelled = walk.await.expect("the walk must not panic");
    assert_eq!(travelled.ended, Ended::Arrived);
    assert_eq!(
        transcript.lines(),
        ["wealth gigas", "east", "go sliver", "go sliver", "out"]
    );
    session.cancel();

    let (walk, transcript, session) = set_out_on(
        map_of(HINTERWILDS).unwrap(),
        29860,
        with(&["use_gigas_hwtravel"]),
    )
    .await;
    transcript.answer("wealth gigas", &fragments(3));
    transcript.answer("north", &arrival(7_503_001));
    let travelled = walk.await.expect("the walk must not panic");
    assert_eq!(travelled.ended, Ended::Arrived);
    assert_eq!(transcript.lines(), ["wealth gigas", "north"]);
    session.cancel();
}

/// Out of the Hinterwilds from outside them: Mist Harbor's bank (1), back
/// by the scarab to Cold River (29869), and the long way out by the
/// encampment (29860) to Solhaven (50). The workroom (29876) is a step from
/// Cold River; its `order 3` lands at the Abbey (31064), a step from
/// Solhaven.
const THROUGH_THE_HINTERWILDS: &str = r#"[
  {"id":1,"uid":[1001],"location":"the Isle of Four Winds","exits":[
     {"to":29869,"kind":"cardinal","cmd":"west","cost":1}]},
  {"id":29869,"uid":[7503202],"location":"the Hinterwilds","exits":[
     {"to":29860,"kind":"cardinal","cmd":"north","cost":5},
     {"to":29876,"kind":"cardinal","cmd":"south","cost":1}]},
  {"id":29860,"uid":[7503001],"location":"the Hinterwilds","exits":[
     {"to":50,"kind":"cardinal","cmd":"northeast","cost":500}]},
  {"id":29876,"uid":[7503253],"location":"the Hinterwilds","exits":[
     {"to":29869,"kind":"cardinal","cmd":"out","cost":1}]},
  {"id":31064,"uid":[4132054],"location":"the Abbey","title":["[Abbey, Teleportation Chamber]"],"exits":[
     {"to":50,"kind":"cardinal","cmd":"east","cost":1}]},
  {"id":50,"uid":[5050],"location":"the free port of Solhaven"}
]"#;

/// A walk that sets out outside the Hinterwilds and leaves them the long way
/// leaves by the workroom: the fragments are counted wherever it starts,
/// and `order 3` is ordered in the workroom.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn the_hinterwilds_are_left_by_fragments_from_outside_them_too() {
    let (walk, transcript, session) = set_out_on(
        map_of(THROUGH_THE_HINTERWILDS).unwrap(),
        50,
        with(&["use_gigas_hwtravel"]),
    )
    .await;
    transcript.answer("wealth gigas", &fragments(6));
    transcript.answer("west", &arrival(7_503_202));
    transcript.answer("south", &arrival(7_503_253));
    transcript.answer("order 3", b"<prompt time=\"2\">&gt;</prompt>\n");
    transcript.answer("order confirm", &arrival(4_132_054));
    transcript.answer("east", &arrival(5050));
    let travelled = walk.await.expect("the walk must not panic");
    assert_eq!(travelled.ended, Ended::Arrived);
    assert_eq!(
        transcript.lines(),
        [
            "wealth gigas",
            "west",
            "south",
            "order 3",
            "order confirm",
            "east"
        ]
    );
    session.cancel();
}

/// The Chronomage's way 1 -> 2 is for a walker holding a pass for both towns;
/// everyone else goes round by 3.
const CHRONOMAGE: &str = r#"[
  {"id":1,"uid":[1001],"exits":[
     {"to":2,"kind":"go","cmd":"go portal","cost":{"when":{"flag":"day_pass:imt,wl"},"then":1}},
     {"to":3,"kind":"cardinal","cmd":"east","cost":50}]},
  {"id":3,"uid":[1003],"exits":[{"to":2,"kind":"cardinal","cmd":"north","cost":50}]},
  {"id":2,"uid":[1002]}
]"#;

fn pass_holder() -> TravelNotes {
    let mut notes = with(&["use_day_pass"]);
    notes
        .settings
        .insert("day_pass_sack".into(), "cloak".into());
    notes
}

const IN_THE_CLOAK: &[u8] = b"In the cloak you see a <a exist=\"55\" noun=\"pass\">Chronomage day \
    pass</a>.\n<prompt time=\"2\">&gt;</prompt>\n";

/// Which passes the walker holds is found out before
/// anything is priced, and is what prices the Chronomage's way.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_pass_in_the_sack_is_read_before_the_plan_and_prices_it() {
    let (walk, transcript, session) =
        set_out_on(map_of(CHRONOMAGE).unwrap(), 2, pass_holder()).await;
    transcript.answer("look in my cloak", IN_THE_CLOAK);
    transcript.answer(
        "look #55",
        b"Bold calligraphy states simply, \"This <a exist=\"55\" noun=\"pass\">pass</a> entitles \
          the original purchaser to one (1) day of unlimited travel between the towns of \
          Wehnimer's Landing and Icemule Trace, commencing at the time of purchase.\"\n\
          [Your pass will expire on Mon Sep 21 14:03:22 ET 2026.]\n\
          <prompt time=\"3\">&gt;</prompt>\n",
    );
    transcript.answer("go portal", &arrival(1002));
    let travelled = walk.await.expect("the walk must not panic");
    assert_eq!(travelled.ended, Ended::Arrived);
    assert_eq!(
        transcript.lines(),
        ["look in my cloak", "look #55", "go portal"]
    );
    session.cancel();
}

/// A pass stamped EXPIRED prices nothing: the long way is walked.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn an_expired_pass_prices_nothing() {
    let (walk, transcript, session) =
        set_out_on(map_of(CHRONOMAGE).unwrap(), 2, pass_holder()).await;
    transcript.answer("look in my cloak", IN_THE_CLOAK);
    transcript.answer(
        "look #55",
        b"Bold red block letters spelling out \"EXPIRED\" appear to have been stamped across \
          the face and reverse of the <a exist=\"55\" noun=\"pass\">pass</a>.\n\
          <prompt time=\"3\">&gt;</prompt>\n",
    );
    transcript.answer("east", &arrival(1003));
    transcript.answer("north", &arrival(1002));
    let travelled = walk.await.expect("the walk must not panic");
    assert_eq!(travelled.ended, Ended::Arrived);
    assert_eq!(
        transcript.lines(),
        ["look in my cloak", "look #55", "east", "north"]
    );
    session.cancel();
}

/// A switch is read one way wherever it is read: on for `true`, `yes` or
/// `on` in any case, off for anything else and when it is not set.
#[test]
fn a_switch_is_on_by_any_of_its_words_and_off_otherwise() {
    use hydra_travel::settings::{GET_SILVERS, on};
    let set =
        |value: &str| std::collections::HashMap::from([(GET_SILVERS.to_owned(), value.to_owned())]);
    for word in ["true", "yes", "on", "Yes", " TRUE "] {
        assert!(on(&set(word), GET_SILVERS), "{word:?} is on");
    }
    for word in ["false", "no", "off", "", "wl,imt"] {
        assert!(!on(&set(word), GET_SILVERS), "{word:?} is off");
    }
    assert!(!on(&std::collections::HashMap::new(), GET_SILVERS));
}
