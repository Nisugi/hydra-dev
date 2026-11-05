//! `.timer`: a countdown of the player's own, by its name, typed, sent by
//! a key's macro, or put by a Lich alias or script.
//!
//! `.timer <name> <time>` starts it, or starts it again: the time is
//! seconds, or minutes and seconds (`90`, `90s`, `5m`, `1m30s`). `.timer
//! <name>` alone starts it for its default duration, as the highlight that
//! makes it a timer gives it. A list after either -- `active spell`,
//! `buff`, `debuff`, `cooldown`, `custom` -- is the one it shows in; none,
//! its highlight's, or the player's own. `.timer <name> off` clears it, and `.timer`
//! alone lists those running. It ends
//! by the game's clock, as a roundtime does, and is kept in the
//! character's state, where the Timers widget shows it with the effects.

use std::sync::Arc;

use hydra_model::GameState;
use hydra_model::state::custom_timers::List;
use hydra_protocol::Frame;
use hydra_session::claimant::Claimed;
use hydra_session::{Notice, NoticeKind, SessionHandle};

use crate::commands::Handler;

/// What `.timer help` says.
const HELP: &[&str] = &[
    "timer <name> <time>   a countdown of your own: 90, 90s, 5m or 1m30s; again, it starts over",
    "timer <name>          for its default duration, as its trigger gives it",
    "timer <name> 5m buff  shown with the buffs: active spell, buff, debuff, cooldown or custom",
    "timer <name> off      clears it",
    "timer                 the timers running, and what is left of each",
];

/// What a `.timer` line asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    /// The timers running.
    List,
    /// What it does.
    Help,
    /// Start `name`, `seconds` from now, in `list` when one was named.
    Start {
        name: String,
        seconds: u32,
        list: Option<List>,
    },
    /// Clear `name`.
    Off(String),
    /// Start `name` for its default duration, in `list` when one was named.
    Default { name: String, list: Option<List> },
}

/// `90`, `90s`, `5m` or `1m30s`, in seconds; none for anything else, or
/// nothing at all.
pub(crate) fn seconds(time: &str) -> Option<u32> {
    let time = time.trim().to_ascii_lowercase();
    if let Ok(seconds) = time.parse::<u32>() {
        return (seconds > 0).then_some(seconds);
    }
    let (minutes, rest) = match time.split_once('m') {
        Some((minutes, rest)) => (minutes.parse::<u32>().ok()?, rest),
        None => (0, time.as_str()),
    };
    let seconds = match rest.strip_suffix('s') {
        Some(seconds) => seconds.parse::<u32>().ok()?,
        None if rest.is_empty() => 0,
        None => return None,
    };
    let total = minutes.checked_mul(60)?.checked_add(seconds)?;
    (total > 0).then_some(total)
}

/// What `rest`, the line after `timer`, asks: the last word is the time,
/// or `off`, and the words before it the timer's name; with neither, the
/// whole of it is the name.
pub(crate) fn asked(rest: &str) -> Asked {
    let rest = rest.trim();
    if rest.is_empty() || rest.eq_ignore_ascii_case("list") {
        return Asked::List;
    }
    if rest.eq_ignore_ascii_case("help") {
        return Asked::Help;
    }
    if let Some(name) = rest
        .strip_suffix(" off")
        .or_else(|| rest.strip_suffix(" OFF"))
        .or_else(|| rest.strip_suffix(" Off"))
    {
        return Asked::Off(name.trim().to_owned());
    }
    // A list last: one word, or `active spell`.
    let (rest, list) = [2, 1]
        .into_iter()
        .find_map(|words| {
            let (front, back) = split_last(rest, words)?;
            Some((front, List::named(back)?))
        })
        .map_or((rest, None), |(front, list)| (front, Some(list)));
    match split_last(rest, 1) {
        Some((name, time)) if seconds(time).is_some() => Asked::Start {
            name: name.to_owned(),
            seconds: seconds(time).unwrap_or_default(),
            list,
        },
        _ => Asked::Default {
            name: rest.to_owned(),
            list,
        },
    }
}

/// `line` with its last `words` words apart from the rest, when there are
/// more than that many.
fn split_last(line: &str, words: usize) -> Option<(&str, &str)> {
    let mut at = line.len();
    for _ in 0..words {
        at = line[..at].trim_end().rfind(char::is_whitespace)?;
    }
    let front = line[..at].trim();
    (!front.is_empty()).then(|| (front, line[at..].trim()))
}

/// The default duration of the timer `name`, and its list, as the
/// highlights in the data folder that are `character`'s give them.
fn default_of(character: &str, name: &str) -> Option<(u32, List)> {
    let file = hydra_ui::highlight::HighlightFile::load(&crate::account::data_dir()).ok()?;
    hydra_ui::highlight::Matcher::new(&file, character)
        .0
        .timer_default(name)
}

/// The game's second now, as the state reckons it; this machine's clock
/// before the game has said.
fn now(state: &GameState) -> u32 {
    state.timer_ends_in(0)
}

/// `seconds` as the list says them: `1:30`, `45s`.
fn left(seconds: u32) -> String {
    if seconds >= 60 {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    } else {
        format!("{seconds}s")
    }
}

/// The timers in `state`, a line each, with what is left of them at `now`.
pub(crate) fn listed(state: &GameState, now: u32) -> Vec<String> {
    let width = state
        .custom_timers
        .iter()
        .map(|(name, _)| name.chars().count())
        .max()
        .unwrap_or(0);
    let lines: Vec<String> = state
        .custom_timers
        .iter()
        .map(|(name, ends)| match ends.checked_sub(now) {
            Some(rest) if rest > 0 => format!("{name:<width$}  {} left", left(rest)),
            _ => format!("{name:<width$}  done"),
        })
        .collect();
    if lines.is_empty() {
        vec!["No timers running. .timer <name> <time> starts one.".to_owned()]
    } else {
        lines
    }
}

/// The `.timer` family, for `character` (`GAME:Name`).
pub(crate) fn family(handle: SessionHandle, character: String) -> Handler {
    Arc::new(move |line: &str, _| {
        let line = line.trim();
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        if !word.eq_ignore_ascii_case("timer") {
            return None;
        }
        let asked = asked(rest);
        let handle = handle.clone();
        let character = character.clone();
        crate::commands::spawn(async move {
            let say = |kind, lines: Vec<String>| {
                handle.say(Notice::prose(kind, lines).answering());
            };
            // The usage and the listing have columns.
            let table = |lines: Vec<String>| {
                handle.say(crate::commands::table_or_help(lines, HELP).answering());
            };
            let Some(snapshot) = handle.snapshot().await else {
                return;
            };
            let state = &snapshot.state;
            let set = |id: String, value: u32, list: List| {
                handle.fold_in(vec![Frame::Timer {
                    id,
                    value,
                    category: Some(list.name().to_owned()),
                }])
            };
            let started = |name: &str, seconds: u32, list: List| {
                let shown = match list {
                    List::Custom => String::new(),
                    list => format!(", with the {}s", list.name()),
                };
                vec![format!("Timer {name}: {}{shown}.", left(seconds))]
            };
            match asked {
                Asked::List => table(listed(state, now(state))),
                Asked::Help => table(HELP.iter().map(|&line| line.to_owned()).collect()),
                Asked::Default { name, list } => match default_of(&character, &name) {
                    Some((seconds, own)) => {
                        let list = list.unwrap_or(own);
                        if set(name.clone(), state.timer_ends_in(seconds), list) {
                            say(NoticeKind::Info, started(&name, seconds, list));
                        }
                    }
                    None => say(
                        NoticeKind::Warn,
                        vec![format!(
                            "Timer {name} has no default duration: .timer {name} <time>, as 90, 5m or 1m30s; or give a trigger the timer {name} and its duration."
                        )],
                    ),
                },
                Asked::Off(name) => {
                    let kept = state.custom_timers.get(&name).is_some();
                    if !kept {
                        say(
                            NoticeKind::Info,
                            vec![format!("No timer {name} is running.")],
                        );
                    } else if set(name.clone(), 0, List::Custom) {
                        say(NoticeKind::Info, vec![format!("Timer {name}: cleared.")]);
                    }
                }
                Asked::Start {
                    name,
                    seconds,
                    list,
                } => {
                    let list = list
                        .or_else(|| default_of(&character, &name).map(|(_, list)| list))
                        .unwrap_or_default();
                    if set(name.clone(), state.timer_ends_in(seconds), list) {
                        say(NoticeKind::Info, started(&name, seconds, list));
                    }
                }
            }
        });
        Some(Claimed::Done)
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use hydra_session::Origin;

    use super::*;

    #[test]
    fn a_time_is_seconds_or_minutes_and_seconds() {
        for (time, want) in [
            ("90", Some(90)),
            ("90s", Some(90)),
            ("5m", Some(300)),
            ("1m30s", Some(90)),
            ("1M30S", Some(90)),
            ("0", None),
            ("soon", None),
            ("1h", None),
            ("m", None),
        ] {
            assert_eq!(seconds(time), want, "{time}");
        }
    }

    /// The time is last, or a list after it, or `off`; the words before
    /// are the name, which may be more than one.
    #[test]
    fn a_line_names_its_timer_then_its_time() {
        let start = |name: &str, seconds, list| Asked::Start {
            name: name.to_owned(),
            seconds,
            list,
        };
        let default = |name: &str, list| Asked::Default {
            name: name.to_owned(),
            list,
        };
        assert_eq!(asked(""), Asked::List);
        assert_eq!(asked("help"), Asked::Help);
        assert_eq!(asked("dark cata 5m"), start("dark cata", 300, None));
        assert_eq!(
            asked("dark cata 5m buff"),
            start("dark cata", 300, Some(List::Buffs))
        );
        assert_eq!(
            asked("cata 90 active spell"),
            start("cata", 90, Some(List::ActiveSpells))
        );
        assert_eq!(asked("cata off"), Asked::Off("cata".to_owned()));
        assert_eq!(asked("cata"), default("cata", None));
        assert_eq!(asked("dark cata"), default("dark cata", None));
        assert_eq!(asked("stun debuff"), default("stun", Some(List::Debuffs)));
    }

    #[test]
    fn the_list_says_what_is_left() {
        let mut state = GameState::default();
        for (id, value) in [("cata", 1_090), ("sigil", 1_030), ("ward", 900)] {
            state.apply(&Frame::Timer {
                id: id.to_owned(),
                value,
                category: None,
            });
        }
        assert_eq!(
            listed(&state, 1_000),
            ["cata   1:30 left", "sigil  30s left", "ward   done"],
            "a column for the names, one for what is left"
        );
        assert_eq!(listed(&GameState::default(), 1_000).len(), 1);
    }

    /// `.timer cata 90`, typed or put by a script, sets the timer the
    /// widgets read; `off` clears it; nothing reaches the game.
    #[tokio::test(start_paused = true)]
    async fn timer_sets_and_clears_the_players_timer() {
        use hydra_net::AnsweringSource;
        use hydra_session::Session;
        let (source, game) = AnsweringSource::new(b"<prompt time=\"1000\">&gt;</prompt>\n");
        let session = Session::new(source);
        let handle = session.handle();
        let login = crate::account::Login {
            character: "Ashryn".to_owned(),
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
        tokio::time::sleep(Duration::from_millis(10)).await;
        let _ = handle.send(".timer cata 90", Origin::Lich, wait).await;
        tokio::time::sleep(Duration::from_millis(10)).await;
        let state = handle.snapshot().await.expect("a snapshot").state;
        let ends = state.custom_timers.get("cata").expect("set");
        assert!(ends > 90, "{ends}");
        let _ = handle.send(".timer cata off", Origin::Player, wait).await;
        tokio::time::sleep(Duration::from_millis(10)).await;
        let state = handle.snapshot().await.expect("a snapshot").state;
        assert_eq!(state.custom_timers.get("cata"), None);
        assert!(game.lines().is_empty(), "{:?}", game.lines());
        running.abort();
    }
}
