//! The maps next door (Cena's author, of its `plan/53` §8b: *"let's try the
//! joins too. We might remove them we might keep them, but might as well
//! see"*).
//!
//! Blueprint: Cena's `crates/cena/src/atlas/next_door.rs`.
//!
//! Each map keeps its own sheet; one next door is drawn beside it where a
//! walk joins them: the two rooms of the first compass walk found one
//! street step apart in its direction, pushed on along it off anything
//! already drawn. A character crossing is then drawn on the other sheet,
//! the first placed by the same walk the other way, so little moves.

use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, PoisonError};

use cena_map::{Map, RoomId};

use crate::atlas::Atlas;
use crate::scene::{MapScene, NextDoor};

/// One street step, in cells.
const STEP: i32 = cena_map_layout::interior_shelf::TOWN_SCALE;

/// How many steps a map is pushed off another before it is left there.
const MOST_PUSHES: i32 = 12;

/// A walk from one map into another: the room either side, and the step
/// its direction takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Join {
    here: RoomId,
    there: RoomId,
    step: (i32, i32),
}

/// A map drawn: its name, its sheet, where its cells sit, and how many
/// maps out it is.
#[derive(Clone)]
struct Placed {
    name: String,
    scene: Arc<MapScene>,
    at: (i32, i32),
    ring: u8,
}

impl Atlas {
    /// The maps next door to the sheet `sheet` (an area, or a place opened
    /// on one), `rings` deep: each placed as its first walk from a map
    /// already placed says. A map not laid out yet is asked for and left
    /// out until it is.
    #[must_use]
    pub fn next_door(&self, map: &Map, sheet: &str, rings: usize) -> Vec<NextDoor> {
        let base = sheet.split('@').next().unwrap_or(sheet);
        let Some(home) = self.laid(base) else {
            return Vec::new();
        };
        let mut taken = cells(&home, (0, 0));
        let mut placed = vec![Placed {
            name: base.to_owned(),
            scene: home,
            at: (0, 0),
            ring: 0,
        }];
        let mut ring = vec![0];
        for out in 1..=rings {
            let mut next = Vec::new();
            for from in ring {
                let Placed {
                    name, scene, at, ..
                } = placed[from].clone();
                for (other, join) in self.joins(map, &name) {
                    if placed.iter().any(|p| p.name == other) {
                        continue;
                    }
                    let Some(there) = self.laid(&other) else {
                        self.ask(&other);
                        continue;
                    };
                    let Some(beside) = beside(&scene, at, &there, join, &taken) else {
                        continue;
                    };
                    taken.extend(cells(&there, beside));
                    next.push(placed.len());
                    placed.push(Placed {
                        name: other,
                        scene: there,
                        at: beside,
                        ring: u8::try_from(out).unwrap_or(u8::MAX),
                    });
                }
            }
            ring = next;
        }
        placed
            .into_iter()
            .skip(1)
            .map(|p| {
                #[allow(clippy::cast_precision_loss)]
                let offset = (p.at.0 as f32, p.at.1 as f32);
                NextDoor {
                    scene: p.scene,
                    offset,
                    ring: p.ring,
                }
            })
            .collect()
    }

    /// Each map a walk leads into from `area`, by its first compass walk,
    /// least rooms first; kept once worked out.
    fn joins(&self, map: &Map, area: &str) -> Vec<(String, Join)> {
        if let Some(known) = self
            .joins
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(area)
        {
            return known.clone();
        }
        let dirs = self
            .dirs
            .get_or_init(|| cena_map_layout::DirectionMap::build(map));
        let mut first: BTreeMap<String, Join> = BTreeMap::new();
        for &here in self.rooms.get(area).into_iter().flatten() {
            for exit in map.room(here).into_iter().flat_map(|room| &room.exits) {
                let Some(other) = self.area_of.get(&exit.to.0).filter(|o| *o != area) else {
                    continue;
                };
                let Some(dir) = dirs.get(here, exit.to).filter(|d| d.is_compass()) else {
                    continue;
                };
                let join = Join {
                    here,
                    there: exit.to,
                    step: dir.offset(),
                };
                first
                    .entry(other.clone())
                    .and_modify(|kept| {
                        if (join.here, join.there) < (kept.here, kept.there) {
                            *kept = join;
                        }
                    })
                    .or_insert(join);
            }
        }
        let joins: Vec<(String, Join)> = first.into_iter().collect();
        self.joins
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(area.to_owned(), joins.clone());
        joins
    }
}

/// Where `there` goes beside `here` (drawn at `offset`) by `join`: its room
/// one step from `here`'s in the walk's direction, pushed on along it off
/// the cells `taken`. `None` when either room is not drawn.
fn beside(
    here: &MapScene,
    offset: (i32, i32),
    there: &MapScene,
    join: Join,
    taken: &HashSet<(i32, i32)>,
) -> Option<(i32, i32)> {
    let from = here.room(join.here.0)?.cell;
    let to = there.room(join.there.0)?.cell;
    let (dx, dy) = (join.step.0 * STEP, join.step.1 * STEP);
    let mut at = (from.0 + offset.0 + dx - to.0, from.1 + offset.1 + dy - to.1);
    for _ in 0..MOST_PUSHES {
        if !cells(there, at).iter().any(|c| near(taken, *c)) {
            break;
        }
        at = (at.0 + dx, at.1 + dy);
    }
    Some(at)
}

/// The cells `scene`'s rooms are drawn in, moved by `at`.
fn cells(scene: &MapScene, at: (i32, i32)) -> HashSet<(i32, i32)> {
    scene
        .rooms
        .iter()
        .map(|r| (r.cell.0 + at.0, r.cell.1 + at.1))
        .collect()
}

/// Whether a cell of `taken` is `cell` or beside it.
fn near(taken: &HashSet<(i32, i32)>, cell: (i32, i32)) -> bool {
    (-1..=1).any(|dx| (-1..=1).any(|dy| taken.contains(&(cell.0 + dx, cell.1 + dy))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(area: &str, rooms: &[(u32, (i32, i32))]) -> MapScene {
        MapScene {
            area: area.to_owned(),
            rooms: rooms
                .iter()
                .map(|&(id, cell)| crate::scene::SceneRoom {
                    id,
                    cell,
                    title: String::new(),
                    building: None,
                    paths: String::new(),
                    marks: Vec::new(),
                })
                .collect(),
            ..MapScene::default()
        }
    }

    /// The two smallest maps a compass walk joins in the map Hydra ships
    /// (found, not named: a map changes as areas are put on one, as Kraken
    /// Manor and its Wine Cellar went onto Solhaven's): from the one, the
    /// other is drawn beside it, no room of it on or beside one of the
    /// first's.
    #[test]
    fn the_smallest_pair_is_drawn_side_by_side() {
        let whole = cena_map::binary::decode(cena_gs_map::GS_MAP).expect("decodes");
        let sheets = cena_map_layout::areas::baked(&whole);
        let sheet_of: std::collections::HashMap<RoomId, &String> = sheets
            .iter()
            .flat_map(|(name, rooms)| rooms.iter().map(move |&id| (id, name)))
            .collect();
        let dirs = cena_map_layout::DirectionMap::build(&whole);
        let mut smallest: Option<(usize, String, String)> = None;
        for (name, rooms) in &sheets {
            for &id in rooms {
                for exit in whole.room(id).into_iter().flat_map(|room| &room.exits) {
                    let Some(other) = sheet_of.get(&exit.to).filter(|o| **o != name) else {
                        continue;
                    };
                    if !dirs
                        .get(id, exit.to)
                        .is_some_and(cena_map_layout::Dir::is_compass)
                    {
                        continue;
                    }
                    let pair = (
                        rooms.len() + sheets[*other].len(),
                        name.clone(),
                        (*other).clone(),
                    );
                    if smallest.as_ref().is_none_or(|least| pair < *least) {
                        smallest = Some(pair);
                    }
                }
            }
        }
        let (_, here, there) = smallest.expect("two maps a walk joins");
        let rooms = [&here, &there]
            .iter()
            .flat_map(|sheet| &sheets[*sheet])
            .filter_map(|&id| whole.room(id).cloned())
            .collect();
        let map = Arc::new(Map::from_rooms(rooms).expect("a subset"));
        let dir = std::env::temp_dir().join(format!("hydra-map-next-door-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let atlas = Atlas::start(&map, "5555555555555555", &dir);
        let deadline = std::time::Instant::now() + std::time::Duration::from_mins(1);
        let next = loop {
            let next = atlas.next_door(&map, &here, 1);
            if !next.is_empty() || std::time::Instant::now() > deadline {
                break next;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        assert_eq!(next.len(), 1, "{there} next door to {here}");
        assert_eq!(next[0].scene.area, there);
        let first = cells(&atlas.laid(&here).expect("laid"), (0, 0));
        #[allow(clippy::cast_possible_truncation)]
        let at = (next[0].offset.0 as i32, next[0].offset.1 as i32);
        assert!(
            cells(&next[0].scene, at).iter().all(|c| !near(&first, *c)),
            "no room of {there} on {here}'s"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// East from room 1 to room 2: the map next door has room 2 one step
    /// east of room 1; where that is taken, it is pushed on east.
    #[test]
    fn a_map_next_door_is_a_step_along_its_walk() {
        let here = sheet("a", &[(1, (0, 0)), (3, (0, 4))]);
        let there = sheet("b", &[(2, (10, 10)), (4, (14, 10))]);
        let east = Join {
            here: RoomId(1),
            there: RoomId(2),
            step: (1, 0),
        };
        let taken = cells(&here, (0, 0));
        assert_eq!(beside(&here, (0, 0), &there, east, &taken), Some((-6, -10)));
        let crowded: HashSet<(i32, i32)> = taken.into_iter().chain([(4, 0)]).collect();
        assert_eq!(
            beside(&here, (0, 0), &there, east, &crowded),
            Some((-2, -10))
        );
    }
}
