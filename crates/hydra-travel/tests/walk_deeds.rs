//! The deeds a crossing hands the driver, through the real driver and a
//! stand-in game: the hands put away for a climb and taken back, a stop's
//! one take-back, a key taken out and put back, the long way round for a
//! walker with no key, and a memory kept the moment it is written.

use std::collections::BTreeMap;
use std::time::Duration;

use cena_map::{Map, Room, RoomId};
use hydra_net::{AnsweringSource, TranscriptHandle};
use hydra_session::Session;
use hydra_travel::walk::Why;
use hydra_travel::walk::drive::{Ended, Setting, Walked, walk};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

const PROMPT: &[u8] = b"<prompt time=\"1\">&gt;</prompt>\n";

/// ```text
///   1 --north-- 2 --(hands put away) climb rope (hands back)-- 3
/// ```
const ROPE: &str = r#"[
  {"id":1,"uid":[1001],"exits":[{"to":2,"kind":"cardinal","cmd":"north","cost":1}]},
  {"id":2,"uid":[1002],"exits":[{"to":3,"kind":"scripted","cost":1,
     "steps":[{"empty_hands":null},{"move":"climb rope"},{"fill_hands":null}]}]},
  {"id":3,"uid":[1003]}
]"#;

/// A gate opened by a heavy key: 1 -> 3 by the spiked gate; and the long
/// way by 2.
const GATE: &str = r#"[
  {"id":1,"uid":[1001],"exits":[
     {"to":3,"kind":"scripted","cost":1,"steps":[{"take_out":"heavy key"},
        {"put":"unlock spiked gate with my heavy key"},{"put_back":null},
        {"move":"go spiked gate"}]},
     {"to":2,"kind":"cardinal","cmd":"east","cost":50}]},
  {"id":2,"uid":[1002],"exits":[{"to":3,"kind":"cardinal","cmd":"north","cost":50}]},
  {"id":3,"uid":[1003]}
]"#;

/// 1 -> 3 through a portal that remembers where it was entered from.
const PORTAL: &str = r#"[
  {"id":1,"uid":[1001],"exits":[{"to":3,"kind":"scripted","cost":1,
     "steps":[{"remember":["duskruin_origin","1"]},{"move":"go portal"}]}]},
  {"id":3,"uid":[1003]}
]"#;

fn arrival(uid: u32) -> Vec<u8> {
    format!("<nav rm='{uid}'/>\n<prompt time=\"2\">&gt;</prompt>\n").into_bytes()
}

const SWORD_GONE: &[u8] = b"<right>Empty</right>\n<prompt time=\"2\">&gt;</prompt>\n";
const SWORD_BACK: &[u8] =
    b"<right exist=\"11\" noun=\"sword\">broadsword</right>\n<prompt time=\"3\">&gt;</prompt>\n";

type Walking = JoinHandle<(Walked, Vec<BTreeMap<String, String>>)>;

/// A character in room 1 with a broadsword in the right hand, its session
/// running; the walk to room 3 set out over `map`, with every set of
/// memories it wrote.
/// `rooms` as a map; `None` is a broken fixture, which a test unwraps.
fn map_of(rooms: &str) -> Option<Map> {
    Map::from_rooms(serde_json::from_str::<Vec<Room>>(rooms).ok()?).ok()
}

async fn set_out(stop: &CancellationToken, map: Map) -> (Walking, TranscriptHandle) {
    set_out_with(stop, map, 3).await
}

/// [`set_out`], walking to `goal`.
async fn set_out_with(
    stop: &CancellationToken,
    map: Map,
    goal: u32,
) -> (Walking, TranscriptHandle) {
    let (source, game) = AnsweringSource::logged_in(PROMPT);
    game.say(b"<right exist=\"11\" noun=\"sword\">broadsword</right>\n<left>Empty</left>\n");
    game.say(&arrival(1001));
    let session = Session::new(source);
    let handle = session.handle();
    tokio::spawn(session.run());
    tokio::time::sleep(Duration::from_millis(50)).await;
    let stop = stop.clone();
    let walking = tokio::spawn(async move {
        let mut wrote = Vec::new();
        let walked = walk(
            &handle,
            &map,
            RoomId(goal),
            Setting::default(),
            &stop,
            |_| {},
            |memories| wrote.push(memories.clone()),
        )
        .await;
        (walked, wrote)
    });
    (walking, game)
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn the_hands_are_put_away_for_the_climb_and_taken_back_at_the_top() {
    let stop = CancellationToken::new();
    let (walking, game) = set_out(&stop, map_of(ROPE).unwrap()).await;
    game.answer("north", &arrival(1002));
    game.answer("store right", SWORD_GONE);
    game.answer("climb rope", &arrival(1003));
    game.answer("get #11", SWORD_BACK);
    let (walked, _) = walking.await.unwrap();
    assert_eq!(walked.ended, Ended::Arrived);
    assert_eq!(
        game.lines(),
        ["north", "store right", "climb rope", "get #11"]
    );
    assert!(walked.still_stored.is_empty(), "{:?}", walked.still_stored);
}

/// Stopped on the rope: the sword is asked back, once, and nothing else is
/// sent; it was not seen back, so it is still named.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_stop_asks_back_what_is_put_away_once_and_stops() {
    let stop = CancellationToken::new();
    let (walking, game) = set_out(&stop, map_of(ROPE).unwrap()).await;
    game.answer("north", &arrival(1002));
    game.answer("store right", SWORD_GONE);
    for _ in 0..100 {
        if game.lines().iter().any(|line| line == "climb rope") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    game.hold_replies();
    stop.cancel();
    let (walked, _) = walking.await.unwrap();
    assert_eq!(walked.ended, Ended::Stopped);
    assert_eq!(
        game.lines(),
        ["north", "store right", "climb rope", "get #11"]
    );
    let names: Vec<&str> = walked
        .still_stored
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(names, ["broadsword"]);
}

/// The key is taken out, the gate unlocked, the key put back where the game
/// said it came from -- by its ids -- and then the gate gone through.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_key_goes_back_where_the_game_said_it_came_from() {
    let stop = CancellationToken::new();
    let (walking, game) = set_out(&stop, map_of(GATE).unwrap()).await;
    game.answer(
        "get my heavy key",
        b"You remove <a exist=\"77\" noun=\"key\">a heavy iron key</a> from in <a exist=\"88\" noun=\"cloak\">your cloak</a>.\n<prompt time=\"2\">&gt;</prompt>\n",
    );
    game.answer("unlock spiked gate with my heavy key", PROMPT);
    game.answer(
        "put #77 in #88",
        b"You put <a exist=\"77\" noun=\"key\">a heavy iron key</a> in <a exist=\"88\" noun=\"cloak\">your cloak</a>.
<prompt time=\"3\">&gt;</prompt>
",
    );
    game.answer("go spiked gate", &arrival(1003));
    let (walked, _) = walking.await.unwrap();
    assert_eq!(walked.ended, Ended::Arrived);
    assert_eq!(
        game.lines(),
        [
            "get my heavy key",
            "unlock spiked gate with my heavy key",
            "put #77 in #88",
            "go spiked gate"
        ]
    );
    assert!(walked.still_out.is_empty());
}

/// A key the game would not take back -- its cloak shut -- is still out
/// when the walk ends, and the player is told.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_key_the_game_would_not_take_back_is_still_out() {
    let stop = CancellationToken::new();
    let (walking, game) = set_out(&stop, map_of(GATE).unwrap()).await;
    game.answer(
        "get my heavy key",
        b"You remove <a exist=\"77\" noun=\"key\">a heavy iron key</a> from in <a exist=\"88\" noun=\"cloak\">your cloak</a>.
<prompt time=\"2\">&gt;</prompt>
",
    );
    game.answer("unlock spiked gate with my heavy key", PROMPT);
    game.answer(
        "put #77 in #88",
        b"Your cloak is closed.
<prompt time=\"3\">&gt;</prompt>
",
    );
    game.answer("go spiked gate", &arrival(1003));
    let (walked, _) = walking.await.unwrap();
    assert_eq!(walked.ended, Ended::Arrived);
    let out: Vec<&str> = walked
        .still_out
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(out, ["heavy key"]);
}

/// Two gates, a key for each.
const TWO_GATES: &str = r#"[
  {"id":1,"uid":[1001],"exits":[
     {"to":3,"kind":"scripted","cost":1,"steps":[{"take_out":"heavy key"},
        {"put":"unlock spiked gate with my heavy key"},{"put_back":null},
        {"move":"go spiked gate"}]}]},
  {"id":3,"uid":[1003],"exits":[
     {"to":4,"kind":"scripted","cost":1,"steps":[{"take_out":"brass key"},
        {"put":"unlock iron door with my brass key"},{"put_back":null},
        {"move":"go iron door"}]}]},
  {"id":4,"uid":[1004]}
]"#;

/// A key the game would not take back is still owed after another is
/// taken out and put back on the same walk: the second does not hide it.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_key_still_out_is_not_forgotten_for_a_later_one() {
    let stop = CancellationToken::new();
    let (walking, game) = set_out_with(&stop, map_of(TWO_GATES).unwrap(), 4).await;
    game.answer(
        "get my heavy key",
        b"You remove <a exist=\"77\" noun=\"key\">a heavy iron key</a> from in <a exist=\"88\" noun=\"cloak\">your cloak</a>.\n<prompt time=\"2\">&gt;</prompt>\n",
    );
    game.answer("unlock spiked gate with my heavy key", PROMPT);
    game.answer(
        "put #77 in #88",
        b"Your cloak is closed.\n<prompt time=\"3\">&gt;</prompt>\n",
    );
    game.answer("go spiked gate", &arrival(1003));
    game.answer(
        "get my brass key",
        b"You remove <a exist=\"66\" noun=\"key\">a brass key</a> from in <a exist=\"89\" noun=\"pouch\">your pouch</a>.\n<prompt time=\"4\">&gt;</prompt>\n",
    );
    game.answer("unlock iron door with my brass key", PROMPT);
    game.answer(
        "put #66 in #89",
        b"You put <a exist=\"66\" noun=\"key\">a brass key</a> in <a exist=\"89\" noun=\"pouch\">your pouch</a>.\n<prompt time=\"5\">&gt;</prompt>\n",
    );
    game.answer("go iron door", &arrival(1004));
    let (walked, _) = walking.await.unwrap();
    assert_eq!(walked.ended, Ended::Arrived);
    let out: Vec<&str> = walked
        .still_out
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(out, ["heavy key"]);
}

/// No key: nothing is unlocked, and the walk goes the long way.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn with_no_key_nothing_is_unlocked_and_it_goes_round() {
    let stop = CancellationToken::new();
    let (walking, game) = set_out(&stop, map_of(GATE).unwrap()).await;
    game.answer(
        "get my heavy key",
        b"Get what?\n<prompt time=\"2\">&gt;</prompt>\n",
    );
    game.answer("east", &arrival(1002));
    game.answer("north", &arrival(1003));
    let (walked, _) = walking.await.unwrap();
    assert_eq!(walked.ended, Ended::Arrived);
    assert_eq!(game.lines(), ["get my heavy key", "east", "north"]);
}

/// A memory is handed out to be kept the moment the crossing writes it,
/// not at the end of the walk.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_memory_is_kept_when_it_is_written() {
    let stop = CancellationToken::new();
    let (walking, game) = set_out(&stop, map_of(PORTAL).unwrap()).await;
    game.answer("go portal", &arrival(1003));
    let (walked, wrote) = walking.await.unwrap();
    assert_eq!(walked.ended, Ended::Arrived);
    let kept = BTreeMap::from([("duskruin_origin".to_owned(), "1".to_owned())]);
    assert_eq!(wrote, [kept]);
}

/// A crossing the walker cannot make from here -- the map's only way is
/// one Hydra does not walk -- is no route, said at once.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn no_way_hydra_walks_is_no_route() {
    const MAZE: &str = r#"[
      {"id":1,"uid":[1001],"exits":[{"to":3,"kind":"scripted","cost":1,
         "routine":{"name":"minotaur_maze","rooms":[1,3]}}]},
      {"id":3,"uid":[1003]}
    ]"#;
    let stop = CancellationToken::new();
    let (walking, game) = set_out(&stop, map_of(MAZE).unwrap()).await;
    let (walked, _) = walking.await.unwrap();
    assert_eq!(walked.ended, Ended::Failed(Why::NoRoute));
    assert!(game.lines().is_empty());
}

/// The Glo'antern mist trail, as the map has it: climb the boulder, look
/// for the trail, come down, and go the way the game said.
const TRAIL: &str = r#"[
  {"id":1,"uid":[1001],"exits":[{"to":3,"kind":"scripted","cost":3,
     "steps":[{"move":"climb boulder"},{"ask":["look trail","the trail heads off to the "]},
              {"move":"down"},{"move":"{told}"}]}]},
  {"id":2,"uid":[1002],"exits":[{"to":1,"kind":"vertical","cmd":"down","cost":0.2}]},
  {"id":3,"uid":[1003]}
]"#;

/// A climb's prompt that comes after `look trail` is sent is not taken for
/// its answer, or `down` would go out before the game said which way the
/// trail runs. Nothing more is sent until a command's own prompt.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_late_prompt_is_not_taken_for_the_next_commands_answer() {
    let stop = CancellationToken::new();
    let (walking, game) = set_out(&stop, map_of(TRAIL).unwrap()).await;
    // The room comes at once; the climb's prompt a moment later.
    game.answer("climb boulder", b"<nav rm='1002'/>\n");
    game.answer(
        "look trail",
        b"You peer into the mist and see that the trail heads off to the northeast.\n<prompt time=\"3\">&gt;</prompt>\n",
    );
    game.answer("down", &arrival(1001));
    game.answer("northeast", &arrival(1003));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        game.lines(),
        ["climb boulder"],
        "nothing before the climb's prompt"
    );
    game.say(PROMPT);
    let (walked, _) = walking.await.unwrap();
    assert_eq!(walked.ended, Ended::Arrived);
    assert_eq!(
        game.lines(),
        ["climb boulder", "look trail", "down", "northeast"]
    );
}

/// The rope ladder: `climb down` sent into the climb's ten seconds of
/// roundtime is only told to wait. Nothing is sent until the roundtime is
/// over.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn nothing_is_sent_into_roundtime() {
    const LADDER: &str = r#"[
      {"id":1,"uid":[1001],"exits":[{"to":2,"kind":"scripted","cost":30,
         "steps":[{"move":"climb ladder"}]}]},
      {"id":2,"uid":[1002],"exits":[{"to":3,"kind":"scripted","cost":15,
         "steps":[{"move":"climb down"}]}]},
      {"id":3,"uid":[1003]}
    ]"#;
    let stop = CancellationToken::new();
    let (walking, game) = set_out(&stop, map_of(LADDER).unwrap()).await;
    game.answer(
        "climb ladder",
        b"<nav rm='1002'/>\n<roundTime value='12'/>\n<prompt time=\"2\">&gt;</prompt>\n",
    );
    game.answer("climb down", &arrival(1003));
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(game.lines(), ["climb ladder"], "nothing in roundtime");
    // The game's clock passes the roundtime.
    game.say(b"<prompt time=\"13\">&gt;</prompt>\n");
    let (walked, _) = walking.await.unwrap();
    assert_eq!(walked.ended, Ended::Arrived);
    assert_eq!(game.lines(), ["climb ladder", "climb down"]);
}

/// An errand that put the hands away, then walking to the bank over a
/// ledge that empties and fills the hands: the ledge's refill takes back
/// only what the ledge put away, not what the errand did.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn an_inner_walk_does_not_take_back_what_the_errand_put_away() {
    const ERRAND: &str = r#"[
      {"id":1,"uid":[1001],"exits":[
         {"to":2,"kind":"scripted","cost":1,
          "routine":{"name":"errand","errand":"giant_to_rivers_rest"}},
         {"to":4,"kind":"scripted","cost":1,
          "steps":[{"empty_hands":null},{"move":"climb ledge"},{"fill_hands":null}]}]},
      {"id":4,"uid":[1004],"tags":["bank"],"exits":[
         {"to":1,"kind":"cardinal","cmd":"west","cost":1}]},
      {"id":2,"uid":[1002]}
    ]"#;
    let (source, game) = AnsweringSource::logged_in(PROMPT);
    game.say(b"<right exist=\"11\" noun=\"sword\">broadsword</right>\n<left>Empty</left>\n");
    game.say(&arrival(1001));
    game.answer("store right", SWORD_GONE);
    game.answer(
        "inventory containers",
        b"You are wearing nothing to keep things in.\n<prompt time=\"2\">&gt;</prompt>\n",
    );
    game.answer("climb ledge", &arrival(1004));
    let session = Session::new(source);
    let handle = session.handle();
    tokio::spawn(session.run());
    tokio::time::sleep(Duration::from_millis(50)).await;
    let mut settings = BTreeMap::new();
    settings.insert("get_silvers".to_owned(), "true".to_owned());
    let setting = Setting {
        settings: hydra_travel::settings::TravelSettings(settings),
        ..Setting::default()
    };
    let stop = CancellationToken::new();
    let map = map_of(ERRAND).unwrap();
    let walked = walk(&handle, &map, RoomId(2), setting, &stop, |_| {}, |_| {}).await;
    let lines = game.lines();
    let climbed = lines.iter().position(|line| line == "climb ledge").unwrap();
    let withdrew = lines
        .iter()
        .position(|line| line.starts_with("withdraw"))
        .unwrap();
    assert!(
        !lines[climbed..withdrew]
            .iter()
            .any(|line| line == "get #11"),
        "the errand's sword taken back mid-errand: {lines:?}"
    );
    // The errand gave up at the bank; the sword is asked back as it ends.
    assert!(
        matches!(walked.ended, Ended::Halted(_)),
        "{:?}",
        walked.ended
    );
    assert_eq!(lines.last().map(String::as_str), Some("get #11"));
}

/// Death heard in the middle of a crossing -- here in the answer to putting
/// the hands away -- stops the walk at once, whatever it was doing.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn death_mid_crossing_stops_at_once() {
    let stop = CancellationToken::new();
    let (walking, game) = set_out(&stop, map_of(ROPE).unwrap()).await;
    game.answer("north", &arrival(1002));
    game.answer(
        "store right",
        b"<right>Empty</right>\n<indicator id='IconDEAD' visible='y'/>\n<prompt time=\"2\">&gt;</prompt>\n",
    );
    let (walked, _) = walking.await.unwrap();
    assert!(
        matches!(&walked.ended, Ended::Halted(why) if why.contains("dead")),
        "{:?}",
        walked.ended
    );
    assert_eq!(game.lines(), ["north", "store right"]);
}
