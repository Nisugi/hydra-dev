//! A course across the ocean: from one room to another, as the headings to
//! hold and how many rooms to hold each for.
//!
//! # A ship keeps its heading
//!
//! The wheel stays where it is turned, and the ship moves a room that way
//! again and again until the wheel is turned or the water ends, where it
//! stops. So a course is sailed as straight runs, the wheel touched only
//! where it bends. The course of fewest rooms wins, whatever it bends: a
//! turn of the wheel is made while the ship crosses a room, and costs no
//! time. Among courses as short, the one that bends least, so a ship
//! re-planned part way down a run is kept on it. The search is therefore
//! over a room *and the heading held in it*, its price the rooms crossed
//! and then the turns made ([`Cost`]).
//!
//! Only a heading that runs true is sailed ([`Ocean::runs_true`]), and an
//! odd room is never sailed into unless the course ends there.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::ocean::{Heading, Ocean};

/// What a course has cost so far: the rooms crossed, then the turns of the
/// wheel, compared in that order. A turn only chooses between courses of
/// as many rooms.
type Cost = (u32, u32);

/// One straight run: a heading, and the rooms it is held for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Leg {
    /// The heading the wheel is turned to.
    pub heading: Heading,
    /// How many rooms the ship moves on it.
    pub rooms: u32,
}

/// A way from one room of the ocean to another.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Course {
    /// The runs, in order. Empty when the ship is already there.
    pub legs: Vec<Leg>,
    /// Every room entered, in order, the last the room made for.
    pub rooms: Vec<i64>,
}

impl Course {
    /// How many times the wheel is turned.
    #[must_use]
    pub const fn turns(&self) -> usize {
        self.legs.len()
    }
}

/// A place in the search: a room, by its place in [`Ocean::rooms`], and the
/// heading it was entered on, [`STILL`] before the first move.
type Place = (usize, usize);
const STILL: usize = 8;

impl Ocean {
    /// The course from the room `from` to the room `to`, both by the game's
    /// number: few rooms and few turns. `None` when either is no room of
    /// the ocean, or no water joins them.
    #[must_use]
    pub fn course(&self, from: i64, to: i64) -> Option<Course> {
        self.course_holding(from, None, to)
    }

    /// [`Self::course`] for a ship whose wheel is turned to `held`: going
    /// on that way costs no turn, so a ship part way down a run is kept
    /// on it and not sent another way as good.
    #[must_use]
    pub fn course_holding(&self, from: i64, held: Option<Heading>, to: i64) -> Option<Course> {
        let rooms = self.rooms();
        let at = |uid: i64| self.index_of(uid);
        let (start, goal) = (at(from)?, at(to)?);
        // The least cost found to each place, and the place it came from.
        let mut least = vec![[(u32::MAX, u32::MAX); 9]; rooms.len()];
        let mut came: Vec<[Option<Place>; 9]> = vec![[None; 9]; rooms.len()];
        let mut open = BinaryHeap::new();
        let holding = held.map_or(STILL, |held| held as usize);
        *least.get_mut(start)?.get_mut(holding)? = (0, 0);
        open.push(Reverse(((0, 0), start, holding)));
        let mut arrived = None;
        while let Some(Reverse(((crossed, turned), room, held))) = open.pop() {
            let cost: Cost = (crossed, turned);
            if room == goal {
                arrived = Some((room, held));
                break;
            }
            if least.get(room)?.get(held).is_some_and(|best| *best < cost) {
                continue;
            }
            for (way, heading) in Heading::ALL.into_iter().enumerate() {
                let here = rooms.get(room)?;
                if !self.runs_true(here, heading) {
                    continue;
                }
                let Some(next) = here.toward(heading).and_then(at) else {
                    continue;
                };
                if rooms.get(next)?.odd && next != goal {
                    continue;
                }
                let turn = u32::from(way != held);
                let reached: Cost = (crossed + 1, turned + turn);
                let best = least.get_mut(next)?.get_mut(way)?;
                if reached < *best {
                    *best = reached;
                    *came.get_mut(next)?.get_mut(way)? = Some((room, held));
                    open.push(Reverse((reached, next, way)));
                }
            }
        }
        // Back along the way it came, then forward into runs.
        let mut steps = Vec::new();
        let mut place = arrived?;
        while let Some(before) = *came.get(place.0)?.get(place.1)? {
            steps.push(place);
            place = before;
        }
        let mut course = Course::default();
        for (room, way) in steps.into_iter().rev() {
            let heading = *Heading::ALL.get(way)?;
            course.rooms.push(rooms.get(room)?.uid);
            match course.legs.last_mut() {
                Some(leg) if leg.heading == heading => leg.rooms += 1,
                _ => course.legs.push(Leg { heading, rooms: 1 }),
            }
        }
        Some(course)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ocean::ocean;

    const SOLHAVEN: i64 = 7_116_362;
    const KRAKENS_FALL: i64 = 7_116_096;

    fn built_in() -> &'static Ocean {
        ocean().as_ref().expect("the tables read")
    }

    /// Sail `course` from `from` by the table's own links: where it ends.
    fn sailed(ocean: &Ocean, from: i64, course: &Course) -> Option<i64> {
        let mut at = from;
        for leg in &course.legs {
            for _ in 0..leg.rooms {
                at = ocean.room(at)?.toward(leg.heading)?;
            }
        }
        Some(at)
    }

    /// A course a captain sails by hand between these two is seven turns
    /// over twenty-seven rooms.
    #[test]
    fn solhaven_to_krakens_fall_is_a_few_long_runs() {
        let ocean = built_in();
        let course = ocean.course(SOLHAVEN, KRAKENS_FALL).expect("a course");
        assert_eq!(sailed(ocean, SOLHAVEN, &course), Some(KRAKENS_FALL));
        assert_eq!(course.rooms.last(), Some(&KRAKENS_FALL));
        let rooms: u32 = course.legs.iter().map(|leg| leg.rooms).sum();
        assert_eq!(rooms as usize, course.rooms.len());
        assert!(rooms <= 28, "{course:#?}");
        assert!(course.turns() <= 6, "{course:#?}");
        assert!(
            course.legs.iter().any(|leg| leg.rooms >= 10),
            "a long run: {:?}",
            course.legs
        );
    }

    /// Part way down a run, the course from there goes on down it.
    #[test]
    fn a_ship_holding_a_heading_is_kept_on_its_run() {
        let ocean = built_in();
        let whole = ocean.course(SOLHAVEN, KRAKENS_FALL).expect("a course");
        let mut held = None;
        let mut at = SOLHAVEN;
        for (sailed, room) in whole.rooms.iter().enumerate() {
            let rest = ocean
                .course_holding(at, held, KRAKENS_FALL)
                .expect("a course");
            assert_eq!(rest.rooms, whole.rooms[sailed..], "from {at}");
            held = rest.legs.first().map(|leg| leg.heading);
            at = *room;
        }
    }

    #[test]
    fn no_course_sails_through_an_odd_room() {
        let ocean = built_in();
        for port in ocean.ports() {
            let Some(course) = ocean.course(SOLHAVEN, port.uid) else {
                continue;
            };
            let through = &course.rooms[..course.rooms.len().saturating_sub(1)];
            for room in through {
                assert!(!ocean.room(*room).expect("a room").odd, "{}", port.name);
            }
        }
    }

    /// Every port can be sailed to from every other, and back.
    #[test]
    fn every_port_is_joined_to_every_other() {
        let ocean = built_in();
        let mut apart = Vec::new();
        for from in ocean.ports() {
            for to in ocean.ports() {
                match ocean.course(from.uid, to.uid) {
                    Some(course) => {
                        assert_eq!(sailed(ocean, from.uid, &course), Some(to.uid));
                    }
                    None => apart.push((from.name.as_str(), to.name.as_str())),
                }
            }
        }
        assert!(apart.is_empty(), "{apart:#?}");
    }

    /// The fewest rooms from `from` to `to` by the course's own rules,
    /// turns not counted at all.
    fn fewest_rooms(ocean: &Ocean, from: i64, to: i64) -> Option<usize> {
        let rooms = ocean.rooms();
        let goal = ocean.index_of(to)?;
        let mut rooms_to = vec![None; rooms.len()];
        let start = ocean.index_of(from)?;
        *rooms_to.get_mut(start)? = Some(0);
        let mut next = std::collections::VecDeque::from([start]);
        while let Some(room) = next.pop_front() {
            let crossed = (*rooms_to.get(room)?)?;
            if room == goal {
                return Some(crossed);
            }
            let here = rooms.get(room)?;
            for heading in Heading::ALL {
                if !ocean.runs_true(here, heading) {
                    continue;
                }
                let Some(on) = here.toward(heading).and_then(|uid| ocean.index_of(uid)) else {
                    continue;
                };
                if (rooms.get(on)?.odd && on != goal) || rooms_to.get(on)?.is_some() {
                    continue;
                }
                *rooms_to.get_mut(on)? = Some(crossed + 1);
                next.push_back(on);
            }
        }
        None
    }

    /// A turn of the wheel costs no time: no course is a room longer than
    /// it need be to bend less.
    #[test]
    fn every_course_is_of_the_fewest_rooms() {
        let ocean = built_in();
        let mut longer = Vec::new();
        for from in ocean.ports() {
            for to in ocean.ports() {
                let course = ocean.course(from.uid, to.uid).expect("a course");
                let fewest = fewest_rooms(ocean, from.uid, to.uid).expect("a way");
                if course.rooms.len() != fewest {
                    longer.push((
                        from.name.as_str(),
                        to.name.as_str(),
                        course.rooms.len(),
                        fewest,
                    ));
                }
            }
        }
        assert!(longer.is_empty(), "{longer:#?}");
    }

    #[test]
    fn a_ship_already_there_has_no_course_to_sail() {
        let ocean = built_in();
        let here = ocean.course(SOLHAVEN, SOLHAVEN).expect("a course");
        assert!(here.legs.is_empty() && here.rooms.is_empty());
        assert_eq!(ocean.course(SOLHAVEN, 1), None);
        assert_eq!(ocean.course(1, SOLHAVEN), None);
    }

    /// The courses out of Solhaven, to read: not a check.
    #[test]
    fn the_courses_out_of_solhaven() {
        let ocean = built_in();
        for port in ocean.ports() {
            if let Some(course) = ocean.course(SOLHAVEN, port.uid) {
                let legs: Vec<String> = course
                    .legs
                    .iter()
                    .map(|leg| format!("{:?} {}", leg.heading, leg.rooms))
                    .collect();
                println!(
                    "{}: {} rooms, {} turns: {}",
                    port.name,
                    course.rooms.len(),
                    course.turns(),
                    legs.join(", ")
                );
            }
        }
    }
}
