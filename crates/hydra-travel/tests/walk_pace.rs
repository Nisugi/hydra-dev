//! Batched travel (`walk/pace.rs`): plain moves sent ahead of the walker,
//! 1 + the typeahead at a time, the typeahead learned from the game's
//! refusal.

use cena_map::{Map, Room, RoomId, Walker};
use hydra_travel::walk::{GAP_MS, Now, SETTLE_MS, Said, Trip};

/// ```text
///   1 -e- 2 -e- 3 -e- 4 -n- 5 -n- 6 -n- 7 -go door- 8
/// ```
/// `go door` is a plain move too; 7 -> 8 by a scripted crossing, which
/// is not batched, so the trips here go to 7.
const ROOMS: &str = r#"[
  {"id":1,"exits":[{"to":2,"kind":"cardinal","cmd":"east","cost":1}]},
  {"id":2,"exits":[{"to":3,"kind":"cardinal","cmd":"east","cost":1}]},
  {"id":3,"exits":[{"to":4,"kind":"cardinal","cmd":"east","cost":1}]},
  {"id":4,"exits":[{"to":5,"kind":"cardinal","cmd":"north","cost":1}]},
  {"id":5,"exits":[{"to":6,"kind":"cardinal","cmd":"north","cost":1}]},
  {"id":6,"exits":[{"to":7,"kind":"go","cmd":"go door","cost":1}]},
  {"id":7,"exits":[{"to":8,"kind":"scripted","steps":[{"put":"push button"},{"move":"go gate"}],"cost":1}]},
  {"id":8}
]"#;

fn map() -> Option<Map> {
    let rooms: Vec<Room> = serde_json::from_str(ROOMS).ok()?;
    Map::from_rooms(rooms).ok()
}

fn standing(typeahead: Option<&str>) -> Walker {
    let mut walker = Walker {
        posture: Some("standing".to_owned()),
        ..Walker::default()
    };
    if let Some(typeahead) = typeahead {
        walker
            .settings
            .insert("typeahead".to_owned(), typeahead.to_owned());
    }
    walker
}

fn at(room: u32, ms: u64) -> Now {
    Now {
        here: Some(RoomId(room)),
        ms,
    }
}

fn all(lines: &[&str]) -> Said {
    Said::SendAll(
        lines.iter().map(|line| (*line).to_owned()).collect(),
        GAP_MS,
    )
}

/// The first move goes alone; then three at a time on the default
/// typeahead of 2, topped up as they land, to the goal.
#[test]
fn plain_moves_go_ahead_three_at_a_time_after_the_first() {
    let map = map().unwrap();
    let walker = standing(None);
    let mut trip = Trip::to(RoomId(7));
    assert_eq!(
        trip.tick(&map, &walker, at(1, 0)),
        Said::Send("east".into())
    );
    assert_eq!(
        trip.tick(&map, &walker, at(2, 100)),
        all(&["east", "east", "north"])
    );
    // One landed: one more goes, to keep three unanswered.
    assert_eq!(trip.tick(&map, &walker, at(3, 250)), all(&["north"]));
    // Two more landed: the plain way runs out at 7, so `go door` and no more.
    assert_eq!(trip.tick(&map, &walker, at(5, 400)), all(&["go door"]));
    assert_eq!(trip.tick(&map, &walker, at(6, 550)), Said::Hold);
    assert_eq!(trip.tick(&map, &walker, at(7, 700)), Said::Arrived);
}

/// *Sorry, you may only type ahead 1 command.*: the walker is let settle,
/// the trip plans again from where it is, the batch is two, and the
/// typeahead is handed out to keep.
#[test]
fn a_typeahead_refusal_sets_the_typeahead_and_plans_again() {
    let map = map().unwrap();
    let walker = standing(None);
    let mut trip = Trip::to(RoomId(7));
    let _ = trip.tick(&map, &walker, at(1, 0));
    let _ = trip.tick(&map, &walker, at(2, 100));
    trip.heard("Sorry, you may only type ahead 1 command.");
    assert_eq!(trip.tick(&map, &walker, at(3, 200)), Said::Hold);
    assert_eq!(trip.typeahead_learned(), Some(1));
    // Still moving: the settling starts again.
    assert_eq!(trip.tick(&map, &walker, at(4, 900)), Said::Hold);
    assert_eq!(
        trip.tick(&map, &walker, at(4, 900 + SETTLE_MS)),
        all(&["north", "north"]),
        "from where it stopped, two at a time"
    );
}

/// A room off the way stops the batch; the trip plans again from it once
/// the walker is still.
#[test]
fn a_room_off_the_way_stops_sending_and_plans_again() {
    let map = map().unwrap();
    let walker = standing(None);
    let mut trip = Trip::to(RoomId(7));
    let _ = trip.tick(&map, &walker, at(1, 0));
    let _ = trip.tick(&map, &walker, at(2, 100));
    // Back in 1, which the batch sent from 2 never leads to.
    assert_eq!(trip.tick(&map, &walker, at(1, 200)), Said::Hold);
    assert_eq!(
        trip.tick(&map, &walker, at(1, 200 + SETTLE_MS)),
        all(&["east", "east", "east"])
    );
}

/// The walker's `typeahead` setting is the batch's size; `0`, and a
/// `delay` setting, send one move at a time.
#[test]
fn the_walkers_typeahead_sets_the_size_and_zero_or_a_delay_turns_it_off() {
    let map = map().unwrap();
    let one = standing(Some("1"));
    let mut trip = Trip::to(RoomId(7));
    let _ = trip.tick(&map, &one, at(1, 0));
    assert_eq!(trip.tick(&map, &one, at(2, 100)), all(&["east", "east"]));

    let none = standing(Some("0"));
    let mut trip = Trip::to(RoomId(7));
    let _ = trip.tick(&map, &none, at(1, 0));
    assert_eq!(
        trip.tick(&map, &none, at(2, 100)),
        Said::Send("east".into())
    );

    let mut delayed = standing(None);
    delayed.settings.insert("delay".into(), "1".into());
    let mut trip = Trip::to(RoomId(7));
    let _ = trip.tick(&map, &delayed, at(1, 0));
    assert_eq!(
        trip.tick(&map, &delayed, at(2, 100)),
        Said::Send("east".into())
    );
}

/// A move the game refuses inside a batch -- a closed door, no way there --
/// is met again on its own, where its remedies can be tried, not sent ahead
/// in the next batch. Once it is past, batching goes on.
#[test]
fn a_move_refused_in_a_batch_goes_alone_next_time() {
    let map = map().unwrap();
    let walker = standing(None);
    let mut trip = Trip::to(RoomId(7));
    let _ = trip.tick(&map, &walker, at(1, 0));
    let _ = trip.tick(&map, &walker, at(2, 100));
    // The first east of the batch lands; the second is refused.
    trip.arrived();
    trip.heard("You can't go there.");
    assert_eq!(trip.tick(&map, &walker, at(3, 200)), Said::Hold);
    assert_eq!(
        trip.tick(&map, &walker, at(3, 200 + SETTLE_MS)),
        Said::Send("east".into()),
        "the refused move, alone"
    );
    assert_eq!(
        trip.tick(&map, &walker, at(4, 400 + SETTLE_MS)),
        all(&["north", "north", "go door"]),
        "past it, batched again"
    );
}

/// The refused move goes alone wherever the walker settles: carried into a
/// side room by the moves after it, and walked back, the walker meets the
/// refused move again on its own.
#[test]
fn the_refused_move_goes_alone_even_after_a_detour() {
    const SIDE: &str = r#"[
      {"id":1,"exits":[{"to":2,"kind":"cardinal","cmd":"east","cost":1}]},
      {"id":2,"exits":[{"to":3,"kind":"cardinal","cmd":"east","cost":1}]},
      {"id":3,"exits":[{"to":4,"kind":"cardinal","cmd":"east","cost":1},
                       {"to":9,"kind":"cardinal","cmd":"south","cost":1}]},
      {"id":9,"exits":[{"to":3,"kind":"cardinal","cmd":"north","cost":1}]},
      {"id":4,"exits":[{"to":5,"kind":"cardinal","cmd":"north","cost":1}]},
      {"id":5,"exits":[{"to":6,"kind":"cardinal","cmd":"north","cost":1}]},
      {"id":6}
    ]"#;
    let map = Map::from_rooms(serde_json::from_str::<Vec<Room>>(SIDE).unwrap()).unwrap();
    let walker = standing(None);
    let mut trip = Trip::to(RoomId(6));
    let _ = trip.tick(&map, &walker, at(1, 0));
    let _ = trip.tick(&map, &walker, at(2, 100));
    // At 3 the east is refused, and the walker is found in 9 once still.
    trip.arrived();
    trip.heard("You can't go there.");
    assert_eq!(trip.tick(&map, &walker, at(3, 200)), Said::Hold);
    assert_eq!(trip.tick(&map, &walker, at(9, 300)), Said::Hold);
    assert_eq!(
        trip.tick(&map, &walker, at(9, 300 + SETTLE_MS)),
        Said::Send("north".into())
    );
    assert_eq!(
        trip.tick(&map, &walker, at(3, 400 + SETTLE_MS)),
        Said::Send("east".into()),
        "the refused move, alone"
    );
}

/// The detour map: east is refused at 3, and the walker is carried to 9.
const SIDE: &str = r#"[
  {"id":1,"exits":[{"to":2,"kind":"cardinal","cmd":"east","cost":1}]},
  {"id":2,"exits":[{"to":3,"kind":"cardinal","cmd":"east","cost":1}]},
  {"id":3,"exits":[{"to":4,"kind":"cardinal","cmd":"east","cost":1},
                   {"to":9,"kind":"cardinal","cmd":"south","cost":1}]},
  {"id":9,"exits":[{"to":3,"kind":"cardinal","cmd":"north","cost":1}]},
  {"id":4,"exits":[{"to":5,"kind":"cardinal","cmd":"north","cost":1}]},
  {"id":5,"exits":[{"to":6,"kind":"cardinal","cmd":"north","cost":1}]},
  {"id":6}
]"#;

/// On a fast link the moves after a refused one have landed before the
/// trip looks: it never sees the room the refusal came from. The refused
/// move is known by the arrivals before it, and goes alone all the same.
#[test]
fn a_refusal_on_a_fast_link_is_known_by_the_arrivals_before_it() {
    let map = Map::from_rooms(serde_json::from_str::<Vec<Room>>(SIDE).unwrap()).unwrap();
    let walker = standing(None);
    let mut trip = Trip::to(RoomId(6));
    let _ = trip.tick(&map, &walker, at(1, 0));
    let _ = trip.tick(&map, &walker, at(2, 100));
    // Landed in 3; east refused there; then carried on to 9, all before
    // the trip's next look.
    trip.arrived();
    trip.heard("You can't go there.");
    trip.arrived();
    assert_eq!(trip.tick(&map, &walker, at(9, 200)), Said::Hold);
    assert_eq!(
        trip.tick(&map, &walker, at(9, 200 + SETTLE_MS)),
        Said::Send("north".into())
    );
    assert_eq!(
        trip.tick(&map, &walker, at(3, 300 + SETTLE_MS)),
        Said::Send("east".into()),
        "the refused move, alone"
    );
}

/// A batch that stalls on a line no rule knows is not sent again whole:
/// the move that never landed goes alone, where its answer is weighed.
#[test]
fn a_stalled_batch_sends_the_move_that_never_landed_alone() {
    let map = map().unwrap();
    let walker = standing(None);
    let mut trip = Trip::to(RoomId(7));
    let _ = trip.tick(&map, &walker, at(1, 0));
    assert_eq!(
        trip.tick(&map, &walker, at(2, 100)),
        all(&["east", "east", "north"])
    );
    trip.arrived();
    trip.heard("A shimmering haze bars your way.");
    // In 3 it stays: 3 -> 4 never lands.
    let stalled = 150 + hydra_travel::walk::STEP_TIMEOUT_MS;
    assert_eq!(trip.tick(&map, &walker, at(3, 150)), all(&["north"]));
    assert_eq!(trip.tick(&map, &walker, at(3, stalled)), Said::Hold);
    assert_eq!(
        trip.tick(&map, &walker, at(3, stalled + SETTLE_MS)),
        Said::Send("east".into()),
        "the move that never landed, alone"
    );
}

/// A batched move refused by a line no rule knows, the move after it
/// carrying the walker to a side room: two batches stopped in a row with
/// the walker back where it was, and the trip goes one move at a time,
/// where each answer is weighed -- not round and round.
#[test]
fn batches_that_get_nowhere_give_way_to_single_moves() {
    let map = Map::from_rooms(serde_json::from_str::<Vec<Room>>(SIDE).unwrap()).unwrap();
    let walker = standing(None);
    let mut trip = Trip::to(RoomId(6));
    let _ = trip.tick(&map, &walker, at(1, 0));
    // From 2: east, east, north. 3 -> 4 refused unknown; the north from 3
    // is the side room's way: carried on to 9.
    assert_eq!(
        trip.tick(&map, &walker, at(2, 100)),
        all(&["east", "east", "north"])
    );
    trip.arrived();
    trip.heard("A shimmering haze bars your way.");
    trip.arrived();
    assert_eq!(trip.tick(&map, &walker, at(9, 200)), Said::Hold);
    // From 9, batched again: north, east, north. The same again.
    let again = trip.tick(&map, &walker, at(9, 200 + SETTLE_MS));
    assert_eq!(again, all(&["north", "east", "north"]));
    trip.arrived();
    trip.heard("A shimmering haze bars your way.");
    trip.arrived();
    // Never seen to leave 9: the batch stalls there.
    let ms = 200 + SETTLE_MS + hydra_travel::walk::STEP_TIMEOUT_MS;
    assert_eq!(trip.tick(&map, &walker, at(9, ms)), Said::Hold);
    // Back where it was twice: one move at a time from here.
    assert_eq!(
        trip.tick(&map, &walker, at(9, ms + SETTLE_MS)),
        Said::Send("north".into())
    );
    assert_eq!(
        trip.tick(&map, &walker, at(3, ms + SETTLE_MS + 100)),
        Said::Send("east".into()),
        "the refused move, alone"
    );
}

/// A batch that stops does not spend the trip's plans: a long walk whose
/// batches are stopped many times, each harmlessly -- roundtime, a room
/// further on each time -- goes on to its end.
#[test]
fn many_batch_stops_do_not_spend_the_plans() {
    let rooms: Vec<Room> = (1..=100)
        .map(|id| {
            let exits = if id < 100 {
                format!(
                    r#"[{{"to":{},"kind":"cardinal","cmd":"east","cost":1}}]"#,
                    id + 1
                )
            } else {
                "[]".to_owned()
            };
            serde_json::from_str(&format!(r#"{{"id":{id},"exits":{exits}}}"#)).unwrap()
        })
        .collect();
    let map = Map::from_rooms(rooms).unwrap();
    let walker = standing(None);
    let mut trip = Trip::to(RoomId(100));
    let _ = trip.tick(&map, &walker, at(1, 0));
    let (mut here, mut ms, mut stops) = (2, 100, 0);
    while here < 100 {
        let said = trip.tick(&map, &walker, at(here, ms));
        assert!(
            !matches!(said, Said::Failed(_)),
            "after {stops} stops: {said:?}"
        );
        ms += 100;
        match said {
            // The first lands; roundtime refuses the next, and the batch stops.
            Said::SendAll(..) => {
                here += 1;
                trip.arrived();
                trip.heard("...wait 1 seconds.");
                let _ = trip.tick(&map, &walker, at(here, ms));
                ms += SETTLE_MS + 100;
                stops += 1;
            }
            Said::Send(_) => here += 1,
            _ => ms += SETTLE_MS,
        }
    }
    assert!(
        stops > hydra_travel::walk::MAX_REPLANS,
        "more stops than plans: {stops}"
    );
}
