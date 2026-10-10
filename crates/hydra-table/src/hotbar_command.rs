//! `.hotbar <bar> <button>`: a hotbar's button pressed, from a macro, a
//! Lich alias or a script as well as typed.
//!
//! The hotbars are the play window's, and so is the pressing: the command
//! line only claims the line, so it never reaches the game, and the window,
//! which hears every line claimed, presses the button on its character's
//! hotbars and answers.

use std::sync::Arc;

use hydra_session::claimant::Claimed;

use crate::commands::Handler;

/// The `.hotbar` family.
pub(crate) fn family() -> Handler {
    Arc::new(move |line: &str, _| {
        let word = line.split_whitespace().next()?;
        word.eq_ignore_ascii_case("hotbar").then_some(Claimed::Done)
    })
}

#[cfg(test)]
mod tests {
    use hydra_session::Origin;

    use super::*;

    #[test]
    fn only_hotbar_is_claimed() {
        let family = family();
        assert_eq!(
            family("hotbar combat hide", Origin::Lich),
            Some(Claimed::Done)
        );
        assert_eq!(family("HOTBAR", Origin::Player), Some(Claimed::Done));
        assert_eq!(family("hotbars", Origin::Player), None);
        assert_eq!(family("quick combat", Origin::Player), None);
    }
}
