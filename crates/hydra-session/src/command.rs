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
    /// Hydra's command line took it (`claimant`): run or answered, and
    /// never sent to the game.
    Claimed,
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
    /// Who runs the lines marked as Hydra's, once the binary has said.
    desk: crate::claimant::Slot,
    /// The session's player log, when it keeps one: what Hydra says is
    /// written there too.
    log: std::sync::Arc<std::sync::OnceLock<crate::PlayerLog>>,
}

impl SessionHandle {
    pub(crate) fn new(
        commands: mpsc::Sender<Inbox>,
        events: broadcast::Sender<Event>,
        generation: GenerationCell,
    ) -> Self {
        Self {
            commands,
            events,
            generation,
            desk: crate::claimant::Slot::default(),
            log: std::sync::Arc::default(),
        }
    }

    /// Run the lines marked with the command symbol through `desk`, never
    /// the game. Once per session: `false` if one is already set.
    #[must_use]
    pub fn set_desk(&self, desk: crate::claimant::Desk) -> bool {
        self.desk.set(desk).is_ok()
    }

    /// The command symbol, once a desk is set.
    #[must_use]
    pub fn symbol(&self) -> Option<char> {
        self.desk.get().map(crate::claimant::Desk::symbol)
    }

    /// Mark commands with `symbol` from now on: the settings menu changed
    /// it. `false` when no desk is set.
    #[must_use]
    pub fn set_symbol(&self, symbol: char) -> bool {
        self.desk
            .get()
            .map(|desk| desk.set_symbol(symbol))
            .is_some()
    }

    /// The session keeps `log`: what Hydra says goes there too.
    pub(crate) fn keep_log(&self, log: crate::PlayerLog) {
        let _ = self.log.set(log);
    }

    /// Say something to the player, and write it in the player log.
    pub fn say(&self, notice: crate::Notice) {
        if let Some(log) = self.log.get()
            && notice.kind != crate::NoticeKind::Debug
        {
            for line in notice.lines() {
                log.notice(line);
            }
        }
        self.say_unlogged(notice);
    }

    /// [`Self::say`], kept out of the player log: the log's own lines shown
    /// back, which would otherwise be written into today's file for the next
    /// search to find again.
    pub fn say_unlogged(&self, notice: crate::Notice) {
        let _ = self.events.send(Event::Notice(notice));
    }

    /// Put the player log on disk as of now, before reading it. `false` when
    /// the session keeps none, or its writer did not answer in time.
    pub async fn flush_player_log(&self) -> bool {
        match self.log.get().cloned() {
            Some(log) => log.flush().await,
            None => false,
        }
    }

    /// Send `line` and wait, up to `deadline`, for its round trip to end.
    ///
    /// `quit` (or `exit`) typed as a command quits the session the way
    /// [`Self::quit`] does, so the game closing the connection afterwards is
    /// not taken for a dropped one.
    ///
    /// A line marked with the command symbol is Hydra's (`claimant`): echoed,
    /// run or answered, and never written to the game.
    pub async fn send(&self, line: &str, origin: Origin, deadline: Duration) -> Outcome {
        if let Some(desk) = self.desk.get()
            && desk.marks(line)
        {
            // Echoed before it runs: its answer comes after it in the story.
            let _ = self.events.send(Event::Claimed(line.to_owned()));
            let claimed = desk
                .claim(line, origin)
                .unwrap_or(crate::claimant::Claimed::Unknown);
            if claimed == crate::claimant::Claimed::Unknown {
                let symbol = desk.symbol();
                let word = line.trim_start().trim_start_matches(symbol).trim();
                self.say(
                    crate::Notice::line(
                        crate::NoticeKind::Error,
                        format!(
                            "I do not know {symbol}{word}. {symbol}help lists Hydra's commands."
                        ),
                    )
                    .answering(),
                );
            }
            return Outcome::Claimed;
        }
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
