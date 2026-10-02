//! One command line, checked before it is sent: typed, bound to a key, or
//! filled into the input.
//!
//! Blueprint: Cena's `cena-ui/src/input.rs`, its `validate_line` alone; the
//! wire's session and request checks stay with the wire that was left out.

use std::fmt;

/// Longest accepted command line, in UTF-8 bytes.
pub const MAX_COMMAND_BYTES: usize = 4096;

/// Why [`validate_line`] refused a line; `Display` gives the rule broken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputError {
    /// The line is empty or only whitespace.
    EmptyCommand,
    /// The line exceeds [`MAX_COMMAND_BYTES`].
    CommandTooLong,
    /// The line contains CR, LF or NUL, so could send more than one command.
    MultipleLines,
}

impl fmt::Display for InputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::EmptyCommand => "command must contain non-whitespace text",
            Self::CommandTooLong => "command exceeds 4096 UTF-8 bytes",
            Self::MultipleLines => "command must not contain CR, LF or NUL",
        })
    }
}

impl std::error::Error for InputError {}

/// Validate one command line: no longer than [`MAX_COMMAND_BYTES`], one
/// line (no CR, LF or NUL, which could send more than one command), and not
/// blank.
///
/// # Errors
/// Returns why it is not one command.
pub fn validate_line(line: &str) -> Result<(), InputError> {
    if line.len() > MAX_COMMAND_BYTES {
        return Err(InputError::CommandTooLong);
    }
    if line.contains(['\r', '\n', '\0']) {
        return Err(InputError::MultipleLines);
    }
    if line.trim().is_empty() {
        return Err(InputError::EmptyCommand);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CR, LF and NUL, too long, and blank are each refused.
    #[test]
    fn a_line_is_one_command() {
        assert_eq!(validate_line("look"), Ok(()));
        for two in ["look\nkill", "stand\r", "x\0"] {
            assert_eq!(
                validate_line(two),
                Err(InputError::MultipleLines),
                "{two:?}"
            );
        }
        let long = "x".repeat(MAX_COMMAND_BYTES + 1);
        assert_eq!(validate_line(&long), Err(InputError::CommandTooLong));
        assert_eq!(validate_line("   "), Err(InputError::EmptyCommand));
    }
}
