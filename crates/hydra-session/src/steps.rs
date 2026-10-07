//! Commands and waits, as a key macro and an alias write them: commands cut
//! at each line break, empty pieces dropped, and a piece that is `s` and a
//! number of seconds (`s1.5`) a wait before the rest.

use std::time::Duration;

/// The longest a wait may be, so a slip of the finger (`s600`) does not
/// hold a character's commands for ten minutes.
pub const LONGEST_WAIT: Duration = Duration::from_mins(1);

/// One step: a command sent, or a wait before the rest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// A command sent.
    Line(String),
    /// A wait before the rest.
    Wait(Duration),
}

/// `text`'s commands and waits, in order: cut at each carriage return or
/// line feed, each piece trimmed, empty ones dropped.
///
/// # Errors
///
/// Why it cannot be sent, in words for the player: a wait too long, or
/// nothing to send.
pub fn steps(text: &str) -> Result<Vec<Step>, String> {
    let mut steps = Vec::new();
    for piece in text.split(['\r', '\n']).map(str::trim) {
        if piece.is_empty() {
            continue;
        }
        match wait(piece) {
            Some(wait) => steps.push(Step::Wait(wait?)),
            None => steps.push(Step::Line(piece.to_owned())),
        }
    }
    if !steps.iter().any(|step| matches!(step, Step::Line(_))) {
        return Err("it sends no command".to_owned());
    }
    Ok(steps)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_and_waits_in_order() {
        assert_eq!(
            steps("stance off\r\rprep 118\r s1.5 \ncast\r"),
            Ok(vec![
                Step::Line("stance off".to_owned()),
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
}
