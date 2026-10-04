//! Crossings that are lists of steps: `hydra_travel::walk`. The steps are
//! written as the converter writes them, in JSON, so these tests start from
//! what the map will actually hold.

use cena_map::{Map, Room, RoomId, Walker};
use hydra_travel::walk::{Deed, EXCHANGE_TIMEOUT_MS, Now, Said, Trip};

/// One exit, 1 -> 2, crossed by `steps`; and a plain long way round by 3.
fn map(steps: &str) -> Option<Map> {
    let rooms = format!(
        r#"[
      {{"id":1,"exits":[{{"to":2,"kind":"scripted","steps":{steps},"cost":1}},
                        {{"to":3,"kind":"cardinal","cmd":"east","cost":50}}]}},
      {{"id":3,"exits":[{{"to":2,"kind":"cardinal","cmd":"north","cost":50}}]}},
      {{"id":2}}
    ]"#
    );
    let rooms: Vec<Room> = serde_json::from_str(&rooms).ok()?;
    Map::from_rooms(rooms).ok()
}

fn at(room: u32, ms: u64) -> Now {
    Now {
        here: Some(RoomId(room)),
        ms,
    }
}

fn send(command: &str) -> Said {
    Said::Send(command.to_owned())
}

/// `open door`, answered by a prompt; then the move.
#[test]
fn a_put_waits_for_its_answer_and_then_the_move_is_made() {
    let map = map(r#"[{"put":"open door"},{"move":"go door"}]"#).unwrap();
    let walker = Walker::default();
    let mut trip = Trip::to(RoomId(2));
    assert_eq!(trip.tick(&map, &walker, at(1, 0)), send("open door"));
    assert_eq!(trip.tick(&map, &walker, at(1, 100)), Said::Hold);
    trip.prompted();
    assert_eq!(trip.tick(&map, &walker, at(1, 200)), send("go door"));
    assert_eq!(trip.tick(&map, &walker, at(2, 300)), Said::Arrived);
}

/// A game that never prompts does not hang the walk.
#[test]
fn an_exchange_nobody_answers_is_taken_as_answered() {
    let map = map(r#"[{"put":"open door"},{"move":"go door"}]"#).unwrap();
    let walker = Walker::default();
    let mut trip = Trip::to(RoomId(2));
    trip.tick(&map, &walker, at(1, 0));
    assert_eq!(
        trip.tick(&map, &walker, at(1, EXCHANGE_TIMEOUT_MS)),
        send("go door")
    );
}

/// The icy path: cast when able, pause when the profile says to wait, move.
/// **The guard is asked when the step is reached.**
#[test]
fn a_guard_is_asked_when_its_step_is_reached() {
    let steps = r#"[
      {"cast":"Sigil of Resolve","when":{"spell_known":"Sigil of Resolve"}},
      {"pause":4200,"when":{"setting":["ice_mode","wait"]}},
      {"move":"north"}]"#;
    let map = map(steps).unwrap();

    // Knows nothing: no cast, no pause, just the move.
    let mut trip = Trip::to(RoomId(2));
    assert_eq!(trip.tick(&map, &Walker::default(), at(1, 0)), send("north"));

    let mut careful = Walker {
        known_spells: Some(["Sigil of Resolve".to_owned()].into()),
        ..Walker::default()
    };
    careful.settings.insert("ice_mode".into(), "wait".into());
    let mut trip = Trip::to(RoomId(2));
    assert_eq!(
        trip.tick(&map, &careful, at(1, 0)),
        Said::Do(Deed::Cast("Sigil of Resolve".into()))
    );
    assert_eq!(trip.tick(&map, &careful, at(1, 100)), Said::Hold);
    assert_eq!(trip.tick(&map, &careful, at(1, 4299)), Said::Hold);
    assert_eq!(trip.tick(&map, &careful, at(1, 4300)), send("north"));
}

/// `try_move`, then the rest only if it did not move the walker.
#[test]
fn still_here_is_true_until_the_crossing_moves_the_walker() {
    let steps = r#"[
      {"try_move":"go curtain"},
      {"put":"close locker","when":"still_here"},
      {"move":"go curtain","when":"still_here"}]"#;
    let map = map(steps).unwrap();
    let walker = Walker::default();

    // The curtain opens first time: nothing more is sent.
    let mut trip = Trip::to(RoomId(2));
    assert_eq!(trip.tick(&map, &walker, at(1, 0)), send("go curtain"));
    assert_eq!(trip.tick(&map, &walker, at(2, 100)), Said::Arrived);

    // It does not: shut the locker and go again.
    let mut trip = Trip::to(RoomId(2));
    trip.tick(&map, &walker, at(1, 0));
    trip.prompted();
    assert_eq!(trip.tick(&map, &walker, at(1, 100)), send("close locker"));
    trip.prompted();
    assert_eq!(trip.tick(&map, &walker, at(1, 200)), send("go curtain"));
}

#[test]
fn a_search_goes_on_until_the_game_says_the_way_is_found() {
    let steps = r#"[
      {"put_until":{"command":"search","until":["discover a path"]}},
      {"move":"go path"}]"#;
    let map = map(steps).unwrap();
    let walker = Walker::default();
    let mut trip = Trip::to(RoomId(2));
    assert_eq!(trip.tick(&map, &walker, at(1, 0)), send("search"));
    trip.heard("You don't find anything of interest.");
    trip.prompted();
    assert_eq!(trip.tick(&map, &walker, at(1, 100)), send("search"));
    // Roundtime refuses the second search: it is waited out and sent again.
    trip.heard("...wait 2 seconds.");
    trip.prompted();
    assert_eq!(trip.tick(&map, &walker, at(1, 200)), Said::Hold);
    assert_eq!(trip.tick(&map, &walker, at(1, 2000)), send("search"));
    trip.heard("You discover a path leading off through the brush!");
    trip.prompted();
    assert_eq!(trip.tick(&map, &walker, at(1, 2100)), send("go path"));
}

/// Rowing: the same command until the room changes, however long it takes --
/// but not for ever.
#[test]
fn keep_moving_stops_when_the_room_changes_and_gives_up_in_the_end() {
    let map = map(r#"[{"keep_moving":"row north"}]"#).unwrap();
    let walker = Walker::default();
    let mut trip = Trip::to(RoomId(2));
    let mut ms = 0;
    for _ in 0..5 {
        assert_eq!(trip.tick(&map, &walker, at(1, ms)), send("row north"));
        trip.prompted();
        ms += 100;
    }
    assert_eq!(trip.tick(&map, &walker, at(2, ms)), Said::Arrived);

    // A boat that never gets there: the exit is given up, and the long way
    // round is taken.
    let mut trip = Trip::to(RoomId(2));
    let mut sent = 0;
    let gave_up = loop {
        match trip.tick(&map, &walker, at(1, ms)) {
            Said::Send(command) if command == "row north" => sent += 1,
            other => break other,
        }
        trip.prompted();
        ms += 100;
        assert!(sent <= 1000, "never gave up");
    };
    assert_eq!(gave_up, send("east"));
}

/// A maze is walked at random, and the same seed walks it the same way.
#[test]
fn a_seeded_trip_takes_the_same_turns_every_time() {
    let steps = r#"[{"move_any_while":[["northwest","southwest","northeast"],
                     {"exits_are":["ne","se","sw","nw"]}]}]"#;
    let map = map(steps).unwrap();
    let lost = Walker {
        exits: Some(["ne", "se", "sw", "nw"].map(str::to_owned).to_vec()),
        ..Walker::default()
    };
    let turns = |seed: u64| {
        let mut trip = Trip::seeded(RoomId(2), seed);
        let mut taken = Vec::new();
        for ms in 0..12 {
            if let Said::Send(command) = trip.tick(&map, &lost, at(1, ms * 100)) {
                taken.push(command);
            }
            trip.prompted();
        }
        taken
    };
    assert_eq!(turns(7), turns(7));
    assert_eq!(turns(7).len(), 12);
    assert_ne!(turns(7), turns(8), "another seed, another walk");
}

/// Hands emptied by a step are owed back -- when the steps give them back,
/// and when they never get the chance.
#[test]
fn what_a_crossing_changed_is_put_back_before_the_trip_is_over() {
    let steps = r#"[{"empty_hands":null},{"move":"climb rope"}]"#;
    let map = map(steps).unwrap();
    let walker = Walker::default();
    let mut trip = Trip::to(RoomId(2));
    assert_eq!(
        trip.tick(&map, &walker, at(1, 0)),
        Said::Do(Deed::EmptyHands)
    );
    assert_eq!(trip.tick(&map, &walker, at(1, 100)), send("climb rope"));
    // Arrived -- but the steps never filled the hands. The trip does, first.
    assert_eq!(
        trip.tick(&map, &walker, at(2, 200)),
        Said::Do(Deed::FillHands)
    );
    assert_eq!(trip.tick(&map, &walker, at(2, 300)), Said::Arrived);

    // A user's stop, part-way: the driver asks what is owed.
    let mut trip = Trip::to(RoomId(2));
    trip.tick(&map, &walker, at(1, 0));
    assert_eq!(trip.owed(), [Deed::FillHands]);
    assert_eq!(trip.owed(), [], "and it is owed once");
}

/// "Your hands are full" is a remedy now: empty them, move, give them back.
#[test]
fn full_hands_are_emptied_for_the_move_and_given_back_after() {
    let map = map(r#"[{"move":"climb rope"},{"put":"look"}]"#).unwrap();
    let walker = Walker::default();
    let mut trip = Trip::to(RoomId(2));
    trip.tick(&map, &walker, at(1, 0));
    trip.heard("You'll need empty hands to climb that.");
    assert_eq!(
        trip.tick(&map, &walker, at(1, 100)),
        Said::Do(Deed::EmptyHands)
    );
    assert_eq!(trip.tick(&map, &walker, at(1, 200)), send("climb rope"));
    assert_eq!(
        trip.tick(&map, &walker, at(2, 300)),
        Said::Do(Deed::FillHands)
    );
}

/// Too injured to climb: Sigil of Resolve is cast, if the walker has it.
#[test]
fn resolve_is_cast_for_a_walker_too_injured_to_climb() {
    let map = map(r#"[{"move":"climb rope"}]"#).unwrap();
    let line = "You are too injured to be doing any climbing!";

    let voln = Walker {
        known_spells: Some(["Sigil of Resolve".to_owned()].into()),
        ..Walker::default()
    };
    let mut trip = Trip::to(RoomId(2));
    trip.tick(&map, &voln, at(1, 0));
    trip.heard(line);
    assert_eq!(
        trip.tick(&map, &voln, at(1, 100)),
        Said::Do(Deed::Cast("Sigil of Resolve".into()))
    );
    assert_eq!(trip.tick(&map, &voln, at(1, 200)), send("climb rope"));

    // Without it the rope is left for this trip, and the long way taken.
    let mut trip = Trip::to(RoomId(2));
    trip.tick(&map, &Walker::default(), at(1, 0));
    trip.heard(line);
    assert_eq!(
        trip.tick(&map, &Walker::default(), at(1, 100)),
        send("east")
    );
}

/// A key's sack is the owner's to name, and an exit that needs it is not
/// offered to a walker whose profile does not.
#[test]
fn a_setting_is_filled_into_the_command() {
    let steps = r#"[{"put":"get my key from my {setting:key_sack}"},{"move":"go door"}]"#;
    let map = map(steps).unwrap();
    let mut owner = Walker::default();
    owner.settings.insert("key_sack".into(), "cloak".into());
    let mut trip = Trip::to(RoomId(2));
    assert_eq!(
        trip.tick(&map, &owner, at(1, 0)),
        send("get my key from my cloak")
    );
}

/// The guild door (`singles.rs`, `guild_door`): the tongue is the driver's to
/// change and the trip's to remember it owes back.
#[test]
fn a_language_changed_is_owed_back_like_a_stance() {
    let steps = r#"[{"speak":"wizard"},{"move":"say ::door wizard"},{"restore_speech":null}]"#;
    let map = map(steps).unwrap();
    let walker = Walker::default();
    let mut trip = Trip::to(RoomId(2));
    assert_eq!(
        trip.tick(&map, &walker, at(1, 0)),
        Said::Do(Deed::Speak("wizard".into()))
    );
    assert_eq!(
        trip.tick(&map, &walker, at(1, 10)),
        send("say ::door wizard")
    );
    // Stopped here, the language is still to be put back.
    assert_eq!(trip.clone().owed(), vec![Deed::RestoreSpeech]);
    assert_eq!(
        trip.tick(&map, &walker, at(2, 20)),
        Said::Do(Deed::RestoreSpeech)
    );
    assert_eq!(trip.tick(&map, &walker, at(2, 30)), Said::Arrived);
    assert_eq!(trip.owed(), vec![]);
}

const HEAVY_KEY: &str = r#"[{"take_out":"heavy key"},{"put":"unlock gate with my heavy key"},
    {"put_back":null},{"move":"go gate"}]"#;

/// A door opened with a borrowed heavy key: a walker with no key is told so before anything is
/// unlocked, and the trip goes the long way.
#[test]
fn a_walker_with_no_key_goes_round() {
    let map = map(HEAVY_KEY).unwrap();
    let walker = Walker::default();
    let mut trip = Trip::to(RoomId(2));
    assert_eq!(
        trip.tick(&map, &walker, at(1, 0)),
        Said::Do(Deed::TakeOut("heavy key".into()))
    );
    trip.could_not();
    assert_eq!(trip.tick(&map, &walker, at(1, 10)), send("east"));
}

/// ...and one with the key unlocks, puts it back, and goes through.
#[test]
fn a_key_taken_out_is_put_back_before_the_gate_is_gone_through() {
    let map = map(HEAVY_KEY).unwrap();
    let walker = Walker::default();
    let mut trip = Trip::to(RoomId(2));
    trip.tick(&map, &walker, at(1, 0));
    assert_eq!(
        trip.tick(&map, &walker, at(1, 10)),
        send("unlock gate with my heavy key")
    );
    // Stopped with the key out: it is owed back.
    assert_eq!(trip.clone().owed(), vec![Deed::PutBack]);
    trip.prompted();
    assert_eq!(trip.tick(&map, &walker, at(1, 20)), Said::Do(Deed::PutBack));
    assert_eq!(trip.tick(&map, &walker, at(1, 30)), send("go gate"));
}

const TRAIL: &str = r#"[{"ask":["look trail","the trail heads off to the "]},{"move":"{told}"}]"#;

/// A trail: the way on changes, and looking at the trail says which.
#[test]
fn what_the_game_told_the_walker_is_the_way_it_goes() {
    let map = map(TRAIL).unwrap();
    let walker = Walker::default();
    let mut trip = Trip::to(RoomId(2));
    assert_eq!(trip.tick(&map, &walker, at(1, 0)), send("look trail"));
    trip.heard("You peer into the mist and see that the trail heads off to the northeast.");
    trip.prompted();
    assert_eq!(trip.tick(&map, &walker, at(1, 100)), send("northeast"));
}

/// Told nothing, there is no way to send: the exit is given up.
#[test]
fn a_walker_told_nothing_does_not_guess() {
    let map = map(TRAIL).unwrap();
    let walker = Walker::default();
    let mut trip = Trip::to(RoomId(2));
    trip.tick(&map, &walker, at(1, 0));
    trip.heard("The mist is too thick.");
    trip.prompted();
    assert_eq!(trip.tick(&map, &walker, at(1, 100)), send("east"));
}

const CARAVAN: &str = r#"[{"order_by_name":"the Sea of Fire"},{"put":"order confirm"},
    {"await_arrival":null}]"#;

/// A caravan: its list of stops is renumbered between visits.
#[test]
fn a_caravan_is_ordered_by_the_number_beside_its_name() {
    let map = map(CARAVAN).unwrap();
    let walker = Walker::default();
    let mut trip = Trip::to(RoomId(2));
    assert_eq!(trip.tick(&map, &walker, at(1, 0)), send("inquire"));
    trip.heard("  1) Wehnimer's Landing");
    trip.heard("  2) the Sea of Fire");
    trip.prompted();
    assert_eq!(trip.tick(&map, &walker, at(1, 100)), send("order 2"));
    assert_eq!(trip.tick(&map, &walker, at(1, 150)), Said::Hold);
    trip.prompted();
    assert_eq!(trip.tick(&map, &walker, at(1, 200)), send("order confirm"));
}

/// No caravan goes there today: nothing is ordered.
#[test]
fn a_destination_the_list_does_not_name_is_not_ordered() {
    let map = map(CARAVAN).unwrap();
    let walker = Walker::default();
    let mut trip = Trip::to(RoomId(2));
    trip.tick(&map, &walker, at(1, 0));
    trip.heard("  1) Wehnimer's Landing");
    trip.prompted();
    assert_eq!(trip.tick(&map, &walker, at(1, 100)), send("east"));
}

/// The game's id for a thing is the driver's to fill in; with no such thing,
/// the driver says so and the exit is given up for the trip.
#[test]
fn an_item_is_left_for_the_driver_to_name() {
    let map = map(r#"[{"move":"go {item:ivy-covered building}"}]"#).unwrap();
    let walker = Walker::default();
    let mut trip = Trip::to(RoomId(2));
    assert_eq!(
        trip.tick(&map, &walker, at(1, 0)),
        send("go {item:ivy-covered building}")
    );
    trip.cannot_send();
    assert_eq!(trip.tick(&map, &walker, at(1, 10)), send("east"));
}

/// A `replan` step: the crossing may land somewhere else.
#[test]
fn replan_plans_again_unless_the_walker_is_where_it_meant_to_be() {
    let map = map(r#"[{"move":"jump"},{"replan":null}]"#).unwrap();
    let walker = Walker::default();
    let mut trip = Trip::to(RoomId(2));
    trip.tick(&map, &walker, at(1, 0));
    // Landed in 3, not 2: planned again from there.
    assert_eq!(trip.tick(&map, &walker, at(3, 100)), send("north"));
    assert_eq!(trip.replans(), 1);
}

/// A ledge is climbed with empty hands, and they are only filled at the top
/// of the *next* climb. What one crossing owes, the next inherits -- and the
/// trip does not give the hands back in between.
#[test]
fn what_one_crossing_owes_the_next_one_can_pay() {
    let rooms = r#"[
      {"id":1,"exits":[{"to":2,"kind":"scripted","cost":1,
                        "steps":[{"empty_hands":null},{"move":"climb ledge"}]}]},
      {"id":2,"exits":[{"to":3,"kind":"scripted","cost":1,
                        "steps":[{"move":"climb footholds"},{"fill_hands":null}]}]},
      {"id":3}
    ]"#;
    let rooms: Vec<Room> = serde_json::from_str(rooms).unwrap();
    let map = Map::from_rooms(rooms).unwrap();
    let walker = Walker::default();
    let mut trip = Trip::to(RoomId(3));
    assert_eq!(
        trip.tick(&map, &walker, at(1, 0)),
        Said::Do(Deed::EmptyHands)
    );
    assert_eq!(trip.tick(&map, &walker, at(1, 100)), send("climb ledge"));
    assert_eq!(
        trip.tick(&map, &walker, at(2, 200)),
        send("climb footholds")
    );
    // At the goal, and the crossing still has a step: it runs before the
    // trip says it has arrived, and the hands are given back exactly once.
    assert_eq!(
        trip.tick(&map, &walker, at(3, 300)),
        Said::Do(Deed::FillHands)
    );
    assert_eq!(trip.tick(&map, &walker, at(3, 400)), Said::Arrived);
    assert_eq!(trip.owed(), []);
}

/// The door at the journey's end is still closed and locked behind the
/// walker: a crossing is finished before the trip says it has arrived.
#[test]
fn the_last_crossing_is_finished_before_arriving() {
    let steps = r#"[{"put":"open door"},{"move":"go door"},{"put":"close door"}]"#;
    let map = map(steps).unwrap();
    let walker = Walker::default();
    let mut trip = Trip::to(RoomId(2));
    trip.tick(&map, &walker, at(1, 0));
    trip.prompted();
    assert_eq!(trip.tick(&map, &walker, at(1, 100)), send("go door"));
    assert_eq!(trip.tick(&map, &walker, at(2, 200)), send("close door"));
    trip.prompted();
    assert_eq!(trip.tick(&map, &walker, at(2, 300)), Said::Arrived);
}

/// Two things owed when the trip arrives: **both** are given back, one a
/// tick, before it says it is over.
///
/// `owed` clears every flag as it lists them, so a `tick` that kept only
/// the first deed would bring the stance back, forget the hands, and say
/// `Arrived` with the sword still put away: `FillHands` never asked for.
#[test]
fn everything_owed_at_the_end_is_given_back_not_just_the_first() {
    let steps = r#"[{"stance":"defensive"},{"empty_hands":null},{"move":"climb rope"}]"#;
    let map = map(steps).unwrap();
    let walker = Walker::default();
    let mut trip = Trip::to(RoomId(2));
    assert_eq!(
        trip.tick(&map, &walker, at(1, 0)),
        Said::Do(Deed::Stance("defensive".into()))
    );
    assert_eq!(
        trip.tick(&map, &walker, at(1, 100)),
        Said::Do(Deed::EmptyHands)
    );
    assert_eq!(trip.tick(&map, &walker, at(1, 200)), send("climb rope"));
    // Arrived, owing two things: each is asked for, in `owed`'s order.
    assert_eq!(
        trip.tick(&map, &walker, at(2, 300)),
        Said::Do(Deed::RestoreStance)
    );
    assert_eq!(
        trip.tick(&map, &walker, at(2, 400)),
        Said::Do(Deed::FillHands)
    );
    assert_eq!(trip.tick(&map, &walker, at(2, 500)), Said::Arrived);
    assert_eq!(trip.owed(), [], "and each was owed once");
}

/// A routine's own move runs beside the plan, and what the crossing before
/// it owes is still owed after: the hands put away for a ledge are not
/// forgotten because a routine came next.
#[test]
fn what_a_crossing_owes_outlasts_a_routines_own_move() {
    let rooms = r#"[
      {"id":1,"exits":[{"to":2,"kind":"scripted","cost":1,
                        "steps":[{"empty_hands":null},{"move":"climb ledge"}]}]},
      {"id":2,"exits":[{"to":3,"kind":"cardinal","cmd":"north","cost":1}]},
      {"id":3}
    ]"#;
    let rooms: Vec<Room> = serde_json::from_str(rooms).unwrap();
    let map = Map::from_rooms(rooms).unwrap();
    let walker = Walker::default();
    let mut trip = Trip::to(RoomId(3));
    assert_eq!(
        trip.tick(&map, &walker, at(1, 0)),
        Said::Do(Deed::EmptyHands)
    );
    assert_eq!(trip.tick(&map, &walker, at(1, 100)), send("climb ledge"));
    // In 2, a routine asks for a move of its own.
    let steps = serde_json::from_str(r#"[{"move":"go crack"}]"#).unwrap();
    trip.aside(steps, None);
    assert_eq!(trip.tick(&map, &walker, at(2, 200)), send("go crack"));
    assert_eq!(
        trip.owed(),
        [Deed::FillHands],
        "and owed still, with the routine's move under way"
    );
}

/// A step with nothing to pick from -- a command list left empty in the map,
/// or a wander where the room shows no way out -- cannot be done: the exit
/// is given up and the long way round is taken.
#[test]
fn a_step_with_nothing_to_pick_from_gives_the_exit_up() {
    let no_commands = map(r#"[{"move_any_while":[[], {"exits_are":["ne"]}]}]"#).unwrap();
    let walker = Walker {
        exits: Some(vec!["ne".to_owned()]),
        ..Walker::default()
    };
    let mut trip = Trip::to(RoomId(2));
    assert_eq!(trip.tick(&no_commands, &walker, at(1, 0)), send("east"));

    let wander = map(r#"[{"wander_while":{"at":1}}]"#).unwrap();
    let nowhere = Walker {
        exits: Some(Vec::new()),
        ..Walker::default()
    };
    let mut trip = Trip::to(RoomId(2));
    assert_eq!(trip.tick(&wander, &nowhere, at(1, 0)), send("east"));
}

/// Two exits join the same two rooms: giving up the one tried bans that
/// one alone, and the trip takes the other, not the long way round.
#[test]
fn giving_up_one_exit_leaves_another_between_the_same_rooms() {
    let rooms = r#"[
      {"id":1,"exits":[
        {"to":2,"kind":"scripted","steps":[{"move_any_while":[[], {"exits_are":["ne"]}]}],"cost":1},
        {"to":2,"kind":"climb","cmd":"climb wall","cost":5},
        {"to":3,"kind":"cardinal","cmd":"east","cost":50}]},
      {"id":3,"exits":[{"to":2,"kind":"cardinal","cmd":"north","cost":50}]},
      {"id":2}
    ]"#;
    let map = Map::from_rooms(serde_json::from_str::<Vec<Room>>(rooms).unwrap()).unwrap();
    let walker = Walker {
        exits: Some(vec!["ne".to_owned()]),
        ..Walker::default()
    };
    let mut trip = Trip::to(RoomId(2));
    assert_eq!(trip.tick(&map, &walker, at(1, 0)), send("climb wall"));
}

/// A wander in a room whose ways out are not known yet waits for them,
/// rather than skipping the step and going on from the wrong room.
#[test]
fn a_wander_waits_for_the_ways_out() {
    let wander = map(r#"[{"wander_while":{"at":1}}]"#).unwrap();
    let unknown = Walker::default();
    let mut trip = Trip::to(RoomId(2));
    assert_eq!(trip.tick(&wander, &unknown, at(1, 0)), Said::Hold);
    let known = Walker {
        exits: Some(vec!["ne".to_owned()]),
        ..Walker::default()
    };
    assert_eq!(trip.tick(&wander, &known, at(1, 100)), send("ne"));
}

/// A command in turn whose setting the profile does not carry cannot be
/// sent: the exit is given up, not the step skipped.
#[test]
fn a_command_that_cannot_be_filled_gives_the_exit_up() {
    let rounds =
        map(r#"[{"round_until":{"commands":["say {setting:nowhere}"],"until":["ok"]}}]"#).unwrap();
    let mut trip = Trip::to(RoomId(2));
    assert_eq!(
        trip.tick(&rounds, &Walker::default(), at(1, 0)),
        send("east")
    );
}
