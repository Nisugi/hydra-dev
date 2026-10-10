//! The survey's own map: the rooms it has seen under its own ids, the
//! exits each still has to try, and the edges walked between them. Built
//! as the walk goes, and built again from the log when a run resumes.
//!
//! A room is known again by the identity rule: its uid, with its title the
//! same (a description changes with the light of day, so it is no part of
//! the rule when a uid is there); or, with no uid, its title, description
//! and compass the same and reached by the same exit as before. Nothing
//! else is trusted: a uid alone names two rooms in places, and a title
//! alone names dozens.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use crate::log::{Body, EdgeResult, Record, Sid, Via};

/// A room as the survey tells it from another.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// `<nav rm=>`, raw.
    pub uid: Option<String>,
    /// The title.
    pub title: String,
    /// The `room desc` component.
    pub desc: String,
    /// The compass tokens.
    pub compass: Vec<String>,
}

/// A room the survey knows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Known {
    /// Its id.
    pub sid: Sid,
    /// How it is told.
    pub seen: Seen,
    /// The commands that leave it, in the order to try them.
    pub exits: Vec<String>,
    /// The commands already sent from it.
    pub tried: BTreeSet<String>,
    /// How it was first reached.
    pub via: Option<Via>,
    /// Where it lies on the survey's grid, when a direction placed it.
    pub pos: Option<[i32; 3]>,
}

impl Known {
    /// The exits not yet sent, in order.
    pub fn untried(&self) -> impl Iterator<Item = &str> {
        self.exits
            .iter()
            .filter(|exit| !self.tried.contains(*exit))
            .map(String::as_str)
    }
}

/// The map so far.
#[derive(Clone, Debug, Default)]
pub struct Graph {
    rooms: BTreeMap<Sid, Known>,
    /// The next id's number.
    next: u32,
    /// Each edge walked that arrived: from, command, to.
    edges: Vec<(Sid, String, Sid)>,
    /// Grid slots taken.
    taken: HashSet<[i32; 3]>,
}

impl Graph {
    /// The map a log describes: every room and edge in it, and what each
    /// room still has to try.
    #[must_use]
    pub fn from_records(records: &[Record]) -> Self {
        let mut graph = Self::default();
        for record in records {
            match &record.body {
                Body::Room(room) => {
                    let number: u32 = room.sid.trim_start_matches('s').parse().unwrap_or(0);
                    graph.next = graph.next.max(number);
                    if let Some(pos) = room.pos {
                        graph.taken.insert(pos);
                    }
                    graph.rooms.insert(
                        room.sid.clone(),
                        Known {
                            sid: room.sid.clone(),
                            seen: Seen {
                                uid: room.uid.clone(),
                                title: room.title.clone(),
                                desc: room.desc.clone(),
                                compass: room.compass.clone(),
                            },
                            exits: room.exits.clone(),
                            tried: BTreeSet::new(),
                            via: room.via.clone(),
                            pos: room.pos,
                        },
                    );
                }
                Body::Edge(edge) => {
                    if let Some(room) = graph.rooms.get_mut(&edge.from) {
                        // A command the room did not list (an escape verb
                        // tried in a dead end, a way out the game made) is
                        // an exit only when it arrived somewhere.
                        if !room.exits.contains(&edge.cmd) && edge.result == EdgeResult::Arrived {
                            room.exits.push(edge.cmd.clone());
                        }
                        // A refusal that was only the wrong verb (go for a
                        // climb) is no refusal: tried again on a resume.
                        // A locked door stays refused; rattling it again
                        // costs half a minute.
                        // An exit that did nothing and was refused nothing
                        // (a late answer, a lagging server) is tried again
                        // too.
                        if !wrong_verb(edge) && edge.result != EdgeResult::Stayed {
                            room.tried.insert(edge.cmd.clone());
                        }
                    }
                    if edge.result == EdgeResult::Arrived
                        && let Some(to) = &edge.to
                    {
                        graph
                            .edges
                            .push((edge.from.clone(), edge.cmd.clone(), to.clone()));
                    }
                }
                Body::Verb(_) | Body::Event(_) => {}
            }
        }
        graph
    }

    /// How many rooms.
    #[must_use]
    pub fn len(&self) -> usize {
        self.rooms.len()
    }

    /// Whether none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rooms.is_empty()
    }

    /// How many edges arrived.
    #[must_use]
    pub fn edges(&self) -> usize {
        self.edges.len()
    }

    /// How many exits are still to try, over every room.
    #[must_use]
    pub fn untried(&self) -> usize {
        self.rooms.values().map(|room| room.untried().count()).sum()
    }

    /// One room.
    #[must_use]
    pub fn room(&self, sid: &str) -> Option<&Known> {
        self.rooms.get(sid)
    }

    /// The room `seen` is, if known: by the identity rule, with `via` the
    /// exit it was just reached by. `None` for `via` is a resume, where
    /// the exit is not known: then a room with no uid is known by its
    /// words alone when they fit one room only.
    #[must_use]
    pub fn identify(&self, seen: &Seen, via: Option<&Via>) -> Option<Sid> {
        if seen.uid.is_some() {
            return self
                .rooms
                .values()
                .find(|room| room.seen.uid == seen.uid && room.seen.title == seen.title)
                .map(|room| room.sid.clone());
        }
        let fits: Vec<&Known> = self
            .rooms
            .values()
            .filter(|room| {
                room.seen.uid.is_none()
                    && room.seen.title == seen.title
                    && room.seen.desc == seen.desc
                    && room.seen.compass == seen.compass
            })
            .collect();
        match via {
            Some(via) => fits
                .iter()
                .find(|room| room.via.as_ref() == Some(via))
                .map(|room| room.sid.clone()),
            None => match fits.as_slice() {
                [one] => Some(one.sid.clone()),
                _ => None,
            },
        }
    }

    /// A room first seen: its id, placed on the grid a step from where it
    /// was reached when the exit was a direction and the slot is free.
    pub fn add_room(&mut self, seen: Seen, exits: Vec<String>, via: Option<Via>) -> Sid {
        self.next += 1;
        let sid = format!("s{}", self.next);
        let pos = match &via {
            None if self.rooms.is_empty() => Some([0, 0, 0]),
            Some(via) => self
                .rooms
                .get(&via.from)
                .and_then(|from| from.pos)
                .and_then(|from| place(from, &via.cmd, &self.taken)),
            None => None,
        };
        if let Some(pos) = pos {
            self.taken.insert(pos);
        }
        self.rooms.insert(
            sid.clone(),
            Known {
                sid: sid.clone(),
                seen,
                exits,
                tried: BTreeSet::new(),
                via,
                pos,
            },
        );
        sid
    }

    /// More exits of `sid`, after the ones it has.
    pub fn add_exits(&mut self, sid: &str, more: impl IntoIterator<Item = String>) {
        if let Some(room) = self.rooms.get_mut(sid) {
            for exit in more {
                if !room.exits.contains(&exit) {
                    room.exits.push(exit);
                }
            }
        }
    }

    /// `cmd` was sent from `sid`.
    pub fn tried(&mut self, sid: &str, cmd: &str) {
        if let Some(room) = self.rooms.get_mut(sid) {
            if !room.exits.iter().any(|exit| exit == cmd) {
                room.exits.push(cmd.to_owned());
            }
            room.tried.insert(cmd.to_owned());
        }
    }

    /// `cmd` from `from` arrived in `to`.
    pub fn arrived(&mut self, from: &str, cmd: &str, to: &str) {
        self.tried(from, cmd);
        self.edges
            .push((from.to_owned(), cmd.to_owned(), to.to_owned()));
    }

    /// Whether `cmd` from `from` has arrived somewhere.
    #[must_use]
    pub fn leads(&self, from: &str, cmd: &str) -> bool {
        self.edges.iter().any(|(a, c, _)| a == from && c == cmd)
    }

    /// The edge `cmd` from `from` no longer leads where it did.
    pub fn forget_edge(&mut self, from: &str, cmd: &str) {
        self.edges.retain(|(a, c, _)| !(a == from && c == cmd));
    }

    /// The next exit to try from `sid`, if one is left.
    #[must_use]
    pub fn next_untried(&self, sid: &str) -> Option<String> {
        self.rooms.get(sid)?.untried().next().map(str::to_owned)
    }

    /// The way from `from` to the nearest room with an exit left to try,
    /// over the edges walked: each step's command and the room it leads
    /// to. Empty when `from` has one itself; `None` when no room does, or
    /// none can be reached.
    #[must_use]
    pub fn route_to_untried(&self, from: &str) -> Option<Vec<(String, Sid)>> {
        if self.next_untried(from).is_some() {
            return Some(Vec::new());
        }
        let mut ways: HashMap<&str, Vec<(&str, &str)>> = HashMap::new();
        for (a, cmd, b) in &self.edges {
            ways.entry(a.as_str())
                .or_default()
                .push((cmd.as_str(), b.as_str()));
        }
        let mut came: HashMap<&str, (&str, &str)> = HashMap::new();
        let mut queue = VecDeque::from([from]);
        let mut seen: HashSet<&str> = HashSet::from([from]);
        while let Some(here) = queue.pop_front() {
            for (cmd, there) in ways.get(here).into_iter().flatten() {
                if !seen.insert(there) {
                    continue;
                }
                came.insert(there, (here, cmd));
                if self.next_untried(there).is_some() {
                    let mut route = Vec::new();
                    let mut at = *there;
                    while at != from {
                        let (before, cmd) = came[at];
                        route.push(((*cmd).to_owned(), at.to_owned()));
                        at = before;
                    }
                    route.reverse();
                    return Some(route);
                }
                queue.push_back(there);
            }
        }
        None
    }
}

/// Whether a failed edge failed only for its verb: the game asked for a
/// climb where a go was sent, or the other way about.
fn wrong_verb(edge: &crate::log::EdgeRecord) -> bool {
    use hydra_model::movement::{MoveFeedback, classify};
    edge.result == EdgeResult::Failed
        && edge.lines.iter().any(|line| {
            matches!(
                classify(line),
                Some(MoveFeedback::NeedsClimb | MoveFeedback::NeedsGo)
            )
        })
}

/// The compass tokens, and the way back for each.
pub const DIRECTIONS: [(&str, &str); 12] = [
    ("n", "s"),
    ("ne", "sw"),
    ("e", "w"),
    ("se", "nw"),
    ("s", "n"),
    ("sw", "ne"),
    ("w", "e"),
    ("nw", "se"),
    ("up", "down"),
    ("down", "up"),
    ("out", "in"),
    ("in", "out"),
];

/// Where a room reached from `from` by `cmd` is put on the grid, with
/// `taken` the slots already filled: a direction's step away, or further
/// along it when that slot is taken, the streets being longer than a step;
/// a `go` into a building beside it, a diagonal slot first, since a
/// shop's door is off the street rather than on it. `None` when nothing
/// near is free.
#[must_use]
pub fn place<S: std::hash::BuildHasher>(
    from: [i32; 3],
    cmd: &str,
    taken: &HashSet<[i32; 3], S>,
) -> Option<[i32; 3]> {
    if let Some(step) = step(cmd) {
        for k in 1..=4 {
            let at = [
                from[0] + step[0] * k,
                from[1] + step[1] * k,
                from[2] + step[2] * k,
            ];
            if !taken.contains(&at) {
                return Some(at);
            }
        }
    }
    for radius in 1_i32..=6 {
        let mut ring: Vec<(i32, i32)> = Vec::new();
        for dx in -radius..=radius {
            for dy in -radius..=radius {
                if dx.abs().max(dy.abs()) == radius {
                    ring.push((dx, dy));
                }
            }
        }
        // Diagonals first, then the rest, each nearest the room first,
        // and east and south before west and north.
        ring.sort_by_key(|(dx, dy): &(i32, i32)| {
            (
                i32::from(dx.abs() != dy.abs()),
                dx.abs() + dy.abs(),
                -dx,
                -dy,
            )
        });
        for (dx, dy) in ring {
            let at = [from[0] + dx, from[1] + dy, from[2]];
            if !taken.contains(&at) {
                return Some(at);
            }
        }
    }
    None
}

/// Whether `cmd` is a compass token.
#[must_use]
pub fn is_direction(cmd: &str) -> bool {
    DIRECTIONS.iter().any(|(dir, _)| *dir == cmd)
}

/// One step on the grid for a direction; `None` for `in`, `out` and
/// anything that is not a direction.
#[must_use]
pub fn step(cmd: &str) -> Option<[i32; 3]> {
    Some(match cmd {
        "n" => [0, -1, 0],
        "ne" => [1, -1, 0],
        "e" => [1, 0, 0],
        "se" => [1, 1, 0],
        "s" => [0, 1, 0],
        "sw" => [-1, 1, 0],
        "w" => [-1, 0, 0],
        "nw" => [-1, -1, 0],
        "up" => [0, 0, 1],
        "down" => [0, 0, -1],
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(uid: Option<&str>, title: &str, compass: &[&str]) -> Seen {
        Seen {
            uid: uid.map(str::to_owned),
            title: title.to_owned(),
            desc: "A road.".to_owned(),
            compass: compass.iter().map(|&c| c.to_owned()).collect(),
        }
    }

    fn exits(list: &[&str]) -> Vec<String> {
        list.iter().map(|&c| c.to_owned()).collect()
    }

    /// A room with a uid is known again by it; one without by its words
    /// and the exit it was reached by, or by its words alone on a resume
    /// when they fit one room only.
    #[test]
    fn rooms_are_known_again_by_the_identity_rule() {
        let mut graph = Graph::default();
        let a = graph.add_room(seen(Some("1"), "A", &["n"]), exits(&["n"]), None);
        let via = Via {
            from: a.clone(),
            cmd: "n".to_owned(),
        };
        let b = graph.add_room(
            seen(None, "B", &["s", "e"]),
            exits(&["s", "e"]),
            Some(via.clone()),
        );
        assert_eq!(
            graph.identify(&seen(Some("1"), "A", &["n"]), None),
            Some(a.clone())
        );
        assert_eq!(
            graph.identify(&seen(Some("1"), "Other", &["n"]), None),
            None
        );
        assert_eq!(
            graph.identify(&seen(None, "B", &["s", "e"]), Some(&via)),
            Some(b.clone())
        );
        let other = Via {
            from: a.clone(),
            cmd: "e".to_owned(),
        };
        assert_eq!(
            graph.identify(&seen(None, "B", &["s", "e"]), Some(&other)),
            None
        );
        assert_eq!(
            graph.identify(&seen(None, "B", &["s", "e"]), None),
            Some(b.clone())
        );
        graph.add_room(
            seen(None, "B", &["s", "e"]),
            exits(&["s", "e"]),
            Some(other),
        );
        assert_eq!(graph.identify(&seen(None, "B", &["s", "e"]), None), None);
        assert_eq!(graph.room(&b).and_then(|b| b.pos), Some([0, -1, 0]));
    }

    /// A direction's slot taken, the room goes further along it; a `go`
    /// goes beside its origin, a diagonal first.
    #[test]
    fn a_taken_slot_is_stepped_past_and_a_go_goes_beside() {
        let taken: HashSet<[i32; 3]> = HashSet::from([[0, 0, 0], [0, -1, 0], [1, -1, 0]]);
        assert_eq!(place([0, 0, 0], "n", &taken), Some([0, -2, 0]));
        assert_eq!(place([0, 0, 0], "e", &taken), Some([1, 0, 0]));
        assert_eq!(place([0, 0, 0], "go door", &taken), Some([1, 1, 0]));
        assert_eq!(place([0, 0, 0], "up", &taken), Some([0, 0, 1]));
    }

    /// The nearest room with an exit left is found over the edges, and a
    /// log rebuilds the same graph.
    #[test]
    fn the_route_to_an_untried_exit_and_the_rebuild_agree() {
        let mut graph = Graph::default();
        let a = graph.add_room(seen(Some("1"), "A", &["n"]), exits(&["n"]), None);
        let b = graph.add_room(
            seen(Some("2"), "B", &["s", "e"]),
            exits(&["s", "e"]),
            Some(Via {
                from: a.clone(),
                cmd: "n".to_owned(),
            }),
        );
        graph.arrived(&a, "n", &b);
        graph.arrived(&b, "s", &a);
        assert_eq!(graph.untried(), 1);
        assert_eq!(graph.route_to_untried(&b), Some(Vec::new()));
        assert_eq!(
            graph.route_to_untried(&a),
            Some(vec![("n".to_owned(), b.clone())])
        );
        graph.tried(&b, "e");
        assert_eq!(graph.route_to_untried(&a), None);

        let records = vec![
            record(Body::Room(Box::new(crate::log::RoomRecord {
                sid: a.clone(),
                uid: Some("1".to_owned()),
                title: "A".to_owned(),
                desc: "A road.".to_owned(),
                compass: exits(&["n"]),
                pos: Some([0, 0, 0]),
                ..Default::default()
            }))),
            record(Body::Edge(crate::log::EdgeRecord {
                from: a.clone(),
                cmd: "n".to_owned(),
                to: Some(b.clone()),
                ..Default::default()
            })),
            record(Body::Room(Box::new(crate::log::RoomRecord {
                sid: b.clone(),
                uid: Some("2".to_owned()),
                title: "B".to_owned(),
                desc: "A road.".to_owned(),
                compass: exits(&["s", "e"]),
                exits: exits(&["s", "e", "go rock"]),
                ..Default::default()
            }))),
            record(Body::Edge(crate::log::EdgeRecord {
                from: b.clone(),
                cmd: "e".to_owned(),
                result: EdgeResult::Failed,
                ..Default::default()
            })),
            record(Body::Edge(crate::log::EdgeRecord {
                from: b.clone(),
                cmd: "go rock".to_owned(),
                result: EdgeResult::Failed,
                lines: vec!["You're going to have to climb that.".to_owned()],
                ..Default::default()
            })),
            record(Body::Edge(crate::log::EdgeRecord {
                from: b.clone(),
                cmd: "s".to_owned(),
                to: Some(b.clone()),
                result: EdgeResult::Stayed,
                ..Default::default()
            })),
        ];
        let again = Graph::from_records(&records);
        assert_eq!(again.len(), 2);
        assert_eq!(again.edges(), 1);
        // The refusal stays tried; the wrong verb and the move that did
        // nothing are owed again.
        let owed: Vec<&str> = again.room(&b).expect("b").untried().collect();
        assert_eq!(owed, ["s", "go rock"]);
        let c = again
            .clone()
            .add_room(seen(None, "C", &[]), Vec::new(), None);
        assert_eq!(c, "s3");
    }

    fn record(body: Body) -> Record {
        Record {
            run: "r".to_owned(),
            t: "t".to_owned(),
            server: "GST".to_owned(),
            character: "N".to_owned(),
            body,
        }
    }
}
