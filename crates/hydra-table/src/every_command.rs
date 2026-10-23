//! `.every`: a line of the player's own sent again and again on a clock, as
//! if typed each time. `.every 30 whisper sugiin I'm still here` sends it
//! at once and every 30 seconds after, until `.every off`, `.stop`, or the
//! session's end. The time is read as `.timer` reads one: seconds, or
//! minutes and seconds (`30`, `90s`, `5m`, `1m30s`), never under
//! [`FLOOR`] seconds. One a character: a new `.every` takes the place of the
//! one running. `.every` alone says what is sent, and how often.
//!
//! The line can be anything typed, Hydra's commands among them, but never
//! `.every` itself. While the app on a phone is frozen nothing is sent; the
//! next goes as it wakes, not every one missed.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use hydra_session::claimant::Claimed;
use hydra_session::{Notice, NoticeKind, Origin, Outcome, SessionHandle};
use tokio::time::MissedTickBehavior;
use tokio_util::sync::CancellationToken;

use crate::commands::Handler;

/// The shortest time between two sends: a slip of the fingers never floods
/// the game.
const FLOOR: u32 = 1;

/// How long one send waits to be written.
const DEADLINE: Duration = Duration::from_secs(10);

/// What `.every help` says.
const HELP: &[&str] = &[
    "every <time> <line>   send a line at once and again every <time>, as if typed: every 30 whisper sugiin I'm still here",
    "every off             stop it; stop does too",
    "every                 what is sent, and how often",
];

/// One character's line sent again and again.
struct Running {
    /// Which `.every` this is, so the one that ends takes off only itself.
    id: u64,
    stop: CancellationToken,
    line: String,
    seconds: u32,
}

type Repeats = Mutex<HashMap<String, Running>>;

fn repeats() -> &'static Repeats {
    static REPEATS: OnceLock<Repeats> = OnceLock::new();
    REPEATS.get_or_init(Repeats::default)
}

/// Each `.every` started, numbered.
static STARTED: AtomicU64 = AtomicU64::new(0);

/// Stop `roster_name`'s line sent again and again, if one is: whether one
/// was.
pub(crate) fn stop_every(roster_name: &str) -> bool {
    let Ok(mut running) = repeats().lock() else {
        return false;
    };
    running
        .remove(&roster_name.to_lowercase())
        .map(|running| running.stop.cancel())
        .is_some()
}

/// What an `.every` line asks.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    /// What is sent, and how often.
    Shown,
    Help,
    Off,
    /// `line` sent at once and every `seconds` after.
    Start {
        seconds: u32,
        line: String,
    },
    /// Not a line `.every` takes: why.
    Refused(String),
}

/// What `rest`, the words after `every`, asks.
fn asked(rest: &str) -> Asked {
    let rest = rest.trim();
    match rest.to_ascii_lowercase().as_str() {
        "" => return Asked::Shown,
        "help" => return Asked::Help,
        "off" | "stop" => return Asked::Off,
        _ => {}
    }
    let (time, line) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    let line = line.trim();
    let Some(seconds) = crate::timer_command::seconds(time) else {
        return Asked::Refused(format!(
            "Every: `{time}` is not a time: every 30 whisper sugiin I'm still here, or 90s, 5m, 1m30s."
        ));
    };
    if line.is_empty() {
        return Asked::Refused("Every: nothing to send; the line comes after the time.".to_owned());
    }
    if seconds < FLOOR {
        return Asked::Refused(format!("Every: at least {FLOOR} seconds apart."));
    }
    let first = line
        .trim_start_matches(|c: char| !c.is_alphanumeric())
        .split_whitespace()
        .next()
        .unwrap_or_default();
    if first.eq_ignore_ascii_case("every") {
        return Asked::Refused("Every: a line never sends .every again.".to_owned());
    }
    Asked::Start {
        seconds,
        line: line.to_owned(),
    }
}

/// `seconds` as `.every` says it: `30s`, `5m`, `1m30s`.
fn said(seconds: u32) -> String {
    match (seconds / 60, seconds % 60) {
        (0, s) => format!("{s}s"),
        (m, 0) => format!("{m}m"),
        (m, s) => format!("{m}m{s}s"),
    }
}

/// The `.every` family for the character the roster calls `roster_name`.
pub(crate) fn family(handle: SessionHandle, roster_name: String) -> Handler {
    Arc::new(move |line: &str, _| {
        let line = line.trim();
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        if !word.eq_ignore_ascii_case("every") {
            return None;
        }
        let say = |kind, text: String| {
            handle.say(Notice::line(kind, text).answering());
        };
        match asked(rest) {
            Asked::Shown => say(NoticeKind::Info, shown(&roster_name)),
            Asked::Help => handle.say(
                Notice::table(
                    NoticeKind::Info,
                    HELP.iter().map(|&line| line.to_owned()).collect(),
                )
                .answering(),
            ),
            Asked::Off => say(
                NoticeKind::Info,
                if stop_every(&roster_name) {
                    "Every: stopped.".to_owned()
                } else {
                    "Every: nothing is being sent again.".to_owned()
                },
            ),
            Asked::Refused(why) => say(NoticeKind::Error, why),
            Asked::Start { seconds, line } => {
                say(
                    NoticeKind::Info,
                    format!("Every {}: {line}. every off stops it.", said(seconds)),
                );
                start(&handle, &roster_name, seconds, line);
            }
        }
        Some(Claimed::Done)
    })
}

/// What `roster_name` sends again and again, in words.
fn shown(roster_name: &str) -> String {
    repeats()
        .lock()
        .ok()
        .and_then(|running| {
            running
                .get(&roster_name.to_lowercase())
                .map(|running| format!("Every {}: {}.", said(running.seconds), running.line))
        })
        .unwrap_or_else(|| "Every: nothing is being sent again.".to_owned())
}

/// Send `line` on `handle` at once and every `seconds` after, in place of
/// what `roster_name` sent again before.
fn start(handle: &SessionHandle, roster_name: &str, seconds: u32, line: String) {
    let key = roster_name.to_lowercase();
    let id = STARTED.fetch_add(1, Ordering::Relaxed);
    let stop = CancellationToken::new();
    if let Ok(mut running) = repeats().lock()
        && let Some(was) = running.insert(
            key.clone(),
            Running {
                id,
                stop: stop.clone(),
                line: line.clone(),
                seconds,
            },
        )
    {
        was.stop.cancel();
    }
    let handle = handle.clone();
    crate::commands::spawn(async move {
        let mut beat = tokio::time::interval(Duration::from_secs(u64::from(seconds)));
        // Woken after a freeze: the next goes then, not every one missed.
        beat.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                () = stop.cancelled() => break,
                _ = beat.tick() => {}
            }
            if handle.send(&line, Origin::Player, DEADLINE).await == Outcome::Dead {
                break;
            }
        }
        // Ended on its own (the session's end): taken off, unless another
        // has taken its place.
        if let Ok(mut running) = repeats().lock()
            && running.get(&key).is_some_and(|running| running.id == id)
        {
            running.remove(&key);
        }
    });
}

#[cfg(test)]
mod tests {
    use hydra_net::AnsweringSource;
    use hydra_session::Session;

    use super::*;

    #[test]
    fn a_line_is_asked_with_its_time_first() {
        assert_eq!(
            asked("30 whisper sugiin I'm still here"),
            Asked::Start {
                seconds: 30,
                line: "whisper sugiin I'm still here".to_owned()
            }
        );
        assert_eq!(
            asked("1m30s look"),
            Asked::Start {
                seconds: 90,
                line: "look".to_owned()
            }
        );
        assert_eq!(asked(""), Asked::Shown);
        assert_eq!(asked("OFF"), Asked::Off);
        assert!(matches!(asked("soon look"), Asked::Refused(_)));
        assert!(matches!(asked("30"), Asked::Refused(_)));
        assert!(
            matches!(asked("0 look"), Asked::Refused(_)),
            "under the floor"
        );
        assert!(
            matches!(asked("30 .every 30 look"), Asked::Refused(_)),
            "never itself"
        );
    }

    #[test]
    fn a_time_is_said_as_it_is_typed() {
        assert_eq!(said(30), "30s");
        assert_eq!(said(300), "5m");
        assert_eq!(said(90), "1m30s");
    }

    /// Sent at once and again each time its time comes, until stopped.
    #[tokio::test(start_paused = true)]
    async fn a_line_is_sent_again_until_it_is_stopped() {
        let (source, game) = AnsweringSource::new(b"<prompt time=\"1000\">&gt;</prompt>\n");
        let session = Session::new(source);
        let handle = session.handle();
        let login = crate::account::Login {
            character: "Everyone".to_owned(),
            account: "a".to_owned(),
            game_code: "GSX".to_owned(),
        };
        let alone = crate::relay::alone(&handle, &login.game_code, &login.character);
        crate::commands::install(
            &handle,
            &login,
            alone,
            &crate::lich_command::Lichs::default(),
            hydra_session::stream_rules::StreamRules::default(),
        );
        let running = tokio::spawn(session.run());
        let wait = Duration::from_secs(5);
        tokio::time::sleep(Duration::from_millis(10)).await;
        let _ = handle
            .send(
                ".every 30 whisper sugiin I'm still here",
                Origin::Player,
                wait,
            )
            .await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(game.lines(), ["whisper sugiin I'm still here"], "at once");
        tokio::time::sleep(Duration::from_secs(30)).await;
        assert_eq!(game.lines().len(), 2, "and again: {:?}", game.lines());
        let _ = handle.send(".every off", Origin::Player, wait).await;
        tokio::time::sleep(Duration::from_secs(90)).await;
        assert_eq!(game.lines().len(), 2, "stopped: {:?}", game.lines());
        running.abort();
    }
}
