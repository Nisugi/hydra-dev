//! Travel: walking a character anywhere the map can reach. Every crossing
//! the map holds is to be walked -- plain exits, lists of steps, and every
//! named routine -- and [`coverage`] counts what is not walked yet, down to
//! none.
//!
//! - [`facts`]: what the map may ask of a character, read from its model
//!   (`knows`: the spells it knows and can pay for).
//! - [`settings`]: the travel settings, on the character's Travel page.
//! - [`mod@file`]: `travel.json` -- memories, the last room, and saved targets.
//! - [`route`]: where a target is, the way there, and the list of places.
//! - [`command`]: what the player types: `.go2` and `.route2`.
//! - [`walk`]: the walk itself, and the driver that sends it to the game.
//!
//! The map, its conditions and its pathfinder come from the `cena-map`
//! crate, which the minimap reads too.

pub mod command;
pub mod coverage;
pub mod facts;
pub mod file;
mod knows;
pub mod route;
pub mod sail;
pub mod settings;
pub mod swim;
pub mod walk;

pub use cena_map::{Map, Room, RoomId, Target, Uid, Walker};
pub use hydra_map::shared as shared_map;
