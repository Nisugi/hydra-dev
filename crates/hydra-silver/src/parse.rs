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
//! Silver found: a search or a mug of your own, the fossil charm's flies,
//! a box's coins gathered, and a bounty's reward, which also pays points:
//!
//! ```text
//! He had 686 silvers on him.
//! You rifle her pockets and discover 311 silvers!
//! You summon a swarm of corpse flies from your silvery fossil charm, which takes off in search of silvers.  They locate a stack of 153 coins on the ground, reclaiming them and returning to you.  The corpse flies retreat back inside the charm.
//! You gather the remaining 412 coins.
//! [You have earned 1609 bounty points, 770 experience points, and 1983 silver.]
//! ```
//!
//! Silver from a sale, the shop named; silver paid for a purchase or handed
//! to someone; a locksmith's attendant, on a box left in the pool:
//!
//! ```text
//! Cendadric takes your small statue, glances at it briefly, then hands you 1,021 silver coins.
//! The jeweler Etaenia takes the gold ingot, gives it a careful examination and hands you 4,500 silver for it.
//! The jeweler Etaenia removes the gems and hands you a Mist Harbor promissory note for 25,312 silvers.
//! The jeweler Etaenia takes the leather satchel, inspects the contents carefully, and removes the gems she is interested in.  She hands it back to you, along with 7,250 silver.
//! Poxy Pell takes the 2,000 silvers you offer in payment.
//! You hand Kilvath 500 silvers.
//! The attendant takes your strongbox and says, "Your tip of 300 silvers has been recorded, and the 2,536 silver fee has been collected.  We'll get someone on that right away."
//! ```
//!
//! Only your own lines are read: another character's search or charm is
//! told without an amount, or as theirs, and is theirs to record.

use hydra_ledger::TransactionKind;

/// What one line stated: a kind, its amount, and who was on the other
/// side when the line names them. A line can state two (a tip and a fee; a
/// bounty's points and its silver).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stated {
    /// What moved.
    pub kind: TransactionKind,
    /// How much.
    pub amount: i64,
    /// The shop or person on the other side, as the line names them.
    pub party: Option<String>,
    /// Whether the silver went to the ground as a pile of coins, as a
    /// search's or a mug's does, for the room to show next.
    pub drops_pile: bool,
}

/// The party named for silver the fossil charm's flies brought.
pub const CHARM: &str = "charm";

fn stated(kind: TransactionKind, amount: i64) -> Stated {
    Stated {
        kind,
        amount,
        party: None,
        drops_pile: false,
    }
}

fn with(kind: TransactionKind, amount: i64, party: &str) -> Stated {
    Stated {
        kind,
        amount,
        party: Some(party.trim().to_owned()),
        drops_pile: false,
    }
}

fn dropped(amount: i64, party: Option<&str>) -> Stated {
    Stated {
        kind: TransactionKind::Found,
        amount,
        party: party.map(str::to_owned),
        drops_pile: true,
    }
}

/// What a teller's, a shop's, an attendant's or the bounty office's line
/// stated; nothing for any other line. A note withdrawal states only its
/// surcharge: its amount is the `withdraw` typed, [`withdraw_typed`].
#[must_use]
pub fn line(line: &str) -> Vec<Stated> {
    use TransactionKind::{Bought, Bounty, Deposit, Fee, Found, Paid, Sold, Tip, Withdrawal};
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
        if let Some(silver) = number_before(line, " silver.]") {
            found.push(with(Found, silver, "bounty"));
        }
    } else if let Some(fee) = number_before(line, " silver fee has been collected") {
        if let Some(tip) = number_after(line, "Your tip of ") {
            found.push(stated(Tip, tip));
        }
        found.push(stated(Fee, fee));
    } else if (line.starts_with("He had ")
        || line.starts_with("She had ")
        || line.starts_with("It had "))
        && let Some(n) = number_after(line, " had ")
        && line.contains(" silvers on ")
    {
        found.push(dropped(n, None));
    } else if line.starts_with("You rifle ")
        && let Some(n) = number_after(line, "pockets and discover ")
    {
        found.push(dropped(n, Some("mug")));
    } else if line.starts_with("You summon a swarm of corpse flies")
        && let Some(n) = number_before(line, " coins on the ")
    {
        found.push(with(Found, n, CHARM));
    } else if let Some(n) = number_after(line, "You gather the remaining ")
        && line.contains(" coins from inside ")
    {
        found.push(with(Found, n, "box"));
    } else if let Some((party, _)) = line.split_once(" takes your ")
        && line.contains("glances at it briefly")
        && let Some(n) = number_after(line, "hands you ")
    {
        found.push(with(Sold, n, party));
    } else if let Some((party, _)) = line.split_once(" takes the ")
        && let Some(n) = number_after(line, "hands you ").filter(|_| line.contains(" for it."))
    {
        found.push(with(Sold, n, party));
    } else if let Some((party, _)) = line.split_once(" removes the gems and hands you a ")
        && let Some(n) = number_after(line, " for ")
    {
        found.push(with(Sold, n, party));
    } else if let Some((party, _)) = line.split_once(" takes the ")
        && let Some(n) = number_after(line, "along with ")
    {
        found.push(with(Sold, n, party));
    } else if let Some((party, rest)) = line.split_once(" takes the ")
        && rest.contains("you offer in payment")
        && let Some(n) = number_after(rest, "")
    {
        found.push(with(Bought, n, party));
    } else if let Some(rest) = line.strip_prefix("You hand ")
        && let Some((party, amount)) = rest.rsplit_once(' ')
        && amount.starts_with("silver")
        && let Some((party, digits)) = party.rsplit_once(' ')
        && let Some(n) = number(digits)
    {
        found.push(with(Paid, n, party));
    }
    found
}

/// Whether `line` is a pile of coins picked up by hand, which states no
/// amount: the pile's id, linked in the line, says whose it was.
#[must_use]
pub fn is_hand_pickup(line: &str) -> bool {
    line.trim() == "You pick up some silver coins."
}

/// Whether `line` is the searcher's own pile gathered as the search ends
/// (`You gather the remaining 412 coins.`): the search stated the silver
/// already, so the line is the pile taken and no more.
#[must_use]
pub fn is_own_gather(line: &str) -> bool {
    let line = line.trim();
    line.starts_with("You gather the remaining ")
        && line.ends_with(" coins.")
        && !line.contains(" from inside ")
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
    use TransactionKind::{Bought, Bounty, Deposit, Fee, Found, Paid, Sold, Tip, Withdrawal};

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
    fn a_bounty_pays_points_and_silver() {
        assert_eq!(
            line("[You have earned 1609 bounty points, 770 experience points, and 1983 silver.]"),
            vec![stated(Bounty, 1609), with(Found, 1983, "bounty")]
        );
    }

    #[test]
    fn silver_found_on_a_search_a_charm_and_in_a_box() {
        assert_eq!(line("He had 686 silvers on him."), vec![dropped(686, None)]);
        assert_eq!(
            line("You rifle her pockets and discover 311 silvers!"),
            vec![dropped(311, Some("mug"))]
        );
        assert!(line("In your hasty search, you don't find anything worth taking.").is_empty());
        assert_eq!(
            line("She had 450 silvers on her."),
            vec![dropped(450, None)]
        );
        assert_eq!(line("It had 61 silvers on it."), vec![dropped(61, None)]);
        assert_eq!(
            line(
                "You summon a swarm of corpse flies from your silvery fossil charm, which takes off in search of silvers.  They locate a stack of 153 coins on the ground, reclaiming them and returning to you.  The corpse flies retreat back inside the charm."
            ),
            vec![with(Found, 153, CHARM)]
        );
        assert_eq!(
            line(
                "You summon a swarm of corpse flies from your silvery fossil charm, which takes off in search of silvers.  They locate some loose 1,204 coins on the floor, reclaiming them and returning to you.  The corpse flies retreat back inside the charm."
            ),
            vec![with(Found, 1204, CHARM)]
        );
        assert_eq!(
            line("You gather the remaining 412 coins from inside your maoral strongbox."),
            vec![with(Found, 412, "box")]
        );
        // The searcher's own pile gathered: the search already stated it.
        assert!(line("You gather the remaining 412 coins.").is_empty());
    }

    #[test]
    fn another_s_search_or_charm_is_not_yours() {
        assert!(line("Zoleta searches a bloody halfling cannibal.").is_empty());
        assert!(
            line(
                "Nisugi summons a swarm of corpse flies from his silvery fossil charm, which takes off in search of silvers.  They locate a stack of 153 coins on the ground, reclaiming them and returning to him.  The corpse flies retreat back inside the charm."
            )
            .is_empty()
        );
        assert!(line("Nisugi picks up some silver coins.").is_empty());
    }

    #[test]
    fn a_sale_names_the_shop() {
        assert_eq!(
            line(
                "Cendadric takes your small statue, glances at it briefly, then hands you 1,021 silver coins."
            ),
            vec![with(Sold, 1021, "Cendadric")]
        );
        assert_eq!(
            line(
                "The pawnbroker takes your ayanad crystal, glances at it briefly, then hands you 81 silver coins."
            ),
            vec![with(Sold, 81, "The pawnbroker")]
        );
        assert_eq!(
            line(
                "The jeweler Etaenia takes the gold ingot, gives it a careful examination and hands you 4,500 silver for it."
            ),
            vec![with(Sold, 4500, "The jeweler Etaenia")]
        );
        assert_eq!(
            line(
                "The jeweler Etaenia removes the gems and hands you a Mist Harbor promissory note for 25,312 silvers."
            ),
            vec![with(Sold, 25_312, "The jeweler Etaenia")]
        );
        assert_eq!(
            line(
                "The jeweler Etaenia takes the leather satchel, inspects the contents carefully, and removes the gems she is interested in.  She hands it back to you, along with 7,250 silver."
            ),
            vec![with(Sold, 7250, "The jeweler Etaenia")]
        );
    }

    #[test]
    fn an_offer_is_not_a_sale() {
        assert!(
            line(
                "The jeweler Etaenia takes the platinum nugget and inspects it carefully before saying, \"I'll give you 2,000 silvers for it if you want to sell.\""
            )
            .is_empty()
        );
    }

    #[test]
    fn a_purchase_and_silver_handed_over() {
        assert_eq!(
            line("Poxy Pell takes the 2,000 silvers you offer in payment."),
            vec![with(Bought, 2000, "Poxy Pell")]
        );
        assert_eq!(
            line("You hand Kilvath 500 silvers."),
            vec![with(Paid, 500, "Kilvath")]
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
        assert!(line("You have 1,500 silver with you.").is_empty());
        assert!(
            line("Halfwhistle says, \"Very well, Nisugi.  I'll expedite your task reassignment.\"")
                .is_empty()
        );
        assert!(
            line("You hand your silver flakes over to the attendant.  The attendant examines it and says, \"Very good sir, I shall add this to your collection immediately.\"")
                .is_empty()
        );
    }
}
