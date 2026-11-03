//! Boxes whole: each box with where it came from, who opened it, what was
//! inside, the coins, and the locksmith pool's fee and tip.

use hydra_ledger::{Error, Who};
use hydra_report::{Block, Cell, Column, Report, Table};
use rusqlite::{Connection, params};

use crate::report::stamp;

/// One box, as the rows tell it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Box {
    /// Its row.
    pub id: i64,
    /// Its name.
    pub name: String,
    /// The creature it was found on, when known.
    pub from: Option<String>,
    /// Who found it, and when.
    pub found_by: Option<(String, i64)>,
    /// Who opened it, and when.
    pub opened_by: Option<(String, i64)>,
    /// The coins gathered out of it.
    pub coins: i64,
    /// The pool's fee and tip, and who dropped it, when it went there.
    pub pool: Option<(i64, i64, String)>,
    /// What was inside: each item's name, type and what it sold for.
    pub inside: Vec<(i64, String, String, i64)>,
}

impl Box {
    /// The box in row `id`, if it is one.
    ///
    /// # Errors
    ///
    /// The ledger cannot be read.
    pub fn read(conn: &Connection, id: i64) -> Result<Option<Self>, Error> {
        let name: Option<String> = conn
            .query_row(
                "SELECT name FROM items WHERE id = ?1 AND type = 'box'",
                params![id],
                |row| row.get(0),
            )
            .ok();
        let Some(name) = name else {
            return Ok(None);
        };
        let mut found = Self {
            id,
            name,
            ..Self::default()
        };
        let mut events = conn.prepare_cached(
            "SELECT kind, subject, amount, worth, character, at FROM loot_events
             WHERE item_id = ?1 ORDER BY at, id",
        )?;
        let rows = events.query_map(params![id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, Option<i64>>(2)?,
                row.get::<_, Option<i64>>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, i64>(5)?,
            ))
        })?;
        for row in rows {
            let (kind, subject, amount, worth, by, at) = row?;
            match kind.as_str() {
                "found" if found.found_by.is_none() => {
                    found.from = subject;
                    found.found_by = Some((by, at));
                }
                "box_opened" if found.opened_by.is_none() => found.opened_by = Some((by, at)),
                "box_coins" => found.coins += amount.unwrap_or(0),
                "pool_dropped" => found.pool = Some((amount.unwrap_or(0), worth.unwrap_or(0), by)),
                _ => {}
            }
        }
        let mut inside = conn.prepare_cached(
            "SELECT i.id, i.name, COALESCE(i.type, 'other'),
                COALESCE((SELECT SUM(s.amount) FROM loot_events s
                    WHERE s.item_id = i.id AND s.kind = 'sold'), 0)
             FROM loot_events e JOIN items i ON i.id = e.item_id
             WHERE e.kind = 'found'
                AND e.exist IN (SELECT exist_id FROM item_ids WHERE item_id = ?1)
             ORDER BY e.at, e.id",
        )?;
        found.inside = inside
            .query_map(params![id], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })?
            .collect::<Result<_, _>>()?;
        Ok(Some(found))
    }

    /// What the contents fetched, in all.
    #[must_use]
    pub fn fetched(&self) -> i64 {
        self.inside.iter().map(|(_, _, _, sold)| *sold).sum()
    }
}

/// The last `limit` boxes `who` found, newest first.
///
/// # Errors
///
/// The ledger cannot be read.
pub fn list(conn: &Connection, who: &Who, limit: usize) -> Result<Report, Error> {
    let ids: Vec<i64> = conn
        .prepare_cached(
            "SELECT id FROM items WHERE instance = ?1 AND character = ?2 AND type = 'box'
             ORDER BY first_seen DESC, id DESC LIMIT ?3",
        )?
        .query_map(
            params![
                who.instance,
                who.character,
                i64::try_from(limit).unwrap_or(i64::MAX)
            ],
            |row| row.get(0),
        )?
        .collect::<Result<_, _>>()?;
    let mut report = Report::default();
    report.heading(format!("{}, the last {} boxes", who.character, ids.len()));
    if ids.is_empty() {
        report.note("No box is on file.");
        return Ok(report);
    }
    let mut table = Table::new(vec![
        Column::left("found"),
        Column::left("box"),
        Column::left("from"),
        Column::left("opened by"),
        Column::right("items"),
        Column::right("coins"),
        Column::right("fetched"),
        Column::right("fee"),
        Column::right("tip"),
        Column::left("inside"),
    ]);
    let (mut items, mut coins, mut fetched, mut fees, mut tips) = (0, 0, 0, 0, 0);
    for id in ids {
        let Some(found) = Box::read(conn, id)? else {
            continue;
        };
        let (fee, tip) = found
            .pool
            .as_ref()
            .map_or((0, 0), |(fee, tip, _)| (*fee, *tip));
        items += i64::try_from(found.inside.len()).unwrap_or(0);
        coins += found.coins;
        fetched += found.fetched();
        fees += fee;
        tips += tip;
        let when = found.found_by.as_ref().map_or(0, |(_, at)| *at);
        table.rows.push(vec![
            Cell::Time(stamp(when), when),
            Cell::Link(found.name.clone(), format!("loot box {}", found.id)),
            Cell::Text(found.from.clone().unwrap_or_default()),
            found
                .opened_by
                .as_ref()
                .map_or(Cell::Empty, |(by, _)| Cell::Text(by.clone())),
            Cell::Number(i64::try_from(found.inside.len()).unwrap_or(0)),
            Cell::Number(found.coins),
            Cell::Number(found.fetched()),
            if fee == 0 {
                Cell::Empty
            } else {
                Cell::Number(fee)
            },
            if tip == 0 {
                Cell::Empty
            } else {
                Cell::Number(tip)
            },
            Cell::Text(
                found
                    .inside
                    .iter()
                    .map(|(_, name, _, _)| name.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
        ]);
    }
    table.footer = Some(vec![
        Cell::Text("all".to_owned()),
        Cell::Empty,
        Cell::Empty,
        Cell::Empty,
        Cell::Number(items),
        Cell::Number(coins),
        Cell::Number(fetched),
        Cell::Number(fees),
        Cell::Number(tips),
        Cell::Empty,
    ]);
    report.push(Block::Table(table));
    report.note(
        "Coins are what was gathered out of the box; fetched is what its contents sold for so far.",
    );
    Ok(report)
}

/// One box, whole.
///
/// # Errors
///
/// The ledger cannot be read.
pub fn one(conn: &Connection, id: i64) -> Result<Report, Error> {
    let mut report = Report::default();
    let Some(found) = Box::read(conn, id)? else {
        report.note(format!("No box is on file as item {id}."));
        return Ok(report);
    };
    report.heading(format!("{} (item {})", found.name, found.id));
    let mut facts = Vec::new();
    if let Some(from) = &found.from {
        facts.push(("found on".to_owned(), Cell::Text(from.clone())));
    }
    if let Some((by, at)) = &found.found_by {
        facts.push(("found by".to_owned(), Cell::Text(by.clone())));
        facts.push(("found".to_owned(), Cell::Time(stamp(*at), *at)));
    }
    match &found.opened_by {
        Some((by, at)) => {
            facts.push(("opened by".to_owned(), Cell::Text(by.clone())));
            facts.push(("opened".to_owned(), Cell::Time(stamp(*at), *at)));
        }
        None => facts.push(("opened".to_owned(), Cell::Text("not yet".to_owned()))),
    }
    facts.push(("coins".to_owned(), Cell::Number(found.coins)));
    facts.push(("fetched".to_owned(), Cell::Number(found.fetched())));
    if let Some((fee, tip, by)) = &found.pool {
        facts.push(("pool fee".to_owned(), Cell::Number(*fee)));
        facts.push(("pool tip".to_owned(), Cell::Number(*tip)));
        facts.push(("dropped by".to_owned(), Cell::Text(by.clone())));
    }
    report.push(Block::Facts(facts));
    if found.inside.is_empty() {
        report.note("Nothing found inside it is on file.");
        return Ok(report);
    }
    let mut table = Table::new(vec![
        Column::left("item"),
        Column::left("type"),
        Column::right("sold for"),
    ]);
    for (_, name, kind, sold) in &found.inside {
        table.rows.push(vec![
            Cell::Text(name.clone()),
            Cell::Text(kind.clone()),
            if *sold == 0 {
                Cell::Empty
            } else {
                Cell::Number(*sold)
            },
        ]);
    }
    report.heading("Inside");
    report.push(Block::Table(table));
    Ok(report)
}
