//! Lines in, transactions heard out.
//!
//! A line reaches the watcher as the runs of text the parser cut it into;
//! it is assembled here and read when the line ends. The `withdraw` line
//! typed is kept, so the note the teller writes for it, which states no
//! amount, is recorded for the amount asked.

use hydra_ledger::{Stamp, Transaction, TransactionKind, Who};
use hydra_net::eastern;
use hydra_protocol::frame::TextFrame;

use crate::parse;

/// A transaction heard, before it has a time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heard {
    /// What moved.
    pub kind: TransactionKind,
    /// How much.
    pub amount: i64,
    /// The line that stated it, whole.
    pub line: String,
}

impl Heard {
    /// The ledger's row for it, heard at `stamp` by `who`, on the Eastern
    /// day `stamp` falls in.
    #[must_use]
    pub fn at(self, who: &Who, stamp: Stamp) -> Transaction {
        Transaction {
            who: who.clone(),
            stamp,
            day: eastern::format(eastern::date(stamp.at)),
            kind: self.kind,
            amount: self.amount,
            line: self.line,
        }
    }
}

/// Hears the game's lines, and the lines typed, and notes each transaction.
#[derive(Debug, Default)]
pub struct Watcher {
    /// The line being assembled.
    line: String,
    /// The amount the last `withdraw` typed asked for, until a note is
    /// written for it.
    asked: Option<i64>,
}

impl Watcher {
    /// A watcher that has heard nothing.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A line typed to the game. A `withdraw` is remembered for the note
    /// that may answer it.
    pub fn typed(&mut self, line: &str) {
        if let Some(amount) = parse::withdraw_typed(line) {
            self.asked = Some(amount);
        }
    }

    /// One run of text. The transactions it stated, when this run ended a
    /// line that stated any.
    pub fn hear(&mut self, text: &TextFrame) -> Vec<Heard> {
        self.line.push_str(&text.content);
        if !text.ends_line {
            return Vec::new();
        }
        let line = std::mem::take(&mut self.line);
        self.hear_line(&line)
    }

    /// One whole line. The transactions it stated.
    pub fn hear_line(&mut self, line: &str) -> Vec<Heard> {
        let line = line.trim();
        let mut heard: Vec<Heard> = parse::line(line)
            .into_iter()
            .map(|stated| Heard {
                kind: stated.kind,
                amount: stated.amount,
                line: line.to_owned(),
            })
            .collect();
        if parse::is_note_withdrawal(line)
            && let Some(amount) = self.asked.take()
        {
            heard.insert(
                0,
                Heard {
                    kind: TransactionKind::Withdrawal,
                    amount,
                    line: line.to_owned(),
                },
            );
        }
        heard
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
    fn a_line_split_across_runs_is_read_whole() {
        let mut watcher = Watcher::new();
        assert!(
            watcher
                .hear(&run("You deposit 7,800 silvers into ", false))
                .is_empty()
        );
        let heard = watcher.hear(&run("your account.  The teller nods.", true));
        assert_eq!(heard.len(), 1);
        assert_eq!(heard[0].kind, TransactionKind::Deposit);
        assert_eq!(heard[0].amount, 7800);
        assert_eq!(
            heard[0].line,
            "You deposit 7,800 silvers into your account.  The teller nods."
        );
    }

    #[test]
    fn a_note_is_recorded_for_the_withdraw_typed() {
        let bond = "The teller purses her lips and says, \"Hmm, we will have to give you a Northwatch bond note for that amount.\"  The teller makes some marks on a blank note and hands it to you, saying \"That is a 50 silver surcharge.  Have a nice day.\"";
        let mut watcher = Watcher::new();
        watcher.typed("withdraw 5139");
        let heard = watcher.hear_line(bond);
        assert_eq!(
            heard.iter().map(|h| (h.kind, h.amount)).collect::<Vec<_>>(),
            vec![
                (TransactionKind::Withdrawal, 5139),
                (TransactionKind::Fee, 50)
            ]
        );
        // The withdraw is spent: a second note with none asked is its fee alone.
        let again = watcher.hear_line(bond);
        assert_eq!(again.len(), 1);
        assert_eq!(again[0].kind, TransactionKind::Fee);
    }

    #[test]
    fn a_heard_row_falls_on_the_eastern_day() {
        let heard = Heard {
            kind: TransactionKind::Bounty,
            amount: 1609,
            line: "[You have earned 1609 bounty points, 770 experience points, and 1983 silver.]"
                .to_owned(),
        };
        let who = Who::new("prime", "Nisugi");
        // 1760000001 is 2025-10-09 08:53:21Z, the 9th Eastern.
        let row = heard.at(
            &who,
            Stamp {
                at: 1_760_000_001,
                game_time: None,
            },
        );
        assert_eq!(row.day, "2025-10-09");
        assert_eq!(row.amount, 1609);
        assert_eq!(row.who, who);
    }
}
