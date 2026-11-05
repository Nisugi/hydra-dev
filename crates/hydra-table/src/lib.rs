//! Hydra's table: every character's session in one host table, the roster
//! and the teams it starts from, the accounts and their passwords, and
//! Hydra's own commands on each character's command line. Whatever shows
//! the characters (the desktop's windows, the web page, a phone) seats
//! them from here through the board (`hydra_board`).
//!
//! Lich runs behind each character with the `lich` feature, on by default.
//! A build without it runs no Lich, and `.lich` says so.

pub mod account;
mod alias_clash;
mod alias_command;
mod bestiary_command;
mod caster_command;
pub mod commands;
pub mod connector;
mod cstats_command;
mod deposit_rule;
mod enhancives_command;
mod every_command;
mod exp_command;
mod highlight_command;
mod history;
mod hotbar_command;
mod inventory_command;
mod ledger;
#[cfg(feature = "lich")]
pub mod lich_command;
#[cfg(not(feature = "lich"))]
#[path = "lich_off.rs"]
pub mod lich_command;
mod lookout_command;
mod loot_command;
mod macro_command;
mod note_command;
pub mod pages;
mod push_command;
mod quick_command;
mod quit_rule;
pub mod recording;
pub mod relay;
pub mod reward_claim;
mod rewards_command;
pub mod roster;
mod rtprobe_command;
pub mod session;
mod silver_command;
mod sorter_command;
pub mod store_claim;
mod survey_command;
mod sync;
pub mod table;
mod targetid_command;
pub mod teams;
mod theme_command;
mod timer_command;
mod travel_command;
mod windows_command;

/// The version Hydra calls itself: Cargo's, unless the build was told
/// another in `HYDRA_VERSION` (`build.rs`). What `.version` says, and what
/// a newer release is looked for above.
pub const VERSION: &str = env!("HYDRA_VERSION");
