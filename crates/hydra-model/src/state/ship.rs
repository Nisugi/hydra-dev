//! A ship, and the ocean it sails: what the game says of them.
//!
//! # A ship's room is a room; the water it sits in is not
//!
//! Aboard, `<nav>` names the deck the character stands on, the same number
//! on every ship of that hull. Where the ship is the game says only in
//! text: a second room printed in the room's own style, on departing, on
//! `LOOK OCEAN`, on `PEER`, and, while the ocean is watched, on the
//! `familiar` stream at every move. That second room is a **view**
//! ([`Waters`]). It never moves the character ([`Room`]), and the
//! `<compass>` the game sends after it is the view's, not the deck's
//! ([`Ship::holds_compass`]).
//!
//! # What is kept
//!
//! [`Ship::waters`] is the last view of where the ship is, as stated, and
//! [`Ship::legs`] the moves the game has told of. A move with no view after
//! it leaves the waters as they were stated: [`Waters::as_of`] against
//! [`Ship::moves`] says how many moves old they are, and working out where
//! that leaves the ship is for whoever holds the chart.
//!
//! Views are read as their lines arrive, not at the prompt, because a view
//! on the `familiar` stream belongs to no prompt's chunk and the compass
//! that follows one must be held before the prompt.

pub mod gear;
pub mod reports;

use std::collections::VecDeque;
use std::sync::OnceLock;

use super::Room;
use super::lines::ChunkLine;
use super::text::Pat;

/// The stream a watched ocean is shown on.
pub const WATCH_STREAM: &str = "familiar";

/// The hulls a player sails, as a room's title names them.
pub const HULLS: [&str; 6] = [
    "Sloop",
    "Brigantine",
    "Carrack",
    "Galleon",
    "Frigate",
    "Man O' War",
];

/// What an enemy ship's rooms are titled by, in place of a hull.
pub const ENEMY: &str = "Enemy Ship";

/// How many legs and events are kept; past it, the oldest go.
pub const MAX_KEPT: usize = 64;

/// The deck of a ship the character stands on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Aboard {
    /// The hull, `Sloop`; [`ENEMY`] aboard an enemy's.
    pub hull: String,
    /// The room of it, `Main Deck`.
    pub deck: String,
    /// Whether it is an enemy's ship.
    pub enemy: bool,
}

/// The deck of a ship `room` is, by its title: `Sloop, Main Deck`.
#[must_use]
pub fn aboard(room: &Room) -> Option<Aboard> {
    let title = room.title.as_deref()?;
    // The title carries the room's number when the player shows them.
    let title = match title.rsplit_once(" - ") {
        Some((name, number)) if number.trim().parse::<i64>().is_ok() => name,
        _ => title,
    };
    let (hull, deck) = title.trim().split_once(", ")?;
    let enemy = hull == ENEMY;
    (enemy || HULLS.contains(&hull)).then(|| Aboard {
        hull: hull.to_owned(),
        deck: deck.to_owned(),
        enemy,
    })
}

/// A room seen from the ship: the water it is in, the pier it lies at, or
/// the water a heading away.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Waters {
    /// The room's title: an ocean's name at sea, a pier's in port.
    pub title: String,
    /// The game's number for the room, when the player shows them.
    pub uid: Option<i64>,
    /// Its description, as printed.
    pub description: String,
    /// The headings the game listed, as it named them.
    pub open: Vec<String>,
    /// `true` when the list was `Open waters:`, `false` when it was a land
    /// room's paths: the ship lies at a pier.
    pub at_sea: bool,
    /// The port that can be docked at from here: `diverse` of `a diverse
    /// port`.
    pub port: Option<String>,
    /// Whether it came by the watched stream, not the main window.
    pub watched: bool,
    /// [`Ship::moves`] when it was stated.
    pub as_of: u32,
    /// The server's second at the prompt before it, when one is known.
    pub at: Option<u32>,
}

/// The pier the ship lies at: where it was last brought in to, or put by a
/// dock handler.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Berth {
    /// How the game described the port, `diverse`, when it came in from
    /// the sea; `None` when a dock handler put it there.
    pub port: Option<String>,
    /// The pier it lies at: `North 'Haven Quay, Green Pier`.
    pub pier: String,
    /// [`Ship::moves`] when it was put there.
    pub as_of: u32,
}

/// The land room the character last stepped aboard from: a pier, when the
/// ship lay at one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Boarded {
    /// The room's number.
    pub from: i64,
    /// [`Ship::moves`] when it was.
    pub as_of: u32,
}

/// What dock handlers have said of launching a ship from storage. Each
/// count only grows: a change of one is the answer to an asking.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Launch {
    /// The hull a handler last named in launching it, as a room's title
    /// names it.
    pub hull: Option<&'static str>,
    /// The silvers it costs, as a handler last put it.
    pub fee: Option<u32>,
    /// How many times a handler has named the fee.
    pub fees: u32,
    /// How many times a handler has named the pier the ship is at.
    pub piers: u32,
    /// How many times a handler has turned the character away for want of
    /// the fee.
    pub refusals: u32,
}

/// How fast a move was made, by how the game worded it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    /// `drifts slowly ..., its sails fully raised`.
    Drifting,
    /// `cuts through the ocean, heading ...`.
    Sailing,
    /// `... at full speed`.
    FullSpeed,
}

/// One move of the ship.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leg {
    /// Which move it was: [`Ship::moves`] after it.
    pub ordinal: u32,
    /// The heading, as the game named it: `north`.
    pub heading: String,
    /// How fast.
    pub pace: Pace,
}

/// What `PEER` last showed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Peer {
    /// The heading peered along, as typed back by the game: `west`.
    pub heading: String,
    /// The rooms seen that way, nearest first.
    pub seen: Vec<Waters>,
    /// The headings the game then said the ship can sail.
    pub sailable: Vec<String>,
}

/// Something that happened to the ship.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShipEvent {
    /// It left its pier for the open sea.
    Departed,
    /// It moved a room.
    Moved(Leg),
    /// It was brought in to a pier.
    Docked {
        /// How the game described the port: `diverse`.
        port: String,
        /// The pier it was directed to.
        pier: String,
    },
    /// Another ship made for it.
    Sighted {
        /// The other ship's id.
        id: Option<String>,
        /// As the game named it: `dark battle-marred sloop`.
        name: String,
    },
}

/// A view under way: its title read, its list of headings still to come.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Opening {
    waters: Waters,
    /// The heading peered along, when `PEER` showed it.
    peered: bool,
}

/// How far `PEER`'s answer has come.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Peering {
    /// It is not answering.
    #[default]
    No,
    /// The rooms seen are being shown.
    Views,
    /// The headings the ship can sail are being listed.
    Sailable,
}

/// What the game has said of the ship the character sails and of the ocean.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ship {
    /// Where the ship is, as last stated.
    pub waters: Option<Waters>,
    /// The pier the ship lies at, until it departs.
    pub berth: Option<Berth>,
    /// Whether the ocean is watched: its views arrive on their own stream
    /// at every move. From `WATCH OCEAN`'s answer, or a view so arriving.
    pub watched_ocean: bool,
    /// Where the character stepped aboard from: the pier, in port, when
    /// neither a dock handler nor an arrival named it.
    pub boarded: Option<Boarded>,
    /// The land room just left, by its number, until the room arrived in
    /// is named: a deck, and it is where the character boarded from.
    left: Option<i64>,
    /// What a dock handler last said of launching the ship.
    pub launch: Launch,
    /// How many moves the game has told of. Wraps.
    pub moves: u32,
    /// The latest moves, oldest first.
    pub legs: VecDeque<Leg>,
    /// What `PEER` last showed.
    pub peer: Option<Peer>,
    /// The captain's map, as last looked at.
    pub chart: Option<reports::Chart>,
    /// The ship's fittings and what state they are in.
    pub gear: gear::Gear,
    /// Each ship owned, by hull, as `SHIP INFO` gave it.
    pub owned: std::collections::BTreeMap<String, reports::ShipInfo>,
    /// The character's standing in the trade: reputation, roles, task.
    pub osa: reports::Osa,
    /// The weather by sea, as a dock handler last told it.
    pub weather: Vec<reports::SeaWeather>,
    /// The view whose lines are arriving on the main window.
    main: Option<Opening>,
    /// The view whose lines are arriving on the watched stream.
    watched: Option<Opening>,
    /// A view was shown on the main window since the last prompt.
    viewed: bool,
    /// The watched stream is open.
    watching: bool,
    /// How far `PEER`'s answer has come, until the prompt.
    peering: Peering,
    events: VecDeque<ShipEvent>,
}

struct Patterns {
    title: Pat,
    docking: Pat,
    moved: Pat,
    arrived: Pat,
    peered: Pat,
    sighted: Pat,
    retrieved: Pat,
    fee: Pat,
}

fn patterns() -> &'static Patterns {
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| Patterns {
        title: Pat::new(r"^\[(.+)\](?: \((-?\d+)\))?$"),
        docking: Pat::new(r"Potential docking options include an? (.+?) port\."),
        moved: Pat::new(
            r"^The .+? (?:(drifts slowly) (\w+), its sails fully raised|cuts through the ocean, heading (\w+?)( at full speed)?)\.$",
        ),
        arrived: Pat::new(
            r"drifts steadily toward the (.+?) port\.  Shouts are heard from the piers nearby directing the .+? to (.+?)\.  As the ",
        ),
        peered: Pat::new(r"^You peer (\w+) and see \.\.\.$"),
        sighted: Pat::new(r"^An? (.+?) carves through the ocean toward your "),
        fee: Pat::new(r"You're about to launch your (.+?)\.  It'll cost about ([\d,]+) silvers to get it ready\."),
        retrieved: Pat::new(
            r#"(?:"Looks like we have some space around the (.+?)\."|"What\?  You already have a ship docked at the (.+?)!")"#,
        ),
    })
}

/// The preset the line opens in: `roomName`, `roomDesc`.
fn preset(line: &ChunkLine) -> Option<&str> {
    line.runs
        .runs
        .iter()
        .find(|run| !run.text.trim().is_empty())
        .and_then(|run| run.style.preset.as_deref())
        .map(str::trim)
}

impl Ship {
    /// A stream opened.
    pub(super) fn stream_opened(&mut self, id: &str) {
        if id == WATCH_STREAM {
            self.watching = true;
            self.watched = None;
        }
    }

    /// The open stream closed: a view half shown on it is not one.
    pub(super) fn stream_closed(&mut self) {
        self.watching = false;
        self.watched = None;
    }

    /// Whether a `<compass>` arriving now is a view's and not the deck's.
    #[must_use]
    pub const fn holds_compass(&self) -> bool {
        self.watching || self.viewed
    }

    /// A prompt: what the main window was showing is over.
    pub(super) fn prompted(&mut self) {
        self.main = None;
        self.viewed = false;
        self.peering = Peering::No;
    }

    /// Forget the voyage: where the ship is and the state of its fittings.
    /// What is owned and the character's standing are kept.
    pub fn lapse(&mut self) {
        let kept = Self {
            owned: std::mem::take(&mut self.owned),
            osa: std::mem::take(&mut self.osa),
            weather: std::mem::take(&mut self.weather),
            events: std::mem::take(&mut self.events),
            moves: self.moves,
            ..Self::default()
        };
        *self = kept;
    }

    /// Every event since the last call, oldest first.
    pub fn take_events(&mut self) -> Vec<ShipEvent> {
        self.events.drain(..).collect()
    }

    fn note(&mut self, event: ShipEvent) {
        if self.events.len() >= MAX_KEPT {
            self.events.pop_front();
        }
        self.events.push_back(event);
    }

    /// An arrival, from the land room `land` or from none.
    pub(super) fn left(&mut self, land: Option<i64>) {
        self.left = land;
    }

    /// The room arrived in was named: a deck, stepped onto from land, and
    /// that land is where the character boarded from.
    pub(super) fn named(&mut self, on_deck: bool) {
        if on_deck && let Some(from) = self.left.take() {
            self.boarded = Some(Boarded {
                from,
                as_of: self.moves,
            });
            // A ship stepped onto from land may be another than the one
            // whose fittings were last read: nothing of those is known of
            // this one but the gangplank just walked.
            self.gear = gear::Gear {
                gangplank_out: Some(true),
                ..gear::Gear::default()
            };
        }
    }

    /// A dock handler naming the pier the ship is at: on putting it there,
    /// or on being asked for a ship already out.
    pub(super) fn read_retrieval(&mut self, texts: &[String]) {
        let pier = texts.iter().find_map(|text| {
            let found = patterns().retrieved.captures(text)?;
            found
                .get(1)
                .or_else(|| found.get(2))
                .map(|pier| pier.as_str().to_owned())
        });
        if let Some(pier) = pier {
            self.launch.piers = self.launch.piers.wrapping_add(1);
            self.berth = Some(Berth {
                port: None,
                pier,
                as_of: self.moves,
            });
        }
        for text in texts {
            if let Some(found) = patterns().fee.captures(text) {
                self.launch.hull = HULLS
                    .iter()
                    .copied()
                    .find(|hull| hull.eq_ignore_ascii_case(&found[1]));
                self.launch.fee = super::numbers::grouped(&found[2]);
                self.launch.fees = self.launch.fees.wrapping_add(1);
            }
            if text.contains("come back to me when you have enough money for our arrangement") {
                self.launch.refusals = self.launch.refusals.wrapping_add(1);
            }
        }
    }

    /// One line as it arrives, on the main window or the watched stream,
    /// while the character is aboard.
    pub(super) fn line_arrived(&mut self, line: &ChunkLine, watched: bool, at: Option<u32>) {
        let text = line.text();
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        if self.view_line(line, text, watched, at) || watched {
            return;
        }
        let p = patterns();
        if self.peering == Peering::Sailable {
            if let Some(peer) = &mut self.peer
                && !text.contains(' ')
            {
                peer.sailable.push(text.to_ascii_lowercase());
                return;
            }
            self.peering = Peering::No;
        }
        if let Some(found) = p.peered.captures(text) {
            self.peering = Peering::Views;
            self.peer = Some(Peer {
                heading: found[1].to_owned(),
                ..Peer::default()
            });
        } else if self.peering == Peering::Views
            && text.starts_with("Then, scanning along the horizon")
        {
            self.peering = Peering::Sailable;
        } else if let Some(found) = p.moved.captures(text) {
            self.moved(&found);
        } else if text.ends_with("starts to rock as it drifts out into the open sea...") {
            self.berth = None;
            // The game stops watching the ocean between voyages, and does
            // not say when: each voyage watches it afresh.
            self.watched_ocean = false;
            self.note(ShipEvent::Departed);
        } else if text.starts_with("You begin to watch the ocean waters")
            || text == "You are already watching the ocean."
        {
            self.watched_ocean = true;
        } else if text == "You're already out on the ocean!" {
            // Refused a departure: at sea, whatever else is known.
            self.berth = None;
            self.waters.get_or_insert_with(Waters::default).at_sea = true;
        } else if let Some(found) = p.arrived.captures(text) {
            self.gear.made_fast();
            self.berth = Some(Berth {
                port: Some(found[1].to_owned()),
                pier: found[2].to_owned(),
                as_of: self.moves,
            });
            self.note(ShipEvent::Docked {
                port: found[1].to_owned(),
                pier: found[2].to_owned(),
            });
        } else if let Some(found) = p.sighted.captures(text) {
            let id = line
                .objects()
                .next()
                .and_then(|link| super::hands::object_id(Some(link)));
            self.note(ShipEvent::Sighted {
                id,
                name: found[1].to_owned(),
            });
        }
    }

    fn moved(&mut self, found: &regex::Captures<'_>) {
        let (heading, pace) = match (found.get(2), found.get(3)) {
            (Some(heading), _) => (heading.as_str(), Pace::Drifting),
            (None, Some(heading)) if found.get(4).is_some() => (heading.as_str(), Pace::FullSpeed),
            (None, Some(heading)) => (heading.as_str(), Pace::Sailing),
            (None, None) => return,
        };
        self.moves = self.moves.wrapping_add(1);
        // The move says how the sail stands: furled and drifting, fully
        // open and at full speed, or between. One sail is known this way:
        // the main deck's, the only one on a sloop.
        let sail = match pace {
            Pace::Drifting => gear::Sail::Raised,
            Pace::Sailing => gear::Sail::Half,
            Pace::FullSpeed => gear::Sail::Lowered,
        };
        self.gear.sails.insert("Main Deck".to_owned(), sail);
        // And a ship that moves is at sea, whatever was known before.
        self.berth = None;
        self.waters.get_or_insert_with(Waters::default).at_sea = true;
        let leg = Leg {
            ordinal: self.moves,
            heading: heading.to_owned(),
            pace,
        };
        if self.legs.len() >= MAX_KEPT {
            self.legs.pop_front();
        }
        self.legs.push_back(leg.clone());
        self.note(ShipEvent::Moved(leg));
    }

    /// A line of a view, or one that opens it. `true` when it was.
    fn view_line(&mut self, line: &ChunkLine, text: &str, watched: bool, at: Option<u32>) -> bool {
        let p = patterns();
        if preset(line) == Some("roomName") {
            let Some(found) = p.title.captures(text) else {
                return false;
            };
            let title = found[1].to_owned();
            // The deck's own title is the room looked at, not a view.
            let own = title
                .split_once(", ")
                .is_some_and(|(hull, _)| hull == ENEMY || HULLS.contains(&hull));
            let opening = (!own).then(|| Opening {
                waters: Waters {
                    title,
                    uid: found.get(2).and_then(|uid| uid.as_str().parse().ok()),
                    watched,
                    as_of: self.moves,
                    at,
                    ..Waters::default()
                },
                peered: self.peering == Peering::Views && !watched,
            });
            if watched {
                self.watched = opening;
            } else {
                self.viewed = opening.is_some();
                self.main = opening;
            }
            return true;
        }
        let slot = if watched {
            &mut self.watched
        } else {
            &mut self.main
        };
        let Some(opening) = slot else {
            return false;
        };
        let listed = text
            .strip_prefix("Open waters: ")
            .map(|list| (list, true))
            .or_else(|| {
                text.strip_prefix("Obvious paths: ")
                    .map(|list| (list, false))
            })
            .or_else(|| {
                text.strip_prefix("Obvious exits: ")
                    .map(|list| (list, false))
            });
        if let Some((list, at_sea)) = listed {
            opening.waters.open = list
                .split(", ")
                .map(str::trim)
                .filter(|heading| !heading.is_empty() && *heading != "none")
                .map(str::to_owned)
                .collect();
            opening.waters.at_sea = at_sea;
            let done = slot.take();
            if let Some(done) = done {
                self.seen(done);
            }
            return true;
        }
        if preset(line) == Some("roomDesc") && opening.waters.description.is_empty() {
            text.clone_into(&mut opening.waters.description);
            opening.waters.port = p.docking.captures(text).map(|found| found[1].to_owned());
            return true;
        }
        false
    }

    /// A view shown whole.
    fn seen(&mut self, opening: Opening) {
        if opening.peered {
            if let Some(peer) = &mut self.peer {
                peer.seen.push(opening.waters);
            }
        } else {
            // A pier looked at from the deck: the ship lies at it. Kept as the
            // berth, which a watched ocean view in port does not replace.
            if !opening.waters.at_sea && !opening.waters.watched {
                self.berth = Some(Berth {
                    port: None,
                    pier: opening.waters.title.clone(),
                    as_of: self.moves,
                });
            }
            if opening.waters.watched {
                self.watched_ocean = true;
            }
            self.waters = Some(opening.waters);
        }
    }
}

impl super::GameState {
    /// `<compass>`: the room's exits, unless it follows a room seen from a
    /// ship's deck, when it is that room's.
    ///
    /// `Some` even when empty: the server said there are no cardinal exits,
    /// which is not "not told". See `Room::exits`.
    pub(super) fn apply_compass(&mut self, directions: &[String]) {
        if !self.ship.holds_compass() {
            self.room.exits = Some(directions.to_vec());
        }
    }

    /// A stream opened: a worn list begins, or the watched ocean speaks.
    pub(super) fn stream_opened(&mut self, id: &str) {
        self.list_opened(id);
        self.ship.stream_opened(id);
    }

    /// A line as it arrives, for the ship's reader: only aboard a ship.
    pub(super) fn ship_line(&mut self, line: &ChunkLine, watched: bool) {
        if aboard(&self.room).is_some() {
            self.ship.line_arrived(line, watched, self.game_time);
        }
    }

    /// A closed chunk, for the ship's reports and fittings.
    pub(super) fn ship_chunk(&mut self, texts: &[String]) {
        let deck = aboard(&self.room);
        let at = self.game_time;
        self.ship.read_reports(texts);
        self.ship.read_retrieval(texts);
        self.ship.read_chart(texts, at);
        self.ship
            .gear
            .read_chunk(texts, deck.as_ref().map(|deck| deck.deck.as_str()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pattern_compiles() {
        let p = patterns();
        for pattern in [
            &p.title,
            &p.docking,
            &p.moved,
            &p.arrived,
            &p.peered,
            &p.sighted,
            &p.retrieved,
            &p.fee,
        ] {
            assert!(pattern.compiled());
        }
    }

    #[test]
    fn a_title_names_the_hull_and_the_deck() {
        let room = |title: &str| {
            let mut room = Room::default();
            room.title = Some(title.to_owned());
            room
        };
        let helm = aboard(&room("Sloop, Helm - -7117011")).expect("aboard");
        assert_eq!((helm.hull.as_str(), helm.deck.as_str()), ("Sloop", "Helm"));
        let nest = aboard(&room("Man O' War, Forward Crow's Nest")).expect("aboard");
        assert_eq!(nest.deck, "Forward Crow's Nest");
        assert!(
            aboard(&room("Enemy Ship, Main Deck"))
                .expect("aboard")
                .enemy
        );
        assert_eq!(aboard(&room("Solhaven, North Market - 4209030")), None);
        assert_eq!(aboard(&room("Town Square, West")), None);
    }
}
