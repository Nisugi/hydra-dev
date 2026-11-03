//! The rare finds reported, each against the searches it took: ascension
//! gemstones and dust off the listed creatures, keys and locks and
//! legendary treasures off any creature.
//!
//! A search is a `searched`, `mugged` or `fled` row. For gemstones and dust
//! only a listed creature's counts ([`crate::ascension`]), the Onslaught's
//! invaders shown apart. The week turns Sunday midnight Eastern and the
//! month on the first, as the game's gemstone limits do: one a week, three
//! a month, and a character is eligible while under both.

use std::fmt::Write as _;

use hydra_ledger::{Error, Who};
use hydra_net::eastern;
use hydra_report::{Block, Chart, ChartKind, Hue, Report};
use rusqlite::{Connection, params};

use crate::ascension::{Listing, listed};

/// Which find.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Find {
    /// Ascension gemstones, `gemstone_found`.
    Gemstones,
    /// Gemstone dust, `dust_found`.
    Dust,
    /// Keys and locks, `found` items named so.
    Keys,
    /// Legendary treasures, `legendary_found`.
    Legendary,
}

/// How many gemstones a week the game allows.
const A_WEEK: i64 = 1;
/// How many gemstones a month the game allows.
const A_MONTH: i64 = 3;
/// How many of the last finds are listed.
const SHOWN: usize = 10;

impl Find {
    /// The find from the word after `loot` that asks for it, if the word
    /// is one.
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "gems" | "gemstones" => Some(Self::Gemstones),
            "dust" => Some(Self::Dust),
            "keys" | "locks" => Some(Self::Keys),
            "legendary" => Some(Self::Legendary),
            _ => None,
        }
    }

    /// Its name in a heading.
    fn name(self) -> &'static str {
        match self {
            Self::Gemstones => "gemstones",
            Self::Dust => "dust",
            Self::Keys => "keys and locks",
            Self::Legendary => "legendary treasures",
        }
    }

    /// One of them.
    fn one(self) -> &'static str {
        match self {
            Self::Gemstones => "gemstone",
            Self::Dust => "mote of dust",
            Self::Keys => "key or lock",
            Self::Legendary => "legendary treasure",
        }
    }

    /// The `loot_events` kind a find is.
    fn kind(self) -> &'static str {
        match self {
            Self::Gemstones => "gemstone_found",
            Self::Dust => "dust_found",
            Self::Keys => "found",
            Self::Legendary => "legendary_found",
        }
    }

    /// Whether only the listed creatures' searches count.
    fn listed_only(self) -> bool {
        matches!(self, Self::Gemstones | Self::Dust)
    }

    /// Whether a `found` row with this item name is one of these.
    fn is_find(self, kind: &str, name: Option<&str>) -> bool {
        if kind != self.kind() {
            return false;
        }
        match self {
            Self::Keys => name.is_some_and(is_key_or_lock),
            _ => true,
        }
    }
}

/// Whether an item's name is a key's or a lock's: `a vibrant forest green
/// key`, `a radiant royal blue lock`.
#[must_use]
pub fn is_key_or_lock(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let last = name.rsplit(' ').next().unwrap_or("");
    (last == "key" || last == "lock") && (name.contains("vibrant ") || name.contains("radiant "))
}

/// One find, as the walk met it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Found {
    at: i64,
    /// The gemstone's or the key's name; nothing for dust or a treasure.
    name: Option<String>,
    /// The creature it came off, when known.
    creature: Option<String>,
    /// The counted searches since the find before, or since the first
    /// row.
    searches: i64,
}

/// Searches counted: the listed grounds' and the Onslaught's apart.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Searches {
    grounds: i64,
    onslaught: i64,
}

impl Searches {
    fn add(&mut self, listing: Option<Listing>) {
        match listing {
            Some(Listing::Grounds) => self.grounds += 1,
            Some(Listing::Onslaught) => self.onslaught += 1,
            None => {}
        }
    }

    /// In words: the grounds' count, and the Onslaught's beside it when
    /// any.
    fn words(self) -> String {
        if self.onslaught == 0 {
            commas(self.grounds)
        } else {
            format!(
                "{} (+{} onslaught)",
                commas(self.grounds),
                commas(self.onslaught)
            )
        }
    }
}

/// Everything the walk over one character's rows came to.
#[derive(Debug, Default)]
struct Walk {
    finds: Vec<Found>,
    all: Searches,
    week: Searches,
    month: Searches,
    /// Searches since the last find.
    since: Searches,
    week_finds: i64,
    month_finds: i64,
}

/// One character's rows walked in order: every search counted, every find
/// stamped with the searches since the one before.
fn walk(conn: &Connection, who: &Who, find: Find, week: i64, month: i64) -> Result<Walk, Error> {
    let mut stmt = conn.prepare_cached(
        "SELECT e.kind, e.subject, e.at, i.name FROM loot_events e
         LEFT JOIN items i ON i.id = e.item_id
         WHERE e.instance = ?1 AND e.character = ?2
            AND e.kind IN ('searched', 'mugged', 'fled', ?3)
         ORDER BY e.at, e.id",
    )?;
    let rows = stmt.query_map(params![who.instance, who.character, find.kind()], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, Option<String>>(1)?,
            row.get::<_, i64>(2)?,
            row.get::<_, Option<String>>(3)?,
        ))
    })?;
    let mut out = Walk::default();
    for row in rows {
        let (kind, subject, at, name) = row?;
        if find.is_find(&kind, name.as_deref()) {
            out.finds.push(Found {
                at,
                name: if find == Find::Keys {
                    name
                } else {
                    name.filter(|_| find == Find::Gemstones)
                },
                creature: subject,
                searches: out.since.grounds + out.since.onslaught,
            });
            out.since = Searches::default();
            if at >= week {
                out.week_finds += 1;
            }
            if at >= month {
                out.month_finds += 1;
            }
        } else if kind != find.kind() {
            let listing = if find.listed_only() {
                subject.as_deref().and_then(listed)
            } else {
                Some(Listing::Grounds)
            };
            if listing.is_none() {
                continue;
            }
            out.all.add(listing);
            out.since.add(listing);
            if at >= week {
                out.week.add(listing);
            }
            if at >= month {
                out.month.add(listing);
            }
        }
    }
    Ok(out)
}

/// The report for `who` at `now`: this week, this month, since the last
/// find, the average, the household's standing for gemstones, and the last
/// finds.
///
/// # Errors
///
/// The ledger cannot be read.
pub fn report(conn: &Connection, who: &Who, find: Find, now: i64) -> Result<Report, Error> {
    let today = eastern::date(now);
    let week = eastern::midnight(eastern::week_start(today));
    let month = eastern::midnight((today.0, today.1, 1));
    let walk = walk(conn, who, find, week, month)?;
    let mut lines = vec![format!("{}, {}:", who.character, find.name())];
    let mut week_line = format!(
        "this week (since {}): {} searches, {} found",
        eastern::format(eastern::date(week)),
        walk.week.words(),
        walk.week_finds
    );
    if find == Find::Gemstones {
        let _ = write!(
            week_line,
            "; {}",
            standing(walk.week_finds, walk.month_finds)
        );
    }
    lines.push(week_line);
    lines.push(format!(
        "this month ({:04}-{:02}): {} searches, {} found; {} found in all",
        today.0,
        today.1,
        walk.month.words(),
        walk.month_finds,
        walk.finds.len()
    ));
    match walk.finds.last() {
        Some(last) => {
            let mut line = format!("since the last {} ({}", find.one(), stamp(last.at));
            if let Some(name) = &last.name {
                let _ = write!(line, ", {name}");
            }
            if let Some(creature) = &last.creature {
                let _ = write!(line, " off {creature}");
            }
            let _ = write!(line, "): {} searches", walk.since.words());
            lines.push(line);
            let finds = i64::try_from(walk.finds.len()).unwrap_or(i64::MAX);
            lines.push(format!(
                "searches a {}, on average: {}",
                find.one(),
                commas(
                    (walk.all.grounds + walk.all.onslaught
                        - walk.since.grounds
                        - walk.since.onslaught)
                        / finds.max(1)
                )
            ));
        }
        None => lines.push(format!(
            "no {} on file; {} searches counted in all",
            find.one(),
            walk.all.words()
        )),
    }
    if find == Find::Gemstones {
        lines.extend(household(conn, &who.instance, week, month)?);
    }
    let mut report = Report::from_lines(lines);
    if !walk.finds.is_empty() {
        let last: Vec<&Found> = walk.finds.iter().rev().take(SHOWN).collect();
        let mut lines = vec![format!("the last {}:", find.name())];
        for found in &last {
            let mut line = format!(
                "{}  after {} searches",
                stamp(found.at),
                commas(found.searches)
            );
            if let Some(name) = &found.name {
                let _ = write!(line, "  {name}");
            }
            if let Some(creature) = &found.creature {
                let _ = write!(line, "  off {creature}");
            }
            lines.push(line);
        }
        report.push(Block::Text(lines));
        #[allow(clippy::cast_precision_loss)]
        report.push(Block::Chart(Chart::one(
            ChartKind::Bars,
            format!("searches before each of the last {}", find.name()),
            "searches",
            last.iter().rev().map(|f| stamp(f.at)).collect(),
            last.iter().rev().map(|f| f.searches as f64).collect(),
            Hue::Primary,
        )));
    }
    Ok(report)
}

/// Whether a character may still find a gemstone this week, in words.
fn standing(week_finds: i64, month_finds: i64) -> String {
    if week_finds >= A_WEEK {
        "ineligible until Sunday, one found this week".to_owned()
    } else if month_finds >= A_MONTH {
        "ineligible until the 1st, three found this month".to_owned()
    } else {
        format!(
            "eligible, the month's {}",
            ["first", "second", "third"][usize::try_from(month_finds).unwrap_or(0).min(2)]
        )
    }
}

/// Every character's gemstones this week and this month, and whether each
/// may still find one.
fn household(
    conn: &Connection,
    instance: &str,
    week: i64,
    month: i64,
) -> Result<Vec<String>, Error> {
    let mut stmt = conn.prepare_cached(
        "SELECT character,
            SUM(CASE WHEN kind = 'gemstone_found' AND at >= ?2 THEN 1 ELSE 0 END),
            SUM(CASE WHEN kind = 'gemstone_found' AND at >= ?3 THEN 1 ELSE 0 END)
         FROM loot_events
         WHERE instance = ?1 AND kind IN ('searched', 'gemstone_found')
         GROUP BY character ORDER BY character",
    )?;
    let rows: Vec<(String, i64, i64)> = stmt
        .query_map(params![instance, week, month], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })?
        .collect::<Result<_, _>>()?;
    let mut lines = vec!["everyone (this week / this month):".to_owned()];
    for (name, this_week, this_month) in rows {
        lines.push(format!(
            "{name}: {this_week} / {this_month}, {}",
            standing(this_week, this_month)
        ));
    }
    Ok(lines)
}

/// A moment as the game's day and clock, Eastern: `2026-10-27 21:14`.
fn stamp(at: i64) -> String {
    let local = at + eastern::offset(at);
    let seconds = local.rem_euclid(86_400);
    format!(
        "{} {:02}:{:02}",
        eastern::format(eastern::date(at)),
        seconds / 3600,
        seconds % 3600 / 60
    )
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
    use hydra_ledger::Ledger;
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

    fn searched(id: &str, name: &str) -> LootEvent {
        LootEvent::Searched {
            creature: item(id, name, name.rsplit(' ').next().unwrap_or(name)),
            silver: None,
            items: vec![],
        }
    }

    /// 2025-10-09 12:00 Eastern, a Thursday.
    const NOON: i64 = 1_760_025_600;

    #[test]
    fn a_gemstone_is_counted_against_the_listed_searches_before_it() {
        let scratch = Scratch::new("finds");
        let ledger = Ledger::open(scratch.file()).unwrap_or_else(|e| panic!("{e}"));
        let who = Who::new("prime", "Zoleta");
        let mut recorder = Recorder::open(&ledger, who.clone()).unwrap_or_else(|e| panic!("{e}"));
        let warg = item("9", "giant warg", "warg");
        let events = [
            searched("1", "gigas berserker"),
            searched("2", "triton warden"),
            searched("3", "goliath plunderer"),
            searched("9", "giant warg"),
            LootEvent::GemstoneFound {
                item: item("12", "rough crystalline geode", "geode"),
                finder: None,
                creature: Some(warg.clone()),
            },
            searched("4", "gigas skald"),
            searched("5", "sanguine oozeling"),
            LootEvent::DustFound {
                creature: Some(warg),
            },
            searched("6", "gigas skald"),
        ];
        for (i, event) in events.iter().enumerate() {
            let at = NOON - 3600 + i64::try_from(i).unwrap_or(0) * 60;
            recorder.record(event, at).unwrap_or_else(|e| panic!("{e}"));
        }
        let conn = ledger.reader().unwrap_or_else(|e| panic!("{e}"));
        let lines = report(conn.connection(), &who, Find::Gemstones, NOON)
            .unwrap_or_else(|e| panic!("{e}"))
            .text();
        assert_eq!(lines[0], "Zoleta, gemstones:");
        assert_eq!(
            lines[1],
            "this week (since 2025-10-05): 4 (+1 onslaught) searches, 1 found; ineligible until Sunday, one found this week"
        );
        assert_eq!(
            lines[2],
            "this month (2025-10): 4 (+1 onslaught) searches, 1 found; 1 found in all"
        );
        assert_eq!(
            lines[3],
            "since the last gemstone (2025-10-09 11:04, rough crystalline geode off giant warg): 2 searches"
        );
        assert_eq!(lines[4], "searches a gemstone, on average: 3");
        assert_eq!(lines[5], "everyone (this week / this month):");
        assert_eq!(
            lines[6],
            "Zoleta: 1 / 1, ineligible until Sunday, one found this week"
        );
        assert_eq!(lines[7], "the last gemstones:");
        assert_eq!(
            lines[8],
            "2025-10-09 11:04  after 3 searches  rough crystalline geode  off giant warg"
        );
        let dust = report(conn.connection(), &who, Find::Dust, NOON)
            .unwrap_or_else(|e| panic!("{e}"))
            .text();
        assert_eq!(
            dust[3],
            "since the last mote of dust (2025-10-09 11:07 off giant warg): 1 searches"
        );
        let keys = report(conn.connection(), &who, Find::Keys, NOON)
            .unwrap_or_else(|e| panic!("{e}"))
            .text();
        assert_eq!(
            keys[3], "no key or lock on file; 7 searches counted in all",
            "every creature counts for keys"
        );
    }

    #[test]
    fn a_key_or_lock_is_known_by_its_name() {
        assert!(is_key_or_lock("a vibrant forest green key"));
        assert!(is_key_or_lock("a radiant royal blue lock"));
        assert!(!is_key_or_lock("a vibrant golden bauble"));
        assert!(!is_key_or_lock("a small key"));
        assert_eq!(Find::parse("gems"), Some(Find::Gemstones));
        assert_eq!(Find::parse("locks"), Some(Find::Keys));
        assert_eq!(Find::parse("cap"), None);
    }

    #[test]
    fn standing_follows_the_game_s_limits() {
        assert_eq!(standing(0, 0), "eligible, the month's first");
        assert_eq!(standing(0, 2), "eligible, the month's third");
        assert_eq!(
            standing(0, 3),
            "ineligible until the 1st, three found this month"
        );
        assert_eq!(
            standing(1, 1),
            "ineligible until Sunday, one found this week"
        );
    }
}
