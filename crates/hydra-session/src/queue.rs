//! The command queue: one round trip at a time.
//!
//! Blueprint: Cena's `cena-session/src/queue.rs`, without the command
//! authority (step 11 brings it if it is needed).
//!
//! A round trip owns what the game sends from the moment its line is written
//! until the next prompt, which is its terminator. Prompts are not a
//! heartbeat -- the game prompts in response -- so a command waits for its
//! own. A caller that stops waiting (its deadline passed) drops its reply; the
//! queue sees that and moves on rather than holding the next command behind
//! an answer nobody wants.

use std::collections::VecDeque;

use hydra_protocol::Frame;
use tokio::sync::oneshot;

use crate::command::{Envelope, Outcome};

/// The round trip in flight.
#[derive(Debug)]
struct InFlight {
    reply: oneshot::Sender<Outcome>,
    /// The first frame the game sent for it, other than the prompt.
    first: Option<Box<Frame>>,
}

/// Commands waiting to be sent, and the one in flight.
#[derive(Debug, Default)]
pub(crate) struct CommandQueue {
    waiting: VecDeque<Envelope>,
    in_flight: Option<InFlight>,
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
        {
            self.in_flight = None;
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
        self.in_flight = Some(InFlight { reply, first: None });
    }

    /// Whether a round trip is in flight.
    pub(crate) const fn window_is_open(&self) -> bool {
        self.in_flight.is_some()
    }

    /// A frame the game sent, offered to the round trip in flight.
    pub(crate) fn offer(&mut self, frame: &Frame) {
        if let Some(flight) = self.in_flight.as_mut()
            && flight.first.is_none()
            && !matches!(frame, Frame::Prompt { .. })
        {
            flight.first = Some(Box::new(frame.clone()));
        }
    }

    /// A prompt: the round trip in flight ends.
    pub(crate) fn close_window(&mut self) {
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

    /// The connection is gone: every waiter is told how.
    pub(crate) fn answer_all(&mut self, outcome: &Outcome) {
        if let Some(flight) = self.in_flight.take() {
            let _ = flight.reply.send(outcome.clone());
        }
        for envelope in self.waiting.drain(..) {
            let _ = envelope.reply.send(outcome.clone());
        }
    }
}
