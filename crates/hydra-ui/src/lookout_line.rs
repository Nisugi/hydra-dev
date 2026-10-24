//! The lookout's word on a line, as a preset the theme colours: a line it
//! found new (`hydra_lookout`). The story gives it to the line where it came
//! when the player asks for the mark, and to a line whose resolution stat
//! is absurd always, in the story and in the `lookout` stream.

use crate::run::StyledRun;

/// The preset of a line the lookout found new.
pub const PRESET: &str = "lookout";

/// The stream the lookout's lines are shown in.
pub const STREAM: &str = "lookout";

/// Mark `line` as the lookout's: every run of it without a preset of its
/// own takes [`PRESET`].
pub fn mark(line: &mut [StyledRun]) {
    for run in line.iter_mut().filter(|run| run.preset.is_none()) {
        run.preset = Some(PRESET.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Token;

    #[test]
    fn a_marked_line_is_coloured_as_the_lookout_s() {
        assert_eq!(crate::run::preset_token(PRESET), Some(Token::Lookout));
    }
}
