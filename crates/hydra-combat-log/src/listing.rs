//! The listings: every attack name or creature over a scope, a page at a
//! time, by damage or newest first.

use rusqlite::{Connection, params};

use hydra_ledger::Who;

use crate::report::{Error, Hunts, OWN_HIT, Scope, clock, duration, link, resolve, section};

/// How many rows a page holds unless told otherwise.
pub const PER_PAGE: usize = 20;

/// What a listing shows: over which hunts, by damage or the newest first
/// (with how many, when said), and which page of how many rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    /// The hunts.
    pub scope: Scope,
    /// Newest first when `Some`; the last so many when `Some(Some(n))`,
    /// every one paged when `Some(None)`. By damage when `None`.
    pub recent: Option<Option<usize>>,
    /// The page, from one.
    pub page: usize,
    /// Rows a page.
    pub per: usize,
}

impl Listing {
    /// The words after the family word, read: `recent [n]`, `page p`,
    /// `per n`, and the scope from what is left.
    #[must_use]
    pub fn from_words(
        words: &[String],
        scope_from: impl FnOnce(&mut Vec<String>) -> Scope,
    ) -> Self {
        let mut listing = Listing {
            scope: Scope::Latest,
            recent: None,
            page: 1,
            per: PER_PAGE,
        };
        let mut kept = Vec::new();
        let mut words = words.iter().peekable();
        while let Some(word) = words.next() {
            let number = words.peek().and_then(|w| w.parse::<usize>().ok());
            match word.to_ascii_lowercase().as_str() {
                "recent" => {
                    if number.is_some() {
                        words.next();
                    }
                    listing.recent = Some(number);
                }
                "page" => {
                    if let Some(p) = number {
                        words.next();
                        listing.page = p.max(1);
                    }
                }
                "per" => {
                    if let Some(n) = number {
                        words.next();
                        listing.per = n.max(1);
                    }
                }
                _ => kept.push(word.clone()),
            }
        }
        listing.scope = scope_from(&mut kept);
        listing
    }

    /// The words that say it, after the family word and the scope.
    #[must_use]
    pub fn words(&self) -> String {
        let mut words = Vec::new();
        match self.recent {
            Some(Some(n)) => words.push(format!("recent {n}")),
            Some(None) => words.push("recent".to_owned()),
            None => {}
        }
        if self.page > 1 {
            words.push(format!("page {}", self.page));
        }
        if self.per != PER_PAGE {
            words.push(format!("per {}", self.per));
        }
        words.join(" ")
    }

    /// The page's `LIMIT` and `OFFSET`, and the title's page of pages over
    /// `total` rows.
    fn page_of(&self, total: i64) -> (i64, i64, String) {
        let per = i64::try_from(self.per).unwrap_or(20).max(1);
        let pages = (total + per - 1) / per;
        let page = i64::try_from(self.page).unwrap_or(1).clamp(1, pages.max(1));
        (
            per,
            (page - 1) * per,
            format!(
                "page {page} of {}, {per} a page, {total} rows",
                pages.max(1)
            ),
        )
    }
}

/// The page and the pages a listing's title says: `(page 2 of 7, ...`.
#[must_use]
pub fn paged(lines: &[String]) -> Option<(usize, usize)> {
    let first = lines.first()?;
    let rest = first.split("(page ").nth(1)?;
    let mut words = rest.split([' ', ',']);
    let page = words.next()?.parse().ok()?;
    if words.next()? != "of" {
        return None;
    }
    let pages = words.next()?.parse().ok()?;
    Some((page, pages))
}

/// The flares of ours recorded for `who`, by name.
///
/// # Errors
///
/// The file cannot be read.
pub fn flare_names(conn: &Connection, who: &Who) -> Result<Vec<String>, Error> {
    let Some(all) = resolve(conn, who, &Scope::All)? else {
        return Ok(Vec::new());
    };
    let mut stmt = conn.prepare(&format!(
        "SELECT DISTINCT f.name FROM flares f JOIN attacks a ON a.id = f.attack_id
         WHERE a.hunt_id {} AND f.ours = 1 ORDER BY f.name",
        all.sql_in()
    ))?;
    let names = stmt
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(names)
}

/// The attacks over the listing's hunts: by name and total damage, or the
/// newest first.
///
/// # Errors
///
/// The file cannot be read.
pub fn attacks(conn: &Connection, who: &Who, listing: &Listing) -> Result<Vec<String>, Error> {
    let Some(hunts) = resolve(conn, who, &listing.scope)? else {
        return Ok(vec!["No hunts recorded yet.".to_owned()]);
    };
    match listing.recent {
        None => attacks_by_damage(conn, &hunts, listing),
        Some(n) => recent_attacks(conn, &hunts, listing, n),
    }
}

/// Every attack name over the hunts, by the damage it dealt, a page.
fn attacks_by_damage(
    conn: &Connection,
    hunts: &Hunts,
    listing: &Listing,
) -> Result<Vec<String>, Error> {
    let set = hunts.sql_in();
    let total: i64 = conn.query_row(
        &format!("SELECT COUNT(DISTINCT name) FROM attacks a WHERE a.hunt_id {set} AND a.ours = 1"),
        [],
        |r| r.get(0),
    )?;
    if total == 0 {
        return Ok(vec!["No attacks recorded.".to_owned()]);
    }
    let (limit, offset, page) = listing.page_of(total);
    // Each use once, with its own damage, then each name: the use that
    // dealt the most is found by its rank among its name's uses, in one
    // pass.
    let mut stmt = conn.prepare(&format!(
        "WITH per AS (
            SELECT a.id, a.name,
                EXISTS (SELECT 1 FROM hits h WHERE h.attack_id = a.id AND h.flare_id IS NULL AND h.creature_id IS NOT NULL) AS landed,
                (SELECT COALESCE(SUM(h.damage), 0) FROM hits h WHERE h.attack_id = a.id AND h.flare_id IS NULL) AS d,
                (SELECT COUNT(*) FROM flares f WHERE f.attack_id = a.id AND f.ours = 1) AS fl
            FROM attacks a WHERE a.hunt_id {set} AND a.ours = 1
         ), ranked AS (
            SELECT per.*, ROW_NUMBER() OVER (PARTITION BY name ORDER BY d DESC, id DESC) AS rn FROM per
         )
         SELECT name, COUNT(*), COALESCE(SUM(landed), 0), COALESCE(SUM(d), 0) AS dmg,
            COALESCE(SUM(fl), 0), MAX(id), MAX(d), MAX(CASE WHEN rn = 1 THEN id END)
         FROM ranked GROUP BY name ORDER BY dmg DESC, 2 DESC LIMIT ?1 OFFSET ?2"
    ))?;
    let rows: Vec<Vec<String>> = stmt
        .query_map(params![limit, offset], |r| {
            let name: String = r.get(0)?;
            let uses: i64 = r.get(1)?;
            let hits: i64 = r.get(2)?;
            let dmg: i64 = r.get(3)?;
            let flares: i64 = r.get(4)?;
            let latest: i64 = r.get(5)?;
            let most: i64 = r.get(6)?;
            let most_id: i64 = r.get(7)?;
            Ok(vec![
                link(&name, format!("cstats attack #{latest}")),
                uses.to_string(),
                hits.to_string(),
                dmg.to_string(),
                if hits > 0 {
                    // Tenths, in integers: the mean to one place.
                    let tenths = dmg * 10 / hits;
                    format!("{}.{}", tenths / 10, tenths % 10)
                } else {
                    "-".to_owned()
                },
                // The most one use dealt, a link to that use.
                if most > 0 {
                    link(most.to_string(), format!("cstats attack #{most_id}"))
                } else {
                    "-".to_owned()
                },
                flares.to_string(),
            ])
        })?
        .collect::<Result<_, _>>()?;
    Ok(section(
        &format!("Attacks by damage - {} ({page})", hunts.label),
        &["Attack", "Uses", "Hits", "Dmg", "Avg", "Max", "Flares"],
        &rows,
    ))
}

/// The attacks over the hunts newest first: the last `n`, or every one a
/// page at a time.
fn recent_attacks(
    conn: &Connection,
    hunts: &Hunts,
    listing: &Listing,
    n: Option<usize>,
) -> Result<Vec<String>, Error> {
    let set = hunts.sql_in();
    let total: i64 = conn.query_row(
        &format!("SELECT COUNT(*) FROM attacks a WHERE a.hunt_id {set} AND a.ours = 1"),
        [],
        |r| r.get(0),
    )?;
    if total == 0 {
        return Ok(vec!["No attacks recorded.".to_owned()]);
    }
    let (limit, offset, page) = match n {
        Some(n) => (
            i64::try_from(n.max(1)).unwrap_or(1),
            0,
            format!("the last {n}"),
        ),
        None => listing.page_of(total),
    };
    let mut stmt = conn.prepare(&format!(
        "SELECT a.id, a.name, a.occurred_at, a.outcome, c.name, c.exist_id,
            (SELECT COALESCE(SUM(h.damage), 0) FROM hits h WHERE h.attack_id = a.id),
            (SELECT COUNT(*) FROM flares f WHERE f.attack_id = a.id),
            a.parent_attack_id IS NOT NULL
         FROM attacks a LEFT JOIN creatures c ON c.id = a.creature_id
         WHERE a.hunt_id {set} AND a.ours = 1 ORDER BY a.id DESC LIMIT ?1 OFFSET ?2"
    ))?;
    let rows: Vec<Vec<String>> = stmt
        .query_map(params![limit, offset], |r| {
            let echo: bool = r.get(8)?;
            let aid: i64 = r.get(0)?;
            Ok(vec![
                link(format!("#{aid}"), format!("cstats attack #{aid}")),
                format!(
                    "{}{}",
                    r.get::<_, String>(1)?,
                    if echo { " (echo)" } else { "" }
                ),
                r.get::<_, i64>(6)?.to_string(),
                r.get::<_, Option<String>>(3)?
                    .unwrap_or_else(|| "hit".to_owned()),
                r.get::<_, i64>(7)?.to_string(),
                match (r.get::<_, Option<String>>(4)?, r.get::<_, Option<i64>>(5)?) {
                    (Some(name), Some(exist)) => link(
                        format!("{name} #{exist}"),
                        format!("cstats creature {exist}"),
                    ),
                    (Some(name), None) => name,
                    _ => String::new(),
                },
                clock(r.get(2)?),
            ])
        })?
        .collect::<Result<_, _>>()?;
    Ok(section(
        &format!("Attacks, newest first - {} ({page})", hunts.label),
        &["#", "Attack", "Dmg", "Outcome", "Flares", "Target", "When"],
        &rows,
    ))
}

/// The creatures over the listing's hunts: by the damage dealt to each, or
/// the newest first.
///
/// # Errors
///
/// The file cannot be read.
pub fn creatures(conn: &Connection, who: &Who, listing: &Listing) -> Result<Vec<String>, Error> {
    let Some(hunts) = resolve(conn, who, &listing.scope)? else {
        return Ok(vec!["No hunts recorded yet.".to_owned()]);
    };
    let set = hunts.sql_in();
    let total: i64 = conn.query_row(
        &format!(
            "SELECT COUNT(*) FROM creatures c WHERE c.hunt_id {set} AND c.exist_id IS NOT NULL"
        ),
        [],
        |r| r.get(0),
    )?;
    if total == 0 {
        return Ok(vec!["No creatures recorded.".to_owned()]);
    }
    let (limit, offset, page) = match listing.recent {
        Some(Some(n)) => (
            i64::try_from(n.max(1)).unwrap_or(1),
            0,
            format!("the last {n}"),
        ),
        _ => listing.page_of(total),
    };
    let order = if listing.recent.is_some() {
        "c.last_seen DESC, c.id DESC"
    } else {
        "dmg DESC, c.id DESC"
    };
    let mut stmt = conn.prepare(&format!(
        "SELECT c.exist_id, c.name, c.killed_at, c.first_seen, c.last_seen,
            (SELECT COUNT(*) FROM attacks a WHERE a.creature_id = c.id AND a.ours = 1),
            (SELECT COALESCE(SUM(h.damage), 0) FROM hits h JOIN attacks a ON a.id = h.attack_id
              WHERE h.creature_id = c.id AND {OWN_HIT}) AS dmg
         FROM creatures c WHERE c.hunt_id {set} AND c.exist_id IS NOT NULL
         ORDER BY {order} LIMIT ?1 OFFSET ?2"
    ))?;
    let rows: Vec<Vec<String>> = stmt
        .query_map(params![limit, offset], |r| {
            let first: Option<i64> = r.get(3)?;
            let last: Option<i64> = r.get(4)?;
            let exist: i64 = r.get(0)?;
            Ok(vec![
                link(format!("#{exist}"), format!("cstats creature {exist}")),
                r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                if r.get::<_, Option<i64>>(2)?.is_some() {
                    "DEAD"
                } else {
                    "ALIVE"
                }
                .to_owned(),
                r.get::<_, i64>(5)?.to_string(),
                r.get::<_, i64>(6)?.to_string(),
                duration(first.zip(last).map(|(f, l)| l - f)),
                last.map_or_else(String::new, clock),
            ])
        })?
        .collect::<Result<_, _>>()?;
    let how = if listing.recent.is_some() {
        "newest first"
    } else {
        "by damage"
    };
    Ok(section(
        &format!("Creatures, {how} - {} ({page})", hunts.label),
        &[
            "ID", "Creature", "Status", "Attacks", "Damage", "Duration", "Last",
        ],
        &rows,
    ))
}
