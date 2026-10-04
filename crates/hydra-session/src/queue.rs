//! The command queue: one round trip at a time.
//!
//! A round trip owns what the game sends from the moment its line is written
//! until the next prompt, which is its terminator. Prompts are not a
//! heartbeat -- the game prompts in response -- so a command waits for its
//! own. A caller that stops waiting (its deadline passed) drops its reply; the
//! queue sees that and moves on rather than holding the next command behind
//! an answer nobody wants.
//!
//! **Every line written is owed its answer, in order.** The game answers in
//! the order lines reach it, so the queue keeps one list of every line
//! written whose prompt has not come: the queued commands, which a caller
//! waits on, and the lines nobody waits on -- a line typed or one of Lich's,
//! written at once past the queue, and a queued command whose caller gave up.
//! What the game sends belongs to the oldest of them, up to its prompt, which
//! ends it; so an answer to a line nobody waits on never confirms a command
//! written after it. A line nobody waits on whose prompt has not come within
//! [`UNANSWERED_WAIT`] is forgotten, so one prompt the game never sent cannot
//! put every later answer one behind.

use std::collections::VecDeque;
use std::time::Duration;

use hydra_protocol::Frame;
use tokio::sync::oneshot;
use tokio::time::Instant;

use crate::command::{Envelope, Outcome};

/// How long the prompt of a line nobody waits on is still expected.
pub(crate) const UNANSWERED_WAIT: Duration = Duration::from_secs(30);

/// A line written whose prompt has not come.
#[derive(Debug)]
enum Owed {
    /// A queued command, its caller waiting.
    Waited(InFlight),
    /// A line nobody waits on, and when it was written.
    Unwaited(Instant),
}

/// A queued command written, its caller waiting.
#[derive(Debug)]
struct InFlight {
    reply: oneshot::Sender<Outcome>,
    /// The first frame the game sent for it, other than the prompt.
    first: Option<Box<Frame>>,
    /// When its line was written.
    written: Instant,
}

/// Commands waiting to be sent, and every line written whose prompt has not
/// come, oldest first.
#[derive(Debug, Default)]
pub(crate) struct CommandQueue {
    waiting: VecDeque<Envelope>,
    owed: VecDeque<Owed>,
}

impl CommandQueue {
    /// Queue a command.
    pub(crate) fn admit(&mut self, envelope: Envelope) {
        self.waiting.push_back(envelope);
    }

    /// The next command to send, when no queued command is in flight. A
    /// command whose caller has stopped waiting is skipped; one in flight
    /// whose caller has is owed its answer still, but waited on by nobody.
    pub(crate) fn take_next(&mut self) -> Option<Envelope> {
        for owed in &mut self.owed {
            if let Owed::Waited(flight) = owed
                && flight.reply.is_closed()
            {
                *owed = Owed::Unwaited(flight.written);
            }
        }
        if self.owed.iter().any(|owed| matches!(owed, Owed::Waited(_))) {
            return None;
        }
        while let Some(next) = self.waiting.pop_front() {
            if !next.reply.is_closed() {
                return Some(next);
            }
        }
        None
    }

    /// A queued command was written: its round trip begins.
    pub(crate) fn open_window(&mut self, reply: oneshot::Sender<Outcome>) {
        self.owed.push_back(Owed::Waited(InFlight {
            reply,
            first: None,
            written: Instant::now(),
        }));
    }

    /// A line was written at once, past the queue: its answer is its own.
    pub(crate) fn written_at_once(&mut self) {
        self.owed.push_back(Owed::Unwaited(Instant::now()));
    }

    /// Whether any line written is owed its answer.
    pub(crate) fn window_is_open(&self) -> bool {
        !self.owed.is_empty()
    }

    /// A frame the game sent, for the oldest line still owed its answer.
    pub(crate) fn offer(&mut self, frame: &Frame) {
        self.forget_unanswered();
        if let Some(Owed::Waited(flight)) = self.owed.front_mut()
            && flight.first.is_none()
            && !matches!(frame, Frame::Prompt { .. })
        {
            flight.first = Some(Box::new(frame.clone()));
        }
    }

    /// A prompt: the oldest line still owed its answer has it.
    pub(crate) fn close_window(&mut self) {
        self.forget_unanswered();
        if let Some(Owed::Waited(flight)) = self.owed.pop_front() {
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

    /// Forget the oldest lines nobody waits on whose prompts are too late to
    /// come.
    fn forget_unanswered(&mut self) {
        while self.owed.front().is_some_and(
            |owed| matches!(owed, Owed::Unwaited(written) if written.elapsed() >= UNANSWERED_WAIT),
        ) {
            self.owed.pop_front();
        }
    }

    /// The connection is gone: every waiter is told how, and nothing more
    /// is owed a prompt.
    pub(crate) fn answer_all(&mut self, outcome: &Outcome) {
        for owed in self.owed.drain(..) {
            if let Owed::Waited(flight) = owed {
                let _ = flight.reply.send(outcome.clone());
            }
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

    use super::{CommandQueue, UNANSWERED_WAIT};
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
        tokio::time::advance(UNANSWERED_WAIT).await;
        queue.offer(&Frame::EndSetup);
        queue.close_window();
        assert!(matches!(answered.try_recv(), Ok(Outcome::Confirmed(_))));
    }

    /// A line written at once, before a queued command, owns the first
    /// answer; the command has the one after.
    #[tokio::test(start_paused = true)]
    async fn a_line_written_at_once_owns_the_answer_before_a_command() {
        let mut queue = CommandQueue::default();
        queue.written_at_once();
        let (reply, mut answered) = oneshot::channel();
        queue.open_window(reply);
        queue.offer(&Frame::EndSetup);
        queue.close_window();
        assert!(answered.try_recv().is_err(), "that answer was the line's");
        queue.close_window();
        assert_eq!(answered.try_recv().ok(), Some(Outcome::Timeout));
    }

    /// A line written at once after a queued command does not take the
    /// command's answer.
    #[tokio::test(start_paused = true)]
    async fn a_line_written_at_once_after_a_command_waits_its_turn() {
        let mut queue = CommandQueue::default();
        let (reply, mut answered) = oneshot::channel();
        queue.open_window(reply);
        queue.written_at_once();
        queue.offer(&Frame::EndSetup);
        queue.close_window();
        assert!(matches!(answered.try_recv(), Ok(Outcome::Confirmed(_))));
        assert!(queue.window_is_open(), "the line's prompt is still owed");
        queue.close_window();
        assert!(!queue.window_is_open());
    }
}
