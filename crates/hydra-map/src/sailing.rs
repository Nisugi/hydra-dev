//! Where on the ocean a character's ship is.
//!
//! The model keeps what the game said of the ship
//! ([`hydra_model::state::ship`]); this turns it into a room of the
//! [`Ocean`].
//!
//! # A ship starts from a port
//!
//! The only way onto the ocean is from a pier, and every pier belongs to
//! one port, which is one room of the ocean. So the room a ship departs
//! into is known, and each move the game tells of leads from it along the
//! ocean's own links. The game's number for a room, when the player shows
//! them, is a check on that reckoning and not something it needs.
//!
//! # The ladder
//!
//! The last room the game showed for the ship is the start: by its number;
//! else, in port, by the pier's title, or by the pier the character stepped
//! aboard from; else, off a port, by how the port looks from the water or
//! by the pier the ship was boarded from. Moves
//! told since are followed from there. A room shown with nothing to say
//! which it is leaves the position as it was reckoned. The model keeps only
//! the latest moves; when one since the start is no longer kept, the ship
//! is lost rather than reckoned from the wrong room.

use hydra_model::GameState;
use hydra_model::state::ship::{Ship, Waters, aboard};

use crate::ocean::{Heading, Ocean};

/// Where a character's ship is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sailing {
    /// The character is not aboard a ship.
    Ashore,
    /// The ship lies at a pier.
    Docked {
        /// Its port's room of the ocean, when the port is known.
        port: Option<i64>,
    },
    /// The ship is on the ocean.
    At {
        /// The ocean room.
        room: i64,
        /// The game stated the room; `false` when it was reckoned from the
        /// moves since.
        stated: bool,
    },
    /// The ship is at sea and nothing says where.
    Lost,
}

/// A start to reckon from: an ocean room or a pier, and the move it was
/// true after.
#[derive(Clone, Copy, Debug)]
struct Start {
    place: Place,
    as_of: u32,
    stated: bool,
}

#[derive(Clone, Copy, Debug)]
enum Place {
    Sea(i64),
    Pier(Option<i64>),
}

/// One character's ship, followed across the ocean.
#[derive(Clone, Copy, Debug, Default)]
pub struct Navigator {
    /// The port last known to hold the ship: its room of the ocean.
    port: Option<i64>,
    /// Where the ship was last reckoned to be, and after which move.
    reckoned: Option<(i64, u32)>,
    /// The last fix given.
    last: Option<Sailing>,
}

impl Navigator {
    /// Where the ship is, by what `state` has been told.
    pub fn fix(&mut self, ocean: &Ocean, state: &GameState) -> Sailing {
        // Between a room's number and its title the room has no name: the
        // character is where it was a moment ago.
        if state.room.title.is_none()
            && let Some(last) = self.last
        {
            return last;
        }
        let fix = self.fix_now(ocean, state);
        self.last = Some(fix);
        fix
    }

    fn fix_now(&mut self, ocean: &Ocean, state: &GameState) -> Sailing {
        let land = state
            .room
            .id
            .as_deref()
            .and_then(|id| id.parse::<i64>().ok());
        if aboard(&state.room).is_none() {
            // A pier stood on is the port a ship boarded here lies in.
            if let Some(port) = land.and_then(|land| ocean.port_of_pier(land)) {
                self.port = Some(port.uid);
            }
            self.reckoned = None;
            return Sailing::Ashore;
        }
        let ship = &state.ship;
        let Some(start) = self.start(ocean, ship) else {
            return Sailing::Lost;
        };
        let from = match start.place {
            Place::Pier(port) => {
                if port.is_some() {
                    self.port = port;
                }
                // Moves told after a pier was shown begin at its port.
                if !ship.legs.iter().any(|leg| leg.ordinal > start.as_of) {
                    self.reckoned = None;
                    return Sailing::Docked { port: self.port };
                }
                let Some(port) = self.port else {
                    return Sailing::Lost;
                };
                port
            }
            Place::Sea(room) => room,
        };
        let mut room = from;
        let mut stated = start.stated;
        let mut after = start.as_of;
        for leg in ship.legs.iter().filter(|leg| leg.ordinal > start.as_of) {
            // The model keeps only the latest moves: one between the start
            // and the first kept is gone, and the room is not known.
            if leg.ordinal != after.wrapping_add(1) {
                self.reckoned = None;
                return Sailing::Lost;
            }
            after = leg.ordinal;
            let next =
                Heading::named(&leg.heading).and_then(|heading| ocean.room(room)?.toward(heading));
            let Some(next) = next else {
                self.reckoned = None;
                return Sailing::Lost;
            };
            room = next;
            stated = false;
        }
        self.reckoned = Some((room, ship.moves));
        Sailing::At { room, stated }
    }

    /// The latest thing that says where the ship is.
    fn start(&self, ocean: &Ocean, ship: &Ship) -> Option<Start> {
        let seen = ship.waters.as_ref().and_then(|waters| {
            Some(Start {
                place: self.place_of(ocean, waters)?,
                as_of: waters.as_of,
                stated: waters.uid.is_some(),
            })
        });
        let berthed = ship.berth.as_ref().map(|berth| Start {
            place: Place::Pier(
                ocean
                    .port_of_pier_titled(&berth.pier)
                    .or_else(|| ocean.port_looking(berth.port.as_deref()?))
                    .map(|port| port.uid),
            ),
            as_of: berth.as_of,
            stated: true,
        });
        let reckoned = self.reckoned.map(|(room, as_of)| Start {
            place: Place::Sea(room),
            as_of,
            stated: false,
        });
        // The pier stepped aboard from, when it is one: what a navigator
        // that never saw the pier knows of the port.
        let boarded = ship.boarded.and_then(|boarded| {
            Some(Start {
                place: Place::Pier(Some(ocean.port_of_pier(boarded.from)?.uid)),
                as_of: boarded.as_of,
                stated: true,
            })
        });
        // The latest wins; at a tie, what the game showed over what was
        // reckoned, and a pier come in to over the water before it; the
        // pier stepped aboard from yields to all.
        let latest = [boarded, reckoned, seen, berthed]
            .into_iter()
            .flatten()
            .max_by_key(|start| start.as_of);
        // Aboard with nothing said at all, as after logging in on deck:
        // nothing says the ship is in port, so it is lost until the game
        // shows the water or the pier.
        latest
    }

    /// The place a room seen from the deck is, when anything says.
    fn place_of(&self, ocean: &Ocean, waters: &Waters) -> Option<Place> {
        if let Some(uid) = waters.uid {
            if ocean.room(uid).is_some() {
                return Some(Place::Sea(uid));
            }
            if let Some(port) = ocean.port_of_pier(uid) {
                return Some(Place::Pier(Some(port.uid)));
            }
        }
        if !waters.at_sea {
            let port = ocean.port_of_pier_titled(&waters.title);
            return Some(Place::Pier(port.map(|port| port.uid)));
        }
        // Open water beside a port is that port's room.
        let looks = waters.port.as_deref()?;
        ocean
            .port_looking(looks)
            .map(|port| port.uid)
            .or(self.port)
            .map(Place::Sea)
    }
}

#[cfg(test)]
mod tests {
    use hydra_protocol::Parser;

    use super::*;
    use crate::ocean::ocean;

    const BOARD: &str =
        include_str!("../../hydra-model/tests/fixtures/ship/retrieve_and_board.xml");
    const DECK_WALK: &str = include_str!("../../hydra-model/tests/fixtures/ship/deck_walk.xml");
    const DEPART: &str = include_str!("../../hydra-model/tests/fixtures/ship/depart.xml");
    const VOYAGE: &str = include_str!("../../hydra-model/tests/fixtures/ship/voyage.xml");
    const LEAVE: &str =
        include_str!("../../hydra-model/tests/fixtures/ship/make_fast_and_leave.xml");

    const SOLHAVEN: i64 = 7_116_362;

    /// Every fix, in order, as the session is read frame by frame: each
    /// change once.
    fn fixes(session: &str) -> Vec<Sailing> {
        let ocean = ocean().as_ref().expect("the tables read");
        let mut parser = Parser::new();
        let mut state = GameState::default();
        let mut navigator = Navigator::default();
        let mut seen = Vec::new();
        for frame in parser.push_bytes(session.as_bytes()) {
            state.apply(&frame);
            let fix = navigator.fix(ocean, &state);
            if seen.last() != Some(&fix) {
                seen.push(fix);
            }
        }
        seen
    }

    fn at(room: i64, stated: bool) -> Sailing {
        Sailing::At { room, stated }
    }

    const DOCKED: Sailing = Sailing::Docked {
        port: Some(SOLHAVEN),
    };

    /// The room numbers taken out, as the game prints rooms to a player who
    /// does not show them.
    fn unnumbered(session: &str) -> String {
        let mut out = String::with_capacity(session.len());
        let mut rest = session;
        while let Some(at) = rest.find("] (") {
            let (before, after) = rest.split_at(at + 1);
            out.push_str(before);
            let close = after.find(')').unwrap_or(0);
            let number = after.get(2..close).unwrap_or_default();
            if number
                .trim_start_matches('-')
                .bytes()
                .all(|b| b.is_ascii_digit())
            {
                rest = after.get(close + 1..).unwrap_or_default();
            } else {
                rest = after;
            }
        }
        out.push_str(rest);
        out
    }

    /// Out of Solhaven two rooms north and back, the ocean watched: the game
    /// states each room, a move after it is told.
    #[test]
    fn a_voyage_is_followed_room_by_room() {
        let session = [BOARD, DECK_WALK, DEPART, VOYAGE, LEAVE].concat();
        assert_eq!(
            fixes(&session),
            [
                Sailing::Ashore,
                DOCKED,
                at(SOLHAVEN, true),
                at(7_116_361, false),
                at(7_116_361, true),
                at(7_116_355, false),
                at(7_116_355, true),
                at(7_116_361, false),
                at(7_116_361, true),
                at(SOLHAVEN, false),
                at(SOLHAVEN, true),
                DOCKED,
                Sailing::Ashore,
            ]
        );
    }

    /// Aboard a ship already out, no dock handler asked: a navigator that
    /// begins on deck knows the port by the pier stepped aboard from.
    #[test]
    fn the_pier_stepped_aboard_from_is_the_port() {
        let ocean = ocean().as_ref().expect("the tables read");
        let lines: Vec<&str> = BOARD
            .lines()
            .filter(|line| line.starts_with("<nav rm="))
            .collect();
        assert_eq!(lines.len(), 2, "the pier, then the deck");
        let mut parser = Parser::new();
        let mut state = GameState::default();
        for line in lines
            .iter()
            .copied()
            .chain(["<prompt time=\"1\">&gt;</prompt>"])
        {
            for frame in parser.parse_line(line) {
                state.apply(&frame);
            }
        }
        assert!(state.ship.berth.is_none(), "no dock handler said");
        assert_eq!(Navigator::default().fix(ocean, &state), DOCKED);
    }

    /// Logged in on deck, nothing yet shown of the water or a pier: the
    /// ship is lost, not taken to be in port.
    #[test]
    fn a_deck_logged_in_on_is_lost_until_the_water_is_shown() {
        let ocean = ocean().as_ref().expect("the tables read");
        let deck = BOARD
            .lines()
            .filter(|line| line.starts_with("<nav rm="))
            .nth(1)
            .expect("the deck");
        let mut parser = Parser::new();
        let mut state = GameState::default();
        for line in [deck, "<prompt time=\"1\">&gt;</prompt>"] {
            for frame in parser.parse_line(line) {
                state.apply(&frame);
            }
        }
        assert!(state.ship.boarded.is_none(), "not stepped aboard from land");
        assert_eq!(Navigator::default().fix(ocean, &state), Sailing::Lost);
    }

    /// The same voyage with no room numbers shown: the port names the room
    /// departed into, and the moves are followed from it.
    #[test]
    fn the_same_voyage_is_followed_without_room_numbers() {
        let session = unnumbered(&[BOARD, DECK_WALK, DEPART, VOYAGE, LEAVE].concat());
        assert!(!session.contains("(7116362)"), "the numbers are out");
        assert_eq!(
            fixes(&session),
            [
                Sailing::Ashore,
                DOCKED,
                at(SOLHAVEN, false),
                at(7_116_361, false),
                at(7_116_355, false),
                at(7_116_361, false),
                at(SOLHAVEN, false),
                DOCKED,
                Sailing::Ashore,
            ]
        );
    }

    /// More moves than the model keeps, since the last place the game said:
    /// a navigator that followed them all knows where the ship is; a fresh
    /// one, with the first moves gone, does not guess.
    #[test]
    fn moves_no_longer_kept_leave_the_ship_lost() {
        let ocean = ocean().as_ref().expect("the tables read");
        let mut parser = Parser::new();
        let mut state = GameState::default();
        let mut following = Navigator::default();
        let mut session = unnumbered(&[BOARD, DECK_WALK, DEPART].concat());
        // North twice, to 7116355, then back and forth: the 65th move ends
        // a room south of it.
        for at in 0..65 {
            let heading = if at < 2 || at % 2 == 1 {
                "north"
            } else {
                "south"
            };
            session.push_str("The mistwood sloop cuts through the ocean, heading ");
            session.push_str(heading);
            session.push_str(" at full speed.\r\n<prompt time=\"1\">&gt;</prompt>\r\n");
        }
        for frame in parser.push_bytes(session.as_bytes()) {
            state.apply(&frame);
            let _ = following.fix(ocean, &state);
        }
        assert_eq!(state.ship.moves, 65);
        assert_eq!(following.fix(ocean, &state), at(7_116_361, false));
        assert_eq!(Navigator::default().fix(ocean, &state), Sailing::Lost);
    }

    /// Without the ocean watched no room is shown after a move, and the
    /// ship is brought in with no pier shown either.
    #[test]
    fn an_unwatched_voyage_is_reckoned_and_its_docking_known() {
        let voyage = VOYAGE
            .split_inclusive('\n')
            .scan(false, |watching, line| {
                // Drop what the watched stream carried, a line at a time.
                let opens = line.contains("<pushStream id=\"familiar\"");
                let shown = *watching || opens;
                if opens {
                    *watching = true;
                }
                if line.contains("<popStream/>") {
                    *watching = false;
                }
                Some(if shown {
                    line.split("<pushStream id=\"familiar\"")
                        .next()
                        .unwrap_or("")
                } else {
                    line
                })
            })
            .collect::<String>();
        assert!(!voyage.contains("familiar"));
        let fixes = fixes(&[BOARD, DECK_WALK, DEPART, &voyage].concat());
        assert_eq!(fixes.last(), Some(&DOCKED), "{fixes:#?}");
        assert!(fixes.contains(&at(7_116_355, false)), "{fixes:#?}");
        assert!(!fixes.contains(&Sailing::Lost), "{fixes:#?}");
    }
}
