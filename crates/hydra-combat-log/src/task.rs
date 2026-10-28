//! The recorder on a session: every chunk's combat facts the session
//! broadcasts go to a thread of the recorder's own, which writes them;
//! a tick every half minute lets it close a hunt gone idle.

use std::sync::Arc;

use hydra_ledger::{Ledger, Who};
use hydra_model::state::combat::ChunkFacts;
use hydra_session::{Event, SessionHandle};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::mpsc;

use crate::recorder::Recorder;

/// How often the idle clock is looked at.
const TICK: std::time::Duration = std::time::Duration::from_secs(30);

/// Told the id of each hunt as it closes.
pub type Teller = Arc<dyn Fn(i64) + Send + Sync>;

/// What the session's task hands the recorder's thread.
enum Sent {
    Facts(Arc<ChunkFacts>),
    Tick,
}

/// Start recording `who`'s combat on `handle` into `ledger`; `tell` hears
/// each hunt close. The recording ends with the session, closing the hunt
/// under way at its last event. `Err` when the ledger cannot be opened.
///
/// # Errors
///
/// The ledger cannot be opened for writing, or the thread cannot start.
pub fn start(
    handle: &SessionHandle,
    ledger: &Ledger,
    who: Who,
    tell: Teller,
) -> Result<(), crate::recorder::Error> {
    let mut recorder = Recorder::open(ledger, who)?;
    let (tx, rx) = mpsc::channel::<Sent>(256);
    std::thread::Builder::new()
        .name("hydra-combat-log".into())
        .spawn(move || {
            hydra_mem::thread(hydra_mem::Part::Ledger);
            run(&mut recorder, rx, &tell);
        })
        .map_err(|e| {
            rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_ERROR),
                Some(format!("combat log thread: {e}")),
            )
        })?;
    let handle = handle.clone();
    tokio::spawn(hydra_mem::task(hydra_mem::Part::Commands, async move {
        listen(&handle, tx).await;
    }));
    Ok(())
}

/// The session's side: facts heard and ticks, into the channel.
async fn listen(handle: &SessionHandle, tx: mpsc::Sender<Sent>) {
    let Some((_, mut events)) = handle.join().await else {
        return;
    };
    let mut ticks = tokio::time::interval(TICK);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        let sent = tokio::select! {
            event = events.recv() => match event {
                Ok(Event::Combat(facts)) => Sent::Facts(Arc::clone(&facts.0)),
                Ok(event) if event.ends() => return,
                Ok(_) | Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => return,
            },
            _ = ticks.tick() => Sent::Tick,
        };
        if tx.send(sent).await.is_err() {
            return;
        }
    }
}

/// The recorder's thread: each chunk written as it comes, the idle clock
/// looked at on each tick, the hunt closed when the channel ends.
fn run(recorder: &mut Recorder, mut rx: mpsc::Receiver<Sent>, tell: &Teller) {
    while let Some(sent) = rx.blocking_recv() {
        let now = hydra_net::eastern::now();
        let closed = match sent {
            Sent::Facts(facts) => recorder.record(&facts, now),
            Sent::Tick => recorder.check_idle(now),
        };
        match closed {
            Ok(Some(hunt)) => tell(hunt),
            Ok(None) => {}
            Err(e) => eprintln!("hydra-combat-log: {e}"),
        }
    }
    match recorder.close() {
        Ok(Some(hunt)) => tell(hunt),
        Ok(None) => {}
        Err(e) => eprintln!("hydra-combat-log: {e}"),
    }
}
