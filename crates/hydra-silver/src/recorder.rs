//! The recorder: a task on a session that hears the game's lines, the room's
//! objects and the lines typed, and writes each transaction stated.

use hydra_ledger::{Row, Stamp, Who, Writer};
use hydra_protocol::Frame;
use hydra_session::{Event, SessionHandle};
use tokio::sync::broadcast::error::RecvError;

use crate::piles::Piles;
use crate::watcher::Watcher;

/// Start recording `who`'s silver and bounty points on `handle`, writing to
/// `writer`. The task ends with the session.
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
    let mut watcher = Watcher::new(who.clone(), Piles::shared());
    loop {
        match events.recv().await {
            Ok(Event::Frame(frame)) => {
                let heard = match &*frame {
                    Frame::Text(text) => watcher.hear(text),
                    Frame::Component { id, body } if id == "room objs" => {
                        watcher.room_objects(body);
                        Vec::new()
                    }
                    Frame::Prompt { .. } => {
                        watcher.prompt();
                        Vec::new()
                    }
                    _ => Vec::new(),
                };
                for heard in heard {
                    let row = heard.at(who, Stamp::now(None));
                    if writer.record(Row::Transaction(row)).await.is_err() {
                        return;
                    }
                }
            }
            Ok(Event::Sent { line, .. }) => watcher.typed(&line),
            Ok(event) if event.ends() => return,
            Ok(_) | Err(RecvError::Lagged(_)) => {}
            Err(RecvError::Closed) => return,
        }
    }
}
