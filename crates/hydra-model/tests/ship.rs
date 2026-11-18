//! A ship and the ocean, read from two recorded sessions aboard a sloop at
//! Solhaven. `SHIP_FIXTURES.md` says what each fixture holds.

use hydra_model::GameState;
use hydra_model::state::ship::gear::{Gear, Hull, Sail};
use hydra_model::state::ship::{Pace, ShipEvent, aboard};
use hydra_protocol::Parser;

const REPORTS: &str = include_str!("fixtures/ship/reports.xml");
const WEATHER: &str = include_str!("fixtures/ship/weather.xml");
const BOARD: &str = include_str!("fixtures/ship/retrieve_and_board.xml");
const DECK_WALK: &str = include_str!("fixtures/ship/deck_walk.xml");
const DEPART: &str = include_str!("fixtures/ship/depart.xml");
const VOYAGE: &str = include_str!("fixtures/ship/voyage.xml");
const LEAVE: &str = include_str!("fixtures/ship/make_fast_and_leave.xml");
const LOOKS: &str = include_str!("fixtures/ship/aboard_looks.xml");
const SECOND_VOYAGE: &str = include_str!("fixtures/ship/second_voyage.xml");

/// The state after the fixtures, in order, as one session.
fn after(fixtures: &[&str]) -> GameState {
    let mut parser = Parser::new();
    let mut state = GameState::default();
    for fixture in fixtures {
        for frame in parser.push_bytes(fixture.as_bytes()) {
            state.apply(&frame);
        }
    }
    state
}

fn exits(state: &GameState) -> Vec<&str> {
    state
        .room
        .exits
        .iter()
        .flatten()
        .map(String::as_str)
        .collect()
}

#[test]
fn ship_info_is_read_for_the_ship_owned() {
    let state = after(&[REPORTS]);
    assert_eq!(state.ship.owned.len(), 1, "{:#?}", state.ship.owned);
    let sloop = state.ship.owned.get("Sloop").expect("the sloop");
    assert_eq!(sloop.name.as_deref(), Some("The Wild Maroon Tempest"));
    assert_eq!(sloop.docked_at.as_deref(), Some("Solhaven"));
    assert_eq!(sloop.status.len(), 2, "{:#?}", sloop.status);
    assert_eq!(sloop.field("Hull Level"), Some("4"));
    assert_eq!(sloop.field("Courier Bird"), Some("a sleek brown sparrow"));
    assert_eq!(sloop.field("Gangplank Material"), Some("mistwood"));
    let hull = sloop
        .fields
        .iter()
        .find(|field| field.label == "Hull Level")
        .expect("listed");
    assert_eq!(hull.section, "Mechanical Upgrades");
}

#[test]
fn standing_in_the_trade_is_read() {
    let osa = after(&[REPORTS]).ship.osa;
    assert_eq!(osa.reputation_rank.as_deref(), Some("Ally"));
    assert_eq!(osa.reputation, Some((10_000, 10_000)));
    assert_eq!(osa.info("Total Ships Sunk"), Some("417"));
    assert_eq!(osa.info("OSA Rescue System"), Some("ENABLED"));
    let task = osa.task.expect("a task");
    assert_eq!(task.text.len(), 2, "{:#?}", task.text);
    assert_eq!(task.completed, Some(112));
    assert_eq!(
        task.eligibility.as_deref(),
        Some("You are ready for a new task.")
    );
    assert_eq!(osa.role.as_deref(), Some("Boatswain"));
    assert_eq!(osa.bonuses.len(), 4, "{:#?}", osa.bonuses);
    let roles: Vec<&str> = osa.roles.iter().map(|role| role.name.as_str()).collect();
    assert_eq!(
        roles,
        [
            "Boatswain",
            "Cannoneer",
            "Captain",
            "Navigator",
            "Swashbuckler"
        ]
    );
    assert_eq!(osa.roles[3].rank, "Master");
    assert_eq!(osa.roles[3].experience, Some((3000, 3000)));
}

#[test]
fn the_weather_is_read_by_sea() {
    let weather = after(&[WEATHER]).ship.weather;
    assert_eq!(weather.len(), 44, "{weather:#?}");
    assert_eq!(weather[0].ocean, "The Tenebrous Cauldron");
    assert_eq!(weather[0].sea, "North Blue");
    assert_eq!(weather[0].weather, "Calm seas and blue skies");
    let last = weather.last().expect("some");
    assert_eq!(
        (last.ocean.as_str(), last.sea.as_str()),
        ("Southern Ocean", "Themestyl Mor")
    );
}

/// Stepping aboard from land, nothing of an earlier ship's fittings is
/// kept but the gangplank just walked: the deck may be another ship's.
#[test]
fn boarding_from_land_forgets_an_earlier_ships_fittings() {
    let mut state = after(&[BOARD, DECK_WALK]);
    assert_eq!(state.ship.gear.anchor_up, Some(false), "read on deck");
    let again = after(&[BOARD]);
    assert_eq!(again.ship.gear.gangplank_out, Some(true));
    assert_eq!(
        again.ship.gear.anchor_up, None,
        "nothing read of this deck yet"
    );
    state.ship.gear.anchor_up = Some(true);
    assert_eq!(state.ship.gear.anchor_up, Some(true));
}

/// One ship's SHIP INFO keys as the listing keys it, carries the listing's
/// port, and tells the ship's look.
#[test]
fn one_ships_report_joins_the_listings_entry_and_tells_its_look() {
    let state = after(&[REPORTS]);
    let sloop = state
        .ship
        .owned
        .get("Sloop")
        .expect("one entry, as the listing keys it");
    assert_eq!(sloop.look().as_deref(), Some("shadowy black mistwood"));
    assert!(sloop.is_mine("shadowy black mistwood sloop flying an obsidian cendal flag"));
    assert!(!sloop.is_mine("sloop"));
    assert_eq!(state.ship.owned.len(), 1);
}

#[test]
fn the_deck_is_known_by_its_title_and_the_fittings_by_what_was_looked_at() {
    let state = after(&[BOARD, DECK_WALK]);
    let deck = aboard(&state.room).expect("aboard");
    assert_eq!(
        (deck.hull.as_str(), deck.deck.as_str(), deck.enemy),
        ("Sloop", "Main Deck", false)
    );
    let gear = &state.ship.gear;
    assert_eq!(gear.wood, Some((35, 70)));
    assert_eq!(gear.balls, Some((35, 70)));
    assert_eq!(gear.anchor_up, Some(false));
    assert_eq!(gear.gangplank_out, Some(true));
    assert_eq!(gear.sails.get("Main Deck"), Some(&Sail::Raised));
    assert_eq!(gear.hull.health, Some((400, 400)));
    assert_eq!(gear.hull.rooms.len(), 5, "{:#?}", gear.hull.rooms);
    assert!(
        gear.hull
            .rooms
            .iter()
            .all(|(_, found)| Hull::is_sound(found))
    );
    // The captain's map, in port, shows nothing.
    assert_eq!(state.ship.chart, None);
}

#[test]
fn docked_the_ocean_looked_at_is_the_pier() {
    let state = after(&[BOARD, DECK_WALK]);
    let pier = state.ship.waters.as_ref().expect("looked at");
    assert_eq!(pier.title, "North 'Haven Quay, Green Pier");
    assert_eq!(pier.uid, Some(7_124_001));
    assert!(!pier.at_sea);
    assert_eq!(pier.open, ["southeast", "west", "northwest"]);
    // The pier's compass did not become the deck's.
    assert_eq!(exits(&state), ["w", "up", "down"]);
}

#[test]
fn departing_states_the_waters_and_leaves_the_decks_exits_alone() {
    let mut state = after(&[BOARD, DECK_WALK, DEPART]);
    let waters = state.ship.waters.clone().expect("stated");
    assert_eq!(waters.title, "The Great Western Sea");
    assert_eq!(waters.uid, Some(7_116_362));
    assert!(waters.at_sea && !waters.watched);
    assert_eq!(waters.open, ["north", "northwest"]);
    assert_eq!(waters.port.as_deref(), Some("diverse"));
    assert_eq!(exits(&state), ["e"], "the helm's, not the ocean's");
    let gear = &state.ship.gear;
    assert_eq!(gear.gangplank_out, Some(false));
    assert_eq!(gear.anchor_up, Some(true));
    assert_eq!(gear.sails.get("Main Deck"), Some(&Sail::Lowered));
    assert!(state.ship.take_events().contains(&ShipEvent::Departed));
}

#[test]
fn a_voyage_is_followed_move_by_move() {
    let mut state = after(&[BOARD, DECK_WALK, DEPART, VOYAGE]);
    let ship = &state.ship;
    assert_eq!(ship.moves, 4);
    let legs: Vec<(&str, Pace)> = ship
        .legs
        .iter()
        .map(|leg| (leg.heading.as_str(), leg.pace))
        .collect();
    assert_eq!(
        legs,
        [
            ("north", Pace::FullSpeed),
            ("north", Pace::FullSpeed),
            ("south", Pace::FullSpeed),
            ("south", Pace::FullSpeed)
        ]
    );
    // The last thing the watched ocean showed is the pier the ship came in to.
    let pier = ship.waters.as_ref().expect("watched");
    assert_eq!(pier.uid, Some(7_124_001));
    assert!(pier.watched && !pier.at_sea);
    assert_eq!(pier.as_of, 4);
    assert_eq!(exits(&state), ["e"], "the helm's, through every view");
    assert_eq!(ship.gear.wheel.as_deref(), Some("toward the diverse port"));
    assert_eq!(ship.gear.anchor_up, Some(false));
    assert_eq!(ship.gear.sails.get("Main Deck"), Some(&Sail::Raised));

    let chart = ship.chart.as_ref().expect("looked at");
    assert_eq!(chart.sea, "Kestrel Sea");
    assert_eq!(chart.rows.len(), 15, "{:#?}", chart.rows);
    assert!(chart.rows.iter().all(|row| row.len() == 47), "{chart:#?}");
    assert_eq!(chart.rows.iter().filter(|row| row.contains('X')).count(), 1);
    assert_eq!(chart.as_of, 3);
    assert_eq!(
        chart.beside,
        [
            ("West".to_owned(), "Sea of Lazuli".to_owned()),
            ("South".to_owned(), "Deep Viridian Sea".to_owned()),
            ("Southwest".to_owned(), "Lucky Seaway".to_owned())
        ]
    );

    let peered = ship.peer.as_ref().expect("peered");
    assert_eq!(peered.heading, "north");
    assert_eq!(peered.seen.len(), 2);
    assert_eq!(peered.seen[0].uid, Some(7_116_355));
    assert_eq!(
        peered.sailable,
        ["north", "northeast", "south", "west", "northwest"]
    );

    let events = state.ship.take_events();
    assert!(
        events.iter().any(|event| matches!(
            event,
            ShipEvent::Sighted { id: Some(_), name } if name == "dark battle-marred sloop"
        )),
        "{events:#?}"
    );
    assert!(
        events.contains(&ShipEvent::Docked {
            port: "diverse".to_owned(),
            pier: "North 'Haven Quay, Green Pier".to_owned()
        }),
        "{events:#?}"
    );
}

/// Each move of a watched ocean states the room moved into.
#[test]
fn a_watched_ocean_states_the_waters_at_every_move() {
    // Up to the first move's view: the voyage's lines through its first
    // `Open waters` on the watched stream after a move.
    let first_move = VOYAGE
        .find("cuts through the ocean")
        .expect("the voyage moves");
    let rest = &VOYAGE[first_move..];
    let end = first_move + rest.find("</prompt>").expect("a prompt") + "</prompt>".len();
    let state = after(&[BOARD, DECK_WALK, DEPART, &VOYAGE[..end]]);
    let waters = state.ship.waters.as_ref().expect("watched");
    assert_eq!(waters.uid, Some(7_116_361));
    assert!(waters.watched && waters.at_sea);
    assert_eq!(waters.as_of, 1);
    assert_eq!(
        waters.open,
        ["north", "northeast", "south", "west", "northwest"]
    );
    assert_eq!(waters.port, None);
}

/// The ocean watched on one voyage is not taken for watched on the next:
/// the game stops watching it between voyages without a word.
#[test]
fn each_voyage_watches_the_ocean_afresh() {
    let first = after(&[BOARD, DECK_WALK, DEPART, VOYAGE, LEAVE]);
    assert!(first.ship.watched_ocean, "watched on the first voyage");
    // Aboard again: a line is read for the ship only while aboard.
    let second = after(&[
        BOARD,
        DECK_WALK,
        DEPART,
        VOYAGE,
        LEAVE,
        BOARD,
        DECK_WALK,
        SECOND_VOYAGE,
    ]);
    assert!(
        !second.ship.watched_ocean,
        "the second departure forgets it"
    );
}

/// The dock handler names the pier the ship is put at.
#[test]
fn a_ship_retrieved_lies_at_the_pier_named() {
    let berth = after(&[BOARD]).ship.berth.expect("put at a pier");
    assert_eq!(berth.pier, "North 'Haven Quay, Green Pier");
    assert_eq!(berth.port, None);
    // Departing leaves it; coming in again names the port as well.
    assert_eq!(after(&[BOARD, DECK_WALK, DEPART]).ship.berth, None);
    let back = after(&[BOARD, DECK_WALK, DEPART, VOYAGE]).ship.berth;
    assert_eq!(
        back.and_then(|berth| berth.port).as_deref(),
        Some("diverse")
    );
}

#[test]
fn leaving_draws_the_gangplank_back() {
    let state = after(&[BOARD, DECK_WALK, DEPART, VOYAGE, LEAVE]);
    assert_eq!(aboard(&state.room), None);
    assert_eq!(state.ship.gear.gangplank_out, Some(false));
    assert_eq!(state.ship.gear.anchor_up, Some(false));
}

#[test]
fn the_flag_the_crew_the_wheel_and_the_cannons_are_read() {
    let state = after(&[LOOKS]);
    let gear = &state.ship.gear;
    assert_eq!(gear.flag.as_deref(), Some("no flag"));
    assert_eq!(gear.name.as_deref(), Some("The Wild Maroon Tempest"));
    assert_eq!(gear.crew, ["Captain Ashryn the Master Boatswain"]);
    assert_eq!(gear.wheel.as_deref(), Some("nowhere in particular"));
    assert_eq!(
        gear.cannons.get("Main Deck").map(Vec::as_slice),
        Some(
            ["Unloaded", "Unloaded", "Unloaded", "Unloaded"]
                .map(str::to_owned)
                .as_slice()
        )
    );
    assert_eq!(gear.sails.get("Main Deck"), Some(&Sail::Raised));
    assert_eq!(gear.anchor_up, Some(true));
    assert_eq!(gear.gangplank_out, Some(true), "the departure refused");
    let fines = &state.ship.osa.fines;
    assert_eq!(fines.len(), 8, "{fines:#?}");
    assert_eq!(
        fines[0],
        ("Pending fines".to_owned(), "No fines found.".to_owned())
    );
}

#[test]
fn the_sky_and_the_wheels_heading_are_read() {
    let state = after(&[LOOKS, SECOND_VOYAGE]);
    let gear = &state.ship.gear;
    assert_eq!(
        gear.sky.as_deref(),
        Some("cloud-filled skies with moderate wind")
    );
    assert_eq!(gear.wheel.as_deref(), Some("to the north"));
}

#[test]
fn a_reconnect_forgets_the_voyage_and_keeps_what_is_owned() {
    let mut state = after(&[REPORTS, BOARD, DECK_WALK, DEPART]);
    state.invalidate_for_reconnect();
    assert_eq!(state.ship.waters, None);
    assert_eq!(state.ship.gear, Gear::default());
    assert!(state.ship.owned.contains_key("Sloop"));
    assert_eq!(state.ship.osa.reputation_rank.as_deref(), Some("Ally"));
}

/// `ship info` with no hull named lists what is owned and where it lies.
#[test]
fn the_ships_owned_are_listed_with_their_ports() {
    let mut parser = Parser::new();
    let mut state = after(&[REPORTS]);
    for line in [
        "Please enter a valid ship: sloop, brigantine, carrack, galleon, frigate, man o' war",
        "Ships you own:",
        "  SLOOP    Docked at: Kraken's Fall",
        "<prompt time=\"1\">&gt;</prompt>",
    ] {
        for frame in parser.parse_line(line) {
            state.apply(&frame);
        }
    }
    let sloop = state.ship.owned.get("Sloop").expect("the sloop");
    assert_eq!(sloop.docked_at.as_deref(), Some("Kraken's Fall"));
    assert_eq!(
        sloop.name.as_deref(),
        Some("The Wild Maroon Tempest"),
        "kept"
    );
    assert_eq!(state.ship.owned.len(), 1);
}

/// One state after `lines`, each a wire line, aboard the sloop's `deck`.
fn aboard_after(deck: &str, lines: &[&str]) -> GameState {
    let mut parser = Parser::new();
    let mut state = GameState::default();
    let arrival = format!(
        "<nav rm='-7117014'/><streamWindow id='room' title='Room' subtitle=\" - Sloop, {deck}\" location='center' target='drop'/>"
    );
    for line in std::iter::once(arrival.as_str())
        .chain(lines.iter().copied())
        .chain(["<prompt time=\"1\">&gt;</prompt>"])
    {
        for frame in parser.parse_line(line) {
            state.apply(&frame);
        }
    }
    state
}

/// A flag raised from the crow's nest, and the wait the game then names
/// when another is asked for.
#[test]
fn a_flag_raised_is_the_flag_flown_and_the_wait_is_kept() {
    let raised = aboard_after(
        "Crow's Nest",
        &[
            "Ashryn just raised a white flag atop the mistwood sloop.",
            "Roundtime: 3 sec.",
        ],
    );
    assert_eq!(raised.ship.gear.flag.as_deref(), Some("a white flag"));
    assert_eq!(raised.ship.gear.flag_wait, None);
    let refused = aboard_after(
        "Crow's Nest",
        &["Time until flag can be changed: 14 minutes"],
    );
    assert_eq!(refused.ship.gear.flag_wait.as_deref(), Some("14 minutes"));
    // From any other deck the game refuses, and nothing is flown for it.
    let below = aboard_after(
        "Main Deck",
        &["You can only raise a different flag from the crow's nest."],
    );
    assert_eq!(below.ship.gear.flag, None);
}

/// From the pier, a gangplank already out is said so.
#[test]
fn a_gangplank_already_out_is_known_from_the_pier() {
    let mut parser = Parser::new();
    let mut state = GameState::default();
    for line in [
        "As you approach the mistwood sloop you realize there is already a shadowy black mistwood gangplank deployed!",
        "<prompt time=\"1\">&gt;</prompt>",
    ] {
        for frame in parser.parse_line(line) {
            state.apply(&frame);
        }
    }
    assert_eq!(state.ship.gear.gangplank_out, Some(true));
}

/// A swell lets the anchor go, the sails come loose, and the wheel spins
/// free: each is the fitting's state from then.
#[test]
fn what_goes_wrong_at_sea_is_read_off_the_fittings() {
    let mut state = after(&[BOARD, DECK_WALK, DEPART]);
    let mut parser = Parser::new();
    let mut tell = |state: &mut GameState, line: &str| {
        for line in [line, "<prompt time=\"2\">&gt;</prompt>"] {
            for frame in parser.parse_line(line) {
                state.apply(&frame);
            }
        }
    };
    tell(
        &mut state,
        "You grab hold of the wooden wheel and do your best to steer the ship to the north.",
    );
    assert_eq!(state.ship.gear.wheel.as_deref(), Some("to the north"));
    tell(
        &mut state,
        "A large swell crashes into the side of the mistwood sloop.",
    );
    assert_eq!(state.ship.gear.anchor_up, Some(false));
    tell(
        &mut state,
        "The sound of ropes coming free of the rigging fills the air.",
    );
    assert_eq!(state.ship.gear.sails.get("Main Deck"), Some(&Sail::Raised));
    tell(
        &mut state,
        "The mistwood sloop suddenly drifts from its course as the wooden wheel spins out of control!",
    );
    assert_eq!(state.ship.gear.wheel, None);
}

/// A dock handler names the fee, and turns away a character without it.
#[test]
fn a_dock_handler_names_the_fee_and_refuses_for_want_of_it() {
    let mut parser = Parser::new();
    let mut state = GameState::default();
    let mut tell = |state: &mut GameState, line: &str| {
        for line in [line, "<prompt time=\"1\">&gt;</prompt>"] {
            for frame in parser.parse_line(line) {
                state.apply(&frame);
            }
        }
    };
    tell(
        &mut state,
        "A dock handler says, \"You're about to launch your sloop.  It'll cost about 5,000 silvers to get it ready.  I'll take silvers or a note.  Are you ready for adventure?\"",
    );
    assert_eq!(state.ship.launch.fee, Some(5000));
    assert_eq!((state.ship.launch.fees, state.ship.launch.refusals), (1, 0));
    tell(
        &mut state,
        "Tarence says, \"Hey, come back to me when you have enough money for our arrangement!\"",
    );
    assert_eq!(state.ship.launch.refusals, 1);
    assert_eq!(state.ship.berth, None);
    // Launched after all: the pier is named.
    tell(
        &mut state,
        "Kilvath barks a few orders at some nearby workers who quickly burst into action.  \"Looks like we have some space around the North 'Haven Quay, Green Pier.\"",
    );
    assert_eq!(state.ship.launch.piers, 1);
    assert!(state.ship.berth.is_some());
}
