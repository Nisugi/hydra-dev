//! The recorder on a session: loot events heard on the session's thread,
//! handed to a thread of their own that writes them, so no game thread
//! waits on the disk.
//!
//! The whole inventory is asked of the game once the login burst is over,
//! and every whole answer heard, whoever asked, goes to the recorder
//! as what the character carries now. [`ask_inventory`] asks and waits for
//! the answer, for whoever must have it before going on: a quit.

use std::sync::atomic::{AtomicU32, Ordering as Atomic};
use std::time::Duration;

use hydra_ledger::{Ledger, Who};
use hydra_model::state::loot::LootEvent;
use hydra_protocol::Frame;
use hydra_session::lifecycle::State;
use hydra_session::{Event, Origin, SessionHandle};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::mpsc;

use crate::facts::{Context, Facts, TownOf};
use crate::recorder::Recorder;
use crate::relog::{Carried, carried};

/// How long the game is given to answer the inventory asked before a quit.
pub const ANSWER_WITHIN: Duration = Duration::from_secs(3);

/// What the session's side hands the recorder's thread.
enum Sent {
    /// A loot event, at the wall clock's second, with what stood beside it.
    Event(Box<LootEvent>, i64, Context),
    /// The character's facts, as the state held them at that second.
    Facts(Box<Facts>, i64),
    /// The connection is being made anew: every id will be new.
    Renumbered,
    /// The whole inventory, as the game answered it.
    Inventory(Vec<Carried>, i64),
}

/// A request token no other of this process's is: the game echoes it.
fn token() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    format!("hyloot{}", NEXT.fetch_add(1, Atomic::Relaxed))
}

/// The whole-inventory answer a frame carries, when it is a whole one: a
/// page of a big container and a load the game called stale are not.
fn whole_answer(frame: &Frame) -> Option<Vec<Carried>> {
    let Frame::InventoryManager(answer) = frame else {
        return None;
    };
    if answer.state.is_some() || answer.root.is_some() || answer.after.is_some() {
        return None;
    }
    Some(carried(&answer.items))
}

/// Ask the game for the whole inventory and wait, up to
/// [`ANSWER_WITHIN`], for its answer: whether it came. The answer reaches
/// the recorder as every other does.
pub async fn ask_inventory(handle: &SessionHandle) -> bool {
    let Some((_, mut events)) = handle.join().await else {
        return false;
    };
    if !handle
        .write(&format!("_inventory manager {}", token()), Origin::Player)
        .await
    {
        return false;
    }
    let by = tokio::time::Instant::now() + ANSWER_WITHIN;
    loop {
        let heard = tokio::time::timeout_at(by, events.recv()).await;
        match heard {
            Ok(Ok(Event::Frame(frame))) if whole_answer(&frame).is_some() => return true,
            Ok(Ok(event)) if event.ends() => return false,
            Ok(Ok(_) | Err(RecvError::Lagged(_))) => {}
            Ok(Err(RecvError::Closed)) | Err(_) => return false,
        }
    }
}

/// Start recording `who`'s loot on `handle`, writing to `ledger`, the
/// character played on `account`, a room's town asked of `town_of`. The
/// task and its thread end with the session. Nothing starts when the
/// ledger cannot be opened; that is already said elsewhere.
pub fn start(
    handle: &SessionHandle,
    ledger: &Ledger,
    who: Who,
    account: Option<String>,
    town_of: Option<TownOf>,
) {
    let Ok(mut recorder) = Recorder::open(ledger, who) else {
        return;
    };
    let (tx, mut rx) = mpsc::channel::<Sent>(64);
    std::thread::Builder::new()
        .name("hydra-loot".to_owned())
        .spawn(move || {
            while let Some(sent) = rx.blocking_recv() {
                match sent {
                    Sent::Event(event, at, context) => {
                        let _ = recorder.record_in(&event, at, &context);
                    }
                    Sent::Facts(facts, at) => {
                        let _ = recorder.facts(&facts, at);
                    }
                    Sent::Renumbered => recorder.session_ended(),
                    Sent::Inventory(now, at) => {
                        let _ = recorder.inventory(&now, at);
                    }
                }
            }
        })
        .ok();
    let handle = handle.clone();
    tokio::spawn(hydra_mem::task(hydra_mem::Part::Commands, async move {
        listen(&handle, tx, account.as_deref(), town_of.as_ref()).await;
    }));
}

/// Whether an event is a sale or an appraisal: the ones the bonus stands
/// beside.
const fn is_sale(event: &LootEvent) -> bool {
    matches!(
        event,
        LootEvent::Appraised { .. } | LootEvent::Sold { .. } | LootEvent::SoldBulk { .. }
    )
}

/// Whether an event is a search or a mug: the ones that make the finder
/// known, so the facts are taken at the first of a session.
const fn is_search(event: &LootEvent) -> bool {
    matches!(event, LootEvent::Searched { .. } | LootEvent::Mugged { .. })
}

/// The session's side: loot events and reconnects, into the channel. The
/// room is kept from each `<nav>`, so every event carries it; at a sale or
/// an appraisal, and at the first search of a session, the state is asked
/// for and the character's facts go first.
async fn listen(
    handle: &SessionHandle,
    tx: mpsc::Sender<Sent>,
    account: Option<&str>,
    town_of: Option<&TownOf>,
) {
    let Some((_, mut events)) = handle.join().await else {
        return;
    };
    let mut room: Option<String> = None;
    let mut facts_taken = false;
    loop {
        let sent = match events.recv().await {
            Ok(Event::Loot(event)) => {
                let at = hydra_net::eastern::now();
                let sale = is_sale(&event);
                if sale || (is_search(&event) && !facts_taken) {
                    let facts = match handle.snapshot().await {
                        Some(snapshot) => Facts::of(&snapshot.state, account),
                        None => Facts {
                            account: account.map(str::to_owned),
                            ..Facts::default()
                        },
                    };
                    facts_taken = true;
                    let context = if sale {
                        Context::of_sale(room.as_deref(), &facts, town_of)
                    } else {
                        Context::in_room(room.as_deref())
                    };
                    if tx.send(Sent::Facts(Box::new(facts), at)).await.is_err() {
                        return;
                    }
                    Sent::Event(event, at, context)
                } else {
                    Sent::Event(event, at, Context::in_room(room.as_deref()))
                }
            }
            Ok(Event::StateChanged(State::Reconnecting)) => {
                facts_taken = false;
                Sent::Renumbered
            }
            Ok(Event::StateChanged(State::Ready)) => {
                // The login burst is over: what the character carries now,
                // for the walk against what it carried at the last quit.
                // Not asked quietly: the answer is a frame of its own that
                // the story never shows, the client's `_` command is never
                // echoed, and a quiet ask would leave out the login's news
                // still coming.
                let asker = handle.clone();
                tokio::spawn(async move {
                    let _ = asker
                        .write(&format!("_inventory manager {}", token()), Origin::Player)
                        .await;
                });
                continue;
            }
            Ok(Event::Frame(frame)) => {
                if let Frame::RoomId { id } = &*frame {
                    room.clone_from(id);
                }
                match whole_answer(&frame) {
                    Some(now) => Sent::Inventory(now, hydra_net::eastern::now()),
                    None => continue,
                }
            }
            Ok(event) if event.ends() => return,
            Ok(_) | Err(RecvError::Lagged(_)) => continue,
            Err(RecvError::Closed) => return,
        };
        if tx.send(sent).await.is_err() {
            return;
        }
    }
}
