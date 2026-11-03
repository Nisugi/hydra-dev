//! `.loot`: what was found and what it came to, from the ledger, as
//! blocks a window draws and lines a terminal says.
//!
//! The day, the week and the month are the game's, Eastern. An item's
//! path is its events in order: found on what, appraised for how much,
//! sold for how much where. Items are shared across the household by
//! their ids ([`crate::identity`]), so a sale counts for whoever sold, and
//! "found by" names who found. The cap ([`crate::value`]) is an account's,
//! by who searches.

use std::collections::BTreeMap;

use hydra_ledger::{Error, Ledger, Who};
use hydra_net::eastern;
use hydra_report::{Block, Cell, Chart, ChartKind, Column, Hue, Report, Series, Table, grouped};
use rusqlite::{Connection, params};

use crate::pace::Signal;
use crate::value::{Basis, Valuation};

/// What `.loot help` says.
pub const HELP: &[&str] = &[
    "loot             this character today: searches, mugs and boxes, items found and sold, silver by source, and the last ten items' paths",
    "loot all         every character today: items found and sold, and whose finds each sold",
    "loot creatures   this month's creatures by what they carried: searches, silver, items, and what the items sold for",
    "loot types       this month's items by type: found, appraised, sold and sold for",
    "loot boxes       the last twenty boxes: from what, opened by, inside, coins, fetched, fee and tip; loot box <id> opens one",
    "loot cap         this month's loot cap for this character's account, every find credited to its finder: estimated against realised, by type, over the month; loot cap last, the month before; loot cap all, every account",
    "loot book        the price book: what each name has been worth before the bonus, on average, learned from play; loot book <type or words> narrows it",
    "loot pace        this week's yield by searches into the week, a looter at a time, the knee marked; loot pace silver|empty|value picks the signal; loot pace last, the week before",
    "loot gems        ascension gemstones: searches this week and month, since the last, the average, everyone's standing, the last ten",
    "loot dust        gemstone dust, the same way",
    "loot keys        keys and locks found, against every search",
    "loot legendary   legendary treasures, against every search",
    "The game's day turns at midnight Eastern, the week on Sunday. Nothing is ever sent to the game: it is all read off searches, boxes, appraisals and sales as they happen.",
];

/// How many items the character's own report lists.
const SHOWN: usize = 10;

/// How many boxes `loot boxes` lists.
const BOXES_SHOWN: usize = 20;

/// How many names the book lists at most.
const BOOK_SHOWN: usize = 60;

/// The words after `loot`, answered for `who` at `now`, as lines.
///
/// # Errors
///
/// A word that is not one of the commands, or the ledger cannot be read.
pub fn answer(ledger: &Ledger, who: &Who, rest: &str, now: i64) -> Result<Vec<String>, String> {
    answer_report(ledger, who, rest, now).map(|report| report.text())
}

/// The words after `loot`, answered for `who` at `now`, as blocks.
///
/// # Errors
///
/// A word that is not one of the commands, or the ledger cannot be read.
pub fn answer_report(ledger: &Ledger, who: &Who, rest: &str, now: i64) -> Result<Report, String> {
    let mut words = rest.split_whitespace();
    let word = words.next().map(str::to_ascii_lowercase);
    let more: Vec<String> = words.map(str::to_ascii_lowercase).collect();
    let reader = ledger.reader().map_err(|e| e.to_string())?;
    let conn = reader.connection();
    let (today, tomorrow) = day_bounds(now);
    let (month, next_month) = month_bounds(now);
    let done = match word.as_deref() {
        None => own(conn, who, today, tomorrow),
        Some("all") => all(conn, &who.instance, today, tomorrow),
        Some("creatures") => creatures(conn, &who.instance, month, next_month),
        Some("types") => types(conn, who, month, next_month),
        Some("boxes") => crate::boxes::list(conn, who, BOXES_SHOWN),
        Some("box") => match more.first().and_then(|id| id.parse::<i64>().ok()) {
            Some(id) => crate::boxes::one(conn, id),
            None => return Err("loot box takes the box's item number.".to_owned()),
        },
        Some("cap") => {
            let valued = Valuation::of(conn, &who.instance).map_err(|e| e.to_string())?;
            let (from, to) = if more.iter().any(|w| w == "last") {
                previous_month_bounds(now)
            } else {
                (month, next_month)
            };
            if more.iter().any(|w| w == "all") {
                Ok(cap_all(&valued, from, to))
            } else {
                Ok(cap(&valued, who, from, to, now))
            }
        }
        Some("book") => {
            let valued = Valuation::of(conn, &who.instance).map_err(|e| e.to_string())?;
            Ok(book(&valued, &more))
        }
        Some("pace") => {
            let valued = Valuation::of(conn, &who.instance).map_err(|e| e.to_string())?;
            let signal = more
                .iter()
                .find_map(|w| Signal::parse(w))
                .unwrap_or(Signal::Silver);
            let back = usize::from(more.iter().any(|w| w == "last"));
            let (from, to) = week_bounds(now, back);
            crate::pace::report(conn, &valued, &who.instance, from, to, signal)
        }
        Some(word) if let Some(find) = crate::finds::Find::parse(word) => {
            crate::finds::report(conn, who, find, now)
        }
        Some("help") => {
            return Ok(Report::from_lines(
                HELP.iter().map(|&line| line.to_owned()).collect(),
            ));
        }
        Some(other) => {
            return Err(format!(
                "`{other}` is not a loot word; loot help lists them."
            ));
        }
    };
    done.map_err(|e| e.to_string())
}

/// A report asked for on a command line, `loot ...`, answered for `who`
/// at `now`, as lines.
///
/// # Errors
///
/// The line is not a loot line, or the ledger cannot be read.
pub fn run(ledger: &Ledger, who: &Who, line: &str, now: i64) -> Result<Vec<String>, String> {
    run_report(ledger, who, line, now).map(|report| report.text())
}

/// A report asked for on a command line, `loot ...`, answered for `who`
/// at `now`, as blocks: what a window that draws the reports runs.
///
/// # Errors
///
/// The line is not a loot line, or the ledger cannot be read.
pub fn run_report(ledger: &Ledger, who: &Who, line: &str, now: i64) -> Result<Report, String> {
    let line = line.trim().trim_start_matches(['.', ';']);
    let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    if !word.eq_ignore_ascii_case("loot") {
        return Err(format!("{word} is not a loot report."));
    }
    answer_report(ledger, who, rest, now)
}

/// The Eastern day `now` falls in, as seconds: its start, and the next's.
pub(crate) fn day_bounds(now: i64) -> (i64, i64) {
    let date = eastern::date(now);
    let days = eastern::days_from_civil(date);
    (
        eastern::midnight(date),
        eastern::midnight(eastern::civil_from_days(days + 1)),
    )
}

/// The Eastern month `now` falls in, as seconds: its start, and the next's.
pub(crate) fn month_bounds(now: i64) -> (i64, i64) {
    let (y, m, _) = eastern::date(now);
    (
        eastern::midnight((y, m, 1)),
        eastern::midnight(month_after(y, m)),
    )
}

/// The first day of the month after `(y, m)`.
fn month_after(y: i64, m: i64) -> (i64, i64, i64) {
    if m == 12 {
        (y + 1, 1, 1)
    } else {
        (y, m + 1, 1)
    }
}

/// The Eastern month before the one `now` falls in.
pub(crate) fn previous_month_bounds(now: i64) -> (i64, i64) {
    let (y, m, _) = eastern::date(now);
    let (py, pm) = if m == 1 { (y - 1, 12) } else { (y, m - 1) };
    (eastern::midnight((py, pm, 1)), eastern::midnight((y, m, 1)))
}

/// The game's week `back` weeks before the one `now` falls in, as seconds:
/// its Sunday midnight, and the next's.
pub(crate) fn week_bounds(now: i64, back: usize) -> (i64, i64) {
    let start = eastern::days_from_civil(eastern::week_start(eastern::date(now)))
        - 7 * i64::try_from(back).unwrap_or(0);
    (
        eastern::midnight(eastern::civil_from_days(start)),
        eastern::midnight(eastern::civil_from_days(start + 7)),
    )
}

/// A moment as the game's day and clock, Eastern: `2026-10-27 21:14`.
pub(crate) fn stamp(at: i64) -> String {
    let local = at + eastern::offset(at);
    let seconds = local.rem_euclid(86_400);
    format!(
        "{} {:02}:{:02}",
        eastern::format(eastern::date(at)),
        seconds / 3600,
        seconds % 3600 / 60
    )
}

/// One character's day: the counts as a card, silver by source, then the
/// last items' paths.
fn own(conn: &Connection, who: &Who, from: i64, to: i64) -> Result<Report, Error> {
    let count = |kind: &str| -> Result<(i64, i64), Error> {
        conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(amount), 0) FROM loot_events
             WHERE instance = ?1 AND character = ?2 AND kind = ?3 AND at >= ?4 AND at < ?5",
            params![who.instance, who.character, kind, from, to],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
    };
    let (searched, search_silver) = count("searched")?;
    let (mugged, mug_silver) = count("mugged")?;
    let (boxes, _) = count("box_opened")?;
    let (_, box_silver) = count("box_coins")?;
    let (found, _) = count("found")?;
    let (sold, sold_silver) = count("sold")?;
    let mut report = Report::default();
    report.heading(format!(
        "{}, today ({})",
        who.character,
        eastern::format(eastern::date(from))
    ));
    report.push(Block::Facts(vec![
        ("searched".to_owned(), Cell::Number(searched)),
        ("mugged".to_owned(), Cell::Number(mugged)),
        ("boxes opened".to_owned(), Cell::Number(boxes)),
        (
            "silver found".to_owned(),
            Cell::Number(search_silver + mug_silver + box_silver),
        ),
        ("items found".to_owned(), Cell::Number(found)),
        ("sold".to_owned(), Cell::Number(sold)),
        ("sold for".to_owned(), Cell::Number(sold_silver)),
    ]));
    let sources = [
        ("searches", search_silver, Hue::Primary),
        ("mugs", mug_silver, Hue::Secondary),
        ("boxes", box_silver, Hue::Tertiary),
        ("sales", sold_silver, Hue::Good),
    ];
    if sources.iter().any(|(_, n, _)| *n > 0) {
        #[allow(clippy::cast_precision_loss)]
        let series = sources
            .iter()
            .map(|(name, n, hue)| Series {
                name: (*name).to_owned(),
                values: vec![*n as f64],
                hue: *hue,
                hues: None,
            })
            .collect();
        report.push(Block::Chart(Chart {
            kind: ChartKind::Stacked,
            title: "silver by source".to_owned(),
            unit: "silver".to_owned(),
            categories: vec!["today".to_owned()],
            series,
            notes: Vec::new(),
        }));
    }
    let paths = paths(conn, who, SHOWN)?;
    if !paths.is_empty() {
        report.heading(format!("The last {}", paths.len()));
        let mut table = Table::new(vec![Column::left("item"), Column::left("path")]);
        for (name, path) in paths {
            table.rows.push(vec![Cell::Text(name), Cell::Text(path)]);
        }
        report.push(Block::Table(table));
    }
    Ok(report)
}

/// The last `limit` items this character saw, each with its path.
fn paths(conn: &Connection, who: &Who, limit: usize) -> Result<Vec<(String, String)>, Error> {
    let mut items = conn.prepare_cached(
        "SELECT id, name FROM items
         WHERE instance = ?1 AND character = ?2
         ORDER BY last_seen DESC, id DESC LIMIT ?3",
    )?;
    let limit = i64::try_from(limit).unwrap_or(i64::MAX);
    let rows: Vec<(i64, String)> = items
        .query_map(params![who.instance, who.character, limit], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?
        .collect::<Result<_, _>>()?;
    let mut events = conn.prepare_cached(
        "SELECT kind, subject, amount, character FROM loot_events
         WHERE item_id = ?1 ORDER BY at, id",
    )?;
    let mut out = Vec::new();
    for (id, name) in rows {
        let steps: Vec<String> = events
            .query_map(params![id], |row| {
                let kind: String = row.get(0)?;
                let subject: Option<String> = row.get(1)?;
                let amount: Option<i64> = row.get(2)?;
                let by: String = row.get(3)?;
                Ok(step(&kind, subject.as_deref(), amount, &by, &who.character))
            })?
            .collect::<Result<_, _>>()?;
        out.push((name, steps.join(" > ")));
    }
    Ok(out)
}

/// One step of an item's path, in words.
fn step(kind: &str, subject: Option<&str>, amount: Option<i64>, by: &str, own: &str) -> String {
    let who = if by == own {
        String::new()
    } else {
        format!(" by {by}")
    };
    let subject = subject.unwrap_or("");
    match kind {
        "found" => format!("found on {subject}{who}"),
        "box_opened" => format!("opened{who}"),
        "box_coins" => format!("{} silver inside{who}", grouped(amount.unwrap_or(0))),
        "appraised" => format!(
            "appraised {} at {subject}{who}",
            grouped(amount.unwrap_or(0))
        ),
        "sold" => format!("sold {} at {subject}{who}", grouped(amount.unwrap_or(0))),
        "skinned" => format!("skinned from {subject}{who}"),
        "loresong" => format!("sung at {}{who}", grouped(amount.unwrap_or(0))),
        "purified" => format!("purified{who}"),
        "shattered" => format!("shattered{who}"),
        "skin_appraised" | "bundle_valued" => format!("appraised by hand{who}"),
        "bundled" => format!("bundled{who}"),
        "gem_refused" => format!("too valuable for {subject}{who}"),
        "worthless" => format!("worthless to {subject}{who}"),
        "sold_bulk" => format!(
            "sold with the rest of the bag for {} at {subject}{who}",
            grouped(amount.unwrap_or(0))
        ),
        "duplicated" => format!("duplicated{who}"),
        "ransomed" => format!(
            "given up for {} off a ticket{who}",
            grouped(amount.unwrap_or(0))
        ),
        "pool_dropped" => format!("to the pool{who}"),
        "pool_returned" | "pool_returned_ambiguous" => format!("back from the pool{who}"),
        other => format!("{other}{who}"),
    }
}

/// Every character's day: found, sold, and whose finds were sold.
fn all(conn: &Connection, instance: &str, from: i64, to: i64) -> Result<Report, Error> {
    let mut characters = conn.prepare_cached(
        "SELECT DISTINCT character FROM loot_events
         WHERE instance = ?1 AND at >= ?2 AND at < ?3 ORDER BY character",
    )?;
    let names: Vec<String> = characters
        .query_map(params![instance, from, to], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    let mut report = Report::default();
    report.heading(format!(
        "Loot today ({})",
        eastern::format(eastern::date(from))
    ));
    if names.is_empty() {
        report.note("No loot is on file today.");
        return Ok(report);
    }
    let mut table = Table::new(vec![
        Column::left("character"),
        Column::right("items found"),
        Column::right("silver found"),
        Column::right("sold"),
        Column::right("sold for"),
        Column::left("of which found by"),
    ]);
    let mut sold_for: Vec<(String, f64)> = Vec::new();
    for name in names {
        let who = Who::new(instance, name.as_str());
        let (found, silver): (i64, i64) = conn.query_row(
            "SELECT
                (SELECT COUNT(*) FROM loot_events WHERE instance = ?1 AND character = ?2
                    AND kind = 'found' AND at >= ?3 AND at < ?4),
                (SELECT COALESCE(SUM(amount), 0) FROM loot_events WHERE instance = ?1
                    AND character = ?2 AND kind IN ('searched', 'mugged', 'box_coins')
                    AND at >= ?3 AND at < ?4)",
            params![who.instance, who.character, from, to],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let (sold, sold_silver): (i64, i64) = conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(amount), 0) FROM loot_events
             WHERE instance = ?1 AND character = ?2 AND kind = 'sold' AND at >= ?3 AND at < ?4",
            params![who.instance, who.character, from, to],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let mut finders = conn.prepare_cached(
            "SELECT f.character, COUNT(*), COALESCE(SUM(s.amount), 0) FROM loot_events s
             JOIN loot_events f ON f.item_id = s.item_id AND f.kind = 'found'
                AND f.character <> s.character
             WHERE s.instance = ?1 AND s.character = ?2 AND s.kind = 'sold'
                AND s.at >= ?3 AND s.at < ?4
             GROUP BY f.character ORDER BY f.character",
        )?;
        let others: Vec<String> = finders
            .query_map(params![who.instance, who.character, from, to], |row| {
                Ok(format!(
                    "{} {} ({})",
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(0)?,
                    grouped(row.get::<_, i64>(2)?)
                ))
            })?
            .collect::<Result<_, _>>()?;
        #[allow(clippy::cast_precision_loss)]
        sold_for.push((name.clone(), sold_silver as f64));
        table.rows.push(vec![
            Cell::Text(name),
            Cell::Number(found),
            Cell::Number(silver),
            Cell::Number(sold),
            Cell::Number(sold_silver),
            Cell::Text(others.join(", ")),
        ]);
    }
    report.push(Block::Table(table));
    if sold_for.iter().any(|(_, n)| *n > 0.0) {
        report.push(Block::Chart(Chart::one(
            ChartKind::Rows,
            "sold for, by seller",
            "silver",
            sold_for.iter().map(|(n, _)| n.clone()).collect(),
            sold_for.iter().map(|(_, v)| *v).collect(),
            Hue::Good,
        )));
    }
    Ok(report)
}

/// The month's creatures by what they carried.
fn creatures(conn: &Connection, instance: &str, from: i64, to: i64) -> Result<Report, Error> {
    let mut stmt = conn.prepare_cached(
        "SELECT e.subject,
            SUM(CASE WHEN e.kind IN ('searched', 'mugged') THEN 1 ELSE 0 END),
            COALESCE(SUM(CASE WHEN e.kind IN ('searched', 'mugged') THEN e.amount END), 0),
            SUM(CASE WHEN e.kind = 'found' THEN 1 ELSE 0 END),
            COALESCE((SELECT SUM(s.amount) FROM loot_events s
                WHERE s.kind = 'sold' AND s.item_id IN
                    (SELECT f.item_id FROM loot_events f WHERE f.kind = 'found'
                        AND f.subject = e.subject AND f.instance = e.instance
                        AND f.at >= ?2 AND f.at < ?3)), 0)
         FROM loot_events e
         WHERE e.instance = ?1 AND e.kind IN ('searched', 'mugged', 'found')
            AND e.subject IS NOT NULL AND e.at >= ?2 AND e.at < ?3
         GROUP BY e.subject
         ORDER BY 5 DESC, 3 DESC, 2 DESC",
    )?;
    let rows: Vec<(String, i64, i64, i64, i64)> = stmt
        .query_map(params![instance, from, to], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
            ))
        })?
        .collect::<Result<_, _>>()?;
    let (y, m, _) = eastern::date(from);
    let mut report = Report::default();
    report.heading(format!("Creatures by loot, {y:04}-{m:02}"));
    if rows.is_empty() {
        report.note("No creature searched this month is on file.");
        return Ok(report);
    }
    let mut table = Table::new(vec![
        Column::left("creature"),
        Column::right("searches"),
        Column::right("silver"),
        Column::right("items"),
        Column::right("sold for"),
    ]);
    table.sortable = true;
    for (name, searches, silver, items, sold) in &rows {
        table.rows.push(vec![
            Cell::Text(name.clone()),
            Cell::Number(*searches),
            Cell::Number(*silver),
            Cell::Number(*items),
            Cell::Number(*sold),
        ]);
    }
    report.push(Block::Table(table));
    #[allow(clippy::cast_precision_loss)]
    let top: Vec<(String, f64)> = rows
        .iter()
        .take(SHOWN)
        .map(|(name, _, silver, _, sold)| (name.clone(), (silver + sold) as f64))
        .collect();
    if top.iter().any(|(_, v)| *v > 0.0) {
        report.push(Block::Chart(Chart::one(
            ChartKind::Rows,
            "silver carried and sold for, the top creatures",
            "silver",
            top.iter().map(|(n, _)| n.clone()).collect(),
            top.iter().map(|(_, v)| *v).collect(),
            Hue::Primary,
        )));
    }
    Ok(report)
}

/// The month's items by type: how many were first seen, what the shops
/// said they were worth in all, how many sold and for how much.
fn types(conn: &Connection, who: &Who, from: i64, to: i64) -> Result<Report, Error> {
    let mut stmt = conn.prepare_cached(
        "SELECT COALESCE(i.type, 'other'), COUNT(*),
            COALESCE(SUM((SELECT MAX(COALESCE(a.worth, a.amount)) FROM loot_events a
                WHERE a.item_id = i.id AND a.kind = 'appraised')), 0),
            SUM(EXISTS (SELECT 1 FROM loot_events s WHERE s.item_id = i.id AND s.kind = 'sold')),
            COALESCE(SUM((SELECT SUM(s.amount) FROM loot_events s
                WHERE s.item_id = i.id AND s.kind = 'sold')), 0)
         FROM items i
         WHERE i.instance = ?1 AND i.character = ?2 AND i.first_seen >= ?3 AND i.first_seen < ?4
         GROUP BY 1
         ORDER BY 5 DESC, 3 DESC, 2 DESC",
    )?;
    let rows: Vec<(String, i64, i64, i64, i64)> = stmt
        .query_map(params![who.instance, who.character, from, to], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
            ))
        })?
        .collect::<Result<_, _>>()?;
    let (y, m, _) = eastern::date(from);
    let mut report = Report::default();
    report.heading(format!("{}, items by type, {y:04}-{m:02}", who.character));
    if rows.is_empty() {
        report.note("No item found this month is on file.");
        return Ok(report);
    }
    let mut table = Table::new(vec![
        Column::left("type"),
        Column::right("found"),
        Column::right("appraised"),
        Column::right("sold"),
        Column::right("sold for"),
    ]);
    table.sortable = true;
    let (mut found, mut appraised, mut sold, mut fetched) = (0, 0, 0, 0);
    for (kind, items, worth, sold_items, amount) in &rows {
        found += items;
        appraised += worth;
        sold += sold_items;
        fetched += amount;
        table.rows.push(vec![
            Cell::Text(kind.clone()),
            Cell::Number(*items),
            Cell::Number(*worth),
            Cell::Number(*sold_items),
            Cell::Number(*amount),
        ]);
    }
    table.footer = Some(vec![
        Cell::Text("all".to_owned()),
        Cell::Number(found),
        Cell::Number(appraised),
        Cell::Number(sold),
        Cell::Number(fetched),
    ]);
    report.push(Block::Table(table));
    #[allow(clippy::cast_precision_loss)]
    let sold_for: Vec<(String, f64)> = rows
        .iter()
        .filter(|(_, _, _, _, amount)| *amount > 0)
        .map(|(kind, _, _, _, amount)| (kind.clone(), *amount as f64))
        .collect();
    if !sold_for.is_empty() {
        report.push(Block::Chart(Chart::one(
            ChartKind::Rows,
            "sold for, by type",
            "silver",
            sold_for.iter().map(|(n, _)| n.clone()).collect(),
            sold_for.iter().map(|(_, v)| *v).collect(),
            Hue::Good,
        )));
    }
    Ok(report)
}

/// The account `who` is played on, as the ledger knows it, else the
/// character's own name standing in for one.
fn account_for<'a>(valued: &'a Valuation, who: &'a Who) -> (&'a str, bool) {
    valued
        .account_of(&who.character)
        .map_or((who.character.as_str(), false), |account| (account, true))
}

/// Whether an item is credited to `account`: its finder's account, or
/// the finder's own name when no account is known.
fn credited(valued: &Valuation, item: &crate::value::Item, account: &str) -> bool {
    valued
        .account_of(&item.finder)
        .unwrap_or(item.finder.as_str())
        == account
}

/// Sums over a set of items: estimated, realised, and how many by basis.
#[derive(Debug, Default, Clone, Copy)]
struct Sums {
    items: i64,
    own: i64,
    book: i64,
    unvalued: i64,
    estimated: i64,
    realised: i64,
}

impl Sums {
    fn add(&mut self, item: &crate::value::Item) {
        self.items += 1;
        self.realised += item.sold;
        match (item.value, item.basis) {
            (Some(v), Basis::Book) => {
                self.book += v;
                self.estimated += v;
            }
            (Some(v), _) => {
                self.own += v;
                self.estimated += v;
            }
            (None, _) => self.unvalued += 1,
        }
    }
}

/// The loot cap for `who`'s account over `[from, to)`: estimated against
/// realised, by type, over the month's days.
fn cap(valued: &Valuation, who: &Who, from: i64, to: i64, now: i64) -> Report {
    let (account, known) = account_for(valued, who);
    let (y, m, _) = eastern::date(from);
    let mut report = Report::default();
    report.heading(format!(
        "Loot cap, {}, {y:04}-{m:02}",
        valued.played_on(account)
    ));
    let items: Vec<&crate::value::Item> = valued
        .seen_in(from, to)
        .filter(|item| credited(valued, item, account))
        .collect();
    let mut whole = Sums::default();
    let mut by_type: BTreeMap<&str, Sums> = BTreeMap::new();
    for item in &items {
        whole.add(item);
        by_type.entry(item.kind.as_str()).or_default().add(item);
    }
    let days_left = ((to - now.max(from)).max(0) + 86_399) / 86_400;
    report.push(Block::Facts(vec![
        ("estimated".to_owned(), Cell::Number(whole.estimated)),
        ("realised".to_owned(), Cell::Number(whole.realised)),
        (
            "gap".to_owned(),
            Cell::Number(whole.estimated - whole.realised),
        ),
        ("items".to_owned(), Cell::Number(whole.items)),
        ("book-valued".to_owned(), Cell::Number(whole.book)),
        ("unvalued items".to_owned(), Cell::Number(whole.unvalued)),
        ("days left".to_owned(), Cell::Number(days_left)),
    ]));
    if items.is_empty() {
        report.note("No item credited to this character's account this month is on file.");
        return report;
    }
    let mut ordered: Vec<(&str, Sums)> = by_type.into_iter().collect();
    ordered.sort_by_key(|(_, sums)| std::cmp::Reverse(sums.estimated));
    report.push(Block::Table(cap_table(&ordered, whole)));
    report.push(Block::Chart(cap_by_type(&ordered)));
    report.push(Block::Chart(cap_over_days(&items, from, to, now)));
    let mut note = String::from(
        "Credited to the finder, counted with every character played on the finder's account, \
         which is named by its characters; realised is what sold, as paid. \
         An item's own value is its loresong, the gem shop's word, a refusal (the pawn cap), \
         an appraisal or a sale with the bonus divided out; one with none takes the price \
         book's figure for its name.",
    );
    if !known {
        note.push_str(" No account is on file for this character yet: the character stands in for one until a login names it.");
    }
    let unvalued: Vec<&str> = items
        .iter()
        .filter(|item| item.value.is_none())
        .map(|item| item.name.as_str())
        .take(8)
        .collect();
    if !unvalued.is_empty() {
        note.push_str(" Unvalued: ");
        note.push_str(&unvalued.join(", "));
        note.push('.');
    }
    report.note(note);
    report
}

/// The cap by type, the whole under a rule.
fn cap_table(ordered: &[(&str, Sums)], whole: Sums) -> Table {
    let mut table = Table::new(vec![
        Column::left("type"),
        Column::right("items"),
        Column::right("own value"),
        Column::right("book value"),
        Column::right("estimated"),
        Column::right("realised"),
        Column::right("unvalued"),
    ]);
    table.sortable = true;
    for (kind, sums) in ordered {
        table.rows.push(vec![
            Cell::Text((*kind).to_owned()),
            Cell::Number(sums.items),
            Cell::Number(sums.own),
            Cell::Number(sums.book),
            Cell::Number(sums.estimated),
            Cell::Number(sums.realised),
            Cell::Number(sums.unvalued),
        ]);
    }
    table.footer = Some(vec![
        Cell::Text("all".to_owned()),
        Cell::Number(whole.items),
        Cell::Number(whole.own),
        Cell::Number(whole.book),
        Cell::Number(whole.estimated),
        Cell::Number(whole.realised),
        Cell::Number(whole.unvalued),
    ]);
    table
}

/// Estimated against realised, a pair of bars a type.
#[allow(clippy::cast_precision_loss)]
fn cap_by_type(ordered: &[(&str, Sums)]) -> Chart {
    Chart {
        kind: ChartKind::Bars,
        title: "estimated against realised, by type".to_owned(),
        unit: "silver".to_owned(),
        categories: ordered.iter().map(|(k, _)| (*k).to_owned()).collect(),
        series: vec![
            Series {
                name: "estimated".to_owned(),
                values: ordered.iter().map(|(_, s)| s.estimated as f64).collect(),
                hue: Hue::Primary,
                hues: None,
            },
            Series {
                name: "realised".to_owned(),
                values: ordered.iter().map(|(_, s)| s.realised as f64).collect(),
                hue: Hue::Good,
                hues: None,
            },
        ],
        notes: Vec::new(),
    }
}

/// Estimated and realised cumulative over the month's days, up to today.
#[allow(clippy::cast_precision_loss)]
fn cap_over_days(items: &[&crate::value::Item], from: i64, to: i64, now: i64) -> Chart {
    let last_day = eastern::date(now.min(to - 1).max(from)).2;
    let day_of = |at: i64| {
        usize::try_from(eastern::date(at).2)
            .unwrap_or(1)
            .clamp(1, 31)
    };
    let mut est = vec![0_i64; usize::try_from(last_day).unwrap_or(1) + 1];
    let mut real = vec![0_i64; est.len()];
    for item in items {
        let day = day_of(item.first_seen).min(est.len() - 1);
        est[day] += item.value.unwrap_or(0);
        if let Some(sold_at) = item.sold_at
            && sold_at >= from
            && sold_at < to
        {
            let day = day_of(sold_at).min(real.len() - 1);
            real[day] += item.sold;
        }
    }
    let mut est_run = 0;
    let mut real_run = 0;
    let (mut est_cum, mut real_cum) = (Vec::new(), Vec::new());
    for day in 1..est.len() {
        est_run += est[day];
        real_run += real[day];
        est_cum.push(est_run as f64);
        real_cum.push(real_run as f64);
    }
    Chart {
        kind: ChartKind::Lines,
        title: "over the month, cumulative".to_owned(),
        unit: "silver".to_owned(),
        categories: (1..est.len()).map(|d| d.to_string()).collect(),
        series: vec![
            Series {
                name: "estimated".to_owned(),
                values: est_cum,
                hue: Hue::Primary,
                hues: None,
            },
            Series {
                name: "realised".to_owned(),
                values: real_cum,
                hue: Hue::Good,
                hues: None,
            },
        ],
        notes: Vec::new(),
    }
}

/// Every account's cap over `[from, to)`, side by side, each named by
/// the characters played on it.
fn cap_all(valued: &Valuation, from: i64, to: i64) -> Report {
    let (y, m, _) = eastern::date(from);
    let mut report = Report::default();
    report.heading(format!("Loot cap, every account, {y:04}-{m:02}"));
    let mut by_account: BTreeMap<&str, (Sums, BTreeMap<&str, i64>)> = BTreeMap::new();
    for item in valued.seen_in(from, to) {
        let account = valued
            .account_of(&item.finder)
            .unwrap_or(item.finder.as_str());
        let entry = by_account.entry(account).or_default();
        entry.0.add(item);
        *entry.1.entry(item.finder.as_str()).or_default() += 1;
    }
    if by_account.is_empty() {
        report.note("No item found this month is on file.");
        return report;
    }
    let mut table = Table::new(vec![
        Column::left("account's characters"),
        Column::left("finders"),
        Column::right("items"),
        Column::right("estimated"),
        Column::right("realised"),
        Column::right("unvalued"),
    ]);
    for (account, (sums, finders)) in &by_account {
        table.rows.push(vec![
            Cell::Text(valued.played_on(account)),
            Cell::Text(
                finders
                    .iter()
                    .map(|(name, n)| format!("{name} ({n})"))
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            Cell::Number(sums.items),
            Cell::Number(sums.estimated),
            Cell::Number(sums.realised),
            Cell::Number(sums.unvalued),
        ]);
    }
    report.push(Block::Table(table));
    #[allow(clippy::cast_precision_loss)]
    report.push(Block::Chart(Chart {
        kind: ChartKind::Bars,
        title: "estimated against realised, by account".to_owned(),
        unit: "silver".to_owned(),
        categories: by_account.keys().map(|k| valued.played_on(k)).collect(),
        series: vec![
            Series {
                name: "estimated".to_owned(),
                values: by_account
                    .values()
                    .map(|(s, _)| s.estimated as f64)
                    .collect(),
                hue: Hue::Primary,
                hues: None,
            },
            Series {
                name: "realised".to_owned(),
                values: by_account
                    .values()
                    .map(|(s, _)| s.realised as f64)
                    .collect(),
                hue: Hue::Good,
                hues: None,
            },
        ],
        notes: Vec::new(),
    }));
    report.note(
        "Each account is named by the characters played on it; a character with no account on \
         file is its own column until a login names one.",
    );
    report
}

/// The price book: each name's average own value, how many taught it and
/// the last; `words` narrow it to a type or to names holding them all.
fn book(valued: &Valuation, words: &[String]) -> Report {
    let mut kinds: BTreeMap<String, &str> = BTreeMap::new();
    for item in &valued.items {
        kinds
            .entry(Valuation::key(&item.kind, &item.name, &item.noun))
            .or_insert(item.kind.as_str());
    }
    let mut rows: Vec<(&String, &str, &crate::value::Entry)> = valued
        .book
        .iter()
        .map(|(key, entry)| (key, kinds.get(key).copied().unwrap_or("other"), entry))
        .filter(|(key, kind, _)| {
            words.iter().all(|w| {
                *kind == w.as_str()
                    || key.contains(w.as_str())
                    || key.strip_prefix("box:") == Some(w)
            })
        })
        .collect();
    rows.sort_by(|a, b| b.2.count.cmp(&a.2.count).then_with(|| a.0.cmp(b.0)));
    let mut report = Report::default();
    report.heading(if words.is_empty() {
        "The price book".to_owned()
    } else {
        format!("The price book, {}", words.join(" "))
    });
    if rows.is_empty() {
        report.note("Nothing valued yet matches.");
        return report;
    }
    let mut table = Table::new(vec![
        Column::left("name"),
        Column::left("type"),
        Column::right("average"),
        Column::right("count"),
        Column::left("last"),
    ]);
    table.sortable = true;
    let shown = rows.len().min(BOOK_SHOWN);
    for (key, kind, entry) in &rows[..shown] {
        table.rows.push(vec![
            Cell::Text(key.strip_prefix("box:").unwrap_or(key).to_owned()),
            Cell::Text((*kind).to_owned()),
            Cell::Number(entry.average()),
            Cell::Number(entry.count),
            Cell::Time(stamp(entry.last_at), entry.last_at),
        ]);
    }
    report.push(Block::Table(table));
    if rows.len() > shown {
        report.note(format!(
            "{} more names; narrow it with a type or words.",
            rows.len() - shown
        ));
    }
    report.note("A base value before any bonus, averaged over every appraisal, sale, loresong and opened box in the household; a skin's is rough.");
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use hydra_model::state::loot::{ItemRef, LootEvent};

    fn item(id: &str, name: &str, noun: &str) -> ItemRef {
        ItemRef {
            id: id.to_owned(),
            name: name.to_owned(),
            noun: noun.to_owned(),
        }
    }

    /// A day of Zoleta's loot, a sale of Nisugi's, and a gemstone: 250
    /// searches, a wand on every fifth, a box on every fiftieth.
    fn seed(ledger: &Ledger, now: i64) {
        let who = Who::new("prime", "Zoleta");
        let mut recorder = crate::Recorder::open(ledger, who).unwrap_or_else(|e| panic!("{e}"));
        let mut selling = crate::Recorder::open(ledger, Who::new("prime", "Nisugi"))
            .unwrap_or_else(|e| panic!("{e}"));
        let context = crate::Context {
            room: Some("7120".to_owned()),
            town: Some("Icemule Trace".to_owned()),
            bonus: Some(17),
        };
        let facts = crate::Facts {
            account: Some("second".to_owned()),
            ..crate::Facts::default()
        };
        recorder
            .facts(&facts, now - 3_600)
            .unwrap_or_else(|e| panic!("{e}"));
        let here = crate::Context::in_room(Some("7120"));
        for i in 0..250_i64 {
            let at = now - 3_000 + i * 10;
            let wand = item(&format!("{}", 1_000 + i), "smooth amber wand", "wand");
            let strongbox = item(&format!("{}", 5_000 + i), "iron strongbox", "strongbox");
            let mut items = Vec::new();
            if i % 5 == 0 {
                items.push(wand);
            }
            if i % 50 == 0 {
                items.push(strongbox.clone());
            }
            let searched = LootEvent::Searched {
                creature: item(&format!("{}", 9_000 + i), "gigas berserker", "berserker"),
                silver: if i % 3 == 0 { None } else { Some(600 - i) },
                items,
            };
            recorder
                .record_in(&searched, at, &here)
                .unwrap_or_else(|e| panic!("{e}"));
            if i % 50 == 0 {
                let opened = LootEvent::BoxOpened {
                    container: strongbox.clone(),
                    items: vec![item(&format!("{}", 7_000 + i), "blue crystal", "crystal")],
                };
                recorder
                    .record_in(&opened, at + 1, &here)
                    .unwrap_or_else(|e| panic!("{e}"));
                let coins = LootEvent::BoxCoins {
                    container: strongbox,
                    silver: 1_500,
                };
                recorder
                    .record_in(&coins, at + 2, &here)
                    .unwrap_or_else(|e| panic!("{e}"));
            }
        }
        let appraised = LootEvent::Appraised {
            item: item("1000", "smooth amber wand", "wand"),
            worth: None,
            offered: 1_170,
            shop: "Cendadric".to_owned(),
            trade: hydra_model::state::loot::Trade::Pawn,
        };
        selling
            .record_in(&appraised, now - 100, &context)
            .unwrap_or_else(|e| panic!("{e}"));
        let sold = LootEvent::Sold {
            item: item("1000", "smooth amber wand", "wand"),
            silver: 1_170,
            shop: "Cendadric".to_owned(),
            trade: hydra_model::state::loot::Trade::Pawn,
        };
        selling
            .record_in(&sold, now - 90, &context)
            .unwrap_or_else(|e| panic!("{e}"));
        let gemstone = LootEvent::GemstoneFound {
            item: item("8000", "faceted wyrm's heart sapphire", "sapphire"),
            finder: None,
            creature: Some(item("9001", "gigas berserker", "berserker")),
        };
        recorder
            .record(&gemstone, now - 50)
            .unwrap_or_else(|e| panic!("{e}"));
    }

    #[test]
    fn every_word_answers_over_a_ledger_with_a_day_of_loot() {
        let dir = std::env::temp_dir().join(format!("hydra-loot-report-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ledger = Ledger::open(dir.join("hydra.db")).unwrap_or_else(|e| panic!("{e}"));
        let now = 1_761_600_000;
        let who = Who::new("prime", "Zoleta");
        seed(&ledger, now);
        let words = [
            "",
            "all",
            "creatures",
            "types",
            "boxes",
            "box 1",
            "cap",
            "cap last",
            "cap all",
            "book",
            "book wand",
            "pace",
            "pace empty",
            "pace value",
            "pace last",
            "gems",
            "dust",
            "keys",
            "legendary",
            "help",
        ];
        for word in words {
            let report = answer_report(&ledger, &who, word, now)
                .unwrap_or_else(|e| panic!("loot {word}: {e}"));
            assert!(!report.text().is_empty(), "loot {word} says nothing");
        }
        let pace = answer(&ledger, &who, "pace", now).unwrap_or_else(|e| panic!("{e}"));
        assert!(
            pace.iter().any(|line| line.contains("Zoleta")),
            "the looter is named: {pace:?}"
        );
        let cap = answer(&ledger, &who, "cap", now).unwrap_or_else(|e| panic!("{e}"));
        assert!(
            cap.iter().any(|line| line.starts_with("Loot cap, Zoleta,")),
            "the account's character is named: {cap:?}"
        );
        assert!(
            !cap.iter().any(|line| line.contains("second")),
            "the account is never named: {cap:?}"
        );
        assert!(
            !pace.iter().any(|line| line.contains("second")),
            "the account is never named: {pace:?}"
        );
        assert!(answer_report(&ledger, &who, "box", now).is_err());
        assert!(answer_report(&ledger, &who, "nonsense", now).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
