//! The swims of Sailor's Grief, as a part of a journey: a walk to the
//! shore, into the water, and stroke by stroke to another of its places
//! (`hydra_travel::swim`).
//!
//! A stroke is sent when the swimmer is out of roundtime and has the
//! stamina for it, and the next waits for the game's answer to it. The
//! known strokes are swum first; after them, and for the Contempt from the
//! first, each stroke is the one `sense` points to, until the game says the
//! place is a short swim away and it is swum into.

use std::collections::VecDeque;
use std::path::Path;
use std::time::Duration;

use hydra_model::GameState;
use hydra_protocol::Frame;
use hydra_session::{Event, Notice, NoticeKind, Origin, SessionHandle};
use hydra_travel::RoomId;
use hydra_travel::route::{self, Meant};
use hydra_travel::swim::{self, Place, Sensed};
use tokio_util::sync::CancellationToken;

use super::{Halt, Here, here, send, state_of, until, walk};

/// The most strokes and senses one swim is given: the water is twenty
/// squares across.
const MOST: u32 = 120;

/// How long the game is given to answer a line.
const ANSWER: Duration = Duration::from_secs(5);

/// A swim that leads on to somewhere.
pub(super) struct Crossing {
    /// The room the water is entered from.
    pub(super) shore: RoomId,
    /// The place left.
    pub(super) from: Place,
    /// The place swum to.
    pub(super) to: Place,
    /// The room asked for, which is walked to from there.
    pub(super) goal: RoomId,
}

/// The swim that leads from the room `from` to `what`: from the place whose
/// shore can be walked to, to the one `what` can be walked to in. `None`
/// when `from` is at none of the places, `what` is in no other, or the
/// walker has not the swimming for the water.
pub(super) fn crossing(here: &Here, from: RoomId, what: &str) -> Option<Crossing> {
    let ranks = here.walker.skills.as_ref()?.get("swimming").copied()?;
    if ranks < swim::RANKS {
        return None;
    }
    let steps = |from: RoomId, to: RoomId| {
        if from == to {
            return Some(0);
        }
        route::itinerary(&here.map, &here.walker, from, to).map(|legs| legs.len())
    };
    let (_, shore, left) = Place::ALL
        .into_iter()
        .flat_map(|place| {
            place
                .shores()
                .iter()
                .map(move |shore| (place, RoomId(*shore)))
        })
        .filter_map(|(place, shore)| Some((steps(from, shore)?, shore, place)))
        .min_by_key(|(far, ..)| *far)?;
    Place::ALL
        .into_iter()
        .filter(|place| *place != left)
        .find_map(|to| {
            let landing = RoomId(*to.shores().first()?);
            let Meant::Room(goal) =
                route::destination(&here.map, &here.walker, landing, what, &here.notes.targets)
            else {
                return None;
            };
            steps(landing, goal)?;
            Some(Crossing {
                shore,
                from: left,
                to,
                goal,
            })
        })
}

/// Walk to the shore and swim `crossing`: over when the character is out
/// of the water again.
pub(super) async fn cross(
    handle: &SessionHandle,
    dir: &Path,
    roster_name: &str,
    (stop, began): (&CancellationToken, std::time::Instant),
    crossing: &Crossing,
) -> Result<(), Halt> {
    let (from, to) = (crossing.from, crossing.to);
    handle.say(
        Notice::line(
            NoticeKind::Info,
            format!("Travel: swimming from {} to {}.", from.named(), to.named()),
        )
        .answering(),
    );
    let at = here(handle, dir, roster_name).await?;
    Box::pin(walk(
        handle,
        dir,
        roster_name,
        (stop, began),
        at,
        crossing.shore,
    ))
    .await?;
    answer(handle, stop, from.enter()).await?;
    if !until(handle, stop, ANSWER, in_the_water).await? {
        return Err(Halt::Because(format!(
            "I could not get into the water at {}.",
            from.named()
        )));
    }
    let mut strokes: VecDeque<&str> = swim::strokes(from, to).into();
    let mut unsensed = 0;
    for _ in 0..MOST {
        if !in_the_water(&state_of(handle).await?) {
            return Ok(());
        }
        ready(handle, stop).await?;
        let stroke = if let Some(stroke) = strokes.pop_front() {
            stroke.to_owned()
        } else {
            let said = answer(handle, stop, &format!("sense {}", to.word())).await?;
            match swim::sensed(&said) {
                Some(Sensed::Near) => format!("swim {}", to.word()),
                Some(Sensed::Off(off)) => swim::toward(off).unwrap_or(off).to_owned(),
                None if unsensed < 5 => {
                    unsensed += 1;
                    continue;
                }
                None => {
                    return Err(Halt::Because(format!(
                        "in the water, and I cannot sense {}. The swim is yours.",
                        to.named()
                    )));
                }
            }
        };
        unsensed = 0;
        ready(handle, stop).await?;
        let said = answer(handle, stop, &stroke).await?;
        // A stroke the sea turned back is made again; a wind that carried
        // the swimmer leaves the counted strokes worthless, and sense takes
        // over from there.
        if said.iter().any(|line| line.ends_with(swim::TURNED_BACK)) {
            strokes.push_front(stroke_again(&stroke));
        } else if said.iter().any(|line| line.contains(swim::CARRIED)) {
            strokes.clear();
        }
    }
    Err(Halt::Because(format!(
        "still in the water, and no nearer {}. The swim is yours.",
        to.named()
    )))
}

/// The stroke, to send again: strokes are the eight ways, which are
/// `'static`, so the one sent is found among them.
fn stroke_again(stroke: &str) -> &'static str {
    swim::WAYS_OUT
        .iter()
        .find(|way| **way == stroke)
        .copied()
        .unwrap_or("north")
}

/// Whether the character is in the open water.
fn in_the_water(state: &GameState) -> bool {
    state
        .room
        .title
        .as_deref()
        .is_some_and(|title| title.contains(swim::WATERS))
}

/// Until the swimmer is out of roundtime and has the stamina for a stroke.
/// Stamina nobody has stated is not waited for.
async fn ready(handle: &SessionHandle, stop: &CancellationToken) -> Result<(), Halt> {
    until(handle, stop, Duration::from_mins(2), |state| {
        let rested = state
            .vitals
            .get("stamina")
            .and_then(|stamina| stamina.current)
            .is_none_or(|stamina| stamina > swim::STAMINA);
        rested && state.in_roundtime() != Some(true)
    })
    .await
    .map(|_| ())
}

/// Send `line`, and the lines the game answered it with: those between
/// the line going out and the prompt after it. Empty when no prompt came in
/// [`ANSWER`].
async fn answer(
    handle: &SessionHandle,
    stop: &CancellationToken,
    line: &str,
) -> Result<Vec<String>, Halt> {
    let gone = || Halt::Because("stopped, because the connection went away.".to_owned());
    let (snapshot, mut events) = handle.join().await.ok_or_else(gone)?;
    let mut state = snapshot.state;
    send(handle, stop, line).await?;
    let by = tokio::time::Instant::now() + ANSWER;
    let (mut sent, mut said) = (false, Vec::new());
    loop {
        let event = tokio::select! {
            biased;
            () = stop.cancelled() => return Err(Halt::Because("stopped.".to_owned())),
            event = events.recv() => event,
            () = tokio::time::sleep_until(by) => return Ok(said),
        };
        match event {
            Ok(Event::Sent {
                line: went,
                origin: Origin::Travel,
            }) if went == line => {
                sent = true;
                said.clear();
            }
            Ok(Event::Frame(frame)) => {
                if matches!(*frame, Frame::Prompt { .. }) {
                    if sent {
                        return Ok(said);
                    }
                    said.clear();
                }
                state.apply(&frame);
                if !matches!(*frame, Frame::Prompt { .. }) {
                    said = state
                        .open_chunk()
                        .lines()
                        .iter()
                        .map(hydra_model::ChunkLine::text)
                        .collect();
                }
            }
            Ok(_) => {}
            // Lost events or a lost session: nothing heard, which the swim
            // takes as no answer.
            Err(_) => return Ok(Vec::new()),
        }
    }
}
