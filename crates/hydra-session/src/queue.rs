//! The command queue: one round trip at a time.
//!
//! A round trip owns what the game sends from the moment its line is written
//! until the next prompt, which is its terminator. Prompts are not a
//! heartbeat -- the game prompts in response -- so a command waits for its
//! own. A caller that stops waiting (its deadline passed) drops its reply; the
//! queue sees that and moves on rather than holding the next command behind
//! an answer nobody wants.
//!
//! **An abandoned round trip still owns its answer.** The game answers in
//! order, so what it sends after the abandoned command was written, up to
//! that command's prompt, is the abandoned command's, however late it comes.
//! The queue keeps it as an *orphan*: its frames go to nobody, and its prompt
//! ends it rather than the round trip in flight. An orphan whose prompt has
//! not come within [`ORPHAN_WAIT`] is forgotten, so one prompt the game never
//! sent cannot put every later answer one behind.

use std::collections::VecDeque;
use std::time::Duration;

use hydra_protocol::Frame;
use tokio::sync::oneshot;
use tokio::time::Instant;

use crate::command::{Envelope, Outcome};

/// How long an abandoned round trip's prompt is still expected.
pub(crate) const ORPHAN_WAIT: Duration = Duration::from_secs(30);

/// The round trip in flight.
#[derive(Debug)]
struct InFlight {
    reply: oneshot::Sender<Outcome>,
    /// The first frame the game sent for it, other than the prompt.
    first: Option<Box<Frame>>,
    /// When its line was written.
    written: Instant,
}

/// Commands waiting to be sent, the one in flight, and the round trips
/// abandoned before it whose prompts have not come.
#[derive(Debug, Default)]
pub(crate) struct CommandQueue {
    waiting: VecDeque<Envelope>,
    in_flight: Option<InFlight>,
    /// When each abandoned round trip still owed a prompt was written,
    /// oldest first.
    orphans: VecDeque<Instant>,
}

impl CommandQueue {
    /// Queue a command.
    pub(crate) fn admit(&mut self, envelope: Envelope) {
        self.waiting.push_back(envelope);
    }

    /// The next command to send, when none is in flight. A command whose
    /// caller has stopped waiting is skipped; so is a round trip in flight
    /// whose caller has.
    pub(crate) fn take_next(&mut self) -> Option<Envelope> {
        if self
            .in_flight
            .as_ref()
            .is_some_and(|flight| flight.reply.is_closed())
            && let Some(flight) = self.in_flight.take()
        {
            self.orphans.push_back(flight.written);
        }
        if self.in_flight.is_some() {
            return None;
        }
        while let Some(next) = self.waiting.pop_front() {
            if !next.reply.is_closed() {
                return Some(next);
            }
        }
        None
    }

    /// A command was written: its round trip begins.
    pub(crate) fn open_window(&mut self, reply: oneshot::Sender<Outcome>) {
        self.in_flight = Some(InFlight {
            reply,
            first: None,
            written: Instant::now(),
        });
    }

    /// Whether a round trip is in flight.
    pub(crate) const fn window_is_open(&self) -> bool {
        self.in_flight.is_some()
    }

    /// A frame the game sent, offered to the round trip in flight: unless
    /// an abandoned one before it is still owed its prompt, whose it is.
    pub(crate) fn offer(&mut self, frame: &Frame) {
        self.forget_old_orphans();
        if !self.orphans.is_empty() {
            return;
        }
        if let Some(flight) = self.in_flight.as_mut()
            && flight.first.is_none()
            && !matches!(frame, Frame::Prompt { .. })
        {
            flight.first = Some(Box::new(frame.clone()));
        }
    }

    /// A prompt: the oldest abandoned round trip ends, or else the one in
    /// flight.
    pub(crate) fn close_window(&mut self) {
        self.forget_old_orphans();
        if self.orphans.pop_front().is_some() {
            return;
        }
        if let Some(flight) = self.in_flight.take() {
            let outcome = flight.first.map_or(Outcome::Timeout, Outcome::Confirmed);
            let _ = flight.reply.send(outcome);
        }
    }

    /// Drop every command waiting, told it was stopped: how many.
    pub(crate) fn clear_waiting(&mut self) -> usize {
        let dropped = self.waiting.len();
        for envelope in self.waiting.drain(..) {
            let _ = envelope.reply.send(Outcome::Stopped);
        }
        dropped
    }

    /// Forget the abandoned round trips whose prompts are too late to come.
    fn forget_old_orphans(&mut self) {
        while self
            .orphans
            .front()
            .is_some_and(|written| written.elapsed() >= ORPHAN_WAIT)
        {
            self.orphans.pop_front();
        }
    }

    /// The connection is gone: every waiter is told how, and nothing more
    /// is owed a prompt.
    pub(crate) fn answer_all(&mut self, outcome: &Outcome) {
        self.orphans.clear();
        if let Some(flight) = self.in_flight.take() {
            let _ = flight.reply.send(outcome.clone());
        }
        for envelope in self.waiting.drain(..) {
            let _ = envelope.reply.send(outcome.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use hydra_protocol::Frame;
    use tokio::sync::oneshot;

    use super::{CommandQueue, ORPHAN_WAIT};
    use crate::command::Outcome;

    /// A queue with one round trip abandoned and the next in flight: what
    /// the next one will be answered with.
    fn after_an_orphan(queue: &mut CommandQueue) -> oneshot::Receiver<Outcome> {
        let (abandoned, gave_up) = oneshot::channel();
        queue.open_window(abandoned);
        drop(gave_up);
        assert!(queue.take_next().is_none(), "nothing else is waiting");
        let (reply, answered) = oneshot::channel();
        queue.open_window(reply);
        answered
    }

    /// Within the wait, the first prompt is the abandoned round trip's, and
    /// what came before it is not the next one's answer.
    #[tokio::test(start_paused = true)]
    async fn the_first_prompt_after_an_orphan_is_the_orphans() {
        let mut queue = CommandQueue::default();
        let mut answered = after_an_orphan(&mut queue);
        queue.offer(&Frame::EndSetup);
        queue.close_window();
        assert!(answered.try_recv().is_err(), "still waiting for its own");
        queue.close_window();
        assert_eq!(answered.try_recv().ok(), Some(Outcome::Timeout));
    }

    /// An orphan never prompted for is forgotten in time: the round trip
    /// after it is answered by its own frames and prompt.
    #[tokio::test(start_paused = true)]
    async fn an_orphan_whose_prompt_never_comes_is_forgotten() {
        let mut queue = CommandQueue::default();
        let mut answered = after_an_orphan(&mut queue);
        tokio::time::advance(ORPHAN_WAIT).await;
        queue.offer(&Frame::EndSetup);
        queue.close_window();
        assert!(matches!(answered.try_recv(), Ok(Outcome::Confirmed(_))));
    }
}
