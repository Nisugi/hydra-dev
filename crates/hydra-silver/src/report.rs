//! `.silver`: silver and bounty points, from the ledger.

use hydra_ledger::reader::Sums;
use hydra_ledger::{Ledger, Transaction, TransactionKind, Who};
use hydra_net::eastern;

/// What `.silver help` says.
pub const HELP: &[&str] = &[
    "silver           this character today: silver in (found, sold) and out (bought, paid, fees, tips), banked, each kind, and the last ten lines",
    "silver all       every character's silver in and out today",
    "The game's day turns at midnight Eastern. Nothing is ever sent to the game: the amounts are read off what the teller, the shops, the locksmith and the bounty office say.",
];

/// How many transactions the character's own list shows.
const SHOWN: usize = 10;

/// The words after `silver`, answered for `who` at `now`.
///
/// # Errors
///
/// A word that is not one of the commands, or the ledger cannot be read.
pub fn answer(ledger: &Ledger, who: &Who, rest: &str, now: i64) -> Result<Vec<String>, String> {
    let word = rest.split_whitespace().next().map(str::to_ascii_lowercase);
    let today = eastern::format(eastern::date(now));
    let reader = ledger.reader().map_err(|e| e.to_string())?;
    match word.as_deref() {
        None => {
            let sums = reader
                .transaction_sums(who, &today)
                .map_err(|e| e.to_string())?;
            let recent = reader.transactions(who, SHOWN).map_err(|e| e.to_string())?;
            Ok(own(who, &today, &sums, &recent))
        }
        Some("all") => {
            let everyone = reader
                .transaction_sums_everyone(&today)
                .map_err(|e| e.to_string())?;
            Ok(all(&today, &everyone))
        }
        Some("help") => Ok(HELP.iter().map(|&line| line.to_owned()).collect()),
        Some(other) => Err(format!(
            "`{other}` is not a silver word; silver help lists them."
        )),
    }
}

/// A report asked for on a command line, `silver ...`, answered for `who`
/// at `now`: what a window that lists the reports runs.
///
/// # Errors
///
/// The line is not a silver line, or the ledger cannot be read.
pub fn run(ledger: &Ledger, who: &Who, line: &str, now: i64) -> Result<Vec<String>, String> {
    let line = line.trim().trim_start_matches(['.', ';']);
    let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    if !word.eq_ignore_ascii_case("silver") {
        return Err(format!("{word} is not a silver report."));
    }
    answer(ledger, who, rest, now)
}

/// One character's lines: today's sums, then the newest transactions.
#[must_use]
pub fn own(
    who: &Who,
    today: &str,
    sums: &[(TransactionKind, i64)],
    recent: &[Transaction],
) -> Vec<String> {
    let mut lines = vec![format!("{}, today ({today}):", who.character)];
    lines.extend(summed(sums));
    if recent.is_empty() {
        lines.push("No transaction is on file.".to_owned());
    }
    for t in recent {
        let party = match (t.party.as_deref(), t.found_by.as_deref()) {
            (Some(party), Some(finder)) => format!(" ({party}, {finder}'s)"),
            (Some(party), None) => format!(" ({party})"),
            (None, Some(finder)) => format!(" ({finder}'s)"),
            (None, None) => String::new(),
        };
        lines.push(format!(
            "{} {}  {:<10} {:>12}{}  {}",
            t.day,
            clock(t.stamp.at),
            t.kind.as_str(),
            commas(t.amount),
            party,
            t.line
        ));
    }
    lines
}

/// Every character's sums today.
#[must_use]
pub fn all(today: &str, everyone: &[(Who, Sums)]) -> Vec<String> {
    if everyone.is_empty() {
        return vec![format!("No transaction is on file today ({today}).")];
    }
    let mut lines = vec![format!("Silver today ({today}):")];
    for (who, sums) in everyone {
        lines.push(format!("{}:", who.character));
        lines.extend(summed(sums).into_iter().map(|line| format!("  {line}")));
    }
    lines
}

/// A day's sums as lines: in (found and sold), out (bought, paid, fees and
/// tips), net, banked (deposits less withdrawals), then each kind that has
/// a row.
fn summed(sums: &[(TransactionKind, i64)]) -> Vec<String> {
    let of = |kind: TransactionKind| {
        sums.iter()
            .find(|(k, _)| *k == kind)
            .map_or(0, |(_, sum)| *sum)
    };
    let total = |pick: fn(TransactionKind) -> bool| {
        sums.iter()
            .filter(|(k, _)| pick(*k))
            .map(|(_, sum)| *sum)
            .sum::<i64>()
    };
    let (came, went) = (
        total(TransactionKind::is_income),
        total(TransactionKind::is_outgo),
    );
    let banked = of(TransactionKind::Deposit) - of(TransactionKind::Withdrawal);
    let mut lines = vec![
        format!("{:<12} {:>12}", "in", commas(came)),
        format!("{:<12} {:>12}", "out", commas(went)),
        format!("{:<12} {:>12}", "net", commas(came - went)),
        format!("{:<12} {:>12}", "banked", commas(banked)),
    ];
    for kind in TransactionKind::ALL {
        if sums.iter().any(|(k, _)| *k == kind) {
            lines.push(format!("{:<12} {:>12}", kind.as_str(), commas(of(kind))));
        }
    }
    lines
}

/// `HH:MM` Eastern.
fn clock(at: i64) -> String {
    let seconds = (at + eastern::offset(at)).rem_euclid(eastern::DAY);
    format!("{:02}:{:02}", seconds / 3600, seconds % 3600 / 60)
}

/// A number with thousands separated.
fn commas(n: i64) -> String {
    let digits = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_lead_with_what_was_banked() {
        let who = Who::new("prime", "Nisugi");
        let sums = [
            (TransactionKind::Deposit, 10_000),
            (TransactionKind::Withdrawal, 2_500),
            (TransactionKind::Bounty, 1609),
            (TransactionKind::Found, 3_000),
            (TransactionKind::Sold, 5_000),
            (TransactionKind::Fee, 1_200),
        ];
        let lines = own(&who, "2026-10-28", &sums, &[]);
        let row = |name: &str, value: &str| format!("{name:<12} {value:>12}");
        assert_eq!(lines[0], "Nisugi, today (2026-10-28):");
        assert_eq!(lines[1], row("in", "8,000"));
        assert_eq!(lines[2], row("out", "1,200"));
        assert_eq!(lines[3], row("net", "6,800"));
        assert_eq!(lines[4], row("banked", "7,500"));
        assert_eq!(lines[5], row("found", "3,000"));
        assert_eq!(lines[6], row("sold", "5,000"));
        assert_eq!(lines[7], row("fee", "1,200"));
        assert_eq!(lines[8], row("deposit", "10,000"));
        assert_eq!(lines[9], row("withdrawal", "2,500"));
        assert_eq!(lines[10], row("bounty", "1,609"));
        assert_eq!(lines[11], "No transaction is on file.");
    }

    #[test]
    fn a_negative_is_signed_and_separated() {
        assert_eq!(commas(-1_234_567), "-1,234,567");
        assert_eq!(commas(0), "0");
        assert_eq!(commas(999), "999");
    }

    #[test]
    fn a_word_that_is_not_one_is_refused() {
        let dir = std::env::temp_dir().join(format!("hydra-silver-word-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let ledger = Ledger::open(dir.join("hydra.db")).unwrap_or_else(|e| panic!("{e}"));
        let who = Who::new("prime", "Nisugi");
        assert!(answer(&ledger, &who, "weekly", 0).is_err());
        assert_eq!(
            answer(&ledger, &who, "help", 0).unwrap_or_default()[0],
            HELP[0]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
