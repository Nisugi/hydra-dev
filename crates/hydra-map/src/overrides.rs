//! The player's corrections to the map: rooms put in the area they belong
//! to, kept in a file of their own and laid over the built-in map before
//! the atlas lays it out.
//!
//! The map files rooms by area, and some are filed wrong: a shop in the
//! town next door, a pocket of rooms beyond a gate left in the area the
//! gate came from. The Explorer shows such an exit, into another area,
//! and the player corrects it: one room, or the whole pocket reachable
//! from it that is in that other area. The correction is kept here,
//! `map-overrides.json` in the data folder, by the room's number, and
//! applied to a copy of the map each time Hydra loads it, so the sheets
//! are laid out as corrected. *Export* writes the same corrections with
//! each room's game numbers, for the mapper to take into the curated map.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

use cena_map::{Map, Room, RoomId};
use serde::{Deserialize, Serialize};

/// The file, in the data folder.
pub const FILE: &str = "map-overrides.json";

/// What the export is written as, in the data folder.
pub const EXPORT: &str = "map-overrides-export.json";

/// The corrections: each room's area, by the room's number.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Overrides {
    /// The area each room is put in, by the map's number for the room.
    #[serde(default)]
    pub areas: BTreeMap<u32, String>,
}

impl Overrides {
    /// Read from `data`; none there, or one that cannot be read, is empty.
    #[must_use]
    pub fn load(data: &Path) -> Self {
        std::fs::read_to_string(data.join(FILE))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Written to `data`.
    ///
    /// # Errors
    ///
    /// The file cannot be written.
    pub fn save(&self, data: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|why| why.to_string())?;
        written(&data.join(FILE), text.as_bytes()).map_err(|why| why.to_string())
    }

    /// Whether anything is corrected.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.areas.is_empty()
    }

    /// A fingerprint of the corrections, for the atlas's cache: two sets
    /// of corrections lay the same area out the same when they agree on
    /// it, so each area is keyed by its own rooms.
    #[must_use]
    pub fn fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::hash::DefaultHasher::new();
        self.areas.hash(&mut hasher);
        hasher.finish()
    }

    /// `map` with the corrections laid over it: each corrected room filed
    /// in its new area, on that area's own sheet.
    #[must_use]
    pub fn applied(&self, map: &Map) -> Map {
        if self.areas.is_empty() {
            return map.clone();
        }
        let rooms: Vec<Room> = map
            .rooms()
            .iter()
            .map(|room| match self.areas.get(&room.id.0) {
                Some(area) => filed_in(room, area),
                None => room.clone(),
            })
            .collect();
        Map::from_rooms(rooms).unwrap_or_else(|_| map.clone())
    }

    /// The export: each correction with the room's game numbers, for the
    /// mapper. The path written.
    ///
    /// # Errors
    ///
    /// The file cannot be written.
    pub fn export(&self, map: &Map, data: &Path) -> Result<PathBuf, String> {
        let rooms: Vec<Exported> = self
            .areas
            .iter()
            .map(|(id, area)| Exported {
                id: *id,
                uids: map
                    .room(RoomId(*id))
                    .map(|room| room.uid.iter().map(|uid| uid.0).collect())
                    .unwrap_or_default(),
                title: map
                    .room(RoomId(*id))
                    .and_then(|room| room.title.last().cloned())
                    .unwrap_or_default(),
                area: area.clone(),
            })
            .collect();
        let path = data.join(EXPORT);
        let text = serde_json::to_string_pretty(&rooms).map_err(|why| why.to_string())?;
        written(&path, text.as_bytes()).map_err(|why| why.to_string())?;
        Ok(path)
    }
}

/// `bytes` written to `path` whole: to a file beside it, synced, then
/// renamed over it, so a crash part way leaves the corrections as they
/// were, never half of them.
fn written(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = std::fs::File::create(&temp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&temp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&temp);
    })
}

/// One correction as exported: the room by its numbers and title, and the
/// area it belongs in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Exported {
    id: u32,
    uids: Vec<i64>,
    title: String,
    area: String,
}

/// `room` filed in `area`: its `area:` filing replaced, and its own sheet
/// (`hydramap:`) given up, so it is drawn on the area's.
fn filed_in(room: &Room, area: &str) -> Room {
    let mut filed = room.clone();
    filed
        .meta
        .retain(|m| !m.starts_with("area:") && !m.starts_with("hydramap:"));
    filed.meta.push(format!("area:{area}"));
    filed.area = Some(area.to_owned());
    filed
}

/// The area `room` is filed in, as the map has it: its `area:` filing.
#[must_use]
pub fn filed_area(room: &Room) -> Option<&str> {
    room.meta
        .iter()
        .find_map(|m| m.strip_prefix("area:"))
        .or(room.area.as_deref())
}

/// The pocket beyond `start`: `start` and every room reachable from it,
/// by exits either way, that is filed in `area` -- the area the pocket is
/// wrongly in -- stopping at rooms filed anywhere else. In room order.
#[must_use]
pub fn pocket(
    map: &Map,
    start: u32,
    area: &str,
    area_of: &dyn Fn(u32) -> Option<String>,
) -> Vec<u32> {
    let mut back: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for room in map.rooms() {
        for exit in &room.exits {
            back.entry(exit.to.0).or_default().push(room.id.0);
        }
    }
    let mut seen: BTreeSet<u32> = BTreeSet::new();
    let mut queue = VecDeque::from([start]);
    while let Some(id) = queue.pop_front() {
        if area_of(id).as_deref() != Some(area) || !seen.insert(id) {
            continue;
        }
        let forward = map
            .room(RoomId(id))
            .map(|room| room.exits.iter().map(|exit| exit.to.0).collect::<Vec<_>>())
            .unwrap_or_default();
        let backward = back.get(&id).cloned().unwrap_or_default();
        queue.extend(forward.into_iter().chain(backward));
    }
    seen.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A correction files the room in its area on that area's sheet, is
    /// kept and read back, and leaves the map's other rooms as they were.
    #[test]
    fn a_correction_is_applied_and_kept() {
        let Ok(loaded) = crate::shared().as_ref() else {
            return;
        };
        let map = &loaded.map;
        let room = map.rooms().first().expect("a room");
        let before = filed_area(room).map(str::to_owned);
        let mut overrides = Overrides::default();
        overrides
            .areas
            .insert(room.id.0, "somewhere-else".to_owned());
        let applied = overrides.applied(map);
        let filed = applied.room(room.id).expect("still there");
        assert_eq!(filed_area(filed), Some("somewhere-else"));
        assert!(!filed.meta.iter().any(|m| m.starts_with("hydramap:")));
        assert_ne!(before.as_deref(), Some("somewhere-else"));
        assert_eq!(applied.rooms().len(), map.rooms().len());
        let dir = std::env::temp_dir().join(format!("hydra-overrides-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("made");
        overrides.save(&dir).expect("saved");
        assert_eq!(Overrides::load(&dir), overrides);
        let exported = overrides.export(map, &dir).expect("exported");
        assert!(
            std::fs::read_to_string(exported)
                .expect("read")
                .contains("somewhere-else")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A pocket is what is reachable from its start in the wrong area,
    /// stopping where the right area begins.
    #[test]
    fn a_pocket_stops_where_the_area_changes() {
        let Ok(loaded) = crate::shared().as_ref() else {
            return;
        };
        let map = &loaded.map;
        let area_of = |id: u32| {
            map.room(RoomId(id))
                .and_then(|room| filed_area(room).map(str::to_owned))
        };
        let room = map
            .rooms()
            .iter()
            .find(|r| !r.exits.is_empty())
            .expect("a room");
        let area = area_of(room.id.0).expect("filed");
        let found = pocket(map, room.id.0, &area, &area_of);
        assert!(found.contains(&room.id.0));
        assert!(
            found
                .iter()
                .all(|id| area_of(*id).as_deref() == Some(area.as_str()))
        );
        assert!(pocket(map, room.id.0, "no-such-area", &area_of).is_empty());
    }
}
