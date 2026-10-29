//! The two lines the game says on a day's first login, read.
//!
//! ```text
//! Thank you for logging into GemStone IV for 2 consecutive days! [1 login bridge expended.]
//! You have earned the following reward: 1 Random Magical Crystal!  You may use the BOOST command to access this reward!
//! ```
//!
//! The first day of a streak has no count (`Thank you for logging into
//! GemStone IV!`), and the bracketed bridge note comes only when a missed
//! day was covered.

/// What the thank-you line told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Thanks {
    /// The consecutive days the game counted; none when it counted none.
    pub streak: Option<i64>,
    /// The login bridges it said it used.
    pub bridges: Option<i64>,
}

const THANKS: &str = "Thank you for logging into ";
const REWARD: &str = "You have earned the following reward: ";

/// The thank-you line, read; `None` for any other line.
#[must_use]
pub fn thanks(line: &str) -> Option<Thanks> {
    let rest = line.trim().strip_prefix(THANKS)?;
    Some(Thanks {
        streak: number_before(rest, " consecutive day"),
        bridges: number_before(rest, " login bridge"),
    })
}

/// The reward the reward line names, without the game's hint about how to
/// use it; `None` for any other line.
#[must_use]
pub fn reward(line: &str) -> Option<String> {
    let rest = line.trim().strip_prefix(REWARD)?;
    let named = rest.split_once('!').map_or(rest, |(named, _)| named);
    // A bounty boost's line says it twice: `You have earned the following
    // reward: You have been awarded 2 Bounty Boosts!`
    let named = named.trim();
    let named = named
        .strip_prefix("You have been awarded ")
        .unwrap_or(named);
    (!named.is_empty()).then(|| named.to_owned())
}

/// The whole number just before `marker` in `text`.
fn number_before(text: &str, marker: &str) -> Option<i64> {
    let before = text.get(..text.find(marker)?)?;
    let digits = before.rsplit(|c: char| !c.is_ascii_digit()).next()?;
    digits.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_streak_is_counted() {
        assert_eq!(
            thanks("Thank you for logging into GemStone IV for 2 consecutive days!"),
            Some(Thanks {
                streak: Some(2),
                bridges: None
            })
        );
        assert_eq!(
            thanks("Thank you for logging into GemStone IV for 20 consecutive days!")
                .and_then(|t| t.streak),
            Some(20)
        );
    }

    #[test]
    fn the_first_day_has_no_count() {
        assert_eq!(
            thanks("Thank you for logging into GemStone IV!"),
            Some(Thanks {
                streak: None,
                bridges: None
            })
        );
    }

    #[test]
    fn a_bridge_is_noted() {
        assert_eq!(
            thanks(
                "Thank you for logging into GemStone IV for 2 consecutive days! [1 login bridge expended.]"
            ),
            Some(Thanks {
                streak: Some(2),
                bridges: Some(1)
            })
        );
    }

    #[test]
    fn the_reward_is_named_without_its_hint() {
        assert_eq!(
            reward(
                "You have earned the following reward: 1 Random Magical Crystal!  You may use the BOOST command to access this reward!"
            )
            .as_deref(),
            Some("1 Random Magical Crystal")
        );
        assert_eq!(
            reward("You have earned the following reward: 500 fame!").as_deref(),
            Some("500 fame")
        );
        assert_eq!(
            reward(
                "You have earned the following reward: 2 activations of 15 minute Urchin Guide Access!  You may use the BOOST command to access this reward!"
            )
            .as_deref(),
            Some("2 activations of 15 minute Urchin Guide Access")
        );
    }

    #[test]
    fn other_lines_are_neither() {
        for line in [
            "You have outstanding SimuCoin purchases to receive.",
            "Obvious exits: none",
            "",
        ] {
            assert_eq!(thanks(line), None, "{line}");
            assert_eq!(reward(line), None, "{line}");
        }
    }
}
