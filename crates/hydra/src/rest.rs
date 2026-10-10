//! Hydra between its windows: the computer kept awake while a character
//! plays, and what Hydra holds in memory, written to the log each time what
//! it is doing changes, and every minute while characters play. A build with
//! `measure` says what each part of Hydra holds as well (`hydra_mem`).
//!
//! One look every few seconds at the board: how many characters play,
//! whether the windows are open, and how many maps are held laid out
//! (`hydra_map::Atlas::held`). Memory is said once that has held for two
//! looks, so a window's first frames or a login's burst have settled.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use hydra_board::Sessions;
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
        let playing = sessions
            .glance(Instant::now())
            .seats
            .iter()
            .filter(|seat| seat.lifecycle() != State::Closed)
            .count();
        awake.want(playing > 0);
        let now = Doing {
            playing,
            windows: windows.load(Ordering::Relaxed),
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
    let maps = match now.maps {
        0 => String::new(),
        1 => ", the map laid out".to_owned(),
        n => format!(", the map laid out {n} times"),
    };
    format!("{playing}, {windows}{maps}")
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
