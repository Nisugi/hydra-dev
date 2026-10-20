//! A login made for the reward alone: the game's bytes read until the
//! reward is told, or it is clear there is none to tell.
//!
//! The caller has logged in and opened the game connection; this reads it.
//! The game says the reward in the burst that follows the login, before the
//! prompt that closes it. A prompt with no reward before it is the game's
//! way of saying it was given today already, but the lines and the prompt
//! can come in either order across reads, so a prompt is waited on a moment
//! before it is believed.

use std::io;
use std::time::Duration;

use hydra_net::ByteSource;
use hydra_protocol::{Frame, Parser};
use tokio::time::Instant;

use crate::watcher::{Heard, Watcher};

/// How long after the first prompt a reward may still come.
pub const GRACE: Duration = Duration::from_secs(3);

/// How long the whole read may take.
pub const DEADLINE: Duration = Duration::from_mins(1);

/// What the login yielded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The reward was told: this login was the day's first.
    Claimed(Heard),
    /// A prompt came and no reward with it: the day's was given before.
    AlreadyIn,
    /// The game closed the connection before saying either.
    Closed,
}

/// Read `source` until its [`Outcome`] is known.
///
/// # Errors
///
/// The read failed, or the game said neither within `deadline`.
pub async fn read<S: ByteSource>(
    source: &mut S,
    grace: Duration,
    deadline: Duration,
) -> io::Result<Outcome> {
    let end = Instant::now() + deadline;
    let mut parser = Parser::new();
    let mut watcher = Watcher::new();
    let mut prompted: Option<Instant> = None;
    let mut buf = [0u8; 4096];
    loop {
        let now = Instant::now();
        if now >= end {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the game said no reward and no prompt",
            ));
        }
        // Wake for the end of the grace as well as for bytes.
        let until = prompted.map_or(end, |at| (at + grace).min(end));
        let read = match tokio::time::timeout_at(until, source.read(&mut buf)).await {
            Ok(read) => read?,
            Err(_) if prompted.is_some() => return Ok(Outcome::AlreadyIn),
            Err(_) => continue,
        };
        if read == 0 {
            return Ok(Outcome::Closed);
        }
        for frame in parser.push_bytes(&buf[..read]) {
            match &frame {
                Frame::Text(text) => {
                    if let Some(heard) = watcher.hear(text) {
                        return Ok(Outcome::Claimed(heard));
                    }
                }
                Frame::Prompt { .. } => {
                    prompted.get_or_insert_with(Instant::now);
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// A game that says its chunks, then nothing, or hangs up.
    struct Scripted {
        chunks: VecDeque<&'static [u8]>,
        hang_up: bool,
    }

    impl ByteSource for Scripted {
        async fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if let Some(chunk) = self.chunks.pop_front() {
                buf[..chunk.len()].copy_from_slice(chunk);
                return Ok(chunk.len());
            }
            if self.hang_up {
                return Ok(0);
            }
            std::future::pending().await
        }

        async fn write_all(&mut self, _: &[u8]) -> io::Result<()> {
            Ok(())
        }

        async fn shutdown(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn game(chunks: &[&'static [u8]], hang_up: bool) -> Scripted {
        Scripted {
            chunks: chunks.iter().copied().collect(),
            hang_up,
        }
    }

    const THANKS: &[u8] = b"Thank you for logging into GemStone IV!\n";
    const REWARD: &[u8] = b"You have earned the following reward: 500 fame!\n";
    const PROMPT: &[u8] = b"<prompt time=\"100\">&gt;</prompt>\n";

    #[tokio::test(start_paused = true)]
    async fn the_reward_before_the_prompt_is_claimed() {
        let mut source = game(&[THANKS, REWARD, PROMPT], false);
        let outcome = read(&mut source, GRACE, DEADLINE).await.unwrap();
        assert!(matches!(outcome, Outcome::Claimed(h) if h.reward == "500 fame"));
    }

    #[tokio::test(start_paused = true)]
    async fn a_reward_just_after_the_prompt_is_still_claimed() {
        let mut source = game(&[PROMPT, THANKS, REWARD], false);
        let outcome = read(&mut source, GRACE, DEADLINE).await.unwrap();
        assert!(matches!(outcome, Outcome::Claimed(_)));
    }

    #[tokio::test(start_paused = true)]
    async fn a_prompt_alone_is_a_day_already_given() {
        let mut source = game(&[b"Obvious exits: none\n", PROMPT], false);
        let outcome = read(&mut source, GRACE, DEADLINE).await.unwrap();
        assert_eq!(outcome, Outcome::AlreadyIn);
    }

    #[tokio::test(start_paused = true)]
    async fn a_hang_up_and_a_silence_are_told_apart() {
        let mut gone = game(&[THANKS], true);
        assert_eq!(
            read(&mut gone, GRACE, DEADLINE).await.unwrap(),
            Outcome::Closed
        );
        let mut silent = game(&[THANKS], false);
        let error = read(&mut silent, GRACE, DEADLINE).await.unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    }
}
