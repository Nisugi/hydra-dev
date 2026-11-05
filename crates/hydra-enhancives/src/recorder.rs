//! The recorder: a task on a session that asks for the list, hears what
//! the game says of enhancives, writes each reading, and warns of an item
//! under a threshold.
//!
//! The list is asked for quietly: once soon after the session is joined,
//! and then every interval while the benefits are on, each ask held back
//! while the room is not calm: a fight's lines in the last minute, a
//! hostile creature in the room, or roundtime running. A list seen for any
//! reason, the player's own `inventory enhancive list` among them, is read
//! all the same. A potion poured on an item asks for the list at the next
//! calm moment, so its new charged-until time is read at once. A warning
//! is said once an item, and again only when the item's reading changes.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use hydra_ledger::{Ledger, Row, Stamp, Who, Writer};
use hydra_model::GameState;
use hydra_protocol::Frame;
use hydra_session::{Event, Notice, NoticeKind, Origin, SessionHandle};
use tokio::sync::broadcast::error::RecvError;

use crate::settings::Settings;
use crate::tracker::Tracker;

/// The line that asks for the list.
pub const ASK: &str = "inventory enhancive list";

/// What the list's first line begins with, for the quiet ask.
const ANSWER_START: &str = "You are ";

/// How long after the join the first ask goes.
const FIRST_ASK_AFTER: Duration = Duration::from_secs(20);

/// How often the clock is looked at.
const TICK: Duration = Duration::from_secs(15);

/// How long after a fight's last lines the room counts as calm.
const CALM_AFTER: Duration = Duration::from_mins(1);

/// How long a quiet ask waits for the list's answer.
pub const ANSWER_WITHIN: Duration = Duration::from_secs(5);

/// A line that opens a list, or says there is none.
fn opens_a_list(text: &str) -> bool {
    let text = text.trim();
    text == "You are holding the following enhancive items:"
        || text == "You are not holding any enhancive items."
}

/// Start recording `who`'s enhancives on `handle` into `writer`, under
/// `settings`; `ledger` is read once for the readings already on file.
/// The task ends with the session.
pub fn start(
    handle: &SessionHandle,
    ledger: &Ledger,
    writer: Writer,
    who: &Who,
    settings: Settings,
) {
    let mut tracker = Tracker::new(who.clone());
    if let Ok(reader) = ledger.reader()
        && let Ok(rows) = reader.enhancive_readings(who)
    {
        tracker.knows(&rows);
    }
    let handle = handle.clone();
    tokio::spawn(hydra_mem::task(hydra_mem::Part::Commands, async move {
        Box::pin(run(&handle, &writer, &mut tracker, &settings)).await;
    }));
}

/// Ask the game quietly for the list and wait, up to [`ANSWER_WITHIN`],
/// for the prompt that ends its answer: whether it came. The answer
/// reaches the recorder as every list does.
pub async fn ask_list(handle: &SessionHandle) -> bool {
    let Some((_, mut events)) = handle.join().await else {
        return false;
    };
    if !handle
        .write_quietly_from(ASK, Origin::Player, ANSWER_START)
        .await
    {
        return false;
    }
    let by = tokio::time::Instant::now() + ANSWER_WITHIN;
    let mut opened = false;
    loop {
        match tokio::time::timeout_at(by, events.recv()).await {
            Ok(Ok(Event::Frame(frame))) => {
                if let Frame::Text(text) = &*frame
                    && opens_a_list(&text.content)
                {
                    opened = true;
                }
            }
            Ok(Ok(Event::Prompt(_))) if opened => return true,
            Ok(Ok(event)) if event.ends() => return false,
            Ok(Ok(_) | Err(RecvError::Lagged(_))) => {}
            Ok(Err(RecvError::Closed)) | Err(_) => return false,
        }
    }
}

/// Whether the room is calm enough for an ask: no fight's lines within
/// [`CALM_AFTER`], no hostile creature in the room, no roundtime running.
fn calm(state: &GameState, last_fight: Option<Instant>) -> bool {
    if last_fight.is_some_and(|at| at.elapsed() < CALM_AFTER) {
        return false;
    }
    if state
        .creatures()
        .in_room()
        .any(|creature| creature.hostile() == Some(true))
    {
        return false;
    }
    state.in_roundtime() != Some(true)
}

async fn run(handle: &SessionHandle, writer: &Writer, tracker: &mut Tracker, settings: &Settings) {
    let Some((snapshot, mut events)) = handle.join().await else {
        return;
    };
    let interval = Duration::from_secs(u64::from(settings.interval_minutes()) * 60);
    let mut warned: BTreeSet<String> = BTreeSet::new();
    // What the session already holds is the baseline.
    let now = Stamp::now(snapshot.state.game_time());
    if snapshot.state.character.enhancive_items.listed {
        let rows = tracker.listed(&snapshot.state.character.enhancive_items, now);
        if !write(writer, rows).await {
            return;
        }
    }
    let mut last_fight: Option<Instant> = None;
    let mut next_ask = Some(Instant::now() + FIRST_ASK_AFTER);
    let mut list_in_chunk = false;
    let mut active_in_chunk: Option<bool> = None;
    let mut poured_in_chunk = false;
    let mut tick = tokio::time::interval(TICK);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        let look = tokio::select! {
            heard = events.recv() => match heard {
                Ok(Event::Frame(frame)) => {
                    if let Frame::Text(text) = &*frame {
                        list_in_chunk |= opens_a_list(&text.content);
                        if let Some(on) = hydra_model::EnhanciveItems::active_line(&text.content) {
                            active_in_chunk = Some(on);
                        }
                        poured_in_chunk |=
                            hydra_model::EnhanciveItems::pour_line(&text.content).is_some();
                    }
                    false
                }
                Ok(Event::Combat(facts)) => {
                    if !facts.events.is_empty() {
                        last_fight = Some(Instant::now());
                    }
                    false
                }
                Ok(Event::Prompt(_)) => {
                    // A pour: the list is asked for at the next calm moment,
                    // interval or none.
                    if std::mem::take(&mut poured_in_chunk) {
                        next_ask = Some(Instant::now());
                    }
                    list_in_chunk || active_in_chunk.is_some()
                }
                Ok(event) if event.ends() => return,
                Ok(_) | Err(RecvError::Lagged(_)) => false,
                Err(RecvError::Closed) => return,
            },
            _ = tick.tick() => {
                if next_ask.is_some_and(|at| Instant::now() >= at) {
                    next_ask = asked(handle, tracker, interval, last_fight, next_ask).await;
                }
                false
            }
        };
        if !look {
            continue;
        }
        let Some(snapshot) = handle.snapshot().await else {
            return;
        };
        let now = Stamp::now(snapshot.state.game_time());
        let mut rows = Vec::new();
        if let Some(on) = active_in_chunk.take() {
            rows.extend(tracker.active_said(on, now));
        }
        if std::mem::take(&mut list_in_chunk) && snapshot.state.character.enhancive_items.listed {
            rows.extend(tracker.listed(&snapshot.state.character.enhancive_items, now));
        }
        // An item's reading changed: it may be warned of again.
        for row in &rows {
            warned.remove(&row.name);
        }
        if !write(writer, rows).await {
            return;
        }
        for (name, line) in tracker.due(
            settings.charge_threshold(),
            settings.days_threshold(),
            now.at,
        ) {
            if warned.insert(name) {
                handle.say(Notice::line(
                    NoticeKind::Warn,
                    format!("Enhancives: {line}"),
                ));
            }
        }
        // The interval runs from the last list seen, whoever asked.
        if !interval.is_zero() && tracker.active() != Some(false) {
            next_ask = Some(Instant::now() + interval);
        }
    }
}

/// An ask due: sent when the room is calm, and the next one set from
/// the interval while the benefits are not off; held as it was, to try
/// again at the next tick, while the room is not.
async fn asked(
    handle: &SessionHandle,
    tracker: &Tracker,
    interval: Duration,
    last_fight: Option<Instant>,
    next_ask: Option<Instant>,
) -> Option<Instant> {
    let Some(snapshot) = handle.snapshot().await else {
        return next_ask;
    };
    if !calm(&snapshot.state, last_fight) {
        return next_ask;
    }
    let _ = handle
        .write_quietly_from(ASK, Origin::Player, ANSWER_START)
        .await;
    let asks_on_interval = !interval.is_zero() && tracker.active() != Some(false);
    asks_on_interval.then(|| Instant::now() + interval)
}

/// Every row handed to the writer: whether it is still there.
async fn write(writer: &Writer, rows: Vec<hydra_ledger::EnhanciveReading>) -> bool {
    for row in rows {
        if writer.record(Row::Enhancive(Box::new(row))).await.is_err() {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_opens_on_either_first_line() {
        assert!(opens_a_list(
            "You are holding the following enhancive items:"
        ));
        assert!(opens_a_list("You are not holding any enhancive items."));
        assert!(!opens_a_list(
            "You are wearing the following enhancive items:"
        ));
        assert!(!opens_a_list("You are holding a sword."));
    }

    #[test]
    fn a_fight_just_now_is_not_calm_and_an_empty_room_is() {
        let state = GameState::default();
        assert!(calm(&state, None));
        assert!(!calm(&state, Some(Instant::now())));
        assert!(calm(
            &state,
            Instant::now().checked_sub(CALM_AFTER + Duration::from_secs(1))
        ));
    }
}
