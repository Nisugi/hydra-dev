//! Commands, and the handle a frontend holds: send, subscribe, snapshot, quit.
//!
//! Blueprint: Cena's `cena-session/src/command/{handle,verdict,round_trip}.rs`.

use std::time::Duration;

use hydra_model::GameState;
use hydra_protocol::Frame;
use tokio::sync::{broadcast, mpsc, oneshot};

use crate::event::Event;
use crate::lifecycle::{Generation, GenerationCell, State};

/// Who sent a command. The player only, for now; Lich and a companion
/// character come with the steps that bring them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Typed by the person playing.
    Player,
}

/// How a command's round trip ended.
///
/// A round trip owns what the game sends from the moment its line is
/// written until the next prompt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The prompt closed the round trip; this is the first frame the game
    /// sent for it.
    Confirmed(Box<Frame>),
    /// Nothing came back within the deadline, or only a prompt. It does not
    /// mean the command did not happen.
    Timeout,
    /// The connection dropped first. The session reconnects; the command was
    /// not sent, or its answer was lost with the connection.
    Disconnected,
    /// The session has ended.
    Dead,
}

/// How a quit ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Farewell {
    /// The game closed the connection after `quit`.
    Acknowledged,
    /// The game did not close it in time; the session closed it.
    TimedOut,
    /// `quit` could not be sent: the connection was already gone.
    Unsent,
}

/// What the session holds now.
#[derive(Clone, Debug)]
pub struct Snapshot {
    /// The game state.
    pub state: GameState,
    /// Where the session is in its life.
    pub lifecycle: State,
    /// Which connection it is on.
    pub generation: Generation,
}

/// One command, on its way to the session.
#[derive(Debug)]
pub(crate) struct Envelope {
    pub(crate) line: String,
    pub(crate) origin: Origin,
    pub(crate) generation: Generation,
    pub(crate) reply: oneshot::Sender<Outcome>,
}

/// What a handle asks of the session.
#[derive(Debug)]
pub(crate) enum Inbox {
    /// Send a line.
    Command(Envelope),
    /// Hand back what the session holds.
    Snapshot(oneshot::Sender<Snapshot>),
    /// Send `quit`, and wait up to `timeout` for the game to close.
    Quit {
        timeout: Duration,
        reply: oneshot::Sender<Farewell>,
    },
}

/// How many commands may wait for the session before a send is refused.
pub(crate) const COMMAND_CHANNEL_BOUND: usize = 64;

/// A frontend's handle on a session. Cheap to clone; every clone is the
/// same session.
#[derive(Clone, Debug)]
pub struct SessionHandle {
    commands: mpsc::Sender<Inbox>,
    events: broadcast::Sender<Event>,
    generation: GenerationCell,
}

impl SessionHandle {
    pub(crate) const fn new(
        commands: mpsc::Sender<Inbox>,
        events: broadcast::Sender<Event>,
        generation: GenerationCell,
    ) -> Self {
        Self {
            commands,
            events,
            generation,
        }
    }

    /// Send `line` and wait, up to `deadline`, for its round trip to end.
    ///
    /// `quit` (or `exit`) typed as a command quits the session the way
    /// [`Self::quit`] does, so the game closing the connection afterwards is
    /// not taken for a dropped one.
    pub async fn send(&self, line: &str, origin: Origin, deadline: Duration) -> Outcome {
        let (reply, answer) = oneshot::channel();
        let envelope = Envelope {
            line: line.to_owned(),
            origin,
            generation: self.generation.get(),
            reply,
        };
        if self.commands.send(Inbox::Command(envelope)).await.is_err() {
            return Outcome::Dead;
        }
        match tokio::time::timeout(deadline, answer).await {
            Ok(Ok(outcome)) => outcome,
            Ok(Err(_)) => Outcome::Dead,
            // The waiter is dropped: the queue sees it and moves on.
            Err(_) => Outcome::Timeout,
        }
    }

    /// Every event from now on.
    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    /// What the session holds now; `None` once it has ended.
    pub async fn snapshot(&self) -> Option<Snapshot> {
        let (reply, answer) = oneshot::channel();
        self.commands.send(Inbox::Snapshot(reply)).await.ok()?;
        answer.await.ok()
    }

    /// Send `quit` and wait, up to `timeout`, for the game to close the
    /// connection. The session ends either way, and does not reconnect.
    pub async fn quit(&self, timeout: Duration) -> Farewell {
        let (reply, answer) = oneshot::channel();
        if self
            .commands
            .send(Inbox::Quit { timeout, reply })
            .await
            .is_err()
        {
            return Farewell::Unsent;
        }
        // A little longer than the session's own wait, so its answer wins.
        match tokio::time::timeout(timeout + Duration::from_secs(1), answer).await {
            Ok(Ok(farewell)) => farewell,
            Ok(Err(_)) | Err(_) => Farewell::Unsent,
        }
    }
}
