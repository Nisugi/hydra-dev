//! Behaviour words: a chain's piece Hydra carries out with intelligence,
//! reading the model before it sends and the game after
//! (`crate::steps::BEHAVIOURS`).
//!
//! # `stance <x>`
//!
//! 1. Already in the stance asked for: nothing sent.
//! 2. In roundtime: it is waited for, since the game takes no command
//!    then.
//! 3. Otherwise it is sent at once, a cast roundtime or not: asked for
//!    defensive in a cast roundtime, the game sets guarded and says why.
//! 4. Sent, the bar (`pbarStance`) is the truth: done when it shows the
//!    stance's band, or guarded for defensive asked in a cast roundtime;
//!    said to have failed, and the chain stopped, when it does not within
//!    a few seconds. A `...wait` is waited out and the stance sent again,
//!    at most [`heard::SENT_AGAIN`] times.
//!
//! # `<assault>`
//!
//! In [`assault`]: `barrage #123` sent as `weapon barrage #123`. Written
//! with `weapon`, an assault is the command as written.

pub mod assault;
pub mod heard;

use std::time::Duration;

use hydra_model::GameState;
use hydra_model::state::character::stance::Stance;
use tokio_util::sync::CancellationToken;

use crate::command::SessionHandle;
use heard::{Heard, SENT_AGAIN, wait_out, wait_seconds};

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
/// as the model answers whether one runs, `None` being never stated, which
/// is not running.
#[must_use]
pub fn next_move(current: Option<Stance>, wanted: Stance, roundtime: Option<bool>) -> Move {
    if current == Some(wanted) {
        return Move::Done;
    }
    if roundtime == Some(true) {
        return Move::WaitRoundtime;
    }
    Move::Send
}

/// Whether the bar showing `shown` is the game taking `wanted`: the stance
/// itself, or guarded for defensive asked in a cast roundtime (`casttime`),
/// which the game sets in its place.
#[must_use]
pub fn taken_as(shown: Option<Stance>, wanted: Stance, casttime: bool) -> bool {
    shown == Some(wanted)
        || (casttime && wanted == Stance::Defensive && shown == Some(Stance::Guarded))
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
    // A roundtime may begin again while one is waited out.
    for _ in 0..6 {
        if stopped.is_cancelled() {
            return Ok(());
        }
        let state = snapshot(handle).await?;
        let now = current(&state);
        match next_move(now, wanted, state.in_roundtime()) {
            Move::Done => return Ok(()),
            Move::WaitRoundtime => handle.clock_clear(stopped, false).await,
            Move::Send => {
                let casttime = state.in_casttime() == Some(true);
                return taken(handle, wanted, casttime, stopped).await;
            }
        }
    }
    Err(format!(
        "stance {}: the game kept me from it.",
        wanted.as_str()
    ))
}

/// `stance <wanted>` sent, and the bar watched for it ([`taken_as`]), a
/// cast roundtime running when `casttime`; a `...wait` waited out and the
/// stance sent again.
async fn taken(
    handle: &SessionHandle,
    wanted: Stance,
    casttime: bool,
    stopped: &CancellationToken,
) -> Result<(), String> {
    let line = format!("stance {}", wanted.as_str());
    let gone = || "the character is gone.".to_owned();
    for _ in 0..=SENT_AGAIN {
        let mut heard = Heard::from_now(handle).await.ok_or_else(gone)?;
        let _ = handle.send_as_typed(&line).await;
        let by = tokio::time::Instant::now() + TAKEN_WITHIN;
        let mut wait = None;
        while wait.is_none() && tokio::time::Instant::now() < by {
            if stopped.is_cancelled() {
                return Ok(());
            }
            if taken_as(current(&snapshot(handle).await?), wanted, casttime) {
                return Ok(());
            }
            let look = (tokio::time::Instant::now() + LOOK).min(by);
            loop {
                let said = match heard.next(look, stopped).await {
                    Ok(Some(said)) => said,
                    Ok(None) => break,
                    Err(heard::Halt::Stopped) => return Ok(()),
                    Err(heard::Halt::Gone) => return Err(gone()),
                };
                if let Some(seconds) = wait_seconds(&said) {
                    wait = Some(seconds);
                    break;
                }
            }
        }
        let Some(seconds) = wait else {
            return Err(format!(
                "stance {}: the game did not show it taken.",
                wanted.as_str()
            ));
        };
        wait_out(handle, seconds, stopped).await;
    }
    Err(format!(
        "stance {}: the game kept saying wait.",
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
    /// waited out, and the send, a cast roundtime or not.
    #[test]
    fn the_stance_rules_from_the_clock_and_the_bar() {
        use Stance::{Defensive, Guarded, Offensive};
        assert_eq!(next_move(Some(Offensive), Offensive, None), Move::Done);
        assert_eq!(
            next_move(Some(Offensive), Defensive, Some(true)),
            Move::WaitRoundtime
        );
        assert_eq!(next_move(None, Guarded, None), Move::Send);
        assert_eq!(
            next_move(Some(Offensive), Defensive, Some(false)),
            Move::Send
        );
        assert!(taken_as(Some(Defensive), Defensive, false));
        assert!(
            taken_as(Some(Guarded), Defensive, true),
            "guarded, set by the game in a cast roundtime"
        );
        assert!(!taken_as(Some(Guarded), Defensive, false));
        assert!(!taken_as(Some(Guarded), Offensive, true));
        let mut state = GameState::default();
        state.character.stance_percent = Some(99);
        assert_eq!(current(&state), Some(Defensive));
        state.character.stance_percent = None;
        state.character.stance = Some("guarded (80%)".to_owned());
        assert_eq!(current(&state), Some(Guarded));
    }
}
