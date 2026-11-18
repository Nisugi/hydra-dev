//! `.go2` across the sea: a walk to the ship, a voyage, and a walk on.
//!
//! When no way by land leads where `.go2` was asked to go, the character's
//! own ship is the way: [`passage`] finds the port nearest by land, and the
//! port from which the place can be walked to with the shortest voyage
//! between the two. [`set_out`] then makes the whole journey in the walk's
//! place, so one `.stop` stops whichever part of it is under way:
//!
//! 1. To the ship: to the port's dock handler, who is asked for it and
//!    names its pier, whether the ship is put there now or is out already.
//!    Without the handler's fee, to the bank for it and back. A pier is
//!    several rooms long and the ship lies in one of them, so each is
//!    walked to until the ship is seen.
//! 2. The voyage (`hydra_travel::sail`), which boards the ship itself.
//!    The ship is left at the far pier, not stored: it lies there a good
//!    while, and may be wanted again.
//! 3. Down the gangplank, and the walk on, found afresh from the far pier.
//!
//! The places of Sailor's Grief have open water between them, which the
//! map does not cross: the way on, there, is a swim ([`swim`]) and then a
//! walk, and a journey between two of them is that alone, with no ship.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use hydra_map::{Bound, Ocean, Port};
use hydra_model::GameState;
use hydra_model::state::ship::aboard;
use hydra_session::{Notice, NoticeKind, Origin, SessionHandle};
use hydra_travel::route::{self, Meant};
use hydra_travel::sail::{Helm, SHIPS, Sailed};
use hydra_travel::walk::drive::{self, Ended, Setting};
use hydra_travel::walk::preflight::{silver_for, withdraw_command};
use hydra_travel::{Map, RoomId, Target, Uid, file};
use tokio_util::sync::CancellationToken;

use super::{Claim, Here, ended, here, walks};

mod swim;

/// The travel setting that lets a walk take the character's own ship.
const OWN_SHIP: &str = "use_own_ship";

/// The way by sea, for a walk with none by land: `passage` when there is
/// one and the character lets its ship be taken (`own_ship`); else `none`
/// said, with the ship offered when it would have served.
fn way(
    passage: Option<Passage>,
    (own_ship, sure): (bool, bool),
    none: String,
) -> Result<super::Way, super::Said> {
    match passage {
        // A room of the open sea, asked for from land: said back first, so
        // a number mistyped does not put to sea.
        Some(Passage {
            sail: Some((from, to)),
            what,
            named,
        }) if own_ship && !to.port && !sure => Err(super::Said::Lines(vec![format!(
            "{named} is a room of the open sea, {} by ship from {}. To sail there and drop \
             anchor: .go2 {what} --no-confirm",
            rooms_word(to.uid, from),
            from.name
        )])),
        Some(passage) if own_ship || passage.sail.is_none() => Ok(super::Way::Sea(passage)),
        Some(Passage {
            sail: Some((from, to)),
            ..
        }) => Err(super::Said::Lines(vec![format!(
            "{none} Your own ship could take you, from {} to {}: turn on \"Use your own ship\" \
             on the Travel page.",
            from.name, to.name
        )])),
        Some(_) | None => Err(super::Said::Lines(vec![none])),
    }
}

/// The first line of the game's answer to `ship info` with no ship named.
const SHIP_INFO_STARTS: &str = "Please enter a valid ship";

/// What the way by sea is found with, as the character is now: the ocean,
/// whether its own ship may be taken, and its state -- SHIP INFO asked
/// first, if the ship may be taken and nothing has said where
/// it lies, since that decides the port sailed from. The answer is kept out
/// of the story from its first line; what the game says before it is shown.
async fn at_sea(
    handle: &SessionHandle,
    dir: &Path,
    roster_name: &str,
) -> (Option<&'static Ocean>, bool, Option<GameState>) {
    let ocean = hydra_map::ocean().as_ref().ok();
    let own_ship = crate::pages::travel_settings(dir, roster_name).on(OWN_SHIP);
    let who = crate::pages::who(roster_name).ok();
    // The ships a login before this one learned: a login need not ask.
    let saved = who
        .and_then(|(instance, name)| file::load(dir, instance, name).ok())
        .map(|notes| notes.ships)
        .unwrap_or_default();
    if own_ship
        && saved.is_empty()
        && handle
            .snapshot()
            .await
            .is_some_and(|snapshot| snapshot.state.ship.owned.is_empty())
        && handle
            .write_quietly_from("ship info", Origin::Travel, SHIP_INFO_STARTS)
            .await
    {
        let _ = until(
            handle,
            &CancellationToken::new(),
            Duration::from_secs(3),
            |state| !state.ship.owned.is_empty(),
        )
        .await;
    }
    let mut state = handle.snapshot().await.map(|snapshot| snapshot.state);
    if let Some(state) = state.as_mut() {
        if ships_of(state).is_empty() {
            // What this login has not been told, the last one was.
            for (hull, port) in &saved {
                state.ship.owned.insert(
                    hull.clone(),
                    hydra_model::state::ship::reports::ShipInfo {
                        hull: hull.clone(),
                        docked_at: Some(port.clone()),
                        ..Default::default()
                    },
                );
            }
        }
        if let Some(ocean) = ocean {
            berth_known(ocean, state);
        }
        let known = ships_of(state);
        if known != saved
            && let Some((instance, name)) = who
        {
            let _ = file::save_ships(dir, instance, name, &known);
        }
    }
    (ocean, own_ship, state)
}

/// The port the ship lies at by the berth the game last gave it, in place
/// of the one SHIP INFO said: the berth is the later word, told as the
/// ship came in from the sea or as a dock handler put it at a pier. The
/// ship it is of is the hull stood on, or the one ship owned.
fn berth_known(ocean: &'static Ocean, state: &mut GameState) {
    let Some(port) = berthed_port(ocean, state) else {
        return;
    };
    let hull = aboard(&state.room)
        .filter(|deck| !deck.enemy)
        .map(|deck| deck.hull)
        .or_else(|| {
            let mut hulls = state.ship.owned.keys();
            let one = hulls.next().cloned();
            hulls.next().is_none().then_some(one).flatten()
        });
    let Some(hull) = hull else {
        return;
    };
    let key = state
        .ship
        .owned
        .keys()
        .find(|known| known.eq_ignore_ascii_case(&hull))
        .cloned()
        .unwrap_or(hull);
    state
        .ship
        .owned
        .entry(key.clone())
        .or_insert_with(|| hydra_model::state::ship::reports::ShipInfo {
            hull: key,
            ..Default::default()
        })
        .docked_at = Some(port.name.clone());
}

/// The port of the berth the game last gave the ship: by how it described
/// the port as the ship came in, `diverse`, or by the pier a dock handler
/// named, `Kraken's Fall, Fourth Pier`.
fn berthed_port(ocean: &'static Ocean, state: &GameState) -> Option<&'static Port> {
    let berth = state.ship.berth.as_ref()?;
    berth
        .port
        .as_deref()
        .and_then(|looks| ocean.port_looking(looks))
        .or_else(|| ocean.port_of_pier_titled(&berth.pier))
}

/// The port `hull` lies at, written to the character's travel file now,
/// so a later login sails from there: the ship was just put at a pier, or
/// came in from the sea.
fn remember_port(dir: &Path, roster_name: &str, hull: &str, port: &str) {
    let Ok((instance, name)) = crate::pages::who(roster_name) else {
        return;
    };
    let mut ships = file::load(dir, instance, name)
        .map(|notes| notes.ships)
        .unwrap_or_default();
    let key = ships
        .keys()
        .find(|known| known.eq_ignore_ascii_case(hull))
        .cloned()
        .unwrap_or_else(|| hull.to_owned());
    ships.insert(key, port.to_owned());
    let _ = file::save_ships(dir, instance, name, &ships);
}

/// The ships the model knows of, by hull, with the port each is docked at.
fn ships_of(state: &GameState) -> std::collections::BTreeMap<String, String> {
    state
        .ship
        .owned
        .iter()
        .filter_map(|(hull, info)| Some((hull.clone(), info.docked_at.clone()?)))
        .collect()
}

/// What finds the way by sea for a walk with none by land, as the
/// character is now: asked with where it is, what it asked for, and what to
/// say when the sea is no way either.
pub(super) async fn asker(
    handle: &SessionHandle,
    dir: &Path,
    roster_name: &str,
) -> impl Fn(&Here, &str, String) -> Result<super::Way, super::Said> + Send + 'static {
    let (ocean, own_ship, state) = at_sea(handle, dir, roster_name).await;
    move |here: &Here, what: &str, none: String| {
        let (what, sure) = match what.strip_suffix(" --no-confirm") {
            Some(what) => (what, true),
            None => (what, false),
        };
        let passage = ocean
            .zip(state.as_ref())
            .and_then(|(ocean, state)| passage(here, ocean, state, what));
        way(passage, (own_ship, sure), none)
    }
}

/// What `.route2` says of a journey by sea, for a place with no way there
/// by land, as `.go2` would make it: the walk to the ship, the voyage, and
/// the walk on.
pub(super) struct BySea {
    /// The journey, a line a part.
    pub(super) lines: Vec<String>,
    /// The walk to the ship: where it ends, and its steps; none when no way
    /// to it is known.
    pub(super) walk: Option<(RoomId, Vec<route::Leg>)>,
}

/// What tells `.route2` of the way by sea for a place with none by land,
/// as the character is now: asked with where it is and what it asked for;
/// `None` when the sea is no way there either.
pub(super) async fn teller(
    handle: &SessionHandle,
    dir: &Path,
    roster_name: &str,
) -> impl Fn(&Here, &str) -> Option<BySea> + Send + 'static {
    let (ocean, own_ship, state) = at_sea(handle, dir, roster_name).await;
    move |here: &Here, what: &str| {
        let (ocean, state) = ocean.zip(state.as_ref())?;
        let passage = passage(here, ocean, state, what)?;
        Some(told(here, ocean, &passage, own_ship))
    }
}

/// `passage` as `.route2` says it, from `here`, `own_ship` whether the
/// Travel page lets `.go2` take the character's ship.
fn told(here: &Here, ocean: &'static Ocean, passage: &Passage, own_ship: bool) -> BySea {
    let walked = |legs: &[route::Leg]| {
        let seconds = legs.last().map_or(0.0, |leg| leg.so_far);
        format!(
            "{} step{}, about {seconds:.0} seconds",
            legs.len(),
            if legs.len() == 1 { "" } else { "s" }
        )
    };
    let Some((from, to)) = &passage.sail else {
        return BySea {
            lines: vec![format!(
                "No way by land to {}: .go2 swims there.",
                passage.named
            )],
            walk: None,
        };
    };
    if !own_ship {
        return BySea {
            lines: vec![format!(
                "No way by land to {}. Your own ship could take you, from {} to {}: turn on \
                 \"Use your own ship\" on the Travel page.",
                passage.named, from.name, to.name
            )],
            walk: None,
        };
    }
    let mut lines = vec![format!(
        "No way by land to {}: .go2 takes your ship.",
        passage.named
    )];
    let walk = from
        .handler
        .and_then(|uid| room_of(&here.map, uid))
        .and_then(|handler| {
            let legs = route::itinerary(&here.map, &here.walker, here.room, handler)?;
            Some((handler, legs))
        });
    lines.push(match &walk {
        Some((_, legs)) => format!("1. To {}'s dock handler: {}.", from.name, walked(legs)),
        None => format!(
            "1. To {}'s dock handler: no way there is known from here.",
            from.name
        ),
    });
    lines.push(match ocean.course(from.uid, to.uid) {
        Some(course) => format!(
            "2. Sail from {} to {}: {} rooms of sea.",
            from.name,
            to.name,
            course.rooms.len()
        ),
        None => format!("2. Sail from {} to {}.", from.name, to.name),
    });
    if to.port {
        let on = ocean
            .ports()
            .iter()
            .find(|port| port.uid == to.uid)
            .and_then(|port| a_pier(&here.map, ocean, port))
            .and_then(|pier| {
                let Meant::Room(goal) = route::destination(
                    &here.map,
                    &here.walker,
                    pier,
                    &passage.what,
                    &here.notes.targets,
                ) else {
                    return None;
                };
                route::itinerary(&here.map, &here.walker, pier, goal)
            });
        lines.push(match on {
            Some(legs) => format!(
                "3. From {}'s pier to {}: {}.",
                to.name,
                passage.named,
                walked(&legs)
            ),
            None => format!("3. From {}'s pier to {}.", to.name, passage.named),
        });
    } else {
        lines.push("3. The anchor dropped there.".to_owned());
    }
    BySea { lines, walk }
}

/// How far `room` is from `port` by ship, in words.
fn rooms_word(room: i64, port: &Port) -> String {
    let ocean = hydra_map::ocean().as_ref().ok();
    match ocean.and_then(|ocean| ocean.course(port.uid, room)) {
        Some(course) => format!("{} rooms", course.rooms.len()),
        None => "no known course".to_owned(),
    }
}

/// A way somewhere that crosses the sea.
#[derive(Debug, Clone)]
pub(super) struct Passage {
    /// The port the ship sails from -- the nearest by land, or the one the
    /// ship the character stands on lies in -- and the port it sails to.
    /// `None`: no ship is taken, the way being a swim alone. The far end is
    /// a port, or a room of the open sea, where the anchor goes down and the
    /// journey ends.
    pub(super) sail: Option<(&'static Port, Bound)>,
    /// The place asked for, as typed: found again from the far pier.
    pub(super) what: String,
    /// Its title, to say.
    pub(super) named: String,
}

/// Why a journey stopped.
enum Halt {
    /// For this, still to be said.
    Because(String),
    /// For something its walk has said already.
    Said,
}

impl From<String> for Halt {
    fn from(why: String) -> Self {
        Self::Because(why)
    }
}

/// The room of the map the game numbers `uid`.
fn room_of(map: &Map, uid: i64) -> Option<RoomId> {
    map.ids_for_uid(Uid(uid)).first().copied()
}

/// A pier of `port`, as a room of the map.
fn a_pier(map: &Map, ocean: &Ocean, port: &Port) -> Option<RoomId> {
    let mut piers: Vec<i64> = ocean.piers_of(port).collect();
    piers.sort_unstable();
    piers.into_iter().find_map(|pier| room_of(map, pier))
}

/// The port the character's ship is docked at, as `SHIP INFO` last said it:
/// the first ship owned that names one the ocean knows.
fn docked_at(ocean: &'static Ocean, state: &GameState) -> Option<&'static Port> {
    state
        .ship
        .owned
        .values()
        .filter_map(|ship| ship.docked_at.as_deref())
        .find_map(|port| ocean.port_named(port))
}

/// The way to `what` by sea, for a character with no way there by land:
/// `None` when no port can be walked to from here, or the place can be
/// walked to from no other port.
fn passage(here: &Here, ocean: &'static Ocean, state: &GameState, what: &str) -> Option<Passage> {
    let steps = |from: RoomId, to: RoomId| {
        route::itinerary(&here.map, &here.walker, from, to).map(|legs| legs.len())
    };
    let named = |goal: RoomId| {
        let room = here.map.room(goal);
        room.and_then(|room| room.title.first().cloned())
            .unwrap_or_default()
    };
    // A swim alone, between two places of Sailor's Grief.
    if aboard(&state.room).is_none()
        && let Some(crossing) = swim::crossing(here, here.room, what)
    {
        return Some(Passage {
            sail: None,
            what: what.to_owned(),
            named: named(crossing.goal),
        });
    }
    // From the ship stood on, the port it lies in; else the port SHIP INFO
    // says the ship is docked at; else the nearest by land.
    let from = if aboard(&state.room).is_some() {
        match hydra_map::Navigator::default().fix(ocean, state) {
            hydra_map::Sailing::Docked { port: Some(port) }
            | hydra_map::Sailing::At { room: port, .. } => ocean.port_at(port),
            _ => ocean.port_of_pier_titled(&state.ship.berth.as_ref()?.pier),
        }?
    } else if let Some(port) = docked_at(ocean, state) {
        // No other port will do, so a dock that cannot be walked to is no
        // way: known before anything is spent or walked.
        if let Some(handler) = port.handler.and_then(|uid| room_of(&here.map, uid)) {
            steps(here.room, handler)?;
        }
        port
    } else {
        ocean
            .ports()
            .iter()
            .filter_map(|port| {
                let pier = a_pier(&here.map, ocean, port)?;
                Some((steps(here.room, pier)?, port))
            })
            .min_by_key(|(far, _)| *far)?
            .1
    };
    // A room of the open sea: sailed to from the port, and the anchor dropped.
    if let Some(bound) = ocean.bound(what).filter(|bound| !bound.port) {
        let sea = ocean.room(bound.uid).map_or("", |room| room.sea.as_str());
        let named = format!("{} ({sea})", bound.name);
        return Some(Passage {
            sail: Some((from, bound)),
            what: what.to_owned(),
            named,
        });
    }
    let (to, goal) = ocean
        .ports()
        .iter()
        .filter(|port| port.uid != from.uid)
        .filter_map(|port| {
            let pier = a_pier(&here.map, ocean, port)?;
            let Meant::Room(goal) =
                route::destination(&here.map, &here.walker, pier, what, &here.notes.targets)
            else {
                return None;
            };
            // Walked to from the pier, or swum to from it.
            let goal = match steps(pier, goal) {
                Some(_) => goal,
                None => swim::crossing(here, pier, what)?.goal,
            };
            let voyage = ocean.course(from.uid, port.uid)?.rooms.len();
            Some((voyage, port, goal))
        })
        .min_by_key(|(voyage, ..)| *voyage)
        .map(|(_, port, goal)| (port, goal))?;
    Some(Passage {
        sail: Some((
            from,
            Bound {
                uid: to.uid,
                name: to.name.clone(),
                port: true,
            },
        )),
        what: what.to_owned(),
        named: named(goal),
    })
}

/// Make the journey `passage` describes, in a task of its own, in the place
/// `claim` took: what is said of it as it sets out.
pub(super) fn set_out(
    handle: SessionHandle,
    roster_name: String,
    passage: Passage,
    mut claim: Claim,
) -> Result<super::Said, String> {
    let ocean = hydra_map::ocean().as_ref().map_err(Clone::clone)?;
    if claim.stopped() {
        return Ok(super::Said::Lines(vec![
            "Stopped before setting out.".to_owned(),
        ]));
    }
    let said = match &passage.sail {
        Some((_, to)) if !to.port => format!("To {}, by sea, to drop anchor there.", passage.named),
        Some((from, to)) => format!(
            "To {} by sea: from {} to {}, and on from there.",
            passage.named, from.name, to.name
        ),
        None => format!("To {}, by a swim.", passage.named),
    };
    claim.set_out();
    let (key, number, stop) = (claim.key.clone(), claim.number, claim.stop.clone());
    crate::commands::spawn(async move {
        let dir = crate::account::data_dir();
        let began = std::time::Instant::now();
        let halted = Box::pin(journey(
            &handle,
            &dir,
            &roster_name,
            ocean,
            &passage,
            (&stop, began),
        ))
        .await;
        let took = super::took_said(began.elapsed());
        if let Ok(mut walks) = walks().lock()
            && let Some(walking) = walks.get_mut(&key)
            && walking
                .under_way
                .as_ref()
                .is_some_and(|(at, _)| *at == number)
        {
            walking.under_way = None;
        }
        hydra_map::show_course(&roster_name, None);
        match halted {
            // The whole journey's time, said once at its end.
            Ok(()) => {
                let end = match &passage.sail {
                    Some((_, to)) if !to.port => "at anchor",
                    _ => "arrived",
                };
                handle.say(
                    Notice::line(NoticeKind::Info, format!("Travel: {end} in {took}.")).answering(),
                );
            }
            Err(Halt::Because(why)) => handle.say(
                Notice::line(NoticeKind::Error, format!("Travel: {why} (after {took})"))
                    .answering(),
            ),
            Err(_) => {}
        }
    });
    Ok(super::Said::Lines(vec![said]))
}

async fn journey(
    handle: &SessionHandle,
    dir: &Path,
    roster_name: &str,
    ocean: &'static Ocean,
    passage: &Passage,
    (stop, began): (&CancellationToken, std::time::Instant),
) -> Result<(), Halt> {
    if let Some((from, to)) = &passage.sail {
        Box::pin(fund(
            handle,
            dir,
            roster_name,
            ocean,
            passage,
            (stop, began),
        ))
        .await?;
        Box::pin(voyage(
            handle,
            dir,
            roster_name,
            ocean,
            (from, to),
            (stop, began),
        ))
        .await?;
        // At a room of the sea the journey ends, at anchor.
        if !to.port {
            return Ok(());
        }
    }
    Box::pin(onward(
        handle,
        dir,
        roster_name,
        (stop, began),
        &passage.what,
    ))
    .await
}

/// The way on to `what` from where the character stands: a walk; or, with
/// open water between, a swim and then a walk.
async fn onward(
    handle: &SessionHandle,
    dir: &Path,
    roster_name: &str,
    (stop, began): (&CancellationToken, std::time::Instant),
    what: &str,
) -> Result<(), Halt> {
    let none = || Halt::Because(format!("I know no way on to {what} from here."));
    let mut from = here(handle, dir, roster_name).await?;
    let goal = |from: &Here| {
        let meant = route::destination(
            &from.map,
            &from.walker,
            from.room,
            what,
            &from.notes.targets,
        );
        match meant {
            Meant::Room(goal) => Some(goal),
            _ => None,
        }
    };
    let walked_to = |from: &Here, goal: RoomId| {
        goal == from.room || route::itinerary(&from.map, &from.walker, from.room, goal).is_some()
    };
    if !goal(&from).is_some_and(|goal| walked_to(&from, goal)) {
        let crossing = swim::crossing(&from, from.room, what).ok_or_else(none)?;
        Box::pin(swim::cross(
            handle,
            dir,
            roster_name,
            (stop, began),
            &crossing,
        ))
        .await?;
        from = here(handle, dir, roster_name).await?;
    }
    let goal = goal(&from).ok_or_else(none)?;
    Box::pin(walk(handle, dir, roster_name, (stop, began), from, goal)).await
}

/// What a dock handler asks to launch a stored ship, when none has said.
const LAUNCH_FEE: u64 = 5_000;

/// How long an answer to `bank account` is waited for.
const ANSWER: Duration = Duration::from_secs(3);

/// What a journey by sea charges, and in words.
struct Charges {
    /// The whole of it.
    need: u64,
    /// Each part, for the player: `5000 to launch the sloop, 0 in tolls ...`.
    said: String,
}

/// The silver `path` charges, where `path` begins at `from`.
fn tolls(here: &Here, from: RoomId, to: RoomId) -> Option<u64> {
    let routes = here
        .map
        .routes(from, Target::Room(to), route::pricing(&here.walker));
    routes.path_to(to).map(|mut path| {
        path.insert(0, from);
        silver_for(&here.map, &path)
    })
}

/// What the journey will charge: the handler's fee when the ship is stored,
/// the tolls on the walk to the handler, and the tolls on from the far
/// pier. Pure: nothing is sent.
fn charges(
    here: &Here,
    state: &GameState,
    ocean: &'static Ocean,
    passage: &Passage,
    (from, to): (&'static Port, &Bound),
) -> Charges {
    let hull = state
        .ship
        .owned
        .keys()
        .next()
        .map_or_else(|| "ship".to_owned(), |hull| hull.to_lowercase());
    let fee = if state.ship.berth.is_some() {
        0
    } else {
        state.ship.launch.fee.map_or(LAUNCH_FEE, u64::from)
    };
    let there = from
        .handler
        .and_then(|uid| room_of(&here.map, uid))
        .and_then(|handler| tolls(here, here.room, handler))
        .unwrap_or(0);
    let on = ocean
        .port_at(to.uid)
        .and_then(|port| a_pier(&here.map, ocean, port))
        .and_then(|pier| {
            let Meant::Room(goal) = route::destination(
                &here.map,
                &here.walker,
                pier,
                &passage.what,
                &here.notes.targets,
            ) else {
                return None;
            };
            tolls(here, pier, goal)
        })
        .unwrap_or(0);
    Charges {
        need: fee + there + on,
        said: format!(
            "{fee} to launch the {hull}, {there} in tolls to the handler, {on} on from {}",
            to.name
        ),
    }
}

/// The nearest bank that holds `short` and can be reached on the `have` in
/// hand, by the listing the model holds; `Err` says what each bank holds
/// when none will do. Mist Harbor's counts, by the trinket, when the map
/// lets this character through.
fn bank_holding(
    here: &Here,
    state: &GameState,
    (have, short): (u64, u64),
) -> Result<RoomId, String> {
    let mut banks: Vec<(f64, RoomId, Option<u64>)> = here
        .map
        .rooms()
        .iter()
        .filter(|room| room.tags.iter().any(|tag| tag == "bank"))
        .filter_map(|room| {
            let routes = here.map.routes(
                here.room,
                Target::Room(room.id),
                route::pricing(&here.walker),
            );
            let seconds = routes.seconds_to(room.id)?;
            let mut path = routes.path_to(room.id)?;
            path.insert(0, here.room);
            (silver_for(&here.map, &path) <= have).then_some(())?;
            let held = room
                .location
                .as_deref()
                .and_then(|location| state.bank.local(location))
                .map(|balance| balance.silver);
            Some((seconds, room.id, held))
        })
        .collect();
    banks.sort_by(|(a, ..), (b, ..)| a.total_cmp(b));
    banks
        .iter()
        .find(|(_, _, held)| held.is_some_and(|held| held >= short))
        .map(|(_, bank, _)| *bank)
        .ok_or_else(|| {
            let held: Vec<String> = state
                .bank
                .balances()
                .iter()
                .map(|balance| format!("{} {}", balance.bank, balance.silver))
                .collect();
            if held.is_empty() {
                "the bank listing names no account".to_owned()
            } else {
                held.join(", ")
            }
        })
}

/// What the journey charges, before a step is taken ([`charges`]). Short
/// of it, the bank that holds the difference ([`bank_holding`]) is walked
/// to first and the difference withdrawn. No such bank, the journey halts
/// here, saying what it needs and what each bank holds.
async fn fund(
    handle: &SessionHandle,
    dir: &Path,
    roster_name: &str,
    ocean: &'static Ocean,
    passage: &Passage,
    (stop, began): (&CancellationToken, std::time::Instant),
) -> Result<(), Halt> {
    let Some((from, to)) = &passage.sail else {
        return Ok(());
    };
    let state = state_of(handle).await?;
    if aboard(&state.room).is_some() {
        return Ok(());
    }
    let here = here(handle, dir, roster_name).await?;
    let Charges { need, said } = charges(&here, &state, ocean, passage, (from, to));
    if need == 0 {
        return Ok(());
    }
    let say = |said: String| {
        handle.say(Notice::line(NoticeKind::Info, format!("Travel: {said}")).answering());
    };
    let Some(have) = wealth(handle, stop).await? else {
        say(format!(
            "this journey asks for {need} silver ({said}), and I could not tell how much you \
             carry, so I am going anyway."
        ));
        return Ok(());
    };
    let short = need.saturating_sub(have);
    if short == 0 {
        return Ok(());
    }
    let settings = crate::pages::travel_settings(dir, roster_name);
    if !settings.on(hydra_travel::settings::GET_SILVERS) {
        say(format!(
            "this journey asks for {need} silver ({said}) and you carry {have}. Fetch silver \
             from the bank is off, so I am going anyway."
        ));
        return Ok(());
    }
    if !state.bank.is_known() {
        send(handle, stop, "bank account").await?;
        until(handle, stop, ANSWER, |state| state.bank.is_known()).await?;
    }
    let state = state_of(handle).await?;
    let bank = bank_holding(&here, &state, (have, short)).map_err(|held| {
        Halt::Because(format!(
            "this journey asks for {need} silver ({said}) and you carry {have}. No bank I can \
             reach from here holds the {short} more: {held}."
        ))
    })?;
    let bank_title = here
        .map
        .room(bank)
        .and_then(|room| room.title.first().cloned())
        .unwrap_or_else(|| "the bank".to_owned());
    say(format!(
        "to {bank_title} first, for {short} silver: this journey asks for {need} ({said}) and \
         you carry {have}."
    ));
    Box::pin(walk(handle, dir, roster_name, (stop, began), here, bank)).await?;
    let room_title = state_of(handle).await?.room.title;
    send(
        handle,
        stop,
        &withdraw_command(room_title.as_deref(), short),
    )
    .await?;
    until(handle, stop, Duration::from_secs(2), |_| false).await?;
    if wealth(handle, stop).await?.is_some_and(|have| have < need) {
        return Err(Halt::Because(format!(
            "{bank_title} did not give me the {short} silver: the teller says the account has \
             not got that much."
        )));
    }
    Ok(())
}

/// The silver carried, as `wealth quiet` answers it; `None` when it did not.
async fn wealth(handle: &SessionHandle, stop: &CancellationToken) -> Result<Option<u64>, Halt> {
    send(handle, stop, "wealth quiet").await?;
    until(handle, stop, Duration::from_millis(1500), |_| false).await?;
    Ok(state_of(handle).await?.character.currency.silver)
}

/// To the ship at `from`, the voyage to `to`, and down its gangplank.
async fn voyage(
    handle: &SessionHandle,
    dir: &Path,
    roster_name: &str,
    ocean: &'static Ocean,
    (from, to): (&'static Port, &Bound),
    (stop, began): (&CancellationToken, std::time::Instant),
) -> Result<(), Halt> {
    let state = state_of(handle).await?;
    if aboard(&state.room).is_none() {
        Box::pin(to_the_ship(
            handle,
            dir,
            roster_name,
            ocean,
            from,
            (stop, began),
        ))
        .await?;
    }
    let teller = handle.clone();
    let sailed = hydra_travel::sail::sail(
        handle,
        stop,
        ocean,
        to.uid,
        Helm::Hydra {
            wind: crate::pages::travel_settings(dir, roster_name)
                .on(hydra_travel::settings::CALL_WIND),
        },
        |rooms| {
            hydra_map::show_course(
                roster_name,
                rooms.map(|rooms| hydra_map::ShownCourse {
                    rooms: rooms.to_vec(),
                    port: to.name.clone(),
                }),
            );
        },
        |said| {
            teller.say(Notice::line(NoticeKind::Info, format!("Sailing: {said}")).answering());
        },
    )
    .await;
    match sailed {
        Sailed::Arrived if !to.port => {
            handle.say(
                Notice::line(
                    NoticeKind::Info,
                    format!(
                        "Travel: at {}, and the anchor is down. The wheel is yours.",
                        to.name
                    ),
                )
                .answering(),
            );
            return Ok(());
        }
        Sailed::Arrived => {
            if let Some(deck) = aboard(&state_of(handle).await?.room) {
                remember_port(dir, roster_name, &deck.hull, &to.name);
            }
        }
        Sailed::Stopped => return Err(Halt::Because("stopped. The wheel is yours.".to_owned())),
        Sailed::Lost => {
            return Err(Halt::Because(
                "stopped, because the connection went away.".to_owned(),
            ));
        }
        Sailed::Halted(why) => return Err(Halt::Because(format!("{why} The wheel is yours."))),
    }
    // Down the gangplank, and on by land from wherever that is.
    send(handle, stop, "go gangplank").await?;
    let ashore = until(handle, stop, Duration::from_secs(8), |state| {
        state.room.title.is_some() && aboard(&state.room).is_none()
    })
    .await?;
    if !ashore {
        return Err(Halt::Because(format!(
            "in port at {}, and I could not get ashore.",
            to.name
        )));
    }
    Ok(())
}

/// What a dock handler answered, asked for the ship.
enum Asked {
    /// The pier it is at: put there now, or out already.
    Pier(String),
    /// The character has not the fee with it.
    Refused,
    /// Nothing Hydra knows.
    Nothing,
}

/// The nouns a port's dock NPC goes by: Solhaven's `dock handler`,
/// Icemule's `gaunt dock master`.
const DOCK_NOUNS: [&str; 3] = ["handler", "master", "warden"];

/// The dock NPC in the room, by exist id, so the ask reaches it whatever
/// the port calls it: a dock handler, a dock master, or Sailor's Grief's
/// warden, who has no dock in his name; `None` when none is in sight.
fn dock_npc(state: &GameState) -> Option<String> {
    // Among the creatures, where the room puts a bold NPC, and the objects,
    // where it puts a plain one: ports differ.
    state
        .room
        .creatures
        .iter()
        .chain(state.room.objects.iter())
        .find(|thing| {
            DOCK_NOUNS.contains(&thing.noun.as_str())
                && (thing.text.contains("dock") || thing.noun == "warden")
        })
        .map(|thing| format!("#{}", thing.id))
}

/// Ask the dock NPC here for the ship, twice: the first is answered with
/// the fee, the second pays it. A ship out already is named at the first.
/// The NPC is asked by exist id, once the room has shown it.
async fn ask(handle: &SessionHandle, stop: &CancellationToken, hull: &str) -> Result<Asked, Halt> {
    until(handle, stop, Duration::from_secs(4), |state| {
        dock_npc(state).is_some()
    })
    .await?;
    let state = state_of(handle).await?;
    let Some(npc) = dock_npc(&state) else {
        return Err(Halt::Because(
            "I see no dock handler here to ask for your ship.".to_owned(),
        ));
    };
    let ask = format!("ask {npc} about retrieve {hull}");
    let before = state.ship.launch;
    send(handle, stop, &ask).await?;
    // The second goes the moment the first is answered.
    until(handle, stop, Duration::from_secs(4), |state| {
        state.ship.launch != before
    })
    .await?;
    if state_of(handle).await?.ship.launch.piers == before.piers {
        send(handle, stop, &ask).await?;
        until(handle, stop, Duration::from_secs(4), |state| {
            let launch = state.ship.launch;
            launch.piers != before.piers || launch.refusals != before.refusals
        })
        .await?;
    }
    let state = state_of(handle).await?;
    Ok(if state.ship.launch.piers != before.piers {
        state
            .ship
            .berth
            .map_or(Asked::Nothing, |berth| Asked::Pier(berth.pier))
    } else if state.ship.launch.refusals != before.refusals {
        Asked::Refused
    } else {
        Asked::Nothing
    })
}

/// How long the ship put at a pier is waited for, and how often the pier
/// is walked again meanwhile: the handler has it there "momentarily".
const ARRIVES_WITHIN: Duration = Duration::from_secs(45);
const PIER_AGAIN: Duration = Duration::from_secs(5);

/// Whether the room `state` shows holds the character's ship `info`, and
/// not another's of the same hull.
fn own_ship_here(state: &GameState, info: &hydra_model::state::ship::reports::ShipInfo) -> bool {
    state
        .room
        .objects
        .iter()
        .any(|thing| SHIPS.contains(&thing.noun.as_str()) && info.is_mine(&thing.text))
}

/// To the ship: to the port's dock handler, who is asked for it and names
/// its pier, whether it puts the ship there or it is out already; to the
/// bank and back for the fee when the character has not got it; and along
/// the pier until the character's own ship is in sight -- known by its
/// hull and its look, since another's of the same hull may lie there too
/// -- walked again while the ship put there is still on its way.
async fn to_the_ship(
    handle: &SessionHandle,
    dir: &Path,
    roster_name: &str,
    ocean: &'static Ocean,
    port: &'static Port,
    (stop, began): (&CancellationToken, std::time::Instant),
) -> Result<(), Halt> {
    let hull = hull_owned(handle, stop).await?;
    let from = here(handle, dir, roster_name).await?;
    let Some(handler) = port.handler.and_then(|uid| room_of(&from.map, uid)) else {
        return Err(Halt::Because(format!(
            "I do not know where {}'s dock handler is.",
            port.name
        )));
    };
    let say = |said: String| {
        handle.say(Notice::line(NoticeKind::Info, format!("Travel: {said}")).answering());
    };
    say(format!("to {}'s dock handler, for the {hull}.", port.name));
    Box::pin(walk(handle, dir, roster_name, (stop, began), from, handler)).await?;
    let mut asked = ask(handle, stop, &hull).await?;
    if matches!(asked, Asked::Refused) {
        let Some(fee) = state_of(handle).await?.ship.launch.fee else {
            return Err(Halt::Because(format!(
                "the dock handler wants a fee to launch your {hull}, and you have not got it."
            )));
        };
        say(format!(
            "to the bank, for the {fee} silvers the handler wants."
        ));
        let from = here(handle, dir, roster_name).await?;
        let Meant::Room(bank) = route::destination(
            &from.map,
            &from.walker,
            from.room,
            "bank",
            &from.notes.targets,
        ) else {
            return Err(Halt::Because(format!(
                "the dock handler wants {fee} silvers to launch your {hull}, and I know no bank \
                 to walk to for it."
            )));
        };
        Box::pin(walk(handle, dir, roster_name, (stop, began), from, bank)).await?;
        send(handle, stop, &format!("withdraw {fee} silver")).await?;
        until(handle, stop, Duration::from_secs(2), |_| false).await?;
        let from = here(handle, dir, roster_name).await?;
        Box::pin(walk(handle, dir, roster_name, (stop, began), from, handler)).await?;
        asked = ask(handle, stop, &hull).await?;
    }
    let pier = match asked {
        Asked::Pier(pier) => {
            remember_port(dir, roster_name, &hull, &port.name);
            pier
        }
        Asked::Refused => {
            return Err(Halt::Because(format!(
                "the dock handler still will not launch your {hull}: the bank did not give me \
                 the fee."
            )));
        }
        Asked::Nothing => {
            return Err(Halt::Because(
                "the dock handler named no pier for your ship.".to_owned(),
            ));
        }
    };
    let info = ship_known(handle, stop, &hull).await?;
    // A pier is several rooms: the ship is in one, once it is there.
    let by = tokio::time::Instant::now() + ARRIVES_WITHIN;
    loop {
        for room in ocean.piers_titled(&pier) {
            let from = here(handle, dir, roster_name).await?;
            let Some(room) = room_of(&from.map, room) else {
                continue;
            };
            Box::pin(walk(handle, dir, roster_name, (stop, began), from, room)).await?;
            if own_ship_here(&state_of(handle).await?, &info) {
                return Ok(());
            }
        }
        if tokio::time::Instant::now() >= by {
            break;
        }
        say(format!("your {hull} is not at {pier} yet: looking again."));
        until(handle, stop, PIER_AGAIN, |_| false).await?;
    }
    Err(Halt::Because(format!(
        "I could not find your {hull} at {pier}."
    )))
}

/// The character's `hull` as SHIP INFO describes it, asked of the game
/// when its look has not been told: by it the ship is known among others
/// of its hull.
async fn ship_known(
    handle: &SessionHandle,
    stop: &CancellationToken,
    hull: &str,
) -> Result<hydra_model::state::ship::reports::ShipInfo, Halt> {
    let known = |state: &GameState| {
        state
            .ship
            .owned
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(hull))
            .map(|(_, info)| info.clone())
    };
    let told = |state: &GameState| known(state).filter(|info| !info.fields.is_empty());
    if let Some(info) = told(&state_of(handle).await?) {
        return Ok(info);
    }
    send_quietly(handle, stop, &format!("ship info {hull}")).await?;
    until(handle, stop, Duration::from_secs(3), |state| {
        told(state).is_some()
    })
    .await?;
    let state = state_of(handle).await?;
    Ok(told(&state).or_else(|| known(&state)).unwrap_or_default())
}

/// The hull the character owns, in the word a dock handler takes: asked of
/// the game when nothing has said.
async fn hull_owned(handle: &SessionHandle, stop: &CancellationToken) -> Result<String, Halt> {
    let owned = |state: &GameState| {
        state
            .ship
            .owned
            .keys()
            .next()
            .map(|hull| hull.to_lowercase())
    };
    if let Some(hull) = owned(&state_of(handle).await?) {
        return Ok(hull);
    }
    send_quietly(handle, stop, "ship info").await?;
    until(handle, stop, Duration::from_secs(3), |state| {
        !state.ship.owned.is_empty()
    })
    .await?;
    owned(&state_of(handle).await?).ok_or_else(|| {
        Halt::Because("SHIP INFO names no ship of yours, so I have none to sail.".to_owned())
    })
}

/// Walk from `from` to `goal`, the walk saying for itself how it ended.
async fn walk(
    handle: &SessionHandle,
    dir: &Path,
    roster_name: &str,
    (stop, began): (&CancellationToken, std::time::Instant),
    from: Here,
    goal: RoomId,
) -> Result<(), Halt> {
    if from.room == goal {
        return Ok(());
    }
    let (instance, name) = crate::pages::who(roster_name)?;
    let setting = Setting {
        settings: crate::pages::travel_settings(dir, roster_name),
        memories: from.notes.memories.clone(),
        last_room: Some(from.room.0),
        targets: from.notes.targets.clone(),
        into: None,
        instability_at: None,
        instabilities: file::instabilities(dir, instance).unwrap_or_default(),
        now: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs()),
    };
    let map = Arc::clone(&from.map);
    let walked = drive::walk(
        handle,
        &map,
        goal,
        setting,
        stop,
        |route| {
            hydra_map::show_route(
                roster_name,
                Some(hydra_map::ShownRoute {
                    rooms: route.to_vec(),
                }),
            );
        },
        |memories| {
            let _ = file::save_memories(dir, instance, name, memories);
        },
    )
    .await;
    ended(handle, roster_name, &walked, true, Some(began));
    if walked.ended == Ended::Arrived {
        Ok(())
    } else {
        Err(Halt::Said)
    }
}

/// The character's model, now.
async fn state_of(handle: &SessionHandle) -> Result<GameState, Halt> {
    handle
        .snapshot()
        .await
        .map(|snapshot| snapshot.state)
        .ok_or_else(|| Halt::Because("the character is not running.".to_owned()))
}

/// Send `line`, unless the journey is stopped.
async fn send(handle: &SessionHandle, stop: &CancellationToken, line: &str) -> Result<(), Halt> {
    if stop.is_cancelled() {
        return Err(Halt::Because("stopped.".to_owned()));
    }
    if handle.write(line, Origin::Travel).await {
        Ok(())
    } else {
        Err(Halt::Because(
            "stopped, because the connection went away.".to_owned(),
        ))
    }
}

/// Ask the game `line` quietly, its answer kept out of the story: a
/// question travel asks for itself.
async fn send_quietly(
    handle: &SessionHandle,
    stop: &CancellationToken,
    line: &str,
) -> Result<(), Halt> {
    if stop.is_cancelled() {
        return Err(Halt::Because("stopped.".to_owned()));
    }
    if handle.write_quietly(line, Origin::Travel).await {
        Ok(())
    } else {
        Err(Halt::Because(
            "stopped, because the connection went away.".to_owned(),
        ))
    }
}

/// Wait until the model says `seen`, or `most` has gone by: whether it did.
async fn until(
    handle: &SessionHandle,
    stop: &CancellationToken,
    most: Duration,
    seen: impl Fn(&GameState) -> bool,
) -> Result<bool, Halt> {
    let by = tokio::time::Instant::now() + most;
    loop {
        if seen(&state_of(handle).await?) {
            return Ok(true);
        }
        if tokio::time::Instant::now() >= by {
            return Ok(false);
        }
        tokio::select! {
            () = stop.cancelled() => return Err(Halt::Because("stopped.".to_owned())),
            () = tokio::time::sleep(Duration::from_millis(250)) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The port sailed from is the one SHIP INFO says the ship is docked at,
    /// and none when nothing has said.
    #[test]
    fn the_ship_sails_from_where_ship_info_says_it_lies() {
        let ocean = hydra_map::ocean().as_ref().expect("the ocean built in");
        let mut state = GameState::default();
        assert!(docked_at(ocean, &state).is_none());
        state.ship.owned.insert(
            "SLOOP".to_owned(),
            hydra_model::state::ship::reports::ShipInfo {
                docked_at: Some("Solhaven".to_owned()),
                ..Default::default()
            },
        );
        assert_eq!(
            docked_at(ocean, &state).map(|port| port.name.as_str()),
            Some("Solhaven")
        );
    }

    /// The berth the game last gave the ship is the later word than SHIP
    /// INFO's: a dock handler's pier at Kraken's Fall puts the ship there,
    /// though SHIP INFO said Solhaven, and the sea's own word for the port
    /// does the same. The ship is the one owned, or the hull stood on.
    #[test]
    fn the_berth_the_game_last_gave_overrides_where_ship_info_said_it_lies() {
        let ocean = hydra_map::ocean().as_ref().expect("the ocean built in");
        let mut state = GameState::default();
        state.ship.owned.insert(
            "SLOOP".to_owned(),
            hydra_model::state::ship::reports::ShipInfo {
                hull: "SLOOP".to_owned(),
                docked_at: Some("Solhaven".to_owned()),
                ..Default::default()
            },
        );
        berth_known(ocean, &mut state);
        assert_eq!(
            docked_at(ocean, &state).map(|port| port.name.as_str()),
            Some("Solhaven"),
            "no berth: SHIP INFO's word stands"
        );
        state.ship.berth = Some(hydra_model::state::ship::Berth {
            port: None,
            pier: "Kraken's Fall, Fourth Pier".to_owned(),
            as_of: 0,
        });
        berth_known(ocean, &mut state);
        assert_eq!(
            docked_at(ocean, &state).map(|port| port.name.as_str()),
            Some("Kraken's Fall"),
            "the pier a handler named"
        );
        assert_eq!(ships_of(&state).keys().collect::<Vec<_>>(), ["SLOOP"]);
        state.ship.berth = Some(hydra_model::state::ship::Berth {
            port: Some("diverse".to_owned()),
            pier: "North 'Haven Quay, Green Pier".to_owned(),
            as_of: 3,
        });
        berth_known(ocean, &mut state);
        assert_eq!(
            docked_at(ocean, &state).map(|port| port.name.as_str()),
            Some("Solhaven"),
            "the port as the sea describes it"
        );
        // Two ships owned and none stood on: whose berth it is, nothing says.
        state.ship.owned.insert(
            "BRIGANTINE".to_owned(),
            hydra_model::state::ship::reports::ShipInfo {
                hull: "BRIGANTINE".to_owned(),
                docked_at: Some("Teras Isle".to_owned()),
                ..Default::default()
            },
        );
        state.ship.berth = Some(hydra_model::state::ship::Berth {
            port: None,
            pier: "Kraken's Fall, Fourth Pier".to_owned(),
            as_of: 4,
        });
        berth_known(ocean, &mut state);
        assert_eq!(
            state.ship.owned["SLOOP"].docked_at.as_deref(),
            Some("Solhaven")
        );
        // Stood on the brigantine: its berth.
        state.room.title = Some("Brigantine, Main Deck".to_owned());
        berth_known(ocean, &mut state);
        assert_eq!(
            state.ship.owned["BRIGANTINE"].docked_at.as_deref(),
            Some("Kraken's Fall")
        );
        assert_eq!(
            state.ship.owned["SLOOP"].docked_at.as_deref(),
            Some("Solhaven")
        );
    }

    /// The port a ship is put at or comes in to is written to the travel
    /// file at once, under the hull as the file already names it.
    #[test]
    fn the_port_the_ship_came_to_is_remembered_at_once() {
        let dir = std::env::temp_dir().join(format!("hydra-sea-remember-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a test folder");
        let (instance, name) = crate::pages::who("GS3:Nerten").expect("a roster name");
        let ships = |dir: &Path| file::load(dir, instance, name).expect("loads").ships;
        remember_port(&dir, "GS3:Nerten", "sloop", "Kraken's Fall");
        assert_eq!(
            ships(&dir),
            std::collections::BTreeMap::from([("sloop".to_owned(), "Kraken's Fall".to_owned())])
        );
        file::save_ships(
            &dir,
            instance,
            name,
            &std::collections::BTreeMap::from([("SLOOP".to_owned(), "Solhaven".to_owned())]),
        )
        .expect("saved");
        remember_port(&dir, "GS3:Nerten", "sloop", "Kraken's Fall");
        assert_eq!(
            ships(&dir),
            std::collections::BTreeMap::from([("SLOOP".to_owned(), "Kraken's Fall".to_owned())]),
            "the hull as the file names it"
        );
        remember_port(&dir, "not a roster name", "sloop", "Teras Isle");
        assert_eq!(
            ships(&dir).len(),
            1,
            "a name not of the roster writes nothing"
        );
    }

    /// The ship in the room is the character's by its hull and its look:
    /// another's sloop at the same pier is not.
    #[test]
    fn the_own_ship_is_known_by_its_look_among_others_of_its_hull() {
        let item = |id: &str, noun: &str, text: &str| hydra_model::state::room::RoomItem {
            id: id.to_owned(),
            noun: noun.to_owned(),
            text: text.to_owned(),
            before: None,
            after: None,
            status: None,
        };
        let mut info = hydra_model::state::ship::reports::ShipInfo {
            hull: "Sloop".to_owned(),
            ..Default::default()
        };
        for (label, value) in [
            ("Hull Color", "shadowy black"),
            ("Hull Material", "mistwood"),
        ] {
            info.fields.push(hydra_model::state::ship::reports::Field {
                section: "Customization".to_owned(),
                label: label.to_owned(),
                value: value.to_owned(),
            });
        }
        let mut state = GameState::default();
        state.room.objects = vec![
            item("2", "gangplank", "slender gangplank"),
            item("1", "sloop", "sloop"),
        ];
        assert!(!own_ship_here(&state, &info), "another's plain sloop");
        state.room.objects = vec![item(
            "3",
            "sloop",
            "shadowy black mistwood sloop flying an obsidian cendal flag",
        )];
        assert!(own_ship_here(&state, &info));
        let plain = hydra_model::state::ship::reports::ShipInfo {
            hull: "Sloop".to_owned(),
            ..Default::default()
        };
        state.room.objects = vec![item("1", "sloop", "sloop")];
        assert!(
            own_ship_here(&state, &plain),
            "a plain ship is named by its hull alone"
        );
    }

    /// The dock NPC is asked by exist id, whatever noun the port gives it.
    #[test]
    fn the_dock_npc_is_found_by_either_noun_and_asked_by_id() {
        let mut state = GameState::default();
        assert_eq!(dock_npc(&state), None);
        let item = |id: &str, noun: &str, text: &str| hydra_model::state::room::RoomItem {
            id: id.to_owned(),
            noun: noun.to_owned(),
            text: text.to_owned(),
            before: None,
            after: None,
            status: None,
        };
        state.room.objects = vec![
            item("-24641", "board", "large board"),
            item("-482309", "master", "gaunt dock master"),
        ];
        assert_eq!(dock_npc(&state).as_deref(), Some("#-482309"));
        state.room.objects = vec![item("-482307", "handler", "dock handler")];
        assert_eq!(dock_npc(&state).as_deref(), Some("#-482307"));
        // Solhaven's is bold: a creature to the room, not an object.
        state.room.objects = vec![item("-482304", "board", "large board")];
        state.room.creatures = vec![item("-482307", "handler", "dock handler")];
        assert_eq!(dock_npc(&state).as_deref(), Some("#-482307"));
        state.room.creatures.clear();
        state.room.objects = vec![item("12", "master", "harbor master's ledger")];
        assert_eq!(dock_npc(&state), None);
        // Sailor's Grief's warden has no dock in his name.
        state.room.creatures = vec![item("-9152", "warden", "scruff-faced half-elven warden")];
        assert_eq!(dock_npc(&state).as_deref(), Some("#-9152"));
    }

    /// The bank walked to is the nearest that holds the shortfall and can be
    /// reached on the silver in hand: a nearer one that holds too little is
    /// passed over, one behind a toll the purse cannot pay is out of reach,
    /// and with none the listing is said back.
    #[test]
    fn the_bank_chosen_holds_the_shortfall_and_is_within_reach() {
        let rooms: Vec<hydra_travel::Room> = serde_json::from_str(
            r#"[{"id":1,"location":"Icemule Trace",
                 "exits":[{"to":2,"kind":"cardinal","cmd":"north","cost":1},
                          {"to":3,"kind":"cardinal","cmd":"east","cost":5},
                          {"to":4,"kind":"cardinal","cmd":"south","cost":2}],
                 "tags":["silver-cost:4:900"]},
                {"id":2,"location":"Icemule Trace","tags":["bank"],"title":["[Icemule Trace, Bank]"]},
                {"id":3,"location":"the Isle of Four Winds","tags":["bank"],"title":["[Four Winds Bank]"]},
                {"id":4,"location":"the free port of Solhaven","tags":["bank"],"title":["[Bank of Vornavis, Solhaven]"]}]"#,
        )
        .expect("rooms");
        let here = Here {
            map: Arc::new(Map::from_rooms(rooms).expect("a map")),
            walker: hydra_travel::Walker::default(),
            notes: file::Notes::default(),
            room: RoomId(1),
        };
        let mut parser = hydra_protocol::Parser::new();
        let mut state = GameState::default();
        for line in [
            "You currently have the following amounts on deposit:",
            "             Icemule Trace Bank: 3,000",
            "      Vornavis Bank of Solhaven: 10,627,060",
            "                Four Winds Bank: 425,802,149",
            "                          Total: 436,432,209",
            "<prompt time=\"1\">&gt;</prompt>",
        ] {
            for frame in parser.parse_line(line) {
                state.apply(&frame);
            }
        }
        assert!(state.bank.is_known());
        // 3,000 is enough: the nearest bank.
        assert_eq!(bank_holding(&here, &state, (100, 2_000)), Ok(RoomId(2)));
        // Icemule holds too little; Solhaven's toll is past the purse: Four Winds.
        assert_eq!(bank_holding(&here, &state, (100, 5_000)), Ok(RoomId(3)));
        // With the toll paid, Solhaven is nearer than Four Winds.
        assert_eq!(bank_holding(&here, &state, (900, 5_000)), Ok(RoomId(4)));
        let none = bank_holding(&here, &state, (0, 999_999_999)).expect_err("no bank");
        assert!(none.contains("Icemule Trace Bank 3000"), "{none}");
        assert!(none.contains("Four Winds Bank 425802149"), "{none}");
        let unknown = GameState::default();
        assert_eq!(
            bank_holding(&here, &unknown, (100, 1)),
            Err("the bank listing names no account".to_owned())
        );
    }
}
