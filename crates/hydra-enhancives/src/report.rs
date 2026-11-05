//! `.enhancives`: each item from the ledger's readings, as blocks: how
//! many charges it has, how fast they go, and the day it runs out; the
//! time-charged items with what is left; one item's charges lost, each
//! with the gap since the last; and the readings where several items lost
//! a charge together.
//!
//! A rate is counted over the stretches an item was listed with the
//! benefits on: from each reading to the next, and from the last to now.
//! Charges lost are the drops between readings. The time a charge takes is
//! the one over the other, and the run-out day is that many times the
//! charges left, from now.

use std::collections::BTreeMap;

use hydra_ledger::{EnhanciveEvent, EnhanciveReading, Ledger, Who};
use hydra_net::eastern;
use hydra_report::{Block, Cell, Column, Report, Table};

/// What `.enhancives help` says.
pub const HELP: &[&str] = &[
    "enhancives            every item as last listed: charges, how fast they go while the benefits are on, the day each runs out; time-charged items with what is left",
    "enhancives <item>     one item's charges lost, each with the gap since the last; the words match its name",
    "enhancives together   each reading where more than one item lost a charge",
    "enhancives scan       ask the game for the list now, quietly",
    "The list is asked for as you are seated and on the interval the General page sets, held back while a fight is on, a hostile creature is in the room or roundtime runs. The thresholds an item is warned under are set there too.",
];

/// The words after `enhancives`, answered for `who` at `now`, as lines.
///
/// # Errors
///
/// The ledger cannot be read.
pub fn answer(ledger: &Ledger, who: &Who, rest: &str, now: i64) -> Result<Vec<String>, String> {
    answer_report(ledger, who, rest, now).map(|report| report.text())
}

/// The words after `enhancives`, answered for `who` at `now`, as blocks.
/// `scan` is not answered here: it asks the game, which the command does.
///
/// # Errors
///
/// The ledger cannot be read.
pub fn answer_report(ledger: &Ledger, who: &Who, rest: &str, now: i64) -> Result<Report, String> {
    let rest = rest.trim();
    if rest.eq_ignore_ascii_case("help") {
        return Ok(Report::from_lines(
            HELP.iter().map(|&line| line.to_owned()).collect(),
        ));
    }
    let reader = ledger.reader().map_err(|e| e.to_string())?;
    let rows = reader.enhancive_readings(who).map_err(|e| e.to_string())?;
    let items = Item::of(&rows);
    if rest.is_empty() {
        return Ok(own(who, &items, now));
    }
    if rest.eq_ignore_ascii_case("together") {
        return Ok(together(who, &rows));
    }
    Ok(one(who, &items, rest, now))
}

/// A report asked for on a command line, `enhancives ...`, answered for
/// `who` at `now`, as lines.
///
/// # Errors
///
/// The line is not an enhancives line, or the ledger cannot be read.
pub fn run(ledger: &Ledger, who: &Who, line: &str, now: i64) -> Result<Vec<String>, String> {
    run_report(ledger, who, line, now).map(|report| report.text())
}

/// A report asked for on a command line, `enhancives ...`, answered for
/// `who` at `now`, as blocks: what a window that draws the reports runs.
///
/// # Errors
///
/// The line is not an enhancives line, or the ledger cannot be read.
pub fn run_report(ledger: &Ledger, who: &Who, line: &str, now: i64) -> Result<Report, String> {
    let line = line.trim().trim_start_matches(['.', ';']);
    let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    if !word.eq_ignore_ascii_case("enhancives") {
        return Err(format!("{word} is not an enhancives report."));
    }
    answer_report(ledger, who, rest, now)
}

/// One item as its readings tell it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Its name.
    pub name: String,
    /// Where it was last.
    pub place: String,
    /// Whether it was on the last list.
    pub listed: bool,
    /// Charges left and the most, as last read.
    pub charges: Option<(i64, i64)>,
    /// When it is charged until, as last read, with the game's words.
    pub expires: Option<(i64, String)>,
    /// Whether the benefits were on at the last reading.
    pub active: Option<bool>,
    /// Seconds listed with the benefits on, up to the last reading.
    pub active_seconds: i64,
    /// The last reading's time.
    pub last_at: i64,
    /// Charges lost over the readings.
    pub lost: i64,
    /// Each charge lost: when, and the charges left after it.
    pub losses: Vec<(i64, i64)>,
}

impl Item {
    /// Every item in `rows`, by name, in name order.
    #[must_use]
    pub fn of(rows: &[EnhanciveReading]) -> Vec<Item> {
        let mut items: BTreeMap<&str, Item> = BTreeMap::new();
        let mut previous: BTreeMap<&str, &EnhanciveReading> = BTreeMap::new();
        for row in rows {
            let item = items.entry(row.name.as_str()).or_insert_with(|| Item {
                name: row.name.clone(),
                place: row.place.clone(),
                listed: false,
                charges: None,
                expires: None,
                active: None,
                active_seconds: 0,
                last_at: row.stamp.at,
                lost: 0,
                losses: Vec::new(),
            });
            if let Some(before) = previous.get(row.name.as_str()) {
                if item.listed && before.active == Some(true) {
                    item.active_seconds += (row.stamp.at - before.stamp.at).max(0);
                }
                if row.event == EnhanciveEvent::Lost
                    && let (Some(was), Some(now)) = (before.current, row.current)
                    && now < was
                {
                    item.lost += was - now;
                    item.losses.push((row.stamp.at, now));
                }
            }
            item.place.clone_from(&row.place);
            item.listed = row.event != EnhanciveEvent::Gone;
            item.charges = row.current.zip(row.max);
            item.expires = row
                .expires_at
                .map(|at| (at, row.expires_said.clone().unwrap_or_default()));
            item.active = row.active;
            item.last_at = row.stamp.at;
            previous.insert(row.name.as_str(), row);
        }
        items.into_values().collect()
    }

    /// Seconds listed with the benefits on, through `now`.
    #[must_use]
    pub fn active_through(&self, now: i64) -> i64 {
        let since = if self.listed && self.active == Some(true) {
            (now - self.last_at).max(0)
        } else {
            0
        };
        self.active_seconds + since
    }

    /// Seconds a charge takes, over the active time through `now`; none
    /// until a charge has been lost.
    #[must_use]
    pub fn per_charge(&self, now: i64) -> Option<i64> {
        (self.lost > 0).then(|| self.active_through(now) / self.lost)
    }

    /// When the charges run out at that rate, from `now`; none without a
    /// rate or a count.
    #[must_use]
    pub fn runs_out(&self, now: i64) -> Option<i64> {
        let (current, _) = self.charges?;
        let per = self.per_charge(now)?;
        Some(now + current * per)
    }
}

/// A day, Eastern, as `YYYY-MM-DD`.
fn day(at: i64) -> String {
    eastern::format(eastern::date(at))
}

/// The character's items: a card, the count-charged as a table, the
/// time-charged as another.
#[must_use]
pub fn own(who: &Who, items: &[Item], now: i64) -> Report {
    let mut report = Report::default();
    report.heading(format!("{}'s enhancives", who.character));
    if items.is_empty() {
        report.note("No reading is on file: the list has not been seen yet.");
        return report;
    }
    let listed: Vec<&Item> = items.iter().filter(|item| item.listed).collect();
    let on = listed.iter().rev().find_map(|item| item.active);
    report.push(Block::Facts(vec![
        (
            "listed".to_owned(),
            Cell::Number(i64::try_from(listed.len()).unwrap_or(i64::MAX)),
        ),
        (
            "benefits".to_owned(),
            Cell::Text(match on {
                Some(true) => "on".to_owned(),
                Some(false) => "off".to_owned(),
                None => "not said".to_owned(),
            }),
        ),
        (
            "charges lost on file".to_owned(),
            Cell::Number(items.iter().map(|item| item.lost).sum()),
        ),
    ]));
    let counted: Vec<&Item> = listed
        .iter()
        .copied()
        .filter(|item| item.charges.is_some())
        .collect();
    if !counted.is_empty() {
        let mut table = Table::new(vec![
            Column::left("item"),
            Column::left("where"),
            Column::left("charges"),
            Column::right("lost"),
            Column::right("active"),
            Column::right("a charge"),
            Column::left("runs out"),
        ]);
        for item in counted {
            let (current, max) = item.charges.unwrap_or((0, 0));
            #[allow(clippy::cast_precision_loss)]
            let bar = Cell::Bar(current as f64, max as f64, format!("{current}/{max}"));
            table.rows.push(vec![
                Cell::Text(item.name.clone()),
                Cell::Text(item.place.clone()),
                bar,
                Cell::Number(item.lost),
                Cell::Duration(item.active_through(now)),
                item.per_charge(now).map_or(Cell::Empty, Cell::Duration),
                match item.runs_out(now) {
                    Some(at) if current > 0 => Cell::Time(day(at), at),
                    Some(_) => Cell::Text("out".to_owned()),
                    None => Cell::Empty,
                },
            ]);
        }
        report.heading("Charged by count");
        report.push(Block::Table(table));
    }
    let timed: Vec<&Item> = listed
        .iter()
        .copied()
        .filter(|item| item.expires.is_some())
        .collect();
    if !timed.is_empty() {
        let mut table = Table::new(vec![
            Column::left("item"),
            Column::left("where"),
            Column::left("charged until"),
            Column::right("left"),
        ]);
        for item in timed {
            let (at, said) = item.expires.clone().unwrap_or_default();
            table.rows.push(vec![
                Cell::Text(item.name.clone()),
                Cell::Text(item.place.clone()),
                Cell::Time(said, at),
                if at > now {
                    Cell::Duration(at - now)
                } else {
                    Cell::Text("out".to_owned())
                },
            ]);
        }
        report.heading("Charged until a time");
        report.push(Block::Table(table));
    }
    let gone = items.len() - listed.len();
    if gone > 0 {
        report.note(format!(
            "{gone} more on file, not on the last list: taken off, or in an armoire or a container."
        ));
    }
    report
}

/// One item, by `words` in its name: its charges lost, each with the gap
/// since the last.
#[must_use]
pub fn one(who: &Who, items: &[Item], words: &str, now: i64) -> Report {
    let mut report = Report::default();
    let wanted: Vec<String> = words.split_whitespace().map(str::to_lowercase).collect();
    let found: Vec<&Item> = items
        .iter()
        .filter(|item| {
            let name = item.name.to_lowercase();
            wanted.iter().all(|word| name.contains(word.as_str()))
        })
        .collect();
    if found.is_empty() {
        report.heading(format!("{}'s enhancives", who.character));
        report.note(format!("No item on file has `{words}` in its name."));
        return report;
    }
    for item in found {
        report.heading(item.name.clone());
        let mut facts = vec![
            (
                "where".to_owned(),
                Cell::Text(if item.listed {
                    item.place.clone()
                } else {
                    "not on the last list".to_owned()
                }),
            ),
            (
                "active".to_owned(),
                Cell::Duration(item.active_through(now)),
            ),
            ("charges lost".to_owned(), Cell::Number(item.lost)),
        ];
        if let Some((current, max)) = item.charges {
            facts.push(("charges".to_owned(), Cell::Text(format!("{current}/{max}"))));
        }
        if let Some(per) = item.per_charge(now) {
            facts.push(("a charge".to_owned(), Cell::Duration(per)));
        }
        if let Some(at) = item.runs_out(now) {
            facts.push(("runs out".to_owned(), Cell::Time(day(at), at)));
        }
        if let Some((at, said)) = &item.expires {
            facts.push(("charged until".to_owned(), Cell::Time(said.clone(), *at)));
        }
        report.push(Block::Facts(facts));
        if item.losses.is_empty() {
            report.note("No charge lost on file.");
            continue;
        }
        let mut table = Table::new(vec![
            Column::left("when"),
            Column::right("left"),
            Column::right("since the last"),
        ]);
        let mut last: Option<i64> = None;
        for (at, left) in &item.losses {
            table.rows.push(vec![
                Cell::Time(format!("{} {}", day(*at), clock(*at)), *at),
                Cell::Number(*left),
                last.map_or(Cell::Empty, |last| Cell::Duration(at - last)),
            ]);
            last = Some(*at);
        }
        report.push(Block::Table(table));
    }
    report
}

/// Each reading where more than one item lost a charge.
#[must_use]
pub fn together(who: &Who, rows: &[EnhanciveReading]) -> Report {
    let mut report = Report::default();
    report.heading(format!("{}'s charges lost together", who.character));
    let mut by_time: BTreeMap<i64, Vec<&str>> = BTreeMap::new();
    for row in rows.iter().filter(|row| row.event == EnhanciveEvent::Lost) {
        by_time
            .entry(row.stamp.at)
            .or_default()
            .push(row.name.as_str());
    }
    let moments: Vec<(i64, Vec<&str>)> = by_time
        .into_iter()
        .filter(|(_, names)| names.len() > 1)
        .collect();
    if moments.is_empty() {
        report.note("No reading on file has more than one item losing a charge.");
        return report;
    }
    let mut table = Table::new(vec![
        Column::left("when"),
        Column::right("items"),
        Column::left("which"),
    ]);
    for (at, names) in moments {
        table.rows.push(vec![
            Cell::Time(format!("{} {}", day(at), clock(at)), at),
            Cell::Number(i64::try_from(names.len()).unwrap_or(i64::MAX)),
            Cell::Text(names.join(", ")),
        ]);
    }
    report.push(Block::Table(table));
    report
}

/// The time of day, Eastern, as `HH:MM`.
fn clock(at: i64) -> String {
    let seconds = (at + eastern::offset(at)).rem_euclid(86_400);
    format!("{:02}:{:02}", seconds / 3600, (seconds % 3600) / 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hydra_ledger::Stamp;

    fn reading(
        at: i64,
        name: &str,
        current: i64,
        active: Option<bool>,
        event: EnhanciveEvent,
    ) -> EnhanciveReading {
        EnhanciveReading {
            who: Who::new("prime", "Nisugi"),
            stamp: Stamp {
                at,
                game_time: None,
            },
            name: name.to_owned(),
            noun: None,
            place: "worn".to_owned(),
            current: Some(current),
            max: Some(11),
            expires_at: None,
            expires_said: None,
            active,
            event,
        }
    }

    /// Two charges lost over two active hours, with an hour off between
    /// that counts for nothing: an hour a charge, and five hours to run
    /// out with five left.
    #[test]
    fn a_rate_counts_only_the_active_stretches() {
        let hour = 3600;
        let rows = vec![
            reading(0, "a bow", 7, Some(true), EnhanciveEvent::Seen),
            reading(hour, "a bow", 6, Some(true), EnhanciveEvent::Lost),
            reading(hour, "a bow", 6, Some(false), EnhanciveEvent::Off),
            reading(2 * hour, "a bow", 6, Some(true), EnhanciveEvent::On),
            reading(3 * hour, "a bow", 5, Some(true), EnhanciveEvent::Lost),
        ];
        let items = Item::of(&rows);
        assert_eq!(items.len(), 1);
        let bow = &items[0];
        assert_eq!(bow.lost, 2);
        assert_eq!(bow.active_seconds, 2 * hour);
        assert_eq!(bow.active_through(3 * hour), 2 * hour);
        assert_eq!(
            bow.active_through(4 * hour),
            3 * hour,
            "still on: through now"
        );
        assert_eq!(bow.per_charge(3 * hour), Some(hour));
        assert_eq!(bow.runs_out(3 * hour), Some(8 * hour));
        assert_eq!(bow.losses, [(hour, 6), (3 * hour, 5)]);
    }

    #[test]
    fn an_item_gone_counts_no_time_and_a_report_says_so() {
        let rows = vec![
            reading(0, "a bow", 7, Some(true), EnhanciveEvent::Seen),
            reading(100, "a bow", 7, Some(true), EnhanciveEvent::Gone),
            reading(200, "a necklace", 3, Some(true), EnhanciveEvent::Seen),
        ];
        let items = Item::of(&rows);
        assert!(!items[0].listed);
        assert_eq!(items[0].active_through(1_000), 100);
        assert!(items[1].listed);
        let who = Who::new("prime", "Nisugi");
        let text = own(&who, &items, 1_000).text().join("\n");
        assert!(text.contains("a necklace"), "{text}");
        assert!(text.contains("1 more on file"), "{text}");
        let text = one(&who, &items, "neck", 1_000).text().join("\n");
        assert!(text.contains("No charge lost on file"), "{text}");
        let text = one(&who, &items, "sword", 1_000).text().join("\n");
        assert!(text.contains("No item on file"), "{text}");
    }

    #[test]
    fn losses_in_one_reading_are_together() {
        let rows = vec![
            reading(0, "a bow", 7, Some(true), EnhanciveEvent::Seen),
            reading(0, "a necklace", 3, Some(true), EnhanciveEvent::Seen),
            reading(500, "a bow", 6, Some(true), EnhanciveEvent::Lost),
            reading(500, "a necklace", 2, Some(true), EnhanciveEvent::Lost),
            reading(900, "a bow", 5, Some(true), EnhanciveEvent::Lost),
        ];
        let who = Who::new("prime", "Nisugi");
        let text = together(&who, &rows).text().join("\n");
        assert!(text.contains("a bow, a necklace"), "{text}");
        assert!(!text.contains("900"), "{text}");
    }

    #[test]
    fn a_word_that_is_not_one_is_an_item_search_and_help_is_help() {
        let dir =
            std::env::temp_dir().join(format!("hydra-enhancives-word-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let ledger = Ledger::open(dir.join("hydra.db")).unwrap_or_else(|e| panic!("{e}"));
        let who = Who::new("prime", "Nisugi");
        assert_eq!(
            answer(&ledger, &who, "help", 0).unwrap_or_default()[0],
            HELP[0]
        );
        let lines = answer(&ledger, &who, "", 0).unwrap_or_default().join("\n");
        assert!(lines.contains("No reading is on file"), "{lines}");
        assert!(run(&ledger, &who, "silver", 0).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
