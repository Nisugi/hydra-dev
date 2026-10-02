//! A character's log window: the player log read back (`plan/25` step 8).
//!
//! Blueprint: Cena's `cena-gui/src/logs.rs` and `logs/`.
//!
//! The author, 2026-09-29, showing Lichborne's viewer: *"I notice there is
//! no gui window in the plan"*. One window per character, its own viewport as
//! the settings menu is, opened from the play window's top bar and the hub
//! card. Three tabs: *Recent* (a day, whole), *Search* and *Export*, over
//! `hydra_session::player_log`'s reader, archive and export.
//!
//! # Reading is off the window's thread
//!
//! Every read runs on a blocking task of the runtime (`plan/25` §5), its
//! answer landing in the window's inbox and waking it. The writer flushes
//! every second, so a read sees all but the last second of a live session.
//! This file holds what the window shows and what it asks, and runs a read
//! ([`run`]) where it is told to; `draw.rs` draws it.
//!
//! # Filters, presets and *Dedup* are a reading view
//!
//! A line is shown when its **class** is ticked: the last part of its tag,
//! so `main/combat` is `combat` and `main` is `main` (`plan/25` step 2b: the
//! class is what our definitions made of the line). The presets tick a set
//! of classes, and *Dedup* folds a run of the same line into one with its
//! count. None of it changes what is read or counted (§1, the DR-speech
//! pitfall): an export writes every line of the ticked classes.

mod draw;
mod read;
mod view;
mod window;

#[cfg(test)]
pub(crate) use read::Reply;
pub(crate) use read::{Ask, run};
pub(crate) use view::{Preset, Shown, class, shown};
pub(crate) use window::{Logs, Tab, open_folder};

/// `mutex`'s value, even when a thread that held it panicked: a read is
/// only lines.
pub(crate) fn lock<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
