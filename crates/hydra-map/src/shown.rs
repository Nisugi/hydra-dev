//! The route each character's minimap draws: put here by travel
//! (`.route2`, `hydra-travel`), read by the minimap, and kept until it is
//! cleared or another takes its place. And the course each character's
//! ocean chart draws, put by `.sail`.
//!
//! One board for the process, as the map is one ([`crate::shared`]): the
//! commands that put a route and the windows that draw it are on different
//! threads and never meet otherwise. A character is named as the roster
//! names it, `GAME:Name`, without regard to case.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// A route to draw: the rooms in order, the one it starts from first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownRoute {
    /// The rooms, by the map's numbers: where it starts, each it passes,
    /// and the goal last.
    pub rooms: Vec<u32>,
}

impl ShownRoute {
    /// The goal.
    #[must_use]
    pub fn goal(&self) -> Option<u32> {
        self.rooms.last().copied()
    }

    /// What is left of it standing in `room`: the rooms from there on, or
    /// the whole of it when `room` is not on it. The goal alone at the goal.
    #[must_use]
    pub fn from(&self, room: u32) -> &[u32] {
        match self.rooms.iter().rposition(|on| *on == room) {
            Some(at) => &self.rooms[at..],
            None => &self.rooms,
        }
    }
}

/// A course to draw on the ocean's chart: the rooms in order, the one it
/// starts from first, and the port it makes for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownCourse {
    /// The ocean's rooms, by the game's numbers: where it starts, each it
    /// passes, and the port's last.
    pub rooms: Vec<i64>,
    /// The port's name.
    pub port: String,
}

impl ShownCourse {
    /// What is left of it with the ship in `room`: the rooms from there
    /// on, or the whole of it when `room` is not on it.
    #[must_use]
    pub fn from(&self, room: i64) -> &[i64] {
        match self.rooms.iter().rposition(|on| *on == room) {
            Some(at) => &self.rooms[at..],
            None => &self.rooms,
        }
    }
}

type Courses = Mutex<HashMap<String, Arc<ShownCourse>>>;

fn courses() -> &'static Courses {
    static COURSES: OnceLock<Courses> = OnceLock::new();
    COURSES.get_or_init(Courses::default)
}

/// Show `course` on `character`'s chart, or none.
pub fn show_course(character: &str, course: Option<ShownCourse>) {
    let Ok(mut courses) = courses().lock() else {
        return;
    };
    let key = character.to_lowercase();
    match course {
        Some(course) => courses.insert(key, Arc::new(course)),
        None => courses.remove(&key),
    };
}

/// The course `character`'s chart draws, if any.
#[must_use]
pub fn shown_course(character: &str) -> Option<Arc<ShownCourse>> {
    courses()
        .lock()
        .ok()?
        .get(&character.to_lowercase())
        .cloned()
}

type Board = Mutex<HashMap<String, Arc<ShownRoute>>>;

fn board() -> &'static Board {
    static BOARD: OnceLock<Board> = OnceLock::new();
    BOARD.get_or_init(Board::default)
}

/// Show `route` on `character`'s minimap, or none.
pub fn show_route(character: &str, route: Option<ShownRoute>) {
    let Ok(mut board) = board().lock() else {
        return;
    };
    let key = character.to_lowercase();
    match route {
        Some(route) => board.insert(key, Arc::new(route)),
        None => board.remove(&key),
    };
}

/// The route `character`'s minimap draws, if any.
#[must_use]
pub fn shown_route(character: &str) -> Option<Arc<ShownRoute>> {
    board().lock().ok()?.get(&character.to_lowercase()).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_route_is_shown_until_cleared_by_any_spelling() {
        let route = ShownRoute {
            rooms: vec![1, 2, 3],
        };
        show_route("GS3:Shown", Some(route.clone()));
        assert_eq!(shown_route("gs3:shown").as_deref(), Some(&route));
        show_route("gs3:SHOWN", None);
        assert_eq!(shown_route("GS3:Shown"), None);
    }

    #[test]
    fn what_is_left_is_from_where_you_stand() {
        let route = ShownRoute {
            rooms: vec![1, 2, 3],
        };
        assert_eq!(route.from(2), [2, 3]);
        assert_eq!(route.from(3), [3]);
        assert_eq!(route.from(9), [1, 2, 3]);
        assert_eq!(route.goal(), Some(3));
    }
}
