//! `.loot`: what was found and what it came to, from the ledger.
//!
//! The day and the month are the game's, Eastern. An item's path is its
//! events in order: found on what, appraised for how much, sold for how
//! much where. Items are shared across the household by their ids
//! ([`crate::identity`]), so a sale counts for whoever sold, and "of which
//! found by" names who found.

use std::fmt::Write as _;

use hydra_ledger::{Error, Ledger, Who};
use hydra_net::eastern;
use rusqlite::{Connection, params};

/// What `.loot help` says.
pub const HELP: &[&str] = &[
    "loot             this character today: searches, mugs and boxes, items found and sold, and the last ten items' paths",
    "loot all         every character today: items found and sold, and whose finds each sold",
    "loot creatures   this month's creatures by what they carried: searches, silver, items, and what the items sold for",
    "loot cap         this month's items as appraised against what they sold for",
    "loot gems        ascension gemstones: searches this week and month, since the last, the average, everyone's standing, the last ten",
    "loot dust        gemstone dust, the same way",
    "loot keys        keys and locks found, against every search",
    "loot legendary   legendary treasures, against every search",
    "The game's day turns at midnight Eastern. Nothing is ever sent to the game: it is all read off searches, boxes, appraisals and sales as they happen.",
];

/// How many items the character's own report lists.
const SHOWN: usize = 10;

/// The words after `loot`, answered for `who` at `now`.
///
/// # Errors
///
/// A word that is not one of the commands, or the ledger cannot be read.
pub fn answer(ledger: &Ledger, who: &Who, rest: &str, now: i64) -> Result<Vec<String>, String> {
    let word = rest.split_whitespace().next().map(str::to_ascii_lowercase);
    let reader = ledger.reader().map_err(|e| e.to_string())?;
    let conn = reader.connection();
    let (today, tomorrow) = day_bounds(now);
    let (month, next_month) = month_bounds(now);
    let done = match word.as_deref() {
        None => own(conn, who, today, tomorrow),
        Some("all") => all(conn, &who.instance, today, tomorrow),
        Some("creatures") => creatures(conn, &who.instance, month, next_month),
        Some("cap") => cap(conn, who, month, next_month),
        Some(word) if let Some(find) = crate::finds::Find::parse(word) => {
            crate::finds::report(conn, who, find, now)
        }
        Some("help") => return Ok(HELP.iter().map(|&line| line.to_owned()).collect()),
        Some(other) => {
            return Err(format!(
                "`{other}` is not a loot word; loot help lists them."
            ));
        }
    };
    done.map_err(|e| e.to_string())
}

/// A report asked for on a command line, `loot ...`, answered for `who`
/// at `now`: what a window that lists the reports runs.
///
/// # Errors
///
/// The line is not a loot line, or the ledger cannot be read.
pub fn run(ledger: &Ledger, who: &Who, line: &str, now: i64) -> Result<Vec<String>, String> {
    let line = line.trim().trim_start_matches(['.', ';']);
    let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    if !word.eq_ignore_ascii_case("loot") {
        return Err(format!("{word} is not a loot report."));
    }
    answer(ledger, who, rest, now)
}

/// The Eastern day `now` falls in, as seconds: its start, and the next's.
fn day_bounds(now: i64) -> (i64, i64) {
    let date = eastern::date(now);
    let days = eastern::days_from_civil(date);
    (
        eastern::midnight(date),
        eastern::midnight(eastern::civil_from_days(days + 1)),
    )
}

/// The Eastern month `now` falls in, as seconds: its start, and the next's.
fn month_bounds(now: i64) -> (i64, i64) {
    let (y, m, _) = eastern::date(now);
    let next = if m == 12 {
        (y + 1, 1, 1)
    } else {
        (y, m + 1, 1)
    };
    (eastern::midnight((y, m, 1)), eastern::midnight(next))
}

/// One character's day: the counts, then the last items' paths.
fn own(conn: &Connection, who: &Who, from: i64, to: i64) -> Result<Vec<String>, Error> {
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
    let mut lines = vec![
        format!(
            "{}, today ({}):",
            who.character,
            eastern::format(eastern::date(from))
        ),
        format!(
            "searched {searched}, mugged {mugged}, opened {boxes} boxes: {} silver found, {found} items",
            commas(search_silver + mug_silver + box_silver)
        ),
        format!("sold {sold} items for {} silver", commas(sold_silver)),
    ];
    lines.extend(paths(conn, who, SHOWN)?);
    Ok(lines)
}

/// The last `limit` items this character saw, each with its path.
fn paths(conn: &Connection, who: &Who, limit: usize) -> Result<Vec<String>, Error> {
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
    let mut lines = Vec::new();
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
        lines.push(format!("{name}: {}", steps.join(" > ")));
    }
    Ok(lines)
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
        "box_coins" => format!("{} silver inside{who}", commas(amount.unwrap_or(0))),
        "appraised" => format!(
            "appraised {} at {subject}{who}",
            commas(amount.unwrap_or(0))
        ),
        "sold" => format!("sold {} at {subject}{who}", commas(amount.unwrap_or(0))),
        "skinned" => format!("skinned from {subject}{who}"),
        other => format!("{other}{who}"),
    }
}

/// Every character's day: found, sold, and whose finds were sold.
fn all(conn: &Connection, instance: &str, from: i64, to: i64) -> Result<Vec<String>, Error> {
    let mut characters = conn.prepare_cached(
        "SELECT DISTINCT character FROM loot_events
         WHERE instance = ?1 AND at >= ?2 AND at < ?3 ORDER BY character",
    )?;
    let names: Vec<String> = characters
        .query_map(params![instance, from, to], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    if names.is_empty() {
        return Ok(vec![format!(
            "No loot is on file today ({}).",
            eastern::format(eastern::date(from))
        )]);
    }
    let mut lines = vec![format!(
        "Loot today ({}):",
        eastern::format(eastern::date(from))
    )];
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
        let others: Vec<(String, i64, i64)> = finders
            .query_map(params![who.instance, who.character, from, to], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })?
            .collect::<Result<_, _>>()?;
        let mut line = format!(
            "{name}: found {found} items and {} silver; sold {sold} items for {}",
            commas(silver),
            commas(sold_silver)
        );
        for (finder, count, amount) in others {
            let _ = write!(
                line,
                ", of which {count} found by {finder} ({})",
                commas(amount)
            );
        }
        lines.push(line);
    }
    Ok(lines)
}

/// The month's creatures by what they carried.
fn creatures(conn: &Connection, instance: &str, from: i64, to: i64) -> Result<Vec<String>, Error> {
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
    if rows.is_empty() {
        return Ok(vec![
            "No creature searched this month is on file.".to_owned(),
        ]);
    }
    let mut lines = vec![format!(
        "{:<32} {:>8} {:>12} {:>6} {:>12}",
        "creature", "searches", "silver", "items", "sold for"
    )];
    for (name, searches, silver, items, sold) in rows {
        lines.push(format!(
            "{name:<32} {searches:>8} {:>12} {items:>6} {:>12}",
            commas(silver),
            commas(sold)
        ));
    }
    Ok(lines)
}

/// The month's items as appraised against what they sold for.
fn cap(conn: &Connection, who: &Who, from: i64, to: i64) -> Result<Vec<String>, Error> {
    let (items, appraised, sold_items, sold): (i64, i64, i64, i64) = conn.query_row(
        "SELECT
            (SELECT COUNT(*) FROM items WHERE instance = ?1 AND character = ?2
                AND first_seen >= ?3 AND first_seen < ?4),
            (SELECT COALESCE(SUM(best), 0) FROM
                (SELECT MAX(COALESCE(worth, amount)) AS best FROM loot_events
                 WHERE instance = ?1 AND character = ?2 AND kind = 'appraised'
                    AND at >= ?3 AND at < ?4 GROUP BY item_id)),
            (SELECT COUNT(*) FROM loot_events WHERE instance = ?1 AND character = ?2
                AND kind = 'sold' AND at >= ?3 AND at < ?4),
            (SELECT COALESCE(SUM(amount), 0) FROM loot_events WHERE instance = ?1
                AND character = ?2 AND kind = 'sold' AND at >= ?3 AND at < ?4)",
        params![who.instance, who.character, from, to],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )?;
    let (y, m, _) = eastern::date(from);
    Ok(vec![
        format!("{}, {y:04}-{m:02}:", who.character),
        format!(
            "{items} items first seen; appraised at {} in all",
            commas(appraised)
        ),
        format!("{sold_items} sold for {}", commas(sold)),
    ])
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
    use hydra_model::state::loot::{ItemRef, LootEvent};

    use super::*;
    use crate::recorder::Recorder;

    struct Scratch(std::path::PathBuf);

    impl Scratch {
        fn new(test: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("hydra-loot-{test}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            Self(dir)
        }

        fn file(&self) -> std::path::PathBuf {
            self.0.join("hydra.db")
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn item(id: &str, name: &str, noun: &str) -> ItemRef {
        ItemRef {
            id: id.to_owned(),
            name: name.to_owned(),
            noun: noun.to_owned(),
        }
    }

    /// 2025-10-09 12:00 Eastern.
    const NOON: i64 = 1_760_025_600;

    #[test]
    fn a_find_sold_by_another_is_credited_to_the_finder() {
        let scratch = Scratch::new("report");
        let ledger = Ledger::open(scratch.file()).unwrap_or_else(|e| panic!("{e}"));
        let zoleta = Who::new("prime", "Zoleta");
        let nisugi = Who::new("prime", "Nisugi");
        let mut hers = Recorder::open(&ledger, zoleta.clone()).unwrap_or_else(|e| panic!("{e}"));
        let mut his = Recorder::open(&ledger, nisugi.clone()).unwrap_or_else(|e| panic!("{e}"));
        let ruby = item("892682691", "flickering snowfire ruby", "ruby");
        hers.record(
            &LootEvent::Searched {
                creature: item("892673796", "gigas berserker", "berserker"),
                silver: Some(563),
                items: vec![ruby.clone()],
            },
            NOON,
        )
        .unwrap_or_else(|e| panic!("{e}"));
        his.record(
            &LootEvent::Sold {
                item: ruby,
                silver: 4000,
                shop: "The jeweler Etaenia".to_owned(),
            },
            NOON + 600,
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let lines = answer(&ledger, &nisugi, "all", NOON + 700).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(lines[0], "Loot today (2025-10-09):");
        assert_eq!(
            lines[1],
            "Nisugi: found 0 items and 0 silver; sold 1 items for 4,000, of which 1 found by Zoleta (4,000)"
        );
        assert_eq!(
            lines[2],
            "Zoleta: found 1 items and 563 silver; sold 0 items for 0"
        );
        let own = answer(&ledger, &zoleta, "", NOON + 700).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(own[0], "Zoleta, today (2025-10-09):");
        assert_eq!(
            own[1],
            "searched 1, mugged 0, opened 0 boxes: 563 silver found, 1 items"
        );
        assert_eq!(own[2], "sold 0 items for 0 silver");
        assert_eq!(
            own[3],
            "flickering snowfire ruby: found on gigas berserker > sold 4,000 at The jeweler Etaenia by Nisugi"
        );
        let creatures =
            answer(&ledger, &zoleta, "creatures", NOON + 700).unwrap_or_else(|e| panic!("{e}"));
        assert!(creatures[1].starts_with("gigas berserker"), "{creatures:?}");
        assert!(creatures[1].ends_with("4,000"), "{creatures:?}");
        let cap = answer(&ledger, &nisugi, "cap", NOON + 700).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(cap[2], "1 sold for 4,000");
        assert!(answer(&ledger, &nisugi, "weekly", NOON).is_err());
    }

    #[test]
    fn the_day_and_the_month_are_eastern() {
        let (from, to) = day_bounds(NOON);
        assert_eq!(eastern::format(eastern::date(from)), "2025-10-09");
        assert_eq!(eastern::format(eastern::date(to)), "2025-10-10");
        let (from, to) = month_bounds(NOON);
        assert_eq!(eastern::format(eastern::date(from)), "2025-10-01");
        assert_eq!(eastern::format(eastern::date(to)), "2025-11-01");
        let (_, to) = month_bounds(eastern::midnight((2025, 12, 15)));
        assert_eq!(eastern::format(eastern::date(to)), "2026-01-01");
    }
}
