//! `.survey sea`: the sea survey (`hydra_travel::sail::survey`) on the
//! command line. It runs as the room survey does, one per character, so
//! `.survey stop` and `.stop` end it too.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use hydra_model::state::ship::aboard;
use hydra_session::{Notice, NoticeKind, SessionHandle};
use hydra_travel::sail::Sailed;
use hydra_travel::sail::survey::{self, Log, MOVES_A_SEA, Said};
use tokio_util::sync::CancellationToken;

use super::{FOLDER, Status, register, unregister};

/// Counted moves between one progress line and the next.
const TOLD_EVERY: usize = 10;

/// `.survey sea …`: started, asked after, or started over.
pub(super) fn command(handle: &SessionHandle, roster_name: &str, arg: &str) {
    let handle = handle.clone();
    let roster_name = roster_name.to_owned();
    let arg = arg.to_owned();
    crate::commands::spawn(async move {
        let notice = match arg.to_lowercase().as_str() {
            "status" => status(&handle, &roster_name).await,
            "fresh" => fresh(&handle, &roster_name).await,
            "" => start(&handle, &roster_name, None).await,
            _ => start(&handle, &roster_name, Some(arg.as_str())).await,
        };
        handle.say(notice.answering());
    });
}

/// The ocean built in.
fn the_ocean() -> Result<&'static hydra_map::Ocean, Notice> {
    hydra_map::ocean()
        .as_ref()
        .map_err(|why| Notice::line(NoticeKind::Error, format!("Sea survey: the ocean: {why}")))
}

/// The survey file of the ship the character is aboard, or why there is
/// none.
async fn file_aboard(handle: &SessionHandle, roster_name: &str) -> Result<PathBuf, Notice> {
    let state = handle
        .snapshot()
        .await
        .map(|snapshot| snapshot.state)
        .ok_or_else(|| {
            Notice::line(
                NoticeKind::Error,
                "Sea survey: the character is not running.",
            )
        })?;
    let deck = aboard(&state.room).ok_or_else(|| {
        Notice::line(
            NoticeKind::Warn,
            "Sea survey: board your ship first; the survey is kept by game and hull.",
        )
    })?;
    Ok(file_for(roster_name, &deck.hull))
}

/// `<data>/survey/sea-<game>-<hull>.jsonl`.
fn file_for(roster_name: &str, hull: &str) -> PathBuf {
    let game = roster_name
        .split(':')
        .next()
        .unwrap_or_default()
        .to_lowercase();
    let hull: String = hull
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('_'),
            c if c.is_ascii_alphanumeric() => Some(c),
            _ => None,
        })
        .collect();
    crate::account::data_dir()
        .join(FOLDER)
        .join(format!("sea-{game}-{hull}.jsonl"))
}

/// The sea a player means by `said`, in any case: a table's sea or one the
/// map has named.
fn sea_named(ocean: &hydra_map::Ocean, log: &Log, said: &str) -> Option<String> {
    let said = said.trim().to_lowercase();
    ocean
        .rooms()
        .iter()
        .map(|room| room.sea.as_str())
        .chain(log.learned.values().map(String::as_str))
        .find(|sea| !sea.is_empty() && sea.to_lowercase() == said)
        .map(str::to_owned)
}

async fn start(handle: &SessionHandle, roster_name: &str, only: Option<&str>) -> Notice {
    let ocean = match the_ocean() {
        Ok(ocean) => ocean,
        Err(notice) => return notice,
    };
    let path = match file_aboard(handle, roster_name).await {
        Ok(path) => path,
        Err(notice) => return notice,
    };
    let only = match only {
        None => None,
        Some(said) => {
            let log = match Log::open(&path) {
                Ok(log) => log,
                Err(why) => return Notice::line(NoticeKind::Error, format!("Sea survey: {why}")),
            };
            match sea_named(ocean, &log, said) {
                Some(sea) => Some(sea),
                None => {
                    return Notice::line(
                        NoticeKind::Error,
                        format!("Sea survey: I know no sea called {said}."),
                    );
                }
            }
        }
    };
    let key = roster_name.to_lowercase();
    let stop = CancellationToken::new();
    let status: Arc<Mutex<Status>> = Arc::default();
    let Some(id) = register(&key, &stop, &status) else {
        return Notice::line(
            NoticeKind::Warn,
            "Sea survey: a survey is running on this character; survey stop ends it.",
        );
    };
    let runner = handle.clone();
    let teller = handle.clone();
    let started = only.as_ref().map_or_else(
        || "Sea survey: started; every sea, the nearest first.".to_owned(),
        |sea| format!("Sea survey: started; {sea} alone."),
    );
    crate::commands::spawn(async move {
        let sailed = Box::pin(survey::survey(
            &runner,
            &stop,
            ocean,
            &path,
            only.as_deref(),
            |said| {
                if let Some(line) = told(said) {
                    teller.say(Notice::line(NoticeKind::Info, line).answering());
                }
            },
        ))
        .await;
        unregister(&key, id);
        runner.say(ended(ocean, &path, sailed).answering());
    });
    Notice::line(NoticeKind::Info, started)
}

/// What the survey tells, in a line for the player, or nothing.
fn told(said: Said) -> Option<String> {
    Some(match said {
        Said::Started { path, moves } => format!(
            "Sea survey: writing {} ({moves} moves in it already). No wind is called; I am at the wheel.",
            path.display()
        ),
        Said::Bound {
            sea: Some(sea),
            rooms,
        } => format!("Sea survey: sailing for {sea}, {rooms} rooms off."),
        Said::Bound { sea: None, rooms } => format!(
            "Sea survey: sailing for the nearest room with no sea known, {rooms} rooms off, to read the map there."
        ),
        Said::Moved {
            sea: Some(sea),
            counted,
        } => {
            if counted == 0 || counted % TOLD_EVERY != 0 || counted >= MOVES_A_SEA {
                return None;
            }
            format!("Sea survey: {sea}, {counted} of {MOVES_A_SEA} moves.")
        }
        Said::Moved { sea: None, .. } => return None,
        Said::SeaDone(sea) => format!("Sea survey: {sea} has its {MOVES_A_SEA} moves."),
        Said::Named { room, sea } => format!("Sea survey: the map names room {room} {sea}."),
        Said::Note(note) => format!("Sea survey: {note}."),
    })
}

/// How a survey ended, and the report.
fn ended(ocean: &hydra_map::Ocean, path: &Path, sailed: Result<Sailed, String>) -> Notice {
    let how = match sailed {
        Err(why) => return Notice::line(NoticeKind::Error, format!("Sea survey: {why}")),
        Ok(Sailed::Arrived) => "Sea survey: done.".to_owned(),
        Ok(Sailed::Stopped) => {
            "Sea survey: stopped; survey sea goes on from where it is. The wheel is yours."
                .to_owned()
        }
        Ok(Sailed::Lost) => "Sea survey: stopped, because the connection went away.".to_owned(),
        Ok(Sailed::Halted(why)) => format!("Sea survey: stopped: {why} The wheel is yours."),
    };
    let mut lines = vec![how];
    match Log::open(path) {
        Ok(log) => lines.extend(survey::report(ocean, &log)),
        Err(why) => lines.push(why),
    }
    Notice::prose(NoticeKind::Info, lines)
}

/// `.survey sea status`: the report of the ship aboard, else of every ship
/// this game has surveyed.
async fn status(handle: &SessionHandle, roster_name: &str) -> Notice {
    let ocean = match the_ocean() {
        Ok(ocean) => ocean,
        Err(notice) => return notice,
    };
    let paths = if let Ok(path) = file_aboard(handle, roster_name).await {
        vec![path]
    } else {
        let game = roster_name
            .split(':')
            .next()
            .unwrap_or_default()
            .to_lowercase();
        let dir = crate::account::data_dir().join(FOLDER);
        let prefix = format!("sea-{game}-");
        let mut paths: Vec<PathBuf> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension().is_some_and(|ext| ext == "jsonl")
                    && path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| name.starts_with(&prefix))
            })
            .collect();
        paths.sort();
        paths
    };
    let mut lines = Vec::new();
    for path in paths.iter().filter(|path| path.exists()) {
        match Log::open(path) {
            Ok(log) => lines.extend(survey::report(ocean, &log)),
            Err(why) => lines.push(why),
        }
    }
    if lines.is_empty() {
        return Notice::line(NoticeKind::Info, "Sea survey: none yet for this ship.");
    }
    Notice::prose(NoticeKind::Info, lines)
}

/// `.survey sea fresh`: the ship's file put aside under a new name, so the
/// next survey starts from nothing and nothing is lost.
async fn fresh(handle: &SessionHandle, roster_name: &str) -> Notice {
    let path = match file_aboard(handle, roster_name).await {
        Ok(path) => path,
        Err(notice) => return notice,
    };
    if !path.exists() {
        return Notice::line(NoticeKind::Info, "Sea survey: none yet for this ship.");
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let aside = path.with_extension(format!("{stamp}.old"));
    match std::fs::rename(&path, &aside) {
        Ok(()) => Notice::line(
            NoticeKind::Info,
            format!(
                "Sea survey: put aside as {}; survey sea starts over.",
                aside.display()
            ),
        ),
        Err(why) => Notice::line(
            NoticeKind::Error,
            format!("Sea survey: {}: {why}", path.display()),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ships_file_is_named_by_game_and_hull() {
        let path = file_for("GS3:Nisugi", "Man O' War");
        assert_eq!(
            path.file_name().and_then(|name| name.to_str()),
            Some("sea-gs3-man_o_war.jsonl")
        );
        assert_eq!(
            file_for("GST:Nisugi", "Sloop")
                .file_name()
                .and_then(|n| n.to_str()),
            Some("sea-gst-sloop.jsonl")
        );
    }

    #[test]
    fn a_sea_is_meant_in_any_case() {
        let ocean = hydra_map::ocean().as_ref().expect("the tables read");
        let log = Log::default();
        assert_eq!(
            sea_named(ocean, &log, "kestrel sea").as_deref(),
            Some("Kestrel Sea")
        );
        assert_eq!(sea_named(ocean, &log, "nowhere"), None);
    }
}
