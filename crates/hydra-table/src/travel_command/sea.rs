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
use hydra_travel::{Map, RoomId, Uid, file};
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
            "{none} Your own ship could take you, from {} to {}: turn on \"Use your own ship\" \n             on the Travel page.",
            from.name, to.name
        )])),
        Some(_) | None => Err(super::Said::Lines(vec![none])),
    }
}

/// What finds the way by sea for a walk with none by land, as the
/// character is now: asked with where it is, what it asked for, and what to
/// say when the sea is no way either.
pub(super) async fn asker(
    handle: &SessionHandle,
    dir: &Path,
    roster_name: &str,
) -> impl Fn(&Here, &str, String) -> Result<super::Way, super::Said> + Send + 'static {
    let ocean = hydra_map::ocean().as_ref().ok();
    let state = handle.snapshot().await.map(|snapshot| snapshot.state);
    let own_ship = crate::pages::travel_settings(dir, roster_name).on(OWN_SHIP);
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
    // From the ship stood on, the port it lies in; else the nearest by land.
    let from = if aboard(&state.room).is_some() {
        match hydra_map::Navigator::default().fix(ocean, state) {
            hydra_map::Sailing::Docked { port: Some(port) }
            | hydra_map::Sailing::At { room: port, .. } => ocean.port_at(port),
            _ => ocean.port_of_pier_titled(&state.ship.berth.as_ref()?.pier),
        }?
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
        let halted = Box::pin(journey(&handle, &dir, &roster_name, ocean, &passage, &stop)).await;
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
        if let Err(Halt::Because(why)) = halted {
            handle.say(Notice::line(NoticeKind::Error, format!("Travel: {why}")).answering());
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
    stop: &CancellationToken,
) -> Result<(), Halt> {
    if let Some((from, to)) = &passage.sail {
        Box::pin(voyage(handle, dir, roster_name, ocean, (from, to), stop)).await?;
        // At a room of the sea the journey ends, at anchor.
        if !to.port {
            return Ok(());
        }
    }
    Box::pin(onward(handle, dir, roster_name, stop, &passage.what)).await
}

/// The way on to `what` from where the character stands: a walk; or, with
/// open water between, a swim and then a walk.
async fn onward(
    handle: &SessionHandle,
    dir: &Path,
    roster_name: &str,
    stop: &CancellationToken,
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
        Box::pin(swim::cross(handle, dir, roster_name, stop, &crossing)).await?;
        from = here(handle, dir, roster_name).await?;
    }
    let goal = goal(&from).ok_or_else(none)?;
    Box::pin(walk(handle, dir, roster_name, stop, from, goal)).await
}

/// To the ship at `from`, the voyage to `to`, and down its gangplank.
async fn voyage(
    handle: &SessionHandle,
    dir: &Path,
    roster_name: &str,
    ocean: &'static Ocean,
    (from, to): (&'static Port, &Bound),
    stop: &CancellationToken,
) -> Result<(), Halt> {
    let state = state_of(handle).await?;
    if aboard(&state.room).is_none() {
        Box::pin(to_the_ship(handle, dir, roster_name, ocean, from, stop)).await?;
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
        Sailed::Arrived => {}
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

/// Ask the dock handler here for the ship, twice: the first is answered
/// with the fee, the second pays it. A ship out already is named at the
/// first.
async fn ask(handle: &SessionHandle, stop: &CancellationToken, hull: &str) -> Result<Asked, Halt> {
    let ask = format!("ask handler about retrieve {hull}");
    let before = state_of(handle).await?.ship.launch;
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

/// To the ship: to the port's dock handler, who is asked for it and names
/// its pier, whether it puts the ship there or it is out already; to the
/// bank and back for the fee when the character has not got it; and along
/// the pier until the ship is in sight.
async fn to_the_ship(
    handle: &SessionHandle,
    dir: &Path,
    roster_name: &str,
    ocean: &'static Ocean,
    port: &'static Port,
    stop: &CancellationToken,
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
    Box::pin(walk(handle, dir, roster_name, stop, from, handler)).await?;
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
        Box::pin(walk(handle, dir, roster_name, stop, from, bank)).await?;
        send(handle, stop, &format!("withdraw {fee} silver")).await?;
        until(handle, stop, Duration::from_secs(2), |_| false).await?;
        let from = here(handle, dir, roster_name).await?;
        Box::pin(walk(handle, dir, roster_name, stop, from, handler)).await?;
        asked = ask(handle, stop, &hull).await?;
    }
    let pier = match asked {
        Asked::Pier(pier) => pier,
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
    // A pier is several rooms: the ship is in one.
    for room in ocean.piers_titled(&pier) {
        let from = here(handle, dir, roster_name).await?;
        let Some(room) = room_of(&from.map, room) else {
            continue;
        };
        Box::pin(walk(handle, dir, roster_name, stop, from, room)).await?;
        let state = state_of(handle).await?;
        if state
            .room
            .objects
            .iter()
            .any(|thing| SHIPS.contains(&thing.noun.as_str()))
        {
            return Ok(());
        }
    }
    Err(Halt::Because(format!(
        "I could not find your ship at {pier}."
    )))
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
    send(handle, stop, "ship info").await?;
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
    stop: &CancellationToken,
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
    ended(handle, roster_name, &walked, true);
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
