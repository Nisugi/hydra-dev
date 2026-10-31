//! `<assault>`, sent as `weapon <assault>`: a weapon assault, whose strikes come a few at a
//! time over several seconds, each round with its own roundtime. The chain
//! goes on when the assault is over, not when it begins.
//!
//! 1. Not usable -- not known, not affordable, cooling down unless a buff
//!    waives it, overexerted -- the chain stops and says why, and nothing
//!    is sent. What Hydra does not yet know does not stop it.
//! 2. Roundtime and cast roundtime are waited out.
//! 3. Sent, the lines are heard until one ends it (`assaults.tsv`): its own
//!    last line, or one that ends any assault, the chain going on; a
//!    refusal, the chain stopping with the game's words. The roundtime
//!    after each round of strikes ends nothing.
//! 4. `...wait`: waited out and sent again, at most
//!    [`SENT_AGAIN`] times. `You don't seem to be
//!    able to move to do that.`: sent once more if the character can move
//!    again within ten seconds.
//! 5. Only the chain waits. Every other command -- typed, another macro,
//!    a click, Lich -- goes to the game as ever, and the game decides
//!    whether it ends the assault; the chain hears the line it says.
//! 6. Written `weapon barrage`, an assault is the command as written,
//!    none of this done.
//! 7. `.stop` stops the wait with the chain. No end in [`HEARD_FOR`], the
//!    chain stops and says so.

use std::sync::OnceLock;
use std::time::Duration;

use hydra_model::state::character::vocabulary::PsmCategory;
use regex::Regex;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use super::heard::{Halt, Heard, SENT_AGAIN, wait_out, wait_seconds};
use crate::command::SessionHandle;

/// The table: every assault and the lines that answer one.
const ASSAULTS: &str = include_str!("assaults.tsv");

/// How long an assault is given to end.
pub const HEARD_FOR: Duration = Duration::from_secs(20);
/// How long a character that could not move is given to move again.
const MOVES_WITHIN: Duration = Duration::from_secs(10);

/// What a line says of an assault under way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// It is over, or never began: the chain goes on.
    Ended,
    /// The game would not: the chain stops.
    Refused,
    /// Not yet, for so many seconds: sent again after.
    Wait(u32),
    /// The character could not move.
    Moved,
    /// The character can move again.
    Recovered,
}

/// One assault, with the lines that answer it.
#[derive(Debug)]
pub struct Assault {
    /// Its mnemonic: `barrage`.
    pub mnemonic: String,
    /// Its name as the game says it: `Guardant Thrusts`.
    pub name: String,
    lines: Vec<(Answer, Regex)>,
}

impl Assault {
    /// What `line` says of this assault, if anything.
    #[must_use]
    pub fn answer(&self, line: &str) -> Option<Answer> {
        if let Some(seconds) = wait_seconds(line) {
            return Some(Answer::Wait(seconds));
        }
        self.lines
            .iter()
            .find(|(_, pattern)| pattern.is_match(line))
            .map(|(answer, _)| *answer)
    }
}

/// Every assault the table holds.
fn every() -> &'static [Assault] {
    static EVERY: OnceLock<Vec<Assault>> = OnceLock::new();
    EVERY.get_or_init(|| read(ASSAULTS))
}

/// `table` read: a row that does not read is left out.
fn read(table: &str) -> Vec<Assault> {
    let rows: Vec<[&str; 3]> = table
        .lines()
        .map(|line| line.trim_end_matches('\r'))
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| {
            let mut cells = line.splitn(3, '\t');
            Some([cells.next()?, cells.next()?, cells.next()?])
        })
        .collect();
    rows.iter()
        .filter(|[kind, ..]| *kind == "name")
        .map(|[_, mnemonic, name]| {
            let lines = rows
                .iter()
                .filter(|[_, technique, _]| *technique == "*" || technique == mnemonic)
                .filter_map(|[kind, _, pattern]| {
                    let answer = match *kind {
                        "end" => Answer::Ended,
                        "refusal" => Answer::Refused,
                        "moved" => Answer::Moved,
                        "recovered" => Answer::Recovered,
                        _ => return None,
                    };
                    let pattern = pattern.replace("{name}", &regex::escape(name));
                    Regex::new(&pattern).ok().map(|pattern| (answer, pattern))
                })
                .collect();
            Assault {
                mnemonic: (*mnemonic).to_owned(),
                name: (*name).to_owned(),
                lines,
            }
        })
        .collect()
}

/// The assault `text` begins with: `barrage #123`.
#[must_use]
pub fn find(text: &str) -> Option<&'static Assault> {
    let word = text.split_whitespace().next()?;
    every()
        .iter()
        .find(|assault| assault.mnemonic.eq_ignore_ascii_case(word))
}

/// Why `assault` cannot be used now, from what the model knows; `None`
/// when nothing known stops it.
fn unusable(state: &hydra_model::GameState, assault: &Assault) -> Option<String> {
    let can = state.psm_availability(PsmCategory::Weapon, &assault.mnemonic);
    let name = &assault.name;
    if can.known == Some(false) {
        return Some(format!("{name} is not one of your weapon techniques."));
    }
    if can.overexerted == Some(true) {
        return Some(format!("{name}: you are overexerted."));
    }
    if can.cooling == Some(true) && !can.cooldown_waived {
        return Some(format!("{name} is cooling down."));
    }
    if can.affordable == Some(false) {
        let cost = can.cost.map_or(String::new(), |cost| {
            format!(": it costs {} {}", cost.amount, cost.gauge.bar())
        });
        return Some(format!("{name}: not enough to spend{cost}."));
    }
    None
}

/// `rest`, the assault `assault` and its target, carried out on `handle`; stopped
/// by `stopped`.
///
/// # Errors
///
/// Why the chain stops: said when `Some`, quietly when `None` (stopped).
pub async fn run(
    handle: &SessionHandle,
    assault: &Assault,
    rest: &str,
    stopped: &CancellationToken,
) -> Result<(), Option<String>> {
    let gone = || Some("the character is gone.".to_owned());
    let state = handle.snapshot().await.ok_or_else(gone)?.state;
    if let Some(why) = unusable(&state, assault) {
        return Err(Some(why));
    }
    carried_out(handle, assault, rest, stopped)
        .await
        .map_err(|halt| match halt {
            Halted::Said(why) => Some(why),
            Halted::Stopped => None,
            Halted::Gone => gone(),
        })
}

/// How a run of an assault ended, short of its end.
enum Halted {
    /// With the game's words, or Hydra's.
    Said(String),
    /// Stopped: `.stop`.
    Stopped,
    /// The character is gone.
    Gone,
}

impl From<Halt> for Halted {
    fn from(halt: Halt) -> Self {
        match halt {
            Halt::Stopped => Self::Stopped,
            Halt::Gone => Self::Gone,
        }
    }
}

/// Sent and heard to its end.
async fn carried_out(
    handle: &SessionHandle,
    assault: &Assault,
    rest: &str,
    stopped: &CancellationToken,
) -> Result<(), Halted> {
    let line = format!("weapon {rest}");
    let mut waits = 0;
    let mut moved_again = false;
    loop {
        handle.clock_clear(stopped, false).await;
        handle.clock_clear(stopped, true).await;
        if stopped.is_cancelled() {
            return Err(Halted::Stopped);
        }
        let mut heard = Heard::from_now(handle).await.ok_or(Halted::Gone)?;
        let _ = handle.send_as_typed(&line).await;
        let by = Instant::now() + HEARD_FOR;
        let (answer, said) = loop {
            let Some(said) = heard.next(by, stopped).await? else {
                return Err(Halted::Said(format!(
                    "{}: no end heard in {} seconds.",
                    assault.name,
                    HEARD_FOR.as_secs()
                )));
            };
            match assault.answer(&said) {
                Some(Answer::Ended) => return Ok(()),
                Some(Answer::Refused) => return Err(Halted::Said(said)),
                Some(answer @ (Answer::Wait(_) | Answer::Moved)) => break (answer, said),
                Some(Answer::Recovered) | None => {}
            }
        };
        if let Answer::Wait(seconds) = answer {
            waits += 1;
            if waits > SENT_AGAIN {
                return Err(Halted::Said(said));
            }
            wait_out(handle, seconds, stopped).await;
        } else {
            if moved_again || !recovers(&mut heard, assault, stopped).await? {
                return Err(Halted::Said(said));
            }
            moved_again = true;
        }
    }
}

/// Whether the character can move again within ten seconds.
async fn recovers(
    heard: &mut Heard,
    assault: &Assault,
    stopped: &CancellationToken,
) -> Result<bool, Halted> {
    let by = Instant::now() + MOVES_WITHIN;
    while let Some(said) = heard.next(by, stopped).await? {
        if assault.answer(&said) == Some(Answer::Recovered) {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests;
