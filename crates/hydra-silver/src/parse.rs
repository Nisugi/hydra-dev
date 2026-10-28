//! The lines that state silver moving or bounty points earned, read.
//!
//! The bank's teller, on a deposit of coins or notes:
//!
//! ```text
//! You deposit 7,800 silvers into your account.  The teller carefully records the transaction and says, "Thank you, Sugiin.  This brings your total to 8,096,946 silvers.  Have a nice day!"
//! You hand your notes to the teller, who glances over each one and scribbles the amounts in a book.  She says, "They add up to 112,584 silvers, bringing your account balance up to 622,900,288."
//! You hand over your notes to the teller, who nods, carefully recording each amount.  She says, "That's a total of 15,331 silvers, bringing your balance to 637,882 silvers."
//! ```
//!
//! On a withdrawal of coins, or of a note, whose amount the line does not
//! say:
//!
//! ```text
//! The teller scribbles the transaction into a book and hands you 1,909 silvers.
//! The teller carefully records the transaction, hands you 8,000 silvers, and says, "This brings your total to 8,089,146 silvers."
//! The teller taps her quill thoughtfully on the counter and says, "I'll have to give you a Mist Harbor promissory note for that amount."  She scribbles something onto a blank note and hands it to you, saying, "There's a 0 silver surcharge in addition to that.  Your remaining balance is 620,394,399.  Have fun spending it!"
//! The teller purses her lips and says, "Hmm, we will have to give you a Northwatch bond note for that amount."  The teller makes some marks on a blank note and hands it to you, saying "That is a 50 silver surcharge.  Have a nice day."
//! ```
//!
//! A locksmith's attendant, on a box left in the pool; and the bounty
//! office, on a task done:
//!
//! ```text
//! The attendant takes your strongbox and says, "Your tip of 300 silvers has been recorded, and the 2,536 silver fee has been collected.  We'll get someone on that right away."
//! [You have earned 1609 bounty points, 770 experience points, and 1983 silver.]
//! ```

use hydra_ledger::TransactionKind;

/// What one line stated: a kind and its amount. A line can state two
/// (a tip and a fee; a scrip's amount and its fee).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stated {
    /// What moved.
    pub kind: TransactionKind,
    /// How much.
    pub amount: i64,
}

const fn stated(kind: TransactionKind, amount: i64) -> Stated {
    Stated { kind, amount }
}

/// What a teller's, an attendant's or the bounty office's line stated;
/// nothing for any other line. A note withdrawal states only its
/// surcharge: its amount is the `withdraw` typed, [`withdraw_typed`].
#[must_use]
pub fn line(line: &str) -> Vec<Stated> {
    use TransactionKind::{Bounty, Deposit, Fee, Tip, Withdrawal};
    let line = line.trim();
    let mut found = Vec::new();
    if line.starts_with("You deposit ") {
        if let Some(n) =
            number_after(line, "You deposit ").or_else(|| number_after(line, "note worth "))
        {
            found.push(stated(Deposit, n));
        }
    } else if let Some(n) = number_after(line, "They add up to ")
        .or_else(|| number_after(line, "That's a total of "))
        .or_else(|| number_after(line, "That's ").filter(|_| line.contains("to your account")))
    {
        found.push(stated(Deposit, n));
    } else if line.starts_with("The teller")
        && let Some(n) = number_after(line, "hands you ")
    {
        found.push(stated(Withdrawal, n));
    } else if let Some(n) = number_after(line, "Very well, a withdrawal of ") {
        found.push(stated(Withdrawal, n));
    } else if let Some(n) = number_after(line, "I have a bill of ")
        && (line.contains("presented by your creditors") || line.contains("pay immediately"))
    {
        found.push(stated(Withdrawal, n));
    } else if let Some(n) = number_after(line, "scrip for ") {
        found.push(stated(Withdrawal, n));
        if let Some(fee) = number_after(line, ", with a ") {
            found.push(stated(Fee, fee));
        }
    } else if is_note_withdrawal(line) {
        if let Some(fee) = number_before(line, " silver surcharge")
            && fee > 0
        {
            found.push(stated(Fee, fee));
        }
    } else if let Some(n) = number_after(line, "[You have earned ")
        && line.contains(" bounty point")
    {
        found.push(stated(Bounty, n));
    } else if let Some(fee) = number_before(line, " silver fee has been collected") {
        if let Some(tip) = number_after(line, "Your tip of ") {
            found.push(stated(Tip, tip));
        }
        found.push(stated(Fee, fee));
    }
    found
}

/// Whether `line` is a note withdrawal: the teller writing a note for the
/// amount asked, which the line never states.
#[must_use]
pub fn is_note_withdrawal(line: &str) -> bool {
    let line = line.trim();
    line.starts_with("The teller")
        && line.contains("for that amount")
        && line.contains(" silver surcharge")
}

/// The amount a typed `withdraw` line asks for: `withdraw 5139`,
/// `WITHDRAW 10,000 silvers`. `None` for any other line.
#[must_use]
pub fn withdraw_typed(line: &str) -> Option<i64> {
    let mut words = line.split_whitespace();
    let word = words.next()?;
    if !word.eq_ignore_ascii_case("withdraw") {
        return None;
    }
    number(words.next()?)
}

/// The whole number right after `marker` in `text`, commas allowed.
fn number_after(text: &str, marker: &str) -> Option<i64> {
    let at = text.find(marker)? + marker.len();
    let rest = text.get(at..)?;
    let end = rest
        .find(|c: char| !c.is_ascii_digit() && c != ',')
        .unwrap_or(rest.len());
    number(rest.get(..end)?)
}

/// The whole number just before `marker` in `text`, commas allowed.
fn number_before(text: &str, marker: &str) -> Option<i64> {
    let before = text.get(..text.find(marker)?)?;
    let digits = before
        .rsplit(|c: char| !c.is_ascii_digit() && c != ',')
        .next()?;
    number(digits)
}

/// Digits with commas as a number; `None` for anything else, or no digits.
fn number(digits: &str) -> Option<i64> {
    let plain: String = digits.chars().filter(|c| *c != ',').collect();
    plain.parse().ok()
}

#[cfg(test)]
mod tests {
    use TransactionKind::{Bounty, Deposit, Fee, Tip, Withdrawal};

    use super::*;

    #[test]
    fn coins_deposited() {
        assert_eq!(
            line(
                "You deposit 7,800 silvers into your account.  The teller carefully records the transaction and says, \"Thank you, Sugiin.  This brings your total to 8,096,946 silvers.  Have a nice day!\""
            ),
            vec![stated(Deposit, 7800)]
        );
    }

    #[test]
    fn notes_deposited_both_ways_the_tellers_say_it() {
        assert_eq!(
            line(
                "You hand your notes to the teller, who glances over each one and scribbles the amounts in a book.  She says, \"They add up to 112,584 silvers, bringing your account balance up to 622,900,288.\""
            ),
            vec![stated(Deposit, 112_584)]
        );
        assert_eq!(
            line(
                "You hand over your notes to the teller, who nods, carefully recording each amount.  She says, \"That's a total of 15,331 silvers, bringing your balance to 637,882 silvers.\""
            ),
            vec![stated(Deposit, 15_331)]
        );
    }

    #[test]
    fn coins_withdrawn_both_ways_the_tellers_say_it() {
        assert_eq!(
            line("The teller scribbles the transaction into a book and hands you 1,909 silvers."),
            vec![stated(Withdrawal, 1909)]
        );
        assert_eq!(
            line(
                "The teller carefully records the transaction, hands you 8,000 silvers, and says, \"This brings your total to 8,089,146 silvers.\""
            ),
            vec![stated(Withdrawal, 8000)]
        );
    }

    #[test]
    fn a_pawnbroker_s_coins_are_not_a_withdrawal() {
        assert!(
            line(
                "The pawnbroker takes your ayanad crystal, glances at it briefly, then hands you 81 silver coins."
            )
            .is_empty()
        );
    }

    #[test]
    fn a_note_states_only_its_surcharge() {
        let mist = "The teller taps her quill thoughtfully on the counter and says, \"I'll have to give you a Mist Harbor promissory note for that amount.\"  She scribbles something onto a blank note and hands it to you, saying, \"There's a 0 silver surcharge in addition to that.  Your remaining balance is 620,394,399.  Have fun spending it!\"";
        assert!(line(mist).is_empty());
        assert!(is_note_withdrawal(mist));
        let bond = "The teller purses her lips and says, \"Hmm, we will have to give you a Northwatch bond note for that amount.\"  The teller makes some marks on a blank note and hands it to you, saying \"That is a 50 silver surcharge.  Have a nice day.\"";
        assert_eq!(line(bond), vec![stated(Fee, 50)]);
        assert!(is_note_withdrawal(bond));
    }

    #[test]
    fn scrip_states_its_amount_and_fee() {
        assert_eq!(
            line(
                "The teller hands you a scrip for 10,000 silvers, with a 100 silver fee for the scrip."
            ),
            vec![stated(Withdrawal, 10_000), stated(Fee, 100)]
        );
    }

    #[test]
    fn a_creditor_s_bill_is_taken_from_the_account() {
        assert_eq!(
            line(
                "The teller says, \"I have a bill of 2,000 silvers presented by your creditors.\""
            ),
            vec![stated(Withdrawal, 2000)]
        );
    }

    #[test]
    fn a_locksmith_s_tip_and_fee() {
        assert_eq!(
            line(
                "The attendant takes your strongbox and says, \"Your tip of 300 silvers has been recorded, and the 2,536 silver fee has been collected.  We'll get someone on that right away.\""
            ),
            vec![stated(Tip, 300), stated(Fee, 2536)]
        );
    }

    #[test]
    fn bounty_points_earned() {
        assert_eq!(
            line("[You have earned 1609 bounty points, 770 experience points, and 1983 silver.]"),
            vec![stated(Bounty, 1609)]
        );
    }

    #[test]
    fn a_withdraw_typed() {
        assert_eq!(withdraw_typed("withdraw 5139"), Some(5139));
        assert_eq!(withdraw_typed("WITHDRAW 10,000 silvers"), Some(10_000));
        assert_eq!(withdraw_typed("withdraw"), None);
        assert_eq!(withdraw_typed("deposit 5139"), None);
    }

    #[test]
    fn other_lines_state_nothing() {
        assert!(line("You have no acceptable notes to deposit here.").is_empty());
        assert!(
            line("Halfwhistle says, \"Very well, Nisugi.  I'll expedite your task reassignment.\"")
                .is_empty()
        );
    }
}
