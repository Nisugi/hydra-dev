//! The route, shown and not walked: `hydra_travel::route`.

use std::collections::BTreeMap;

use cena_map::{Map, Room, RoomId, Walker};
use hydra_travel::route::{Meant, ShutWhy, described, destination, itinerary, places, table};

/// A small map with one exit of each sort a route can meet:
/// ```text
///   1 --east-- 2 --east-- 3 --east-- 4      plain, 1s each
///   1 --go shortcut, bards only, 0.5s-- 4
///   2 --a routine-- 4                       named, and not yet written
///   1 --go nowhere-- 4                      no cost at all
/// ```
const ROOMS: &str = r#"[
  {"id":1,"title":["[Town, Gate]"],"location":"the town",
   "exits":[{"to":2,"kind":"cardinal","cmd":"east","cost":1},
            {"to":4,"kind":"go","cmd":"go shortcut","cost":{"when":{"profession":"Bard"},"then":0.5}},
            {"to":4,"kind":"go","cmd":"go nowhere"}]},
  {"id":2,"exits":[{"to":3,"kind":"cardinal","cmd":"east","cost":1},
                   {"to":4,"kind":"scripted","unported":"00000000deadbeef","cost":0.1}]},
  {"id":3,"exits":[{"to":4,"kind":"cardinal","cmd":"east","cost":1}]},
  {"id":4,"title":["[Town, Square]"]}
]"#;

/// `None` is a broken fixture, which every test unwraps into a failure.
fn map_of(rooms: &str) -> Option<Map> {
    let rooms: Vec<Room> = serde_json::from_str(rooms).ok()?;
    Map::from_rooms(rooms).ok()
}

/// The room meant, if one.
#[allow(clippy::needless_pass_by_value)] // what `destination` answers, as it answers
fn room(meant: Meant) -> Option<RoomId> {
    match &meant {
        Meant::Room(room) => Some(*room),
        _ => None,
    }
}

fn a(profession: &str) -> Walker {
    Walker {
        profession: Some(profession.into()),
        ..Walker::default()
    }
}

#[test]
fn the_route_is_priced_for_the_one_walking_it() {
    let map = map_of(ROOMS).unwrap();
    let bard = itinerary(&map, &a("Bard"), RoomId(1), RoomId(4)).unwrap();
    assert_eq!(bard.len(), 1);
    assert_eq!(bard[0].how, "go shortcut");
    assert!((bard[0].so_far - 0.5).abs() < f64::EPSILON);
    assert_eq!(bard[0].title.as_deref(), Some("[Town, Square]"));

    let warrior = itinerary(&map, &a("Warrior"), RoomId(1), RoomId(4)).unwrap();
    let moves: Vec<&str> = warrior.iter().map(|leg| leg.how.as_str()).collect();
    assert_eq!(moves, ["east", "east", "east"]);
    // The total is the real one, scripted costs and all.
    assert!((warrior[2].so_far - 3.0).abs() < f64::EPSILON);
}

/// The long way round says why: each of the three reasons, told apart.
#[test]
fn what_it_did_not_take_is_named_with_the_reason() {
    let map = map_of(ROOMS).unwrap();
    let why = |walker: &Walker, leg: usize, how: &str| {
        let legs = itinerary(&map, walker, RoomId(1), RoomId(4)).unwrap();
        let shut = legs[leg].shut.iter().find(|shut| shut.how.contains(how));
        shut.map(|shut| shut.why.clone())
    };
    assert_eq!(why(&a("Warrior"), 0, "shortcut"), Some(ShutWhy::SaysNo));
    // Not told the profession: the question itself, so it can be answered.
    let unknown = why(&Walker::default(), 0, "shortcut");
    assert!(
        matches!(&unknown, Some(ShutWhy::NotKnown(question)) if question.contains("Bard")),
        "{unknown:?}"
    );
    assert_eq!(why(&a("Warrior"), 0, "nowhere"), Some(ShutWhy::NoCost));
    // Payable by anyone, and a scripted crossing the walker cannot run.
    assert_eq!(
        why(&a("Warrior"), 1, "Unported"),
        Some(ShutWhy::NotBuiltYet)
    );
    // What the bard could take is not listed as shut to the bard.
    assert_eq!(why(&a("Bard"), 0, "shortcut"), None);
}

#[test]
fn no_way_is_no_route() {
    assert_eq!(
        itinerary(&map_of(ROOMS).unwrap(), &a("Bard"), RoomId(4), RoomId(1)),
        None
    );
}

#[test]
fn the_table_is_lines_a_terminal_can_print() {
    let map = map_of(ROOMS).unwrap();
    let legs = itinerary(&map, &a("Warrior"), RoomId(1), RoomId(4)).unwrap();
    let lines = table(&map, RoomId(1), &legs);
    assert!(lines[0].starts_with("STEP"));
    assert!(lines[1].contains("[Town, Gate] (the town)"), "{}", lines[1]);
    // Every step is a plain one, which Hydra walks: nothing is starred.
    assert!(lines.iter().all(|line| !line.contains('*')), "{lines:#?}");
    let last = lines.last().unwrap();
    assert!(
        last.contains("3.0") && last.contains("[Town, Square]"),
        "{last}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.contains("shut: go shortcut -> 4: not for this character")),
        "{lines:#?}"
    );
    // Columns line up: the names start under their heading, in every row
    // that has one. `unwrap`, so a row without the text fails and does not
    // compare one missing answer with another.
    let under = lines[0].find("NAME").unwrap();
    assert_eq!(lines[1].find("[Town, Gate]").unwrap(), under);
    assert_eq!(last.find("[Town, Square]").unwrap(), under);
}

/// Two banks: one a step away behind a bards' door, one three steps away by
/// the road. "The nearest bank" is a different room for different walkers.
const BANKS: &str = r#"[
  {"id":1,"uid":[7120],"exits":[
     {"to":2,"kind":"go","cmd":"go door","cost":{"when":{"profession":"Bard"},"then":1}},
     {"to":3,"kind":"cardinal","cmd":"east","cost":1}]},
  {"id":2,"tags":["bank"]},
  {"id":3,"exits":[{"to":4,"kind":"cardinal","cmd":"east","cost":1}]},
  {"id":4,"exits":[{"to":5,"kind":"cardinal","cmd":"east","cost":1}]},
  {"id":5,"uid":[9001,9002],"tags":["Bank","town"]}
]"#;

#[test]
fn what_the_player_typed_is_a_room() {
    let map = map_of(BANKS).unwrap();
    let none = BTreeMap::new();
    let to = |walker: &Walker, what: &str| room(destination(&map, walker, RoomId(1), what, &none));

    assert_eq!(to(&a("Bard"), "5"), Some(RoomId(5)));
    assert_eq!(to(&a("Bard"), "77"), None, "no such room");
    assert_eq!(
        to(&a("Bard"), "u9001"),
        Some(RoomId(5)),
        "the game's number"
    );
    assert_eq!(
        to(&a("Bard"), "u1"),
        None,
        "1 is the map's number, not the game's"
    );

    // The nearest, for whoever is asking -- and a tag is not case-sensitive.
    assert_eq!(to(&a("Bard"), "bank"), Some(RoomId(2)));
    assert_eq!(to(&a("Warrior"), "bank"), Some(RoomId(5)));
    assert_eq!(to(&a("Warrior"), "TOWN"), Some(RoomId(5)));
    assert_eq!(to(&a("Warrior"), "forge"), None, "nothing is tagged that");
}

/// Names the player saved: an exact name before a tag, a tag before a
/// name the words only begin, neither minding case, and several rooms
/// meaning the nearest.
#[test]
fn a_name_the_player_chose_comes_before_a_tag() {
    let map = map_of(BANKS).unwrap();
    let mut targets = BTreeMap::new();
    targets.insert("Bank".to_owned(), vec![4]);
    targets.insert("homestead".to_owned(), vec![5, 3]);
    targets.insert("home".to_owned(), vec![4]);
    targets.insert("nowhere".to_owned(), vec![999]);
    let to = |what: &str| room(destination(&map, &a("Warrior"), RoomId(1), what, &targets));

    // The player's `Bank` is room 4, and it wins over the tag, which is 5.
    assert_eq!(to("bank"), Some(RoomId(4)));
    // A saved `bank alley` does not take `bank` from the banks: the tag
    // comes before a name the words only begin.
    let mut alley = targets.clone();
    alley.remove("Bank");
    alley.insert("bank alley".to_owned(), vec![3]);
    let to_alley = |what: &str| room(destination(&map, &a("Warrior"), RoomId(1), what, &alley));
    assert_eq!(to_alley("bank"), Some(RoomId(5)), "the nearest bank");
    assert_eq!(to_alley("bank a"), Some(RoomId(3)), "the alley, begun");
    // Exactly `home`, though `homestead` begins with it and sorts after.
    assert_eq!(to("HOME"), Some(RoomId(4)));
    // `homes` is nobody's name, and begins one: the nearest of its rooms.
    assert_eq!(to("homes"), Some(RoomId(3)));
    // A target whose rooms the map does not have is nowhere to go.
    assert_eq!(to("nowhere"), None);
    // A number is still a number.
    assert_eq!(to("5"), Some(RoomId(5)));
}

#[test]
fn the_guild_is_this_characters_guild() {
    let rooms = r#"[
      {"id":1,"exits":[{"to":2,"kind":"cardinal","cmd":"east","cost":1},
                       {"to":3,"kind":"cardinal","cmd":"west","cost":9}]},
      {"id":2,"tags":["warrior guild"]},
      {"id":3,"tags":["wizard guild","wizard guild shop"]}
    ]"#;
    let map = map_of(rooms).unwrap();
    let none = BTreeMap::new();
    let to = |who: &str, what: &str| room(destination(&map, &a(who), RoomId(1), what, &none));
    assert_eq!(to("Warrior", "guild"), Some(RoomId(2)));
    // The nearer guild is not the wizard's.
    assert_eq!(to("Wizard", "guild"), Some(RoomId(3)));
    assert_eq!(to("Wizard", "Guild Shop"), Some(RoomId(3)));
    assert_eq!(to("Warrior", "guild shop"), None, "warriors have none here");
}

/// A routine has no command to show: the table says which it is, in words.
#[test]
fn a_routine_is_named_in_words() {
    let rooms = r#"[
      {"id":1,"exits":[{"to":2,"kind":"scripted","cost":1,
         "routine":{"name":"minotaur_maze","rooms":[1,2]}},
        {"to":3,"kind":"scripted","cost":1,
         "routine":{"name":"puzzle","puzzle":"rolaren_gate"}}]},
      {"id":2},{"id":3}
    ]"#;
    let map = map_of(rooms).unwrap();
    let walker = Walker::default();
    let said = |to| {
        let legs = itinerary(&map, &walker, RoomId(1), RoomId(to)).unwrap();
        table(&map, RoomId(1), &legs).join("\n")
    };
    assert!(said(2).contains("(minotaur maze)"), "{}", said(2));
    assert!(said(3).contains("(rolaren gate)"), "{}", said(3));
}

/// The last resort: words from a title or a description, when they fit
/// one room. Fitting several is the caller's to list, not this one's to pick.
#[test]
fn a_room_is_found_by_words_from_its_title_or_description() {
    let rooms = r#"[
      {"id":1,"title":["[Town, Gate]"],"description":["A gate stands open. Guards watch the road."]},
      {"id":2,"title":["[Town, Well]"],"description":["An old well. Moss covers the stones."]},
      {"id":3,"title":["[Town, Wall]"],"description":["The wall runs north."]}
    ]"#;
    let map = map_of(rooms).unwrap();
    let go = |what| {
        room(destination(
            &map,
            &Walker::default(),
            RoomId(3),
            what,
            &BTreeMap::new(),
        ))
    };
    assert_eq!(go("town, well"), Some(RoomId(2)));
    assert_eq!(go("guards watch"), Some(RoomId(1)));
    // Pasted with its dots: either piece finds it.
    assert_eq!(
        go("nothing like this...Moss covers the stones."),
        Some(RoomId(2))
    );
    // Three rooms are in town: none is chosen, and all are listed.
    assert_eq!(go("town"), None);
    assert_eq!(
        destination(
            &map,
            &Walker::default(),
            RoomId(3),
            "town",
            &BTreeMap::new()
        ),
        Meant::Several(vec![RoomId(1), RoomId(2), RoomId(3)])
    );
    assert_eq!(described(&map, "town").len(), 3);
    assert_eq!(go("dragon"), None);
}

/// `.go2 targets`: the places the map already names, under the town each is
/// nearest, and then the names the player chose.
#[test]
fn the_places_the_map_names_are_listed_under_their_nearest_town() {
    let rooms = r#"[
      {"id":1,"title":["[Landing, Square]"],"location":"Wehnimer's Landing","tags":["town"],
       "exits":[{"to":2,"kind":"cardinal","cmd":"east","cost":1}]},
      {"id":2,"title":["[First Elanith Bank]"],"tags":["bank"],
       "exits":[{"to":1,"kind":"cardinal","cmd":"west","cost":1},
                {"to":3,"kind":"cardinal","cmd":"east","cost":90}]},
      {"id":3,"title":["[Icemule Bank]"],"tags":["bank","gemshop"],
       "exits":[{"to":4,"kind":"cardinal","cmd":"east","cost":1},
                {"to":2,"kind":"cardinal","cmd":"west","cost":90}]},
      {"id":4,"title":["[Icemule, Centre]"],"location":"the town of Icemule Trace","tags":["town"],
       "exits":[{"to":3,"kind":"cardinal","cmd":"west","cost":1}]},
      {"id":5,"title":["[Ruins]"],"location":"nowhere","tags":["town","closed"]}
    ]"#;
    let map = map_of(rooms).unwrap();
    let mut named = BTreeMap::new();
    named.insert("hideout".to_owned(), vec![9]);
    let lines = places(&map, &Walker::default(), &named);
    let said = lines.join("\n");
    let at = |text: &str| {
        said.find(text)
            .unwrap_or_else(|| panic!("no {text:?} in:\n{said}"))
    };
    // Each bank under its own town, and the gemshop under Icemule alone.
    assert!(at("Wehnimer's Landing") < at("First Elanith Bank"));
    assert!(at("First Elanith Bank") < at("Icemule Trace"));
    assert!(at("Icemule Trace") < at("Icemule Bank"));
    assert!(!said.contains("the town of"), "{said}");
    assert_eq!(said.matches("gemshop").count(), 1, "{said}");
    assert!(
        said.contains(" - bank              First Elanith Bank"),
        "{said}"
    );
    // A closed town is not listed; a chosen name is, last.
    assert!(!said.contains("Ruins"), "{said}");
    assert!(lines.last().unwrap().contains("hideout"), "{said}");
}

/// Over the built-in map: listing the places finds a nearest town for
/// every tagged room, so how long it takes is worth knowing. Ignored: a debug build takes a while.
#[test]
#[ignore = "slow in a debug build: cargo test --release -- --ignored"]
fn the_real_maps_places_are_listed_in_reasonable_time() {
    let map = cena_map::binary::decode(cena_gs_map::GS_MAP).unwrap();
    let began = std::time::Instant::now();
    let lines = places(&map, &Walker::default(), &BTreeMap::new());
    let took = began.elapsed();
    println!("{} lines in {took:?}", lines.len());
    assert!(lines.iter().any(|line| line.contains(" - bank ")));
    assert!(took < std::time::Duration::from_secs(30), "{took:?}");
}

/// Over the built-in map, a walker nobody has told anything: from the
/// Landing's town square to its nearest bank, a few plain steps away.
#[test]
fn the_landings_bank_from_its_square() {
    let map = cena_map::binary::decode(cena_gs_map::GS_MAP).unwrap();
    let walker = Walker {
        settings: hydra_travel::settings::TravelSettings::default().for_walker(),
        ..Walker::default()
    };
    let square = RoomId(228);
    let Meant::Room(bank) = destination(&map, &walker, square, "bank", &BTreeMap::new()) else {
        panic!("no bank");
    };
    let legs = itinerary(&map, &walker, square, bank).unwrap();
    let lines = table(&map, square, &legs);
    println!("{}", lines.join("\n"));
    assert!(!legs.is_empty() && legs.len() < 15, "{lines:#?}");
    // The urchins are off, so their way is shut and says why: not that
    // something is unknown.
    let urchins = legs[0]
        .shut
        .iter()
        .find(|shut| shut.how.contains("urchins"));
    assert_eq!(
        urchins.map(|shut| &shut.why),
        Some(&ShutWhy::SaysNo),
        "{lines:#?}"
    );
}

/// The nearest bank is the nearest this character can be walked to: one a
/// step away through a crossing Hydra does not walk -- a script the
/// walker cannot run -- is not it, and the way shown goes round that
/// crossing too.
#[test]
fn the_nearest_is_the_nearest_hydra_can_walk_to() {
    let rooms = r#"[
      {"id":1,"exits":[
         {"to":2,"kind":"scripted","unported":"00000000deadbeef","cost":1},
         {"to":3,"kind":"cardinal","cmd":"east","cost":1}]},
      {"id":2,"tags":["bank"]},
      {"id":3,"exits":[{"to":4,"kind":"cardinal","cmd":"east","cost":1}]},
      {"id":4,"tags":["bank"]}
    ]"#;
    let map = map_of(rooms).unwrap();
    let walker = Walker::default();
    let meant = destination(&map, &walker, RoomId(1), "bank", &BTreeMap::new());
    assert_eq!(meant, Meant::Room(RoomId(4)));
    assert_eq!(itinerary(&map, &walker, RoomId(1), RoomId(2)), None);
    let legs = itinerary(&map, &walker, RoomId(1), RoomId(4)).unwrap();
    assert_eq!(legs[0].shut[0].why, ShutWhy::NotBuiltYet);
}
