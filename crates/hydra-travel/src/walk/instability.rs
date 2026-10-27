//! The way into the Elemental Confluence: the map has no exit into the
//! plane, only the instabilities that open on it, which wander.
//! **Pure**: the game's answers and the map in, rooms and facts out; the
//! searching is the driver's (`drive::confluence`).
//!
//! In order: the walker's element (`attune`); an instability of that
//! element seen in the last six hours within ten seconds' walk; else `attune sense`, which
//! says where the fluctuations are -- [`Sensed`] -- and so which rooms may
//! hold one ([`narrow`]); then each of those, nearest first, looked at until
//! one of the walker's element is found. Pushed with a soulstone it opens
//! on the plane, and **leaving the plane puts the walker back there**: so
//! the way out to each town costs the walk from that instability
//! ([`instability_table`]), which is the map's `instability` table.

use std::collections::HashMap;

use cena_map::{Map, Room, RoomId, Target};
use serde::{Deserialize, Serialize};

/// The towns the map prices the way out of the plane to.
pub const TOWNS: [u32; 9] = [228, 2300, 1438, 1005, 188, 1932, 3519, 10855, 3668];

/// How long an instability seen is worth going back to: six hours.
pub const RECENT_SECONDS: u64 = 6 * 60 * 60;

/// How far, in seconds of walking, a recent instability is worth a look
/// before sensing.
pub const NEAR_SECONDS: f64 = 10.0;

/// The plane's title, as every room of it has it.
pub const PLANE: &str = "[Elemental Confluence]";

/// An instability seen: where, of what element, and when (seconds since
/// 1970).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    /// The map's room.
    pub room: u32,
    /// `air`, `lightning`, `fire`, `earth` or `water`.
    pub element: String,
    /// When it was first seen.
    pub seen: u64,
}

/// What `attune` says of the walker's element: `Some(Ok(element))`, or
/// `Some(Err(()))` when the walker is attuned to none.
#[must_use]
pub fn element_in(lines: &[String]) -> Option<Result<String, ()>> {
    lines.iter().find_map(|line| {
        if let Some(rest) = line
            .trim()
            .strip_prefix("You are attuned to the Element of ")
        {
            let element = rest.trim_end_matches('.').trim().to_lowercase();
            return (!element.is_empty()).then_some(Ok(element));
        }
        line.contains("ATTUNE SET").then_some(Err(()))
    })
}

/// The element an instability gives off, from `look instability`.
#[must_use]
pub fn element_given_off(lines: &[String]) -> Option<&'static str> {
    const GIVES: [(&str, &str); 5] = [
        ("gust of wind", "air"),
        ("burst of sparks", "lightning"),
        ("waft of heat", "fire"),
        ("puff of rock dust", "earth"),
        ("puff of mist", "water"),
    ];
    lines
        .iter()
        .filter(|line| line.contains("The air is oddly warped and distorted here"))
        .find_map(|line| {
            GIVES
                .iter()
                .find(|(given, _)| line.contains(given))
                .map(|(_, element)| *element)
        })
}

/// What one `attune sense` said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sensed {
    /// `You sense nothing unusual.`
    Nothing,
    /// A fluctuation somewhere else: the place's name.
    From(String),
    /// Pulled towards a strong one in this place: the three lines after,
    /// the room's title, description and exits.
    Pulled {
        /// The room's title, as the first line after the pull.
        title: String,
        /// The room's description, as the second.
        description: String,
        /// The room's exits, as the third: `Obvious paths: ...`.
        paths: String,
    },
    /// The walker stands in it.
    Here,
}

/// Every sense in the answer to `attune sense`, in order. A pull takes the
/// three lines after it as the room it is towards.
#[must_use]
pub fn senses(lines: &[String]) -> Vec<Sensed> {
    let mut said = Vec::new();
    let mut at = 0;
    while let Some(line) = lines.get(at) {
        let line = line.trim();
        if line.starts_with("You sense nothing unusual.") {
            said.push(Sensed::Nothing);
        } else if let Some(rest) =
            line.strip_prefix("You sense an unusual fluctuation emanating from ")
        {
            said.push(Sensed::From(rest.trim_end_matches('.').to_owned()));
        } else if line.starts_with("You feel your senses being pulled towards a strong fluctuation")
        {
            let next = |n: usize| lines.get(at + n).map(|line| line.trim().to_owned());
            if let (Some(title), Some(description), Some(paths)) = (next(1), next(2), next(3)) {
                said.push(Sensed::Pulled {
                    title,
                    description,
                    paths,
                });
                at += 3;
            }
        } else if line.starts_with("You feel a strong sense of instability surround you!") {
            said.push(Sensed::Here);
        }
        at += 1;
    }
    said
}

/// Which rooms may hold an instability, and which do not, from what was
/// sensed standing in `here`: the rooms that may (first) and those that do
/// not (second). `None` for `Nothing`: there is no instability to be found.
#[must_use]
pub fn narrow(map: &Map, here: RoomId, sensed: &[Sensed]) -> Option<(Vec<RoomId>, Vec<RoomId>)> {
    let in_place = |location: &str| -> Vec<RoomId> {
        map.rooms()
            .iter()
            .filter(|room| room.location.as_deref() == Some(location))
            .map(|room| room.id)
            .collect()
    };
    let here_at = map.room(here).and_then(|room| room.location.clone());
    let (mut good, mut bad) = (Vec::new(), Vec::new());
    let add = |list: &mut Vec<RoomId>, room: RoomId| {
        if !list.contains(&room) {
            list.push(room);
        }
    };
    for sense in sensed {
        match sense {
            Sensed::Nothing => return None,
            Sensed::From(location) => {
                for room in in_place(location) {
                    if !good.contains(&room) {
                        add(&mut bad, room);
                    }
                }
            }
            Sensed::Pulled {
                title,
                description,
                paths,
            } => {
                let place = here_at.as_deref().unwrap_or("");
                let fits = |room: &Room| {
                    room.location.as_deref() == Some(place)
                        && room.title.iter().any(|is| is.contains(title.as_str()))
                        && room.paths.iter().any(|is| is.contains(paths.as_str()))
                };
                let mut found: Vec<RoomId> = map
                    .rooms()
                    .iter()
                    .filter(|room| {
                        fits(room)
                            && room
                                .description
                                .iter()
                                .any(|is| is.contains(description.as_str()))
                    })
                    .map(|room| room.id)
                    .collect();
                if found.is_empty() {
                    // None for the whole description: try any one sentence of it.
                    let pieces: Vec<&str> = description
                        .split('.')
                        .map(str::trim)
                        .filter(|piece| !piece.is_empty())
                        .collect();
                    found = map
                        .rooms()
                        .iter()
                        .filter(|room| {
                            fits(room)
                                && room
                                    .description
                                    .iter()
                                    .any(|is| pieces.iter().any(|piece| is.contains(piece)))
                        })
                        .map(|room| room.id)
                        .collect();
                }
                for room in found {
                    add(&mut good, room);
                }
                for room in in_place(place) {
                    if !good.contains(&room) {
                        add(&mut bad, room);
                    }
                }
            }
            Sensed::Here => {
                add(&mut good, here);
                for room in here_at.as_deref().map(in_place).unwrap_or_default() {
                    if room != here {
                        add(&mut bad, room);
                    }
                }
            }
        }
    }
    bad.retain(|room| !good.contains(room));
    Some((good, bad))
}

/// The map's `instability` table, for a walker that entered the plane by
/// the instability in `entered`: the seconds from there to each of the
/// [`TOWNS`] it can reach, priced by `price`. One search.
#[must_use]
pub fn instability_table(
    map: &Map,
    entered: RoomId,
    price: impl Fn(&Room, &cena_map::Exit) -> Option<f64>,
) -> HashMap<u32, f64> {
    let routes = map.routes(entered, Target::Everything, price);
    TOWNS
        .iter()
        .filter_map(|town| Some((*town, routes.seconds_to(RoomId(*town))?)))
        .collect()
}

/// What a trip is asked for, of the plane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Into {
    /// `confluence`: into the plane, wherever the instability opens.
    Plane,
    /// `confluence-hot`: into the plane, and on to its hot half.
    Hot,
    /// `confluence-cold`: into the plane, and on to its cold half.
    Cold,
    /// `instability`: to an instability of the walker's element, and no
    /// further.
    Instability,
    /// A room of the plane, asked from outside it.
    Room(RoomId),
}

/// What `what` asks of the plane, standing in `here`: one of the plane's
/// names above, or a room of the plane from outside it. `None`: nothing of
/// the plane.
#[must_use]
pub fn asked(map: &Map, here: RoomId, what: &str, goal: Option<RoomId>) -> Option<Into> {
    let inside = |room: RoomId| {
        map.room(room)
            .is_some_and(|room| room.title.first().is_some_and(|title| title == PLANE))
    };
    match what.trim().to_lowercase().as_str() {
        "confluence" => Some(Into::Plane),
        "confluence-hot" => Some(Into::Hot),
        "confluence-cold" => Some(Into::Cold),
        "instability" => Some(Into::Instability),
        _ => goal
            .filter(|goal| inside(*goal) && !inside(here))
            .map(Into::Room),
    }
}

/// The tags of the rooms each half of the plane is reached by: its huge
/// elementals.
#[must_use]
pub fn half_tag(hot: bool, tag: &str) -> bool {
    let wanted: &[&str] = if hot {
        &["fire", "lava", "steam", "lightning"]
    } else {
        &["air", "earth", "ice", "water"]
    };
    wanted
        .iter()
        .any(|element| tag == format!("huge {element} elemental"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &[&str]) -> Vec<String> {
        text.iter().map(|line| (*line).to_owned()).collect()
    }

    fn map(rooms: &str) -> Map {
        Map::from_rooms(serde_json::from_str(rooms).unwrap()).unwrap()
    }

    #[test]
    fn the_element_attuned_to_or_none() {
        assert_eq!(
            element_in(&lines(&["You are attuned to the Element of Water."])),
            Some(Ok("water".to_owned()))
        );
        assert_eq!(element_in(&lines(&["ATTUNE SET <element>"])), Some(Err(())));
        assert_eq!(element_in(&lines(&["Huh?"])), None);
    }

    #[test]
    fn an_instability_gives_off_its_element() {
        let look = "The air is oddly warped and distorted here, almost as if something unseen was \
            trying to push through from the other side of an invisible barrier.  Every so often a \
            puff of mist is emitted from the anomaly, which quickly reseals itself.";
        assert_eq!(element_given_off(&lines(&[look])), Some("water"));
        assert_eq!(element_given_off(&lines(&["A puff of mist."])), None);
    }

    #[test]
    fn what_attune_sense_says_is_read_in_order() {
        let said = senses(&lines(&[
            "You sense an unusual fluctuation emanating from Wehnimer's Landing.",
            "You feel your senses being pulled towards a strong fluctuation...",
            "[Town Square]",
            "A busy square.",
            "Obvious paths: north",
            "You feel a strong sense of instability surround you!",
            "You sense nothing unusual.",
        ]));
        assert_eq!(
            said,
            vec![
                Sensed::From("Wehnimer's Landing".to_owned()),
                Sensed::Pulled {
                    title: "[Town Square]".to_owned(),
                    description: "A busy square.".to_owned(),
                    paths: "Obvious paths: north".to_owned(),
                },
                Sensed::Here,
                Sensed::Nothing,
            ]
        );
    }

    const PLACE: &str = r#"[
      {"id":1,"title":["[Town Square]"],"description":["A busy square. Pigeons flock."],
       "paths":["Obvious paths: north"],"location":"the town",
       "exits":[{"to":2,"kind":"cardinal","cmd":"north","cost":1}]},
      {"id":2,"title":["[Town Gate]"],"description":["A gate."],"paths":["Obvious paths: south"],
       "location":"the town","exits":[{"to":1,"kind":"cardinal","cmd":"south","cost":1}]},
      {"id":3,"title":["[Far Field]"],"description":["Grass."],"location":"the fields"}
    ]"#;

    #[test]
    fn a_pull_names_its_room_and_the_rest_of_the_place_is_not_it() {
        let map = map(PLACE);
        let pulled = Sensed::Pulled {
            title: "[Town Square]".into(),
            description: "Pigeons flock.".into(),
            paths: "Obvious paths: north".into(),
        };
        assert_eq!(
            narrow(&map, RoomId(2), &[pulled]),
            Some((vec![RoomId(1)], vec![RoomId(2)]))
        );
        assert_eq!(
            narrow(&map, RoomId(2), &[Sensed::Here]),
            Some((vec![RoomId(2)], vec![RoomId(1)]))
        );
        assert_eq!(
            narrow(&map, RoomId(1), &[Sensed::From("the fields".into())]),
            Some((vec![], vec![RoomId(3)]))
        );
        assert_eq!(narrow(&map, RoomId(1), &[Sensed::Nothing]), None);
    }

    #[test]
    fn the_way_out_costs_the_walk_from_the_instability_to_each_town() {
        let rooms = r#"[
          {"id":5,"exits":[{"to":228,"kind":"cardinal","cmd":"north","cost":2}]},
          {"id":228,"exits":[{"to":188,"kind":"cardinal","cmd":"north","cost":3}]},
          {"id":188}
        ]"#;
        let map = map(rooms);
        let table = instability_table(&map, RoomId(5), cena_map::as_converted);
        assert_eq!(table.get(&228), Some(&2.0));
        assert_eq!(table.get(&188), Some(&5.0));
        assert_eq!(table.get(&1438), None, "no way there");
    }

    #[test]
    fn the_planes_names_and_a_room_of_the_plane_from_outside() {
        let rooms =
            r#"[{"id":1,"title":["[Town]"]},{"id":23282,"title":["[Elemental Confluence]"]}]"#;
        let map = map(rooms);
        assert_eq!(
            asked(&map, RoomId(1), "Confluence", None),
            Some(Into::Plane)
        );
        assert_eq!(
            asked(&map, RoomId(1), "confluence-hot", None),
            Some(Into::Hot)
        );
        assert_eq!(
            asked(&map, RoomId(1), "instability", None),
            Some(Into::Instability)
        );
        assert_eq!(
            asked(&map, RoomId(1), "23282", Some(RoomId(23282))),
            Some(Into::Room(RoomId(23282)))
        );
        assert_eq!(
            asked(&map, RoomId(23282), "23282", Some(RoomId(23282))),
            None
        );
        assert_eq!(asked(&map, RoomId(23282), "1", Some(RoomId(1))), None);
        assert!(half_tag(true, "huge lava elemental") && !half_tag(true, "huge ice elemental"));
    }
}
