//! Experience tracked, passively: nothing is ever sent to the game.
//!
//! The mind-state bar the game sends on every absorption pulse carries the
//! character's totals (experience, ascension experience, the field pool,
//! what is left to the next level) and which bonuses are on. The model keeps
//! the latest; this crate keeps the history. Each bar whose totals moved
//! becomes one pulse row in the ledger, with the gain, the bonuses and the
//! mind's fullness as the bar said them. Values the game states only in a
//! report's text (Voln favor, a profession's resource points) are taken down
//! whenever they cross the stream and have changed.
//!
//! - [`tracker`]: what a look at the state yields, pure.
//! - [`recorder`]: the task on a session that looks and writes.
//! - [`levels`]: the experience each level takes.
//! - [`report`]: lines from rows.
//! - [`command`]: `.exp`, parsed and answered.

pub mod catalog;
pub mod command;
pub mod levels;
pub mod recorder;
pub mod report;
pub mod tracker;

pub use catalog::{CATALOG, Entry, Takes};
pub use command::{Asked, HELP, answer, parse, read, run};
pub use recorder::{names_a_snapshot, start};
pub use tracker::{BOUNTY_WINDOW, Tracker};
