//! The map, for the minimap: hydra-mapper's `gs.map` built in, each of its
//! areas laid out by hydra-mapper's engine and kept ([`Atlas`]), each
//! character followed across them ([`Follower`]), and what the minimap
//! draws ([`MinimapView`], [`MapScene`]). Loaded once for everyone who
//! asks ([`shared`]): the minimaps, and travel (`hydra-travel`); laid out
//! once for every window and terminal that draws it ([`laid`]).
//!
//! The map, its decoder and its locator come from the `cena-map` crate,
//! which the layout engine reads too.

mod atlas;
mod course;
mod follow;
mod laid;
mod lay;
mod next_door;
pub(crate) mod ocean;
pub mod overrides;
mod room;
mod sailing;
mod scene;
mod shown;

use std::path::Path;
use std::sync::{Arc, OnceLock};

pub use atlas::{Atlas, Waiting};
pub use cena_map::{Crossing, Map, Room, RoomId};
pub use course::{Course, Leg};
pub use follow::{Follower, PORTAL_NOUNS, WayOut, room_of, ways_out_of};
pub use laid::{Laid, Ready, laid, laid_again};
pub use ocean::{Bound, Heading, Ocean, OceanRoom, Port, ocean};
pub use overrides::{Overrides, filed_area, pocket};
pub use room::{Found, described, found};
pub use sailing::{Navigator, Sailing};
pub use scene::{
    ById, EdgeKind, MapScene, MinimapView, NextDoor, SceneDoor, SceneEdge, SceneLabel, SceneRoom,
};
pub use shown::{ShownCourse, ShownRoute, show_course, show_route, shown_course, shown_route};

/// The variable naming a map file to use in place of the one built in: a
/// map being curated in the mapper.
pub const MAP_ENV: &str = "HYDRA_MAP";

/// The map, and the fingerprint of its bytes the layout cache is kept by.
#[derive(Debug, Clone)]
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

/// The map, loaded the first time anyone asks and kept for the process:
/// [`load`]'s answer, shared by the minimaps and travel. Blocks while it
/// loads, so ask it off any thread that draws.
pub fn shared() -> &'static Result<Loaded, String> {
    static SHARED: OnceLock<Result<Loaded, String>> = OnceLock::new();
    SHARED.get_or_init(|| hydra_mem::part(hydra_mem::Part::Map, load))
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
