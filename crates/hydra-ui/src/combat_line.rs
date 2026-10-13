//! The combat reader's word on a line, as a preset the theme colours: a
//! flare, a status landing on the character, a killing blow. The reader has
//! already matched every line of the chunk its prompt closed
//! (`hydra_model::state::combat::marks`); the story gives each line it
//! named the preset of what it was, and matches nothing again.
//!
//! A preset carries the flare's or the status's name after a colon --
//! `flare:acid`, `status_you:stunned` -- and is coloured as its kind
//! ([`crate::run::preset_token`]). A killing blow is coloured as a creature's
//! death.

use hydra_model::state::combat::MarkKind;

use crate::run::StyledRun;

/// The preset of a flare.
pub const FLARE: &str = "flare";
/// The preset of a status landing on the character.
pub const STATUS_YOU: &str = "status_you";

/// The preset a line the combat reader marked takes.
#[must_use]
pub fn preset(kind: &MarkKind) -> String {
    match kind {
        MarkKind::Flare(name) => format!("{FLARE}:{name}"),
        MarkKind::StatusYou(name) => format!("{STATUS_YOU}:{name}"),
        MarkKind::Fatal => crate::creature_line::DEATH.to_owned(),
    }
}

/// Mark `line` as the combat reader found it was: every run of it without a
/// preset of its own takes `kind`'s.
pub fn mark(line: &mut [StyledRun], kind: &MarkKind) {
    let preset = preset(kind);
    for run in line.iter_mut().filter(|run| run.preset.is_none()) {
        run.preset = Some(preset.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Token;

    /// Each kind's preset is coloured as its kind, whatever it is named.
    #[test]
    fn each_mark_is_coloured_as_its_kind() {
        for (kind, token) in [
            (MarkKind::Flare("acid".to_owned()), Token::Flare),
            (MarkKind::StatusYou("stunned"), Token::StatusYou),
            (MarkKind::Fatal, Token::CreatureDeath),
        ] {
            assert_eq!(
                crate::run::preset_token(&preset(&kind)),
                Some(token),
                "{kind:?}"
            );
        }
        assert_eq!(preset(&MarkKind::Flare("acid".to_owned())), "flare:acid");
    }
}
