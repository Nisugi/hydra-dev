//! What a walk asks before it sets out, through the real driver and a
//! stand-in game: the silver a route charges fetched from the bank, or not;
//! the urchins' status asked once; a day pass read out of its sack and the
//! route it opens taken.

use std::collections::BTreeMap;
use std::time::Duration;

use cena_map::{Map, Room, RoomId};
use hydra_net::{AnsweringSource, TranscriptHandle};
use hydra_session::Session;
use hydra_travel::settings::TravelSettings;
use hydra_travel::walk::drive::{Ended, Setting, Walked, walk};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

const PROMPT: &[u8] = b"<prompt time=\"1\">&gt;</prompt>\n";

/// ```text
///   2 (bank) --west-- 1 --north, 50 silver-- 3
/// ```
const FERRY: &str = r#"[
  {"id":1,"uid":[1001],"tags":["silver-cost:3:50"],"exits":[
     {"to":3,"kind":"cardinal","cmd":"north","cost":1},
     {"to":2,"kind":"cardinal","cmd":"east","cost":1}]},
  {"id":2,"uid":[1002],"tags":["bank"],"exits":[{"to":1,"kind":"cardinal","cmd":"west","cost":1}]},
  {"id":3,"uid":[1003]}
]"#;

/// 1 -> 3 by a Chronomage passage open to a walker with a Landing-Icemule
/// pass; the long way by 2 for anyone.
const CHRONOMAGE: &str = r#"[
  {"id":1,"uid":[1001],"exits":[
     {"to":3,"kind":"go","cmd":"go portal","cost":{"when":{"flag":"day_pass:imt,wl"},"then":1}},
     {"to":2,"kind":"cardinal","cmd":"east","cost":50}]},
  {"id":2,"uid":[1002],"exits":[{"to":3,"kind":"cardinal","cmd":"north","cost":50}]},
  {"id":3,"uid":[1003]}
]"#;

fn map_of(rooms: &str) -> Option<Map> {
    Map::from_rooms(serde_json::from_str::<Vec<Room>>(rooms).ok()?).ok()
}

fn arrival(uid: u32) -> Vec<u8> {
    format!("<nav rm='{uid}'/>\n<prompt time=\"2\">&gt;</prompt>\n").into_bytes()
}

fn said(text: &str) -> Vec<u8> {
    format!("{text}\n<prompt time=\"2\">&gt;</prompt>\n").into_bytes()
}

/// The settings with these switches on. A name that is not a switch is
/// left off, and the test that asked for it fails on what it then sends.
fn switched_on(names: &[&str]) -> TravelSettings {
    let mut settings = TravelSettings::default();
    for name in names {
        let _ = settings.set(name, Some("on"));
    }
    settings
}

/// A character in room 1, its session running; the walk to room 3 set out.
async fn set_out(map: Map, settings: TravelSettings) -> (JoinHandle<Walked>, TranscriptHandle) {
    set_out_remembering(map, settings, BTreeMap::new()).await
}

/// [`set_out`], the walker remembering `memories`.
async fn set_out_remembering(
    map: Map,
    settings: TravelSettings,
    memories: BTreeMap<String, String>,
) -> (JoinHandle<Walked>, TranscriptHandle) {
    let (source, game) = AnsweringSource::logged_in(PROMPT);
    game.say(&arrival(1001));
    let session = Session::new(source);
    let handle = session.handle();
    tokio::spawn(session.run());
    tokio::time::sleep(Duration::from_millis(50)).await;
    let walking = tokio::spawn(async move {
        let setting = Setting {
            settings,
            memories,
            ..Setting::default()
        };
        let stop = CancellationToken::new();
        walk(
            &handle,
            &map,
            RoomId(3),
            setting,
            &stop,
            |_| {},
            |_: &BTreeMap<_, _>| {},
        )
        .await
    });
    (walking, game)
}

/// Short of the fare, and allowed the bank: to the bank, the difference
/// withdrawn, looked at again, and then the ferry.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn the_fare_is_fetched_from_the_bank_first() {
    let (walking, game) = set_out(map_of(FERRY).unwrap(), switched_on(&["get_silvers"])).await;
    game.answer("wealth quiet", &said("You have 10 silver with you."));
    game.answer("east", &arrival(1002));
    game.answer("wealth quiet", &said("You have 10 silver with you."));
    game.answer("withdraw 40 silvers", PROMPT);
    game.answer("wealth quiet", &said("You have 50 silver with you."));
    game.answer("west", &arrival(1001));
    game.answer("north", &arrival(1003));
    let walked = walking.await.unwrap();
    assert_eq!(walked.ended, Ended::Arrived);
    assert_eq!(
        game.lines(),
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
}

/// Short, and not allowed the bank: said, and gone anyway.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn short_and_not_fetching_goes_anyway() {
    let (walking, game) = set_out(map_of(FERRY).unwrap(), TravelSettings::default()).await;
    game.answer("wealth quiet", &said("You have 10 silver with you."));
    game.answer("north", &arrival(1003));
    let walked = walking.await.unwrap();
    assert_eq!(walked.ended, Ended::Arrived);
    assert_eq!(game.lines(), ["wealth quiet", "north"]);
}

/// Enough already: nothing fetched.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn enough_silver_fetches_nothing() {
    let (walking, game) = set_out(map_of(FERRY).unwrap(), switched_on(&["get_silvers"])).await;
    game.answer("wealth quiet", &said("You have 500 silver with you."));
    game.answer("north", &arrival(1003));
    let walked = walking.await.unwrap();
    assert_eq!(walked.ended, Ended::Arrived);
    assert_eq!(game.lines(), ["wealth quiet", "north"]);
}

/// Too poor to reach any bank: the walk halts, for the player to settle.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn too_poor_to_reach_a_bank_halts() {
    const NO_BANK: &str = r#"[
      {"id":1,"uid":[1001],"tags":["silver-cost:3:50"],"exits":[
         {"to":3,"kind":"cardinal","cmd":"north","cost":1}]},
      {"id":3,"uid":[1003]}
    ]"#;
    let (walking, game) = set_out(map_of(NO_BANK).unwrap(), switched_on(&["get_silvers"])).await;
    game.answer("wealth quiet", &said("You have 10 silver with you."));
    let walked = walking.await.unwrap();
    assert!(
        matches!(walked.ended, Ended::Halted(_)),
        "{:?}",
        walked.ended
    );
    assert_eq!(game.lines(), ["wealth quiet"]);
}

/// The urchins in use and their status not known: asked, once, first.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn the_urchins_status_is_asked_when_not_known() {
    let (walking, game) = set_out(map_of(CHRONOMAGE).unwrap(), switched_on(&["use_urchins"])).await;
    game.answer(
        "urchin status",
        &said("You currently have no access to the urchin guides."),
    );
    game.answer("east", &arrival(1002));
    game.answer("north", &arrival(1003));
    let walked = walking.await.unwrap();
    assert_eq!(walked.ended, Ended::Arrived);
    assert_eq!(game.lines(), ["urchin status", "east", "north"]);
}

/// A pass in the sack that still serves opens the passage it is for. (A
/// pass that does not say when it ends is not taken as serving.)
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_day_pass_in_the_sack_opens_its_way() {
    let mut settings = switched_on(&["use_day_pass"]);
    settings.set("day_pass_sack", Some("cloak")).unwrap();
    let (walking, game) = set_out(map_of(CHRONOMAGE).unwrap(), settings).await;
    game.answer(
        "look in my cloak",
        &said("In the cloak you see <a exist=\"5\" noun=\"pass\">Chronomage day pass</a>."),
    );
    game.answer(
        "look #5",
        &said(
            "Bold calligraphy states simply, \"This pass entitles the original purchaser to one \
             (1) day of unlimited travel between the towns of Wehnimer's Landing and Icemule \
             Trace, commencing at the time of purchase.\"
[Your pass will expire on Mon Sep              21 14:03:22 ET 2026.]",
        ),
    );
    game.answer("go portal", &arrival(1003));
    let walked = walking.await.unwrap();
    assert_eq!(walked.ended, Ended::Arrived);
    assert_eq!(game.lines(), ["look in my cloak", "look #5", "go portal"]);
}

/// A pass remembered and still good opens its way with no look in the sack.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_remembered_day_pass_opens_its_way_with_no_look() {
    let mut settings = switched_on(&["use_day_pass"]);
    settings.set("day_pass_sack", Some("cloak")).unwrap();
    let memories = BTreeMap::from([("day_pass:imt,wl".to_owned(), "5 4000000000".to_owned())]);
    let (walking, game) =
        set_out_remembering(map_of(CHRONOMAGE).unwrap(), settings, memories).await;
    game.answer("go portal", &arrival(1003));
    let walked = walking.await.unwrap();
    assert_eq!(walked.ended, Ended::Arrived);
    assert_eq!(game.lines(), ["go portal"]);
}
