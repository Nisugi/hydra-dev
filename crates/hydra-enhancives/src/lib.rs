//! Enhancive items tracked: what `inventory enhancive list` says of each,
//! kept in the ledger whenever something of it changed, and reported on.
//!
//! An item charged by count loses a charge now and then while the
//! enhancives' benefits are on and the item is worn or held. The list is
//! the only place the game says how many are left, so the list is asked
//! for: once as the character is seated, once as it quits, and on an
//! interval while the benefits are on, each ask quiet and held back while
//! a fight is on, a hostile creature is in the room or roundtime runs. A
//! potion drunk and an armoire opened are read from the lines they say.
//!
//! - [`settings`]: the interval and the two thresholds, from the
//!   character's settings file.
//! - [`tracker`]: readings from lists, pure: what changed since the last.
//! - [`recorder`]: the task on a session that asks, hears and writes, and
//!   warns of an item under a threshold.
//! - [`report`]: `.enhancives`: each item's charges, rate and run-out day.
//! - [`catalog`]: the reports named, for a window that lists them.

pub mod catalog;
pub mod recorder;
pub mod report;
pub mod settings;
pub mod tracker;

pub use catalog::{CATALOG, Entry};
pub use recorder::{ask_list, start};
pub use report::{HELP, answer, answer_report, run, run_report};
pub use settings::{SECTION, Settings};
pub use tracker::Tracker;
