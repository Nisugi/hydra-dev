//! `.every`: lines of the player's own sent again and again on a clock, as
//! if typed each time. `.every 30 whisper sugiin I'm still here` sends it
//! at once and every 30 seconds after, until it is stopped, `.stop`, or the
//! session's end. The time is read as `.timer` reads one: seconds, or
//! minutes and seconds (`30`, `90s`, `5m`, `1m30s`), never under [`FLOOR`]
//! seconds.
//!
//! A character runs up to [`MOST`] at once, each numbered from 1, the
//! lowest free number first, and named when started `as` a name: `.every
//! as hb 5m health`. A line already running, or a name already used, is
//! started again in its place with the new time, never twice. `.every`
//! alone lists them; `.every off 2` or `.every off hb` stops one, `.every
//! off` every one.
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
use tokio::time::{Instant, MissedTickBehavior};
use tokio_util::sync::CancellationToken;

use crate::commands::Handler;

/// The shortest time between two sends: a slip of the fingers never floods
/// the game.
const FLOOR: u32 = 1;

/// The most a character runs at once.
const MOST: usize = 10;

/// How long one send waits to be written.
const DEADLINE: Duration = Duration::from_secs(10);

/// What `.every help` says.
const HELP: &[&str] = &[
    "every <time> <line>          send a line at once and again every <time>, as if typed: every 30 whisper sugiin I'm still here",
    "every as <name> <time> <line>  the same, named, to stop by its name",
    "every                        each one running: its number or name, how often, the line, and when it goes next",
    "every off <number|name>      stop that one",
    "every off                    stop every one; stop does too",
];

/// One line sent again and again.
struct Running {
    /// Which start this is, so the one that ends takes off only itself.
    id: u64,
    /// Its number among the character's.
    number: u32,
    /// Its name, when started with one.
    name: Option<String>,
    stop: CancellationToken,
    line: String,
    seconds: u32,
    /// When it was first sent: the next goes a whole number of `seconds`
    /// after.
    started: Instant,
}

impl Running {
    /// What it is called: its name, or its number.
    fn called(&self) -> String {
        self.name
            .clone()
            .unwrap_or_else(|| format!("#{}", self.number))
    }
}

/// Each character's, by its roster name in lower case, in their numbers'
/// order.
type Repeats = Mutex<HashMap<String, Vec<Running>>>;

fn repeats() -> &'static Repeats {
    static REPEATS: OnceLock<Repeats> = OnceLock::new();
    REPEATS.get_or_init(Repeats::default)
}

/// Each `.every` started, numbered.
static STARTED: AtomicU64 = AtomicU64::new(0);

/// Stop every line `roster_name` sends again and again: whether one was.
pub(crate) fn stop_every(roster_name: &str) -> bool {
    let Ok(mut running) = repeats().lock() else {
        return false;
    };
    let stopped = running
        .remove(&roster_name.to_lowercase())
        .unwrap_or_default();
    for running in &stopped {
        running.stop.cancel();
    }
    !stopped.is_empty()
}

/// What an `.every` line asks.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    /// Each one running.
    Shown,
    Help,
    /// Stop that one, by number or name; every one, for none.
    Off(Option<String>),
    /// `line` sent at once and every `seconds` after, named `name`.
    Start {
        name: Option<String>,
        seconds: u32,
        line: String,
    },
    /// Not a line `.every` takes: why.
    Refused(String),
}

/// What `rest`, the words after `every`, asks.
fn asked(rest: &str) -> Asked {
    let rest = rest.trim();
    let (first, after) = rest
        .split_once(char::is_whitespace)
        .map_or((rest, ""), |(first, after)| (first, after.trim()));
    match first.to_ascii_lowercase().as_str() {
        "" => return Asked::Shown,
        "help" if after.is_empty() => return Asked::Help,
        "off" | "stop" => {
            return Asked::Off(
                (!after.is_empty()).then(|| after.trim_start_matches('#').to_owned()),
            );
        }
        "as" => {
            let (name, rest) = after
                .split_once(char::is_whitespace)
                .map_or((after, ""), |(name, rest)| (name, rest.trim()));
            if name.is_empty()
                || name.chars().all(|c| c.is_ascii_digit())
                || !name
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
            {
                return Asked::Refused(
                    "Every: a name is one word, not a number: every as hb 5m health".to_owned(),
                );
            }
            return match timed(rest) {
                Asked::Start { seconds, line, .. } => Asked::Start {
                    name: Some(name.to_lowercase()),
                    seconds,
                    line,
                },
                other => other,
            };
        }
        _ => {}
    }
    timed(rest)
}

/// `rest`, a time and a line, as a start with no name.
fn timed(rest: &str) -> Asked {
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
        name: None,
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
            Asked::Shown => handle.say(
                Notice::prose(NoticeKind::Info, shown(&roster_name, Instant::now())).answering(),
            ),
            Asked::Help => handle.say(Notice::help_table(NoticeKind::Info, HELP).answering()),
            Asked::Off(None) => say(
                NoticeKind::Info,
                if stop_every(&roster_name) {
                    "Every: every one stopped.".to_owned()
                } else {
                    "Every: nothing is being sent again.".to_owned()
                },
            ),
            Asked::Off(Some(which)) => match stop_one(&roster_name, &which) {
                Some(stopped) => say(NoticeKind::Info, format!("Every {stopped}: stopped.")),
                None => say(
                    NoticeKind::Error,
                    format!("Every: none is called {which}. every lists them."),
                ),
            },
            Asked::Refused(why) => say(NoticeKind::Error, why),
            Asked::Start {
                name,
                seconds,
                line,
            } => match start(&handle, &roster_name, name, seconds, line.clone()) {
                Ok(called) => say(
                    NoticeKind::Info,
                    format!(
                        "Every {called}, {}: {line}. every off {} stops it.",
                        said(seconds),
                        called.trim_start_matches('#')
                    ),
                ),
                Err(why) => say(NoticeKind::Error, why),
            },
        }
        Some(Claimed::Done)
    })
}

/// Each line `roster_name` sends again and again, a line each, at `now`.
fn shown(roster_name: &str, now: Instant) -> Vec<String> {
    let Ok(running) = repeats().lock() else {
        return vec!["Every: nothing is being sent again.".to_owned()];
    };
    let Some(all) = running
        .get(&roster_name.to_lowercase())
        .filter(|all| !all.is_empty())
    else {
        return vec!["Every: nothing is being sent again.".to_owned()];
    };
    all.iter()
        .map(|running| {
            let period = u64::from(running.seconds);
            let gone = now.saturating_duration_since(running.started).as_secs() % period;
            let next = u32::try_from(period - gone).unwrap_or(running.seconds);
            format!(
                "{:<6} every {:<6} next in {:<6} {}",
                running.called(),
                said(running.seconds),
                said(next),
                running.line
            )
        })
        .collect()
}

/// Stop `roster_name`'s line called `which`, by number or name: what it was
/// called, when there was one.
fn stop_one(roster_name: &str, which: &str) -> Option<String> {
    let mut running = repeats().lock().ok()?;
    let all = running.get_mut(&roster_name.to_lowercase())?;
    let which = which.trim().to_lowercase();
    let at = all.iter().position(|running| {
        running.name.as_deref() == Some(which.as_str()) || running.number.to_string() == which
    })?;
    let stopped = all.remove(at);
    stopped.stop.cancel();
    Some(stopped.called())
}

/// Send `line` on `handle` at once and every `seconds` after, as one of
/// `roster_name`'s, named `name`: in place of the one already sending that
/// line or called that name, else under the lowest free number. What it is
/// called, or why it is not started.
/// Which one running `line` named `name` takes the place of, if one: by
/// its name when named, else by its line. A named one whose line another
/// of a different name already sends is refused, so two never share a
/// name and none is renamed or stopped unasked.
fn replaced(all: &[Running], name: Option<&str>, line: &str) -> Result<Option<usize>, String> {
    let Some(name) = name else {
        return Ok(all.iter().position(|running| running.line == line));
    };
    if let Some(other) = all
        .iter()
        .find(|running| running.line == line && running.name.as_deref() != Some(name))
    {
        let called = other.called();
        return Err(format!(
            "Every: {called} already sends {line}; every off {} first.",
            called.trim_start_matches('#')
        ));
    }
    Ok(all
        .iter()
        .position(|running| running.name.as_deref() == Some(name)))
}

fn start(
    handle: &SessionHandle,
    roster_name: &str,
    name: Option<String>,
    seconds: u32,
    line: String,
) -> Result<String, String> {
    let key = roster_name.to_lowercase();
    let id = STARTED.fetch_add(1, Ordering::Relaxed);
    let stop = CancellationToken::new();
    let called = {
        let mut running = repeats()
            .lock()
            .map_err(|_| "Every: its list could not be read.".to_owned())?;
        let all = running.entry(key.clone()).or_default();
        let same = replaced(all, name.as_deref(), &line)?;
        let (number, name) = match same {
            Some(at) => {
                let was = all.remove(at);
                was.stop.cancel();
                (was.number, name.or(was.name))
            }
            None if all.len() >= MOST => {
                return Err(format!(
                    "Every: {MOST} are sending already; every off <number> stops one."
                ));
            }
            None => {
                // One of the first MOST + 1 is free: fewer than MOST run.
                let number = (1..=u32::try_from(MOST + 1).unwrap_or(u32::MAX))
                    .find(|number| all.iter().all(|running| running.number != *number))
                    .unwrap_or(1);
                (number, name)
            }
        };
        let running = Running {
            id,
            number,
            name,
            stop: stop.clone(),
            line: line.clone(),
            seconds,
            started: Instant::now(),
        };
        let called = running.called();
        all.push(running);
        all.sort_by_key(|running| running.number);
        called
    };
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
            && let Some(all) = running.get_mut(&key)
        {
            all.retain(|running| running.id != id);
            if all.is_empty() {
                running.remove(&key);
            }
        }
    });
    Ok(called)
}

#[cfg(test)]
mod tests {
    use hydra_net::AnsweringSource;
    use hydra_session::Session;

    use super::*;

    fn start_of(seconds: u32, line: &str) -> Asked {
        Asked::Start {
            name: None,
            seconds,
            line: line.to_owned(),
        }
    }

    #[test]
    fn a_line_is_asked_with_its_time_first() {
        assert_eq!(
            asked("30 whisper sugiin I'm still here"),
            start_of(30, "whisper sugiin I'm still here")
        );
        assert_eq!(asked("1m30s look"), start_of(90, "look"));
        assert_eq!(
            asked("as HB 5m health"),
            Asked::Start {
                name: Some("hb".to_owned()),
                seconds: 300,
                line: "health".to_owned()
            }
        );
        assert_eq!(asked(""), Asked::Shown);
        assert_eq!(asked("OFF"), Asked::Off(None));
        assert_eq!(asked("off #2"), Asked::Off(Some("2".to_owned())));
        assert_eq!(asked("off hb"), Asked::Off(Some("hb".to_owned())));
        assert!(matches!(asked("soon look"), Asked::Refused(_)));
        assert!(matches!(asked("30"), Asked::Refused(_)));
        assert!(
            matches!(asked("as 3 30 look"), Asked::Refused(_)),
            "a name is no number"
        );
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

    fn running(number: u32, name: Option<&str>, line: &str) -> Running {
        Running {
            id: u64::from(number),
            number,
            name: name.map(str::to_owned),
            stop: CancellationToken::new(),
            line: line.to_owned(),
            seconds: 30,
            started: Instant::now(),
        }
    }

    /// A named one replaces only the one of its name; one whose line another
    /// name already sends is refused; an unnamed one replaces by its line.
    #[test]
    fn a_name_and_a_line_never_take_two_places() {
        let all = [
            running(1, Some("a"), "look"),
            running(2, Some("b"), "health"),
        ];
        assert_eq!(replaced(&all, Some("b"), "health"), Ok(Some(1)));
        assert_eq!(
            replaced(&all, Some("b"), "inventory"),
            Ok(Some(1)),
            "b's own line changed"
        );
        assert_eq!(
            replaced(&all, Some("b"), "look"),
            Err("Every: a already sends look; every off a first.".to_owned())
        );
        assert_eq!(replaced(&all, Some("c"), "wave"), Ok(None));
        assert_eq!(replaced(&all, None, "look"), Ok(Some(0)));
        let numbered = [running(3, None, "look")];
        assert_eq!(
            replaced(&numbered, Some("a"), "look"),
            Err("Every: #3 already sends look; every off 3 first.".to_owned())
        );
    }

    /// Several at once, each on its own clock: one stopped by number leaves
    /// the rest; the same line started again takes its own place; off stops
    /// every one.
    #[tokio::test(start_paused = true)]
    async fn several_lines_are_sent_again_until_they_are_stopped() {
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
            hydra_board::Wake::default(),
        );
        let running = tokio::spawn(session.run());
        let wait = Duration::from_secs(5);
        let typed = |line: &'static str| {
            let handle = handle.clone();
            async move {
                let _ = handle.send(line, Origin::Player, wait).await;
            }
        };
        let count = |what: &str| game.lines().iter().filter(|line| *line == what).count();
        tokio::time::sleep(Duration::from_millis(10)).await;
        typed(".every 30 look").await;
        typed(".every as hb 20 health").await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!((count("look"), count("health")), (1, 1), "each at once");
        tokio::time::sleep(Duration::from_secs(30)).await;
        assert_eq!(
            (count("look"), count("health")),
            (2, 2),
            "{:?}",
            game.lines()
        );
        assert_eq!(shown("GSX:Everyone", Instant::now()).len(), 2);
        // The same line again: in its own place, not a second.
        typed(".every 60 look").await;
        assert_eq!(shown("GSX:Everyone", Instant::now()).len(), 2);
        typed(".every off 1").await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        let looks = count("look");
        tokio::time::sleep(Duration::from_secs(70)).await;
        assert_eq!(count("look"), looks, "the first stopped");
        assert!(count("health") > 2, "the other runs on");
        typed(".every off").await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        let healths = count("health");
        tokio::time::sleep(Duration::from_mins(1)).await;
        assert_eq!(count("health"), healths, "every one stopped");
        running.abort();
    }
}
