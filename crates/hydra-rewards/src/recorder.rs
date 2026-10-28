//! The recorder: a task on a session that hears the game's lines and writes
//! the login reward when one comes.
//!
//! It joins the session and hears its events. Nothing else is looked at: the
//! reward is two lines the game says at login, and the ledger keeps the first
//! of a day.

use hydra_ledger::{Row, Stamp, Who, Writer};
use hydra_protocol::Frame;
use hydra_session::{Event, SessionHandle};
use tokio::sync::broadcast::error::RecvError;

use crate::watcher::Watcher;

/// Start recording `who`'s login rewards on `handle`, writing to `writer`.
/// The task ends with the session.
pub fn start(handle: &SessionHandle, writer: Writer, who: &Who) {
    let handle = handle.clone();
    let who = who.clone();
    tokio::spawn(hydra_mem::task(hydra_mem::Part::Commands, async move {
        run(&handle, &writer, &who).await;
    }));
}

async fn run(handle: &SessionHandle, writer: &Writer, who: &Who) {
    let Some((_, mut events)) = handle.join().await else {
        return;
    };
    let mut watcher = Watcher::new();
    loop {
        match events.recv().await {
            Ok(Event::Frame(frame)) => {
                if let Frame::Text(text) = &*frame
                    && let Some(heard) = watcher.hear(text)
                {
                    let row = heard.at(who, Stamp::now(None));
                    if writer.record(Row::Reward(row)).await.is_err() {
                        return;
                    }
                }
            }
            Ok(event) if event.ends() => return,
            Ok(_) | Err(RecvError::Lagged(_)) => {}
            Err(RecvError::Closed) => return,
        }
    }
}
