//! `.silver`: silver and bounty points, from the ledger, as blocks: a
//! card of the day's sums, a chart of each kind, the newest lines as a
//! table; every character's day as one table.

use hydra_ledger::reader::Sums;
use hydra_ledger::{Ledger, Transaction, TransactionKind, Who};
use hydra_net::eastern;
use hydra_report::{Block, Cell, Chart, ChartKind, Column, Hue, Report, Table, grouped};

/// What `.silver help` says.
pub const HELP: &[&str] = &[
    "silver           this character today: silver in (found, sold) and out (bought, paid, fees, tips), banked, bounty points, each kind, and the last ten lines",
    "silver all       every character's silver in and out today, and bounty points",
    "The game's day turns at midnight Eastern. Nothing is ever sent to the game: the amounts are read off what the teller, the shops, the locksmith and the bounty office say.",
];

/// How many transactions the character's own list shows.
const SHOWN: usize = 10;

/// The words after `silver`, answered for `who` at `now`, as lines.
///
/// # Errors
///
/// A word that is not one of the commands, or the ledger cannot be read.
pub fn answer(ledger: &Ledger, who: &Who, rest: &str, now: i64) -> Result<Vec<String>, String> {
    answer_report(ledger, who, rest, now).map(|report| report.text())
}

/// The words after `silver`, answered for `who` at `now`, as blocks.
///
/// # Errors
///
/// A word that is not one of the commands, or the ledger cannot be read.
pub fn answer_report(ledger: &Ledger, who: &Who, rest: &str, now: i64) -> Result<Report, String> {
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
        Some("help") => Ok(Report::from_lines(
            HELP.iter().map(|&line| line.to_owned()).collect(),
        )),
        Some(other) => Err(format!(
            "`{other}` is not a silver word; silver help lists them."
        )),
    }
}

/// A report asked for on a command line, `silver ...`, answered for `who`
/// at `now`, as lines.
///
/// # Errors
///
/// The line is not a silver line, or the ledger cannot be read.
pub fn run(ledger: &Ledger, who: &Who, line: &str, now: i64) -> Result<Vec<String>, String> {
    run_report(ledger, who, line, now).map(|report| report.text())
}

/// A report asked for on a command line, `silver ...`, answered for `who`
/// at `now`, as blocks: what a window that draws the reports runs.
///
/// # Errors
///
/// The line is not a silver line, or the ledger cannot be read.
pub fn run_report(ledger: &Ledger, who: &Who, line: &str, now: i64) -> Result<Report, String> {
    let line = line.trim().trim_start_matches(['.', ';']);
    let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    if !word.eq_ignore_ascii_case("silver") {
        return Err(format!("{word} is not a silver report."));
    }
    answer_report(ledger, who, rest, now)
}

/// A day's sums, each kind at hand.
struct Day<'a> {
    sums: &'a [(TransactionKind, i64)],
}

impl Day<'_> {
    fn of(&self, kind: TransactionKind) -> i64 {
        self.sums
            .iter()
            .find(|(k, _)| *k == kind)
            .map_or(0, |(_, sum)| *sum)
    }

    fn total(&self, pick: fn(TransactionKind) -> bool) -> i64 {
        self.sums
            .iter()
            .filter(|(k, _)| pick(*k))
            .map(|(_, sum)| *sum)
            .sum()
    }

    /// Silver in (found and sold), out (bought, paid, fees and tips), net,
    /// banked (deposits less withdrawals), and bounty points.
    fn headline(&self) -> [(&'static str, i64); 5] {
        let came = self.total(TransactionKind::is_income);
        let went = self.total(TransactionKind::is_outgo);
        [
            ("in", came),
            ("out", went),
            ("net", came - went),
            (
                "banked",
                self.of(TransactionKind::Deposit) - self.of(TransactionKind::Withdrawal),
            ),
            ("bounty points", self.of(TransactionKind::Bounty)),
        ]
    }
}

/// One character's report: today's sums as a card, each silver kind as a
/// bar, then the newest transactions as a table.
#[must_use]
pub fn own(
    who: &Who,
    today: &str,
    sums: &[(TransactionKind, i64)],
    recent: &[Transaction],
) -> Report {
    let day = Day { sums };
    let mut report = Report::default();
    report.heading(format!("{}, today ({today})", who.character));
    report.push(Block::Facts(
        day.headline()
            .iter()
            .map(|(name, n)| ((*name).to_owned(), Cell::Number(*n)))
            .collect(),
    ));
    // Each silver kind with a row today, in against out by colour.
    let kinds: Vec<TransactionKind> = TransactionKind::ALL
        .into_iter()
        .filter(|k| *k != TransactionKind::Bounty && sums.iter().any(|(s, _)| s == k))
        .collect();
    if !kinds.is_empty() {
        #[allow(clippy::cast_precision_loss)]
        let mut chart = Chart::one(
            ChartKind::Rows,
            "silver by kind",
            "silver",
            kinds.iter().map(|k| k.as_str().to_owned()).collect(),
            kinds.iter().map(|k| day.of(*k) as f64).collect(),
            Hue::Primary,
        );
        chart.series[0].hues = Some(
            kinds
                .iter()
                .map(|k| {
                    if k.is_income() {
                        Hue::Good
                    } else if k.is_outgo() {
                        Hue::Bad
                    } else {
                        Hue::Secondary
                    }
                })
                .collect(),
        );
        report.push(Block::Chart(chart));
    }
    if recent.is_empty() {
        report.note("No transaction is on file.");
        return report;
    }
    let mut table = Table::new(vec![
        Column::left("when"),
        Column::left("kind"),
        Column::right("amount"),
        Column::left("with"),
        Column::left("the line"),
    ]);
    for t in recent {
        let party = match (t.party.as_deref(), t.found_by.as_deref()) {
            (Some(party), Some(finder)) => format!("{party}, {finder}'s"),
            (Some(party), None) => party.to_owned(),
            (None, Some(finder)) => format!("{finder}'s"),
            (None, None) => String::new(),
        };
        table.rows.push(vec![
            Cell::Time(format!("{} {}", t.day, clock(t.stamp.at)), t.stamp.at),
            Cell::Text(t.kind.as_str().to_owned()),
            Cell::Number(t.amount),
            Cell::Text(party),
            Cell::Text(t.line.clone()),
        ]);
    }
    report.heading(format!("The last {}", recent.len()));
    report.push(Block::Table(table));
    report
}

/// Every character's sums today as one table.
#[must_use]
pub fn all(today: &str, everyone: &[(Who, Sums)]) -> Report {
    let mut report = Report::default();
    if everyone.is_empty() {
        report.note(format!("No transaction is on file today ({today})."));
        return report;
    }
    report.heading(format!("Silver today ({today})"));
    let mut table = Table::new(vec![
        Column::left("character"),
        Column::right("in"),
        Column::right("out"),
        Column::right("net"),
        Column::right("banked"),
        Column::right("bounty points"),
    ]);
    table.sortable = true;
    let mut totals = [0i64; 5];
    for (who, sums) in everyone {
        let day = Day { sums };
        let line = day.headline();
        for (t, (_, n)) in totals.iter_mut().zip(line.iter()) {
            *t += n;
        }
        let mut row = vec![Cell::Text(who.character.clone())];
        row.extend(line.iter().map(|(_, n)| Cell::Number(*n)));
        table.rows.push(row);
    }
    let mut footer = vec![Cell::Text("all".to_owned())];
    footer.extend(totals.iter().map(|n| Cell::Number(*n)));
    table.footer = Some(footer);
    report.push(Block::Table(table));
    report
}

/// `HH:MM` Eastern.
fn clock(at: i64) -> String {
    let seconds = (at + eastern::offset(at)).rem_euclid(eastern::DAY);
    format!("{:02}:{:02}", seconds / 3600, seconds % 3600 / 60)
}

/// A number with thousands separated.
#[must_use]
pub fn commas(n: i64) -> String {
    grouped(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The facts of a report, as words.
    fn facts(report: &Report) -> Vec<(String, String)> {
        report
            .blocks
            .iter()
            .find_map(|b| match b {
                Block::Facts(f) => Some(f.iter().map(|(n, c)| (n.clone(), c.words())).collect()),
                _ => None,
            })
            .unwrap_or_default()
    }

    #[test]
    fn sums_lead_with_what_was_banked_and_the_bounty_points() {
        let who = Who::new("prime", "Nisugi");
        let sums = [
            (TransactionKind::Deposit, 10_000),
            (TransactionKind::Withdrawal, 2_500),
            (TransactionKind::Bounty, 1609),
            (TransactionKind::Found, 3_000),
            (TransactionKind::Sold, 5_000),
            (TransactionKind::Fee, 1_200),
        ];
        let report = own(&who, "2026-10-28", &sums, &[]);
        assert!(
            matches!(&report.blocks[0], Block::Heading(h) if h == "Nisugi, today (2026-10-28)")
        );
        let facts = facts(&report);
        let said = |name: &str| {
            facts
                .iter()
                .find(|(n, _)| n == name)
                .map_or("", |(_, v)| v.as_str())
        };
        assert_eq!(said("in"), "8,000");
        assert_eq!(said("out"), "1,200");
        assert_eq!(said("net"), "6,800");
        assert_eq!(said("banked"), "7,500");
        assert_eq!(said("bounty points"), "1,609");
        let Some(Block::Chart(chart)) = report.blocks.get(2) else {
            panic!("a chart: {:?}", report.blocks);
        };
        assert_eq!(
            chart.categories,
            ["found", "sold", "fee", "deposit", "withdrawal"]
        );
        assert_eq!(
            chart.series[0].values,
            [3000.0, 5000.0, 1200.0, 10000.0, 2500.0]
        );
        assert_eq!(
            chart.series[0].hues.as_deref(),
            Some(
                &[
                    Hue::Good,
                    Hue::Good,
                    Hue::Bad,
                    Hue::Secondary,
                    Hue::Secondary
                ][..]
            )
        );
        assert!(
            matches!(report.blocks.last(), Some(Block::Note(n)) if n == "No transaction is on file.")
        );
        let text = report.text();
        assert_eq!(text[0], "Nisugi, today (2026-10-28):");
        assert!(text[1].starts_with("  in    "), "{text:?}");
    }

    #[test]
    fn everyone_is_one_table_with_its_total() {
        let rows = vec![
            (
                Who::new("prime", "Nisugi"),
                vec![(TransactionKind::Found, 300), (TransactionKind::Bounty, 50)],
            ),
            (
                Who::new("prime", "Zoleta"),
                vec![(TransactionKind::Sold, 1000), (TransactionKind::Fee, 10)],
            ),
        ];
        let report = all("2026-10-28", &rows);
        let Some(Block::Table(table)) = report.blocks.get(1) else {
            panic!("a table: {:?}", report.blocks);
        };
        assert_eq!(table.rows[0][1], Cell::Number(300));
        assert_eq!(table.rows[0][5], Cell::Number(50));
        assert_eq!(table.rows[1][2], Cell::Number(10));
        assert_eq!(table.rows[1][3], Cell::Number(990));
        let footer = table.footer.as_ref().unwrap();
        assert_eq!(footer[1], Cell::Number(1300));
        assert_eq!(footer[5], Cell::Number(50));
        assert_eq!(
            all("2026-10-28", &[]).text(),
            ["No transaction is on file today (2026-10-28)."]
        );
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
