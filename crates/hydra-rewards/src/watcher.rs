//! Lines in, a reward heard out.
//!
//! The thank-you line comes first and the reward line right after it. The
//! watcher holds the first until the second comes, so a reward is one fact
//! with both lines whole. A line reaches it as the runs of text the parser
//! cut it into; it is assembled here, and read when the line ends.

use hydra_ledger::{Reward, Stamp, Who};
use hydra_net::eastern;
use hydra_protocol::frame::TextFrame;

use crate::parse::{self, Thanks};

/// A reward heard, before it has a time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heard {
    /// The streak the game counted, if it counted one.
    pub streak: Option<i64>,
    /// The login bridges it used.
    pub bridges: Option<i64>,
    /// The reward, as the game named it.
    pub reward: String,
    /// The thank-you line, whole; empty if the reward came without one.
    pub thanks: String,
    /// The reward line, whole.
    pub line: String,
}

impl Heard {
    /// The ledger's row for it, heard at `stamp` by `who`, on the Eastern
    /// day `stamp` falls in.
    #[must_use]
    pub fn at(self, who: &Who, stamp: Stamp) -> Reward {
        Reward {
            who: who.clone(),
            stamp,
            day: eastern::format(eastern::date(stamp.at)),
            streak: self.streak,
            bridges: self.bridges,
            reward: self.reward,
            thanks: self.thanks,
            line: self.line,
        }
    }
}

/// The row for a day whose reward the game had given before Hydra's login
/// came: nothing of it is known but the day. Empty reward, no lines.
#[must_use]
pub fn given_before(who: &Who, stamp: Stamp) -> Reward {
    Heard {
        streak: None,
        bridges: None,
        reward: String::new(),
        thanks: String::new(),
        line: String::new(),
    }
    .at(who, stamp)
}

/// Hears the game's lines and notes a login reward when one comes.
#[derive(Debug, Default)]
pub struct Watcher {
    /// The line being assembled.
    line: String,
    /// The thank-you line heard, waiting for its reward.
    thanks: Option<(Thanks, String)>,
}

impl Watcher {
    /// A watcher that has heard nothing.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// One run of text. A reward when this run ended the reward line.
    pub fn hear(&mut self, text: &TextFrame) -> Option<Heard> {
        self.line.push_str(&text.content);
        if !text.ends_line {
            return None;
        }
        let line = std::mem::take(&mut self.line);
        self.hear_line(&line)
    }

    /// One whole line. A reward when it is the reward line.
    pub fn hear_line(&mut self, line: &str) -> Option<Heard> {
        if let Some(thanks) = parse::thanks(line) {
            self.thanks = Some((thanks, line.trim().to_owned()));
            return None;
        }
        let reward = parse::reward(line)?;
        let (thanks, said) = self.thanks.take().unwrap_or((
            Thanks {
                streak: None,
                bridges: None,
            },
            String::new(),
        ));
        Some(Heard {
            streak: thanks.streak,
            bridges: thanks.bridges,
            reward,
            thanks: said,
            line: line.trim().to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(content: &str, ends_line: bool) -> TextFrame {
        TextFrame {
            content: content.to_owned(),
            stream: String::new(),
            style: hydra_protocol::frame::Style::default(),
            link: None,
            inner_link: None,
            ends_line,
        }
    }

    #[test]
    fn the_two_lines_are_one_reward() {
        let mut watcher = Watcher::new();
        assert_eq!(
            watcher.hear_line("Thank you for logging into GemStone IV for 2 consecutive days!"),
            None
        );
        let heard = watcher
            .hear_line(
                "You have earned the following reward: 1 Random Magical Crystal!  You may use the BOOST command to access this reward!",
            )
            .unwrap();
        assert_eq!(heard.streak, Some(2));
        assert_eq!(heard.reward, "1 Random Magical Crystal");
        assert!(heard.thanks.starts_with("Thank you"));
        // Taken: the next reward line stands alone.
        let alone = watcher
            .hear_line("You have earned the following reward: 500 fame!")
            .unwrap();
        assert_eq!(alone.streak, None);
        assert_eq!(alone.thanks, "");
    }

    #[test]
    fn a_line_in_runs_is_read_when_it_ends() {
        let mut watcher = Watcher::new();
        assert_eq!(
            watcher.hear(&run("You have earned the following reward: ", false)),
            None
        );
        assert_eq!(watcher.hear(&run("500 fame!", false)), None);
        let heard = watcher.hear(&run("", true)).unwrap();
        assert_eq!(heard.reward, "500 fame");
    }

    #[test]
    fn a_reward_is_filed_on_the_eastern_day() {
        let heard = Heard {
            streak: None,
            bridges: None,
            reward: "500 fame".to_owned(),
            thanks: String::new(),
            line: String::new(),
        };
        let who = Who::new("prime", "Nerten");
        let stamp = |at| Stamp {
            at,
            game_time: None,
        };
        let midnight = eastern::midnight((2026, 10, 13));
        assert_eq!(
            heard.clone().at(&who, stamp(midnight - 1)).day,
            "2026-10-12"
        );
        assert_eq!(heard.at(&who, stamp(midnight)).day, "2026-10-13");
    }
}
