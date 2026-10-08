//! The room survey: every room the character can reach walked once,
//! asked what the game says of it, and logged, on a map of the survey's
//! own that owes nothing to the built-in one.
//!
//! - [`log`]: the run file, JSON Lines, and its records.
//! - [`probes`]: what each verb's reply says.
//! - [`graph`]: the rooms seen, the exits left, the edges walked.
//! - [`run`]: the walk itself.

pub mod graph;
pub mod log;
pub mod probes;
pub mod run;

pub use run::{Progress, Resume, Setting, Summary, Teller, survey};
