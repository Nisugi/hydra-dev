//! `.go2` and `.route2`: travel on Hydra's command line
//! (`hydra_travel::command`).
//!
//! `.go2 <place>` walks there (`hydra_travel::walk`), one walk a character:
//! another `.go2` stops the first and sets out, and `.go2 stop` and `.stop`
//! stop it. `.route2` says the route, priced for this character as it is
//! now, and sends nothing; `.go2 targets`, `list`, `save` and `delete` list
//! the places there are and keep the player's own; `.go2 coverage` says how
//! much of the map Hydra walks yet. A route is drawn on the character's
//! minimap (`hydra_map::show_route`): a walk's as it goes, a `.route2`'s
//! until `.route2 clear` or the next. The minimap asks with these words too:
//! `.route2 <room> --brief` for a click on a room, `.go2 <room>` for one on
//! the goal.
//!
//! `to <character>`, for `.go2` and `.route2`, is the room another
//! character running here stands in, as it is when asked: the walk goes
//! there, and does not follow it on.
//!
//! `.sail <port>` makes the character's ship ready, puts to sea and sails
//! it there (`hydra_travel::sail`), in the walk's place, and so does `.go2
//! <port>` typed aboard a ship. `.sail route <port>` sends nothing: it
//! keeps the course on the chart (`hydra_map::show_course`) while the
//! player sails, as `.route2` does a walk's.
//!
//! A `.go2` to a place no way by land reaches goes by the character's ship
//! ([`sea`]): a walk to it, the voyage, and a walk on.
//!
//! `.portal` is for a way out that is no compass direction -- a door, a
//! gate, a stair: `go gate`, or a crossing Hydra walks itself. Alone, with
//! one such way, it takes it; with several, it lists them numbered, and
//! `.portal <n>` or `.portal <word>` takes one. Where the map does not know
//! the room, the things in it that are ways through by their nouns
//! (`hydra_map::PORTAL_NOUNS`) are the ways: `go door`.
//!
//! The map is the one the minimaps share (`hydra_map::shared`), loaded the
//! first time anyone asks. Each answer reads the character afresh: its
//! model from the session, its Travel page, and the travel file.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use hydra_session::claimant::Claimed;
use hydra_session::{Notice, NoticeKind, SessionHandle};
use hydra_travel::command::{Command, HELP, parse};
use hydra_travel::file::{self, Notes, Whose};
use hydra_travel::route::{self, Meant};
use hydra_travel::sail::{Helm, Sailed};
use hydra_travel::walk::Why;
use hydra_travel::walk::drive::{self, Ended, Setting, Walked};
use hydra_travel::walk::instability::{self, Into};
use hydra_travel::{Map, RoomId, Uid, Walker, facts};

mod sea;

use crate::relay::Characters;
use tokio_util::sync::CancellationToken;

/// The most rooms a target's words are listed as fitting.
const SEVERAL_SHOWN: usize = 20;

/// `.go2` and `.route2` on the command line of the character the roster
/// calls `roster_name` (`GAME:Name`), answering on `handle`.
/// `.go2 to` finds the others among `characters`.
pub(crate) fn family(
    handle: SessionHandle,
    roster_name: String,
    characters: Characters,
) -> crate::commands::Handler {
    Arc::new(move |line: &str, _| {
        let asked = parse(line)?;
        let (handle, roster_name) = (handle.clone(), roster_name.clone());
        let characters = Arc::clone(&characters);
        crate::commands::spawn(async move {
            let said = match asked {
                Ok(command) => answer(&handle, &roster_name, &characters, command).await,
                Err(why) => Err(why),
            };
            let notice = match said {
                Ok(Said::Lines(lines)) => Notice::prose(NoticeKind::Info, lines),
                Ok(Said::Table(lines)) => crate::commands::table_or_help(lines, HELP),
                Err(why) => Notice::line(NoticeKind::Error, format!("Travel: {why}")),
            };
            handle.say(notice.answering());
        });
        Some(Claimed::Done)
    })
}

/// An answer: prose, or a table whose columns matter.
enum Said {
    Lines(Vec<String>),
    Table(Vec<String>),
}

/// What the character is, for one answer: where it stands, its walker and
/// its notes, on the shared map.
struct Here {
    map: Arc<Map>,
    walker: Walker,
    notes: Notes,
    room: RoomId,
}

/// `command`, answered for `roster_name`.
async fn answer(
    handle: &SessionHandle,
    roster_name: &str,
    characters: &Characters,
    command: Command,
) -> Result<Said, String> {
    let dir = crate::account::data_dir();
    let (instance, name) = crate::pages::who(roster_name)?;
    match command {
        Command::Help => Ok(Said::Table(
            HELP.iter().map(|&line| line.to_owned()).collect(),
        )),
        Command::Stop => Ok(Said::Lines(vec![if stop_walk(roster_name) {
            "Stopped walking.".to_owned()
        } else {
            "Nothing is walking.".to_owned()
        }])),
        Command::Sail { port, route } => sail(handle, &dir, roster_name, &port, route).await,
        Command::Coverage => {
            let map = map().await?;
            blocking(move || Said::Table(hydra_travel::coverage::report(&map))).await
        }
        Command::List => {
            let notes = notes(&dir, instance, name)?;
            Ok(Said::Table(listed(&notes)))
        }
        Command::Forget {
            name: target,
            global,
        } => forgotten(&dir, (instance, name), &target, global),
        Command::Save {
            name: target,
            rooms,
            global,
        } => {
            let here = here(handle, &dir, roster_name).await;
            let map = map().await?;
            let rooms = rooms_meant(&map, &rooms, here.as_ref().ok().map(|here| here.room))?;
            let whose = if global {
                Whose::Everyone
            } else {
                Whose::Own(instance, name)
            };
            file::save_target(&dir, whose, &target, &rooms).map_err(|why| why.to_string())?;
            let whose = if global {
                "every character"
            } else {
                "this character"
            };
            Ok(Said::Lines(vec![format!(
                "{target} means {rooms:?}, for {whose}."
            )]))
        }
        Command::Places => {
            let here = here(handle, &dir, roster_name).await?;
            blocking(move || {
                Said::Table(route::places(&here.map, &here.walker, &here.notes.targets))
            })
            .await
        }
        Command::ClearRoute => {
            hydra_map::show_route(roster_name, None);
            Ok(Said::Lines(vec![
                "The route is off the minimap.".to_owned(),
            ]))
        }
        Command::Route { what, brief } => {
            let (what, whom) = whither(characters, roster_name, what).await?;
            shown(handle, &dir, roster_name, what, brief, whom).await
        }
        Command::Portal(which) => portal(handle, &dir, roster_name, characters, which).await,
        Command::Go(what) => {
            // Aboard a ship, a port is sailed to: there is no walking it.
            if let Some(port) = port_from_aboard(handle, &what).await {
                let ocean = hydra_map::ocean().as_ref().map_err(Clone::clone)?;
                let said = format!("Sailing for {}.", port.name);
                let bound = hydra_map::Bound {
                    uid: port.uid,
                    name: port.name.clone(),
                    port: true,
                };
                set_sail(handle, roster_name, ocean, bound, helm(&dir, roster_name));
                return Ok(Said::Lines(vec![said]));
            }
            // A `.stop` from now stops it, while it is still finding its
            // way: the other character first, then the map.
            let claim = Claim::take(roster_name);
            let (what, whom) = whither(characters, roster_name, what).await?;
            go(handle, &dir, roster_name, what, whom, claim).await
        }
    }
}

/// `.go2 delete <name>`: the saved name forgotten, this character's or
/// everyone's. What was done.
fn forgotten(
    dir: &Path,
    (instance, name): (&str, &str),
    target: &str,
    global: bool,
) -> Result<Said, String> {
    let whose = if global {
        Whose::Everyone
    } else {
        Whose::Own(instance, name)
    };
    let was = file::forget_target(dir, whose, target).map_err(|why| why.to_string())?;
    let whose = if global {
        "everyone's"
    } else {
        "this character's"
    };
    Ok(Said::Lines(vec![if was {
        format!("{target} is forgotten, of {whose} names.")
    } else {
        format!("{target} is not one of {whose} names.")
    }]))
}

/// `.portal`: the ways out of the room that are no compass direction,
/// listed, or the one `which` names taken -- the only one, when none is
/// named and there is one.
async fn portal(
    handle: &SessionHandle,
    dir: &Path,
    roster_name: &str,
    characters: &Characters,
    which: Option<String>,
) -> Result<Said, String> {
    let ways = ways_out(handle, dir, roster_name).await?;
    if ways.is_empty() {
        return Err("no way out of here but the compass's.".to_owned());
    }
    let chosen = match which.as_deref().map(str::trim) {
        None if ways.len() == 1 => 0,
        None => return Ok(Said::Table(ways_listed(&ways))),
        Some(word) => way_named(&ways, word)?,
    };
    let way = &ways[chosen];
    if let Some(command) = &way.command {
        handle.write(command, hydra_session::Origin::Player).await;
        return Ok(Said::Lines(vec![format!("{}: {command}", way.label)]));
    }
    let claim = Claim::take(roster_name);
    let (what, whom) = whither(characters, roster_name, way.to.to_string()).await?;
    go(handle, dir, roster_name, what, whom, claim).await
}

/// The ways out of the character's room that are no compass direction:
/// the map's, where it knows the room; else the things in the room that
/// are ways through by their nouns.
async fn ways_out(
    handle: &SessionHandle,
    dir: &Path,
    roster_name: &str,
) -> Result<Vec<hydra_map::WayOut>, String> {
    let (instance, name) = crate::pages::who(roster_name)?;
    let notes = notes(dir, instance, name)?;
    let map = map().await?;
    let snapshot = handle
        .snapshot()
        .await
        .ok_or_else(|| "the character is not running.".to_owned())?;
    if let Some(room) = route::here(&map, &snapshot.state, notes.last_room) {
        let ways = hydra_map::ways_out_of(&map, room);
        if !ways.is_empty() {
            return Ok(ways);
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    Ok(snapshot
        .state
        .room
        .objects
        .iter()
        .filter(|thing| hydra_map::PORTAL_NOUNS.contains(&thing.noun.to_lowercase().as_str()))
        .filter(|thing| seen.insert(thing.noun.to_lowercase()))
        .map(|thing| hydra_map::WayOut {
            label: thing.text.clone(),
            command: Some(format!("go {}", thing.noun)),
            to: 0,
        })
        .collect())
}

/// The ways, numbered, each with what takes it.
fn ways_listed(ways: &[hydra_map::WayOut]) -> Vec<String> {
    let width = ways.iter().map(|way| way.label.len()).max().unwrap_or(0);
    ways.iter()
        .enumerate()
        .map(|(n, way)| {
            let takes = way
                .command
                .clone()
                .unwrap_or_else(|| format!("go2 {}", way.to));
            format!("{:>2}  {:<width$}  {takes}", n + 1, way.label)
        })
        .collect()
}

/// Which of `ways` `word` names: its number from 1, or the one way whose
/// label holds the word.
fn way_named(ways: &[hydra_map::WayOut], word: &str) -> Result<usize, String> {
    if let Ok(n) = word.parse::<usize>() {
        return (1..=ways.len())
            .contains(&n)
            .then(|| n - 1)
            .ok_or_else(|| format!("there are {} ways, not {n}.", ways.len()));
    }
    let wanted = word.to_lowercase();
    let found: Vec<usize> = ways
        .iter()
        .enumerate()
        .filter(|(_, way)| way.label.to_lowercase().contains(&wanted))
        .map(|(at, _)| at)
        .collect();
    match found.as_slice() {
        [one] => Ok(*one),
        [] => Err(format!("no way out here is {word}: .portal lists them.")),
        _ => Err(format!(
            "{word} names more than one way: .portal lists them."
        )),
    }
}

/// One character's walks: the one under way, and a `.go2` still finding
/// its way, each with its number and what stops it.
#[derive(Default)]
struct Walking {
    under_way: Option<(u64, CancellationToken)>,
    setting_out: Option<(u64, CancellationToken)>,
}

/// Each character's walks, by the roster's name for it in lower case.
type Walks = Mutex<HashMap<String, Walking>>;

fn walks() -> &'static Walks {
    static WALKS: OnceLock<Walks> = OnceLock::new();
    WALKS.get_or_init(Walks::default)
}

/// A walk's place among [`walks`], taken the moment `.go2` is asked --
/// before the map is loaded and the goal found -- so a `.stop` from then on
/// stops it. The walk under way goes on until this one sets out: a `.go2`
/// that finds no way stops nothing. Given back when dropped, unless the
/// walk set out.
struct Claim {
    key: String,
    number: u64,
    stop: CancellationToken,
    set_out: bool,
}

impl Claim {
    /// Take `roster_name`'s place, stopping any `.go2` still finding its
    /// way before it.
    fn take(roster_name: &str) -> Claim {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let stop = CancellationToken::new();
        let key = roster_name.to_lowercase();
        if let Ok(mut walks) = walks().lock()
            && let Some((_, before)) = walks
                .entry(key.clone())
                .or_default()
                .setting_out
                .replace((number, stop.clone()))
        {
            before.cancel();
        }
        Claim {
            key,
            number,
            stop,
            set_out: false,
        }
    }

    /// Whether a `.stop`, or another `.go2`, came since it was taken.
    fn stopped(&self) -> bool {
        self.stop.is_cancelled()
    }

    /// The walk sets out: in place of the one under way, which stops.
    fn set_out(&mut self) {
        self.set_out = true;
        if let Ok(mut walks) = walks().lock() {
            let walking = walks.entry(self.key.clone()).or_default();
            if walking
                .setting_out
                .as_ref()
                .is_some_and(|(at, _)| *at == self.number)
            {
                walking.setting_out = None;
            }
            if let Some((_, before)) = walking.under_way.replace((self.number, self.stop.clone())) {
                before.cancel();
            }
        }
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        if self.set_out {
            return;
        }
        if let Ok(mut walks) = walks().lock()
            && let Some(walking) = walks.get_mut(&self.key)
            && walking
                .setting_out
                .as_ref()
                .is_some_and(|(at, _)| *at == self.number)
        {
            walking.setting_out = None;
        }
    }
}

/// Stop `roster_name`'s walk, under way or still finding its way: whether
/// there was one.
pub(crate) fn stop_walk(roster_name: &str) -> bool {
    let Ok(mut walks) = walks().lock() else {
        return false;
    };
    let Some(walking) = walks.remove(&roster_name.to_lowercase()) else {
        return false;
    };
    let stopped = [walking.under_way, walking.setting_out]
        .into_iter()
        .flatten()
        .map(|(_, stop)| stop.cancel())
        .count()
        > 0;
    if stopped {
        hydra_map::show_route(roster_name, None);
        hydra_map::show_course(roster_name, None);
    }
    stopped
}

/// `.sail <port>`: the ship made ready and sailed there. With `route`,
/// nothing is sent: the course is kept on the chart while the player
/// sails. `.sail help` lists the ports.
async fn sail(
    handle: &SessionHandle,
    dir: &Path,
    roster_name: &str,
    what: &str,
    route: bool,
) -> Result<Said, String> {
    let ocean = hydra_map::ocean().as_ref().map_err(Clone::clone)?;
    if matches!(
        what.trim().to_lowercase().as_str(),
        "help" | "list" | "ports"
    ) {
        return Ok(Said::Table(ports(handle, ocean).await));
    }
    let bound = ocean.bound(what).ok_or_else(|| {
        let ports: Vec<&str> = ocean
            .ports()
            .iter()
            .map(|port| port.name.as_str())
            .collect();
        format!(
            "I know no port called {what}, and no room of the sea numbered so. The ports are: {}.",
            ports.join(", ")
        )
    })?;
    if !route {
        let said = format!("Sailing for {}.", bound.name);
        set_sail(handle, roster_name, ocean, bound, helm(dir, roster_name));
        return Ok(Said::Lines(vec![said]));
    }
    let course = whence(handle, ocean)
        .await
        .and_then(|from| ocean.course(from, bound.uid));
    let said = match course {
        Some(course) if course.legs.is_empty() => format!("You are at {}.", bound.name),
        Some(course) => {
            let legs: Vec<String> = course
                .legs
                .iter()
                .map(|leg| format!("{} {}", leg.heading.word(), leg.rooms))
                .collect();
            format!(
                "The course to {}: {}, then {} ({} rooms, {} turns of the wheel). It is on the chart; .stop takes it off.",
                bound.name,
                legs.join(", "),
                if bound.port { "the port" } else { "the anchor" },
                course.rooms.len(),
                course.turns()
            )
        }
        None => format!(
            "The course to {} will be on the chart once I know where the ship is.",
            bound.name
        ),
    };
    set_sail(handle, roster_name, ocean, bound, Helm::Player);
    Ok(Said::Lines(vec![said]))
}

/// The port `what` names, when the character stands aboard a ship: what
/// `.go2` sails to and does not walk to.
async fn port_from_aboard(handle: &SessionHandle, what: &str) -> Option<&'static hydra_map::Port> {
    let snapshot = handle.snapshot().await?;
    hydra_model::state::ship::aboard(&snapshot.state.room)?;
    hydra_map::ocean().as_ref().ok()?.port_named(what)
}

/// Hydra at the wheel, calling wind into the sail when the Travel page asks.
fn helm(dir: &Path, roster_name: &str) -> Helm {
    Helm::Hydra {
        wind: crate::pages::travel_settings(dir, roster_name).on(hydra_travel::settings::CALL_WIND),
    }
}

/// Sail to `bound` with `helm` at the wheel, in the walk's place, so `.stop`
/// and another `.go2` stop it; its course on the chart as it goes; and how
/// it ended said.
fn set_sail(
    handle: &SessionHandle,
    roster_name: &str,
    ocean: &'static hydra_map::Ocean,
    bound: hydra_map::Bound,
    helm: Helm,
) {
    let mut claim = Claim::take(roster_name);
    claim.set_out();
    let (key, number, stop) = (claim.key.clone(), claim.number, claim.stop.clone());
    let (handle, character) = (handle.clone(), roster_name.to_owned());
    hydra_map::show_course(roster_name, None);
    crate::commands::spawn(async move {
        let teller = handle.clone();
        let sailed = hydra_travel::sail::sail(
            &handle,
            &stop,
            ocean,
            bound.uid,
            helm,
            |rooms| {
                hydra_map::show_course(
                    &character,
                    rooms.map(|rooms| hydra_map::ShownCourse {
                        rooms: rooms.to_vec(),
                        port: bound.name.clone(),
                    }),
                );
            },
            |said| {
                teller.say(Notice::line(NoticeKind::Info, format!("Sailing: {said}")).answering());
            },
        )
        .await;
        if let Ok(mut walks) = walks().lock()
            && let Some(walking) = walks.get_mut(&key)
            && walking
                .under_way
                .as_ref()
                .is_some_and(|(at, _)| *at == number)
        {
            walking.under_way = None;
        }
        // The wheel was Hydra's, and is given back; or it never was.
        let yours = if matches!(helm, Helm::Hydra { .. }) {
            " The wheel is yours."
        } else {
            ""
        };
        let (kind, said) = match sailed {
            Sailed::Arrived if bound.port => {
                (NoticeKind::Info, format!("in port at {}.", bound.name))
            }
            Sailed::Arrived => (
                NoticeKind::Info,
                format!("at {}, and the anchor is down.{yours}", bound.name),
            ),
            Sailed::Stopped => (NoticeKind::Info, format!("stopped.{yours}")),
            Sailed::Lost => (
                NoticeKind::Error,
                "stopped, because the connection went away.".to_owned(),
            ),
            Sailed::Halted(why) => (NoticeKind::Error, format!("{why}{yours}")),
        };
        handle.say(Notice::line(kind, format!("Sailing: {said}")).answering());
    });
}

/// The room of the ocean the character's ship is in or will depart into,
/// when anything says: at sea, its room; in port or on a pier, the port's.
async fn whence(handle: &SessionHandle, ocean: &'static hydra_map::Ocean) -> Option<i64> {
    let snapshot = handle.snapshot().await?;
    let state = &snapshot.state;
    match hydra_map::Navigator::default().fix(ocean, state) {
        hydra_map::Sailing::At { room, .. } => Some(room),
        hydra_map::Sailing::Docked { port: Some(port) } => Some(port),
        // On a pier, or aboard a ship put at one by a dock handler.
        _ => state
            .room
            .id
            .as_deref()
            .and_then(|id| id.parse().ok())
            .and_then(|land| ocean.port_of_pier(land))
            .or_else(|| ocean.port_of_pier_titled(&state.ship.berth.as_ref()?.pier))
            .map(|port| port.uid),
    }
}

/// The ports, a line each, and how far each is from where the character
/// or its ship is, when that is a port or a room of the ocean.
async fn ports(handle: &SessionHandle, ocean: &'static hydra_map::Ocean) -> Vec<String> {
    let from = whence(handle, ocean).await;
    let mut lines = vec![
        "sail <port>        make your ship ready and sail it there: sail kraken".to_owned(),
        "sail route <port>  show the course there on the chart as you sail, and send nothing"
            .to_owned(),
    ];
    let width = ocean
        .ports()
        .iter()
        .map(|port| port.name.len())
        .max()
        .unwrap_or(0);
    for port in ocean.ports() {
        let far = from
            .and_then(|from| ocean.course(from, port.uid))
            .map(|course| {
                if course.legs.is_empty() {
                    "here".to_owned()
                } else {
                    format!(
                        "{} rooms, {} turns of the wheel",
                        course.rooms.len(),
                        course.turns()
                    )
                }
            });
        lines.push(
            format!("  {:width$}  {}", port.name, far.unwrap_or_default())
                .trim_end()
                .to_owned(),
        );
    }
    lines
}

/// The way somewhere: by land to a room, or by the character's ship.
enum Way {
    Land(RoomId, Option<Into>),
    Sea(sea::Passage),
}

/// Set out for `what`: the walk runs on, and says how it ended.
async fn go(
    handle: &SessionHandle,
    dir: &Path,
    roster_name: &str,
    what: String,
    whom: Option<String>,
    claim: Claim,
) -> Result<Said, String> {
    // Out of a player's shop first: no map holds one, so where the walk
    // starts could not be told from inside it.
    leave_a_shop(handle).await;
    let here = here(handle, dir, roster_name).await?;
    let (instance, name) = crate::pages::who(roster_name)?;
    let _ = file::save_last_room(dir, instance, name, here.room.0);
    // `--instability=<room>`, and the place without it.
    let instability_at = what
        .split_whitespace()
        .find_map(|word| word.strip_prefix("--instability=")?.parse::<u32>().ok());
    let what = what
        .split_whitespace()
        .filter(|word| !word.starts_with("--instability="))
        .collect::<Vec<_>>()
        .join(" ");
    let map = Arc::clone(&here.map);
    let (from, memories, targets) = (
        here.room,
        here.notes.memories.clone(),
        here.notes.targets.clone(),
    );
    // The way by sea, should there be none by land.
    let by_sea = sea::asker(handle, dir, roster_name).await;
    let goal = blocking(move || {
        // The Confluence's own words first: no room of the map is them.
        if let Some(into) = instability::asked(&here.map, here.room, &what, None) {
            return Ok(Way::Land(plane_room(&here.map), Some(into)));
        }
        match route::destination(
            &here.map,
            &here.walker,
            here.room,
            &what,
            &here.notes.targets,
        ) {
            Meant::Room(goal) => {
                let into = instability::asked(&here.map, here.room, &what, Some(goal));
                // No way there: said before setting out, so the walk under
                // way is not stopped for one that cannot go.
                if !reachable(&here, goal) && into.is_none() {
                    let none = match side_unknown(&here) {
                        Some(why) => format!("I know no way to {what} from here: {why}"),
                        None => format!("I know no way to {what} from here."),
                    };
                    return by_sea(&here, &what, none);
                }
                Ok(Way::Land(goal, into))
            }
            Meant::Several(rooms) => Err(Said::Table(several(&here.map, &what, &rooms))),
            Meant::Nowhere => by_sea(
                &here,
                &what,
                format!("I do not know a way to {what} from here."),
            ),
        }
    })
    .await?;
    let (goal, into) = match goal {
        Ok(Way::Land(goal, into)) => (goal, into),
        // No way by land: the character's ship is the way.
        Ok(Way::Sea(passage)) => {
            return sea::set_out(handle.clone(), roster_name.to_owned(), passage, claim);
        }
        Err(said) => return Ok(said),
    };
    if goal == from && into.is_none() {
        return Ok(Said::Lines(vec![already(goal, whom.as_deref())]));
    }
    let named = map
        .room(goal)
        .and_then(|room| room.title.first().cloned())
        .unwrap_or_default();
    let setting = Setting {
        settings: crate::pages::travel_settings(dir, roster_name),
        memories,
        last_room: Some(from.0),
        targets,
        into,
        instability_at,
        instabilities: file::instabilities(dir, instance).unwrap_or_default(),
        now: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs()),
    };
    if claim.stopped() {
        return Ok(Said::Lines(vec!["Stopped before setting out.".to_owned()]));
    }
    set_out(
        handle.clone(),
        roster_name.to_owned(),
        map,
        goal,
        setting,
        claim,
    );
    let said = match into {
        Some(Into::Instability) => "Looking for an instability of your element.".to_owned(),
        Some(Into::Plane | Into::Hot | Into::Cold) => {
            "Into the Elemental Confluence, by an instability of your element.".to_owned()
        }
        Some(Into::Room(_)) | None => match &whom {
            Some(whom) => format!("Walking to {whom}, in {named} ({}).", goal.0),
            None => format!("Walking to {named} ({}).", goal.0),
        },
    };
    Ok(Said::Lines(vec![said]))
}

/// How long a step out of a player's shop is waited for.
const SHOP_STEP: std::time::Duration = std::time::Duration::from_secs(5);

/// Step out of a player's shop, when the character stands in one the map
/// does not know (`hydra_travel::walk::preflight::out_of_a_shop`): each
/// step's arrival waited for, a few seconds at most.
async fn leave_a_shop(handle: &SessionHandle) {
    let Ok(map) = map().await else {
        return;
    };
    let Some(snapshot) = handle.snapshot().await else {
        return;
    };
    if route::here(&map, &snapshot.state, None).is_some() {
        return;
    }
    let Some(steps) = hydra_travel::walk::preflight::out_of_a_shop(&snapshot.state.room) else {
        return;
    };
    for step in steps {
        let before = handle
            .snapshot()
            .await
            .map(|snapshot| snapshot.state.arrivals);
        if !handle.write(&step, hydra_session::Origin::Travel).await {
            return;
        }
        let until = tokio::time::Instant::now() + SHOP_STEP;
        while tokio::time::Instant::now() < until {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            let now = handle
                .snapshot()
                .await
                .map(|snapshot| snapshot.state.arrivals);
            if now != before {
                break;
            }
        }
    }
}

/// Whether any way leads from where the character is to `goal`.
fn reachable(here: &Here, goal: RoomId) -> bool {
    goal == here.room
        || here
            .map
            .routes(
                here.room,
                hydra_travel::Target::Room(goal),
                route::pricing(&here.walker),
            )
            .path_to(goal)
            .is_some()
}

/// A room of the Elemental Confluence: the goal a walk into the plane is
/// given, though the words typed decide where it ends.
fn plane_room(map: &Map) -> RoomId {
    map.rooms()
        .iter()
        .find(|room| {
            room.title
                .first()
                .is_some_and(|title| title == instability::PLANE)
        })
        .map_or(RoomId(0), |room| room.id)
}

/// The walk to `goal`, in a task of its own, in the place `claim` took.
fn set_out(
    handle: SessionHandle,
    roster_name: String,
    map: Arc<Map>,
    goal: RoomId,
    setting: Setting,
    mut claim: Claim,
) {
    claim.set_out();
    let (key, number, stop) = (claim.key.clone(), claim.number, claim.stop.clone());
    let (session, character) = (handle.clone(), roster_name.clone());
    // The walk runs in a task of its own, so one that fails outright is
    // still noticed: its route comes off and the player is told.
    let walking = crate::commands::spawn(async move {
        let dir = crate::account::data_dir();
        let who = crate::pages::who(&character).ok();
        drive::walk(
            &session,
            &map,
            goal,
            setting,
            &stop,
            |route| {
                hydra_map::show_route(
                    &character,
                    Some(hydra_map::ShownRoute {
                        rooms: route.to_vec(),
                    }),
                );
            },
            |memories| {
                // Kept at once: a memory lost strands the character.
                if let Some((instance, name)) = who {
                    let _ = file::save_memories(&dir, instance, name, memories);
                }
            },
        )
        .await
    });
    crate::commands::spawn(async move {
        let walked = walking.await;
        // Only its own: a walk that replaced it is not this one's to end.
        let ours = walks().lock().is_ok_and(|mut walks| {
            let Some(walking) = walks.get_mut(&key) else {
                return false;
            };
            let ours = walking
                .under_way
                .as_ref()
                .is_some_and(|(at, _)| *at == number);
            if ours {
                walking.under_way = None;
            }
            ours
        });
        if let Ok(walked) = walked {
            ended(&handle, &roster_name, &walked, ours, None);
        } else {
            if ours {
                hydra_map::show_route(&roster_name, None);
            }
            handle.say(
                Notice::line(
                    NoticeKind::Error,
                    "Travel: the walk stopped on a fault in Hydra; nothing more is sent.",
                )
                .answering(),
            );
        }
    });
}

/// How long a trip took, as a clock reads: `0:07`, `2:41`, `1:02:41`.
pub(super) fn took_said(took: std::time::Duration) -> String {
    let seconds = took.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// What a walk that ended leaves: its route off the minimap when it is
/// over, the last room and a typeahead learned kept, and a word to the
/// player: how long it took when it arrived, why when it did not. A walk
/// that is one part of a journey, begun at `journey`, says nothing of
/// arriving -- the journey says that, for the whole of it -- and times what
/// it says from the journey's start.
fn ended(
    handle: &SessionHandle,
    roster_name: &str,
    walked: &Walked,
    ours: bool,
    journey: Option<std::time::Instant>,
) {
    let dir = crate::account::data_dir();
    if let (Some(room), Ok((instance, name))) = (walked.last_room, crate::pages::who(roster_name)) {
        let _ = file::save_last_room(&dir, instance, name, room.0);
    }
    if let (Some(seen), Ok((instance, _))) = (&walked.instabilities, crate::pages::who(roster_name))
    {
        let _ = file::save_instabilities(&dir, instance, seen);
    }
    if let Some(typeahead) = walked.typeahead {
        let _ = crate::pages::apply(
            &dir,
            &hydra_ui::settings::Change {
                character: roster_name.to_owned(),
                page: crate::pages::TRAVEL.to_owned(),
                key: "typeahead".to_owned(),
                to: Some(typeahead.to_string()),
            },
        );
    }
    if ours {
        hydra_map::show_route(roster_name, None);
    }
    let why = match &walked.ended {
        Ended::Arrived => None,
        Ended::Stopped if !ours => None,
        Ended::Stopped => Some("stopped.".to_owned()),
        Ended::Failed(Why::NoRoute) => {
            Some("there is no way there that Hydra can walk this character.".to_owned())
        }
        Ended::Failed(Why::OffTheMap) => {
            Some("I do not know what room this is, so I have stopped.".to_owned())
        }
        Ended::Failed(Why::TooManyReplans) => {
            Some("I keep being carried off the route, so I have stopped.".to_owned())
        }
        Ended::HandedToLich(line) => Some(format!(
            "your Lich sent {line}, so I have stopped walking and left it to Lich."
        )),
        Ended::Lost => Some("stopped, because the connection went away.".to_owned()),
        Ended::Halted(why) => Some(why.clone()),
        Ended::UnknownSpell(spell) => Some(format!(
            "the map names a spell, {spell}, that is not in the spell table."
        )),
    };
    let took = took_said(journey.map_or(walked.took, |began| began.elapsed()));
    match why {
        // Arrived, and said so with the time it took, ours or Lich's.
        None if walked.ended == Ended::Arrived && journey.is_none() => {
            handle.say(
                Notice::line(NoticeKind::Info, format!("Travel: arrived in {took}.")).answering(),
            );
        }
        None => {}
        Some(why) => {
            let kind = if matches!(walked.ended, Ended::Stopped) {
                NoticeKind::Info
            } else {
                NoticeKind::Error
            };
            handle.say(Notice::line(kind, format!("Travel: {why} (after {took})")).answering());
        }
    }
    for said in left_undone(walked) {
        handle.say(Notice::line(NoticeKind::Warn, format!("Travel: {said}")).answering());
    }
    for (from, to) in &walked.wrong_for_the_map {
        handle.say(Notice::line(
            NoticeKind::Warn,
            format!(
                "Travel: the game says there is no way from {} to {}, which the map has.",
                from.0, to.0
            ),
        ));
    }
}

/// What a walk changed and did not put back, as the player is told it: a
/// key out of its container, what is still put away, a stance or a
/// language.
fn left_undone(walked: &Walked) -> Vec<String> {
    let mut said = Vec::new();
    for (name, sent_back) in &walked.still_out {
        said.push(if *sent_back {
            format!("your {name} was out; I put it back once, and did not wait to see.")
        } else {
            format!("your {name} is out, and I did not put it back.")
        });
    }
    if !walked.still_stored.is_empty() {
        let names: Vec<&str> = walked
            .still_stored
            .iter()
            .map(|stored| stored.name.as_str())
            .collect();
        said.push(format!("still put away: {}.", names.join(", ")));
    }
    for (what, before) in [
        ("stance", &walked.stance_before),
        ("language", &walked.speech_before),
    ] {
        if let Some(before) = before {
            said.push(format!(
                "your {what} was {before}, and I did not put it back."
            ));
        }
    }
    said
}

/// The way to `what`, as a table, and on the minimap.
async fn shown(
    handle: &SessionHandle,
    dir: &Path,
    roster_name: &str,
    what: String,
    brief: bool,
    whom: Option<String>,
) -> Result<Said, String> {
    let here = here(handle, dir, roster_name).await?;
    let (instance, name) = crate::pages::who(roster_name)?;
    // Where it is, for a tie between rooms that read alike next time.
    let _ = file::save_last_room(dir, instance, name, here.room.0);
    let character = roster_name.to_owned();
    // The way by sea, should there be none by land, as `.go2` would go.
    let by_sea = sea::teller(handle, dir, roster_name).await;
    let gigas = Gigas::of(handle, dir, roster_name).await;
    blocking(move || {
        // No exit of the map goes into the plane: the way is found by
        // searching, so there is no route to show.
        if instability::asked(&here.map, here.room, &what, None).is_some() {
            return Ok(Said::Lines(vec![
                "The way into the Elemental Confluence is found by searching for an \
                 instability of your element, so there is no route to show. .go2 confluence \
                 goes."
                    .to_owned(),
            ]));
        }
        let meant = route::destination(
            &here.map,
            &here.walker,
            here.room,
            &what,
            &here.notes.targets,
        );
        let goal = match meant {
            Meant::Room(goal) => goal,
            Meant::Several(rooms) => return Ok(Said::Table(several(&here.map, &what, &rooms))),
            Meant::Nowhere => return Err(format!("I do not know a way to {what} from here.")),
        };
        let Some(legs) = route::itinerary(&here.map, &here.walker, here.room, goal) else {
            // No way by land: the journey `.go2` would make by sea.
            let Some(sea) = by_sea(&here, &what) else {
                return Err(format!("There is no way to {what} ({}) from here.", goal.0));
            };
            let mut lines = sea.lines;
            if let Some((to, legs)) = &sea.walk {
                lines.extend(gigas.said(&here, *to, legs));
                hydra_map::show_route(
                    &character,
                    Some(hydra_map::ShownRoute {
                        rooms: std::iter::once(here.room.0)
                            .chain(legs.iter().map(|leg| leg.to.0))
                            .collect(),
                    }),
                );
            }
            return Ok(Said::Lines(lines));
        };
        if legs.is_empty() {
            return Ok(Said::Lines(vec![already(goal, whom.as_deref())]));
        }
        let lines = if brief {
            vec![in_a_line(&here.map, goal, &legs, whom.as_deref())]
        } else {
            let mut lines = route::table(&here.map, here.room, &legs);
            lines.extend(gigas.said(&here, goal, &legs));
            lines
        };
        hydra_map::show_route(
            &character,
            Some(hydra_map::ShownRoute {
                rooms: std::iter::once(here.room.0)
                    .chain(legs.iter().map(|leg| leg.to.0))
                    .collect(),
            }),
        );
        Ok(if brief {
            Said::Lines(lines)
        } else {
            Said::Table(lines)
        })
    })
    .await?
}

/// What `.route2` knows of the gigas fragments `.go2` would spend: whether
/// the Travel page lets it, the fragments it keeps back, and how many the
/// character carries, as the game last said.
struct Gigas {
    on: bool,
    least: u64,
    carried: Option<u64>,
}

impl Gigas {
    /// As the Travel page and the character are now.
    async fn of(handle: &SessionHandle, dir: &Path, roster_name: &str) -> Self {
        let settings = crate::pages::travel_settings(dir, roster_name);
        let carried = handle
            .snapshot()
            .await
            .and_then(|snapshot| snapshot.state.character.currency.gigas_artifact_fragments);
        Self {
            on: settings.on("use_gigas_hwtravel"),
            least: hydra_travel::walk::preflight::gigas_least(&settings),
            carried,
        }
    }

    /// What is said of the way by gigas fragments `.go2` takes in place of
    /// the long way `legs` walks from `here` to `goal`: nothing, where it
    /// does not take the long way or the Travel page does not let it.
    fn said(&self, here: &Here, goal: RoomId, legs: &[route::Leg]) -> Vec<String> {
        if !self.on {
            return Vec::new();
        }
        let path: Vec<RoomId> = std::iter::once(here.room)
            .chain(legs.iter().map(|leg| leg.to))
            .collect();
        let Some(way) = hydra_travel::walk::preflight::gigas_way(&here.map, &path, here.room, goal)
        else {
            return Vec::new();
        };
        let place = here
            .map
            .room(way.teleporter)
            .and_then(|room| room.title.first().cloned())
            .unwrap_or_default();
        let how = way.commands.join(", ");
        let least = self.least;
        vec![match self.carried {
            Some(carried) if carried < least => format!(
                "You carry {carried} gigas fragments, fewer than the {least} kept back: .go2 \
                 walks the long way."
            ),
            Some(carried) => format!(
                "With your {carried} gigas fragments, .go2 goes by {place} instead ({how}), and \
                 on from where that lands."
            ),
            None => format!(
                "With at least {least} gigas fragments, .go2 goes by {place} instead ({how}), \
                 and on from where that lands: it counts them as it sets out."
            ),
        }]
    }
}

/// Standing at `goal` already, with `whom` if it is a character's room.
fn already(goal: RoomId, whom: Option<&str>) -> String {
    match whom {
        Some(whom) => format!("You are with {whom} already ({}).", goal.0),
        None => format!("You are there already ({}).", goal.0),
    }
}

/// The way to `goal` in a line, as a click on the minimap is answered.
fn in_a_line(map: &Map, goal: RoomId, legs: &[route::Leg], whom: Option<&str>) -> String {
    let title = map
        .room(goal)
        .and_then(|room| room.title.first().cloned())
        .unwrap_or_default();
    let seconds = legs.last().map_or(0.0, |leg| leg.so_far);
    let to = whom.map_or_else(String::new, |whom| format!("{whom}, in "));
    format!(
        "The way to {to}{title} ({}): {} step{}, about {seconds:.0} seconds. Click it again to \
         walk there.",
        goal.0,
        legs.len(),
        if legs.len() == 1 { "" } else { "s" },
    )
}

/// The character `what` names, when it is `to <character>`.
fn to_whom(what: &str) -> Option<&str> {
    let mut words = what.split_whitespace();
    match (words.next(), words.next(), words.next()) {
        (Some(to), Some(name), None) if to.eq_ignore_ascii_case("to") => Some(name),
        _ => None,
    }
}

/// `what`, with `to <character>` made the number of the room that
/// character stands in, and the character's name: another character
/// running here, as `.to` names one.
async fn whither(
    characters: &Characters,
    roster_name: &str,
    what: String,
) -> Result<(String, Option<String>), String> {
    let Some(name) = to_whom(&what) else {
        return Ok((what, None));
    };
    let running = characters().await;
    let one = crate::relay::pick(name, &running).map_err(|why| why.replacen("To: ", "", 1))?;
    let whose = format!("{}:{}", one.game, one.name);
    if whose.eq_ignore_ascii_case(roster_name) {
        return Err(format!("{} is you.", one.name));
    }
    let map = map().await?;
    let (instance, name) = crate::pages::who(&whose)?;
    let notes = notes(&crate::account::data_dir(), instance, name)?;
    let snapshot = one
        .handle
        .snapshot()
        .await
        .ok_or_else(|| format!("{} is not running.", one.name))?;
    let room = route::here(&map, &snapshot.state, notes.last_room)
        .ok_or_else(|| format!("I cannot tell which room {} is in.", one.name))?;
    Ok((room.0.to_string(), Some(one.name.clone())))
}

/// Words that fit several rooms: which, as go2 lists them.
fn several(map: &Map, what: &str, rooms: &[RoomId]) -> Vec<String> {
    let mut lines = vec![format!(
        "{what} fits {} rooms; go2 one of them by its number:",
        rooms.len()
    )];
    lines.extend(rooms.iter().take(SEVERAL_SHOWN).map(|room| {
        let title = map
            .room(*room)
            .and_then(|room| room.title.first().cloned())
            .unwrap_or_default();
        format!("  {:>6}  {title}", room.0)
    }));
    if rooms.len() > SEVERAL_SHOWN {
        lines.push(format!("  ...and {} more.", rooms.len() - SEVERAL_SHOWN));
    }
    lines
}

/// The names saved, as `.go2 list` says them.
fn listed(notes: &Notes) -> Vec<String> {
    if notes.targets.is_empty() {
        return vec!["No names are saved: .go2 save <name> names this room.".to_owned()];
    }
    notes
        .targets
        .iter()
        .map(|(name, rooms)| format!("{name:<20} = {rooms:?}"))
        .collect()
}

/// The rooms `.go2 save` names: a number, `u<uid>`, or `current`; none
/// given means `current`.
fn rooms_meant(map: &Map, words: &[String], here: Option<RoomId>) -> Result<Vec<u32>, String> {
    let current = || {
        here.map(|room| room.0)
            .ok_or_else(|| "I cannot tell which room this is.".to_owned())
    };
    if words.is_empty() {
        return Ok(vec![current()?]);
    }
    words
        .iter()
        .map(|word| {
            if word == "current" {
                return current();
            }
            if let Some(uid) = word
                .strip_prefix('u')
                .and_then(|digits| digits.parse().ok())
            {
                return match map.ids_for_uid(Uid(uid)) {
                    [room] => Ok(room.0),
                    _ => Err(format!("{word} is not one room the map knows.")),
                };
            }
            word.parse()
                .ok()
                .filter(|id| map.room(RoomId(*id)).is_some())
                .ok_or_else(|| format!("{word} is not a room the map knows."))
        })
        .collect()
}

/// The shared map, loaded off the runtime's threads.
async fn map() -> Result<Arc<Map>, String> {
    let loaded = tokio::task::spawn_blocking(hydra_travel::shared_map)
        .await
        .map_err(|why| format!("the map could not be loaded: {why}"))?;
    loaded
        .as_ref()
        .map(|loaded| Arc::clone(&loaded.map))
        .map_err(Clone::clone)
}

/// `work` off the runtime's threads: routes over the whole map take a while.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|why| format!("it could not be worked out: {why}"))
}

/// The travel file's notes for `name` on `instance`.
fn notes(dir: &Path, instance: &str, name: &str) -> Result<Notes, String> {
    file::load(dir, instance, name).map_err(|why| why.to_string())
}

/// The places the way out of which is priced on which side the character
/// came in by: the place's location on the map, the memory, and what the
/// Travel page calls it.
const SIDED: [(&str, &str, &str); 2] = [
    (
        "the Hinterwilds",
        "hinterwilds_location",
        "Hinterwilds side",
    ),
    ("the Red Forest", "redforest_location", "Red Forest side"),
];

/// Why there may be no way out of here: the character stands in a place
/// left by the side it came in by, and no side is remembered. Said so the
/// player can set it on the Travel page rather than wonder at the map.
fn side_unknown(here: &Here) -> Option<String> {
    let location = here.map.room(here.room)?.location.as_deref()?;
    let (place, memory, called) = SIDED.iter().find(|(place, ..)| *place == location)?;
    (!here.notes.memories.contains_key(*memory)).then(|| {
        format!(
            "I do not know which side you came into {place} from, so the way back is not \
             priced. Set {called} on the Travel page, or ride in again."
        )
    })
}

/// The character as it is now.
async fn here(handle: &SessionHandle, dir: &Path, roster_name: &str) -> Result<Here, String> {
    let (instance, name) = crate::pages::who(roster_name)?;
    let notes = notes(dir, instance, name)?;
    let settings = crate::pages::travel_settings(dir, roster_name);
    let map = map().await?;
    let snapshot = handle
        .snapshot()
        .await
        .ok_or_else(|| "the character is not running.".to_owned())?;
    let walker = facts::walker_from(&snapshot.state, &settings, &notes.memories);
    let room = route::here(&map, &snapshot.state, notes.last_room)
        .ok_or_else(|| "I cannot tell which room this is yet.".to_owned())?;
    Ok(Here {
        map,
        walker,
        notes,
        room,
    })
}

#[cfg(test)]
mod tests {
    use super::{Claim, stop_walk, to_whom, took_said, way_named, ways_listed};

    /// A walk's time reads as a clock: minutes and seconds, hours once
    /// there are any.
    #[test]
    fn a_walks_time_reads_as_a_clock() {
        let secs = std::time::Duration::from_secs;
        assert_eq!(took_said(secs(7)), "0:07");
        assert_eq!(took_said(secs(161)), "2:41");
        assert_eq!(took_said(secs(3761)), "1:02:41");
    }

    /// Inside a place left by the side it was entered from, with no side
    /// remembered, a walk with no way out says which setting to set; with
    /// the side remembered, or anywhere else, it says nothing more.
    #[test]
    fn no_way_out_names_the_side_not_known() {
        use std::sync::Arc;

        use hydra_travel::{Map, Room, RoomId, Walker, file::Notes};

        use super::{Here, side_unknown};

        let rooms: Vec<Room> = serde_json::from_str(
            r#"[{"id":1,"location":"the Hinterwilds"},{"id":2,"location":"Icemule Trace"}]"#,
        )
        .expect("rooms");
        let map = Arc::new(Map::from_rooms(rooms).expect("a map"));
        let mut here = Here {
            map,
            walker: Walker::default(),
            notes: Notes::default(),
            room: RoomId(1),
        };
        let why = side_unknown(&here).expect("not known");
        assert!(why.contains("Hinterwilds side"), "{why}");
        here.notes
            .memories
            .insert("hinterwilds_location".to_owned(), "IM".to_owned());
        assert_eq!(side_unknown(&here), None);
        here.room = RoomId(2);
        here.notes.memories.clear();
        assert_eq!(side_unknown(&here), None);
    }

    /// A way is named by its number or by a word of its label; a word that
    /// names none or more than one is refused.
    #[test]
    fn a_way_is_named_by_number_or_word() {
        let way = |label: &str, command: Option<&str>, to: u32| hydra_map::WayOut {
            label: label.to_owned(),
            command: command.map(str::to_owned),
            to,
        };
        let ways = [
            way("gate", Some("go gate"), 228),
            way("Town Square", None, 229),
            way("iron door", Some("go door"), 230),
        ];
        assert_eq!(way_named(&ways, "2"), Ok(1));
        assert_eq!(way_named(&ways, "square"), Ok(1));
        assert_eq!(way_named(&ways, "DOOR"), Ok(2));
        assert!(way_named(&ways, "4").unwrap_err().contains("3 ways"));
        assert!(way_named(&ways, "window").unwrap_err().contains("no way"));
        assert!(way_named(&ways, "o").unwrap_err().contains("more than one"));
        let listed = ways_listed(&ways);
        assert_eq!(listed[0], " 1  gate         go gate");
        assert_eq!(listed[1], " 2  Town Square  go2 229");
    }

    /// A `.go2` is stopped by a `.stop` that comes while it is still
    /// finding its way, before it sets out.
    #[test]
    fn a_walk_still_setting_out_is_stopped() {
        let claim = Claim::take("GS3:Claimtest");
        assert!(stop_walk("GS3:Claimtest"), "there was a walk to stop");
        assert!(claim.stopped());
    }

    /// A `.go2` that never set out leaves nothing behind to stop.
    #[test]
    fn a_walk_that_never_set_out_is_given_up() {
        drop(Claim::take("GS3:Givenup"));
        assert!(!stop_walk("GS3:Givenup"));
    }

    /// A second `.go2` stops the first, still setting out or walking.
    #[test]
    fn a_second_go2_stops_the_first() {
        let first = Claim::take("GS3:Twice");
        let second = Claim::take("GS3:Twice");
        assert!(first.stopped());
        assert!(!second.stopped());
        drop(first);
        assert!(
            stop_walk("GS3:Twice"),
            "the first, dropped, leaves the second's"
        );
    }

    /// A `.go2` that finds no way -- mistyped, or several places -- stops
    /// nothing: the walk under way goes on. One that sets out replaces it.
    #[test]
    fn only_a_go2_that_sets_out_stops_the_walk_under_way() {
        let mut walking = Claim::take("GS3:Underway");
        walking.set_out();
        drop(Claim::take("GS3:Underway"));
        assert!(!walking.stopped(), "a .go2 that found no way");
        let mut next = Claim::take("GS3:Underway");
        next.set_out();
        assert!(walking.stopped(), "replaced");
        assert!(!next.stopped());
        assert!(stop_walk("GS3:Underway"));
        assert!(next.stopped());
    }

    /// `to` and one name is a character; a place with more words, or
    /// without `to`, is a place.
    #[test]
    fn to_and_a_name_is_a_character() {
        assert_eq!(to_whom("to Ashryn"), Some("Ashryn"));
        assert_eq!(to_whom("  TO  GSF:Baelor "), Some("GSF:Baelor"));
        assert_eq!(to_whom("to the docks"), None);
        assert_eq!(to_whom("bank"), None);
        assert_eq!(to_whom("to"), None);
    }
}
