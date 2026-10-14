//! Combat recorded, passively: nothing is ever sent to the game.
//!
//! The combat reader in the model assembles each chunk's attacks (their
//! rolls, flares, hits and crits) and the facts beside them (statuses,
//! spell losses, stuns, deaths). This crate writes them to the ledger as
//! hunts: a hunt opens at the first combat event and closes after
//! [`IDLE_TIMEOUT`] seconds without one, stamped at the last event's time,
//! so time in town never pads it. `ours` on an attack or flare is the
//! reader's word; `kill_credit` says how a creature's killer was chosen.
//!
//! - [`recorder`]: the facts into rows, on a connection of its own.
//! - [`task`]: the recorder on a session, and its idle clock.
//! - [`report`]: the hunts and their numbers, as lines.
//! - [`detail`]: the feeds and the trees: attacks and creatures one by one.
//! - [`analytics`]: flares, defences, HP, control, aim, efficiency, compared.
//! - [`command`]: `.cstats`, parsed and answered.

pub mod analytics;
pub mod command;
pub mod detail;
pub mod recorder;
pub mod report;
pub mod task;

pub use command::{Asked, HELP, answer, parse};
pub use recorder::{IDLE_TIMEOUT, Recorder};
pub use report::{link, linked, quick_actions, visible};
pub use task::{Teller, start};
