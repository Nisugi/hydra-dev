//! A voyage: the ship sailed from where it is to a port.
//!
//! # The wheel is touched where the course bends
//!
//! A ship keeps the heading its wheel is turned to, a room after a room,
//! until the wheel is turned again. So [`Voyage`] does not steer each room:
//! each time it is asked, it takes the course from the room the ship is in
//! ([`Ocean::course`]) and looks at where the game last said the wheel is
//! turned. They differ only where the course bends, or after something has
//! thrown the ship off, and only then is the wheel turned. Off the port,
//! the wheel is turned to the port, and the game brings the ship in.
//!
//! Because the course is taken afresh from where the ship *is*, a ship
//! carried somewhere else needs no remedy of its own: the next course
//! starts there.
//!
//! # The character is free of the wheel
//!
//! A room of the ocean takes a quarter of a minute to cross, and nothing
//! needs the wheel in between. So the character may walk the ship as it
//! likes. When something needs doing on another deck -- the wheel turned,
//! the anchor raised, the sail let out -- it is given [`GRACE`] seconds to
//! come there itself, and only then walked there. It is never walked back.
//!
//! # What goes wrong at sea
//!
//! The model reads each of these off the game and the voyage sees it in the
//! ship's fittings: a swell drops the anchor, and it is raised; the sail
//! comes loose, and it is let out again; the wheel spins free, and it is
//! turned back.
//!
//! # Wind
//!
//! A character who can calls wind into the sail every [`BREEZE_EVERY`]
//! seconds: the wind's ending is said at the sail, a deck from the wheel,
//! so the clock is kept and not the game's word. It walks there as the ship
//! enters a room, when the next room is longest off.

use hydra_map::{Heading, Ocean, Sailing};
use hydra_model::GameState;
use hydra_model::state::ship::gear::Sail;
use hydra_model::state::ship::{Aboard, aboard};

use super::{Act, go};

/// Seconds between calls of wind into the sail.
pub const BREEZE_EVERY: u64 = 360;

/// Seconds a character elsewhere on the ship is given to come to what
/// needs doing before it is walked there.
pub const GRACE: u64 = 5;

/// The most times one thing is sent while nothing changes.
const MOST: u8 = 6;

/// What a voyage is doing, for its counts: a change of it starts them over.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Doing {
    /// The room the ship is in, and what was being sent there.
    room: Option<i64>,
    what: &'static str,
    sent: u8,
}

/// How far calling wind into the sail has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wind {
    /// It is not being called.
    Still,
    /// It is due: the character is on its way to the sail.
    Due,
    /// The spell is prepared, and still to be cast.
    Prepared,
}

/// A ship being sailed to a port.
#[derive(Clone, Debug)]
pub struct Voyage {
    /// The room of the ocean sailed for: a port's, or one of the open sea.
    goal: i64,
    /// The spell the character calls wind into the sail with, if any.
    breeze: Option<u32>,
    /// When wind was last called, in the voyage's seconds.
    breezed: u64,
    /// The moves the game had told of when wind was last thought of.
    moves: u32,
    /// How far calling wind has come.
    wind: Wind,
    doing: Doing,
    /// When something first needed the character on another deck.
    needed: Option<u64>,
    /// Whether Hydra itself walked the character off the helm, for the
    /// sail: it walks back, so the next turn of the wheel is not late.
    strayed: bool,
    /// The rooms still to sail, the ship's first: what the chart shows.
    course: Vec<i64>,
    /// The last room of the ocean the ship was in.
    sailed: Option<i64>,
    /// When the wheel was first wanted and the character was not at it:
    /// the room, the voyage's second, and the deck it was on.
    wanted: Option<(i64, u64, String)>,
    /// What is to be said of the voyage, once.
    notes: Vec<String>,
    /// The course last found, by the room and the heading held it was found
    /// from: the search is over the whole ocean, and is asked at every line
    /// the game sends.
    found: Option<Found>,
}

/// A course found: from where, holding what; its rooms, the ship's first;
/// and the heading its first leg takes.
#[derive(Clone, Debug)]
struct Found {
    from: (i64, Option<Heading>),
    rooms: Vec<i64>,
    heading: Option<Heading>,
}

impl Voyage {
    /// To the port whose room of the ocean is `goal`, begun at `now`
    /// seconds, wind called into the sail just before by a character who
    /// can (`breeze`).
    #[must_use]
    pub fn new(goal: i64, breeze: Option<u32>, now: u64) -> Self {
        Self {
            goal,
            breeze,
            breezed: now,
            moves: 0,
            wind: Wind::Still,
            doing: Doing::default(),
            needed: None,
            strayed: false,
            wanted: None,
            notes: Vec::new(),
            found: None,
            course: Vec::new(),
            sailed: None,
        }
    }

    /// The rooms still to sail, the ship's own first; empty in port.
    #[must_use]
    pub fn course(&self) -> &[i64] {
        &self.course
    }

    /// Wind is to be called into the sail at the first chance: after the
    /// wheel is turned and the anchor is up.
    pub fn wind_now(&mut self) {
        if self.breeze.is_some() {
            self.wind = Wind::Due;
        }
    }

    /// What the voyage has to say since last asked: a turn made late, and
    /// why.
    pub fn notes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notes)
    }

    /// Count one more sending of `what` in `room`; `false` once it has been
    /// sent too often with nothing changing.
    fn again(&mut self, room: Option<i64>, what: &'static str) -> bool {
        if self.doing.room != room || self.doing.what != what {
            self.doing = Doing {
                room,
                what,
                sent: 0,
            };
        }
        self.doing.sent += 1;
        self.doing.sent <= MOST
    }

    /// The next thing to do: by what `state` has been told, where the ship
    /// is (`at`), and the voyage's clock, `now` seconds.
    pub fn next(&mut self, ocean: &Ocean, state: &GameState, at: Sailing, now: u64) -> Act {
        // Between a room's number and its title the room has no name: a
        // step across the deck is not leaving the ship.
        if state.room.title.is_none() {
            return Act::Wait;
        }
        let Some(deck) = aboard(&state.room) else {
            return Act::Stop("you have left the ship.".to_owned());
        };
        let gear = &state.ship.gear;
        let room = match at {
            // Brought in: the gangplank out, and it is over -- at the port
            // sailed for. One not known by name is the port of the last
            // room sailed.
            Sailing::Docked { port } => {
                self.course.clear();
                if port.or(self.sailed) != Some(self.goal) {
                    return Act::Stop(
                        "the ship has come in at another port than the one I sailed for."
                            .to_owned(),
                    );
                }
                if gear.gangplank_out == Some(true) {
                    return Act::Done;
                }
                return self
                    .attend(
                        &deck,
                        "Main Deck",
                        (None, "gangplank"),
                        now,
                        "push gangplank",
                    )
                    .unwrap_or(Act::Done);
            }
            // At the room sailed for, on the open sea: the anchor goes down,
            // or the ship sails on the way the wheel is turned.
            Sailing::At { room, .. } if room == self.goal && ocean.port_at(room).is_none() => {
                self.sailed = Some(room);
                self.course = vec![room];
                if gear.anchor_up == Some(false) {
                    return Act::Done;
                }
                return self
                    .attend(&deck, "Helm", (Some(room), "anchor"), now, "kick capstan")
                    .unwrap_or_else(|| Act::Stop("the anchor will not go down.".to_owned()));
            }
            Sailing::At { room, .. } => {
                self.sailed = Some(room);
                room
            }
            Sailing::Ashore | Sailing::Lost => {
                return Act::Stop(
                    "I have lost the ship's place: look at the ocean, and sail again.".to_owned(),
                );
            }
        };
        // From the heading the wheel holds, so a run is sailed out.
        let held = gear
            .wheel
            .as_deref()
            .and_then(|wheel| wheel.strip_prefix("to the "))
            .and_then(Heading::named);
        let Some(found) = self.find(ocean, room, held) else {
            return Act::Stop("I find no course from here.".to_owned());
        };
        self.course.clone_from(&found.rooms);
        // The wheel: to the course's heading, or to the port off it.
        let heading = found.heading;
        self.found = Some(found);
        if !turned_to(gear.wheel.as_deref(), heading) {
            let turn = format!("turn wheel {}", heading.map_or("port", Heading::word));
            self.wheel_wanted(&deck, room, now);
            return self
                .attend(&deck, "Helm", (Some(room), "wheel"), now, &turn)
                .unwrap_or_else(|| {
                    Act::Stop("the wheel will not turn where I turn it.".to_owned())
                });
        }
        if gear.anchor_up == Some(false) {
            return self
                .attend(&deck, "Helm", (Some(room), "anchor"), now, "push capstan")
                .unwrap_or_else(|| Act::Stop("the anchor will not come up.".to_owned()));
        }
        if matches!(gear.sails.get("Main Deck"), Some(Sail::Raised | Sail::Half)) {
            return self
                .attend(&deck, "Main Deck", (Some(room), "sail"), now, "lower sail")
                .unwrap_or_else(|| Act::Stop("the sail will not stay out.".to_owned()));
        }
        if let Some(act) = self.wind(state, now) {
            return act;
        }
        self.needed = None;
        // Nothing to do. A character Hydra walked away from the helm is
        // walked back to it, a step at a time; one who wandered off alone
        // is left wherever it has wandered.
        if self.strayed {
            match go(&deck, "Helm") {
                Some(step) => return step,
                None => self.strayed = false,
            }
        }
        Act::Wait
    }

    /// The course from `room` holding `held`: the one found last, when it
    /// was found from there, else found now. `None`: no course.
    fn find(&mut self, ocean: &Ocean, room: i64, held: Option<Heading>) -> Option<Found> {
        let from = (room, held);
        if let Some(found) = self.found.take().filter(|found| found.from == from) {
            return Some(found);
        }
        let course = ocean.course_holding(room, held, self.goal)?;
        Some(Found {
            from,
            rooms: std::iter::once(room)
                .chain(course.rooms.iter().copied())
                .collect(),
            heading: course.legs.first().map(|leg| leg.heading),
        })
    }

    /// The wheel is wanted now, in `room`: noted when the character is not
    /// at it, and said when it is reached late, with where it was.
    fn wheel_wanted(&mut self, deck: &Aboard, room: i64, now: u64) {
        if deck.deck != "Helm" {
            self.wanted
                .get_or_insert_with(|| (room, now, deck.deck.clone()));
            return;
        }
        if let Some((at, since, from)) = self.wanted.take() {
            let late = now.saturating_sub(since);
            if late > GRACE + 5 {
                self.notes.push(format!(
                    "I was {late} seconds getting to the wheel from the {from}, wanted at {at}."
                ));
            }
        }
    }

    /// Send `line` from the deck `wanted`, for the thing `what` names: at
    /// once when the character is there, else once [`GRACE`] has gone by
    /// with it still elsewhere, a step toward it at a time. `None` when the
    /// line has been sent too often with nothing changing.
    fn attend(
        &mut self,
        deck: &Aboard,
        wanted: &str,
        what: (Option<i64>, &'static str),
        now: u64,
        line: &str,
    ) -> Option<Act> {
        let Some(step) = go(deck, wanted) else {
            self.needed = None;
            return self
                .again(what.0, what.1)
                .then(|| Act::Send(line.to_owned()));
        };
        let since = *self.needed.get_or_insert(now);
        Some(if now.saturating_sub(since) < GRACE {
            Act::Wait
        } else {
            self.strayed = true;
            step
        })
    }

    /// Wind called into the sail when it is due, begun as the ship enters a
    /// room: the walk to the sail, the spell, the cast.
    fn wind(&mut self, state: &GameState, now: u64) -> Option<Act> {
        let spell = self.breeze?;
        let deck = aboard(&state.room)?;
        if self.wind == Wind::Still {
            let entered = state.ship.moves != self.moves;
            self.moves = state.ship.moves;
            // By the clock: the game says nothing of the wind ending where the
            // wheel is, and what it says by the sail is of a recast's extra
            // gust, not the wind itself.
            let due = now.saturating_sub(self.breezed) >= BREEZE_EVERY;
            if !entered || !due {
                return None;
            }
            self.wind = Wind::Due;
        }
        let line = if self.wind == Wind::Due {
            format!("prep {spell}")
        } else {
            "cast sail".to_owned()
        };
        let act = self.attend(&deck, "Main Deck", (None, "wind"), now, &line);
        // The line itself, not a step toward the sail.
        if act.as_ref() == Some(&Act::Send(line)) {
            if self.wind == Wind::Due {
                self.wind = Wind::Prepared;
            } else {
                self.wind = Wind::Still;
                self.breezed = now;
            }
        }
        // Sent too often: let be until it is next due.
        if act.is_none() {
            self.wind = Wind::Still;
            self.breezed = now;
        }
        act
    }
}

/// Whether the wheel, as the game last said it is turned, is turned to
/// `heading`, or to the port when there is none.
fn turned_to(wheel: Option<&str>, heading: Option<Heading>) -> bool {
    match (wheel, heading) {
        (Some(wheel), Some(heading)) => wheel
            .strip_prefix("to the ")
            .is_some_and(|word| word == heading.word()),
        (Some(wheel), None) => wheel.starts_with("toward ") && wheel.ends_with("port"),
        (None, _) => false,
    }
}

#[cfg(test)]
mod tests {
    use hydra_map::{Navigator, ocean};
    use hydra_protocol::Parser;

    use super::*;

    const SOLHAVEN: i64 = 7_116_362;
    const KRAKENS_FALL: i64 = 7_116_096;

    /// A sloop just put to sea from Solhaven, the character at the helm.
    struct Sea {
        state: GameState,
        navigator: Navigator,
        parser: Parser,
    }

    impl Sea {
        fn off_solhaven() -> Sea {
            let mut sea = Sea {
                state: GameState::default(),
                navigator: Navigator::default(),
                parser: Parser::new(),
            };
            sea.on("Helm");
            sea.told(&[
                "The mistwood sloop starts to rock as it drifts out into the open sea...",
                "<style id=\"roomName\" />[The Great Western Sea]",
                "<style id=\"\"/><style id=\"roomDesc\"/>Waves.  <style id=\"\"/>Potential docking options include a diverse port.",
                "Open waters: north, northwest",
            ]);
            sea
        }

        fn told(&mut self, lines: &[&str]) {
            for line in lines
                .iter()
                .copied()
                .chain(["<prompt time=\"1\">&gt;</prompt>"])
            {
                for frame in self.parser.parse_line(line) {
                    self.state.apply(&frame);
                }
            }
        }

        fn on(&mut self, deck: &str) {
            let arrival = format!(
                "<nav rm='-7117011'/><streamWindow id='room' title='Room' subtitle=\" - Sloop, {deck}\" location='center' target='drop'/>"
            );
            self.told(&[arrival.as_str()]);
        }

        fn moved(&mut self, heading: &str) {
            let line = format!(
                "The mistwood sloop cuts through the ocean, heading {heading} at full speed."
            );
            self.told(&[line.as_str()]);
        }

        fn turned(&mut self, heading: &str) {
            let line = format!(
                "You grab hold of the wooden wheel and do your best to steer the ship to the {heading}."
            );
            self.told(&[line.as_str()]);
        }

        fn ask(&mut self, voyage: &mut Voyage, now: u64) -> Act {
            let ocean = ocean().as_ref().expect("the tables read");
            let at = self.navigator.fix(ocean, &self.state);
            voyage.next(ocean, &self.state, at, now)
        }
    }

    fn send(line: &str) -> Act {
        Act::Send(line.to_owned())
    }

    /// Northwest a room, then southwest for sixteen: the wheel is turned
    /// twice in seventeen rooms.
    #[test]
    fn the_wheel_is_turned_only_where_the_course_bends() {
        let mut sea = Sea::off_solhaven();
        let mut voyage = Voyage::new(KRAKENS_FALL, None, 0);
        assert_eq!(sea.ask(&mut voyage, 0), send("turn wheel northwest"));
        assert_eq!(voyage.course().first(), Some(&SOLHAVEN));
        assert_eq!(voyage.course().last(), Some(&KRAKENS_FALL));
        sea.turned("northwest");
        assert_eq!(sea.ask(&mut voyage, 1), Act::Wait);
        sea.moved("northwest");
        assert_eq!(sea.ask(&mut voyage, 20), send("turn wheel southwest"));
        sea.turned("southwest");
        for room in 0..15 {
            sea.moved("southwest");
            assert_eq!(sea.ask(&mut voyage, 40 + room), Act::Wait, "room {room}");
        }
        sea.moved("southwest");
        assert_eq!(sea.ask(&mut voyage, 400), send("turn wheel south"));
    }

    /// A swell, a sail come loose and a wheel spun free are each put right,
    /// and the ship carried off its course takes a new one from where it is.
    #[test]
    fn what_goes_wrong_at_sea_is_put_right() {
        let mut sea = Sea::off_solhaven();
        let mut voyage = Voyage::new(KRAKENS_FALL, None, 0);
        sea.turned("northwest");
        sea.told(&["A large swell crashes into the side of the mistwood sloop."]);
        assert_eq!(sea.ask(&mut voyage, 1), send("push capstan"));
        sea.told(&["The wooden capstan clicks audibly into a locking position as the anchor settles against the hull."]);
        assert_eq!(sea.ask(&mut voyage, 2), Act::Wait);

        sea.on("Main Deck");
        sea.told(&["The canvas sail is already lowered as far as it can go!"]);
        sea.told(&["The sound of ropes coming free of the rigging fills the air."]);
        assert_eq!(sea.ask(&mut voyage, 3), send("lower sail"));
        sea.told(&["Holding the line in both hands you slowly lower the canvas sail until it is fully open."]);
        assert_eq!(sea.ask(&mut voyage, 4), Act::Wait, "left by the sail");

        // The wheel spins free with the character a deck away: it is given
        // a moment to come back, then walked there.
        sea.told(&["The mistwood sloop suddenly drifts from its course as the wooden wheel spins out of control!"]);
        assert_eq!(sea.ask(&mut voyage, 5), Act::Wait);
        assert_eq!(sea.ask(&mut voyage, 9), Act::Wait);
        assert_eq!(sea.ask(&mut voyage, 10), send("west"));
        sea.on("Helm");
        assert_eq!(sea.ask(&mut voyage, 11), send("turn wheel northwest"));
        sea.turned("northwest");
        // Carried north instead: the course from there is not the old one.
        sea.moved("north");
        let _ = sea.ask(&mut voyage, 6);
        assert_eq!(voyage.course().first(), Some(&7_116_361));
    }

    /// Off the port the wheel is turned to it, and once the ship is brought
    /// in the gangplank is put out.
    #[test]
    fn off_the_port_the_ship_is_brought_in_and_the_gangplank_put_out() {
        let mut sea = Sea::off_solhaven();
        let mut voyage = Voyage::new(SOLHAVEN, None, 0);
        assert_eq!(sea.ask(&mut voyage, 0), send("turn wheel port"));
        sea.told(&["You grab hold of the wooden wheel and do your best to steer the ship toward the diverse port."]);
        assert_eq!(sea.ask(&mut voyage, 1), Act::Wait);
        sea.told(&["The mistwood sloop drifts steadily toward the diverse port.  Shouts are heard from the piers nearby directing the sloop to North 'Haven Quay, Green Pier.  As the mistwood sloop sails toward the designated pier, a pair of workers swing aboard from a nearby platform."]);
        assert_eq!(sea.ask(&mut voyage, 20), Act::Wait);
        assert_eq!(sea.ask(&mut voyage, 25), send("east"));
        sea.on("Main Deck");
        assert_eq!(sea.ask(&mut voyage, 26), send("push gangplank"));
        sea.told(&["You give the mistwood gangplank a good shove, deploying it below."]);
        assert_eq!(sea.ask(&mut voyage, 27), Act::Done);
        assert!(voyage.course().is_empty());
    }

    /// Brought in at a port that is not the one sailed for: the voyage is
    /// not over, and says so rather than putting the gangplank out.
    #[test]
    fn a_ship_brought_in_at_another_port_has_not_arrived() {
        let mut sea = Sea::off_solhaven();
        let mut voyage = Voyage::new(KRAKENS_FALL, None, 0);
        sea.turned("northwest");
        assert_eq!(sea.ask(&mut voyage, 1), Act::Wait);
        sea.told(&["The mistwood sloop drifts steadily toward the diverse port.  Shouts are heard from the piers nearby directing the sloop to North 'Haven Quay, Green Pier.  As the mistwood sloop sails toward the designated pier, a pair of workers swing aboard from a nearby platform."]);
        sea.on("Main Deck");
        sea.told(&["You give the mistwood gangplank a good shove, deploying it below."]);
        let Act::Stop(why) = sea.ask(&mut voyage, 20) else {
            panic!("docked at Solhaven, bound for Kraken's Fall");
        };
        assert!(why.contains("another port"), "{why}");
    }

    /// A step across the deck, the room's number told and its title not
    /// yet: the voyage waits, and does not take the ship for left.
    #[test]
    fn a_room_not_yet_named_is_waited_for() {
        let mut sea = Sea::off_solhaven();
        let mut voyage = Voyage::new(KRAKENS_FALL, None, 0);
        sea.turned("northwest");
        for frame in sea.parser.parse_line("<nav rm='-7117010'/>") {
            sea.state.apply(&frame);
        }
        assert_eq!(sea.state.room.title, None);
        assert_eq!(sea.ask(&mut voyage, 1), Act::Wait);
        sea.on("Main Deck");
        assert_eq!(sea.ask(&mut voyage, 2), Act::Wait, "free to walk the ship");
    }

    /// Away from the wheel where the course bends: the character is given
    /// five seconds to come back, and turns it at once if it does.
    #[test]
    fn a_character_away_from_the_wheel_is_given_a_moment_to_come_back() {
        let mut sea = Sea::off_solhaven();
        let mut voyage = Voyage::new(KRAKENS_FALL, None, 0);
        sea.turned("northwest");
        sea.on("Crow's Nest");
        assert_eq!(sea.ask(&mut voyage, 1), Act::Wait);
        // The bend: southwest is wanted, and the character is aloft.
        sea.moved("northwest");
        assert_eq!(sea.ask(&mut voyage, 60), Act::Wait);
        assert_eq!(sea.ask(&mut voyage, 64), Act::Wait);
        // Back of its own accord inside the five seconds: turned at once.
        sea.on("Helm");
        assert_eq!(sea.ask(&mut voyage, 64), send("turn wheel southwest"));
        sea.turned("southwest");
        // Aloft again at the next bend, and not back: walked to the wheel.
        sea.on("Crow's Nest");
        for _ in 0..16 {
            sea.moved("southwest");
        }
        assert_eq!(sea.ask(&mut voyage, 400), Act::Wait);
        assert_eq!(sea.ask(&mut voyage, 405), send("down"));
        sea.on("Main Deck");
        assert_eq!(sea.ask(&mut voyage, 406), send("west"));
        sea.on("Helm");
        assert_eq!(sea.ask(&mut voyage, 407), send("turn wheel south"));
    }

    /// Wind is called six minutes on, as the ship enters a room.
    #[test]
    fn wind_is_called_again_by_the_clock_as_a_room_is_entered() {
        let mut sea = Sea::off_solhaven();
        let mut voyage = Voyage::new(KRAKENS_FALL, Some(612), 0);
        sea.turned("northwest");
        assert_eq!(sea.ask(&mut voyage, 1), Act::Wait);
        sea.moved("northwest");
        sea.turned("southwest");
        assert_eq!(sea.ask(&mut voyage, 100), Act::Wait, "not due yet");
        // Due, but no room entered since: it waits for one.
        assert_eq!(sea.ask(&mut voyage, 400), Act::Wait);
        sea.moved("southwest");
        assert_eq!(sea.ask(&mut voyage, 401), Act::Wait, "a moment to go there");
        assert_eq!(sea.ask(&mut voyage, 406), send("east"));
        sea.on("Main Deck");
        assert_eq!(sea.ask(&mut voyage, 407), send("prep 612"));
        assert_eq!(sea.ask(&mut voyage, 408), send("cast sail"));
        // Walked there by Hydra, the character is walked back to the helm.
        assert_eq!(sea.ask(&mut voyage, 409), send("west"));
        sea.on("Helm");
        assert_eq!(sea.ask(&mut voyage, 410), Act::Wait);
    }

    #[test]
    fn a_wheel_is_turned_to_a_heading_by_the_games_words_for_it() {
        assert!(turned_to(Some("to the north"), Some(Heading::North)));
        assert!(!turned_to(Some("to the north"), Some(Heading::Northwest)));
        assert!(!turned_to(
            Some("nowhere in particular"),
            Some(Heading::North)
        ));
        assert!(turned_to(Some("toward the diverse port"), None));
        assert!(turned_to(Some("toward a port"), None));
        assert!(!turned_to(Some("to the north"), None));
        assert!(!turned_to(None, None));
    }
}
