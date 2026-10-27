//! Behaviour words: a chain's piece Hydra carries out with intelligence,
//! reading the model before it sends and the game after
//! (`crate::steps::BEHAVIOURS`).
//!
//! # `stance <x>`
//!
//! 1. Already in the stance asked for: nothing sent.
//! 2. In roundtime: it is waited for, then the stance asked.
//! 3. In cast roundtime, asked for anything but guarded: the game would
//!    refuse it and put the character in guarded itself, so Hydra sends
//!    `stance guarded` first, sees the bar show it, waits the cast roundtime
//!    out, then asks for the stance wanted -- a roundtime begun meanwhile
//!    waited for first.
//! 4. Sent, the bar (`pbarStance`) is the truth: done when it shows the
//!    stance's band; said to have failed, and the chain stopped, when it
//!    does not within a few seconds.

use std::time::Duration;

use hydra_model::GameState;
use hydra_model::state::character::stance::Stance;
use tokio_util::sync::CancellationToken;

use crate::command::SessionHandle;

/// How long the bar is given to show a stance asked for.
const TAKEN_WITHIN: Duration = Duration::from_secs(4);
/// How often the model is looked at while waiting.
const LOOK: Duration = Duration::from_millis(200);

/// What a stance step does next, from what the model says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// Already there: nothing to send.
    Done,
    /// A roundtime runs: wait for it.
    WaitRoundtime,
    /// A cast roundtime runs and more than guarded is wanted: guarded
    /// first, then wait the cast out.
    GuardedFirst,
    /// A cast roundtime runs and guarded is what is wanted, or less: wait
    /// the cast out.
    WaitCasttime,
    /// Ask for it.
    Send,
}

/// The stance the model shows the character in.
#[must_use]
pub fn current(state: &GameState) -> Option<Stance> {
    state
        .character
        .stance_percent
        .and_then(Stance::from_percent)
        .or_else(|| {
            state
                .character
                .stance
                .as_deref()
                .and_then(Stance::parse_bar_text)
                .map(|(stance, _)| stance)
        })
}

/// What to do next for `wanted`, from `current` and the clock: `roundtime`
/// and `casttime` as the model answers whether each runs, `None` being
/// never stated, which is not running.
#[must_use]
pub fn next_move(
    current: Option<Stance>,
    wanted: Stance,
    roundtime: Option<bool>,
    casttime: Option<bool>,
) -> Move {
    if current == Some(wanted) {
        return Move::Done;
    }
    if roundtime == Some(true) {
        return Move::WaitRoundtime;
    }
    if casttime == Some(true) {
        return if wanted > Stance::Guarded {
            if current == Some(Stance::Guarded) {
                Move::WaitCasttime
            } else {
                Move::GuardedFirst
            }
        } else {
            Move::WaitCasttime
        };
    }
    Move::Send
}

/// `stance <rest>` carried out on `handle`; stopped with the chain by
/// `stopped`.
///
/// # Errors
///
/// Why it could not: no such stance, the game not showing the stance
/// asked for, or the character gone.
pub async fn stance(
    handle: &SessionHandle,
    rest: &str,
    stopped: &CancellationToken,
) -> Result<(), String> {
    let wanted =
        Stance::parse(rest).ok_or_else(|| format!("stance {rest}: not one of the six stances."))?;
    // Guarded first takes one pass, the stance wanted another; a roundtime
    // between them a third.
    for _ in 0..6 {
        if stopped.is_cancelled() {
            return Ok(());
        }
        let state = snapshot(handle).await?;
        let now = current(&state);
        match next_move(now, wanted, state.in_roundtime(), state.in_casttime()) {
            Move::Done => return Ok(()),
            Move::WaitRoundtime => handle.clock_clear(stopped, false).await,
            Move::WaitCasttime => handle.clock_clear(stopped, true).await,
            Move::GuardedFirst => taken(handle, Stance::Guarded, stopped).await?,
            Move::Send => return taken(handle, wanted, stopped).await,
        }
    }
    Err(format!(
        "stance {}: the game kept me from it.",
        wanted.as_str()
    ))
}

/// `stance <wanted>` sent, and the bar watched for it.
async fn taken(
    handle: &SessionHandle,
    wanted: Stance,
    stopped: &CancellationToken,
) -> Result<(), String> {
    let line = format!("stance {}", wanted.as_str());
    let _ = handle.send_as_typed(&line).await;
    let by = tokio::time::Instant::now() + TAKEN_WITHIN;
    while tokio::time::Instant::now() < by {
        if stopped.is_cancelled() {
            return Ok(());
        }
        if current(&snapshot(handle).await?) == Some(wanted) {
            return Ok(());
        }
        tokio::time::sleep(LOOK).await;
    }
    Err(format!(
        "stance {}: the game did not show it taken.",
        wanted.as_str()
    ))
}

/// The model now.
async fn snapshot(handle: &SessionHandle) -> Result<GameState, String> {
    handle
        .snapshot()
        .await
        .map(|snapshot| snapshot.state)
        .ok_or_else(|| "the character is gone.".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each rule, from what the model says: there already, roundtime
    /// first, guarded first through a cast and then the wait, and the send.
    #[test]
    fn the_stance_rules_from_the_clock_and_the_bar() {
        use Stance::{Defensive, Guarded, Offensive};
        assert_eq!(
            next_move(Some(Offensive), Offensive, None, None),
            Move::Done
        );
        assert_eq!(
            next_move(Some(Offensive), Defensive, Some(true), None),
            Move::WaitRoundtime
        );
        assert_eq!(
            next_move(Some(Offensive), Defensive, Some(false), Some(true)),
            Move::GuardedFirst
        );
        assert_eq!(
            next_move(Some(Guarded), Defensive, None, Some(true)),
            Move::WaitCasttime
        );
        assert_eq!(
            next_move(Some(Defensive), Offensive, None, Some(true)),
            Move::WaitCasttime,
            "down to offensive waits the cast out too"
        );
        assert_eq!(next_move(None, Guarded, None, None), Move::Send);
        assert_eq!(
            next_move(Some(Guarded), Defensive, Some(false), Some(false)),
            Move::Send
        );
        let mut state = GameState::default();
        state.character.stance_percent = Some(99);
        assert_eq!(current(&state), Some(Defensive));
        state.character.stance_percent = None;
        state.character.stance = Some("guarded (80%)".to_owned());
        assert_eq!(current(&state), Some(Guarded));
    }
}
