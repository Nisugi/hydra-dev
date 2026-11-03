//! Loot pace: whether a looter's yield has fallen enough to swap.
//!
//! The game thins the whole pool, silver and items alike, by searches
//! into the week, so three signals are kept, each with its own lag: silver
//! a search (immediate, blind to gems), the share of searches that found
//! nothing (immediate, the earliest to turn), and value a search (silver
//! and the items' estimated value, the truest, but an item has no value
//! until appraised or sold). Each looter's signal is read a window of a
//! hundred searches at a time and set against the week's first window, so
//! every looter is on one axis and the knee is the first window under half
//! the start (for the empty share: the first at double the start and past
//! a quarter).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use hydra_ledger::Error;
use hydra_report::{Block, Cell, Chart, ChartKind, Column, Hue, Report, Series, Table};
use rusqlite::{Connection, params};

use crate::value::Valuation;

/// How many searches a window holds.
pub const WINDOW: usize = 100;

/// How many weeks the totals look back.
pub const WEEKS: usize = 8;

/// The signal read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    /// Silver found a search.
    Silver,
    /// The share of searches that found nothing, in percent.
    Empty,
    /// Silver and the items' estimated value a search.
    Value,
}

impl Signal {
    /// The word for it, if `word` is one.
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "silver" => Some(Self::Silver),
            "empty" => Some(Self::Empty),
            "value" => Some(Self::Value),
            _ => None,
        }
    }

    /// In words.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Silver => "silver a search",
            Self::Empty => "empty searches",
            Self::Value => "value a search",
        }
    }

    /// The unit.
    #[must_use]
    pub const fn unit(self) -> &'static str {
        match self {
            Self::Silver | Self::Value => "silver",
            Self::Empty => "%",
        }
    }
}

/// One window of a looter's searches.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Window {
    searches: i64,
    silver: i64,
    empty: i64,
    items: i64,
}

impl Window {
    #[allow(clippy::cast_precision_loss)]
    fn signal(self, signal: Signal) -> f64 {
        let n = self.searches.max(1) as f64;
        match signal {
            Signal::Silver => self.silver as f64 / n,
            Signal::Empty => self.empty as f64 * 100.0 / n,
            Signal::Value => (self.silver + self.items) as f64 / n,
        }
    }
}

/// One looter's week.
#[derive(Debug, Clone, Default)]
struct Looter {
    windows: Vec<Window>,
    sold: i64,
    /// The window the knee fell in, if it did: its index.
    knee: Option<usize>,
}

impl Looter {
    fn total(&self) -> Window {
        self.windows.iter().fold(Window::default(), |mut all, w| {
            all.searches += w.searches;
            all.silver += w.silver;
            all.empty += w.empty;
            all.items += w.items;
            all
        })
    }

    /// Each window's signal as a share of the first's, in percent; the
    /// empty share as it is.
    fn shares(&self, signal: Signal) -> Vec<f64> {
        let first = self.windows.first().map_or(0.0, |w| w.signal(signal));
        self.windows
            .iter()
            .map(|w| {
                let v = w.signal(signal);
                if signal == Signal::Empty {
                    v
                } else if first > 0.0 {
                    v * 100.0 / first
                } else {
                    0.0
                }
            })
            .collect()
    }

    /// The first window past the first that is under half the start, or
    /// for the empty share at double the start and past a quarter.
    fn find_knee(&mut self, signal: Signal) {
        let first = self.windows.first().map_or(0.0, |w| w.signal(signal));
        self.knee = self.windows.iter().enumerate().skip(1).find_map(|(i, w)| {
            let v = w.signal(signal);
            let kneed = match signal {
                Signal::Empty => v >= (first * 2.0).max(25.0),
                Signal::Silver | Signal::Value => first > 0.0 && v < first / 2.0,
            };
            kneed.then_some(i)
        });
    }
}

/// Every looter's searches of `[from, to)` walked into windows, with the
/// items they found valued.
fn looters(
    conn: &Connection,
    valued: &Valuation,
    instance: &str,
    from: i64,
    to: i64,
    signal: Signal,
) -> Result<BTreeMap<String, Looter>, Error> {
    let mut stmt = conn.prepare_cached(
        "SELECT character, at, amount FROM loot_events
         WHERE instance = ?1 AND kind = 'searched' AND at >= ?2 AND at < ?3
         ORDER BY character, at, id",
    )?;
    let rows: Vec<(String, i64, Option<i64>)> = stmt
        .query_map(params![instance, from, to], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })?
        .collect::<Result<_, _>>()?;
    let mut out: BTreeMap<String, Looter> = BTreeMap::new();
    let mut spans: BTreeMap<String, Vec<(i64, i64)>> = BTreeMap::new();
    for (name, at, amount) in rows {
        let looter = out.entry(name.clone()).or_default();
        let span = spans.entry(name).or_default();
        if looter
            .windows
            .last()
            .is_none_or(|w| w.searches >= i64::try_from(WINDOW).unwrap_or(i64::MAX))
        {
            looter.windows.push(Window::default());
            span.push((at, at));
        }
        let window = looter.windows.last_mut().unwrap_or_else(|| unreachable!());
        window.searches += 1;
        window.silver += amount.unwrap_or(0);
        if amount.unwrap_or(0) == 0 {
            window.empty += 1;
        }
        if let Some(last) = span.last_mut() {
            last.1 = at;
        }
    }
    for item in valued.seen_in(from, to) {
        let Some(looter) = out.get_mut(&item.finder) else {
            continue;
        };
        looter.sold += item.sold;
        if let Some(span) = spans.get(&item.finder)
            && let Some(i) = span
                .iter()
                .position(|(a, b)| item.first_seen >= *a && item.first_seen <= *b)
        {
            looter.windows[i].items += item.value.unwrap_or(0);
        }
    }
    for looter in out.values_mut() {
        looter.find_knee(signal);
    }
    Ok(out)
}

/// The hues the looters take, in turn.
const HUES: [Hue; 7] = [
    Hue::Primary,
    Hue::Secondary,
    Hue::Tertiary,
    Hue::Good,
    Hue::Warn,
    Hue::Bad,
    Hue::Muted,
];

/// The searches a window ends at: the first at a hundred.
const fn searches_at(window: usize) -> usize {
    (window + 1) * WINDOW
}

/// The week's pace for every looter of `instance`, by `signal`.
///
/// # Errors
///
/// The ledger cannot be read.
pub fn report(
    conn: &Connection,
    valued: &Valuation,
    instance: &str,
    from: i64,
    to: i64,
    signal: Signal,
) -> Result<Report, Error> {
    let looters = looters(conn, valued, instance, from, to, signal)?;
    let mut report = Report::default();
    report.heading(format!(
        "Loot pace, the week of {}: {}",
        hydra_net::eastern::format(hydra_net::eastern::date(from)),
        signal.name()
    ));
    if looters.is_empty() {
        report.note("No search this week is on file.");
        return Ok(report);
    }
    for (name, looter) in &looters {
        report.heading(name.clone());
        report.push(Block::Facts(facts(valued, name, looter, signal)));
    }
    report.push(Block::Chart(chart(&looters, signal)));
    report.push(Block::Table(table(valued, &looters)));
    report.push(Block::Chart(weeks(conn, valued, instance, to)?));
    report.note(
        "Silver is what searches found; item value is the estimate of what they carried (own \
         value or the price book's); sold for is what this week's finds have fetched so far; \
         total is silver and sold for. The knee is the first window under half the week's \
         start.",
    );
    Ok(report)
}

/// One looter's card: the decision at a glance.
fn facts(valued: &Valuation, name: &str, looter: &Looter, signal: Signal) -> Vec<(String, Cell)> {
    let total = looter.total();
    let shares = looter.shares(signal);
    let now = looter.windows.last().map_or(0.0, |w| w.signal(signal));
    let mut facts = vec![
        (
            "account".to_owned(),
            Cell::Text(valued.account_of(name).unwrap_or("?").to_owned()),
        ),
        ("searches".to_owned(), Cell::Number(total.searches)),
        (
            format!("{} now", signal.name()),
            Cell::Float(now, u8::from(signal == Signal::Empty)),
        ),
    ];
    if signal != Signal::Empty {
        facts.push((
            "of the week's start".to_owned(),
            Cell::Percent(shares.last().copied().unwrap_or(0.0)),
        ));
    }
    match looter.knee {
        Some(i) => {
            facts.push((
                "knee at".to_owned(),
                Cell::Number(i64::try_from(searches_at(i)).unwrap_or(0)),
            ));
            facts.push((
                "searches since".to_owned(),
                Cell::Number(total.searches - i64::try_from(i * WINDOW).unwrap_or(0)),
            ));
        }
        None => facts.push(("knee".to_owned(), Cell::Text("not yet".to_owned()))),
    }
    facts
}

/// One chart, every looter on one axis: windows of a hundred searches
/// along it, a looter with fewer windows ending early.
fn chart(looters: &BTreeMap<String, Looter>, signal: Signal) -> Chart {
    let longest = looters.values().map(|l| l.windows.len()).max().unwrap_or(0);
    let mut notes = vec![String::new(); longest];
    let series = looters
        .iter()
        .enumerate()
        .map(|(k, (name, looter))| {
            if let Some(i) = looter.knee {
                if !notes[i].is_empty() {
                    notes[i].push_str(", ");
                }
                let _ = write!(notes[i], "knee: {name}");
            }
            let mut shares = looter.shares(signal);
            shares.resize(longest, f64::NAN);
            Series {
                name: name.clone(),
                values: shares,
                hue: HUES[k % HUES.len()],
                hues: None,
            }
        })
        .collect();
    Chart {
        kind: ChartKind::Lines,
        title: if signal == Signal::Empty {
            "empty searches, a window of a hundred, in percent".to_owned()
        } else {
            format!(
                "{}, a window of a hundred, as a share of the week's start",
                signal.name()
            )
        },
        unit: "%".to_owned(),
        categories: (0..longest).map(|i| searches_at(i).to_string()).collect(),
        series,
        notes,
    }
}

/// A looter a row, the household under a rule.
fn table(valued: &Valuation, looters: &BTreeMap<String, Looter>) -> Table {
    let mut table = Table::new(vec![
        Column::left("looter"),
        Column::left("account"),
        Column::right("searches"),
        Column::right("empty"),
        Column::right("silver"),
        Column::right("a search"),
        Column::right("item value"),
        Column::right("value a search"),
        Column::right("sold for"),
        Column::right("total"),
        Column::right("knee at"),
    ]);
    let mut household = Window::default();
    let mut sold_all = 0;
    for (name, looter) in looters {
        let t = looter.total();
        household.searches += t.searches;
        household.silver += t.silver;
        household.empty += t.empty;
        household.items += t.items;
        sold_all += looter.sold;
        table.rows.push(vec![
            Cell::Text(name.clone()),
            Cell::Text(valued.account_of(name).unwrap_or("?").to_owned()),
            Cell::Number(t.searches),
            Cell::Number(t.empty),
            Cell::Number(t.silver),
            Cell::Float(t.signal(Signal::Silver), 0),
            Cell::Number(t.items),
            Cell::Float(t.signal(Signal::Value), 0),
            Cell::Number(looter.sold),
            Cell::Number(t.silver + looter.sold),
            looter.knee.map_or(Cell::Empty, |i| {
                Cell::Number(i64::try_from(searches_at(i)).unwrap_or(0))
            }),
        ]);
    }
    table.footer = Some(vec![
        Cell::Text("household".to_owned()),
        Cell::Empty,
        Cell::Number(household.searches),
        Cell::Number(household.empty),
        Cell::Number(household.silver),
        Cell::Float(household.signal(Signal::Silver), 0),
        Cell::Number(household.items),
        Cell::Float(household.signal(Signal::Value), 0),
        Cell::Number(sold_all),
        Cell::Number(household.silver + sold_all),
        Cell::Empty,
    ]);
    table
}

/// The last [`WEEKS`] weeks' totals a looter: silver found and what the
/// week's finds sold for, ending with the week that ends at `to`.
fn weeks(conn: &Connection, valued: &Valuation, instance: &str, to: i64) -> Result<Chart, Error> {
    let week = 7 * 86_400;
    let first = to - week * i64::try_from(WEEKS).unwrap_or(8);
    let mut stmt = conn.prepare_cached(
        "SELECT character, (at - ?2) / ?3, COALESCE(SUM(amount), 0) FROM loot_events
         WHERE instance = ?1 AND kind IN ('searched', 'mugged', 'box_coins')
            AND at >= ?2 AND at < ?4
         GROUP BY 1, 2 ORDER BY 1, 2",
    )?;
    let mut totals: BTreeMap<String, Vec<i64>> = BTreeMap::new();
    let rows = stmt.query_map(params![instance, first, week, to], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, i64>(2)?,
        ))
    })?;
    for row in rows {
        let (name, index, silver) = row?;
        let slot = usize::try_from(index).unwrap_or(0).min(WEEKS - 1);
        totals.entry(name).or_insert_with(|| vec![0; WEEKS])[slot] += silver;
    }
    for item in valued.seen_in(first, to) {
        let slot = usize::try_from((item.first_seen - first) / week)
            .unwrap_or(0)
            .min(WEEKS - 1);
        totals
            .entry(item.finder.clone())
            .or_insert_with(|| vec![0; WEEKS])[slot] += item.sold;
    }
    #[allow(clippy::cast_precision_loss)]
    let series = totals
        .iter()
        .enumerate()
        .map(|(k, (name, weeks))| Series {
            name: name.clone(),
            values: weeks.iter().map(|n| *n as f64).collect(),
            hue: HUES[k % HUES.len()],
            hues: None,
        })
        .collect();
    Ok(Chart {
        kind: ChartKind::Bars,
        title: format!("the last {WEEKS} weeks: silver found and sold for, a looter"),
        unit: "silver".to_owned(),
        categories: (0..WEEKS)
            .map(|i| {
                hydra_net::eastern::format(hydra_net::eastern::date(
                    first + week * i64::try_from(i).unwrap_or(0),
                ))
            })
            .collect(),
        series,
        notes: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(searches: i64, silver: i64, empty: i64) -> Window {
        Window {
            searches,
            silver,
            empty,
            items: 0,
        }
    }

    #[test]
    fn the_knee_is_the_first_window_under_half_the_start() {
        let mut looter = Looter {
            windows: vec![
                window(100, 15_000, 10),
                window(100, 14_000, 12),
                window(100, 9_000, 20),
                window(100, 7_000, 40),
                window(100, 4_000, 60),
            ],
            ..Looter::default()
        };
        looter.find_knee(Signal::Silver);
        assert_eq!(looter.knee, Some(3));
        let shares = looter.shares(Signal::Silver);
        assert!((shares[0] - 100.0).abs() < f64::EPSILON);
        assert!((shares[3] - 46.666).abs() < 0.01);
        looter.find_knee(Signal::Empty);
        assert_eq!(looter.knee, Some(3), "double the start and past a quarter");
        looter.find_knee(Signal::Value);
        assert_eq!(looter.knee, Some(3));
        let mut flat = Looter {
            windows: vec![window(100, 15_000, 10), window(50, 7_000, 5)],
            ..Looter::default()
        };
        flat.find_knee(Signal::Silver);
        assert_eq!(
            flat.knee, None,
            "a partial window is read a search at a time"
        );
    }

    #[test]
    fn the_signals_are_read_a_search_at_a_time() {
        let w = Window {
            searches: 100,
            silver: 12_000,
            empty: 25,
            items: 8_000,
        };
        assert!((w.signal(Signal::Silver) - 120.0).abs() < f64::EPSILON);
        assert!((w.signal(Signal::Empty) - 25.0).abs() < f64::EPSILON);
        assert!((w.signal(Signal::Value) - 200.0).abs() < f64::EPSILON);
        assert_eq!(Signal::parse("empty"), Some(Signal::Empty));
        assert_eq!(Signal::parse("fast"), None);
    }
}
