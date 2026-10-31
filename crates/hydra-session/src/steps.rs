//! The chain language: what a macro, a key's send and an alias target are
//! made of, cut into steps.
//!
//! Pieces are cut at each comma, carriage return or line break, and each
//! is trimmed; an empty piece is dropped. A comma kept inside a command is
//! written `\,`: `'Hello\, friend`. Each piece is one of:
//!
//! - a command, sent as typed;
//! - `s1.5` -- a wait of so many seconds;
//! - `rt` -- wait until the roundtime is over; `ct` -- until the cast
//!   roundtime is over (both on the model's clock);
//! - a behaviour word, one of [`BEHAVIOURS`]: a command Hydra carries out
//!   with intelligence, reading the model before it sends and the game
//!   after. `stance offensive` sends nothing when the character already
//!   stands there.
//!
//! The reading is here; the running is the session's (`run_steps`).

use std::time::Duration;

/// The longest a wait may be, so a slip of the finger (`s600`) does not
/// hold a character's commands for ten minutes.
pub const LONGEST_WAIT: Duration = Duration::from_mins(1);

/// The words Hydra carries out itself, each the first word of its piece:
/// `weapon` only before an assault ([`crate::behaviour::assault`]).
pub const BEHAVIOURS: [&str; 2] = ["stance", "weapon"];

/// One step: a command sent, a wait, or a behaviour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// A command sent.
    Line(String),
    /// A wait before the rest.
    Wait(Duration),
    /// Wait for the roundtime to end.
    Roundtime,
    /// Wait for the cast roundtime to end.
    Casttime,
    /// A behaviour: its word, and the rest of its piece.
    Behaviour {
        /// The word, lower case: `stance`.
        word: String,
        /// What follows it, trimmed: `offensive`.
        rest: String,
    },
}

impl Step {
    /// Whether this step sends something to the game, so a chain of it
    /// alone is not nothing.
    #[must_use]
    pub fn sends(&self) -> bool {
        matches!(self, Step::Line(_) | Step::Behaviour { .. })
    }
}

/// `text`'s pieces, cut at each comma, carriage return or line feed that
/// is not escaped, each trimmed, empty ones dropped; `\,` is a comma kept.
/// A comma inside double quotes or brackets is kept too: a Lich command's
/// Ruby, `;e cast(901, "a rat")`, is one piece. A speech apostrophe is no
/// quote.
#[must_use]
pub fn pieces(text: &str) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut piece = String::new();
    let mut letters = text.chars().peekable();
    let mut depth: u32 = 0;
    let mut quoted = false;
    while let Some(letter) = letters.next() {
        match letter {
            '\\' if letters.peek() == Some(&',') => {
                letters.next();
                piece.push(',');
            }
            ',' if depth == 0 && !quoted => {
                pieces.push(std::mem::take(&mut piece));
            }
            '\r' | '\n' => {
                pieces.push(std::mem::take(&mut piece));
                depth = 0;
                quoted = false;
            }
            letter => {
                match letter {
                    '"' => quoted = !quoted,
                    '(' | '[' | '{' if !quoted => depth += 1,
                    ')' | ']' | '}' if !quoted => depth = depth.saturating_sub(1),
                    _ => {}
                }
                piece.push(letter);
            }
        }
    }
    pieces.push(piece);
    pieces
        .into_iter()
        .map(|piece| piece.trim().to_owned())
        .filter(|piece| !piece.is_empty())
        .collect()
}

/// `text`'s steps, in order.
///
/// # Errors
///
/// Why it cannot be sent, in words for the player: a wait too long, or
/// nothing to send.
pub fn steps(text: &str) -> Result<Vec<Step>, String> {
    let mut steps = Vec::new();
    for piece in pieces(text) {
        steps.push(step(&piece)?);
    }
    if !steps.iter().any(Step::sends) {
        return Err("it sends no command".to_owned());
    }
    Ok(steps)
}

/// One trimmed, non-empty piece as its step.
fn step(piece: &str) -> Result<Step, String> {
    if let Some(wait) = wait(piece) {
        return Ok(Step::Wait(wait?));
    }
    match piece.to_ascii_lowercase().as_str() {
        "rt" => return Ok(Step::Roundtime),
        "ct" => return Ok(Step::Casttime),
        _ => {}
    }
    let (word, rest) = piece
        .split_once(char::is_whitespace)
        .map_or((piece, ""), |(word, rest)| (word, rest.trim()));
    let word = word.to_ascii_lowercase();
    if BEHAVIOURS.contains(&word.as_str())
        && (word != "weapon" || crate::behaviour::assault::find(rest).is_some())
    {
        return Ok(Step::Behaviour {
            word,
            rest: rest.to_owned(),
        });
    }
    Ok(Step::Line(piece.to_owned()))
}

/// `piece` as a wait, when it is one: `s` and a number of seconds, from a
/// moment to [`LONGEST_WAIT`].
#[must_use]
pub fn wait(piece: &str) -> Option<Result<Duration, String>> {
    let seconds: f32 = piece.strip_prefix(['s', 'S'])?.parse().ok()?;
    let wait = Duration::try_from_secs_f32(seconds)
        .ok()
        .filter(|wait| *wait <= LONGEST_WAIT && !wait.is_zero());
    Some(wait.ok_or_else(|| {
        format!(
            "`{piece}` waits from a moment to {} seconds",
            LONGEST_WAIT.as_secs()
        )
    }))
}

/// `steps` read back as a sentence, for the editor to show what a chain
/// will do: `stance offensive, then wait for roundtime, then weapon
/// barrage`.
#[must_use]
pub fn said(steps: &[Step]) -> String {
    steps
        .iter()
        .map(|step| match step {
            Step::Line(line) => line.clone(),
            Step::Wait(wait) => format!("wait {} s", wait.as_secs_f32()),
            Step::Roundtime => "wait for roundtime".to_owned(),
            Step::Casttime => "wait for cast roundtime".to_owned(),
            Step::Behaviour { word, rest } if rest.is_empty() => word.clone(),
            Step::Behaviour { word, rest } => format!("{word} {}", behaviour_said(word, rest)),
        })
        .collect::<Vec<_>>()
        .join(", then ")
}

/// A behaviour word's rest, in full: `stance off` reads as `stance
/// offensive`; what does not read is left as written.
fn behaviour_said(word: &str, rest: &str) -> String {
    match word {
        "stance" => hydra_model::state::character::stance::Stance::parse(rest)
            .map_or_else(|| rest.to_owned(), |stance| stance.as_str().to_owned()),
        _ => rest.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_and_waits_in_order() {
        assert_eq!(
            steps("stance off\r\rprep 118\r s1.5 \ncast\r"),
            Ok(vec![
                Step::Behaviour {
                    word: "stance".to_owned(),
                    rest: "off".to_owned()
                },
                Step::Line("prep 118".to_owned()),
                Step::Wait(Duration::from_millis(1500)),
                Step::Line("cast".to_owned()),
            ])
        );
        assert!(steps("s1\r  \r").is_err(), "a wait alone sends nothing");
        assert!(steps("look\rs61").is_err(), "a wait too long");
        assert!(steps("look\rs0").is_err(), "a wait of nothing");
        // `s` with no number is a command: the game's south.
        assert_eq!(steps("s"), Ok(vec![Step::Line("s".to_owned())]));
    }

    /// A comma cuts as a line break does; `\,` keeps one; `rt` and `ct`
    /// wait on the clock; a behaviour word is its own step; a chain of
    /// waits alone sends nothing.
    #[test]
    fn commas_cut_and_the_clock_words_and_behaviours_are_read() {
        assert_eq!(
            steps("Stance Off, rt, weapon barrage, CT, 'Hello\\, friend ,s2"),
            Ok(vec![
                Step::Behaviour {
                    word: "stance".to_owned(),
                    rest: "Off".to_owned()
                },
                Step::Roundtime,
                Step::Behaviour {
                    word: "weapon".to_owned(),
                    rest: "barrage".to_owned()
                },
                Step::Casttime,
                Step::Line("'Hello, friend".to_owned()),
                Step::Wait(Duration::from_secs(2)),
            ])
        );
        // `weapon` before anything but an assault is a command.
        assert_eq!(
            steps("weapon pindown"),
            Ok(vec![Step::Line("weapon pindown".to_owned())])
        );
        assert_eq!(pieces("a,,b\\,c, "), ["a", "b,c"]);
        // Inside brackets or double quotes a comma is kept: a Lich command's
        // Ruby; a speech apostrophe is no quote, so `'Hello, friend` cuts
        // unless written `\,`.
        assert_eq!(
            pieces(";e cast(901, \"a, rat\"), look"),
            [";e cast(901, \"a, rat\")", "look"]
        );
        assert_eq!(
            pieces("say \"one, two\", look"),
            ["say \"one, two\"", "look"]
        );
        assert_eq!(pieces("'Hello, friend"), ["'Hello", "friend"]);
        assert!(steps("rt, s1, ct").is_err(), "nothing sent");
        assert_eq!(
            said(&steps("stance off, rt, weapon barrage").unwrap()),
            "stance offensive, then wait for roundtime, then weapon barrage",
            "the stance's word in full"
        );
    }
}
