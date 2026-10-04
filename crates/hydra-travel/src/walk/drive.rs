//! The thin `async` layer round [`Trip`]: what has the socket and the
//! clock. It joins the session (`SessionHandle::join`), keeps its own
//! [`GameState`] by folding the frames that follow, says where the character
//! is, sends what the trip says to send, and stops when told.
//!
//! Blueprint: Cena's `cena-behavior/src/travel/drive.rs`, as far as stage 2
//! goes: no deeds, no routines, no pre-flight.
//!
//! # When it stops
//!
//! - **Stopped**: `.stop`, `.go2 stop`, or another `.go2`. Nothing is sent
//!   after: a stop is not a reason to send more.
//! - **Handed to Lich**: one of the player's Lich scripts sent a move while
//!   Hydra walked (the author, 2026-10-03: *"hydra should hand over control
//!   because there's no telling if there's another script calling that go2
//!   that's not just gonna keep calling it"*).
//! - **Lost**: the connection dropped or the session ended. A walk does not
//!   outlive the connection it set out on.
//! - **Halted**: go2's `stop_for_dead`, beside someone dead.
//!
//! A walk that cannot tell where it is for [`LOST_WAIT`] ends, rather than
//! wait for ever.

use std::collections::BTreeMap;
use std::time::Duration;

use cena_map::{Map, Origin as Whence, RoomId};
use hydra_model::GameState;
use hydra_protocol::Frame;
use hydra_session::{Event, Origin, SessionHandle, State};
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::{RecvError, TryRecvError};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use super::{Now, Said, Trip, Why};
use crate::facts::walker_from;
use crate::settings::TravelSettings;

/// How long a [`Said::Hold`] waits for the game before ticking anyway: the
/// trip's own timeouts only run when it is ticked.
pub const BEAT: Duration = Duration::from_millis(250);

/// How long the walker may not know where it is before the walk ends.
pub const LOST_WAIT: Duration = Duration::from_secs(10);

/// What a walk starts from: the character's travel settings, its memories,
/// and where it was last known to be.
#[derive(Debug, Clone, Default)]
pub struct Setting {
    /// The Travel page's settings.
    pub settings: TravelSettings,
    /// What earlier crossings wrote down.
    pub memories: BTreeMap<String, String>,
    /// The travel file's last room: a tie-breaker, never a fact.
    pub last_room: Option<u32>,
}

/// How a walk ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    /// The walker reached the goal.
    Arrived,
    /// The trip gave up, and why.
    Failed(Why),
    /// The player stopped it.
    Stopped,
    /// One of the player's Lich scripts sent a move, and Hydra let go.
    HandedToLich(String),
    /// The connection dropped, or the session ended.
    Lost,
    /// go2's own rule stopped it, in words.
    Halted(String),
}

/// What a finished walk leaves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Walked {
    /// How it ended.
    pub ended: Ended,
    /// The last room the walk knew itself to be in.
    pub last_room: Option<RoomId>,
    /// A typeahead the game's refusal named, to keep as the setting.
    pub typeahead: Option<u32>,
    /// Exits the game said do not exist, as `(from, to)`.
    pub wrong_for_the_map: Vec<(RoomId, RoomId)>,
}

/// Walk to `goal` on `handle`'s character, over `map`, until it arrives,
/// fails or `stop` is cancelled. `shown` is told the route still ahead,
/// from the room the walker is in, each time it changes.
pub async fn walk(
    handle: &SessionHandle,
    map: &Map,
    goal: RoomId,
    setting: Setting,
    stop: &CancellationToken,
    shown: impl FnMut(&[u32]),
) -> Walked {
    let mut trip = Trip::to(goal);
    let Some((snapshot, events)) = handle.join().await else {
        return walked(&trip, Ended::Lost, None, None);
    };
    if matches!(snapshot.lifecycle, State::Reconnecting | State::Closed) {
        return walked(&trip, Ended::Lost, None, None);
    }
    let heard = heard_so_far(&snapshot.state);
    let mut driver = Driver {
        handle,
        stop,
        state: snapshot.state,
        events,
        heard,
        began: Instant::now(),
        was: None,
        hint: setting.last_room.map(RoomId),
        lost_since: None,
        typeahead: None,
        shown,
        last_shown: Vec::new(),
    };
    let ended = driver.walk(&mut trip, map, &setting).await;
    let was = driver.was.map(|(_, room)| room);
    walked(&trip, ended, was, driver.typeahead)
}

fn walked(trip: &Trip, ended: Ended, last_room: Option<RoomId>, typeahead: Option<u32>) -> Walked {
    Walked {
        ended,
        last_room,
        typeahead,
        wrong_for_the_map: trip.wrong_for_the_map().to_vec(),
    }
}

/// How many lines of the open chunk are already old news: counted with what
/// a long chunk dropped from its front, so a line is heard once however the
/// buffer slides.
fn heard_so_far(state: &GameState) -> usize {
    let chunk = state.open_chunk();
    chunk.dropped() + chunk.lines().len()
}

struct Driver<'a, F> {
    handle: &'a SessionHandle,
    stop: &'a CancellationToken,
    state: GameState,
    events: Receiver<Event>,
    /// How many lines of the model's open chunk the trip has heard.
    heard: usize,
    began: Instant,
    /// The model's arrival count and the room it was located as, last tick.
    was: Option<(u32, RoomId)>,
    /// Where the character was last known to be, from an earlier walk.
    hint: Option<RoomId>,
    lost_since: Option<Instant>,
    typeahead: Option<u32>,
    shown: F,
    last_shown: Vec<u32>,
}

impl<F: FnMut(&[u32])> Driver<'_, F> {
    async fn walk(&mut self, trip: &mut Trip, map: &Map, setting: &Setting) -> Ended {
        loop {
            match self.turn(trip, map, setting).await {
                Ok(true) => return Ended::Arrived,
                Ok(false) => {}
                Err(ended) => return ended,
            }
        }
    }

    /// One tick of the trip, and what it asked done. `true` on arrival.
    async fn turn(&mut self, trip: &mut Trip, map: &Map, setting: &Setting) -> Result<bool, Ended> {
        if self.stop.is_cancelled() {
            return Err(Ended::Stopped);
        }
        self.drain(trip).await?;
        let before = self.was;
        let here = self.locate(map);
        if before.is_some() && before != self.was {
            self.arrived(&setting.settings).await?;
        }
        if here.is_some() {
            self.lost_since = None;
        } else if self.lost_since.get_or_insert_with(Instant::now).elapsed() >= LOST_WAIT {
            return Err(Ended::Failed(Why::OffTheMap));
        }
        let now = Now {
            here,
            ms: u64::try_from(self.began.elapsed().as_millis()).unwrap_or(u64::MAX),
        };
        let walker = walker_from(&self.state, &setting.settings, &setting.memories);
        let said = trip.tick(map, &walker, now);
        if let Some(typeahead) = trip.typeahead_learned() {
            self.typeahead = Some(typeahead);
        }
        if let Some(here) = here {
            self.show(here, &trip.ahead());
        }
        match said {
            Said::Arrived => return Ok(true),
            Said::Failed(why) => return Err(Ended::Failed(why)),
            Said::Hold => self.hold(trip, BEAT).await?,
            Said::Send(line) => self.send(&line).await?,
            Said::SendAll(lines, gap) => {
                for line in &lines {
                    self.send(line).await?;
                }
                let until = Instant::now() + Duration::from_millis(gap);
                while Instant::now() < until {
                    self.hold(trip, until - Instant::now()).await?;
                }
            }
        }
        Ok(false)
    }

    /// Tell `shown` the route from `here` on, when it is not what it last
    /// was.
    fn show(&mut self, here: RoomId, ahead: &[RoomId]) {
        let route: Vec<u32> = std::iter::once(here.0)
            .chain(ahead.iter().map(|room| room.0))
            .collect();
        if route != self.last_shown {
            (self.shown)(&route);
            self.last_shown = route;
        }
    }

    /// go2's two rules for a room just walked into (`go2.lic:2405-2406`):
    /// `delay` seconds are waited, and `stop_for_dead` halts the walk where
    /// someone lies dead. Not asked of the room the walk began in, so
    /// starting again beside the body walks on.
    async fn arrived(&mut self, settings: &TravelSettings) -> Result<(), Ended> {
        let dead = |player: &hydra_model::RoomItem| {
            player
                .status
                .as_ref()
                .is_some_and(|status| status.as_str().contains("dead"))
        };
        if settings.on("stop_for_dead") && self.state.room.players.iter().any(dead) {
            return Err(Ended::Halted(
                "someone here is dead, and Stop beside the dead is on.".to_owned(),
            ));
        }
        let delay = settings
            .0
            .get("delay")
            .and_then(|delay| delay.parse::<f64>().ok())
            .filter(|delay| delay.is_finite() && *delay > 0.0);
        if let Some(delay) = delay {
            let pause = tokio::time::sleep(Duration::from_secs_f64(delay.min(600.0)));
            tokio::select! {
                biased;
                () = self.stop.cancelled() => return Err(Ended::Stopped),
                () = pause => {}
            }
        }
        Ok(())
    }

    /// Which room of the map the model's room is, remembering the last one
    /// so that two rooms alike in everything are told apart by the way in.
    /// "Has it moved" is the model's arrival count, which answers for a room
    /// with no number too.
    fn locate(&mut self, map: &Map) -> Option<RoomId> {
        let arrivals = self.state.arrivals;
        let whence = match self.was {
            Some((then, at)) if then == arrivals => Whence::Still(at),
            Some((_, at)) => Whence::Left(at),
            None => self.hint.map_or(Whence::Nowhere, Whence::Still),
        };
        let here = hydra_map::room_of(map, &self.state, whence)?;
        self.was = Some((arrivals, here));
        Some(here)
    }

    /// Fold every event already waiting, without waiting for more.
    async fn drain(&mut self, trip: &mut Trip) -> Result<(), Ended> {
        loop {
            match self.events.try_recv() {
                Ok(event) => self.fold(trip, &event)?,
                Err(TryRecvError::Lagged(_)) => self.rejoin().await?,
                Err(TryRecvError::Empty) => return Ok(()),
                Err(TryRecvError::Closed) => return Err(Ended::Lost),
            }
        }
    }

    /// Events were lost: the state is taken afresh, with the stream from just
    /// after it, rather than decided from the holes.
    async fn rejoin(&mut self) -> Result<(), Ended> {
        let (snapshot, events) = self.handle.join().await.ok_or(Ended::Lost)?;
        if matches!(snapshot.lifecycle, State::Reconnecting | State::Closed) {
            return Err(Ended::Lost);
        }
        self.heard = heard_so_far(&snapshot.state);
        self.state = snapshot.state;
        self.events = events;
        self.was = None;
        Ok(())
    }

    fn fold(&mut self, trip: &mut Trip, event: &Event) -> Result<(), Ended> {
        match event {
            Event::Frame(frame) => {
                self.state.apply(frame);
                match &**frame {
                    // The chunk closed, and took its lines with it.
                    Frame::Prompt { .. } => self.heard = 0,
                    Frame::Text(_) => self.hear(trip),
                    _ => {}
                }
                Ok(())
            }
            Event::Sent {
                line,
                origin: Origin::Lich,
            } if is_a_move(line) => Err(Ended::HandedToLich(line.clone())),
            Event::StateChanged(State::Reconnecting | State::Closed) => Err(Ended::Lost),
            _ => Ok(()),
        }
    }

    /// Tell the trip the whole lines the model has finished since it last
    /// heard any. The model rebuilds lines once, for everyone.
    fn hear(&mut self, trip: &mut Trip) {
        let chunk = self.state.open_chunk();
        let lines = chunk.lines();
        let total = chunk.dropped() + lines.len();
        let fresh = total.saturating_sub(self.heard).min(lines.len());
        for line in &lines[lines.len() - fresh..] {
            trip.heard(&line.text());
        }
        self.heard = total;
    }

    /// Wait for the game's next word, or `most`, whichever is first.
    async fn hold(&mut self, trip: &mut Trip, most: Duration) -> Result<(), Ended> {
        let event = tokio::select! {
            biased;
            () = self.stop.cancelled() => return Err(Ended::Stopped),
            event = self.events.recv() => event,
            () = tokio::time::sleep(most) => return Ok(()),
        };
        match event {
            Ok(event) => self.fold(trip, &event),
            Err(RecvError::Lagged(_)) => self.rejoin().await,
            Err(RecvError::Closed) => Err(Ended::Lost),
        }
    }

    /// Write `line` to the game at once: the trip checks every move by the
    /// room it lands in, so nothing waits for an answer here.
    async fn send(&mut self, line: &str) -> Result<(), Ended> {
        if self.stop.is_cancelled() {
            return Err(Ended::Stopped);
        }
        if self.handle.write(line, Origin::Travel).await {
            Ok(())
        } else {
            Err(Ended::Lost)
        }
    }
}

/// Whether `line` moves the character: a direction, or a verb that walks
/// it through something. What a Lich script sends when it walks.
#[must_use]
pub fn is_a_move(line: &str) -> bool {
    const WAYS: [&str; 26] = [
        "n",
        "s",
        "e",
        "w",
        "ne",
        "nw",
        "se",
        "sw",
        "u",
        "d",
        "north",
        "south",
        "east",
        "west",
        "northeast",
        "northwest",
        "southeast",
        "southwest",
        "up",
        "down",
        "out",
        "go",
        "climb",
        "swim",
        "crawl",
        "jump",
    ];
    line.split_whitespace()
        .next()
        .is_some_and(|word| WAYS.iter().any(|way| way.eq_ignore_ascii_case(word)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_move_is_a_way_or_a_verb_that_walks() {
        for line in ["north", "N", "go door", "climb rope", "out", "swim river"] {
            assert!(is_a_move(line), "{line}");
        }
        for line in ["look", "get box", "goodbye", "", "say north"] {
            assert!(!is_a_move(line), "{line}");
        }
    }
}
