//! `.survey`: the room survey on the command line (`hydra-survey`). One
//! survey per character; `.survey stop` and `.stop` end it after the
//! command under way, and `.survey resume` picks it up from its log.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use hydra_session::claimant::Claimed;
use hydra_session::{Notice, NoticeKind, SessionHandle};
use hydra_survey::{Progress, Resume, Setting, Summary};
use tokio_util::sync::CancellationToken;

use crate::commands::Handler;

mod sea;

/// Where the run files go, under the data folder.
const FOLDER: &str = "survey";

/// Rooms between one progress line and the next.
const TOLD_EVERY: usize = 10;

/// `.survey help`.
const HELP: &[&str] = &[
    "survey start             start a new run from this room: every exit of every room, once each way",
    "survey resume [<file>]   go on with the newest run of this character's, or that file",
    "survey status            where it is: rooms, exits left, the last room entered",
    "survey stop              stop after the command under way; resume picks it up",
    "                         (the run is survey-<name>-<stamp>.jsonl in the data folder's survey/)",
    "survey sea               at sea, aboard: time 40 moves in every sea, nearest first, no wind",
    "survey sea <sea>         the same in that one sea",
    "survey sea status        each sea's moves so far, and what is left",
    "survey sea fresh         put this ship's sea survey aside and start over (the old file is kept)",
    "                         (one file a game and hull: sea-<game>-<hull>.jsonl in survey/)",
];

/// What a running survey says of itself.
#[derive(Clone, Debug, Default)]
struct Status {
    path: Option<PathBuf>,
    rooms: usize,
    untried: usize,
    last: Option<(String, String)>,
    notes: Vec<String>,
}

/// One character's survey under way.
struct Running {
    /// Which run this is: a run ending takes off its own entry alone, not
    /// one started in its place while it was winding down.
    id: u64,
    stop: CancellationToken,
    status: Arc<Mutex<Status>>,
}

type Surveys = Mutex<HashMap<String, Running>>;

/// How many runs have started: each the next id.
static STARTED: AtomicU64 = AtomicU64::new(0);

/// Register a run for `key`: its id, or `None` while one runs already.
fn register(key: &str, stop: &CancellationToken, status: &Arc<Mutex<Status>>) -> Option<u64> {
    let mut running = surveys().lock().ok()?;
    if running.contains_key(key) {
        return None;
    }
    let id = STARTED.fetch_add(1, Ordering::Relaxed);
    running.insert(
        key.to_owned(),
        Running {
            id,
            stop: stop.clone(),
            status: Arc::clone(status),
        },
    );
    Some(id)
}

/// Take the run `id` off `key`, if it is still the one registered.
fn unregister(key: &str, id: u64) {
    if let Ok(mut running) = surveys().lock()
        && running.get(key).is_some_and(|running| running.id == id)
    {
        running.remove(key);
    }
}

fn surveys() -> &'static Surveys {
    static SURVEYS: OnceLock<Surveys> = OnceLock::new();
    SURVEYS.get_or_init(Surveys::default)
}

/// Stop `roster_name`'s survey, if one runs: whether one did.
pub(crate) fn stop_survey(roster_name: &str) -> bool {
    let Ok(mut running) = surveys().lock() else {
        return false;
    };
    running
        .remove(&roster_name.to_lowercase())
        .map(|running| running.stop.cancel())
        .is_some()
}

/// The `.survey` family for the character the roster calls `roster_name`.
pub(crate) fn family(handle: SessionHandle, roster_name: String) -> Handler {
    Arc::new(move |line: &str, _| {
        let line = line.trim();
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        if !word.eq_ignore_ascii_case("survey") {
            return None;
        }
        let rest = rest.trim();
        let (sub, arg) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let notice = match sub.to_lowercase().as_str() {
            "" | "help" => Notice::help_table(NoticeKind::Info, HELP),
            "sea" => {
                sea::command(&handle, &roster_name, arg.trim());
                return Some(Claimed::Done);
            }
            "start" => start(&handle, &roster_name, Resume::New),
            "resume" if arg.is_empty() => start(&handle, &roster_name, Resume::Newest),
            "resume" => start(
                &handle,
                &roster_name,
                Resume::File(PathBuf::from(arg.trim())),
            ),
            "status" => status(&roster_name),
            "stop" => Notice::line(
                NoticeKind::Info,
                if stop_survey(&roster_name) {
                    "Survey: stopping after the command under way."
                } else {
                    "Survey: nothing is running."
                },
            ),
            other => Notice::line(
                NoticeKind::Error,
                format!("Survey: I do not know survey {other}. survey help lists what it takes."),
            ),
        };
        handle.say(notice.answering());
        Some(Claimed::Done)
    })
}

/// Start a run, or resume one.
fn start(handle: &SessionHandle, roster_name: &str, resume: Resume) -> Notice {
    let (server, character) = match crate::pages::who(roster_name) {
        Ok((_, name)) => (
            roster_name.split(':').next().unwrap_or_default().to_owned(),
            name.to_owned(),
        ),
        Err(why) => return Notice::line(NoticeKind::Error, format!("Survey: {why}")),
    };
    let key = roster_name.to_lowercase();
    let stop = CancellationToken::new();
    let status: Arc<Mutex<Status>> = Arc::default();
    let Some(id) = register(&key, &stop, &status) else {
        return Notice::line(
            NoticeKind::Warn,
            "Survey: one is running on this character; survey stop ends it.",
        );
    };
    let setting = Setting {
        dir: crate::account::data_dir().join(FOLDER),
        server,
        character,
        resume: resume.clone(),
    };
    let tell = teller(handle.clone(), Arc::clone(&status));
    let handle = handle.clone();
    crate::commands::spawn(async move {
        let ended = hydra_survey::survey(handle.clone(), setting, stop, tell).await;
        unregister(&key, id);
        let notice = match ended {
            Ok(summary) => Notice::line(NoticeKind::Info, ended_said(&summary)),
            Err(why) => Notice::line(NoticeKind::Error, format!("Survey: {why}")),
        };
        handle.say(notice.answering());
    });
    Notice::line(
        NoticeKind::Info,
        match resume {
            Resume::New => "Survey: started from this room.".to_owned(),
            Resume::Newest => "Survey: resuming the newest run.".to_owned(),
            Resume::File(path) => format!("Survey: resuming {}.", path.display()),
        },
    )
}

/// How a run ended, in a line.
fn ended_said(summary: &Summary) -> String {
    let how = if summary.done {
        "done: every exit tried"
    } else if summary.untried > 0 {
        "stopped with exits left (stuck, or told to); survey resume goes on"
    } else {
        "stopped"
    };
    format!(
        "Survey {how}: {} rooms, {} edges, {} exits left, in {}.",
        summary.rooms,
        summary.edges,
        summary.untried,
        summary.path.display()
    )
}

/// What the walk tells, kept for `.survey status` and said now and then.
fn teller(handle: SessionHandle, status: Arc<Mutex<Status>>) -> hydra_survey::Teller {
    Arc::new(move |progress: Progress| {
        let said = {
            let Ok(mut status) = status.lock() else {
                return;
            };
            match progress {
                Progress::Started { path, resumed } => {
                    let said = format!(
                        "Survey: {} {}.",
                        if resumed { "resumed from" } else { "writing" },
                        path.display()
                    );
                    status.path = Some(path);
                    Some(said)
                }
                Progress::Room {
                    sid,
                    title,
                    rooms,
                    untried,
                } => {
                    status.rooms = rooms;
                    status.untried = untried;
                    let said = (rooms % TOLD_EVERY == 0).then(|| {
                        format!("Survey: {rooms} rooms, {untried} exits left; at {title} ({sid}).")
                    });
                    status.last = Some((sid, title));
                    said
                }
                Progress::Died => Some("Survey: dead; healme.".to_owned()),
                Progress::Healed => Some("Survey: back, going on.".to_owned()),
                Progress::Note(note) => {
                    status.notes.push(note.clone());
                    Some(format!("Survey: {note}."))
                }
            }
        };
        if let Some(said) = said {
            handle.say(Notice::line(NoticeKind::Info, said).answering());
        }
    })
}

/// `.survey status`.
fn status(roster_name: &str) -> Notice {
    let Ok(running) = surveys().lock() else {
        return Notice::line(NoticeKind::Error, "Survey: its record is poisoned.");
    };
    let Some(running) = running.get(&roster_name.to_lowercase()) else {
        return Notice::line(NoticeKind::Info, "Survey: nothing is running.");
    };
    let Ok(status) = running.status.lock() else {
        return Notice::line(NoticeKind::Error, "Survey: its status is poisoned.");
    };
    let mut lines = vec![format!(
        "Survey: running; {} rooms, {} exits left.",
        status.rooms, status.untried
    )];
    if let Some((sid, title)) = &status.last {
        lines.push(format!("Last entered: {title} ({sid})."));
    }
    if let Some(path) = &status.path {
        lines.push(format!("Writing {}.", path.display()));
    }
    for note in &status.notes {
        lines.push(format!("Note: {note}."));
    }
    Notice::prose(NoticeKind::Info, lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A run stopped and another started in its place: the stopped run,
    /// ending after, takes off its own entry alone, and the new run stays
    /// registered, so `survey stop` still ends it.
    #[test]
    fn a_run_ending_late_leaves_the_run_in_its_place() {
        let key = "gs3:tester-late";
        let first = register(key, &CancellationToken::new(), &Arc::default()).expect("first");
        assert!(register(key, &CancellationToken::new(), &Arc::default()).is_none());
        assert!(stop_survey(key));
        let second = register(key, &CancellationToken::new(), &Arc::default()).expect("second");
        unregister(key, first);
        assert!(
            surveys()
                .lock()
                .unwrap()
                .get(key)
                .is_some_and(|r| r.id == second),
            "the second stays"
        );
        unregister(key, second);
        assert!(!stop_survey(key), "gone");
    }
}
