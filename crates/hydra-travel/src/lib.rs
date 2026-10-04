//! Travel: Hydra's go2 (the author, 2026-10-03: *"It is meant to replace go2
//! and the stringprocs in the lich's mapdb"*). Every crossing the map holds
//! is to be walked -- plain exits, the converted stringprocs, and every named
//! routine -- and [`coverage`] counts what is not walked yet, down to none.
//!
//! Built in stages, each run live before the next (the author's process):
//! this is **stage 1, the route shown**: nothing here sends the game
//! anything.
//!
//! - [`facts`]: what the map may ask of a character, read from its model
//!   ([`knows`]: the spells it knows and can pay for).
//! - [`settings`]: the travel settings, on the character's Travel page.
//! - [`file`]: `travel.json` -- memories, the last room, and saved targets.
//! - [`route`]: where a target is, the way there, and go2's list of places.
//! - [`command`]: what the player types, go2's own words.
//!
//! Blueprint: Cena's `cena-behavior/src/travel/` (`facts.rs`, `knows.rs`,
//! `itinerary.rs`, `command.rs`, `settings.rs`) and
//! `cena-session/src/travel_store.rs`; Cena `plan/21` section 4 and
//! `plan/24`. The map, its conditions and its pathfinder are Cena's
//! `cena-map`, which the minimap already reads.

pub mod command;
pub mod coverage;
pub mod facts;
pub mod file;
mod knows;
pub mod route;
pub mod settings;
pub mod walk;

pub use cena_map::{Map, RoomId, Uid, Walker};
pub use hydra_map::shared as shared_map;
