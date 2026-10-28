//! Silver and bounty points, recorded passively: nothing is ever sent to the
//! game.
//!
//! The bank's teller states every deposit and withdrawal, a note's
//! surcharge, and a locksmith his fee; the bounty office states the points
//! a task earned. This crate hears those lines, keeps one row each in the
//! ledger, and sums a day's on request. A note withdrawal names no amount,
//! so the `withdraw` line typed just before gives it.
//!
//! - [`parse`]: the lines, pure.
//! - [`watcher`]: lines in, transactions heard out.
//! - [`catalog`]: the reports named, for a window that lists them.
//! - [`recorder`]: the task on a session that hears and writes.
//! - [`report`]: lines from rows, and `.silver`.

pub mod catalog;
pub mod parse;
pub mod recorder;
pub mod report;
pub mod watcher;

pub use catalog::{CATALOG, Entry};
pub use recorder::start;
pub use report::{HELP, answer, run};
pub use watcher::{Heard, Watcher};
