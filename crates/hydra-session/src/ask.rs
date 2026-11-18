//! A line sent and its answer collected: the game's lines until the prompt
//! that closes them, with the roundtime they cost.
//!
//! A [`Listener`] joins a session once ([`SessionHandle::join`]) and keeps
//! its own [`GameState`] from the stream, so it can tell which lines the
//! model finished since it last looked. [`Listener::ask`] writes a line to
//! the game at once, past the queue, waits for the session to echo it
//! ([`Event::Sent`]) so nothing said before it is taken for its answer,
//! then keeps every main-window line until the next prompt. A prompt that
//! closes nothing (the game sends one for someone arriving, a spell
//! wearing off) is not taken for the answer's own: the answer is the lines
//! up to the first prompt after at least one line, or whatever came by the
//! time the wait ran out. [`Reply::prompt_closed`] says which. A command
//! can answer in more than one burst with a prompt after each (`incant`
//! is a prepare and a cast), so the answer is held open for a short quiet
//! spell after its prompt and takes what follows, prompts and all, and
//! for as long as the roundtime it stated lasts (a cast's effect comes
//! when its cast time ends). And nothing is written while the game is
//! still talking: a line asked waits for a quiet spell first, so what a
//! command of the player's left in the stream is not taken for the
//! answer either. A line is never taken for the next command's answer,
//! and one answer taken wrongly does not shift every answer after it.
//!
//! The roundtime is read from the state at the close: how many seconds
//! the game said remain, as the game counts them, never the absolute
//! epoch the frame carries.

use std::time::{Duration, Instant};

use hydra_model::GameState;
use hydra_model::state::lines::ChunkLine;
use hydra_protocol::Frame;
use tokio::sync::broadcast;
use tokio::sync::broadcast::error::RecvError;
use tokio_util::sync::CancellationToken;

use crate::command::{Origin, SessionHandle};
use crate::event::Event;
use crate::lifecycle::State;

/// How long an answer is waited for once the line is written: the game
/// answers most lines within a second, a lagging one within a few.
pub const ANSWER_WAIT: Duration = Duration::from_secs(3);

/// How long an answer is held open after its prompt for more of itself,
/// and how long the stream must be quiet before a line is written.
pub const SETTLE: Duration = Duration::from_millis(300);

/// The longest a line waits for the stream to go quiet before it is
/// written anyway.
pub const QUIET_WAIT: Duration = Duration::from_secs(2);

/// The longest a stated roundtime is honoured before a line is sent
/// anyway: a stuck clock does not hold a caller for ever.
pub const LONGEST_ROUNDTIME: Duration = Duration::from_secs(30);

/// The least a roundtime wait sleeps toward its tick: a wake a hair before
/// it, the clock still a second short, sleeps this and looks again rather
/// than spinning.
pub const TICK_SLACK: Duration = Duration::from_millis(5);

/// One command's answer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reply {
    /// The main-window lines the game finished after the line was sent,
    /// in order, up to the prompt or the end of the wait.
    pub lines: Vec<ChunkLine>,
    /// Seconds of roundtime the game stated for it, `None` when it stated
    /// none.
    pub roundtime: Option<u32>,
    /// Seconds of cast roundtime the game stated for it.
    pub cast_time: Option<u32>,
    /// A prompt closed the answer. `false`: the wait ran out first, and
    /// the lines may be short of the whole answer.
    pub prompt_closed: bool,
    /// The character arrived in a room while the answer came: the line was
    /// a move, or something moved the character.
    pub arrived: bool,
}

impl Reply {
    /// The lines as plain text.
    #[must_use]
    pub fn texts(&self) -> Vec<String> {
        self.lines.iter().map(ChunkLine::text).collect()
    }
}

/// Why a listener could not go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lost {
    /// The connection dropped, or the session ended.
    Connection,
    /// The stop token was cancelled.
    Stopped,
}

/// A session joined, its state kept from the stream, ready to ask.
pub struct Listener {
    handle: SessionHandle,
    events: broadcast::Receiver<Event>,
    state: GameState,
    /// Lines of the open chunk already looked at, the dropped counted.
    heard: usize,
    /// How many lines the player has sent since the join: a walker reads
    /// it to see the player taking the character over.
    player_sent: u64,
    /// When the game last said something: a line or a prompt, as this
    /// listener folded it. The quiet spell runs from here.
    last_said: Instant,
    stop: CancellationToken,
}

impl Listener {
    /// Join `handle`'s session: its state now, and everything from here
    /// on. `stop` ends any wait at once. `None` once the session has ended.
    pub async fn join(handle: &SessionHandle, stop: CancellationToken) -> Option<Self> {
        let (snapshot, events) = handle.join().await?;
        if matches!(snapshot.lifecycle, State::Reconnecting | State::Closed) {
            return None;
        }
        let mut listener = Self {
            handle: handle.clone(),
            events,
            state: snapshot.state,
            heard: 0,
            player_sent: 0,
            last_said: Instant::now(),
            stop,
        };
        listener.heard = listener.heard_so_far();
        Some(listener)
    }

    /// What the character knows, as of the last event folded.
    #[must_use]
    pub const fn state(&self) -> &GameState {
        &self.state
    }

    /// How many lines the player has sent since the join.
    #[must_use]
    pub const fn player_sent(&self) -> u64 {
        self.player_sent
    }

    /// Send `line` as `origin` and collect its answer: any roundtime is
    /// waited out first, then up to `wait` for the answer's prompt.
    ///
    /// # Errors
    ///
    /// The connection or the session went, or the stop was cancelled.
    pub async fn ask(&mut self, line: &str, origin: Origin, wait: Duration) -> Result<Reply, Lost> {
        self.ready().await?;
        self.answer(line, origin, wait).await
    }

    /// What [`Self::ask`] waits for before it writes: any roundtime over,
    /// then a quiet spell.
    ///
    /// # Errors
    ///
    /// The connection or the session went, or the stop was cancelled.
    pub async fn ready(&mut self) -> Result<(), Lost> {
        self.out_of_roundtime().await?;
        self.quiet().await?;
        if self.stop.is_cancelled() {
            return Err(Lost::Stopped);
        }
        Ok(())
    }

    /// Send `line` as `origin` now, waiting for nothing first, and collect
    /// its answer as [`Self::ask`] does.
    ///
    /// # Errors
    ///
    /// The connection or the session went, or the stop was cancelled.
    pub async fn answer(
        &mut self,
        line: &str,
        origin: Origin,
        wait: Duration,
    ) -> Result<Reply, Lost> {
        let arrivals = self.state.arrivals;
        let Some(mut reply) = self.first_answer(line, origin, wait).await? else {
            return Ok(Reply::default());
        };
        // The rest of the answer: what comes while the roundtime it
        // stated lasts, then until a quiet spell.
        let most = Instant::now() + LONGEST_ROUNDTIME;
        while self.in_roundtime() && Instant::now() < most {
            let (fresh, _) = self.hold_until(Instant::now() + SETTLE).await?;
            reply.lines.extend(fresh.lines);
            self.stated(&mut reply);
        }
        let mut quiet = Instant::now() + SETTLE;
        loop {
            let (fresh, _) = self.hold_until(quiet).await?;
            self.stated(&mut reply);
            if !fresh.lines.is_empty() {
                reply.lines.extend(fresh.lines);
                quiet = Instant::now() + SETTLE;
            }
            if Instant::now() >= quiet {
                break;
            }
        }
        reply.arrived = self.state.arrivals != arrivals;
        Ok(reply)
    }

    /// Write `line` as `origin` now, waiting for nothing: neither the echo
    /// nor an answer.
    ///
    /// # Errors
    ///
    /// The connection or the session went.
    pub async fn send(&mut self, line: &str, origin: Origin) -> Result<(), Lost> {
        if self.handle.write(line, origin).await {
            Ok(())
        } else {
            Err(Lost::Connection)
        }
    }

    /// The main-window lines the game finishes until `until`, in order,
    /// the state kept current as they come.
    ///
    /// # Errors
    ///
    /// The connection or the session went, or the stop was cancelled.
    pub async fn lines_until(&mut self, until: Instant) -> Result<Vec<ChunkLine>, Lost> {
        let mut lines = Vec::new();
        while Instant::now() < until {
            let (fresh, _) = self.hold_until(until).await?;
            lines.extend(fresh.lines);
        }
        Ok(lines)
    }

    /// Send `line` as `origin` now and take its answer to the first prompt
    /// after a line, with the roundtime stated by then: nothing held open
    /// after it. `None` when the line was not seen to go out within `wait`.
    ///
    /// # Errors
    ///
    /// The connection or the session went, or the stop was cancelled.
    pub async fn first_answer(
        &mut self,
        line: &str,
        origin: Origin,
        wait: Duration,
    ) -> Result<Option<Reply>, Lost> {
        if !self.handle.write(line, origin).await {
            return Err(Lost::Connection);
        }
        let until = Instant::now() + wait;
        // Nothing said before the echo is the answer.
        loop {
            let (_, sent) = self.hold_until(until).await?;
            if sent.as_deref() == Some(line) {
                break;
            }
            if Instant::now() >= until {
                return Ok(None);
            }
        }
        self.heard = self.heard_so_far();
        let mut reply = Reply::default();
        loop {
            let (fresh, _) = self.hold_until(until).await?;
            reply.lines.extend(fresh.lines);
            if fresh.prompt && !reply.lines.is_empty() {
                reply.prompt_closed = true;
                break;
            }
            if Instant::now() >= until {
                break;
            }
        }
        // The roundtime and cast time the answer stated, read as each
        // burst of it comes: the most seen is the command's own.
        self.stated(&mut reply);
        Ok(Some(reply))
    }

    /// The roundtime and cast time the game states now, kept on `reply`
    /// when more than it has.
    fn stated(&self, reply: &mut Reply) {
        let roundtime = self.state.roundtime_remaining().filter(|left| *left > 0);
        let cast_time = self.state.casttime_remaining().filter(|left| *left > 0);
        reply.roundtime = reply.roundtime.max(roundtime);
        reply.cast_time = reply.cast_time.max(cast_time);
    }

    /// Whether the game's roundtime or cast time is still running.
    fn in_roundtime(&self) -> bool {
        self.state.roundtime_remaining().unwrap_or(0) > 0
            || self.state.casttime_remaining().unwrap_or(0) > 0
    }

    /// Until nothing has come from the game for [`SETTLE`], or
    /// [`QUIET_WAIT`] has passed: what was still coming is nobody's
    /// answer.
    ///
    /// # Errors
    ///
    /// The connection or the session went, or the stop was cancelled.
    pub async fn quiet(&mut self) -> Result<(), Lost> {
        // What is already waiting is folded first, so the spell runs from
        // the game's last word and not from one not yet read.
        self.drain().await?;
        let most = Instant::now() + QUIET_WAIT;
        while Instant::now() < (self.last_said + SETTLE).min(most) {
            self.hold_until((self.last_said + SETTLE).min(most)).await?;
        }
        Ok(())
    }

    /// Fold every event already waiting, waiting for none.
    async fn drain(&mut self) -> Result<(), Lost> {
        loop {
            match self.events.try_recv() {
                Ok(event) => {
                    self.take(Ok(event)).await?;
                }
                Err(broadcast::error::TryRecvError::Empty) => return Ok(()),
                Err(broadcast::error::TryRecvError::Closed) => return Err(Lost::Connection),
                Err(broadcast::error::TryRecvError::Lagged(_)) => self.rejoin().await?,
            }
        }
    }

    /// Fold what the game says for `most`, so the state is current.
    ///
    /// # Errors
    ///
    /// The connection or the session went, or the stop was cancelled.
    pub async fn hold(&mut self, most: Duration) -> Result<(), Lost> {
        let until = Instant::now() + most;
        while Instant::now() < until {
            self.hold_until(until).await?;
        }
        Ok(())
    }

    /// Fold what the game says until `done` holds of the state, or `most`
    /// has gone by: whether it held. Seen as the frame that makes it hold
    /// is folded, so the moment it came is known to the frame.
    ///
    /// # Errors
    ///
    /// The connection or the session went, or the stop was cancelled.
    pub async fn hold_until_state(
        &mut self,
        most: Duration,
        done: impl Fn(&GameState) -> bool,
    ) -> Result<bool, Lost> {
        let until = Instant::now() + most;
        while Instant::now() < until {
            if done(&self.state) {
                return Ok(true);
            }
            self.hold_until(until).await?;
        }
        Ok(done(&self.state))
    }

    /// Until the roundtime and cast roundtime the game stated are over, or
    /// [`LONGEST_ROUNDTIME`].
    ///
    /// # Errors
    ///
    /// The connection or the session went, or the stop was cancelled.
    pub async fn out_of_roundtime(&mut self) -> Result<(), Lost> {
        let until = Instant::now() + LONGEST_ROUNDTIME;
        loop {
            let left = self.state.until_out_of_roundtime().unwrap_or_default();
            if left.is_zero() || Instant::now() >= until {
                return Ok(());
            }
            // To the tick, and looked at again on whatever comes before it:
            // a new roundtime moves the end.
            let tick = Instant::now() + left.max(TICK_SLACK);
            self.hold_until(tick.min(until)).await?;
        }
    }

    /// The next event, or `until`: the lines it finished and whether it
    /// was a prompt, or the line it echoed when it was a send.
    async fn hold_until(&mut self, until: Instant) -> Result<(Fresh, Option<String>), Lost> {
        let event = tokio::select! {
            biased;
            () = self.stop.cancelled() => return Err(Lost::Stopped),
            () = tokio::time::sleep_until(until.into()) => return Ok((Fresh::default(), None)),
            event = self.events.recv() => event,
        };
        self.take(event).await
    }

    /// Take one event received: the lines it finished and whether it was
    /// a prompt, or the line it echoed when it was a send.
    async fn take(
        &mut self,
        event: Result<Event, RecvError>,
    ) -> Result<(Fresh, Option<String>), Lost> {
        match event {
            Ok(Event::Frame(frame)) => {
                let fresh = self.fold(&frame);
                if !fresh.lines.is_empty() || fresh.prompt {
                    self.last_said = Instant::now();
                }
                Ok((fresh, None))
            }
            Ok(Event::Sent { line, origin }) => {
                if origin == Origin::Player {
                    self.player_sent += 1;
                }
                Ok((Fresh::default(), Some(line)))
            }
            Ok(Event::StateChanged(State::Reconnecting | State::Closed))
            | Err(RecvError::Closed) => Err(Lost::Connection),
            Ok(_) => Ok((Fresh::default(), None)),
            Err(RecvError::Lagged(_)) => {
                self.rejoin().await?;
                Ok((Fresh::default(), None))
            }
        }
    }

    /// Events were lost: the state taken afresh, with the stream from just
    /// after it, rather than decided from the holes.
    async fn rejoin(&mut self) -> Result<(), Lost> {
        let (snapshot, events) = self.handle.join().await.ok_or(Lost::Connection)?;
        if matches!(snapshot.lifecycle, State::Reconnecting | State::Closed) {
            return Err(Lost::Connection);
        }
        self.state = snapshot.state;
        self.events = events;
        self.heard = self.heard_so_far();
        // What was lost may have been the game talking.
        self.last_said = Instant::now();
        Ok(())
    }

    /// Take `frame` into the state; the lines it finished.
    fn fold(&mut self, frame: &Frame) -> Fresh {
        self.state.apply(frame);
        match frame {
            Frame::Prompt { .. } => {
                self.heard = 0;
                Fresh {
                    lines: Vec::new(),
                    prompt: true,
                }
            }
            Frame::Text(_) => {
                let chunk = self.state.open_chunk();
                let lines = chunk.lines();
                let total = chunk.dropped() + lines.len();
                let fresh = total.saturating_sub(self.heard).min(lines.len());
                self.heard = total;
                Fresh {
                    lines: lines[lines.len() - fresh..].to_vec(),
                    prompt: false,
                }
            }
            _ => Fresh::default(),
        }
    }

    /// How many lines the open chunk has had, the dropped counted.
    fn heard_so_far(&self) -> usize {
        let chunk = self.state.open_chunk();
        chunk.dropped() + chunk.lines().len()
    }
}

/// What one event brought.
#[derive(Default)]
struct Fresh {
    lines: Vec<ChunkLine>,
    prompt: bool,
}
