//! Sailing the character's own ship: making it ready and putting to sea.
//!
//! # Making ready is a list read off the ship, not a script
//!
//! [`MakeReady`] is asked what to do next, shown the model as it stands,
//! and answers with one line to send. It keeps no place in a list: each
//! time it looks at what the game has said of the ship -- the flag flown,
//! the gangplank, the sail, the anchor, the deck the character is on -- and
//! does the first thing still undone. So it can be started anywhere aboard
//! or on the pier beside the ship, with any of it done already, and a step
//! the game refuses is seen in the state and tried again or passed over.
//! It only counts what it has sent, so nothing is sent for ever.
//!
//! The order is the one a captain keeps: the white flag, which keeps other
//! ships off and can only be raised from the crow's nest; the gangplank in;
//! the sail let out, and wind called into it by a character who can; the
//! anchor up; and `DEPART`, said twice.
//!
//! [`Voyage`] then sails it to the port, and [`sail`] is the loop that runs
//! both against a session: send, wait for the game's prompt and for the
//! roundtime to pass, ask again.
//!
//! # Or the player sails
//!
//! With the player at the wheel ([`Helm::Player`]) nothing is sent at all:
//! the course is worked out from where the ship is each time it moves, and
//! shown, until the ship lies at the port.

use std::time::Duration;

use hydra_map::{Navigator, Ocean, Sailing};
use hydra_model::GameState;
use hydra_model::state::ship::gear::Sail;
use hydra_model::state::ship::{Aboard, aboard};
use hydra_protocol::Frame;
use hydra_session::{Event, Origin, SessionHandle, State};
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::RecvError;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

/// The spells that fill a sail with wind, the first known of them cast:
/// Breeze, and Call Wind.
pub const WINDS: [u32; 2] = [612, 912];

/// The wind spell `state`'s character knows, if any.
#[must_use]
pub fn wind_known(state: &GameState) -> Option<u32> {
    WINDS
        .into_iter()
        .find(|spell| state.known_spells.knows(*spell) == Some(true))
}

mod voyage;

pub use voyage::Voyage;

/// The flag that keeps other ships from being sent against this one.
const WHITE: &str = "a white flag";

/// The nouns a ship lying at a pier is shown by.
pub const SHIPS: [&str; 6] = [
    "sloop",
    "brigantine",
    "carrack",
    "galleon",
    "frigate",
    "man",
];

/// How long the game's answer to a line is waited for, and the longest a
/// roundtime is.
const ANSWER_WAIT: Duration = Duration::from_secs(4);
const LONGEST_ROUNDTIME: Duration = Duration::from_secs(20);
const BEAT: Duration = Duration::from_millis(250);

/// The most lines one making-ready sends before it gives up.
const MOST_LINES: u32 = 60;

/// How long a voyage with nothing to do waits for the game's next word,
/// and the most times it is asked what is next: some hours at sea.
const IDLE: Duration = Duration::from_secs(1);
const MOST_TURNS: u32 = 40_000;

/// What making ready asks for next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// Send this, and ask again when the game has answered.
    Send(String),
    /// Nothing to do yet: ask again when the game has said something.
    Wait,
    /// The ship is at sea.
    Done,
    /// It cannot go on, and why, in words for the player.
    Stop(String),
}

/// How many times each thing has been sent.
#[derive(Clone, Copy, Debug, Default)]
struct Sent {
    look: u8,
    watch: u8,
    board: u8,
    flag_asked: bool,
    flag: u8,
    gangplank: u8,
    sail: u8,
    breeze: u8,
    capstan: u8,
    depart: u8,
}

/// A ship being made ready and put to sea.
#[derive(Clone, Copy, Debug, Default)]
pub struct MakeReady {
    /// The spell the character calls wind into the sail with, if any.
    breeze: Option<u32>,
    sent: Sent,
    flag_settled: bool,
}

impl MakeReady {
    /// For a character who knows `breeze`, one of [`WINDS`], or none.
    #[must_use]
    pub fn new(breeze: Option<u32>) -> Self {
        Self {
            breeze,
            ..Self::default()
        }
    }

    /// The next thing to do, by what `state` has been told.
    pub fn next(&mut self, state: &GameState) -> Act {
        let gear = &state.ship.gear;
        // A room told by its number and not yet by its title is waited for.
        if state.room.id.is_some() && state.room.title.is_none() {
            return Act::Wait;
        }
        let Some(deck) = aboard(&state.room) else {
            return self.board(state);
        };
        if deck.enemy {
            return Act::Stop("this is not your ship.".to_owned());
        }
        // Where the ship lies is not known until the game has shown it: a
        // look at the ocean says, in port or out.
        let unknown = state.ship.waters.is_none()
            && state.ship.berth.is_none()
            && state.ship.boarded.is_none();
        if unknown && self.sent.look == 0 {
            self.sent.look += 1;
            return Act::Send("look ocean".to_owned());
        }
        // The ocean watched, so every move states the room: a voyage is
        // steered by it.
        if !state.ship.watched_ocean && self.sent.watch == 0 {
            self.sent.watch += 1;
            return Act::Send("watch ocean".to_owned());
        }
        // At sea already: the game has shown open water and no pier since.
        let at_sea = state.ship.berth.is_none()
            && state
                .ship
                .waters
                .as_ref()
                .is_some_and(|waters| waters.at_sea);
        if let Some(act) = self.flag(&deck, state) {
            return act;
        }
        // At sea, at anchor: the rest is the voyage's, in its order -- the
        // wheel to the course, the anchor up, and then wind in the sail --
        // so the ship does not pull at its anchor the wrong way.
        if at_sea {
            return Act::Done;
        }
        if gear.gangplank_out != Some(false) && self.sent.gangplank < 2 {
            return go(&deck, "Main Deck").unwrap_or_else(|| {
                self.sent.gangplank += 1;
                Act::Send("pull gangplank".to_owned())
            });
        }
        if gear.sails.get("Main Deck") != Some(&Sail::Lowered) && self.sent.sail < 4 {
            return go(&deck, "Main Deck").unwrap_or_else(|| {
                self.sent.sail += 1;
                Act::Send("lower sail".to_owned())
            });
        }
        if self.breeze.is_some() && self.sent.breeze < 2 {
            return go(&deck, "Main Deck").unwrap_or_else(|| {
                self.sent.breeze += 1;
                Act::Send(if self.sent.breeze == 1 {
                    format!("prep {}", self.breeze.unwrap_or(WINDS[0]))
                } else {
                    "cast sail".to_owned()
                })
            });
        }
        if gear.anchor_up != Some(true) && self.sent.capstan < 10 {
            return go(&deck, "Helm").unwrap_or_else(|| {
                self.sent.capstan += 1;
                Act::Send("push capstan".to_owned())
            });
        }
        // Refused for the gangplank: draw it in, and say it again.
        if gear.gangplank_out == Some(true) && self.sent.depart > 0 && self.sent.gangplank < 4 {
            self.sent.gangplank += 1;
            return go(&deck, "Main Deck")
                .unwrap_or_else(|| Act::Send("pull gangplank".to_owned()));
        }
        if self.sent.depart >= 6 {
            return Act::Stop("the ship would not depart.".to_owned());
        }
        go(&deck, "Helm").unwrap_or_else(|| {
            self.sent.depart += 1;
            Act::Send("depart".to_owned())
        })
    }

    /// From the pier: up the gangplank when it is out, else toward the ship,
    /// which puts it out. A gangplank the room shows is out, whatever the
    /// gear has been told: a ship left at a pier in an earlier session has
    /// its gangplank down and nothing has said so this one.
    fn board(&mut self, state: &GameState) -> Act {
        if self.sent.board >= 4 {
            return Act::Stop("I could not get aboard.".to_owned());
        }
        self.sent.board += 1;
        if state.ship.gear.gangplank_out != Some(false)
            && state
                .room
                .objects
                .iter()
                .any(|thing| thing.noun == "gangplank")
        {
            return Act::Send("go gangplank".to_owned());
        }
        let ship = state
            .room
            .objects
            .iter()
            .find(|thing| SHIPS.contains(&thing.noun.as_str()));
        match ship {
            Some(ship) => Act::Send(format!("go {}", ship.noun)),
            None => Act::Stop("there is no ship here to board.".to_owned()),
        }
    }

    /// The white flag, raised from the crow's nest: asked after first, tried
    /// twice, and let be when the game says it cannot be changed yet.
    fn flag(&mut self, deck: &Aboard, state: &GameState) -> Option<Act> {
        if self.flag_settled {
            return None;
        }
        let gear = &state.ship.gear;
        if gear.flag.is_none() && !self.sent.flag_asked {
            self.sent.flag_asked = true;
            return Some(Act::Send("ship flag".to_owned()));
        }
        let refused = self.sent.flag > 0 && gear.flag_wait.is_some();
        if gear.flag.as_deref() == Some(WHITE) || refused || self.sent.flag >= 2 {
            self.flag_settled = true;
            return None;
        }
        Some(go(deck, "Crow's Nest").unwrap_or_else(|| {
            self.sent.flag += 1;
            Act::Send("ship flag white".to_owned())
        }))
    }
}

/// The move from `deck` toward the deck `wanted`, or `None` when the
/// character is on it. The main deck is the middle of every ship: the helm
/// west of it, the crow's nest up, the hold down.
fn go(deck: &Aboard, wanted: &str) -> Option<Act> {
    if deck.deck == wanted {
        return None;
    }
    let way = match (deck.deck.as_str(), wanted) {
        ("Main Deck", "Helm") => "west",
        ("Main Deck", "Crow's Nest") | ("Cargo Hold", _) => "up",
        ("Main Deck", "Cargo Hold") | ("Crow's Nest", _) => "down",
        ("Helm", _) => "east",
        ("Captain's Quarters", _) => "out",
        (from, _) => {
            return Some(Act::Stop(format!(
                "I do not know the way from the {from}: go to the main deck."
            )));
        }
    };
    Some(Act::Send(way.to_owned()))
}

/// How a sailing ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sailed {
    /// The ship lies at the port, its gangplank out.
    Arrived,
    /// The player stopped it.
    Stopped,
    /// The connection dropped, or the session ended.
    Lost,
    /// It could not go on, and why.
    Halted(String),
}

/// A session being sailed: its model kept up from the game's own frames.
struct Runner<'a> {
    handle: &'a SessionHandle,
    stop: &'a CancellationToken,
    state: GameState,
    events: Receiver<Event>,
}

/// What a wait heard.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Heard {
    /// Nothing, in the time given, or nothing that matters.
    Nothing,
    /// A prompt: a chunk of the game's closed.
    Prompt,
    /// A line of travel's own went out: this one.
    Sent(String),
}

impl Runner<'_> {
    /// One of the game's events folded in, or `most` gone by with none.
    async fn hold(&mut self, most: Duration) -> Result<Heard, Sailed> {
        let event = tokio::select! {
            biased;
            () = self.stop.cancelled() => return Err(Sailed::Stopped),
            event = self.events.recv() => event,
            () = tokio::time::sleep(most) => return Ok(Heard::Nothing),
        };
        match event {
            Ok(Event::Frame(frame)) => {
                self.state.apply(&frame);
                Ok(if matches!(*frame, Frame::Prompt { .. }) {
                    Heard::Prompt
                } else {
                    Heard::Nothing
                })
            }
            Ok(Event::Sent {
                line,
                origin: Origin::Travel,
            }) => Ok(Heard::Sent(line)),
            Ok(Event::StateChanged(State::Reconnecting | State::Closed))
            | Err(RecvError::Closed) => Err(Sailed::Lost),
            // Events were lost: the state is taken afresh.
            Err(RecvError::Lagged(_)) => {
                let (snapshot, fresh) = self.handle.join().await.ok_or(Sailed::Lost)?;
                self.state = snapshot.state;
                self.events = fresh;
                Ok(Heard::Prompt)
            }
            Ok(_) => Ok(Heard::Nothing),
        }
    }

    /// Until the roundtime the game stated is over.
    async fn out_of_roundtime(&mut self) -> Result<(), Sailed> {
        let by = Instant::now() + LONGEST_ROUNDTIME;
        while self.state.in_roundtime() == Some(true) && Instant::now() < by {
            // To the tick: whatever comes before it is folded, and looked at.
            self.hold(
                self.state
                    .until_roundtime_over()
                    .unwrap_or_default()
                    .max(hydra_session::ask::TICK_SLACK)
                    .min(by - Instant::now()),
            )
            .await?;
        }
        Ok(())
    }

    /// Send `line` once any roundtime is over, and wait for its own prompt
    /// and then its roundtime.
    ///
    /// **Its own prompt is the first after the line is seen to go out.** A
    /// line is often sent on the word of a line of the game's, whose prompt
    /// is still to come: taken for the answer, the model would be read
    /// before the game had answered, and the line sent again.
    async fn send(&mut self, line: &str) -> Result<(), Sailed> {
        self.out_of_roundtime().await?;
        if self.stop.is_cancelled() {
            return Err(Sailed::Stopped);
        }
        if !self.handle.write(line, Origin::Travel).await {
            return Err(Sailed::Lost);
        }
        let answer_by = Instant::now() + ANSWER_WAIT;
        let mut gone_out = false;
        while Instant::now() < answer_by {
            match self.hold(BEAT).await? {
                Heard::Sent(sent) if sent.trim() == line.trim() => gone_out = true,
                Heard::Prompt if gone_out => break,
                _ => self.wheel_already_turned(line),
            }
        }
        if self.not_the_captain() {
            return Err(Sailed::Halted(
                "this is not your ship: only its captain can sail it.".to_owned(),
            ));
        }
        self.out_of_roundtime().await
    }

    /// `[Only the Captain can begin your voyage.]`: the ship stood on is
    /// another's, whatever it looks like.
    fn not_the_captain(&self) -> bool {
        self.state.open_chunk().lines().iter().any(|heard| {
            heard
                .text()
                .contains("Only the Captain can begin your voyage")
        })
    }

    /// `turn wheel <way>` answered with `The wooden wheel is already turned
    /// that way!`: the game names no way, so the model cannot read where
    /// the wheel is from it. The way is the one just asked for, and the
    /// model is told so, else the wheel would be turned again and again.
    fn wheel_already_turned(&mut self, line: &str) {
        let Some(way) = line.trim().strip_prefix("turn wheel ") else {
            return;
        };
        let already = self
            .state
            .open_chunk()
            .lines()
            .iter()
            .any(|heard| heard.text().ends_with("wheel is already turned that way!"));
        if already {
            self.state.ship.gear.wheel = Some(match way {
                "port" => "toward a port".to_owned(),
                way => format!("to the {way}"),
            });
        }
    }
}

/// Who has the wheel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Helm {
    /// Hydra: it makes the ship ready and sails it, calling wind into the
    /// sail on the way when `wind` is asked and the character knows how.
    Hydra {
        /// Whether to call wind into the sail (Breeze).
        wind: bool,
    },
    /// The player: Hydra sends nothing, and shows the course.
    Player,
}

/// Sail the ship of `handle`'s character to the port whose room of `ocean`
/// is `goal`, until it lies there, it cannot go on, or `stop` is cancelled:
/// made ready and sailed by Hydra, or sailed by the player with the course
/// kept before them, as `helm` says. `shown` is told the rooms still to
/// sail, the ship's first, each time they change, and none at the end;
/// `told` a word for the player when Hydra's voyage is under way.
pub async fn sail(
    handle: &SessionHandle,
    stop: &CancellationToken,
    ocean: &Ocean,
    goal: i64,
    helm: Helm,
    mut shown: impl FnMut(Option<&[i64]>),
    mut told: impl FnMut(String),
) -> Sailed {
    let Some((snapshot, events)) = handle.join().await else {
        return Sailed::Lost;
    };
    if matches!(snapshot.lifecycle, State::Reconnecting | State::Closed) {
        return Sailed::Lost;
    }
    let mut runner = Runner {
        handle,
        stop,
        state: snapshot.state,
        events,
    };
    let sailed = match helm {
        Helm::Hydra { wind } => voyage(&mut runner, ocean, goal, wind, &mut shown, &mut told).await,
        Helm::Player => guide(&mut runner, ocean, goal, &mut shown).await,
    };
    shown(None);
    match sailed {
        Ok(()) => Sailed::Arrived,
        Err(sailed) => sailed,
    }
}

/// What a player at the wheel is shown.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Guided {
    /// The rooms still to sail, the ship's first.
    Course(Vec<i64>),
    /// Nothing says where the ship is: what was shown stays.
    Unknown,
    /// The ship lies at the port.
    Arrived,
    /// There is nothing to guide, and why.
    Halted(String),
}

/// The course to `goal` for a ship the player sails, from where it is: at
/// sea, from its room and the heading its wheel holds; in another port, or
/// on that port's pier before boarding, from the port's room.
fn guided(ocean: &Ocean, state: &GameState, at: Sailing, goal: i64, sailed: bool) -> Guided {
    let held = state
        .ship
        .gear
        .wheel
        .as_deref()
        .and_then(|wheel| wheel.strip_prefix("to the "))
        .and_then(hydra_map::Heading::named);
    let (from, held) = match at {
        Sailing::At { room, .. } if room == goal => return Guided::Arrived,
        Sailing::At { room, .. } => (room, held),
        Sailing::Docked { port: Some(port) } if port == goal => return Guided::Arrived,
        Sailing::Docked { port: Some(port) } => (port, None),
        Sailing::Docked { port: None } | Sailing::Lost => return Guided::Unknown,
        Sailing::Ashore if sailed => {
            return Guided::Halted("you have left the ship.".to_owned());
        }
        Sailing::Ashore => {
            let pier = state.room.id.as_deref().and_then(|id| id.parse().ok());
            match pier.and_then(|pier| ocean.port_of_pier(pier)) {
                Some(port) if port.uid == goal => return Guided::Arrived,
                Some(port) => (port.uid, None),
                None => {
                    return Guided::Halted(
                        "you are not aboard a ship, nor on a pier beside one.".to_owned(),
                    );
                }
            }
        }
    };
    match ocean.course_holding(from, held, goal) {
        Some(course) => Guided::Course(std::iter::once(from).chain(course.rooms).collect()),
        None => Guided::Halted("I find no course from here.".to_owned()),
    }
}

/// The course kept before a player who sails: nothing is sent.
async fn guide(
    runner: &mut Runner<'_>,
    ocean: &Ocean,
    goal: i64,
    shown: &mut impl FnMut(Option<&[i64]>),
) -> Result<(), Sailed> {
    let mut navigator = Navigator::default();
    let mut last_shown: Vec<i64> = Vec::new();
    let mut sailed = false;
    for _ in 0..MOST_TURNS {
        let at = navigator.fix(ocean, &runner.state);
        sailed |= matches!(at, Sailing::At { .. });
        match guided(ocean, &runner.state, at, goal, sailed) {
            Guided::Course(rooms) => {
                if rooms != last_shown {
                    shown(Some(&rooms));
                    last_shown = rooms;
                }
            }
            Guided::Unknown => {}
            Guided::Arrived => return Ok(()),
            Guided::Halted(why) => return Err(Sailed::Halted(why)),
        }
        runner.hold(IDLE).await?;
    }
    Err(Sailed::Halted(
        "the voyage has gone on too long, so the course is off the chart.".to_owned(),
    ))
}

async fn voyage(
    runner: &mut Runner<'_>,
    ocean: &Ocean,
    goal: i64,
    wind: bool,
    shown: &mut impl FnMut(Option<&[i64]>),
    told: &mut impl FnMut(String),
) -> Result<(), Sailed> {
    let breeze = wind_known(&runner.state).filter(|_| wind);
    let mut ready = MakeReady::new(breeze);
    // The course from the port, shown while the ship is made ready.
    let mut in_port = Navigator::default();
    let mut ready_shown: Vec<i64> = Vec::new();
    for _ in 0..MOST_LINES {
        let at = in_port.fix(ocean, &runner.state);
        if let Guided::Course(rooms) = guided(ocean, &runner.state, at, goal, false)
            && rooms != ready_shown
        {
            shown(Some(&rooms));
            ready_shown = rooms;
        }
        match ready.next(&runner.state) {
            Act::Send(line) => runner.send(&line).await?,
            Act::Wait => {
                runner.hold(BEAT).await?;
            }
            Act::Done => break,
            Act::Stop(why) => return Err(Sailed::Halted(why)),
        }
    }
    let began = Instant::now();
    let mut navigator = Navigator::default();
    let mut voyage = Voyage::new(goal, breeze, 0);
    // Wind not called while making ready is called once under way.
    if ready.sent.breeze == 0 {
        voyage.wind_now();
    }
    let mut last_shown: Vec<i64> = Vec::new();
    for _ in 0..MOST_TURNS {
        let at = navigator.fix(ocean, &runner.state);
        let now = began.elapsed().as_secs();
        let act = voyage.next(ocean, &runner.state, at, now);
        for note in voyage.notes() {
            told(note);
        }
        if voyage.course() != last_shown.as_slice() {
            // Said once, at sea: a ship is slow, and a silence reads as a fault.
            if last_shown.is_empty() && voyage.course().len() > 1 {
                told(format!(
                    "at sea, {} rooms to go. The first takes a minute, the rest some twenty seconds each; I am at the wheel.",
                    voyage.course().len() - 1
                ));
            }
            last_shown = voyage.course().to_vec();
            shown(Some(&last_shown));
        }
        match act {
            Act::Send(line) => runner.send(&line).await?,
            // Until the game says something, or a moment passes.
            Act::Wait => {
                runner.hold(IDLE).await?;
            }
            Act::Done => return Ok(()),
            Act::Stop(why) => return Err(Sailed::Halted(why)),
        }
    }
    Err(Sailed::Halted(
        "the voyage has gone on too long, so I have let go of the wheel.".to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use hydra_protocol::Parser;

    use super::*;

    /// A state told these wire lines, then a prompt.
    fn told(state: &mut GameState, lines: &[&str]) {
        let mut parser = Parser::new();
        for line in lines
            .iter()
            .copied()
            .chain(["<prompt time=\"1\">&gt;</prompt>"])
        {
            for frame in parser.parse_line(line) {
                state.apply(&frame);
            }
        }
    }

    fn on(state: &mut GameState, deck: &str) {
        let arrival = format!(
            "<nav rm='-7117010'/><streamWindow id='room' title='Room' subtitle=\" - Sloop, {deck}\" location='center' target='drop'/>"
        );
        told(state, &[arrival.as_str()]);
    }

    fn send(line: &str) -> Act {
        Act::Send(line.to_owned())
    }

    /// The ocean looked at from the deck: the pier the ship lies at.
    fn at_a_pier(state: &mut GameState) {
        told(
            state,
            &[
                "<resource picture=\"0\"/><style id=\"roomName\" />[North 'Haven Quay, Green Pier] (7124001)",
                "<style id=\"\"/>Rotting planks run out into the bay.",
                "Obvious paths: <a exist=\"-10966483\" noun=\"east\">east</a>",
            ],
        );
    }

    /// From the main deck of a ship just boarded, with nothing known: every
    /// step in a captain's order, each answered as the game answers it.
    #[test]
    fn a_ship_is_made_ready_in_a_captains_order() {
        let mut state = GameState::default();
        let mut ready = MakeReady::new(Some(612));
        on(&mut state, "Main Deck");
        assert_eq!(ready.next(&state), send("look ocean"));
        at_a_pier(&mut state);
        assert_eq!(ready.next(&state), send("watch ocean"));
        told(
            &mut state,
            &["You begin to watch the ocean waters surrounding the ship...."],
        );
        assert_eq!(ready.next(&state), send("ship flag"));
        told(
            &mut state,
            &["The mistwood sloop is currently flying no flag."],
        );
        assert_eq!(ready.next(&state), send("up"));
        on(&mut state, "Crow's Nest");
        assert_eq!(ready.next(&state), send("ship flag white"));
        told(
            &mut state,
            &["Ashryn just raised a white flag atop the mistwood sloop."],
        );
        assert_eq!(ready.next(&state), send("down"));
        on(&mut state, "Main Deck");
        assert_eq!(ready.next(&state), send("pull gangplank"));
        told(
            &mut state,
            &["You grab the mistwood gangplank in both hands and pull it back up on the deck."],
        );
        assert_eq!(ready.next(&state), send("lower sail"));
        told(
            &mut state,
            &[
                "Holding the line in both hands you slowly lower the canvas sail until it is at half mast.",
            ],
        );
        assert_eq!(ready.next(&state), send("lower sail"));
        told(
            &mut state,
            &[
                "Holding the line in both hands you slowly lower the canvas sail until it is fully open.",
            ],
        );
        assert_eq!(ready.next(&state), send("prep 612"));
        assert_eq!(ready.next(&state), send("cast sail"));
        assert_eq!(ready.next(&state), send("west"));
        on(&mut state, "Helm");
        assert_eq!(ready.next(&state), send("push capstan"));
        told(
            &mut state,
            &["Using all your might you shove the wooden capstan along for several rotations!"],
        );
        assert_eq!(ready.next(&state), send("push capstan"));
        told(
            &mut state,
            &[
                "The wooden capstan clicks audibly into a locking position as the anchor settles against the hull.",
            ],
        );
        assert_eq!(ready.next(&state), send("depart"));
        assert_eq!(ready.next(&state), send("depart"));
        told(
            &mut state,
            &[
                "The mistwood sloop starts to rock as it drifts out into the open sea...",
                "<style id=\"roomName\" />[The Great Western Sea]",
                "<style id=\"\"/><style id=\"roomDesc\"/>Waves.  <style id=\"\"/>Potential docking options include a diverse port.",
                "Open waters: north, northwest",
            ],
        );
        assert_eq!(ready.next(&state), Act::Done);
    }

    /// With the flag white, the gangplank in, the sail out and the anchor
    /// up already, there is only departing to do; and no wind is called by
    /// a character who cannot.
    #[test]
    fn what_is_done_already_is_not_done_again() {
        let mut state = GameState::default();
        on(&mut state, "Helm");
        told(
            &mut state,
            &["The mistwood sloop is currently flying a white flag."],
        );
        told(
            &mut state,
            &["You grab the mistwood gangplank in both hands and pull it back up on the deck."],
        );
        told(
            &mut state,
            &[
                "The wooden capstan clicks audibly into a locking position as the anchor settles against the hull.",
            ],
        );
        on(&mut state, "Main Deck");
        told(
            &mut state,
            &["The canvas sail is already lowered as far as it can go!"],
        );
        let mut ready = MakeReady::new(None);
        assert_eq!(ready.next(&state), send("look ocean"));
        at_a_pier(&mut state);
        assert_eq!(ready.next(&state), send("watch ocean"));
        told(
            &mut state,
            &["You begin to watch the ocean waters surrounding the ship...."],
        );
        assert_eq!(ready.next(&state), send("west"));
        on(&mut state, "Helm");
        assert_eq!(ready.next(&state), send("depart"));
    }

    /// The game will not change a flag yet: the ship sails under the one it
    /// has.
    #[test]
    fn a_flag_that_cannot_be_changed_yet_does_not_hold_the_ship() {
        let mut state = GameState::default();
        on(&mut state, "Crow's Nest");
        told(
            &mut state,
            &["The mistwood sloop is currently flying a black flag."],
        );
        let mut ready = MakeReady::new(None);
        assert_eq!(ready.next(&state), send("look ocean"));
        at_a_pier(&mut state);
        assert_eq!(ready.next(&state), send("watch ocean"));
        told(
            &mut state,
            &["You begin to watch the ocean waters surrounding the ship...."],
        );
        assert_eq!(ready.next(&state), send("ship flag white"));
        told(&mut state, &["Time until flag can be changed: 14 minutes"]);
        assert_eq!(ready.next(&state), send("down"));
    }

    /// A departure refused for the gangplank draws it in and departs again.
    #[test]
    fn a_departure_refused_for_the_gangplank_draws_it_in() {
        let mut state = GameState::default();
        on(&mut state, "Helm");
        told(
            &mut state,
            &["The mistwood sloop is currently flying a white flag."],
        );
        told(
            &mut state,
            &[
                "The wooden capstan clicks audibly into a locking position as the anchor settles against the hull.",
            ],
        );
        on(&mut state, "Main Deck");
        told(
            &mut state,
            &["The canvas sail is already lowered as far as it can go!"],
        );
        let mut ready = MakeReady::new(None);
        assert_eq!(ready.next(&state), send("look ocean"));
        at_a_pier(&mut state);
        assert_eq!(ready.next(&state), send("watch ocean"));
        told(
            &mut state,
            &["You begin to watch the ocean waters surrounding the ship...."],
        );
        // The gangplank's state is not known: it is drawn in twice at most.
        assert_eq!(ready.next(&state), send("pull gangplank"));
        assert_eq!(ready.next(&state), send("pull gangplank"));
        assert_eq!(ready.next(&state), send("west"));
        on(&mut state, "Helm");
        assert_eq!(ready.next(&state), send("depart"));
        told(
            &mut state,
            &["You can't set sail without retracting your gangplank!"],
        );
        assert_eq!(ready.next(&state), send("east"));
        on(&mut state, "Main Deck");
        assert_eq!(ready.next(&state), send("pull gangplank"));
    }

    #[test]
    fn from_the_pier_the_ship_is_boarded_and_none_is_said_so() {
        let mut state = GameState::default();
        told(
            &mut state,
            &[
                "<nav rm='7124001'/><streamWindow id='room' title='Room' subtitle=\" - North 'Haven Quay, Green Pier\" location='center' target='drop'/>",
                "<component id='room objs'>You also see a <a exist=\"1\" noun=\"sloop\">shadowy black mistwood sloop</a>.</component>",
            ],
        );
        let mut ready = MakeReady::new(None);
        assert_eq!(ready.next(&state), send("go sloop"));
        told(
            &mut state,
            &[
                "As you approach the mistwood sloop you realize there is already a shadowy black mistwood gangplank deployed!",
            ],
        );
        // The gangplank is out, but the room does not show it yet.
        assert_eq!(ready.next(&state), send("go sloop"));
        // A gangplank the room shows is taken, though nothing has said it
        // is out: the ship was left at the pier by an earlier session.
        let mut left = GameState::default();
        told(
            &mut left,
            &[
                "<nav rm='7118240'/><streamWindow id='room' title='Room' subtitle=\" - Kraken's Fall, Fourth Pier\" location='center' target='drop'/>",
                "<component id='room objs'>You also see a <a exist=\"2\" noun=\"gangplank\">slender gangplank</a> and a <a exist=\"1\" noun=\"sloop\">sloop</a>.</component>",
            ],
        );
        assert_eq!(left.ship.gear.gangplank_out, None);
        assert_eq!(MakeReady::new(None).next(&left), send("go gangplank"));
        let mut bare = GameState::default();
        told(
            &mut bare,
            &[
                "<nav rm='228'/><streamWindow id='room' title='Room' subtitle=\" - Town Square\" location='center' target='drop'/>",
            ],
        );
        assert!(matches!(MakeReady::new(None).next(&bare), Act::Stop(_)));
    }

    /// The course a player is shown: from the pier's port before boarding,
    /// from the ship's room at sea, and none once it lies at the port.
    #[test]
    fn a_player_at_the_wheel_is_shown_the_course_from_where_the_ship_is() {
        let ocean = hydra_map::ocean().as_ref().expect("the tables read");
        let (solhaven, krakens_fall) = (7_116_362, 7_116_096);
        let mut pier = GameState::default();
        told(
            &mut pier,
            &[
                "<nav rm='7124001'/><streamWindow id='room' title='Room' subtitle=\" - North 'Haven Quay, Green Pier\" location='center' target='drop'/>",
            ],
        );
        let Guided::Course(rooms) = guided(ocean, &pier, Sailing::Ashore, krakens_fall, false)
        else {
            panic!("a course from the pier");
        };
        assert_eq!(rooms.first(), Some(&solhaven));
        assert_eq!(rooms.last(), Some(&krakens_fall));
        assert_eq!(
            guided(ocean, &pier, Sailing::Ashore, solhaven, false),
            Guided::Arrived
        );
        assert!(matches!(
            guided(ocean, &pier, Sailing::Ashore, krakens_fall, true),
            Guided::Halted(_)
        ));
        let at_sea = Sailing::At {
            room: 7_116_361,
            stated: true,
        };
        let Guided::Course(rooms) = guided(ocean, &pier, at_sea, krakens_fall, true) else {
            panic!("a course at sea");
        };
        assert_eq!(rooms.first(), Some(&7_116_361));
        let docked = Sailing::Docked {
            port: Some(krakens_fall),
        };
        assert_eq!(
            guided(ocean, &pier, docked, krakens_fall, true),
            Guided::Arrived
        );
        assert_eq!(
            guided(ocean, &pier, Sailing::Lost, krakens_fall, true),
            Guided::Unknown
        );
        let town = GameState::default();
        assert!(matches!(
            guided(ocean, &town, Sailing::Ashore, krakens_fall, false),
            Guided::Halted(_)
        ));
    }
}
