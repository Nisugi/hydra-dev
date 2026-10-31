//! The game's main-window lines as a behaviour hears them, and the
//! `...wait` a command can be answered with.

use std::time::Duration;

use hydra_protocol::Frame;
use tokio::sync::broadcast;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use crate::Event;
use crate::command::SessionHandle;

/// Why a behaviour stopped listening.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Halt {
    /// Stopped: `.stop`.
    Stopped,
    /// The character is gone.
    Gone,
}

/// The main-window lines the game finishes, from the moment heard.
pub struct Heard {
    handle: SessionHandle,
    events: broadcast::Receiver<Event>,
    /// The line under way.
    line: String,
}

impl Heard {
    /// Lines heard on `handle` from now; `None` when the character is gone.
    pub async fn from_now(handle: &SessionHandle) -> Option<Self> {
        let (_, events) = handle.join().await?;
        Some(Self {
            handle: handle.clone(),
            events,
            line: String::new(),
        })
    }

    /// The next line the game finishes, trimmed, before `until`: `None` once
    /// it has passed.
    ///
    /// # Errors
    ///
    /// [`Halt`]: `stopped` cancelled, or the character gone.
    pub async fn next(
        &mut self,
        until: Instant,
        stopped: &CancellationToken,
    ) -> Result<Option<String>, Halt> {
        loop {
            let event = tokio::select! {
                () = stopped.cancelled() => return Err(Halt::Stopped),
                () = tokio::time::sleep_until(until) => return Ok(None),
                event = self.events.recv() => event,
            };
            match event {
                Ok(Event::Frame(frame)) => {
                    if let Frame::Text(text) = *frame
                        && text.stream.is_empty()
                    {
                        self.line.push_str(&text.content);
                        if text.ends_line {
                            let line = std::mem::take(&mut self.line);
                            let line = line.trim();
                            if !line.is_empty() {
                                return Ok(Some(line.to_owned()));
                            }
                        }
                    }
                }
                Ok(Event::StateChanged(crate::State::Closed))
                | Err(broadcast::error::RecvError::Closed) => return Err(Halt::Gone),
                Ok(_) => {}
                // Behind: heard again from here; the line under way is lost.
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    let (_, events) = self.handle.join().await.ok_or(Halt::Gone)?;
                    self.events = events;
                    self.line.clear();
                }
            }
        }
    }
}

/// The seconds of a `...wait 2 seconds.` or `Wait 1 sec.`, the game's word
/// that a command came in roundtime and was not taken.
#[must_use]
pub fn wait_seconds(line: &str) -> Option<u32> {
    let rest = line
        .strip_prefix("...wait ")
        .or_else(|| line.strip_prefix("Wait "))?;
    let (seconds, unit) = rest.split_once(' ')?;
    unit.starts_with("sec").then_some(())?;
    seconds.parse().ok()
}

/// How many times a command answered `...wait` is sent again.
pub const SENT_AGAIN: u32 = 3;

/// Wait out a `...wait` of `seconds`: the seconds, or the roundtime on
/// Hydra's clock, whichever is longer.
pub async fn wait_out(handle: &SessionHandle, seconds: u32, stopped: &CancellationToken) {
    tokio::select! {
        () = stopped.cancelled() => return,
        () = tokio::time::sleep(Duration::from_secs(u64::from(seconds))) => {}
    }
    handle.clock_clear(stopped, false).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wait_is_read_in_both_of_the_games_forms() {
        assert_eq!(wait_seconds("...wait 2 seconds."), Some(2));
        assert_eq!(wait_seconds("...wait 1 second."), Some(1));
        assert_eq!(wait_seconds("Wait 1 sec."), Some(1));
        assert_eq!(wait_seconds("Wait a moment."), None);
        assert_eq!(wait_seconds("You wait 2 seconds."), None);
    }
}
