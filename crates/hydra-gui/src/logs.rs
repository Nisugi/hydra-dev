//! A character's log window: the player log read back.
//!
//! One window per character, its own viewport as the settings menu is,
//! opened from the play window's top bar and the hub card. Three tabs:
//! *Recent* (a day, whole), *Search* and *Export*, over
//! `hydra_session::player_log`'s reader, archive and export.
//!
//! # Reading is off the window's thread
//!
//! Every read runs on a blocking task of the runtime, its
//! answer landing in the window's inbox and waking it. The writer flushes
//! every second, so a read sees all but the last second of a live session.
//! This file holds what the window shows and what it asks, and runs a read
//! ([`run`]) where it is told to; `draw.rs` draws it.
//!
//! # Filters, presets, *Dedup* and *Show* are a reading view
//!
//! A line is shown when its **class** is ticked: the last part of its tag,
//! so `main/combat` is `combat` and `main` is `main` (the class is what
//! Hydra's definitions made of the line), and every command is `cmd`; a
//! command, also when its **sender** is ticked (`player`, `lich`...). The
//! presets tick a set of classes, and *Dedup* folds a run of the same line
//! into one with its count. *Show* chooses the parts of a line drawn: its
//! time, class, sender and links. None of it changes what is read or
//! counted: an export writes every line of the ticked classes and senders,
//! with the parts shown.
//!
//! The view is kept between openings, one for every character's window
//! ([`Remembered`]): a window opens on the last view changed.
//!
//! # Past lines in today's streams
//!
//! A line of the game's written with no class, before a stream rule that
//! takes it was made, is read back in the rule's stream: in a day, a
//! search, the lines around a result and an export alike
//! (`hydra_session::player_log::reader::sort_again`). The files are never
//! changed. A right-click on a line of the game's makes a rule from it,
//! brought to the Streams page (`crate::stream_editor`).
//!
//! # Find
//!
//! Ctrl+F in *Recent* opens a Find bar over the day's lines, as the play
//! window's does (`find.rs`); in *Search*, it takes the keyboard to the
//! search's field.
//!
//! # Search
//!
//! A search looks through the days chosen and the classes and senders
//! ticked, a page of a thousand lines at a time, and shows them a day at a
//! time. A result clicked shows the lines around it; *Show in day* takes
//! *Recent* to it (`around.rs`).

mod around;
mod draw;
mod find;
mod lines;
mod read;
mod remembered;
mod view;
mod window;

#[cfg(test)]
pub(crate) use read::Reply;
pub(crate) use read::{Ask, run};
pub(crate) use remembered::Remembered;
pub(crate) use view::{Preset, Show, class};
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
