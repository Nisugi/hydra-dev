//! `.go2` and `.route2`: travel on Hydra's command line, go2's own words
//! (`hydra_travel::command`).
//!
//! Stage 1 shows the way and walks none of it (the author, 2026-10-03):
//! `.route2` and `.go2` say the route, priced for this character as it is
//! now; `.go2 targets`, `list`, `save` and `delete` are go2's; and `.go2
//! coverage` says how much of the map Hydra walks yet. A route said is drawn
//! on the character's minimap too (`hydra_map::show_route`), until `.route2
//! clear` or the next.
//!
//! The map is the one the minimaps share (`hydra_map::shared`), loaded the
//! first time anyone asks. Each answer reads the character afresh: its
//! model from the session, its Travel page, and the travel file.
//!
//! Blueprint: Cena's `crates/cena/src/travel.rs` and
//! `cena-behavior/src/travel/desk.rs`, their answers without the walk.

use std::path::Path;
use std::sync::Arc;

use hydra_session::claimant::Claimed;
use hydra_session::{Notice, NoticeKind, SessionHandle};
use hydra_travel::command::{Command, HELP, parse};
use hydra_travel::file::{self, Notes, Whose};
use hydra_travel::route::{self, Meant};
use hydra_travel::{Map, RoomId, Uid, Walker, facts};

/// The most rooms a target's words are listed as fitting.
const SEVERAL_SHOWN: usize = 20;

/// `.go2` and `.route2` on the command line of the character the roster
/// calls `roster_name` (`GAME:Name`), answering on `handle`.
pub(crate) fn family(handle: SessionHandle, roster_name: String) -> crate::commands::Handler {
    Arc::new(move |line: &str, _| {
        let asked = parse(line)?;
        let (handle, roster_name) = (handle.clone(), roster_name.clone());
        tokio::spawn(async move {
            let said = match asked {
                Ok(command) => answer(&handle, &roster_name, command).await,
                Err(why) => Err(why),
            };
            let notice = match said {
                Ok(Said::Lines(lines)) => Notice::prose(NoticeKind::Info, lines),
                Ok(Said::Table(lines)) => Notice::table(NoticeKind::Info, lines),
                Err(why) => Notice::line(NoticeKind::Error, format!("Travel: {why}")),
            };
            handle.say_unlogged(notice.answering());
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
    command: Command,
) -> Result<Said, String> {
    let dir = crate::account::data_dir();
    let (instance, name) = crate::pages::who(roster_name)?;
    match command {
        Command::Help => Ok(Said::Table(
            HELP.iter().map(|&line| line.to_owned()).collect(),
        )),
        Command::Stop => Ok(Said::Lines(vec![
            "Nothing is walking: Hydra shows routes, and walks none yet.".to_owned(),
        ])),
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
        } => {
            let whose = if global {
                Whose::Everyone
            } else {
                Whose::Own(instance, name)
            };
            let was = file::forget_target(&dir, whose, &target).map_err(|why| why.to_string())?;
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
        Command::Route(what) => shown(handle, &dir, roster_name, what, false).await,
        Command::Go(what) => shown(handle, &dir, roster_name, what, true).await,
    }
}

/// The way to `what`, as a table; for `.go2`, said that it is not walked.
async fn shown(
    handle: &SessionHandle,
    dir: &Path,
    roster_name: &str,
    what: String,
    go: bool,
) -> Result<Said, String> {
    let here = here(handle, dir, roster_name).await?;
    let (instance, name) = crate::pages::who(roster_name)?;
    // Where it is, for a tie between rooms that read alike next time.
    let _ = file::save_last_room(dir, instance, name, here.room.0);
    let character = roster_name.to_owned();
    blocking(move || {
        let meant = route::destination(
            &here.map,
            &here.walker,
            here.room,
            &what,
            &here.notes.targets,
        );
        let goal = match meant {
            Meant::Room(goal) => goal,
            Meant::Several(rooms) => return Ok(Said::Lines(several(&here.map, &what, &rooms))),
            Meant::Nowhere => return Err(format!("I do not know a way to {what} from here.")),
        };
        let legs = route::itinerary(&here.map, &here.walker, here.room, goal)
            .ok_or_else(|| format!("There is no way to {what} ({}) from here.", goal.0))?;
        let mut lines = Vec::new();
        if go {
            lines.push("Hydra walks no route yet; this is the way:".to_owned());
        }
        if legs.is_empty() {
            lines.push(format!("You are there already ({}).", goal.0));
            return Ok(Said::Lines(lines));
        }
        lines.extend(route::table(&here.map, here.room, &legs));
        hydra_map::show_route(
            &character,
            Some(hydra_map::ShownRoute {
                rooms: std::iter::once(here.room.0)
                    .chain(legs.iter().map(|leg| leg.to.0))
                    .collect(),
                walked: legs.iter().map(|leg| leg.walked).collect(),
            }),
        );
        Ok(Said::Table(lines))
    })
    .await?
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
