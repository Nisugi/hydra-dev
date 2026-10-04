//! Where a character is on the map: the game's room number, then its
//! title, description and exits, with memory guarded.
//!
//! Blueprint: Cena's `room_of` (`cena-behavior/src/travel/drive.rs`) and
//! `crates/cena/src/atlas/follow.rs`, less the route.
//!
//! **A room with no number yet is still looked for**, by its title,
//! description and exits: on a login the game describes the room long
//! before it sends `<nav rm>` (MEASURED in Cena: the title at frame 11, the
//! number at frame 378).
//!
//! **Memory, guarded.** Where the character just was settles a room that
//! reads like others, but only when its arrivals rose by exactly one since
//! it last looked (the room it left) or not at all (the same room): a count
//! that jumped means moves this never saw, so where it was means nothing.
//! It never guesses: a room it cannot tell is "not known yet".

use std::sync::Arc;

use cena_map::{Located, Map, Origin, RoomId, Sighting, Uid, title_from_subtitle};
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
/// and its arrivals then.
#[derive(Debug, Default)]
pub struct Follower {
    last: Option<(u32, RoomId)>,
}

impl Follower {
    /// Where `state` puts the character, as its minimap draws it, over the
    /// one `map` and `atlas` every character shares.
    pub fn view(&mut self, map: &Map, atlas: &Atlas, state: &GameState) -> MinimapView {
        let room = room_of(map, state, whence(self.last, state.arrivals));
        self.last = room.map(|room| (state.arrivals, room));
        let Some(room) = room else {
            return MinimapView::Waiting("Where you are is not known yet.".to_owned());
        };
        match atlas.scene_of(room.0) {
            Ok(scene) => MinimapView::Here {
                next_door: atlas.next_door(map, &scene.area, AREAS_OUT),
                scene: Arc::clone(&scene),
                room: room.0,
                route: None,
            },
            Err(Waiting::NoArea) => {
                MinimapView::Waiting("This place is not on the map's areas.".to_owned())
            }
            Err(Waiting::Laying) => {
                let (done, of) = atlas.progress();
                MinimapView::Waiting(format!("Laying out the map: {done} of {of} areas."))
            }
        }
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
