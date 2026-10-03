//! The session actor: one character's connection, parser and game state.
//!
//! Blueprint: Cena's `cena-session/src/actor.rs` and `actor/{io,ending}.rs`.
//!
//! One actor is one connection. It reads what the game sends, folds it into
//! the game state, and publishes it; it writes what the queue lets through;
//! and it answers its handles. [`SessionActor::run`] consumes the actor, so a
//! reconnect is a new actor over a new connection, with the durable parts --
//! the game state, the recorder, the log, the command channel -- carried
//! across by the supervisor.

use std::time::Duration;

use hydra_model::GameState;
use hydra_net::{ByteSource, Recorder, SessionSink};
use hydra_protocol::{Frame, Parser};
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use crate::command::{
    COMMAND_CHANNEL_BOUND, Envelope, Farewell, Inbox, Origin, Outcome, SessionHandle, Snapshot,
};
use crate::event::{EVENT_CHANNEL_BOUND, Event};
use crate::lifecycle::{Generation, GenerationCell, State};
use crate::queue::CommandQueue;

/// How long a read waits before the loop looks at everything else again.
const READ_DEADLINE: Duration = Duration::from_millis(500);
/// How long a write may take before the connection is given up on.
const WRITE_DEADLINE: Duration = Duration::from_secs(5);
/// How much one read takes.
const READ_BUF: usize = 8 * 1024;
/// How long a `quit` typed as a command waits for the game to close.
const QUIT_EOF_DEADLINE: Duration = Duration::from_secs(10);

/// Why a connection ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndReason {
    /// Asked to: a quit, or the session was cancelled.
    Cancelled,
    /// The game closed the connection, unasked.
    PeerClosed,
    /// Reading failed.
    ReadFailed,
    /// Writing failed or took too long.
    WriteFailed,
}

impl EndReason {
    /// Whether the session should open another connection.
    #[must_use]
    pub const fn warrants_reconnect(self) -> bool {
        !matches!(self, Self::Cancelled)
    }
}

/// What is left when a connection ends: the parts that outlive it.
#[derive(Debug)]
pub struct SessionEnd {
    /// Why it ended.
    pub reason: EndReason,
    /// The game state.
    pub state: GameState,
    /// Where the session was.
    pub lifecycle: State,
    /// Everything read and written.
    pub recorder: Recorder,
    /// The session log, if there is one.
    pub sink: Option<SessionSink>,
    /// Whether the player sent anything on this connection.
    pub attended: bool,
    pub(crate) commands: mpsc::Receiver<Inbox>,
}

/// A quit under way: the replies waiting for the game to close.
#[derive(Debug)]
struct Quitting {
    deadline: tokio::time::Instant,
    replies: Vec<oneshot::Sender<Farewell>>,
}

/// One connection's actor.
#[derive(Debug)]
pub struct SessionActor<S: ByteSource> {
    source: S,
    parser: Parser,
    state: GameState,
    lifecycle: State,
    queue: CommandQueue,
    commands: mpsc::Receiver<Inbox>,
    events: broadcast::Sender<Event>,
    recorder: Recorder,
    sink: Option<SessionSink>,
    cancel: CancellationToken,
    generation: Generation,
    quitting: Option<Quitting>,
    attended: bool,
    /// What a waiter is told when the connection is lost: `Disconnected` when
    /// a supervisor will reconnect, `Dead` when nothing will.
    on_disconnect: Outcome,
    /// This connection's feed into the player log, if the session has one.
    player_log: Option<crate::player_log::Feed>,
}

impl<S: ByteSource> SessionActor<S> {
    /// An actor over `source`, carrying a supervisor's durable parts.
    #[expect(
        clippy::too_many_arguments,
        reason = "each is a durable part the supervisor carries across connections"
    )]
    pub(crate) fn supervised(
        source: S,
        state: GameState,
        commands: mpsc::Receiver<Inbox>,
        events: broadcast::Sender<Event>,
        recorder: Recorder,
        sink: Option<SessionSink>,
        cancel: CancellationToken,
        generation: Generation,
    ) -> Self {
        Self {
            source,
            parser: Parser::new(),
            state,
            lifecycle: State::Connecting,
            queue: CommandQueue::default(),
            commands,
            events,
            recorder,
            sink,
            cancel,
            generation,
            quitting: None,
            attended: false,
            on_disconnect: Outcome::Disconnected,
            player_log: None,
        }
    }

    /// Feed `log` this connection's lines, what is sent, and the combat
    /// class of each chunk, as `capture` wants.
    #[must_use]
    pub(crate) fn with_player_log(
        mut self,
        log: Option<crate::PlayerLog>,
        capture: &crate::player_log::Capture,
    ) -> Self {
        self.player_log = log.map(|log| crate::player_log::Feed::new(log, capture.clone()));
        self
    }

    /// Run until the connection ends.
    pub async fn run(mut self) -> SessionEnd {
        self.transition(State::Syncing);
        let mut buf = vec![0u8; READ_BUF];
        let mut senders_gone = false;
        let reason = loop {
            if let Some(failed) = self.pump().await {
                break failed;
            }
            tokio::select! {
                biased;
                () = self.cancel.cancelled() => {
                    self.finish_quit(Farewell::TimedOut);
                    break EndReason::Cancelled;
                }
                () = tokio::time::sleep_until(self.quit_deadline()), if self.quitting.is_some() => {
                    self.log("quit: the game did not close in time");
                    self.finish_quit(Farewell::TimedOut);
                    break EndReason::Cancelled;
                }
                received = self.commands.recv(), if !senders_gone => match received {
                    Some(message) => if let Some(failed) = self.handle_inbox(message).await {
                        break failed;
                    },
                    None => senders_gone = true,
                },
                read = tokio::time::timeout(READ_DEADLINE, self.source.read(&mut buf)) => {
                    match read {
                        // The game closed the connection: asked to, after a
                        // quit, or not.
                        Ok(Ok(0)) => break self.closed(EndReason::PeerClosed),
                        Ok(Err(_)) => break self.closed(EndReason::ReadFailed),
                        Ok(Ok(n)) => self.ingest(&buf[..n]),
                        Err(_elapsed) => {}
                    }
                }
            }
        };
        self.shutdown(reason).await;
        SessionEnd {
            reason,
            state: self.state,
            lifecycle: self.lifecycle,
            recorder: self.recorder,
            sink: self.sink,
            attended: self.attended,
            commands: self.commands,
        }
    }

    /// The game state as this connection holds it.
    #[must_use]
    pub const fn state(&self) -> &GameState {
        &self.state
    }

    /// The connection closed: a quit's answer, or a loss.
    fn closed(&mut self, unasked: EndReason) -> EndReason {
        if self.finish_quit(Farewell::Acknowledged) {
            EndReason::Cancelled
        } else {
            unasked
        }
    }

    /// Bytes from the game: record them, parse them, fold each frame into
    /// the state, and publish it.
    fn ingest(&mut self, bytes: &[u8]) {
        self.recorder.inbound(bytes);
        self.log_wire(true, bytes);
        for frame in self.parser.push_bytes(bytes) {
            if self.queue.window_is_open() {
                self.queue.offer(&frame);
            }
            if let Some(feed) = &mut self.player_log {
                feed.frame(&frame);
            }
            let terminator = self.state.apply(&frame);
            let ready = self.lifecycle == State::Syncing
                && matches!(frame, Frame::EndSetup | Frame::Prompt { .. });
            let prompt = match &frame {
                Frame::Prompt { text, .. } => Some(text.clone()),
                _ => None,
            };
            let _ = self.events.send(Event::Frame(Box::new(frame)));
            if let Some(prompt) = prompt {
                let _ = self.events.send(Event::Prompt(prompt));
            }
            if terminator {
                self.queue.close_window();
                // The chunk is classified, so its lines can be tagged and
                // written (`player_log/feed.rs`).
                if let Some(feed) = &mut self.player_log {
                    let combat = !self.state.combat_mut().take_facts().is_empty();
                    feed.close(combat);
                }
            }
            // The burst is over at `<endSetup/>`, or at the first prompt if
            // the game never says so.
            if ready {
                self.transition(State::Ready);
            }
        }
    }

    /// One message from a handle. `Some` when the connection must end.
    async fn handle_inbox(&mut self, message: Inbox) -> Option<EndReason> {
        match message {
            Inbox::Command(envelope) => {
                if envelope.reply.is_closed() {
                    return None;
                }
                // Meant for a connection that has since dropped.
                if envelope.generation != self.generation {
                    let _ = envelope.reply.send(Outcome::Disconnected);
                    return None;
                }
                if is_exit_intent(&envelope.line) {
                    let (tx, _rx) = oneshot::channel();
                    let sent = self.begin_quit(QUIT_EOF_DEADLINE, tx).await;
                    let _ = envelope.reply.send(if sent {
                        Outcome::Disconnected
                    } else {
                        Outcome::Dead
                    });
                    return (!sent).then_some(EndReason::Cancelled);
                }
                if self.quitting.is_some() {
                    let _ = envelope.reply.send(Outcome::Dead);
                } else {
                    self.queue.admit(envelope);
                }
            }
            Inbox::Snapshot(reply) => {
                let _ = reply.send(self.snapshot());
            }
            Inbox::Quit { timeout, reply } => {
                if !self.begin_quit(timeout, reply).await {
                    return Some(EndReason::Cancelled);
                }
            }
        }
        None
    }

    /// Write what the queue lets through. `Some` when a write failed.
    async fn pump(&mut self) -> Option<EndReason> {
        if self.quitting.is_some() {
            return None;
        }
        while let Some(envelope) = self.queue.take_next() {
            let Envelope {
                line,
                origin,
                generation,
                reply,
            } = envelope;
            if generation != self.generation {
                let _ = reply.send(Outcome::Disconnected);
                continue;
            }
            if let Err(reason) = self.write_line(&line).await {
                let _ = reply.send(Outcome::Disconnected);
                return Some(reason);
            }
            if origin == Origin::Player {
                self.attended = true;
            }
            let _ = self.events.send(Event::Sent { line, origin });
            self.queue.open_window(reply);
        }
        None
    }

    /// Write one line, as one write, within the deadline.
    async fn write_line(&mut self, line: &str) -> Result<(), EndReason> {
        let mut message = Vec::with_capacity(line.len() + 1);
        message.extend_from_slice(line.as_bytes());
        message.push(b'\n');
        // Anything the player sends answers the game's idle warning.
        self.state.answer_idle_warning();
        let wrote = tokio::select! {
            biased;
            () = self.cancel.cancelled() => return Err(EndReason::Cancelled),
            wrote = tokio::time::timeout(WRITE_DEADLINE, self.source.write_all(&message)) => wrote,
        };
        match wrote {
            Ok(Ok(())) => {
                self.recorder.outbound(&message);
                self.log_wire(false, &message);
                if let Some(feed) = &mut self.player_log {
                    feed.command(&String::from_utf8_lossy(&message));
                }
                Ok(())
            }
            Ok(Err(_)) | Err(_) => Err(EndReason::WriteFailed),
        }
    }

    /// Send `quit` and wait for the game to close, until `timeout`. `false`
    /// when it could not be sent.
    async fn begin_quit(&mut self, timeout: Duration, reply: oneshot::Sender<Farewell>) -> bool {
        if let Some(pending) = self.quitting.as_mut() {
            pending.replies.push(reply);
            return true;
        }
        if self.write_line("quit").await.is_err() {
            self.log("quit: could not send, the connection is gone");
            let _ = reply.send(Farewell::Unsent);
            return false;
        }
        let _ = self.events.send(Event::Sent {
            line: "quit".to_owned(),
            origin: Origin::Player,
        });
        self.queue.answer_all(&Outcome::Dead);
        self.quitting = Some(Quitting {
            deadline: tokio::time::Instant::now() + timeout,
            replies: vec![reply],
        });
        true
    }

    /// Tell every quit waiter how it ended. `true` when a quit was under way.
    fn finish_quit(&mut self, farewell: Farewell) -> bool {
        let Some(pending) = self.quitting.as_mut() else {
            return false;
        };
        for reply in std::mem::take(&mut pending.replies) {
            let _ = reply.send(farewell);
        }
        true
    }

    fn quit_deadline(&self) -> tokio::time::Instant {
        self.quitting.as_ref().map_or_else(
            || tokio::time::Instant::now() + Duration::from_hours(1),
            |pending| pending.deadline,
        )
    }

    /// Close the connection and answer every waiter.
    async fn shutdown(&mut self, reason: EndReason) {
        self.finish_quit(Farewell::Unsent);
        let _ = self.source.shutdown().await;
        let outcome = if reason.warrants_reconnect() {
            self.on_disconnect.clone()
        } else {
            Outcome::Dead
        };
        self.queue.answer_all(&outcome);
        // A loss a supervisor will reconnect is not the end of the session.
        if !(reason.warrants_reconnect() && self.on_disconnect == Outcome::Disconnected) {
            self.transition(State::Closed);
        }
        if let Some(sink) = self.sink.as_mut() {
            let _ = sink.flush();
        }
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            state: self.state.clone(),
            lifecycle: self.lifecycle,
            generation: self.generation,
        }
    }

    fn transition(&mut self, next: State) {
        self.lifecycle = next;
        self.log(&format!("lifecycle {next:?}"));
        let _ = self.events.send(Event::StateChanged(next));
    }

    fn log(&mut self, line: &str) {
        if let Some(sink) = self.sink.as_mut() {
            let _ = sink.event(line);
        }
    }

    fn log_wire(&mut self, inbound: bool, bytes: &[u8]) {
        if let Some(sink) = self.sink.as_mut() {
            let _ = sink.wire(inbound, bytes);
        }
    }
}

/// Whether a typed line asks the game to end the session: `quit`, `exit`,
/// or their shortest forms.
pub(crate) fn is_exit_intent(line: &str) -> bool {
    let word = line.trim();
    ["quit", "qui", "exit", "exi"]
        .iter()
        .any(|exit| word.eq_ignore_ascii_case(exit))
}

/// A session over one connection, with no reconnect: for a replay, a
/// recording, a test.
#[derive(Debug)]
pub struct Session<S: ByteSource> {
    actor: SessionActor<S>,
    handle: SessionHandle,
}

impl<S: ByteSource> Session<S> {
    /// A session over `source`.
    #[must_use]
    pub fn new(source: S) -> Self {
        let (commands, inbox) = mpsc::channel(COMMAND_CHANNEL_BOUND);
        let (events, _) = broadcast::channel(EVENT_CHANNEL_BOUND);
        let generation = GenerationCell::default();
        let handle = SessionHandle::new(commands, events.clone(), generation.clone());
        let mut actor = SessionActor::supervised(
            source,
            GameState::default(),
            inbox,
            events,
            Recorder::new(),
            None,
            CancellationToken::new(),
            generation.get(),
        );
        // Nothing reconnects it: a loss ends it.
        actor.on_disconnect = Outcome::Dead;
        Self { actor, handle }
    }

    /// Record to `sink` as well.
    #[must_use]
    pub fn with_sink(mut self, sink: SessionSink) -> Self {
        self.actor.sink = Some(sink);
        self
    }

    /// Write what the player reads to `log`, as `capture` wants.
    #[must_use]
    pub fn with_player_log(
        mut self,
        log: crate::PlayerLog,
        capture: &crate::player_log::Capture,
    ) -> Self {
        self.handle.keep_log(log.clone());
        self.actor = self.actor.with_player_log(Some(log), capture);
        self
    }

    /// Give the game state its crit tables, for the combat-line parser.
    #[must_use]
    pub fn with_crit_tables(
        mut self,
        tables: std::sync::Arc<hydra_model::crit::CritTables>,
    ) -> Self {
        self.actor.state.combat_mut().set_crit_tables(tables);
        self
    }

    /// A handle on it.
    #[must_use]
    pub fn handle(&self) -> SessionHandle {
        self.handle.clone()
    }

    /// The token that stops it.
    #[must_use]
    pub fn cancel_token(&self) -> CancellationToken {
        self.actor.cancel.clone()
    }

    /// Run until the connection ends.
    pub async fn run(self) -> SessionEnd {
        self.actor.run().await
    }
}
