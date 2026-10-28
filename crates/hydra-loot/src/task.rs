//! The recorder on a session: loot events heard on the session's thread,
//! handed to a thread of their own that writes them, so no game thread
//! waits on the disk.

use hydra_ledger::{Ledger, Who};
use hydra_model::state::loot::LootEvent;
use hydra_session::lifecycle::State;
use hydra_session::{Event, SessionHandle};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::mpsc;

use crate::recorder::Recorder;

/// What the session's side hands the recorder's thread.
enum Sent {
    /// A loot event, at the wall clock's second.
    Event(Box<LootEvent>, i64),
    /// The connection is being made anew: every id will be new.
    Renumbered,
}

/// Start recording `who`'s loot on `handle`, writing to `ledger`. The
/// task and its thread end with the session. Nothing starts when the
/// ledger cannot be opened; that is already said elsewhere.
pub fn start(handle: &SessionHandle, ledger: &Ledger, who: Who) {
    let Ok(mut recorder) = Recorder::open(ledger, who) else {
        return;
    };
    let (tx, mut rx) = mpsc::channel::<Sent>(64);
    std::thread::Builder::new()
        .name("hydra-loot".to_owned())
        .spawn(move || {
            while let Some(sent) = rx.blocking_recv() {
                match sent {
                    Sent::Event(event, at) => {
                        let _ = recorder.record(&event, at);
                    }
                    Sent::Renumbered => recorder.session_ended(),
                }
            }
        })
        .ok();
    let handle = handle.clone();
    tokio::spawn(hydra_mem::task(hydra_mem::Part::Commands, async move {
        listen(&handle, tx).await;
    }));
}

/// The session's side: loot events and reconnects, into the channel.
async fn listen(handle: &SessionHandle, tx: mpsc::Sender<Sent>) {
    let Some((_, mut events)) = handle.join().await else {
        return;
    };
    loop {
        let sent = match events.recv().await {
            Ok(Event::Loot(event)) => Sent::Event(event, hydra_net::eastern::now()),
            Ok(Event::StateChanged(State::Reconnecting)) => Sent::Renumbered,
            Ok(event) if event.ends() => return,
            Ok(_) | Err(RecvError::Lagged(_)) => continue,
            Err(RecvError::Closed) => return,
        };
        if tx.send(sent).await.is_err() {
            return;
        }
    }
}
