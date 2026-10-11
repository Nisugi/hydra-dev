//! Hydra between its windows: the computer kept awake while a character
//! plays, and what Hydra holds in memory, written to the log each time what
//! it is doing changes, and every minute while characters play. A build with
//! `measure` says what each part of Hydra holds as well (`hydra_mem`).
//!
//! One look every few seconds at the board: how many characters play,
//! whether the windows are open, how many terminals are attached, and how
//! many maps are held laid out
//! (`hydra_map::Atlas::held`). Memory is said once that has held for two
//! looks, so a window's first frames or a login's burst have settled.
//!
//! Hydra starts fresh once it has rested with nothing playing for the
//! setting's time (`hydra_board::starts_fresh_after`), a minute unless
//! chosen, after a character has played or the windows have been open
//! ([`until_fresh`]): what play read in, the graphics driver the windows
//! started, and what the allocator kept are given back only when the
//! process ends. A process that has done neither since it started holds
//! nothing to give back, and rests on. Nor does it start fresh while a
//! terminal is attached: that is a window too.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use hydra_board::{Seat, Sessions};
use hydra_session::State;

/// How often the board is looked at.
const LOOK_EVERY: Duration = Duration::from_secs(5);

/// How often memory is said again while characters play and nothing else
/// changes: what grows in play shows.
const SAY_AGAIN: Duration = Duration::from_mins(1);

/// What Hydra is doing, as memory is said against it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Doing {
    /// Characters not yet closed: connecting, playing or reconnecting.
    playing: usize,
    /// The windows are open.
    windows: bool,
    /// Terminals attached.
    terminals: usize,
    /// Maps held laid out, each a whole map's areas.
    maps: usize,
}

/// Look at `sessions` for as long as the runtime runs: keep the computer
/// awake while a character plays, and say what Hydra holds in memory as
/// what it is doing changes, and every [`SAY_AGAIN`] while characters play.
/// `windows` is whether they are open.
pub(crate) async fn watch(sessions: Sessions, windows: Arc<AtomicBool>) {
    let mut awake = Awake::default();
    let mut looks = tokio::time::interval(LOOK_EVERY);
    let mut seen: Option<Doing> = None;
    let mut said: Option<(Doing, Instant)> = None;
    loop {
        looks.tick().await;
        let playing = playing(&sessions.glance(Instant::now()).seats);
        awake.want(playing > 0);
        let now = Doing {
            playing,
            windows: windows.load(Ordering::Relaxed),
            terminals: sessions.wake().terminals(),
            maps: hydra_map::Atlas::held(),
        };
        let due = match said {
            None => true,
            Some((was, at)) => was != now || (playing > 0 && at.elapsed() >= SAY_AGAIN),
        };
        if seen == Some(now) && due {
            eprintln!("[hydra] memory: {}, {}", memory(), doing(now));
            if let Some(parts) = hydra_mem::held() {
                eprintln!("[hydra] memory by part: {parts}");
            }
            said = Some((now, Instant::now()));
        }
        seen = Some(now);
    }
}

/// The characters of `seats` not yet closed: connecting, playing or
/// reconnecting.
fn playing(seats: &[Arc<Seat>]) -> usize {
    seats
        .iter()
        .filter(|seat| seat.lifecycle() != State::Closed)
        .count()
}

/// Resolve once it is time for Hydra to start fresh, looking at `sessions`
/// every few seconds: called while no window is open, `used` whether they
/// have been in this run. Never while the setting kept in `data`, the data
/// folder, says never.
pub(crate) async fn until_fresh(sessions: &Sessions, data: &Path, used: bool) {
    let mut fresh = Fresh {
        used,
        idle_since: None,
    };
    let mut looks = tokio::time::interval(LOOK_EVERY);
    loop {
        looks.tick().await;
        let seats = sessions.glance(Instant::now()).seats;
        let looked = (seats.len(), playing(&seats), sessions.wake().terminals());
        if fresh.due(looked, Instant::now(), || {
            hydra_board::starts_fresh_after(data)
        }) {
            return;
        }
    }
}

/// When Hydra starts fresh, as the looks at the board go.
#[derive(Debug)]
struct Fresh {
    /// A character has been seated, or the windows open, or a terminal
    /// attached, in this run.
    used: bool,
    /// Since when nothing has played.
    idle_since: Option<Instant>,
}

impl Fresh {
    /// Whether it is time, at `now`, with `seated` characters on the board,
    /// `playing` of them not yet closed, and `attached` terminals: once
    /// nothing has played and no terminal has been attached for what
    /// `after` says (`None`, never), after something has.
    fn due(
        &mut self,
        (seated, playing, attached): (usize, usize, usize),
        now: Instant,
        after: impl FnOnce() -> Option<Duration>,
    ) -> bool {
        self.used |= seated > 0 || attached > 0;
        if playing > 0 || attached > 0 {
            self.idle_since = None;
            return false;
        }
        if !self.used {
            return false;
        }
        let since = *self.idle_since.get_or_insert(now);
        after().is_some_and(|after| now.saturating_duration_since(since) >= after)
    }
}

/// What Hydra holds in memory, in words.
fn memory() -> String {
    let Some(stats) = memory_stats::memory_stats() else {
        return "not known".to_owned();
    };
    let mb = |bytes: usize| bytes / (1024 * 1024);
    if cfg!(windows) {
        // On Windows the "virtual" figure is the commit charge: the private
        // memory Task Manager's Commit size column shows.
        format!(
            "{} MB committed, {} MB in RAM",
            mb(stats.virtual_mem),
            mb(stats.physical_mem)
        )
    } else {
        format!("{} MB in RAM", mb(stats.physical_mem))
    }
}

/// What Hydra is doing, in words.
fn doing(now: Doing) -> String {
    let playing = match now.playing {
        0 => "no character playing".to_owned(),
        1 => "1 character playing".to_owned(),
        n => format!("{n} characters playing"),
    };
    let windows = if now.windows {
        "the windows open"
    } else {
        "no window open"
    };
    let terminals = match now.terminals {
        0 => String::new(),
        1 => ", 1 terminal attached".to_owned(),
        n => format!(", {n} terminals attached"),
    };
    let maps = match now.maps {
        0 => String::new(),
        1 => ", the map laid out".to_owned(),
        n => format!(", the map laid out {n} times"),
    };
    format!("{playing}, {windows}{terminals}{maps}")
}

/// The computer kept from sleeping while it is wanted: on Windows a power
/// request, which lets the display sleep but not the computer.
#[derive(Default)]
struct Awake {
    #[cfg(windows)]
    held: Option<insomnia::platform::Lock>,
    /// The system refused, and was said to have: not asked again until
    /// the computer is let sleep.
    #[cfg(windows)]
    refused: bool,
}

impl Awake {
    /// Keep the computer awake, or let it sleep.
    #[cfg(windows)]
    fn want(&mut self, wanted: bool) {
        use insomnia::InhibitionManager as _;
        if !wanted {
            self.refused = false;
            if self.held.take().is_some() {
                eprintln!("[hydra] no character is playing: the computer may sleep");
            }
            return;
        }
        if self.held.is_some() || self.refused {
            return;
        }
        let asked = insomnia::manager().and_then(|manager| {
            manager.lock(
                insomnia::EnumSet::only(insomnia::LockType::AutomaticSuspend),
                "Hydra",
                "characters are playing",
            )
        });
        match asked {
            Ok(lock) => {
                self.held = Some(lock);
                eprintln!("[hydra] the computer is kept awake while characters play");
            }
            Err(why) => {
                self.refused = true;
                eprintln!("[hydra] the computer cannot be kept awake: {why}");
            }
        }
    }

    /// Nothing to keep awake on this system yet.
    #[cfg(not(windows))]
    #[expect(
        clippy::unused_self,
        reason = "the Windows build holds its request here"
    )]
    fn want(&mut self, _wanted: bool) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Option<Duration> = Some(Duration::from_mins(1));

    fn fresh(used: bool) -> Fresh {
        Fresh {
            used,
            idle_since: None,
        }
    }

    /// A minute after the last character closed, not before; a character
    /// playing again starts the minute over.
    #[test]
    fn hydra_starts_fresh_a_minute_after_the_last_character_closes() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut fresh = fresh(false);
        assert!(!fresh.due((2, 2, 0), at(0), || MINUTE), "playing");
        assert!(!fresh.due((2, 0, 0), at(10), || MINUTE), "closed just now");
        assert!(
            !fresh.due((2, 1, 0), at(40), || MINUTE),
            "one started again"
        );
        assert!(!fresh.due((2, 0, 0), at(50), || MINUTE));
        assert!(!fresh.due((2, 0, 0), at(105), || MINUTE), "55 seconds");
        assert!(fresh.due((2, 0, 0), at(110), || MINUTE), "a minute");
    }

    /// A process that has had no character and no window holds nothing to
    /// give back; one whose windows were open does.
    #[test]
    fn only_a_hydra_that_was_used_starts_fresh() {
        let start = Instant::now();
        let mut unused = fresh(false);
        assert!(!unused.due((0, 0, 0), start, || MINUTE));
        assert!(!unused.due((0, 0, 0), start + Duration::from_hours(1), || MINUTE));
        let mut windows_were_open = fresh(true);
        assert!(!windows_were_open.due((0, 0, 0), start, || MINUTE));
        assert!(windows_were_open.due((0, 0, 0), start + Duration::from_mins(1), || MINUTE));
    }

    /// Never while a terminal is attached, characters playing or not; a
    /// terminal attached counts as having been used.
    #[test]
    fn never_while_a_terminal_is_attached() {
        let start = Instant::now();
        let mut fresh = fresh(false);
        assert!(!fresh.due((0, 0, 1), start, || MINUTE));
        assert!(!fresh.due((0, 0, 1), start + Duration::from_hours(1), || MINUTE));
        assert!(
            !fresh.due((0, 0, 0), start + Duration::from_hours(1), || MINUTE),
            "just left"
        );
        assert!(fresh.due((0, 0, 0), start + Duration::from_mins(61), || MINUTE));
    }

    /// The setting at 0, never.
    #[test]
    fn never_while_the_setting_says_never() {
        let start = Instant::now();
        let mut fresh = fresh(true);
        assert!(!fresh.due((1, 0, 0), start, || None));
        assert!(!fresh.due((1, 0, 0), start + Duration::from_hours(5), || None));
    }
}
