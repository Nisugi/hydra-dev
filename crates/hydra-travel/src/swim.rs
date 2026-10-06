//! The swims of Sailor's Grief: four places with open water between them,
//! and no way from one to another but through it.
//!
//! The water is one room to the map, many to the game: a grid of
//! `[Spicers' Sea, Waters]`, swum a square at a time. Three of the places
//! lie still on it ([`Place::lies`]), so the strokes from one of them to
//! another are known ([`strokes`]). The Contempt is a ship, and drifts from
//! anchorage to anchorage: a swim to or from it is found by `sense`, which
//! says which way the swimmer lies from a place ([`sensed`]), a stroke at a
//! time. Every swim ends by sensing, the known strokes too: the place is
//! swum into only when the game says it is a short swim away.
//!
//! **Pure**: the places, the strokes and the reading of `sense`. Sending
//! them is the journey's.

/// The title of every square of the water.
pub const WATERS: &str = "Spicers' Sea, Waters";

/// The swimming a walker needs for the water to be a way.
pub const RANKS: u32 = 101;

/// The stamina a swimmer keeps before each stroke.
pub const STAMINA: i32 = 15;

/// One of the four places.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The Contempt: a ship, and the nearest thing to a town.
    Contempt,
    /// The wrecks of Sailor's Grief.
    Wrecks,
    /// The Seat of Storms.
    Seat,
    /// Talon Isle, where a ship of the character's own docks.
    Talon,
}

impl Place {
    /// Every place.
    pub const ALL: [Place; 4] = [Place::Contempt, Place::Wrecks, Place::Seat, Place::Talon];

    /// What the game calls it, after `sense` and `swim`.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Place::Contempt => "contempt",
            Place::Wrecks => "sailor",
            Place::Seat => "seat",
            Place::Talon => "talon",
        }
    }

    /// What a player calls it.
    #[must_use]
    pub const fn named(self) -> &'static str {
        match self {
            Place::Contempt => "the Contempt",
            Place::Wrecks => "the wrecks of Sailor's Grief",
            Place::Seat => "the Seat of Storms",
            Place::Talon => "Talon Isle",
        }
    }

    /// Its rooms the water is entered from, by the map's ids.
    #[must_use]
    pub const fn shores(self) -> &'static [u32] {
        match self {
            Place::Contempt => &[35597],
            Place::Wrecks => &[35608],
            Place::Seat => &[35670],
            Place::Talon => &[35620, 35622, 35623, 35624, 35625, 35626, 35627, 35628],
        }
    }

    /// What is sent on its shore to enter the water: the Contempt's deck is
    /// jumped from.
    #[must_use]
    pub const fn enter(self) -> &'static str {
        match self {
            Place::Contempt => "jump water",
            _ => "swim water",
        }
    }

    /// Where it lies on the water, squares east and south of the Seat of
    /// Storms; `None` for the Contempt, which drifts.
    #[must_use]
    pub const fn lies(self) -> Option<(i32, i32)> {
        match self {
            Place::Contempt => None,
            Place::Wrecks => Some((12, 12)),
            Place::Seat => Some((0, 0)),
            Place::Talon => Some((19, 10)),
        }
    }
}

/// The strokes from `from` to `to`, when both lie still: the slanting ones
/// first, then the straight. Empty when either drifts, or they are one.
#[must_use]
pub fn strokes(from: Place, to: Place) -> Vec<&'static str> {
    let (Some(from), Some(to)) = (from.lies(), to.lies()) else {
        return Vec::new();
    };
    let (east, south) = (to.0 - from.0, to.1 - from.1);
    let across = if east < 0 { "west" } else { "east" };
    let down = if south < 0 { "north" } else { "south" };
    let slant = match (south < 0, east < 0) {
        (true, true) => "northwest",
        (true, false) => "northeast",
        (false, true) => "southwest",
        (false, false) => "southeast",
    };
    let (east, south) = (east.unsigned_abs() as usize, south.unsigned_abs() as usize);
    let slanting = east.min(south);
    let mut strokes = vec![slant; slanting];
    strokes.extend(std::iter::repeat_n(across, east - slanting));
    strokes.extend(std::iter::repeat_n(down, south - slanting));
    strokes
}

/// What `sense <place>` answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sensed {
    /// The place is a short swim away: `swim <place>` reaches it.
    Near,
    /// The swimmer lies this way from the place; the stroke toward it is
    /// the other way ([`toward`]).
    Off(&'static str),
}

/// Read the answer to `sense <place>` out of `lines`; `None` when none of
/// them is one.
#[must_use]
pub fn sensed<S: AsRef<str>>(lines: &[S]) -> Option<Sensed> {
    lines.iter().find_map(|line| {
        let line = line.as_ref();
        if line.contains("is just a short swim away") {
            return Some(Sensed::Near);
        }
        let rest = line.split_once("you are somewhere to the ")?.1;
        let way = rest.split_once(" of")?.0;
        WAYS.iter()
            .find(|(from, _)| *from == way)
            .map(|(from, _)| Sensed::Off(from))
    })
}

/// How the game ends the answer to a stroke the sea turned back: the
/// swimmer is where it was.
pub const TURNED_BACK: &str = "and you retreat back to safer waters.";

/// What the game says of a wind that carries the swimmer: where to is not
/// said.
pub const CARRIED: &str = "A sudden tailwind catches you by surprise";

/// The eight ways a stroke is sent.
pub const WAYS_OUT: [&str; 8] = [
    "north",
    "northeast",
    "east",
    "southeast",
    "south",
    "southwest",
    "west",
    "northwest",
];

/// Each way, and the way back.
const WAYS: [(&str, &str); 8] = [
    ("north", "south"),
    ("northeast", "southwest"),
    ("east", "west"),
    ("southeast", "northwest"),
    ("south", "north"),
    ("southwest", "northeast"),
    ("west", "east"),
    ("northwest", "southeast"),
];

/// The stroke that brings a swimmer lying `off` a place toward it.
#[must_use]
pub fn toward(off: &str) -> Option<&'static str> {
    WAYS.iter()
        .find(|(from, _)| *from == off)
        .map(|(_, back)| *back)
}

/// The place `room` is a shore of.
#[must_use]
pub fn shore_of(room: u32) -> Option<Place> {
    Place::ALL
        .into_iter()
        .find(|place| place.shores().contains(&room))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strokes_between_places_that_lie_still() {
        let wrecks_to_talon = strokes(Place::Wrecks, Place::Talon);
        assert_eq!(
            wrecks_to_talon,
            [
                "northeast",
                "northeast",
                "east",
                "east",
                "east",
                "east",
                "east"
            ]
        );
        let seat_to_talon = strokes(Place::Seat, Place::Talon);
        assert_eq!(seat_to_talon.len(), 19);
        assert_eq!(seat_to_talon[9], "southeast");
        assert_eq!(seat_to_talon[10], "east");
        assert_eq!(strokes(Place::Talon, Place::Seat)[0], "northwest");
        assert_eq!(strokes(Place::Wrecks, Place::Seat), ["northwest"; 12]);
        // The Contempt drifts: nothing is known but by sensing.
        assert!(strokes(Place::Contempt, Place::Talon).is_empty());
        assert!(strokes(Place::Seat, Place::Contempt).is_empty());
        assert!(strokes(Place::Seat, Place::Seat).is_empty());
    }

    #[test]
    fn sense_says_which_way_the_swimmer_lies_or_that_it_is_near() {
        let off = ["You intuit that you are somewhere to the northwest of Talon Isle."];
        assert_eq!(sensed(&off), Some(Sensed::Off("northwest")));
        assert_eq!(toward("northwest"), Some("southeast"));
        let near = ["Roundtime: 1 sec.", "Talon Isle is just a short swim away."];
        assert_eq!(sensed(&near), Some(Sensed::Near));
        assert_eq!(sensed(&["Try as you might, you sense nothing."]), None);
        assert_eq!(toward("up"), None);
    }

    #[test]
    fn a_shore_is_its_places() {
        assert_eq!(shore_of(35597), Some(Place::Contempt));
        assert_eq!(shore_of(35625), Some(Place::Talon));
        assert_eq!(shore_of(228), None);
    }
}
