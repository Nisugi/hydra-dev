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
//! spell after its prompt and takes what follows, prompts and all: a line
//! is never taken for the next command's answer.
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

/// How long an answer is held open after its prompt for more of itself.
pub const SETTLE: Duration = Duration::from_millis(300);

/// The longest a stated roundtime is honoured before a line is sent
/// anyway: a stuck clock does not hold a caller for ever.
pub const LONGEST_ROUNDTIME: Duration = Duration::from_secs(30);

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

    /// Send `line` as `origin` and collect its answer: any roundtime is
    /// waited out first, then up to `wait` for the answer's prompt.
    ///
    /// # Errors
    ///
    /// The connection or the session went, or the stop was cancelled.
    pub async fn ask(&mut self, line: &str, origin: Origin, wait: Duration) -> Result<Reply, Lost> {
        self.out_of_roundtime().await?;
        if self.stop.is_cancelled() {
            return Err(Lost::Stopped);
        }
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
                return Ok(Reply::default());
            }
        }
        self.heard = self.heard_so_far();
        let arrivals = self.state.arrivals;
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
        // The rest of the answer, if it comes in more bursts: until a
        // quiet spell.
        let mut quiet = Instant::now() + SETTLE;
        loop {
            let (fresh, _) = self.hold_until(quiet).await?;
            if !fresh.lines.is_empty() {
                reply.lines.extend(fresh.lines);
                quiet = Instant::now() + SETTLE;
            }
            if Instant::now() >= quiet {
                break;
            }
        }
        reply.arrived = self.state.arrivals != arrivals;
        reply.roundtime = self.state.roundtime_remaining().filter(|left| *left > 0);
        reply.cast_time = self.state.casttime_remaining().filter(|left| *left > 0);
        Ok(reply)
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

    /// Until the roundtime and cast roundtime the game stated are over, or
    /// [`LONGEST_ROUNDTIME`].
    ///
    /// # Errors
    ///
    /// The connection or the session went, or the stop was cancelled.
    pub async fn out_of_roundtime(&mut self) -> Result<(), Lost> {
        let until = Instant::now() + LONGEST_ROUNDTIME;
        loop {
            let left = self
                .state
                .casttime_remaining()
                .unwrap_or(0)
                .max(self.state.roundtime_remaining().unwrap_or(0));
            if left == 0 || Instant::now() >= until {
                return Ok(());
            }
            let beat = Duration::from_millis(250).max(Duration::from_secs(u64::from(left)) / 2);
            self.hold(beat.min(until - Instant::now())).await?;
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
        match event {
            Ok(Event::Frame(frame)) => Ok((self.fold(&frame), None)),
            Ok(Event::Sent { line, .. }) => Ok((Fresh::default(), Some(line))),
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
