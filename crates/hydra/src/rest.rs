//! Hydra between its windows: the computer kept awake while a character
//! plays, and what Hydra holds in memory, written to the log each time what
//! it is doing changes.
//!
//! One look every few seconds at the board: how many characters play, and
//! whether the windows are open. Memory is said once that has held for two
//! looks, so a window's first frames or a login's burst have settled.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use hydra_gui::Sessions;
use hydra_session::State;

/// How often the board is looked at.
const LOOK_EVERY: Duration = Duration::from_secs(5);

/// What Hydra is doing, as memory is said against it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Doing {
    /// Characters not yet closed: connecting, playing or reconnecting.
    playing: usize,
    /// The windows are open.
    windows: bool,
}

/// Look at `sessions` for as long as the runtime runs: keep the computer
/// awake while a character plays, and say what Hydra holds in memory as
/// what it is doing changes. `windows` is whether they are open.
pub(crate) async fn watch(sessions: Sessions, windows: Arc<AtomicBool>) {
    let mut awake = Awake::default();
    let mut looks = tokio::time::interval(LOOK_EVERY);
    let mut seen: Option<Doing> = None;
    let mut said: Option<Doing> = None;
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
        };
        if seen == Some(now) && said != Some(now) {
            eprintln!("[hydra] memory: {}, {}", memory(), doing(now));
            said = Some(now);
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
    format!("{playing}, {windows}")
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
