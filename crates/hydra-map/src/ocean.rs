//! The ocean a ship sails: its rooms, each on a cell of one chart, the open
//! water between them, and the ports.
//!
//! The game numbers ocean rooms as it numbers land rooms, and shows the
//! number wherever it shows the room: on departing, on `LOOK OCEAN`, on
//! `PEER`, and on every move while the ocean is watched. The rooms are kept
//! here, in `data/ocean.tsv`, and not in the map: the ocean is a plain grid,
//! each room one step from its neighbours, so a room's cell is a fact of
//! the room and nothing has to lay it out.
//!
//! # A port is one room of the ocean and many of the land
//!
//! A ship lies at a pier, a land room, and is boarded from it. Departing
//! puts it in its port's one ocean room; turning the wheel to the port
//! there brings it back to whichever pier has space. So each pier is tied
//! to its port ([`Ocean::port_of_pier`]), many to one.
//!
//! # Where the grid does not hold
//!
//! A few headings do not **run true**: one leads somewhere other than the
//! next cell that way, or cannot be sailed back ([`Ocean::runs_true`]).
//! And a few rooms are **odd**: the game's own exits there are not what
//! its chart shows, and a ship is not sailed into one. The table marks
//! those.

use std::collections::HashMap;
use std::sync::OnceLock;

const OCEAN_TSV: &str = include_str!("../data/ocean.tsv");
const PORTS_TSV: &str = include_str!("../data/ocean_ports.tsv");
const PIERS_TSV: &str = include_str!("../data/ocean_piers.tsv");

/// A heading a ship can take, in the table's column order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Heading {
    /// North.
    North,
    /// Northeast.
    Northeast,
    /// East.
    East,
    /// Southeast.
    Southeast,
    /// South.
    South,
    /// Southwest.
    Southwest,
    /// West.
    West,
    /// Northwest.
    Northwest,
}

impl Heading {
    /// Every heading, clockwise from north.
    pub const ALL: [Self; 8] = [
        Self::North,
        Self::Northeast,
        Self::East,
        Self::Southeast,
        Self::South,
        Self::Southwest,
        Self::West,
        Self::Northwest,
    ];

    /// The heading the game names `word`: `north`, `Northeast`, `sw`.
    #[must_use]
    pub fn named(word: &str) -> Option<Self> {
        Some(match word.trim().to_ascii_lowercase().as_str() {
            "north" | "n" => Self::North,
            "northeast" | "ne" => Self::Northeast,
            "east" | "e" => Self::East,
            "southeast" | "se" => Self::Southeast,
            "south" | "s" => Self::South,
            "southwest" | "sw" => Self::Southwest,
            "west" | "w" => Self::West,
            "northwest" | "nw" => Self::Northwest,
            _ => return None,
        })
    }

    /// One step this way on the chart: columns grow east, rows grow south.
    #[must_use]
    pub const fn step(self) -> (i32, i32) {
        match self {
            Self::North => (0, -1),
            Self::Northeast => (1, -1),
            Self::East => (1, 0),
            Self::Southeast => (1, 1),
            Self::South => (0, 1),
            Self::Southwest => (-1, 1),
            Self::West => (-1, 0),
            Self::Northwest => (-1, -1),
        }
    }

    /// The heading in a word, as the wheel is turned to it: `northwest`.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::North => "north",
            Self::Northeast => "northeast",
            Self::East => "east",
            Self::Southeast => "southeast",
            Self::South => "south",
            Self::Southwest => "southwest",
            Self::West => "west",
            Self::Northwest => "northwest",
        }
    }

    /// The heading back.
    #[must_use]
    pub const fn back(self) -> Self {
        Self::ALL[(self as usize + 4) % 8]
    }
}

/// One room of the ocean.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OceanRoom {
    /// The game's number for the room.
    pub uid: i64,
    /// The ocean the game titles the room by: `The Great Western Sea`.
    pub ocean: String,
    /// The sea, as the captain's map names it: `Kestrel Sea`.
    pub sea: String,
    /// Its cell on the chart: column, then row.
    pub cell: (i32, i32),
    /// The room each heading leads to, in [`Heading::ALL`]'s order.
    pub open: [Option<i64>; 8],
    /// The game's exits here are not what its chart shows: a room a ship
    /// is not sailed into.
    pub odd: bool,
}

impl OceanRoom {
    /// The room `heading` leads to.
    #[must_use]
    pub const fn toward(&self, heading: Heading) -> Option<i64> {
        self.open[heading as usize]
    }
}

/// Where a voyage is bound: a port, or a room of the open sea, where the
/// anchor is dropped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bound {
    /// The room of the ocean.
    pub uid: i64,
    /// The port's name, or the room's number.
    pub name: String,
    /// Whether it is a port: the game brings the ship in there.
    pub port: bool,
}

/// A port a ship can dock at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Port {
    /// Its name.
    pub name: String,
    /// The ocean room it is docked from.
    pub uid: i64,
    /// The land room its dock handler stands in, where one is known.
    pub handler: Option<i64>,
    /// How the game describes it from the water, `diverse` of `a diverse
    /// port`, where that is known.
    pub looks: Option<String>,
}

/// The ocean.
#[derive(Clone, Debug, Default)]
pub struct Ocean {
    rooms: Vec<OceanRoom>,
    by_uid: HashMap<i64, usize>,
    by_cell: HashMap<(i32, i32), usize>,
    ports: Vec<Port>,
    /// Each pier's land room, and the port it belongs to.
    piers: HashMap<i64, usize>,
    /// Each pier's title, and the port it belongs to.
    pier_titles: HashMap<String, usize>,
    /// Each pier's land room, and its title.
    pier_rooms: Vec<(i64, String)>,
}

impl Ocean {
    /// The ocean the tables hold: rooms, ports, and piers.
    ///
    /// # Errors
    ///
    /// A row is short, or a number in it is not one.
    pub fn read(rooms: &str, ports: &str, piers: &str) -> Result<Self, String> {
        let mut ocean = Self::default();
        for (at, row) in rows(rooms) {
            let room = room_of(&row).ok_or_else(|| format!("ocean room, line {at}: {row:?}"))?;
            ocean.by_uid.insert(room.uid, ocean.rooms.len());
            ocean.by_cell.insert(room.cell, ocean.rooms.len());
            ocean.rooms.push(room);
        }
        for (at, row) in rows(ports) {
            let port = port_of(&row).ok_or_else(|| format!("ocean port, line {at}: {row:?}"))?;
            ocean.ports.push(port);
        }
        for (at, row) in rows(piers) {
            let pier = row.first().and_then(|uid| uid.parse().ok());
            let port = row
                .get(1)
                .and_then(|name| ocean.ports.iter().position(|port| port.name == *name));
            let (Some(pier), Some(port)) = (pier, port) else {
                return Err(format!("ocean pier, line {at}: {row:?}"));
            };
            ocean.piers.insert(pier, port);
            if let Some(title) = row.get(2) {
                ocean.pier_titles.insert((*title).to_owned(), port);
                ocean.pier_rooms.push((pier, (*title).to_owned()));
            }
        }
        Ok(ocean)
    }

    /// Every room.
    #[must_use]
    pub fn rooms(&self) -> &[OceanRoom] {
        &self.rooms
    }

    /// Where the room the game numbers `uid` sits among [`Self::rooms`].
    pub(crate) fn index_of(&self, uid: i64) -> Option<usize> {
        self.by_uid.get(&uid).copied()
    }

    /// The room the game numbers `uid`.
    #[must_use]
    pub fn room(&self, uid: i64) -> Option<&OceanRoom> {
        self.by_uid.get(&uid).and_then(|&at| self.rooms.get(at))
    }

    /// The room on `cell`.
    #[must_use]
    pub fn at(&self, cell: (i32, i32)) -> Option<&OceanRoom> {
        self.by_cell.get(&cell).and_then(|&at| self.rooms.get(at))
    }

    /// Whether `heading` out of `room` runs true: it leads to the room on
    /// the next cell that way, and that room's heading back leads here.
    #[must_use]
    pub fn runs_true(&self, room: &OceanRoom, heading: Heading) -> bool {
        let (dx, dy) = heading.step();
        room.toward(heading)
            .and_then(|uid| self.room(uid))
            .is_some_and(|there| {
                there.cell == (room.cell.0 + dx, room.cell.1 + dy)
                    && there.toward(heading.back()) == Some(room.uid)
            })
    }

    /// Every port.
    #[must_use]
    pub fn ports(&self) -> &[Port] {
        &self.ports
    }

    /// The port the pier `land`, a land room's number, belongs to.
    #[must_use]
    pub fn port_of_pier(&self, land: i64) -> Option<&Port> {
        self.piers.get(&land).and_then(|&at| self.ports.get(at))
    }

    /// The port the pier titled `title` belongs to: `North 'Haven Quay,
    /// Green Pier`.
    #[must_use]
    pub fn port_of_pier_titled(&self, title: &str) -> Option<&Port> {
        self.pier_titles
            .get(title)
            .and_then(|&at| self.ports.get(at))
    }

    /// The land rooms of the pier titled `title`, in the game's order: a
    /// pier is several rooms long, and a ship lies in one of them.
    #[must_use]
    pub fn piers_titled(&self, title: &str) -> Vec<i64> {
        let mut rooms: Vec<i64> = self
            .pier_rooms
            .iter()
            .filter(|(_, known)| known == title)
            .map(|(room, _)| *room)
            .collect();
        rooms.sort_unstable();
        rooms
    }

    /// Where `what` means on the ocean: a port by its name, or a room by its
    /// number (`7143382`, or `u7143382` as the map writes one). `None` for
    /// a port not known or a number no room has.
    #[must_use]
    pub fn bound(&self, what: &str) -> Option<Bound> {
        if let Some(port) = self.port_named(what) {
            return Some(Bound {
                uid: port.uid,
                name: port.name.clone(),
                port: true,
            });
        }
        let number = what.trim();
        let number = number.strip_prefix('u').unwrap_or(number);
        let uid: i64 = number.parse().ok()?;
        self.room(uid).map(|room| Bound {
            uid,
            name: room.uid.to_string(),
            port: false,
        })
    }

    /// The port the game describes from the water as `looks`: `diverse`.
    #[must_use]
    pub fn port_looking(&self, looks: &str) -> Option<&Port> {
        self.ports
            .iter()
            .find(|port| port.looks.as_deref() == Some(looks))
    }

    /// The land rooms that are `port`'s piers, in no order.
    pub fn piers_of<'a>(&'a self, port: &'a Port) -> impl Iterator<Item = i64> + 'a {
        self.piers
            .iter()
            .filter(move |&(_, &at)| {
                self.ports
                    .get(at)
                    .is_some_and(|known| known.uid == port.uid)
            })
            .map(|(&land, _)| land)
    }

    /// The port a player means by `said`: its name, the start of it, or
    /// the start of a word of it, in any case: `kraken`, `landing`, `grief`.
    #[must_use]
    pub fn port_named(&self, said: &str) -> Option<&Port> {
        let said = said.trim().to_lowercase();
        if said.is_empty() {
            return None;
        }
        let names = || {
            self.ports
                .iter()
                .map(|port| (port, port.name.to_lowercase()))
        };
        names()
            .find(|(_, name)| *name == said)
            .or_else(|| names().find(|(_, name)| name.starts_with(&said)))
            .or_else(|| {
                names().find(|(_, name)| {
                    name.split([' ', '\''])
                        .any(|word| word.len() > 1 && word.starts_with(&said))
                })
            })
            .map(|(port, _)| port)
    }

    /// The port docked from the room `uid`.
    #[must_use]
    pub fn port_at(&self, uid: i64) -> Option<&Port> {
        self.ports.iter().find(|port| port.uid == uid)
    }
}

/// The ocean built in, read the first time anyone asks.
pub fn ocean() -> &'static Result<Ocean, String> {
    static OCEAN: OnceLock<Result<Ocean, String>> = OnceLock::new();
    OCEAN.get_or_init(|| Ocean::read(OCEAN_TSV, PORTS_TSV, PIERS_TSV))
}

/// A table's rows under its heading row, each with its line number.
fn rows(table: &str) -> impl Iterator<Item = (usize, Vec<&str>)> {
    table
        .lines()
        .enumerate()
        .skip(1)
        .filter(|(_, line)| !line.is_empty())
        .map(|(at, line)| (at + 1, line.split('\t').collect()))
}

fn room_of(row: &[&str]) -> Option<OceanRoom> {
    let [uid, ocean, sea, col, row, rest @ ..] = row else {
        return None;
    };
    let mut open = [None; 8];
    for (to, cell) in open.iter_mut().zip(rest) {
        *to = number(cell).ok()?;
    }
    Some(OceanRoom {
        uid: uid.parse().ok()?,
        ocean: (*ocean).to_owned(),
        sea: (*sea).to_owned(),
        cell: (col.parse().ok()?, row.parse().ok()?),
        open,
        odd: rest.get(8) == Some(&"odd"),
    })
}

fn port_of(row: &[&str]) -> Option<Port> {
    let [name, uid, rest @ ..] = row else {
        return None;
    };
    let looks = rest.get(1).copied().unwrap_or_default();
    Some(Port {
        name: (*name).to_owned(),
        uid: uid.parse().ok()?,
        handler: number(rest.first().copied().unwrap_or_default()).ok()?,
        looks: (!looks.is_empty()).then(|| looks.to_owned()),
    })
}

/// The number in a cell, or nothing from an empty one.
fn number(cell: &str) -> Result<Option<i64>, std::num::ParseIntError> {
    if cell.is_empty() {
        Ok(None)
    } else {
        cell.parse().map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::Heading::{East, North, Northeast, Northwest, South, Southwest, West};
    use super::*;

    fn built_in() -> &'static Ocean {
        ocean().as_ref().expect("the tables read")
    }

    #[test]
    fn every_heading_leads_to_a_room() {
        let ocean = built_in();
        for room in ocean.rooms() {
            for to in room.open.iter().flatten() {
                assert!(ocean.room(*to).is_some(), "{} leads to {to}", room.uid);
            }
        }
    }

    #[test]
    fn no_two_rooms_share_a_cell_or_a_number() {
        let ocean = built_in();
        assert_eq!(ocean.by_cell.len(), ocean.rooms().len());
        assert_eq!(ocean.by_uid.len(), ocean.rooms().len());
    }

    /// Nearly every heading runs true, and none of the few that do not is
    /// taken for one.
    #[test]
    fn the_headings_that_do_not_run_true_are_few() {
        let ocean = built_in();
        let (mut all, mut untrue) = (0, 0);
        for room in ocean.rooms() {
            for heading in Heading::ALL {
                if room.toward(heading).is_some() {
                    all += 1;
                    if !ocean.runs_true(room, heading) {
                        untrue += 1;
                    }
                }
            }
        }
        assert!(all > 7000, "{all}");
        assert!(untrue < 50, "{untrue}");
        // North out of Solhaven's port runs true; a heading with no water
        // that way does not.
        let solhaven = ocean.room(7_116_362).expect("a room");
        assert!(ocean.runs_true(solhaven, North));
        assert!(!ocean.runs_true(solhaven, South));
        assert_eq!(ocean.rooms().iter().filter(|room| room.odd).count(), 0);
    }

    #[test]
    fn every_port_is_on_a_room() {
        let ocean = built_in();
        assert_eq!(ocean.ports().len(), 12);
        for port in ocean.ports() {
            assert!(ocean.room(port.uid).is_some(), "{}", port.name);
        }
    }

    /// What the game showed sailing north out of Solhaven.
    #[test]
    fn the_waters_off_solhaven_are_as_the_game_showed_them() {
        let ocean = built_in();
        let open = |uid: i64| -> Vec<Heading> {
            let room = ocean.room(uid).expect("a room");
            Heading::ALL
                .into_iter()
                .filter(|heading| room.toward(*heading).is_some())
                .collect()
        };
        assert_eq!(open(7_116_362), [North, Northwest]);
        assert_eq!(open(7_116_361), [North, Northeast, South, West, Northwest]);
        assert_eq!(open(7_116_355), [East, South, Southwest, West, Northwest]);
        let solhaven = ocean.room(7_116_362).expect("a room");
        assert_eq!(solhaven.ocean, "The Great Western Sea");
        assert_eq!(solhaven.sea, "Kestrel Sea");
        assert_eq!(solhaven.toward(North), Some(7_116_361));
        assert_eq!(
            ocean.port_at(7_116_362).map(|port| port.name.as_str()),
            Some("Solhaven")
        );
    }

    /// The pier a sloop lay at in Solhaven, and the room it departed into.
    #[test]
    fn a_pier_is_tied_to_its_port() {
        let ocean = built_in();
        let solhaven = ocean.port_of_pier(7_124_001).expect("a pier");
        assert_eq!(
            (solhaven.name.as_str(), solhaven.uid),
            ("Solhaven", 7_116_362)
        );
        assert_eq!(ocean.piers_of(solhaven).count(), 25);
        let green = ocean.piers_titled("North 'Haven Quay, Green Pier");
        assert_eq!(green.len(), 5, "a pier is five rooms: {green:?}");
        assert!(green.contains(&7_124_001));
        assert_eq!(
            ocean.port_of_pier(7_124_101),
            None,
            "the catwalk is no pier"
        );
        // Every port has piers on the map.
        let bare: Vec<&str> = ocean
            .ports()
            .iter()
            .filter(|port| ocean.piers_of(port).next().is_none())
            .map(|port| port.name.as_str())
            .collect();
        assert_eq!(bare, Vec::<&str>::new());
        let grief = ocean
            .port_of_pier_titled("Talon Isle, Docks")
            .expect("a pier");
        assert_eq!(
            (grief.name.as_str(), grief.uid, grief.handler),
            ("Sailor's Grief", 7_116_648, Some(7_150_106)),
            "its warden stands at the docks' foot"
        );
    }

    #[test]
    fn a_port_is_meant_by_a_start_of_its_name_or_of_a_word_of_it() {
        let ocean = built_in();
        let named = |said: &str| ocean.port_named(said).map(|port| port.name.as_str());
        assert_eq!(named("Solhaven"), Some("Solhaven"));
        assert_eq!(named("sol"), Some("Solhaven"));
        assert_eq!(named("kraken"), Some("Kraken's Fall"));
        assert_eq!(named("landing"), Some("Wehnimer's Landing"));
        assert_eq!(named("grief"), Some("Sailor's Grief"));
        assert_eq!(named("vaalor"), Some("Ta'Vaalor"));
        assert_eq!(named("ice"), Some("Icemule Trace"));
        assert_eq!(named("nowhere"), None);
        assert_eq!(named(""), None);
    }

    #[test]
    fn a_row_that_is_not_a_room_is_refused() {
        assert!(Ocean::read("heading\nseven\tx\ty\t1\t2", "heading\n", "heading\n").is_err());
        assert!(Ocean::read("heading\n", "heading\n", "heading\n1\tNowhere\tA Pier").is_err());
    }
}
