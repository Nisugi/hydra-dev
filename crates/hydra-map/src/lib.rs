//! The map, for the minimap: hydra-mapper's `gs.map` built in, each of its
//! areas laid out by hydra-mapper's engine and kept ([`Atlas`]), each
//! character followed across them ([`Follower`]), and what the minimap
//! draws ([`MinimapView`], [`MapScene`]). Display only: travel comes once
//! the front end is done (the author, 2026-10-02).
//!
//! Blueprint: Cena's `crates/cena/src/atlas/` and `map_context.rs`, and
//! `cena-ui/src/map_scene.rs`; the map, its decoder and its locator are
//! Cena's `cena-map`, which the engine reads too (the author, 2026-10-03:
//! use them as they are).

mod atlas;
mod follow;
mod lay;
mod next_door;
mod room;
mod scene;

use std::path::Path;
use std::sync::Arc;

pub use atlas::{Atlas, Waiting};
pub use cena_map::{Map, RoomId};
pub use follow::{Follower, room_of};
pub use room::described;
pub use scene::{
    EdgeKind, MapScene, MinimapView, NextDoor, SceneDoor, SceneEdge, SceneLabel, SceneRoom,
};

/// The variable naming a map file to use in place of the one built in: a
/// map being curated in the mapper.
pub const MAP_ENV: &str = "HYDRA_MAP";

/// The map, and the fingerprint of its bytes the layout cache is kept by.
#[derive(Debug)]
pub struct Loaded {
    /// The map.
    pub map: Arc<Map>,
    /// A fingerprint of its bytes, in hex.
    pub hash: String,
}

/// The map: the file [`MAP_ENV`] names, else the one built in.
///
/// # Errors
///
/// The file cannot be read, or is not a map.
pub fn load() -> Result<Loaded, String> {
    match std::env::var_os(MAP_ENV) {
        Some(path) => {
            let bytes = std::fs::read(&path)
                .map_err(|why| format!("{} cannot be read: {why}", Path::new(&path).display()))?;
            decode(&bytes)
        }
        None => decode(cena_gs_map::GS_MAP),
    }
}

/// The map in `bytes`.
///
/// # Errors
///
/// It is not a map.
pub fn decode(bytes: &[u8]) -> Result<Loaded, String> {
    let map =
        cena_map::binary::decode(bytes).map_err(|why| format!("the map cannot be used: {why}"))?;
    Ok(Loaded {
        map: Arc::new(map),
        hash: fingerprint(bytes),
    })
}

/// FNV-1a over `bytes`, as 16 hex digits: enough to tell one map file from
/// another for the cache, with no crate for it.
fn fingerprint(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_map_decodes_and_a_bad_one_is_refused() {
        let loaded = decode(cena_gs_map::GS_MAP).expect("the built-in map");
        assert!(
            loaded.map.rooms().len() > 30_000,
            "{}",
            loaded.map.rooms().len()
        );
        assert_eq!(loaded.hash.len(), 16);
        assert!(decode(b"not a map").is_err());
        assert_ne!(fingerprint(b"a"), fingerprint(b"b"));
    }
}
