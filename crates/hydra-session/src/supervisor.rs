//! [`SupervisedSession`]: a session that outlives its connections.
//!
//! A [`Session`](crate::Session) is one connection. This opens connections,
//! runs one actor over each, and decides whether to open another. Between
//! two, in order:
//!
//! 1. the game state forgets what the new connection has not told it
//!    ([`GameState::invalidate_for_reconnect`]);
//! 2. the generation advances, so a command meant for the old connection is
//!    not sent on the new one;
//! 3. [`State::Reconnecting`] is published;
//! 4. it waits one rung of the backoff ladder ([`backoff`]), answering its
//!    handles meanwhile;
//! 5. it asks the connector for a new connection.
//!
//! What stops it: a quit or a cancel; a connect error that cannot succeed by
//! trying again ([`Retryability::Fatal`]); and [`MAX_UNATTENDED_LOSSES`]
//! drops in a row with nobody using the session -- an idle character is not
//! logged back in forever.

use std::future::Future;
use std::time::Duration;

use hydra_model::GameState;
use hydra_net::{ByteSource, Recorder, SessionSink};
use tokio::sync::{broadcast, mpsc};
use tokio_util::sync::CancellationToken;

use crate::actor::SessionActor;
use crate::command::{COMMAND_CHANNEL_BOUND, Farewell, Inbox, Outcome, SessionHandle, Snapshot};
use crate::event::{EVENT_CHANNEL_BOUND, Event};
use crate::lifecycle::{Generation, GenerationCell, State};

/// The backoff ladder, in seconds: climbs, then holds at the last rung.
const BACKOFF_SECONDS: &[u64] = &[1, 2, 5, 10, 30];

/// A connection that lasted this long, and carried bytes, worked: the ladder
/// starts over after it.
pub const STABLE_CONNECTION: Duration = Duration::from_secs(30);

/// Drops in a row with no command sent before the session stops.
pub const MAX_UNATTENDED_LOSSES: u32 = 2;

/// A connection that lasted this long counts as attended even with no
/// command sent, unless the game warned it was idle.
pub const LONG_LIVED: Duration = Duration::from_mins(5);

/// Whether trying again can help.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Retryability {
    /// It might work next time: a network fault, a server hiccup.
    #[default]
    Transient,
    /// It will not: a refused password, an unknown character.
    Fatal,
}

/// Why a connection could not be opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectError {
    /// Which step failed.
    pub stage: &'static str,
    /// What it said.
    pub detail: String,
    /// Whether to try again.
    pub retryability: Retryability,
}

impl ConnectError {
    /// A failure worth retrying.
    #[must_use]
    pub fn transient(stage: &'static str, detail: impl Into<String>) -> Self {
        Self {
            stage,
            detail: detail.into(),
            retryability: Retryability::Transient,
        }
    }

    /// A failure retrying cannot fix.
    #[must_use]
    pub fn fatal(stage: &'static str, detail: impl Into<String>) -> Self {
        Self {
            stage,
            detail: detail.into(),
            retryability: Retryability::Fatal,
        }
    }
}

impl std::fmt::Display for ConnectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.stage, self.detail)
    }
}

impl std::error::Error for ConnectError {}

/// What opens a connection: a live login, or a test's stand-in.
pub trait Connector: Send {
    /// The connection it opens.
    type Source: ByteSource;

    /// Open one.
    fn connect(&mut self) -> impl Future<Output = Result<Self::Source, ConnectError>> + Send;

    /// Secrets learned while connecting (a launch key), for the session log
    /// to redact.
    fn take_secrets(&mut self) -> Vec<String> {
        Vec::new()
    }
}

/// The delay before try `attempt` (from 0), spread by `jitter` (0 to 1) over
/// 20% either way, so sessions dropped together do not log in together.
#[must_use]
pub fn backoff(attempt: u32, jitter: f64) -> Duration {
    let index = usize::try_from(attempt)
        .unwrap_or(usize::MAX)
        .min(BACKOFF_SECONDS.len() - 1);
    let base = BACKOFF_SECONDS[index].saturating_mul(1000);
    let scale = 0.8 + jitter.clamp(0.0, 1.0) * 0.4;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "base is at most 30,000 and scale at most 1.2: exact in f64, \
                  and the product is a small positive whole number of ms"
    )]
    Duration::from_millis((base as f64 * scale) as u64)
}

/// A jitter from the clock's sub-second digits.
fn jitter() -> f64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.subsec_nanos());
    f64::from((nanos / 1_000) % 1000) / 999.0
}

/// Why a supervised session stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoppedBecause {
    /// Asked to: a quit or a cancel.
    Cancelled,
    /// A connection could not be opened, and trying again cannot help.
    Fatal(ConnectError),
    /// It kept dropping with nobody using it.
    Unattended,
}

/// What is left when a supervised session stops.
#[derive(Debug)]
pub struct SupervisedEnd {
    /// Why it stopped.
    pub stopped_because: StoppedBecause,
    /// The game state.
    pub state: GameState,
    /// Everything read and written, across every connection.
    pub recorder: Recorder,
}

/// A session that reconnects.
#[derive(Debug)]
pub struct SupervisedSession<C: Connector> {
    connector: C,
    state: GameState,
    recorder: Recorder,
    sink: Option<SessionSink>,
    /// The player log, and what it captures: each connection feeds it.
    player_log: Option<(crate::PlayerLog, crate::player_log::Capture)>,
    /// What sorts the lines the player log writes.
    stream_rules: crate::stream_rules::StreamRules,
    shots: Option<(crate::shots::Shots, String)>,
    /// The data folder the character's learning is kept in.
    store: Option<std::path::PathBuf>,
    /// Whether a connection has read the stored facts: once a session.
    facts_read: bool,
    commands: mpsc::Receiver<Inbox>,
    events: broadcast::Sender<Event>,
    generation: GenerationCell,
    lifecycle: State,
    cancel: CancellationToken,
    handle: SessionHandle,
}

impl<C: Connector> SupervisedSession<C> {
    /// A session that opens its connections with `connector`.
    #[must_use]
    pub fn new(connector: C) -> Self {
        let (tx, commands) = mpsc::channel(COMMAND_CHANNEL_BOUND);
        let (events, _) = broadcast::channel(EVENT_CHANNEL_BOUND);
        let generation = GenerationCell::default();
        let handle = SessionHandle::new(tx, events.clone(), generation.clone());
        Self {
            connector,
            state: GameState::default(),
            recorder: Recorder::new(),
            sink: None,
            player_log: None,
            stream_rules: crate::stream_rules::StreamRules::default(),
            shots: None,
            store: None,
            facts_read: false,
            commands,
            events,
            generation,
            lifecycle: State::Connecting,
            cancel: CancellationToken::new(),
            handle,
        }
    }

    /// Record to `sink` as well, across every connection.
    #[must_use]
    pub fn with_sink(mut self, sink: SessionSink) -> Self {
        self.sink = Some(sink);
        self
    }

    /// Write what the player reads to `log`, as `capture` wants, across
    /// every connection.
    #[must_use]
    pub fn with_player_log(
        mut self,
        log: crate::PlayerLog,
        capture: crate::player_log::Capture,
    ) -> Self {
        self.handle.keep_log(log.clone(), &capture);
        self.player_log = Some((log, capture));
        self
    }

    /// Sort the lines the player log writes by `rules`, set as they change
    /// ([`crate::stream_rules`]), across every connection.
    #[must_use]
    pub fn with_stream_rules(mut self, rules: crate::stream_rules::StreamRules) -> Self {
        self.stream_rules = rules;
        self
    }

    /// Keep what the character learns in `dir`, the data folder, across
    /// every connection: its facts and the learned menu dictionary.
    #[must_use]
    pub fn with_store(mut self, dir: std::path::PathBuf) -> Self {
        self.store = Some(dir);
        self
    }

    /// Its player log, when it has one: for a reader to flush before it
    /// reads.
    #[must_use]
    pub fn player_log(&self) -> Option<crate::PlayerLog> {
        self.player_log.as_ref().map(|(log, _)| log.clone())
    }

    /// Share this character's shots from hiding with Hydra's others, by its
    /// `name`.
    #[must_use]
    pub fn with_shots(mut self, shots: crate::shots::Shots, name: &str) -> Self {
        self.shots = Some((shots, name.to_owned()));
        self
    }

    /// Give the game state its crit tables, for the combat-line parser.
    #[must_use]
    pub fn with_crit_tables(
        mut self,
        tables: std::sync::Arc<hydra_model::crit::CritTables>,
    ) -> Self {
        self.state.combat_mut().set_crit_tables(tables);
        self
    }

    /// A handle on it.
    #[must_use]
    pub fn handle(&self) -> SessionHandle {
        self.handle.clone()
    }

    /// The token that stops it, connection and all, without a quit.
    #[must_use]
    pub fn cancel_token(&self) -> CancellationToken {
        self.cancel.clone()
    }

    /// Run until it stops.
    pub async fn run(mut self) -> SupervisedEnd {
        // However this ends, the player's Lich is let go with it, and what
        // the binary installed on the handle.
        let _closes = crate::lich::Closes(self.handle.lich.clone());
        let _lets_go = crate::command::LetsGo(self.handle.clone());
        let mut attempt = 0u32;
        let mut unattended = 0u32;
        let stopped_because = loop {
            let connected = self.connect_answering().await;
            let Some(connected) = connected else {
                break StoppedBecause::Cancelled;
            };
            for secret in self.connector.take_secrets() {
                if let Some(sink) = self.sink.as_mut() {
                    sink.redact_key(&secret);
                }
                if let Some((log, _)) = &self.player_log {
                    log.redact(&secret, "[KEY]");
                }
            }
            let source = match connected {
                Ok(source) => source,
                Err(error) => {
                    self.log(&format!("connect failed: {error}"));
                    if error.retryability == Retryability::Fatal {
                        break StoppedBecause::Fatal(error);
                    }
                    if !self
                        .wait_before_retry(&mut attempt, &error.to_string())
                        .await
                    {
                        break StoppedBecause::Cancelled;
                    }
                    continue;
                }
            };

            let received_before = self.recorder.inbound_count();
            let actor = SessionActor::supervised(
                source,
                std::mem::take(&mut self.state),
                self.take_commands(),
                self.events.clone(),
                std::mem::take(&mut self.recorder),
                self.sink.take(),
                self.cancel.child_token(),
                self.generation.get(),
            )
            .with_player_log(
                self.player_log.as_ref().map(|(log, _)| log.clone()),
                &self
                    .player_log
                    .as_ref()
                    .map(|(_, capture)| capture.clone())
                    .unwrap_or_default(),
            )
            .with_stream_rules(self.stream_rules.clone())
            .with_store(self.store.clone(), self.facts_read)
            .with_lich(self.handle.lich.clone())
            .with_shots(self.shots.clone());
            let connected_at = tokio::time::Instant::now();
            let end = Box::pin(actor.run()).await;
            self.commands = end.commands;
            self.recorder = end.recorder;
            self.sink = end.sink;
            self.state = end.state;
            self.lifecycle = end.lifecycle;
            self.facts_read = end.facts_read;
            if !end.reason.warrants_reconnect() || self.cancel.is_cancelled() {
                break StoppedBecause::Cancelled;
            }

            // A connection that lasted and carried bytes worked: the ladder
            // starts over.
            let lived = connected_at.elapsed();
            if self.recorder.inbound_count() > received_before && lived >= STABLE_CONNECTION {
                attempt = 0;
            }
            let long_lived = lived >= LONG_LIVED && !self.state.idle_warned();
            if end.attended || long_lived {
                unattended = 0;
            } else {
                unattended += 1;
                // The game said it was idle before it dropped it: once is
                // enough.
                let allowed = if self.state.idle_warned() {
                    1
                } else {
                    MAX_UNATTENDED_LOSSES
                };
                if unattended >= allowed {
                    self.log(&format!(
                        "no command sent across {unattended} connection(s); not reconnecting"
                    ));
                    break StoppedBecause::Unattended;
                }
            }

            self.state.invalidate_for_reconnect();
            self.generation.advance();
            if !self
                .wait_before_retry(&mut attempt, &format!("{:?}", end.reason))
                .await
            {
                break StoppedBecause::Cancelled;
            }
        };
        self.finish(stopped_because)
    }

    /// Between connections the receiver lives here; an actor borrows it.
    /// Connect, answering handles meanwhile, as between tries: a login can
    /// take a while, and a quit must not wait for it. `None` when it was told
    /// to stop instead.
    async fn connect_answering(&mut self) -> Option<Result<C::Source, ConnectError>> {
        let connecting = self.connector.connect();
        tokio::pin!(connecting);
        let mut asking = true;
        loop {
            tokio::select! {
                biased;
                () = self.cancel.cancelled() => return None,
                connected = &mut connecting => return Some(connected),
                message = self.commands.recv(), if asking => match message {
                    Some(message) => {
                        let snapshot =
                            || Self::snapshot_of(&self.state, self.lifecycle, self.generation.get());
                        if answer_between(message, &snapshot, &self.events, &mut self.sink) {
                            return None;
                        }
                    }
                    // Every handle is gone; nothing more will be asked.
                    None => asking = false,
                },
            }
        }
    }

    fn take_commands(&mut self) -> mpsc::Receiver<Inbox> {
        let (_, empty) = mpsc::channel(1);
        std::mem::replace(&mut self.commands, empty)
    }

    /// Publish `Reconnecting`, then wait one rung, answering handles meanwhile.
    /// `false` when it was told to stop instead.
    async fn wait_before_retry(&mut self, attempt: &mut u32, detail: &str) -> bool {
        self.transition(State::Reconnecting);
        let delay = backoff(*attempt, jitter());
        *attempt = attempt.saturating_add(1);
        self.log(&format!(
            "reconnecting in {}ms (attempt {attempt})",
            delay.as_millis()
        ));
        let _ = self.events.send(Event::ConnectFailed {
            attempt: *attempt,
            delay,
            detail: detail.to_owned(),
        });
        if let Some((log, _)) = &self.player_log {
            log.notice(&format!(
                "The connection is down ({detail}); trying again in {:.1}s.",
                delay.as_secs_f64()
            ));
        }
        let until = tokio::time::Instant::now() + delay;
        loop {
            tokio::select! {
                biased;
                () = self.cancel.cancelled() => return false,
                () = tokio::time::sleep_until(until) => return true,
                message = self.commands.recv() => match message {
                    // Every handle is gone; nothing more will be asked.
                    None => return true,
                    Some(message) => {
                        let snapshot =
                            || Self::snapshot_of(&self.state, self.lifecycle, self.generation.get());
                        if answer_between(message, &snapshot, &self.events, &mut self.sink) {
                            return false;
                        }
                    }
                },
            }
        }
    }

    /// What a handle joining now is handed: taken from the fields, so it
    /// can be made while another field is borrowed.
    fn snapshot_of(state: &GameState, lifecycle: State, generation: Generation) -> Snapshot {
        Snapshot {
            state: state.clone(),
            lifecycle,
            generation,
        }
    }

    fn finish(mut self, stopped_because: StoppedBecause) -> SupervisedEnd {
        // The session is over, whatever ended it, and the player's Lich's
        // copy of the stream with it: the Lich behind it is stopped.
        crate::lich::lock(&self.handle.lich).close();
        self.transition(State::Closed);
        self.log(&format!("session stopped: {stopped_because:?}"));
        if let Some((log, _)) = &self.player_log {
            log.notice("The session has ended.");
            // Its writer ends now, not when the last clone held somewhere
            // goes: Hydra waits for it before it exits.
            log.close();
        }
        // The recording finished on a thread of its own: a stalled disk holds
        // it, not the threads the other characters play on. Counted until it
        // has, so Hydra waits for it before it exits.
        if let Some(sink) = self.sink.take() {
            close_recording(sink);
        }
        SupervisedEnd {
            stopped_because,
            state: self.state,
            recorder: self.recorder,
        }
    }

    fn transition(&mut self, next: State) {
        if self.lifecycle != next {
            self.lifecycle = next;
            self.log(&format!("lifecycle {next:?}"));
            let _ = self.events.send(Event::StateChanged(next));
        }
    }

    fn log(&mut self, line: &str) {
        if let Some(sink) = self.sink.as_mut() {
            let _ = sink.event(line);
        }
    }
}

/// A recording finished on a thread of its own: a stalled disk holds it,
/// not the threads the other characters play on. Counted until it has, so
/// Hydra waits for it before it exits.
pub(crate) fn close_recording(sink: SessionSink) {
    let live = hydra_net::behind::Live::new();
    let _ = std::thread::Builder::new()
        .name("hydra-recording".to_owned())
        .spawn(move || {
            let _live = live;
            drop(sink);
        });
}

/// `recording` recording to `sink` from now, or, with none, stopped and
/// put on disk. A recording already going keeps its own file, and `sink`
/// is closed unused. Where the wire goes or went.
pub(crate) fn record_to(
    recording: &mut Option<SessionSink>,
    sink: Option<SessionSink>,
) -> Option<std::path::PathBuf> {
    if let Some(sink) = sink {
        if recording.is_some() {
            close_recording(sink);
        } else {
            *recording = Some(sink);
        }
        return recording
            .as_ref()
            .map(|sink| sink.bytes_path().to_path_buf());
    }
    let mut stopped = recording.take()?;
    let _ = stopped.hand_over();
    let path = stopped.bytes_path().to_path_buf();
    close_recording(stopped);
    Some(path)
}

/// Answer `message` while there is no connection: a command is told so, a
/// line of Lich's is not written, what is known is given, and a quit is
/// unsent. A recording started or stopped is kept in `recording` for the
/// next connection. `true` when it was a quit, and the session is to stop.
fn answer_between(
    message: Inbox,
    snapshot: &dyn Fn() -> Snapshot,
    events: &broadcast::Sender<Event>,
    recording: &mut Option<SessionSink>,
) -> bool {
    match message {
        Inbox::Command(envelope) => {
            let _ = envelope.reply.send(Outcome::Disconnected);
        }
        // Lich's line: no connection to write it on.
        Inbox::Now { reply, .. } => {
            let _ = reply.send(crate::command::Written::No);
        }
        Inbox::Snapshot(reply) => {
            let _ = reply.send(snapshot());
        }
        // No connection, so nothing is being recorded.
        Inbox::SaveRecording(reply) => {
            let _ = reply.send(None);
        }
        Inbox::Record { sink, reply } => {
            let _ = reply.send(record_to(recording, sink.map(|sink| *sink)));
        }
        Inbox::Join(reply) => {
            let _ = reply.send((snapshot(), events.subscribe()));
        }
        // Nothing waits between connections: each is told so.
        Inbox::Clear(reply) => {
            let _ = reply.send(0);
        }
        // Nothing to send `quit` on: the session just stops.
        Inbox::Quit { reply, .. } => {
            let _ = reply.send(Farewell::Unsent);
            return true;
        }
        // No state to fold them into until the next connection, which the
        // game fills afresh.
        Inbox::Frames(_) => {}
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ladder_climbs_then_holds() {
        let seconds = |attempt| backoff(attempt, 0.5).as_secs_f64();
        for (attempt, want) in [
            (0, 1.0),
            (1, 2.0),
            (2, 5.0),
            (3, 10.0),
            (4, 30.0),
            (99, 30.0),
        ] {
            assert!((seconds(attempt) - want).abs() < f64::EPSILON, "{attempt}");
        }
    }

    #[test]
    fn jitter_spans_twenty_percent_each_way_and_is_clamped() {
        assert_eq!(backoff(4, 0.0), Duration::from_secs(24));
        assert_eq!(backoff(4, 1.0), Duration::from_secs(36));
        assert_eq!(backoff(0, -5.0), backoff(0, 0.0));
        assert_eq!(backoff(0, 5.0), backoff(0, 1.0));
    }

    #[test]
    fn the_jitter_varies_and_stays_in_range() {
        let samples: std::collections::BTreeSet<u64> =
            (0..20_000).map(|_| jitter().to_bits()).collect();
        assert!(samples.len() > 100);
        assert!((0..1000).all(|_| (0.0..=1.0).contains(&jitter())));
    }
}
