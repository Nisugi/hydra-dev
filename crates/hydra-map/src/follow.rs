//! Where a character is on the map: the game's room number, then its
//! title, description and exits, with memory guarded.
//!
//! **A room with no number yet is still looked for**, by its title,
//! description and exits: on a login the game describes the room long
//! before it sends `<nav rm>` (measured on a real login: the title at frame
//! 11, the number at frame 378).
//!
//! **Memory, guarded.** Where the character just was settles a room that
//! reads like others, but only when its arrivals rose by exactly one since
//! it last looked (the room it left) or not at all (the same room): a count
//! that jumped means moves this never saw, so where it was means nothing.
//! It never guesses: a room it cannot tell is "not known yet".

use std::sync::Arc;

use cena_map::{Crossing, Located, Map, Origin, RoomId, Sighting, Uid, title_from_subtitle};
use hydra_model::GameState;
use hydra_protocol::runs::Runs;

use crate::atlas::{Atlas, Waiting};

/// How many maps out from the one a character is on are worked out: the
/// most the minimap's page offers, each tagged with its ring for the widget
/// to draw as many as it is set to.
const AREAS_OUT: usize = 2;
use crate::scene::MinimapView;

/// The room `state` says the character is in, on `map`, with what memory
/// `whence` allows; `None` when the map cannot tell.
#[must_use]
pub fn room_of(map: &Map, state: &GameState, whence: Origin) -> Option<RoomId> {
    let room = &state.room;
    let title = room.title.as_deref().map(title_from_subtitle);
    let description = room.description.as_ref().map(Runs::plain);
    let paths = room.component("room exits").map(Runs::plain);
    let sighting = Sighting {
        uid: room
            .id
            .as_deref()
            .and_then(|raw| raw.parse().ok())
            .filter(|uid| *uid != 0)
            .map(Uid),
        title: title.as_deref(),
        description: description.as_deref(),
        paths: paths.as_deref(),
        location: None,
    };
    match map.locate(&sighting, whence) {
        Located::Here { room, .. } => Some(room),
        _ => None,
    }
}

/// One character followed across the map: the room it was last found in,
/// and its arrivals then; and the maps next door last worked out, kept
/// while it stays on one map and no more are laid out, since working them
/// out is too much to do every frame.
#[derive(Debug, Default)]
pub struct Follower {
    last: Option<(u32, RoomId)>,
    next_door: Option<NextDoorKept>,
    /// Its ship, followed across the ocean.
    navigator: crate::Navigator,
}

/// The maps next door of the sheet `.0`, worked out when `.1` sheets were
/// laid out.
type NextDoorKept = (String, usize, Vec<crate::scene::NextDoor>);

impl Follower {
    /// Where `state` puts the character, as its minimap draws it, over the
    /// one `map` and `atlas` every character shares.
    pub fn view(&mut self, map: &Map, atlas: &Atlas, state: &GameState) -> MinimapView {
        let land = self.land_view(map, atlas, state);
        let Ok(ocean) = crate::ocean() else {
            return land;
        };
        match self.navigator.fix(ocean, state) {
            crate::Sailing::Ashore => land,
            sailing => MinimapView::Ocean {
                sailing,
                heading: state
                    .ship
                    .legs
                    .back()
                    .and_then(|leg| crate::Heading::named(&leg.heading)),
                wheel: state.ship.gear.wheel.clone(),
                deck: match land {
                    MinimapView::Here { scene, room, .. } => Some((scene, room)),
                    _ => None,
                },
                course: None,
            },
        }
    }

    /// The room `state` puts the character in, on its area's sheet.
    fn land_view(&mut self, map: &Map, atlas: &Atlas, state: &GameState) -> MinimapView {
        let room = room_of(map, state, whence(self.last, state.arrivals));
        // Not placed this time -- a snapshot between the room's number and
        // its title -- the memory is kept: the arrivals say what it may
        // mean when the character is next placed.
        if let Some(room) = room {
            self.last = Some((state.arrivals, room));
        }
        let Some(room) = room else {
            return MinimapView::Waiting("Where you are is not known yet.".to_owned());
        };
        match atlas.scene_of(room.0) {
            Ok(scene) => MinimapView::Here {
                next_door: self.next_door_of(map, atlas, &scene.area),
                scene: Arc::clone(&scene),
                room: room.0,
                route: None,
            },
            Err(Waiting::NoArea) => {
                MinimapView::Waiting("This place is not on the map's areas.".to_owned())
            }
            Err(Waiting::Failed) => {
                MinimapView::Waiting("This place's map could not be laid out.".to_owned())
            }
            Err(Waiting::Laying) => {
                let (done, of) = atlas.progress();
                MinimapView::Waiting(format!("Laying out the map: {done} of {of} areas."))
            }
        }
    }
}

/// One way out of a room that is not a compass direction: as shown, and
/// what walks it -- the game command, or for a crossing Hydra walks itself,
/// the room it leads to (`.go2` there).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WayOut {
    /// The way as the minimap shows it: `go gate`, `climb rope`.
    pub label: String,
    /// The game command that walks it; none for a crossing Hydra walks itself.
    pub command: Option<String>,
    /// The room it leads to.
    pub to: u32,
}

/// The compass's ways, which a way out is not.
const COMPASS: [&str; 19] = [
    "n",
    "ne",
    "e",
    "se",
    "s",
    "sw",
    "w",
    "nw",
    "north",
    "northeast",
    "east",
    "southeast",
    "south",
    "southwest",
    "west",
    "northwest",
    "up",
    "down",
    "out",
];

impl Follower {
    /// The room the character was last found in, by the map's number.
    #[must_use]
    pub fn room(&self) -> Option<u32> {
        self.last.map(|(_, room)| room.0)
    }

    /// The ways out of the room the character was last found in, on `map`,
    /// that are not the compass's ([`ways_out_of`]).
    #[must_use]
    pub fn ways_out(&self, map: &Map) -> Vec<WayOut> {
        self.last
            .map_or_else(Vec::new, |(_, room)| ways_out_of(map, room))
    }
}

/// The nouns a thing in the room is a way through by, when the map does
/// not know the room: `go door`.
pub const PORTAL_NOUNS: [&str; 18] = [
    "door", "gate", "arch", "archway", "portal", "stair", "stairs", "stairway", "steps", "ladder",
    "trapdoor", "opening", "entrance", "path", "trail", "bridge", "ramp", "curtain",
];

/// The ways out of `room` on `map` that are not the compass's, each once,
/// in the map's order: `go gate` shown `gate`; a crossing walked by more
/// than one command shown by where it leads. None for a room the map does
/// not have.
#[must_use]
pub fn ways_out_of(map: &Map, room: RoomId) -> Vec<WayOut> {
    {
        let Some(room) = map.room(room) else {
            return Vec::new();
        };
        let mut seen = std::collections::BTreeSet::new();
        let mut ways = Vec::new();
        for exit in &room.exits {
            let (label, command) = if let Crossing::Command(command) = &exit.crossing {
                let command = command.trim();
                if COMPASS.contains(&command.to_ascii_lowercase().as_str()) {
                    continue;
                }
                let label = command
                    .split_once(' ')
                    .map_or(command, |(_, rest)| rest)
                    .to_owned();
                (label, Some(command.to_owned()))
            } else {
                let title = map
                    .room(exit.to)
                    .and_then(|to| to.title.first())
                    .map_or_else(
                        || format!("room {}", exit.to.0),
                        |title| title.trim_matches(['[', ']']).to_owned(),
                    );
                (title, None)
            };
            if seen.insert(label.to_ascii_lowercase()) {
                ways.push(WayOut {
                    label,
                    command,
                    to: exit.to.0,
                });
            }
        }
        ways
    }
}

impl Follower {
    /// The maps next door of `sheet`: those kept, while it is the same sheet
    /// and no more sheets are laid out; else worked out again.
    fn next_door_of(
        &mut self,
        map: &Map,
        atlas: &Atlas,
        sheet: &str,
    ) -> Vec<crate::scene::NextDoor> {
        let laid = atlas.laid_count();
        if let Some((kept, at, next_door)) = &self.next_door
            && kept == sheet
            && *at == laid
        {
            return next_door.clone();
        }
        let next_door = atlas.next_door(map, sheet, AREAS_OUT);
        self.next_door = Some((sheet.to_owned(), laid, next_door.clone()));
        next_door
    }
}

/// What memory may say, given the room last found and the arrivals then.
fn whence(last: Option<(u32, RoomId)>, arrivals: u32) -> Origin {
    match last {
        Some((then, room)) if then == arrivals => Origin::Still(room),
        Some((then, room)) if then.wrapping_add(1) == arrivals => Origin::Left(room),
        _ => Origin::Nowhere,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_only_across_one_move() {
        let room = RoomId(228);
        assert_eq!(whence(None, 5), Origin::Nowhere);
        assert_eq!(whence(Some((5, room)), 5), Origin::Still(room));
        assert_eq!(whence(Some((5, room)), 6), Origin::Left(room));
        assert_eq!(whence(Some((5, room)), 7), Origin::Nowhere);
        assert_eq!(whence(Some((5, room)), 4), Origin::Nowhere);
    }

    /// The game's number when it names one room; nothing guessed when it
    /// names several; the title before the number comes.
    #[test]
    fn a_room_is_found_by_its_number_and_then_its_words() {
        let rooms = serde_json::from_str(
            r#"[
            {"id":228,"uid":[7000],"title":["[Town Square]"]},
            {"id":10,"uid":[8000]}, {"id":11,"uid":[8000]}
        ]"#,
        )
        .expect("rooms");
        let map = Map::from_rooms(rooms).expect("a map");
        let mut state = GameState::default();
        state.room.id = Some("7000".into());
        assert_eq!(room_of(&map, &state, Origin::Nowhere), Some(RoomId(228)));
        state.room.id = Some("8000".into());
        assert_eq!(room_of(&map, &state, Origin::Nowhere), None, "two share it");
        state.room.id = Some("999999".into());
        assert_eq!(room_of(&map, &state, Origin::Nowhere), None);
        state.room.id = None;
        state.room.title = Some("Town Square - 7000".into());
        assert_eq!(room_of(&map, &state, Origin::Nowhere), Some(RoomId(228)));
    }
}
