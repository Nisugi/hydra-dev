//! The session actor: one character's connection, parser and game state.
//!
//! One actor is one connection. It reads what the game sends, folds it into
//! the game state, and publishes it; it writes what the queue lets through;
//! and it answers its handles. [`SessionActor::run`] consumes the actor, so a
//! reconnect is a new actor over a new connection, with the durable parts --
//! the game state, the recorder, the log, the command channel -- carried
//! across by the supervisor.
//!
//! It also keeps what the character learns: its facts
//! ([`crate::character_store`]) and the learned menu dictionary
//! ([`crate::menu_store`]), read when the game names the character and
//! written off its task (`saves.rs`).

use std::time::Duration;

use hydra_model::GameState;
use hydra_net::{ByteSource, Recorder, SessionSink};
use hydra_protocol::{Frame, Parser};
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use crate::character_store::Persistence;
use crate::command::{
    COMMAND_CHANNEL_BOUND, Envelope, Farewell, Hush, Inbox, Origin, Outcome, SessionHandle,
    Snapshot, Written,
};
use crate::event::{EVENT_CHANNEL_BOUND, Event};
use crate::lifecycle::{Generation, GenerationCell, State};
use crate::queue::CommandQueue;
use crate::saves::Saves;

/// How long a read waits before the loop looks at everything else again.
const READ_DEADLINE: Duration = Duration::from_millis(500);
/// How long a write may take before the connection is given up on.
const WRITE_DEADLINE: Duration = Duration::from_secs(5);
/// How much one read takes.
const READ_BUF: usize = 8 * 1024;
/// How often the recording is handed to its files' threads while the session
/// runs, so a Hydra killed loses at most this much of it. Minutes, not
/// seconds: a spinning disk is not woken for every character every few
/// seconds. `.savelogs` hands it over at once.
pub const SAVE_EVERY: Duration = Duration::from_mins(5);
/// How long a `quit` typed as a command waits for the game to close.
const QUIT_EOF_DEADLINE: Duration = Duration::from_secs(10);
/// How long the player's Lich, handed a quit, has to stop its scripts,
/// save, and pass the quit on to the game before it is sent here: as long
/// as Lich gives its own shutdown before it forces itself out.
pub const LICH_QUIT: Duration = Duration::from_mins(1);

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
    /// Whether the stored facts have been read: once a session, not once a
    /// connection.
    pub(crate) facts_read: bool,
}

/// A quit under way: the replies waiting for the game to close.
#[derive(Debug)]
struct Quitting {
    deadline: tokio::time::Instant,
    replies: Vec<oneshot::Sender<Farewell>>,
}

/// A quit handed to the player's Lich, not yet passed on to the game: the
/// replies waiting, how long the game is given once it is, and when it is
/// sent here instead.
#[derive(Debug)]
struct LichQuitting {
    deadline: tokio::time::Instant,
    timeout: Duration,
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
    /// A quit the player's Lich was handed and has yet to pass on.
    lich_quitting: Option<LichQuitting>,
    attended: bool,
    /// What a waiter is told when the connection is lost: `Disconnected` when
    /// a supervisor will reconnect, `Dead` when nothing will.
    on_disconnect: Outcome,
    /// This connection's feed into the player log, if the session has one.
    /// Each chunk's lines, sorted by the stream rules for the windows and
    /// written to the player log when there is one.
    feed: crate::player_log::Feed,
    /// What is kept of the character, and when. Boxed: the actor's future
    /// is near clippy's `large_futures` limit.
    persistence: Box<Persistence>,
    /// The writes made off this task.
    saves: Saves,
    /// The player's Lich, the session's and not this connection's
    /// (`crate::lich`).
    lich: crate::lich::Shared,
    /// The characters' shots from hiding, and this one's name among them.
    shots: Option<(crate::shots::Shots, String)>,
    /// A question asked quietly, while its answer is kept out of the story.
    quiet: Option<Hushed>,
}

/// A question asked quietly, its answer under way.
#[derive(Debug)]
struct Hushed {
    /// When it was asked.
    since: std::time::Instant,
    /// The main window has had a line of its answer.
    heard: bool,
    /// Text its answer's first line holds, while that line has not come:
    /// nothing is left out of the story until it does.
    start: Option<String>,
    /// While `start` waits, the main window's line under way: its text so
    /// far, and its runs, held until it ends.
    line: String,
    held: Vec<Frame>,
}

/// How long a quiet question's answer may take before any prompt ends it.
const QUIET_MOST: Duration = Duration::from_secs(3);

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
            lich_quitting: None,
            attended: false,
            on_disconnect: Outcome::Disconnected,
            feed: crate::player_log::Feed::new(
                None,
                crate::player_log::Capture::default(),
                crate::stream_rules::StreamRules::default(),
            ),
            persistence: Box::default(),
            saves: Saves::default(),
            lich: crate::lich::Shared::default(),
            shots: None,
            quiet: None,
        }
    }

    /// Share this character's shots from hiding with Hydra's others.
    #[must_use]
    pub(crate) fn with_shots(mut self, shots: Option<(crate::shots::Shots, String)>) -> Self {
        self.shots = shots;
        self
    }

    /// Note a shot `line` sends while hidden, for the others to name it by.
    fn note_shot(&self, line: &str) {
        let Some((shots, name)) = &self.shots else {
            return;
        };
        if !self.state.status.get("hidden") {
            return;
        }
        if let (Some(target), Some(room), Some(at)) = (
            crate::shots::fired_at(line),
            &self.state.room.id,
            self.state.game_time_now(),
        ) {
            shots.sent(name, target, room, at);
        }
    }

    /// Name the character behind a shot from hiding `brief` tells of, when
    /// it was one of Hydra's.
    fn name_shooter(&self, brief: &mut crate::brief::Brief) {
        let Some((shots, name)) = &self.shots else {
            return;
        };
        let shooter = match (
            brief.unnamed_shot_at(),
            &self.state.room.id,
            self.state.game_time_now(),
        ) {
            (Some(target), Some(room), Some(at)) => shots.shooter(name, target, room, at),
            _ => None,
        };
        if let Some(shooter) = shooter {
            brief.name_shooter(&shooter);
        }
    }

    /// Copy the game's bytes to the player's Lich in `slot`, the session's.
    #[must_use]
    pub(crate) fn with_lich(mut self, slot: crate::lich::Shared) -> Self {
        self.lich = slot;
        self
    }

    /// Keep what the character learns in `dir`; `facts_read` when this
    /// session has already read them on an earlier connection.
    #[must_use]
    pub(crate) fn with_store(mut self, dir: Option<std::path::PathBuf>, facts_read: bool) -> Self {
        self.persistence.dir = dir;
        self.persistence.loaded = facts_read;
        self
    }

    /// Feed `log` this connection's lines, what is sent, and the combat
    /// class of each chunk, as `capture` wants, each line sorted by the
    /// stream rules.
    #[must_use]
    pub(crate) fn with_player_log(
        mut self,
        log: Option<crate::PlayerLog>,
        capture: &crate::player_log::Capture,
    ) -> Self {
        self.feed.write_to(log, capture.clone());
        self
    }

    /// Sort the lines the player log writes by `rules`.
    #[must_use]
    pub(crate) fn with_stream_rules(mut self, rules: crate::stream_rules::StreamRules) -> Self {
        self.feed.set_rules(rules);
        self
    }

    /// Run until the connection ends.
    pub async fn run(mut self) -> SessionEnd {
        self.transition(State::Syncing);
        let mut buf = vec![0u8; READ_BUF];
        let mut senders_gone = false;
        // From one interval out: an interval's first tick is at once.
        let mut save =
            tokio::time::interval_at(tokio::time::Instant::now() + SAVE_EVERY, SAVE_EVERY);
        save.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let reason = loop {
            if let Some(failed) = self.pump().await {
                break failed;
            }
            self.begin_lich();
            // A quit handed to Lich, which has since let go of what is
            // typed -- detached, or died -- is sent here, not waited on.
            let lich_let_go =
                self.lich_quitting.is_some() && !crate::lich::lock(&self.lich).takes_typing();
            if lich_let_go && let Some(handed) = self.lich_quitting.take() {
                self.log("quit: Lich let go before passing it on; sent here");
                if !self.quit_with(handed.timeout, handed.replies).await {
                    break EndReason::Cancelled;
                }
            }
            tokio::select! {
                biased;
                () = self.cancel.cancelled() => {
                    self.finish_quit(Farewell::TimedOut);
                    break EndReason::Cancelled;
                }
                () = tokio::time::sleep_until(self.save_deadline()), if self.persistence.deadline.is_some() => {
                    self.save_character();
                }
                _ = save.tick(), if self.sink.is_some() => {
                    self.save_recording();
                }
                () = tokio::time::sleep_until(self.quit_deadline()), if self.quitting.is_some() => {
                    self.log("quit: the game did not close in time");
                    self.finish_quit(Farewell::TimedOut);
                    break EndReason::Cancelled;
                }
                () = tokio::time::sleep_until(self.lich_quit_deadline()), if self.lich_quitting.is_some() => {
                    self.log("quit: Lich did not pass it on in time; sent here");
                    if let Some(handed) = self.lich_quitting.take()
                        && !self.quit_with(handed.timeout, handed.replies).await
                    {
                        break EndReason::Cancelled;
                    }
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
                        Ok(Ok(0)) => {
                            self.finish_reading();
                            break self.closed(EndReason::PeerClosed);
                        }
                        Ok(Err(_)) => {
                            self.finish_reading();
                            break self.closed(EndReason::ReadFailed);
                        }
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
            facts_read: self.persistence.loaded,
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
    /// the state, and publish it. Counted as the game text's memory.
    fn ingest(&mut self, bytes: &[u8]) {
        hydra_mem::part(hydra_mem::Part::GameText, || self.read_in(bytes));
    }

    /// [`Self::ingest`]'s work.
    fn read_in(&mut self, bytes: &[u8]) {
        let _ = self.events.send(Event::Clock(std::time::Instant::now()));
        self.recorder.inbound(bytes);
        crate::lich::lock(&self.lich).wire(bytes);
        self.log_wire(true, bytes);
        for frame in self.parser.push_bytes(bytes) {
            self.take_frame(frame);
        }
    }

    /// The connection is over: a last line the game sent with no newline
    /// after it is read as the rest were.
    fn finish_reading(&mut self) {
        for frame in self.parser.finish() {
            self.take_frame(frame);
        }
    }

    /// A frame published, unless a quiet answer waiting for its first line
    /// holds the main window's line it is part of: a line's runs split at
    /// every link, so the line is weighed whole when it ends, and published
    /// then, quiet from it when it is the answer's first. A prompt lets a
    /// line still held go as it is.
    fn publish(&mut self, frame: Frame) {
        // The story writes a creature's tag beside its name; the frame, and
        // so what Lich is given, stays as the game said it.
        if let Frame::Text(text) = &frame
            && let Some(hydra_protocol::frame::Link {
                kind: hydra_protocol::frame::LinkKind::Exist { id, .. },
                ..
            }) = text.object()
            && let Some(mark) = id
                .parse()
                .ok()
                .and_then(|id| self.state.creatures().get(id))
                .and_then(hydra_model::CreatureInstance::mark)
        {
            let _ = self.events.send(Event::CreatureMark {
                exist: id.clone(),
                mark,
            });
        }
        if let Some(hushed) = self.quiet.as_mut()
            && hushed.start.is_some()
            && let Frame::Text(text) = &frame
            && text.stream.is_empty()
        {
            hushed.line.push_str(&text.content);
            let ends = text.ends_line;
            hushed.held.push(frame);
            if ends {
                let first = hushed
                    .start
                    .as_deref()
                    .is_some_and(|start| hushed.line.contains(start));
                self.release_held(first);
            }
            return;
        }
        if matches!(frame, Frame::Prompt { .. }) {
            self.release_held(false);
        }
        let _ = self.events.send(Event::Frame(Box::new(frame)));
    }

    /// The line a quiet answer held, published: quiet from it when `first`,
    /// the answer's first line.
    fn release_held(&mut self, first: bool) {
        let Some(hushed) = self.quiet.as_mut() else {
            return;
        };
        let held = std::mem::take(&mut hushed.held);
        hushed.line.clear();
        if first {
            hushed.start = None;
            let _ = self.events.send(Event::Quiet(true));
        }
        for frame in held {
            let _ = self.events.send(Event::Frame(Box::new(frame)));
        }
    }

    /// A prompt, for a quiet question's answer under way: the prompt after
    /// its answer ends it; one already on its way when the question went,
    /// before any answer, does not, unless the answer is long overdue. An
    /// answer whose first line never came hid nothing.
    fn quiet_prompted(&mut self) {
        let Some(hushed) = &self.quiet else {
            return;
        };
        let overdue = hushed.since.elapsed() >= QUIET_MOST;
        if hushed.start.is_some() {
            if overdue {
                self.quiet = None;
            }
        } else if hushed.heard || overdue {
            self.quiet = None;
            let _ = self.events.send(Event::Quiet(false));
        }
    }

    /// One frame of the game's: offered to the queue's window, logged,
    /// folded into the state, and published.
    fn take_frame(&mut self, frame: Frame) {
        {
            if self.queue.window_is_open() {
                self.queue.offer(&frame);
            }
            self.feed.frame(&frame);
            let terminator = self.state.apply(&frame);
            // The game has named the character: there is a file to read,
            // and a lookout to show its lines to.
            if matches!(frame, Frame::AppInfo { .. }) {
                self.read_stored();
                self.watch();
            }
            let taught = self.state.character.take_taught();
            self.persistence.mark(taught);
            // A `<cmdlist>` push, or its `<cmdtimestamp>`: the game
            // correcting the dictionary, kept the moment it arrives.
            if let Some(pushed) = pushed_commands(&frame) {
                self.keep_learned_commands(pushed);
            }
            let ready = self.lifecycle == State::Syncing
                && matches!(frame, Frame::EndSetup | Frame::Prompt { .. });
            let prompt = match &frame {
                Frame::Prompt { text, .. } => Some(text.clone()),
                _ => None,
            };
            let main_text = matches!(&frame, Frame::Text(text)
                if text.stream.is_empty() && !text.content.trim().is_empty());
            self.publish(frame);
            if let Some(hushed) = self.quiet.as_mut()
                && hushed.start.is_none()
                && main_text
            {
                hushed.heard = true;
            }
            if let Some(prompt) = prompt {
                let _ = self.events.send(Event::Prompt(prompt));
                self.quiet_prompted();
            }
            if terminator {
                self.queue.close_window();
                let facts = self.state.combat_mut().take_facts();
                // What the combat reader found its lines were: for the
                // stream rules, and for a frontend to colour them by.
                let marks: Vec<_> = facts
                    .iter()
                    .flat_map(|facts| facts.marks.iter().cloned())
                    .collect();
                // The chunk is classified, so its lines can be sorted and
                // written (`player_log/feed.rs`).
                let chunk = crate::player_log::feed::Chunk {
                    fighting: crate::stream_rules::fought(&facts),
                    hostile: self.state.creatures().targets().next().is_some(),
                    looted: self
                        .state
                        .loot
                        .events()
                        .iter()
                        .any(hydra_model::state::loot::LootEvent::is_search_or_skin),
                    ours: crate::stream_rules::ours(&facts),
                };
                // A spell prepared in a fight says nothing until it is cast.
                let mut brief = self
                    .feed
                    .brief(&facts)
                    .or_else(|| chunk.hostile.then(|| self.feed.brief_prep()).flatten());
                if let Some(brief) = &mut brief {
                    self.name_shooter(brief);
                    self.feed.left_over(&brief.left_over);
                }
                self.feed.close(chunk, &marks);
                // The facts whole, for a recorder.
                for facts in facts {
                    if !facts.is_empty() {
                        let _ = self.events.send(Event::Combat(crate::event::Facts(
                            std::sync::Arc::new(facts),
                        )));
                    }
                }
                if !marks.is_empty() {
                    let _ = self.events.send(Event::Marked(marks));
                }
                for event in self.state.loot.take_events() {
                    let _ = self.events.send(Event::Loot(Box::new(event)));
                }
                // Where the stream rules put the chunk's lines, for the
                // windows: after the marks, so a line marked goes to its
                // stream marked.
                let sorted = self.feed.take_sorted();
                if !sorted.is_empty() {
                    let _ = self.events.send(Event::Sorted(sorted));
                }
                // The fight told briefly, after its sorts: the story tells
                // it in its lines' place, wherever they were put.
                if let Some(brief) = brief {
                    let _ = self.events.send(Event::Brief(Box::new(brief)));
                }
                // What the lookout found new, after the stream rules' word:
                // a line they moved is found where they put it.
                let (lines, mark) = self.feed.take_noticed();
                if !lines.is_empty() {
                    let _ = self.events.send(Event::Lookout { lines, mark });
                }
                let _ = self.events.send(Event::ChunkDone);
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
            Inbox::Now {
                line,
                origin,
                quiet,
                generation,
                reply,
            } => return self.write_now(line, origin, quiet, generation, reply).await,
            Inbox::Snapshot(reply) => {
                let _ = reply.send(self.snapshot());
            }
            Inbox::SaveRecording(reply) => {
                let _ = reply.send(self.save_recording());
            }
            Inbox::Record { sink, reply } => {
                let _ = reply.send(crate::supervisor::record_to(
                    &mut self.sink,
                    sink.map(|sink| *sink),
                ));
            }
            // The frames are this actor's to publish, so a stream taken here
            // starts exactly after the snapshot.
            Inbox::Join(reply) => {
                let _ = reply.send((self.snapshot(), self.events.subscribe()));
            }
            Inbox::Clear(reply) => {
                let _ = reply.send(self.queue.clear_waiting());
            }
            Inbox::Quit { timeout, reply } => {
                if let Some(handed) = self.lich_quitting.as_mut() {
                    handed.replies.push(reply);
                    return None;
                }
                if self.quitting.is_none() && self.hand_quit_to_lich() {
                    self.lich_quitting = Some(LichQuitting {
                        deadline: tokio::time::Instant::now() + LICH_QUIT,
                        timeout,
                        replies: vec![reply],
                    });
                    return None;
                }
                if !self.begin_quit(timeout, reply).await {
                    return Some(EndReason::Cancelled);
                }
            }
            Inbox::Frames(frames) => {
                for frame in frames {
                    self.state.apply(&frame);
                    // Not the game's: a dialog these open is a script's.
                    self.state.dialogs.scripted(&frame);
                    let _ = self.events.send(Event::Frame(Box::new(frame)));
                }
            }
        }
        None
    }

    /// A Lich attached since the last turn is handed a login built from the
    /// model as it stands, before the next chunk is read, so it misses
    /// nothing and is told nothing twice: nothing, before the game has named
    /// the character, when the login itself is still to come.
    fn begin_lich(&mut self) {
        let mut slot = crate::lich::lock(&self.lich);
        if slot.waits() {
            let login = self.state.login();
            slot.begin(login.as_bytes());
            let _ = self.events.send(Event::LichBegun {
                login: !login.is_empty(),
            });
        }
    }

    /// Write a line Lich sent, at once. `Some` when the write failed.
    async fn write_now(
        &mut self,
        line: String,
        origin: Origin,
        quiet: Option<Hush>,
        generation: Generation,
        reply: oneshot::Sender<Written>,
    ) -> Option<EndReason> {
        let quiet_asked = quiet.is_some();
        // Meant for a connection that has since dropped, or after a quit.
        if generation != self.generation || self.quitting.is_some() {
            let _ = reply.send(Written::No);
            return None;
        }
        // The player's `quit`, passed on by Lich: a quit, not a loss.
        if is_exit_intent(&line) {
            let (tx, _rx) = oneshot::channel();
            let sent = self.begin_quit(QUIT_EOF_DEADLINE, tx).await;
            let _ = reply.send(if sent { Written::Yes } else { Written::No });
            return (!sent).then_some(EndReason::Cancelled);
        }
        if let Err(reason) = self.write_line(&line, origin).await {
            let _ = reply.send(Written::No);
            return Some(reason);
        }
        // Its answer is its own, never a queued command's.
        self.queue.written_at_once();
        if origin == Origin::Player {
            self.attended = true;
        }
        let _ = self.events.send(Event::Clock(std::time::Instant::now()));
        // The line written is left out either way; an answer that waits for
        // its first line shows what comes before it.
        let start = match quiet {
            Some(Hush::From(start)) => Some(start),
            Some(Hush::Written) | None => None,
        };
        let waits = start.is_some();
        if quiet_asked {
            self.quiet = Some(Hushed {
                since: std::time::Instant::now(),
                heard: false,
                start,
                line: String::new(),
                held: Vec::new(),
            });
            let _ = self.events.send(Event::Quiet(true));
        }
        let _ = self.events.send(Event::Sent { line, origin });
        if waits {
            let _ = self.events.send(Event::Quiet(false));
        }
        let _ = reply.send(Written::Yes);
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
            if let Err(reason) = self.write_line(&line, origin).await {
                let _ = reply.send(Outcome::Disconnected);
                return Some(reason);
            }
            if origin == Origin::Player {
                self.attended = true;
            }
            let _ = self.events.send(Event::Clock(std::time::Instant::now()));
            let _ = self.events.send(Event::Sent { line, origin });
            self.queue.open_window(reply);
        }
        None
    }

    /// Write one line, as one write, within the deadline: logged as
    /// `origin` sent it.
    async fn write_line(&mut self, line: &str, origin: Origin) -> Result<(), EndReason> {
        let mut message = Vec::with_capacity(line.len() + 1);
        message.extend_from_slice(line.as_bytes());
        message.push(b'\n');
        self.note_shot(line);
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
                self.feed
                    .command(&String::from_utf8_lossy(&message), origin);
                Ok(())
            }
            Ok(Err(_)) | Err(_) => Err(EndReason::WriteFailed),
        }
    }

    /// Hand `quit` to the player's Lich, as if typed for it, when one is
    /// reading what is typed: it stops its scripts, runs what each does as
    /// it ends, saves, and then passes the quit on, which ends the session
    /// as a typed quit does. Whether it took it.
    fn hand_quit_to_lich(&mut self) -> bool {
        let lich = crate::lich::lock(&self.lich);
        let handed = lich.takes_typing() && lich.hand("quit") == Some(true);
        drop(lich);
        if handed {
            self.log("quit: handed to Lich, to stop its scripts and save first");
        }
        handed
    }

    /// When a quit handed to Lich is sent here instead.
    fn lich_quit_deadline(&self) -> tokio::time::Instant {
        self.lich_quitting.as_ref().map_or_else(
            || tokio::time::Instant::now() + Duration::from_hours(1),
            |handed| handed.deadline,
        )
    }

    /// Send `quit` for every one of `replies`, waiting `timeout` for the game
    /// to close. `false` when it could not be sent.
    async fn quit_with(
        &mut self,
        timeout: Duration,
        mut replies: Vec<oneshot::Sender<Farewell>>,
    ) -> bool {
        let Some(first) = replies.pop() else {
            let (first, _) = oneshot::channel();
            return self.begin_quit(timeout, first).await;
        };
        let sent = self.begin_quit(timeout, first).await;
        match self.quitting.as_mut() {
            Some(pending) => pending.replies.extend(replies),
            None => {
                for reply in replies {
                    let _ = reply.send(Farewell::Unsent);
                }
            }
        }
        sent
    }

    /// Send `quit` and wait for the game to close, until `timeout`. `false`
    /// when it could not be sent. A quit Lich was handed and has now passed
    /// on: its waiters wait on this one.
    async fn begin_quit(&mut self, timeout: Duration, reply: oneshot::Sender<Farewell>) -> bool {
        if let Some(pending) = self.quitting.as_mut() {
            pending.replies.push(reply);
            return true;
        }
        let (timeout, mut replies) = match self.lich_quitting.take() {
            Some(handed) => (timeout.max(handed.timeout), handed.replies),
            None => (timeout, Vec::new()),
        };
        replies.push(reply);
        if self.write_line("quit", Origin::Player).await.is_err() {
            self.log("quit: could not send, the connection is gone");
            for reply in replies {
                let _ = reply.send(Farewell::Unsent);
            }
            return false;
        }
        let _ = self.events.send(Event::Sent {
            line: "quit".to_owned(),
            origin: Origin::Player,
        });
        self.queue.answer_all(&Outcome::Dead);
        self.quitting = Some(Quitting {
            deadline: tokio::time::Instant::now() + timeout,
            replies,
        });
        true
    }

    /// Tell every quit waiter how it ended. `true` when a quit was under way.
    fn finish_quit(&mut self, farewell: Farewell) -> bool {
        // A quit Lich still held ends with the connection too.
        if let Some(handed) = self.lich_quitting.take() {
            for reply in handed.replies {
                let _ = reply.send(farewell);
            }
        }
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
        // What the character learned is on disk before the connection says
        // it has ended.
        self.save_character();
        self.saves.finish().await;
        self.log_saves();
        // A loss a supervisor will reconnect is not the end of the session.
        if !(reason.warrants_reconnect() && self.on_disconnect == Outcome::Disconnected) {
            // The session is over, and the player's Lich's copy with it.
            crate::lich::lock(&self.lich).close();
            self.transition(State::Closed);
        }
        // Handed over, not waited on: the disk is the recording's threads' to
        // wait on, never this task's.
        if let Some(sink) = self.sink.as_mut() {
            let _ = sink.hand_over();
        }
    }

    /// The whole state, copied: counted as the snapshots' memory.
    fn snapshot(&self) -> Snapshot {
        hydra_mem::part(hydra_mem::Part::Snapshots, || Snapshot {
            state: self.state.clone(),
            lifecycle: self.lifecycle,
            generation: self.generation,
        })
    }

    /// Read the character's stored facts and the learned dictionary, once a
    /// session, now the game has said who the character is. Read here, on
    /// the task: once, small, and before anything could be shown from them.
    fn read_stored(&mut self) {
        if self.persistence.loaded {
            return;
        }
        let (Some(dir), Some(name), Some(instance)) = (
            self.persistence.dir.clone(),
            self.state.character.name.clone(),
            self.state.character.instance.clone(),
        ) else {
            return;
        };
        self.persistence.loaded = true;
        let said = match crate::character_store::load(&dir, &instance, &name) {
            Ok(snapshot) if snapshot.restore_into(&mut self.state.character) => {
                format!("character store: read {instance}_{name}")
            }
            Ok(_) => "character store: refused, another schema".to_owned(),
            Err(why) => format!("character store: {why}"),
        };
        self.log(&said);
        if let Err(why) = crate::menu_store::underlay(&dir, &mut self.state.learned_commands) {
            self.log(&format!("learned menu commands not read: {why}"));
        }
    }

    /// Show the connection's lines to the lookout of the character's game,
    /// kept in the data folder, now the game has said who the character is:
    /// once a connection, and only for a session that keeps a data folder.
    fn watch(&mut self) {
        if self.feed.watched() {
            return;
        }
        let (Some(dir), Some(name), Some(instance)) = (
            self.persistence.dir.as_deref(),
            self.state.character.name.as_deref(),
            self.state.character.instance.as_deref(),
        ) else {
            return;
        };
        let lookout = hydra_lookout::open(dir, instance);
        self.feed.watch(lookout, name);
        if !self.feed.learning() {
            self.feed
                .learn_into(crate::chunk_kinds::open(dir, instance));
        }
    }

    /// What one push taught, merged into the file, off the task. Only the
    /// push: the rest of the session's dictionary was read from the file
    /// when it started, and another session may have kept a newer row since.
    fn keep_learned_commands(&mut self, pushed: hydra_model::LearnedCommands) {
        let Some(dir) = self.persistence.dir.clone() else {
            return;
        };
        self.saves.queue(
            move || match crate::menu_store::merge_and_save(&dir, &pushed) {
                Ok(None) => None,
                Ok(Some(path)) => Some(format!(
                    "learned menu commands written to {}",
                    path.display()
                )),
                Err(why) => Some(format!("learned menu commands not written: {why}")),
            },
        );
        self.log_saves();
    }

    /// When the waiting groups are written: far off when none wait.
    fn save_deadline(&self) -> tokio::time::Instant {
        self.persistence
            .deadline
            .unwrap_or_else(|| tokio::time::Instant::now() + Duration::from_hours(1))
    }

    /// Write the groups taught since the last write, merged over what is
    /// stored, off the task. A failure is logged: the facts are in the model
    /// either way.
    fn save_character(&mut self) {
        let Some(dir) = self.persistence.dir.clone() else {
            // Nowhere to keep them: not held forever either.
            self.persistence.take();
            return;
        };
        if self.persistence.groups.is_empty() {
            self.persistence.deadline = None;
            return;
        }
        let (Some(name), Some(instance)) = (
            self.state.character.name.clone(),
            self.state.character.instance.clone(),
        ) else {
            // No filename yet; the marks wait for the next write.
            self.persistence.deadline = None;
            return;
        };
        let groups = self.persistence.take();
        let snapshot = hydra_model::state::character::snapshot::CharacterSnapshot::of(
            &name,
            &instance,
            &self.state.character,
            std::collections::BTreeMap::new(),
        );
        self.saves.queue(move || {
            let now = std::time::SystemTime::now();
            Some(
                match crate::character_store::merge_and_save(&dir, snapshot, &groups, now) {
                    Ok(path) => format!(
                        "character store: wrote {} group(s) to {}",
                        groups.len(),
                        path.display()
                    ),
                    Err(why) => format!("character store: not written: {why}"),
                },
            )
        });
        self.log_saves();
    }

    /// Log what the saves made so far said.
    fn log_saves(&mut self) {
        for line in self.saves.heard() {
            self.log(&line);
        }
    }

    fn transition(&mut self, next: State) {
        if next == State::Ready {
            self.feed.ready(std::time::Instant::now());
        }
        self.lifecycle = next;
        self.log(&format!("lifecycle {next:?}"));
        let _ = self.events.send(Event::StateChanged(next));
    }

    fn log(&mut self, line: &str) {
        if let Some(sink) = self.sink.as_mut() {
            let _ = sink.event(line);
        }
    }

    /// Hand the recording to its files' threads, not waited on: on the
    /// timer, and when asked. Where the wire went, when there is a recording.
    fn save_recording(&mut self) -> Option<std::path::PathBuf> {
        let sink = self.sink.as_mut()?;
        let _ = sink.hand_over();
        Some(sink.bytes_path().to_path_buf())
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
        actor.lich = handle.lich.clone();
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
        self.handle.keep_log(log.clone(), capture);
        self.actor = self.actor.with_player_log(Some(log), capture);
        self
    }

    /// Sort the lines the player log writes by `rules`, set as they change
    /// ([`crate::stream_rules`]).
    #[must_use]
    pub fn with_stream_rules(mut self, rules: crate::stream_rules::StreamRules) -> Self {
        self.actor = self.actor.with_stream_rules(rules);
        self
    }

    /// Keep what the character learns in `dir`, the data folder: its facts
    /// and the learned menu dictionary.
    #[must_use]
    pub fn with_store(mut self, dir: std::path::PathBuf) -> Self {
        self.actor = self.actor.with_store(Some(dir), false);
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

/// What a `<cmdlist>` push or a `<cmdtimestamp>` teaches, on its own.
fn pushed_commands(frame: &Frame) -> Option<hydra_model::LearnedCommands> {
    let mut pushed = hydra_model::LearnedCommands::default();
    match frame {
        Frame::CmdListUpdate(update) => pushed.apply(&update.entries),
        Frame::CmdTimestamp { version } => pushed.set_version(version),
        _ => return None,
    }
    Some(pushed)
}
