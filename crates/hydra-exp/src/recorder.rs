//! The recorder: a task on a session that hears the bars, looks at the
//! state when the game has said something about experience, and writes
//! what changed.
//!
//! It joins the session and hears its events. Every bar of the `expr`
//! dialog goes to the tracker as it comes, so a burst of bars is still a
//! pulse each; a mind-state bar is then a look. A line of a report that
//! carries favor or resource points marks the chunk, and the look comes
//! when the prompt closes it, since the model reads those lines at the
//! close. A look takes a snapshot of the whole state, so it happens only on
//! those cues, never per line.

use hydra_ledger::{Ledger, Stamp, Who, Writer};
use hydra_protocol::Frame;
use hydra_session::{Event, SessionHandle};
use tokio::sync::broadcast::error::RecvError;

use crate::tracker::Tracker;

/// A line the model takes favor or resource points from. The recorder only
/// notices the line; the model reads it.
#[must_use]
pub fn names_a_snapshot(text: &str) -> bool {
    text.contains("Voln Favor:") || text.contains("(Weekly)") || text.starts_with("Suffused ")
}

/// Start recording `who`'s experience on `handle`, writing to `writer`.
/// `ledger` is read once, for the snapshots already on file. The task ends
/// with the session.
pub fn start(handle: &SessionHandle, ledger: &Ledger, writer: Writer, who: &Who) {
    let mut tracker = Tracker::new(who.clone());
    if let Ok(reader) = ledger.reader()
        && let Ok(known) = reader.latest_snapshots(who)
    {
        tracker.knows(&known);
    }
    let handle = handle.clone();
    tokio::spawn(hydra_mem::task(hydra_mem::Part::Commands, async move {
        Box::pin(run(&handle, &writer, &mut tracker)).await;
    }));
}

async fn run(handle: &SessionHandle, writer: &Writer, tracker: &mut Tracker) {
    let Some((snapshot, mut events)) = handle.join().await else {
        return;
    };
    // What the session already holds is the baseline: bars before the join
    // are in it, and the tracker takes its totals from them without a gain.
    let state = snapshot.state;
    tracker.seed(&state.character.experience);
    let now = Stamp::now(state.game_time());
    for row in tracker.look(&state, now) {
        if writer.record(row).await.is_err() {
            return;
        }
    }
    let mut marked = false;
    loop {
        let look = match events.recv().await {
            Ok(Event::Frame(frame)) => match &*frame {
                Frame::ProgressBar(bar) => tracker.heard(bar),
                Frame::Text(text) => {
                    marked |= names_a_snapshot(&text.content);
                    false
                }
                _ => false,
            },
            Ok(Event::Prompt(_)) => std::mem::take(&mut marked),
            Ok(event) if event.ends() => return,
            Ok(_) | Err(RecvError::Lagged(_)) => false,
            Err(RecvError::Closed) => return,
        };
        if !look {
            continue;
        }
        let Some(snapshot) = handle.snapshot().await else {
            return;
        };
        let now = Stamp::now(snapshot.state.game_time());
        for row in tracker.look(&snapshot.state, now) {
            if writer.record(row).await.is_err() {
                return;
            }
        }
    }
}
