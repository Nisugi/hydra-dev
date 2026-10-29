//! The analytics: a flare's behaviour, a creature's defences, HP estimates,
//! control and blind coverage, aim and accuracy, kill efficiency, and two
//! hunts compared. These use only recorded facts: a missing status event is
//! not a failure, and a requested aim location is an assumption, never
//! history.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use hydra_ledger::Who;
use rusqlite::{Connection, OptionalExtension, params};

use crate::report::{
    ABSORBED, BLOCKED, Error, Hunts, INBOUND, INTERCEPTED, LANDED, REACTIVE_FLARES, Scope,
    duration, effect_up, fraction, grid, link, resolve, section,
};

fn pct(num: i64, den: i64) -> String {
    if den > 0 {
        #[allow(clippy::cast_precision_loss)]
        let p = num as f64 * 100.0 / den as f64;
        format!("{p:.1}%")
    } else {
        "-".to_owned()
    }
}

fn median(values: &mut [i64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_unstable();
    let n = values.len();
    #[allow(clippy::cast_precision_loss)]
    Some((values[(n - 1) / 2] as f64).midpoint(values[n / 2] as f64))
}

fn said_median(values: &mut [i64]) -> String {
    median(values).map_or_else(|| "-".to_owned(), |m| format!("{m:.1}"))
}

/// `left eye` and `right eye` as `eyes`, and so on.
fn group_location(loc: &str) -> String {
    match loc {
        "left_eye" | "right_eye" => "eyes".to_owned(),
        "left_arm" | "right_arm" => "arms".to_owned(),
        "left_hand" | "right_hand" => "hands".to_owned(),
        "left_leg" | "right_leg" => "legs".to_owned(),
        "left_foot" | "right_foot" => "feet".to_owned(),
        other => other.replace('_', " "),
    }
}

/// The flares of ours recorded, for a pick.
fn flare_names(conn: &Connection, all: &Hunts) -> Result<Vec<String>, Error> {
    let mut stmt = conn.prepare(&format!(
        "SELECT f.name, COUNT(h.id) FROM flares f JOIN attacks a ON a.id = f.attack_id
         LEFT JOIN hits h ON h.flare_id = f.id
         WHERE a.hunt_id {} AND f.ours = 1 GROUP BY f.name ORDER BY f.name",
        all.sql_in()
    ))?;
    let names: Vec<String> = stmt
        .query_map([], |r| {
            let name: String = r.get(0)?;
            let hits: i64 = r.get(1)?;
            Ok(if hits > 0 { name } else { format!("{name}*") })
        })?
        .collect::<Result<_, _>>()?;
    let mut lines = vec!["Flares (click one; * = no damage recorded):".to_owned()];
    for chunk in names.chunks(6) {
        let clicks: Vec<String> = chunk
            .iter()
            .map(|n| {
                link(
                    format!("[{n}]"),
                    format!("cstats flare {}", n.trim_end_matches('*')),
                )
            })
            .collect();
        lines.push(format!("  {}", clicks.join("  ")));
    }
    Ok(lines)
}

/// One flare of ours: its proc rate per swing, its spread over targets
/// against what was eligible, outcomes, statuses, companions, and its
/// damage by crit rank and location.
///
/// # Errors
///
/// The file cannot be read.
#[allow(clippy::too_many_lines)]
pub fn flare(conn: &Connection, who: &Who, name: Option<&str>) -> Result<Vec<String>, Error> {
    let Some(all) = resolve(conn, who, &Scope::All)? else {
        return Ok(vec!["No hunts recorded yet.".to_owned()]);
    };
    let Some(name) = name
        .map(|n| n.trim().trim_end_matches('*'))
        .filter(|n| !n.is_empty())
    else {
        return flare_names(conn, &all);
    };
    let set = all.sql_in();
    let Some(real) = flare_named(conn, &set, name)? else {
        return Ok(vec![format!("No flare named '{name}'.")]);
    };
    let ours = format!("JOIN attacks a ON a.id = f.attack_id AND a.hunt_id {set} AND f.ours = 1");
    let procs: i64 = conn.query_row(
        &format!("SELECT COUNT(DISTINCT f.attack_id) FROM flares f {ours} WHERE f.name = ?1"),
        params![real],
        |r| r.get(0),
    )?;
    let targets: i64 = conn.query_row(
        &format!("SELECT COUNT(*) FROM flares f {ours} WHERE f.name = ?1"),
        params![real],
        |r| r.get(0),
    )?;
    let hunts_fired: i64 = conn.query_row(
        &format!("SELECT COUNT(DISTINCT a.hunt_id) FROM flares f {ours} WHERE f.name = ?1"),
        params![real],
        |r| r.get(0),
    )?;
    // Targets reached per firing, and what was eligible when it fired.
    let mut stmt = conn.prepare(&format!(
        "SELECT COUNT(*), MAX(f.eligible) FROM flares f {ours} WHERE f.name = ?1 GROUP BY f.attack_id"
    ))?;
    let firings: Vec<(i64, Option<i64>)> = stmt
        .query_map(params![real], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let mut spread: BTreeMap<i64, i64> = BTreeMap::new();
    for (n, _) in &firings {
        *spread.entry(*n).or_insert(0) += 1;
    }
    // Proc rate per own swing of each attack it rode; a fatal swing that
    // flared nothing leaves the denominator, since nothing can flare on a
    // corpse.
    let (by_attack, swings, first_flight) = flare_base(conn, &set, &real)?;
    let rode: Vec<String> = by_attack.iter().map(|(a, _)| a.clone()).collect();
    let rate_rows: Vec<(String, i64, i64)> = by_attack
        .into_iter()
        .map(|(attack, fired)| {
            let count = swings
                .iter()
                .filter(|s| {
                    s.name == attack && s.in_base(first_flight) && (s.any_flare || !s.corpse)
                })
                .count();
            (attack, i64::try_from(count).unwrap_or(0), fired)
        })
        .collect();
    let inbound_procs: i64 = conn.query_row(
        &format!(
            "SELECT COUNT(DISTINCT f.attack_id) FROM flares f JOIN attacks a ON a.id = f.attack_id
             WHERE a.hunt_id {set} AND f.name = ?1 AND a.inbound = 1 AND f.ours = 1"
        ),
        params![real],
        |r| r.get(0),
    )?;
    // A gemstone's flare: the property, and the rate by the rank it ran
    // at, hunt by hunt.
    let gemstone = gemstone_lines(conn, &all, &real, &rode, inbound_procs > 0)?;
    if inbound_procs > 0 {
        // A barrier, not a weapon's flare: its own shape.
        let mut lines = reactive_flare(conn, &all, &real, procs, hunts_fired)?;
        if !gemstone.is_empty() {
            lines.push(String::new());
            lines.extend(gemstone);
        }
        return Ok(lines);
    }
    let grouped = |sql: &str| -> Result<Vec<(String, i64)>, Error> {
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map(params![real], |r| {
            Ok((
                r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                r.get(1)?,
            ))
        })?;
        rows.collect()
    };
    let outcomes = grouped(&format!(
        "SELECT f.outcome, COUNT(*) FROM flares f {ours} WHERE f.name = ?1 AND f.outcome IS NOT NULL GROUP BY f.outcome ORDER BY 2 DESC"
    ))?;
    let statuses = grouped(&format!(
        "SELECT s.status, COUNT(*) FROM statuses s JOIN flares f ON f.id = s.flare_id {ours}
         WHERE f.name = ?1 AND s.action = 'add' GROUP BY s.status ORDER BY 2 DESC"
    ))?;
    let children = grouped(&format!(
        "SELECT a.name, COUNT(*) FROM attacks a WHERE a.hunt_id {set} AND a.parent = ?1 AND a.ours = 1 GROUP BY a.name ORDER BY 2 DESC"
    ))?;
    let weapons = grouped(&format!(
        "SELECT f.weapon, COUNT(*) FROM flares f {ours} WHERE f.name = ?1 AND f.weapon IS NOT NULL GROUP BY f.weapon ORDER BY 2 DESC"
    ))?;
    let mut stmt = conn.prepare(&format!(
        "SELECT h.damage, h.crit_rank, h.location, h.fatal
         FROM hits h JOIN flares f ON f.id = h.flare_id JOIN attacks a ON a.id = h.attack_id
         WHERE a.hunt_id {set} AND f.name = ?1 AND h.creature_id IS NOT NULL
           AND (a.ours = 1 OR f.ours = 1)"
    ))?;
    let hits: Vec<(i64, Option<i64>, Option<String>, bool)> = stmt
        .query_map(params![real], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?
        .collect::<Result<_, _>>()?;

    let mut lines = vec![format!(
        "=== {} FLARE REPORT ===",
        real.replace('_', " ").to_uppercase()
    )];
    lines.push(format!(
        "  {:<28} Sessions: {hunts_fired}",
        format!("Procs: {procs}")
    ));
    // The rate over every attack it rode, not the first alone.
    let swings_all: i64 = rate_rows.iter().map(|(_, s, _)| *s).sum();
    let fired_all: i64 = rate_rows.iter().map(|(_, _, f)| *f).sum();
    if swings_all > 0 {
        let carrier = if rate_rows.iter().all(|(a, _, _)| a.starts_with('(')) {
            format!("{fired_all} procs on {swings_all} inbound attacks on us")
        } else {
            format!("{fired_all} of {swings_all} own swings")
        };
        lines.push(format!(
            "  {:<28} ({carrier})",
            format!("Proc rate: {}", pct(fired_all, swings_all))
        ));
    }
    lines.extend(gemstone);
    lines.extend(gear_lines(conn, &all, &real, &swings, first_flight)?);
    if targets > procs {
        #[allow(clippy::cast_precision_loss)]
        let mean = targets as f64 / procs as f64;
        lines.push(format!(
            "  {:<28} ({mean:.2} per proc: {})",
            format!("Targets: {targets}"),
            spread
                .iter()
                .map(|(n, c)| format!("{n}x {c}"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
        // The spread against what was there to reach: a firing that
        // reached every eligible creature was capped, not rolled.
        let eligible: Vec<(i64, i64)> = firings
            .iter()
            .filter_map(|(n, e)| e.map(|e| (*n, e)))
            .collect();
        if !eligible.is_empty() {
            let capped = eligible.iter().filter(|(n, e)| *n > *e).count();
            let roomy = eligible.iter().filter(|(_, e)| *e >= 4).count();
            lines.push(format!(
                "  {:<28} {} firings had 4+ other eligible; {} reached every eligible creature",
                "Eligible targets:", roomy, capped
            ));
            let mut by_extra: BTreeMap<i64, i64> = BTreeMap::new();
            for (n, _) in eligible.iter().filter(|(_, e)| *e >= 4) {
                *by_extra.entry(n - 1).or_insert(0) += 1;
            }
            if !by_extra.is_empty() {
                lines.push(format!(
                    "  {:<28} {}",
                    "Extra targets (4+ eligible):",
                    by_extra
                        .iter()
                        .map(|(n, c)| format!("+{n}: {c}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
        }
    }
    let unit = if targets > procs { "targets" } else { "procs" };
    let listed = |pairs: &[(String, i64)], f: &dyn Fn(&(String, i64)) -> String| {
        pairs.iter().map(f).collect::<Vec<_>>().join(", ")
    };
    if !weapons.is_empty() {
        lines.push(format!(
            "  Weapons: {}",
            listed(&weapons, &|(w, c)| format!("{w} {c}"))
        ));
    }
    if !outcomes.is_empty() {
        lines.push(format!(
            "  Outcomes: {}",
            listed(&outcomes, &|(o, c)| format!(
                "{o} {c} ({})",
                pct(*c, targets)
            ))
        ));
    }
    if !statuses.is_empty() {
        lines.push(format!(
            "  Statuses inflicted: {}",
            listed(&statuses, &|(s, c)| format!(
                "{s} {c} ({} of {unit})",
                pct(*c, targets)
            ))
        ));
    }
    if !children.is_empty() {
        lines.push(format!(
            "  Spawned swings: {}",
            listed(&children, &|(a, c)| format!("{c} {a}"))
        ));
    }
    lines.push(format!(
        "  {}: the flares that fire with it, and how often.",
        link(
            "[fires alongside]",
            format!("cstats flare {real} alongside")
        )
    ));
    if !rate_rows.is_empty() {
        lines.push(String::new());
        lines.push("Proc rate by attack:".to_owned());
        let rows: Vec<Vec<String>> = rate_rows
            .iter()
            .map(|(a, sw, fp)| vec![a.clone(), sw.to_string(), fp.to_string(), pct(*fp, *sw)])
            .collect();
        lines.extend(grid(&["Attack", "Swings", "Procs", "Rate"], &rows));
        lines.push(format!(
            "  {}: its rate with each effect up, and without it.",
            link("[effects]", format!("cstats flare {real} effects"))
        ));
    }
    if hits.is_empty() {
        lines.push(String::new());
        lines.push("  No damage recorded (non-damaging flare).".to_owned());
        return Ok(lines);
    }
    let n = i64::try_from(hits.len()).unwrap_or(0);
    let mut dmgs: Vec<i64> = hits.iter().map(|h| h.0).filter(|d| *d > 0).collect();
    let fatal = i64::try_from(hits.iter().filter(|h| h.3).count()).unwrap_or(0);
    let crits: Vec<i64> = hits.iter().filter_map(|h| h.1).collect();
    let ncrits = i64::try_from(crits.len()).unwrap_or(0);
    let mut ranks: BTreeMap<i64, i64> = BTreeMap::new();
    for r in &crits {
        *ranks.entry(*r).or_insert(0) += 1;
    }
    let mut locs: BTreeMap<String, i64> = BTreeMap::new();
    for loc in hits.iter().filter_map(|h| h.2.as_deref()) {
        *locs.entry(group_location(loc)).or_insert(0) += 1;
    }
    #[allow(clippy::cast_precision_loss)]
    let avg = if dmgs.is_empty() {
        "-".to_owned()
    } else {
        format!("{:.1}", dmgs.iter().sum::<i64>() as f64 / dmgs.len() as f64)
    };
    let range = dmgs
        .iter()
        .min()
        .zip(dmgs.iter().max())
        .map_or_else(|| "-".to_owned(), |(lo, hi)| format!("{lo}..{hi}"));
    lines.push(String::new());
    lines.push("Damage:".to_owned());
    lines.push(format!(
        "  {:<28} Average: {avg}",
        format!("Hits: {n} ({} of {unit})", pct(n, targets.max(1)))
    ));
    lines.push(format!("  {:<28} Median: {}", "", said_median(&mut dmgs)));
    lines.push(format!(
        "  {:<28} Range: {range}",
        format!("Fatal: {fatal} ({})", pct(fatal, n))
    ));
    lines.push(format!("  Crits: {ncrits} ({})", pct(ncrits, n)));
    if !ranks.is_empty() {
        lines.push(String::new());
        lines.push("Crit rank:".to_owned());
        let rows: Vec<Vec<String>> = ranks
            .iter()
            .map(|(r, c)| vec![format!("Rank {r}"), c.to_string(), pct(*c, ncrits.max(1))])
            .collect();
        lines.extend(grid(&["Rank", "N", "Pct"], &rows));
    }
    if !locs.is_empty() {
        lines.push(String::new());
        lines.push("Crit location:".to_owned());
        let mut rows: Vec<(String, i64)> = locs.into_iter().collect();
        rows.sort_by_key(|(_, c)| std::cmp::Reverse(*c));
        let rows: Vec<Vec<String>> = rows
            .iter()
            .map(|(l, c)| vec![l.clone(), c.to_string(), pct(*c, ncrits.max(1))])
            .collect();
        lines.extend(grid(&["Location", "N", "Pct"], &rows));
    }
    Ok(lines)
}

/// DS, TD and UDF readings against a creature noun, by attack.
///
/// # Errors
///
/// The file cannot be read.
pub fn defense(conn: &Connection, who: &Who, noun: Option<&str>) -> Result<Vec<String>, Error> {
    let Some(all) = resolve(conn, who, &Scope::All)? else {
        return Ok(vec!["No hunts recorded yet.".to_owned()]);
    };
    let set = all.sql_in();
    let Some(noun) = noun.map(str::trim).filter(|n| !n.is_empty()) else {
        let mut stmt = conn.prepare(&format!(
            "SELECT DISTINCT noun FROM creatures WHERE hunt_id {set} AND noun IS NOT NULL ORDER BY noun"
        ))?;
        let nouns: Vec<String> = stmt
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        let mut lines = vec!["Creatures (click one for DS/TD/UDF):".to_owned()];
        for chunk in nouns.chunks(6) {
            let clicks: Vec<String> = chunk
                .iter()
                .map(|n| link(format!("[{n}]"), format!("cstats def {n}")))
                .collect();
            lines.push(format!("  {}", clicks.join("  ")));
        }
        return Ok(lines);
    };
    let mut stmt = conn.prepare(&format!(
        "SELECT COALESCE(f.name, a.name), r.type, r.defender_stat
         FROM resolutions r JOIN attacks a ON a.id = r.attack_id
         LEFT JOIN flares f ON f.id = r.flare_id
         JOIN creatures c ON c.id = COALESCE(f.creature_id, a.creature_id)
         WHERE a.hunt_id {set} AND upper(c.noun) = upper(?1) AND r.defender_stat IS NOT NULL
           AND r.type IN ('as_ds', 'cs_td', 'uaf_udf')"
    ))?;
    let raw: Vec<(String, String, i64)> = stmt
        .query_map(params![noun], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    if raw.is_empty() {
        return Ok(vec![format!("No DS/TD/UDF readings for '{noun}'.")]);
    }
    let mut buckets: BTreeMap<(String, &str), Vec<i64>> = BTreeMap::new();
    for (attack, kind, value) in &raw {
        let defence = match kind.as_str() {
            "as_ds" => "DS",
            "cs_td" => "TD",
            _ => "UDF",
        };
        buckets
            .entry((attack.clone(), defence))
            .or_default()
            .push(*value);
    }
    let rows: Vec<Vec<String>> = buckets
        .into_iter()
        .map(|((attack, stat), mut values)| {
            values.sort_unstable();
            #[allow(clippy::cast_precision_loss)]
            let avg = values.iter().sum::<i64>() as f64 / values.len() as f64;
            vec![
                attack,
                stat.to_owned(),
                values.len().to_string(),
                values[0].to_string(),
                format!("{avg:.0}"),
                said_median(&mut values),
                values[values.len() - 1].to_string(),
            ]
        })
        .collect();
    Ok(section(
        &format!("{noun} - defensive readings"),
        &["Attack", "Stat", "N", "Min", "Avg", "Median", "Max"],
        &rows,
    ))
}

/// HP estimates for killed creatures: our damage, everyone's, and the
/// ordered damage list. `arg` is a noun or a hunt id.
///
/// # Errors
///
/// The file cannot be read.
// One grid, one creature per row, each row its own queries.
#[allow(clippy::too_many_lines)]
pub fn hp(conn: &Connection, who: &Who, arg: Option<&str>) -> Result<Vec<String>, Error> {
    let Some(all) = resolve(conn, who, &Scope::All)? else {
        return Ok(vec!["No hunts recorded yet.".to_owned()]);
    };
    let set = all.sql_in();
    let arg = arg.map(str::trim).filter(|a| !a.is_empty());
    let (filter, title) = match arg {
        None => (String::new(), String::new()),
        Some(n) if n.parse::<i64>().is_ok() => {
            (format!("AND c.hunt_id = {n}"), format!(" - Session #{n}"))
        }
        Some(noun) => (
            format!("AND upper(c.noun) = upper('{}')", noun.replace('\'', "''")),
            format!(" - {noun}"),
        ),
    };
    let mut stmt = conn.prepare(&format!(
        "SELECT c.id, c.exist_id, c.name FROM creatures c
         WHERE c.hunt_id {set} AND c.killed_at IS NOT NULL {filter} ORDER BY c.first_seen"
    ))?;
    let creatures: Vec<(i64, Option<i64>, String)> = stmt
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get::<_, Option<String>>(2)?.unwrap_or_default(),
            ))
        })?
        .collect::<Result<_, _>>()?;
    if creatures.is_empty() {
        return Ok(vec![format!("No killed creatures{title}.")]);
    }
    let mut rows = Vec::new();
    for (cid, exist, name) in creatures {
        let mut stmt = conn.prepare_cached(
            "SELECT h.damage, h.fatal,
                (a.ours = 1 OR EXISTS (SELECT 1 FROM flares f WHERE f.id = h.flare_id AND f.ours = 1))
             FROM hits h JOIN attacks a ON a.id = h.attack_id WHERE h.creature_id = ?1 ORDER BY h.id",
        )?;
        let hits: Vec<(i64, bool, bool)> = stmt
            .query_map(params![cid], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<_, _>>()?;
        let ours: Vec<&(i64, bool, bool)> = hits.iter().filter(|h| h.2).collect();
        if ours.is_empty() {
            continue;
        }
        let our_total: i64 = ours.iter().map(|h| h.0).sum();
        let all_total: i64 = hits.iter().map(|h| h.0).sum();
        let our_kill: bool = conn
            .query_row(
                "SELECT (a.ours = 1 OR EXISTS (SELECT 1 FROM hits h JOIN flares f ON f.id = h.flare_id
                            WHERE h.attack_id = a.id AND h.creature_id = c.id AND f.ours = 1))
                 FROM creatures c JOIN attacks a ON a.id = c.killed_by_attack_id WHERE c.id = ?1",
                params![cid],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(false);
        let shared = ours.len() != hits.len();
        let kind = if hits.last().is_some_and(|h| h.1) {
            "CRIT"
        } else {
            "HP"
        };
        let kind = if our_kill {
            if shared {
                format!("{kind} shared")
            } else {
                kind.to_owned()
            }
        } else {
            "ASSIST".to_owned()
        };
        rows.push(vec![
            exist.map_or_else(
                || "#?".to_owned(),
                |e| link(format!("#{e}"), format!("cstats creature {e}")),
            ),
            name,
            our_total.to_string(),
            if shared {
                all_total.to_string()
            } else {
                String::new()
            },
            kind,
            hits.iter()
                .map(|(d, f, own)| {
                    format!(
                        "{}{d}{}",
                        if *own { "" } else { "~" },
                        if *f { "*" } else { "" }
                    )
                })
                .collect::<Vec<_>>()
                .join(" "),
        ]);
    }
    if rows.is_empty() {
        return Ok(vec!["No damage recorded for those creatures.".to_owned()]);
    }
    Ok(section(
        &format!("Creature HP Estimates{title} (* = fatal crit, ~ = another owner's hit)"),
        &["ID", "Creature", "Our DMG", "All DMG", "Kill", "Damages"],
        &rows,
    ))
}

/// Which analytics report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Blind coverage from the glowbark flares.
    Blind,
    /// Statuses landed and their creature coverage.
    Control,
    /// The glowbark family: phosphorescence, bloom and glowbright together.
    Family,
    /// Aimed against unaimed, at an assumed location.
    Aim,
    /// Hit rate and damage per attempt.
    Accuracy,
    /// Kill efficiency: attempts, seconds and damage per kill.
    Ttk,
}

/// Kill samples by `(noun, attack, mode, ownership)`: `(attempts, seconds, damage)` each.
type Samples = BTreeMap<(String, String, String, String), Vec<(i64, i64, i64)>>;

/// One own attack of the scope: `(id, name, aimed, outcome, creature row, noun, at)`.
type AttackRow = (
    i64,
    String,
    bool,
    Option<String>,
    Option<i64>,
    Option<String>,
    i64,
);

fn attacks_of(conn: &Connection, hunts: &Hunts) -> Result<Vec<AttackRow>, Error> {
    let mut stmt = conn.prepare(&format!(
        "SELECT a.id, a.name, a.aimed, a.outcome, a.creature_id, c.noun, a.occurred_at
         FROM attacks a LEFT JOIN creatures c ON c.id = a.creature_id
         WHERE a.hunt_id {} AND a.ours = 1 ORDER BY a.id",
        hunts.sql_in()
    ))?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get(0)?,
            r.get(1)?,
            r.get(2)?,
            r.get(3)?,
            r.get(4)?,
            r.get(5)?,
            r.get(6)?,
        ))
    })?;
    rows.collect()
}

/// One own hit on a creature: `(damage, location, fatal, creature row)`.
type OwnHit = (i64, Option<String>, bool, i64);

/// Every own attack's own hits on creatures over the scope, by attack:
/// read once, never a query per attack.
fn own_hits_of(conn: &Connection, hunts: &Hunts) -> Result<HashMap<i64, Vec<OwnHit>>, Error> {
    let mut stmt = conn.prepare(&format!(
        "SELECT h.attack_id, h.damage, h.location, h.fatal, h.creature_id FROM hits h
         WHERE h.hunt_id {} AND h.flare_id IS NULL AND h.creature_id IS NOT NULL ORDER BY h.id",
        hunts.sql_in()
    ))?;
    let mut by_attack: HashMap<i64, Vec<OwnHit>> = HashMap::new();
    for row in stmt.query_map([], |r| {
        Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
    })? {
        let (attack, hit): (i64, OwnHit) = row?;
        by_attack.entry(attack).or_default().push(hit);
    }
    Ok(by_attack)
}

/// The analytics over a scope. `location` is the aim assumed, for `Aim`.
///
/// # Errors
///
/// The file cannot be read.
// The accuracy and aim grids share their rows; splitting them would say it twice.
#[allow(clippy::too_many_lines)]
pub fn analytics(
    conn: &Connection,
    who: &Who,
    kind: Kind,
    scope: &Scope,
    location: &str,
) -> Result<Vec<String>, Error> {
    let Some(hunts) = resolve(conn, who, scope)? else {
        return Ok(vec!["No matching hunt.".to_owned()]);
    };
    if matches!(kind, Kind::Blind | Kind::Control | Kind::Family) {
        return control(conn, &hunts, kind);
    }
    let attacks = attacks_of(conn, &hunts)?;
    let hits = own_hits_of(conn, &hunts)?;
    let location = location.trim().to_ascii_lowercase().replace(' ', "_");
    if matches!(kind, Kind::Accuracy | Kind::Aim) {
        let aim = kind == Kind::Aim;
        let mut groups: BTreeMap<(String, String, &str), Vec<&AttackRow>> = BTreeMap::new();
        for a in &attacks {
            let mode = if aim {
                if a.2 { "aimed" } else { "unaimed" }
            } else {
                "all"
            };
            groups
                .entry((a.1.clone(), a.5.clone().unwrap_or_default(), mode))
                .or_default()
                .push(a);
        }
        let mut rows = Vec::new();
        for ((name, noun, mode), group) in &groups {
            let (mut hit, mut known, mut on_target, mut damage, mut fatal) = (0, 0, 0, 0, 0);
            let mut outcomes: BTreeMap<String, i64> = BTreeMap::new();
            for a in group {
                let hs: &[OwnHit] = hits.get(&a.0).map_or(&[], Vec::as_slice);
                if !hs.is_empty() {
                    hit += 1;
                }
                damage += hs.iter().map(|h| h.0).sum::<i64>();
                if hs.iter().any(|h| h.2) {
                    fatal += 1;
                }
                if hs.iter().any(|h| h.1.is_some()) {
                    known += 1;
                }
                if !location.is_empty()
                    && hs.iter().any(|h| {
                        h.1.as_deref().is_some_and(|l| {
                            if location == "eyes" {
                                l == "left_eye" || l == "right_eye"
                            } else {
                                l == location
                            }
                        })
                    })
                {
                    on_target += 1;
                }
                *outcomes
                    .entry(
                        a.3.clone()
                            .unwrap_or_else(|| "no outcome recorded".to_owned()),
                    )
                    .or_insert(0) += 1;
            }
            let attempts = i64::try_from(group.len()).unwrap_or(0);
            #[allow(clippy::cast_precision_loss)]
            let per = damage as f64 / attempts.max(1) as f64;
            let mut row = vec![
                name.clone(),
                noun.clone(),
                (*mode).to_owned(),
                attempts.to_string(),
                fraction(hit, attempts),
                format!("{per:.1}"),
                fraction(fatal, attempts),
                outcomes
                    .iter()
                    .map(|(o, c)| format!("{o}: {c}"))
                    .collect::<Vec<_>>()
                    .join(", "),
            ];
            if aim && !location.is_empty() {
                row.push(fraction(on_target, attempts));
                row.push(fraction(on_target, known));
            }
            rows.push(row);
        }
        let mut cols = vec![
            "Attack",
            "Creature",
            "Mode",
            "Attempts",
            "Hit-recorded",
            "Dmg/attempt",
            "Fatal",
            "Outcomes",
        ];
        if aim && !location.is_empty() {
            cols.push("On-target/attempts");
            cols.push("On-target/known");
        }
        let title = format!(
            "{} - {}{}",
            if aim { "Aim" } else { "Accuracy" },
            hunts.label,
            if location.is_empty() {
                String::new()
            } else {
                format!(" - assumed aim: {}", location.replace('_', " "))
            }
        );
        let mut lines = section(&title, &cols, &rows);
        if aim {
            lines.push(String::new());
            lines.extend(efficiency(conn, &hunts, &attacks, &hits)?);
        }
        return Ok(lines);
    }
    efficiency(conn, &hunts, &attacks, &hits)
}

/// Kill efficiency: per creature kind, attack and mode, the median
/// attempts, seconds and damage per kill; and whether aiming took fewer.
// The samples gathered, then the two grids over them.
#[allow(clippy::too_many_lines)]
fn efficiency(
    conn: &Connection,
    hunts: &Hunts,
    attacks: &[AttackRow],
    hits: &HashMap<i64, Vec<OwnHit>>,
) -> Result<Vec<String>, Error> {
    let set = hunts.sql_in();
    // Each killed creature with whether the crediting attack was ours.
    let mut stmt = conn.prepare(&format!(
        "SELECT c.id, c.noun, c.killed_at,
            (a.ours = 1 OR EXISTS (SELECT 1 FROM hits h JOIN flares f ON f.id = h.flare_id
                WHERE h.attack_id = a.id AND h.creature_id = c.id AND f.ours = 1))
         FROM creatures c LEFT JOIN attacks a ON a.id = c.killed_by_attack_id
         WHERE c.hunt_id {set} AND c.killed_at IS NOT NULL"
    ))?;
    let killed: Vec<(i64, Option<String>, i64, Option<bool>)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<Result<_, _>>()?;
    // The creatures hit by something not ours, once over the scope.
    let mut stmt = conn.prepare(&format!(
        "SELECT DISTINCT h.creature_id FROM hits h JOIN attacks a ON a.id = h.attack_id
         WHERE h.hunt_id {set} AND h.creature_id IS NOT NULL
           AND NOT (a.ours = 1 OR EXISTS (SELECT 1 FROM flares f WHERE f.id = h.flare_id AND f.ours = 1))"
    ))?;
    let shared_with: HashSet<i64> = stmt
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut by_creature: HashMap<i64, Vec<&AttackRow>> = HashMap::new();
    for a in attacks {
        if let Some(cid) = a.4 {
            by_creature.entry(cid).or_default().push(a);
        }
    }
    // (noun, attack, mode, ownership) -> samples of (attempts, seconds, damage)
    let mut samples: Samples = BTreeMap::new();
    for (cid, noun, ended, own) in killed {
        let Some(group) = by_creature.get(&cid) else {
            continue;
        };
        let Some(first) = group.first() else {
            continue;
        };
        let shared = shared_with.contains(&cid);
        let own = own.unwrap_or(false);
        let modes: HashSet<bool> = group.iter().map(|a| a.2).collect();
        let mode = if modes.len() > 1 {
            "mixed"
        } else if modes.contains(&true) {
            "aimed"
        } else {
            "unaimed"
        };
        let ownership = if own {
            if shared { "shared" } else { "solo observed" }
        } else {
            "assist"
        };
        let mut by_name: BTreeMap<&str, Vec<&AttackRow>> = BTreeMap::new();
        for a in group {
            by_name.entry(a.1.as_str()).or_default().push(a);
        }
        for (name, xs) in by_name {
            let damage: i64 = xs
                .iter()
                .flat_map(|a| hits.get(&a.0).into_iter().flatten())
                .filter(|h| h.3 == cid)
                .map(|h| h.0)
                .sum();
            samples
                .entry((
                    noun.clone().unwrap_or_default(),
                    name.to_owned(),
                    mode.to_owned(),
                    ownership.to_owned(),
                ))
                .or_default()
                .push((
                    i64::try_from(xs.len()).unwrap_or(0),
                    (ended - first.6).max(0),
                    damage,
                ));
        }
    }
    let rows: Vec<Vec<String>> = samples
        .iter()
        .map(|((noun, name, mode, ownership), xs)| {
            let mut attempts: Vec<i64> = xs.iter().map(|x| x.0).collect();
            let mut seconds: Vec<i64> = xs.iter().map(|x| x.1).collect();
            let mut damage: Vec<i64> = xs.iter().map(|x| x.2).collect();
            seconds.sort_unstable();
            #[allow(
                clippy::cast_precision_loss,
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss
            )]
            let p90 = seconds[((seconds.len() as f64 * 0.9).ceil() as usize).saturating_sub(1)];
            vec![
                noun.clone(),
                name.clone(),
                mode.clone(),
                ownership.clone(),
                xs.len().to_string(),
                said_median(&mut attempts),
                said_median(&mut seconds),
                p90.to_string(),
                said_median(&mut damage),
            ]
        })
        .collect();
    let mut lines = section(
        &format!(
            "Kill efficiency - {} (observed association; mixed fights separate)",
            hunts.label
        ),
        &[
            "Creature",
            "Attack",
            "Aim",
            "Ownership",
            "Kills",
            "Median-attempts",
            "Median-seconds",
            "P90-seconds",
            "Median-damage",
        ],
        &rows,
    );
    // Aimed against unaimed, where both were seen solo.
    let mut pairs: BTreeMap<(String, String), (Vec<i64>, Vec<i64>)> = BTreeMap::new();
    for ((noun, name, mode, ownership), xs) in &samples {
        if ownership != "solo observed" {
            continue;
        }
        let entry = pairs.entry((noun.clone(), name.clone())).or_default();
        let attempts = xs.iter().map(|x| x.0);
        match mode.as_str() {
            "aimed" => entry.0.extend(attempts),
            "unaimed" => entry.1.extend(attempts),
            _ => {}
        }
    }
    let diffs: Vec<Vec<String>> = pairs
        .iter_mut()
        .filter(|(_, (aimed, unaimed))| !aimed.is_empty() && !unaimed.is_empty())
        .map(|((noun, name), (aimed, unaimed))| {
            let diff = median(unaimed).unwrap_or(0.0) - median(aimed).unwrap_or(0.0);
            vec![
                noun.clone(),
                name.clone(),
                aimed.len().to_string(),
                unaimed.len().to_string(),
                format!("{diff:.1}"),
            ]
        })
        .collect();
    if !diffs.is_empty() {
        lines.push(String::new());
        lines.extend(section(
            "Fewer median attempts with aiming (positive favors aiming)",
            &[
                "Creature",
                "Attack",
                "Aimed-kills",
                "Unaimed-kills",
                "Difference",
            ],
            &diffs,
        ));
    }
    Ok(lines)
}

/// Control: statuses landed and their creature coverage; blind and family:
/// the glowbark flares' blind coverage, by component and by creature kind.
#[allow(clippy::too_many_lines)]
fn control(conn: &Connection, hunts: &Hunts, kind: Kind) -> Result<Vec<String>, Error> {
    let set = hunts.sql_in();
    let mut stmt = conn.prepare(&format!(
        "SELECT s.flare_id, s.creature_id, s.status FROM statuses s JOIN attacks a ON a.id = s.attack_id
         WHERE s.hunt_id {set} AND s.action = 'add' AND s.creature_id IS NOT NULL AND a.ours = 1
           AND s.status IS NOT NULL"
    ))?;
    let statuses: Vec<(Option<i64>, i64, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    let encountered: i64 = conn.query_row(
        &format!("SELECT COUNT(*) FROM creatures c WHERE c.hunt_id {set}"),
        [],
        |r| r.get(0),
    )?;
    if kind == Kind::Control {
        let mut by_status: BTreeMap<&str, (i64, HashSet<i64>)> = BTreeMap::new();
        for (_, cid, status) in &statuses {
            let e = by_status.entry(status.as_str()).or_default();
            e.0 += 1;
            e.1.insert(*cid);
        }
        let rows: Vec<Vec<String>> = by_status
            .iter()
            .map(|(s, (n, set))| {
                vec![
                    (*s).to_owned(),
                    n.to_string(),
                    fraction(i64::try_from(set.len()).unwrap_or(0), encountered),
                ]
            })
            .collect();
        return Ok(section(
            &format!(
                "Observed control - {} (applications may include repeats)",
                hunts.label
            ),
            &["Status", "Events", "Creature-coverage"],
            &rows,
        ));
    }
    let mut stmt = conn.prepare(&format!(
        "SELECT f.id, f.name, f.attack_id, COALESCE(f.creature_id, a.creature_id)
         FROM flares f JOIN attacks a ON a.id = f.attack_id
         WHERE a.hunt_id {set} AND f.ours = 1
           AND f.name IN ('phosphorescence', 'spectral_bloom', 'glowbright')"
    ))?;
    let flares: Vec<(i64, String, i64, Option<i64>)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<Result<_, _>>()?;
    // The creatures each flare blinded, by the flare's row.
    let mut blinded_by: HashMap<i64, Vec<i64>> = HashMap::new();
    for (flare, cid, status) in &statuses {
        if let (Some(flare), "blind") = (flare, status.as_str()) {
            blinded_by.entry(*flare).or_default().push(*cid);
        }
    }
    let mut all_targets: HashSet<i64> = HashSet::new();
    let mut all_blind: HashSet<i64> = HashSet::new();
    let mut components: Vec<(&str, HashSet<i64>, HashSet<i64>)> = Vec::new();
    let mut rows = Vec::new();
    for name in ["phosphorescence", "spectral_bloom"] {
        let fs: Vec<&(i64, String, i64, Option<i64>)> =
            flares.iter().filter(|f| f.1 == name).collect();
        let mut targets: HashSet<i64> = HashSet::new();
        let mut blinded: HashSet<i64> = HashSet::new();
        let mut opportunities: HashSet<(i64, i64)> = HashSet::new();
        let mut applications: HashSet<(i64, i64)> = HashSet::new();
        let (mut damage, mut fatal) = (0_i64, 0_i64);
        for (fid, _, _, cid) in &fs {
            let mut stmt = conn.prepare_cached(
                "SELECT creature_id, damage, fatal FROM hits WHERE flare_id = ?1 AND creature_id IS NOT NULL",
            )?;
            let hs: Vec<(i64, i64, bool)> = stmt
                .query_map(params![fid], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<Result<_, _>>()?;
            let mut reached: Vec<i64> = hs.iter().map(|h| h.0).collect();
            if let Some(c) = cid {
                reached.push(*c);
            }
            for t in &reached {
                targets.insert(*t);
                opportunities.insert((*fid, *t));
            }
            damage += hs.iter().map(|h| h.1).sum::<i64>();
            fatal += i64::try_from(hs.iter().filter(|h| h.2).count()).unwrap_or(0);
            for c in blinded_by.get(fid).into_iter().flatten() {
                blinded.insert(*c);
                applications.insert((*fid, *c));
            }
        }
        all_targets.extend(&targets);
        all_blind.extend(&blinded);
        let (nt, nb) = (
            i64::try_from(targets.len()).unwrap_or(0),
            i64::try_from(blinded.len()).unwrap_or(0),
        );
        rows.push(vec![
            name.to_owned(),
            fs.len().to_string(),
            nt.to_string(),
            nb.to_string(),
            fraction(nb, nt),
            fraction(
                i64::try_from(applications.len()).unwrap_or(0),
                i64::try_from(opportunities.len()).unwrap_or(0),
            ),
            damage.to_string(),
            fatal.to_string(),
        ]);
        components.push((name, targets, blinded));
    }
    let mut lines = section(
        &format!("Photo / bloom - {}", hunts.label),
        &[
            "Component",
            "Procs",
            "Targets",
            "Blinded",
            "Coverage",
            "Applications/targets",
            "Damage",
            "Fatal",
        ],
        &rows,
    );
    let (nt, nb) = (
        i64::try_from(all_targets.len()).unwrap_or(0),
        i64::try_from(all_blind.len()).unwrap_or(0),
    );
    lines.push(format!(
        "Combined blind coverage: {}; session coverage: {}",
        fraction(nb, nt),
        fraction(nb, encountered)
    ));
    lines.push(
        "Observed blind applications only; eligibility, prior blindness and missing events are not inferred."
            .to_owned(),
    );
    lines.push(String::new());
    let mut stmt = conn.prepare(&format!(
        "SELECT c.id, c.noun FROM creatures c WHERE c.hunt_id {set}"
    ))?;
    let creatures: Vec<(i64, Option<String>)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let mut by_noun: BTreeMap<String, HashSet<i64>> = BTreeMap::new();
    for (id, noun) in creatures {
        by_noun
            .entry(noun.unwrap_or_else(|| "(unknown)".to_owned()))
            .or_default()
            .insert(id);
    }
    let coverage: Vec<Vec<String>> = by_noun
        .iter()
        .map(|(noun, ids)| {
            let count = |a: &HashSet<i64>, b: &HashSet<i64>| {
                i64::try_from(a.intersection(b).count()).unwrap_or(0)
            };
            let mut row = vec![noun.clone()];
            for (_, targets, blinded) in &components {
                row.push(fraction(count(ids, blinded), count(ids, targets)));
            }
            row.push(fraction(count(ids, &all_blind), count(ids, &all_targets)));
            row.push(fraction(
                count(ids, &all_blind),
                i64::try_from(ids.len()).unwrap_or(0),
            ));
            row
        })
        .collect();
    lines.extend(section(
        "Blind coverage by creature kind",
        &["Creature", "Photo", "Bloom", "Combined", "Session"],
        &coverage,
    ));
    let photo: HashSet<i64> = flares
        .iter()
        .filter(|f| f.1 == "phosphorescence")
        .map(|f| f.2)
        .collect();
    let triggered: HashSet<i64> = flares
        .iter()
        .filter(|f| f.1 == "glowbright" && photo.contains(&f.2))
        .map(|f| f.2)
        .collect();
    let spread: Vec<usize> = triggered
        .iter()
        .map(|aid| {
            flares
                .iter()
                .filter(|f| f.2 == *aid && f.1 == "spectral_bloom")
                .filter_map(|f| f.3)
                .collect::<HashSet<_>>()
                .len()
        })
        .collect();
    lines.push(format!(
        "Bloom trigger / photo-bearing attacks: {}",
        fraction(
            i64::try_from(triggered.len()).unwrap_or(0),
            i64::try_from(photo.len()).unwrap_or(0)
        )
    ));
    let mut tally: BTreeMap<usize, usize> = BTreeMap::new();
    for n in &spread {
        *tally.entry(*n).or_insert(0) += 1;
    }
    #[allow(clippy::cast_precision_loss)]
    let mean = if spread.is_empty() {
        "-".to_owned()
    } else {
        format!(
            "{:.2}",
            spread.iter().sum::<usize>() as f64 / spread.len() as f64
        )
    };
    lines.push(format!(
        "Additional targets per trigger: {mean}; distribution: {}",
        tally
            .iter()
            .map(|(n, c)| format!("{n}: {c}"))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    Ok(lines)
}

/// Two hunts side by side: the latest two unless named.
///
/// # Errors
///
/// The file cannot be read.
pub fn compare(conn: &Connection, who: &Who, ids: &[i64]) -> Result<Vec<String>, Error> {
    let Some(all) = resolve(conn, who, &Scope::All)? else {
        return Ok(vec!["No hunts recorded yet.".to_owned()]);
    };
    let ids: Vec<i64> = if ids.is_empty() {
        all.ids.iter().rev().take(2).rev().copied().collect()
    } else {
        ids.to_vec()
    };
    if ids.len() != 2 || !ids.iter().all(|id| all.ids.contains(id)) {
        return Ok(vec!["cstats compare: say two hunt ids.".to_owned()]);
    }
    let mut rows = Vec::new();
    for id in ids {
        let one = Hunts {
            ids: vec![id],
            label: String::new(),
            words: id.to_string(),
        };
        let (start, finish): (i64, Option<i64>) = conn.query_row(
            "SELECT started_at, ended_at FROM hunts WHERE id = ?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let (kills, assists, dealt, taken) = {
            let t = crate::report::totals_of(conn, &one)?;
            (t.0, t.1, t.2, t.3)
        };
        let mut stmt = conn.prepare_cached(
            "SELECT noun, COUNT(*) FROM creatures WHERE hunt_id = ?1 GROUP BY noun",
        )?;
        let mix: Vec<String> = stmt
            .query_map(params![id], |r| {
                Ok(format!(
                    "{}: {}",
                    r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                    r.get::<_, i64>(1)?
                ))
            })?
            .collect::<Result<_, _>>()?;
        let lasted = finish.map(|f| f - start);
        let attempts: i64 = conn.query_row(
            "SELECT COUNT(*) FROM attacks a WHERE a.hunt_id = ?1 AND a.ours = 1",
            params![id],
            |r| r.get(0),
        )?;
        let hits: i64 = conn.query_row(
            "SELECT COUNT(*) FROM attacks a WHERE a.hunt_id = ?1 AND a.ours = 1
             AND EXISTS (SELECT 1 FROM hits h WHERE h.attack_id = a.id AND h.flare_id IS NULL AND h.creature_id IS NOT NULL)",
            params![id],
            |r| r.get(0),
        )?;
        #[allow(clippy::cast_precision_loss)]
        let per_minute = match lasted {
            Some(d) if d > 0 => format!("{:.2}", 60.0 * kills as f64 / d as f64),
            _ => "-".to_owned(),
        };
        rows.push(vec![
            link(id.to_string(), format!("cstats {id}")),
            duration(lasted),
            kills.to_string(),
            assists.to_string(),
            dealt.to_string(),
            taken.to_string(),
            per_minute,
            fraction(hits, attempts),
            mix.join(", "),
        ]);
    }
    Ok(section(
        "Hunt comparison (creature mix affects results)",
        &[
            "Session",
            "Duration",
            "Kills",
            "Assists",
            "Dealt",
            "Taken",
            "Kills/min",
            "Hit-recorded",
            "Creatures",
        ],
        &rows,
    ))
}

/// How long after an absorb the bark could not have been cast again: the
/// cooldown the first absorb starts. A later absorb within it is the same
/// bark, enduring.
const BARKSKIN_COOLDOWN: i64 = 300;

/// One bark, from its first absorb to its last.
struct Bark {
    began: i64,
    ended: i64,
    absorbs: i64,
    physical: i64,
    magical: i64,
    endured: i64,
    crumbled: bool,
}

/// The barks cast over the hunts `set` names, each with its absorbs: a
/// crumble ends one, a gap past the cooldown starts another.
fn bark_casts(conn: &Connection, set: &str) -> Result<Vec<Bark>, Error> {
    let mut stmt = conn.prepare(&format!(
        "SELECT a.occurred_at, f.outcome FROM flares f JOIN attacks a ON a.id = f.attack_id
         WHERE a.hunt_id {set} AND f.ours = 1 AND f.name = 'barkskin' ORDER BY a.occurred_at, f.id"
    ))?;
    let absorbs: Vec<(i64, String)> = stmt
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get::<_, Option<String>>(1)?.unwrap_or_default(),
            ))
        })?
        .collect::<Result<_, _>>()?;
    let mut barks: Vec<Bark> = Vec::new();
    for (at, kind) in &absorbs {
        let fresh = barks
            .last()
            .is_none_or(|b| b.crumbled || at - b.ended > BARKSKIN_COOLDOWN);
        if fresh {
            barks.push(Bark {
                began: *at,
                ended: *at,
                absorbs: 0,
                physical: 0,
                magical: 0,
                endured: 0,
                crumbled: false,
            });
        }
        let Some(bark) = barks.last_mut() else {
            continue;
        };
        bark.ended = *at;
        bark.absorbs += 1;
        if kind.starts_with("physical") {
            bark.physical += 1;
        } else if kind.starts_with("magical") {
            bark.magical += 1;
        }
        if kind.ends_with("endured") {
            bark.endured += 1;
        }
        bark.crumbled = kind.ends_with("crumbled");
    }
    Ok(barks)
}

/// Every bark cast: its absorbs grouped by the messages alone. An absorb
/// that crumbled ends the bark; one that endured keeps it while the next
/// comes within the cooldown, since nothing could be cast inside it.
///
/// # Errors
///
/// The file cannot be read.
// The absorbs grouped, then a row per bark: one walk, read in order.
#[allow(clippy::too_many_lines)]
pub fn barkskin(conn: &Connection, who: &Who) -> Result<Vec<String>, Error> {
    let Some(all) = resolve(conn, who, &Scope::All)? else {
        return Ok(vec!["No hunts recorded yet.".to_owned()]);
    };
    let set = all.sql_in();
    let barks = bark_casts(conn, &set)?;
    if barks.is_empty() {
        return Ok(vec!["No barkskin absorbs recorded.".to_owned()]);
    }
    let absorbs: i64 = barks.iter().map(|b| b.absorbs).sum();
    // Every inbound attack in time order, with whether it would have hit,
    // read once; each bark counts its own span.
    let mut stmt = conn.prepare(&format!(
        "SELECT a.occurred_at, ({LANDED} OR {INTERCEPTED}) FROM attacks a
         WHERE a.hunt_id {set} AND {INBOUND} ORDER BY a.occurred_at"
    ))?;
    let inbound: Vec<(i64, bool)> = stmt
        .query_map([], |r| {
            Ok((r.get(0)?, r.get::<_, Option<bool>>(1)?.unwrap_or(false)))
        })?
        .collect::<Result<_, _>>()?;
    let mut rows = Vec::new();
    for (i, b) in barks.iter().enumerate() {
        let from = inbound.partition_point(|(at, _)| *at < b.began);
        let to = inbound.partition_point(|(at, _)| *at <= b.ended);
        let span = &inbound[from..to];
        let swings = i64::try_from(span.len()).unwrap_or(0);
        let would_hit = i64::try_from(span.iter().filter(|(_, hit)| *hit).count()).unwrap_or(0);
        rows.push(vec![
            (i + 1).to_string(),
            crate::report::stamp(b.began),
            duration(Some(b.ended - b.began)),
            b.absorbs.to_string(),
            b.physical.to_string(),
            b.magical.to_string(),
            b.endured.to_string(),
            if b.crumbled { "crumbled" } else { "ran out" }.to_owned(),
            swings.to_string(),
            would_hit.to_string(),
        ]);
    }
    let total = absorbs;
    let endured = barks.iter().map(|b| b.endured).sum::<i64>();
    let mut lines = section(
        "Barkskin, each bark cast (grouped by its absorbs: a crumble ends one, a gap past the cooldown starts another)",
        &[
            "#",
            "First absorb",
            "Lasted",
            "Absorbs",
            "Physical",
            "Magical",
            "Endured",
            "Ending",
            "Swings",
            "Would-hit",
        ],
        &rows,
    );
    #[allow(clippy::cast_precision_loss)]
    let per_cast = total as f64 / barks.len().max(1) as f64;
    lines.push(format!(
        "Casts: {}    Absorbs: {total} ({per_cast:.2} per cast)    Endured: {}",
        barks.len(),
        fraction(endured, total)
    ));
    lines.push(
        "Swings and would-hit count every inbound attack between a bark's first and last absorb."
            .to_owned(),
    );
    Ok(lines)
}

/// The barrier a reactive flare is, said plainly.
fn barrier_name(flare: &str) -> &str {
    match flare {
        "barkskin" => "barkskin",
        "mirror_image_def" => "mirror image",
        "wthorns640_block" => "wall of thorns",
        "sward319" => "spirit warding shield",
        "edefenseiii414_lorebenefit" => "stone barrier",
        other => other,
    }
}

/// Every intercept together: of the creature attacks at us, how many would
/// have hit and how many something of ours stopped; then by barrier, and
/// by attacker.
///
/// # Errors
///
/// The file cannot be read.
#[allow(clippy::too_many_lines)]
pub fn intercepts(conn: &Connection, who: &Who, scope: &Scope) -> Result<Vec<String>, Error> {
    let Some(hunts) = resolve(conn, who, scope)? else {
        return Ok(vec!["No hunts recorded yet.".to_owned()]);
    };
    let set = hunts.sql_in();
    let (all, blocked, absorbed, landed): (i64, i64, i64, i64) = conn.query_row(
        &format!(
            "SELECT COUNT(*), COALESCE(SUM({BLOCKED}), 0), COALESCE(SUM({ABSORBED} AND NOT {BLOCKED}), 0),
                COALESCE(SUM({LANDED}), 0)
             FROM attacks a WHERE a.hunt_id {set} AND {INBOUND}"
        ),
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    let past = all - blocked;
    let would_hit = landed + absorbed;
    let mut lines = vec![
        format!("=== INTERCEPTS - {} ===", hunts.label),
        format!(
            "  Creature attacks at you: {all}    blocked before any roll: {}",
            fraction(blocked, all)
        ),
        format!(
            "  Past the barriers: {past}    would have hit: {would_hit}    absorbed by bark: {}    landed: {landed}    did not hit: {}",
            fraction(absorbed, would_hit),
            past - would_hit
        ),
        String::new(),
    ];
    // By barrier: the attacks each stopped (an attack, not a row: the
    // thorns may write two rows on one), a block's share of every attack
    // and an absorb's share of what would have hit.
    let mut stmt = conn.prepare(&format!(
        "SELECT f.name, COUNT(DISTINCT f.attack_id),
            COALESCE(SUM(f.outcome LIKE '%endured'), 0), COALESCE(SUM(f.outcome LIKE '%crumbled'), 0)
         FROM flares f JOIN attacks a ON a.id = f.attack_id
         WHERE a.hunt_id {set} AND {INBOUND} AND f.ours = 1 AND f.name IN {REACTIVE_FLARES}
         GROUP BY f.name ORDER BY 2 DESC"
    ))?;
    let named: Vec<(String, i64, i64, i64)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<Result<_, _>>()?;
    let mut rows: Vec<Vec<String>> = named
        .iter()
        .map(|(name, n, endured, crumbled)| {
            let absorbs = name == "barkskin";
            let how = if absorbs {
                format!("{endured} endured, {crumbled} crumbled")
            } else {
                String::new()
            };
            vec![
                link(barrier_name(name), format!("cstats flare {name}")),
                if absorbs {
                    "absorbs a hit"
                } else {
                    "blocks before the roll"
                }
                .to_owned(),
                n.to_string(),
                if absorbs {
                    fraction(*n, would_hit)
                } else {
                    fraction(*n, all)
                },
                how,
            ]
        })
        .collect();
    let unnamed = blocked
        - named
            .iter()
            .filter(|n| n.0 != "barkskin")
            .map(|n| n.1)
            .sum::<i64>();
    if unnamed > 0 {
        rows.push(vec![
            "(the game's intercept, barrier unnamed)".to_owned(),
            "blocks before the roll".to_owned(),
            unnamed.to_string(),
            fraction(unnamed, all),
            String::new(),
        ]);
    }
    lines.extend(section(
        "By barrier (a block's share is of every attack; an absorb's, of what would have hit):",
        &["Barrier", "How", "Attacks stopped", "Share", "Endings"],
        &rows,
    ));
    // By attacker: each creature by its record, every outcome in its
    // column, so a row adds up to its attacks.
    let mut stmt = conn.prepare(&format!(
        "SELECT COALESCE(
            (SELECT c.name FROM creatures c WHERE c.exist_id = a.attacker_exist_id AND c.hunt_id = a.hunt_id),
            a.attacker, '(no attacker named)') AS who,
            COUNT(*),
            COALESCE(SUM({BLOCKED}), 0),
            COALESCE(SUM({LANDED}), 0),
            COALESCE(SUM({ABSORBED} AND NOT {BLOCKED}), 0),
            COALESCE(SUM(a.outcome IN ('miss', 'fumble') AND NOT {INTERCEPTED}), 0),
            COALESCE(SUM(a.outcome = 'evade' AND NOT {INTERCEPTED}), 0),
            COALESCE(SUM(a.outcome = 'parry' AND NOT {INTERCEPTED}), 0),
            COALESCE(SUM(a.outcome = 'block' AND NOT {INTERCEPTED}), 0),
            COALESCE(SUM(a.outcome IN ('warded', 'resisted', 'unaffected') AND NOT {INTERCEPTED}), 0)
         FROM attacks a WHERE a.hunt_id {set} AND {INBOUND}
         GROUP BY who ORDER BY 2 DESC LIMIT 30"
    ))?;
    let rows: Vec<Vec<String>> = stmt
        .query_map([], |r| {
            let attacker: String = r.get(0)?;
            let n: i64 = r.get(1)?;
            let got: [i64; 8] = [
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
                r.get(8)?,
                r.get(9)?,
            ];
            let unresolved = n - got.iter().sum::<i64>();
            let mut row = vec![attacker, n.to_string()];
            row.extend(got.iter().map(ToString::to_string));
            row.push(unresolved.to_string());
            Ok(row)
        })?
        .collect::<Result<_, _>>()?;
    lines.push(String::new());
    lines.extend(section(
        "By attacker (the most attacks first; Intercepted is a block before any roll, Absorbed the bark taking a hit; Unresolved, no result line the tables know):",
        &[
            "Attacker",
            "Attacks",
            "Intercepted",
            "Hit",
            "Absorbed",
            "Missed",
            "Evaded",
            "Parried",
            "Blocked",
            "Warded",
            "Unresolved",
        ],
        &rows,
    ));
    Ok(lines)
}

/// The attack names that are spells, from the definitions: a creature's
/// cast is magical whether it rolled AS as a bolt or CS as a warding.
fn spell_names() -> Vec<String> {
    hydra_model::state::combat::defs::defs()
        .family("attack")
        .iter()
        .filter(|d| {
            matches!(
                d.extra("group"),
                Some("spell" | "wiki_spell" | "third_person_spell")
            )
        })
        .map(|d| d.name.replace('\'', "''"))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// A barrier's report: of the attacks on us that would have hit, physical
/// and magical, how many it absorbed; how each absorb ended; and for bark,
/// its casts.
#[allow(clippy::too_many_lines)] // one shape per kind of barrier
fn reactive_flare(
    conn: &Connection,
    hunts: &Hunts,
    real: &str,
    procs: i64,
    hunts_fired: i64,
) -> Result<Vec<String>, Error> {
    let set = hunts.sql_in();
    let spells = spell_names()
        .iter()
        .map(|n| format!("'{n}'"))
        .collect::<Vec<_>>()
        .join(", ");
    let magical = format!(
        "(a.name IN ({spells}) OR a.via = 'cast' OR EXISTS (SELECT 1 FROM resolutions r \
         WHERE r.attack_id = a.id AND r.flare_id IS NULL AND r.type = 'cs_td'))"
    );
    let mut lines = vec![format!("=== {} ===", barrier_name(real).to_uppercase())];
    let blocks = hydra_model::state::combat::defs::defs().barrier(real) != Some("absorb");
    if real == "barkskin" {
        let barks = bark_casts(conn, &set)?;
        let most = barks.iter().map(|b| b.absorbs).max().unwrap_or(0);
        lines.push(format!(
            "Absorbs: {procs} in {hunts_fired} hunts, {} casts; the most by one bark: {most}  {}",
            barks.len(),
            link("[casts]", "cstats barkskin")
        ));
        // Of the attacks that would have hit while the bark was up, the
        // bark took these.
        let bark_up = effect_up("Barkskin");
        let (would_hit, absorbed): (i64, i64) = conn.query_row(
            &format!(
                "SELECT COALESCE(SUM(({LANDED} OR {ABSORBED}) AND {bark_up}), 0),
                    COALESCE(SUM({ABSORBED} AND {bark_up}), 0)
                 FROM attacks a WHERE a.hunt_id {set} AND {INBOUND}"
            ),
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        lines.push(format!(
            "While the bark was up: {} of the attacks that would have hit were absorbed",
            fraction(absorbed, would_hit)
        ));
    } else if blocks {
        lines.push(format!(
            "Blocks: {procs} in {hunts_fired} hunts, before any roll"
        ));
        if real == "wthorns640_block" {
            lines.extend(thorns_lines(conn, &set)?);
        }
    } else {
        lines.push(format!("Intercepts: {procs} in {hunts_fired} hunts"));
    }
    let mut rows = Vec::new();
    for (kind, test) in [
        ("physical", format!("NOT {magical}")),
        ("magical", magical.clone()),
    ] {
        let would_hit: i64 = conn.query_row(
            &format!(
                "SELECT COUNT(*) FROM attacks a WHERE a.hunt_id {set} AND {INBOUND}
                 AND ({LANDED} OR {INTERCEPTED}) AND {test}"
            ),
            [],
            |r| r.get(0),
        )?;
        let absorbed: i64 = conn.query_row(
            &format!(
                "SELECT COUNT(*) FROM flares f JOIN attacks a ON a.id = f.attack_id
                 WHERE a.hunt_id {set} AND {INBOUND} AND f.ours = 1 AND f.name = ?1
                 AND {}",
                if real == "barkskin" {
                    format!("f.outcome LIKE '{kind}%'")
                } else {
                    test.clone()
                }
            ),
            params![real],
            |r| r.get(0),
        )?;
        rows.push(vec![
            kind.to_owned(),
            would_hit.to_string(),
            absorbed.to_string(),
            pct(absorbed, would_hit),
        ]);
    }
    // A block says nothing of a hit: the table is the absorb's alone.
    if !blocks {
        lines.push(String::new());
        lines.extend(section(
            "Attacks on you that would have hit:",
            &["Kind", "Would-hit", "Absorbed", "Share"],
            &rows,
        ));
    }
    if real == "barkskin" {
        let mut stmt = conn.prepare(&format!(
            "SELECT f.outcome, COUNT(*) FROM flares f JOIN attacks a ON a.id = f.attack_id
             WHERE a.hunt_id {set} AND f.ours = 1 AND f.name = 'barkskin' GROUP BY f.outcome"
        ))?;
        let counts: std::collections::BTreeMap<String, i64> = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                    r.get(1)?,
                ))
            })?
            .collect::<Result<_, _>>()?;
        lines.push(String::new());
        lines.push("Endings:".to_owned());
        for kind in [
            "physical_endured",
            "physical_crumbled",
            "magical_endured",
            "magical_crumbled",
        ] {
            lines.push(format!(
                "  {:<20} {}",
                kind.replace('_', ", "),
                counts.get(kind).copied().unwrap_or(0)
            ));
        }
    }
    lines.push(String::new());
    lines.push(format!(
        "{}  {}",
        link(
            "[fires alongside]",
            format!("cstats flare {real} alongside")
        ),
        link("[intercepts]", format!("cstats intercepts {}", hunts.words))
    ));
    Ok(lines)
}

/// The flares that fire with `name`, and how often: one count per attack
/// they shared, so an area flare's extra rows cannot push a share past
/// every firing.
///
/// # Errors
///
/// The file cannot be read.
pub fn alongside(conn: &Connection, who: &Who, name: &str) -> Result<Vec<String>, Error> {
    let Some(all) = resolve(conn, who, &Scope::All)? else {
        return Ok(vec!["No hunts recorded yet.".to_owned()]);
    };
    let set = all.sql_in();
    let name = name.trim().trim_end_matches('*');
    let procs: i64 = conn.query_row(
        &format!(
            "SELECT COUNT(DISTINCT f.attack_id) FROM flares f JOIN attacks a ON a.id = f.attack_id
             WHERE a.hunt_id {set} AND f.ours = 1 AND f.name = ?1"
        ),
        params![name],
        |r| r.get(0),
    )?;
    if procs == 0 {
        return Ok(vec![format!("No flare named '{name}'.")]);
    }
    let mut stmt = conn.prepare(&format!(
        "SELECT f2.name, COUNT(DISTINCT f.attack_id) FROM flares f
         JOIN attacks a ON a.id = f.attack_id
         JOIN flares f2 ON f2.attack_id = f.attack_id AND f2.name <> f.name
         WHERE a.hunt_id {set} AND f.ours = 1 AND f.name = ?1
         GROUP BY f2.name ORDER BY 2 DESC"
    ))?;
    let rows: Vec<Vec<String>> = stmt
        .query_map(params![name], |r| {
            let other: String = r.get(0)?;
            let n: i64 = r.get(1)?;
            Ok(vec![
                link(&other, format!("cstats flare {other}")),
                n.to_string(),
                pct(n, procs),
            ])
        })?
        .collect::<Result<_, _>>()?;
    if rows.is_empty() {
        return Ok(vec![format!("{name} fired alone, every time.")]);
    }
    Ok(section(
        &format!("Fires alongside {name} ({procs} firings):"),
        &["Flare", "Together", "Of its firings"],
        &rows,
    ))
}

/// A gemstone flare's property line and its rate by rank: for each rank
/// the property ran at over `hunts` (from each hunt's equipped set), the
/// hunts, the base (own swings of the attacks it rode; inbound attacks for
/// a barrier), the firings and the rate. Hunts whose set had no such
/// property, and hunts whose set was never known, each get a row of their
/// The flare `name` names over `set`, as the ledger spells it.
fn flare_named(conn: &Connection, set: &str, name: &str) -> Result<Option<String>, Error> {
    conn.query_row(
        &format!(
            "SELECT f.name FROM flares f JOIN attacks a ON a.id = f.attack_id
             WHERE a.hunt_id {set} AND upper(f.name) = upper(?1) LIMIT 1"
        ),
        params![name],
        |r| r.get(0),
    )
    .optional()
}

/// A flare's base: the attacks it rode with how often it fired on each,
/// every own swing of those attacks, and whether it flies first only.
type FlareBase = (Vec<(String, i64)>, Vec<Swing>, bool);

/// A flare's base, read for `real` over `set`.
fn flare_base(conn: &Connection, set: &str, real: &str) -> Result<FlareBase, Error> {
    let mut stmt = conn.prepare(&format!(
        "SELECT a.name, COUNT(DISTINCT f.attack_id) FROM flares f JOIN attacks a ON a.id = f.attack_id
         WHERE a.hunt_id {set} AND f.name = ?1 AND a.ours = 1 GROUP BY a.name ORDER BY 2 DESC"
    ))?;
    let by_attack: Vec<(String, i64)> = stmt
        .query_map(params![real], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    // A first-flight flare cannot ride a volley's later rounds: those
    // arrows leave its base.
    let first_flight = hydra_model::state::combat::defs::defs().first_flight(real);
    let rode: Vec<String> = by_attack.iter().map(|(a, _)| a.clone()).collect();
    let swings = swings_of(conn, set, real, &rode)?;
    Ok((by_attack, swings, first_flight))
}

/// A flare's rate with each effect up and without it, over the swings
/// that could carry it.
///
/// # Errors
///
/// The file cannot be read.
pub fn flare_effects(conn: &Connection, who: &Who, name: &str) -> Result<Vec<String>, Error> {
    let Some(all) = resolve(conn, who, &Scope::All)? else {
        return Ok(vec!["No hunts recorded yet.".to_owned()]);
    };
    let set = all.sql_in();
    let name = name.trim().trim_end_matches('*');
    let Some(real) = flare_named(conn, &set, name)? else {
        return Ok(vec![format!("No flare named '{name}'.")]);
    };
    let (_, swings, first_flight) = flare_base(conn, &set, &real)?;
    let mut lines = vec![format!(
        "=== {}: WITH AND WITHOUT EACH EFFECT ===",
        real.replace('_', " ").to_uppercase()
    )];
    lines.extend(while_up_lines(conn, &all, &swings, first_flight)?);
    lines.push(String::new());
    lines.push(link("[flare]", format!("cstats flare {real}")));
    Ok(lines)
}

/// A flare's rate by every item held, each by its id.
///
/// # Errors
///
/// The file cannot be read.
pub fn flare_items(conn: &Connection, who: &Who, name: &str) -> Result<Vec<String>, Error> {
    let Some(all) = resolve(conn, who, &Scope::All)? else {
        return Ok(vec!["No hunts recorded yet.".to_owned()]);
    };
    let set = all.sql_in();
    let name = name.trim().trim_end_matches('*');
    let Some(real) = flare_named(conn, &set, name)? else {
        return Ok(vec![format!("No flare named '{name}'.")]);
    };
    let (_, swings, first_flight) = flare_base(conn, &set, &real)?;
    let mut lines = vec![format!(
        "=== {}: BY ITEM HELD ===",
        real.replace('_', " ").to_uppercase()
    )];
    let items = item_lines(conn, &set, &real, &swings, first_flight, false)?;
    if items.is_empty() {
        lines.push("  No item held is recorded for its swings.".to_owned());
    } else {
        lines.extend(items);
    }
    lines.push(String::new());
    lines.push(link("[flare]", format!("cstats flare {real}")));
    Ok(lines)
}

/// One own swing that could carry a flare: when and in which hunt, its
/// name and volley round, the items in hand, whether this flare fired on
/// it, whether any flare of ours did, and whether its own hit was fatal.
struct Swing {
    hunt: i64,
    at: i64,
    name: String,
    round: Option<i64>,
    left_item: Option<i64>,
    right_item: Option<i64>,
    fired: bool,
    any_flare: bool,
    corpse: bool,
}

impl Swing {
    /// Whether the swing is in a flare's base: every swing, or for a
    /// first-flight flare a first shot only, since a volley's later rounds
    /// leave its base.
    fn in_base(&self, first_flight: bool) -> bool {
        !first_flight || self.round.is_none_or(|r| r <= 1)
    }
}

/// Every own swing over `set` with a name in `rode`, read once for the
/// flare `real`, every volley round included.
fn swings_of(
    conn: &Connection,
    set: &str,
    real: &str,
    rode: &[String],
) -> Result<Vec<Swing>, Error> {
    if rode.is_empty() {
        return Ok(Vec::new());
    }
    let names = rode
        .iter()
        .map(|n| format!("'{}'", n.replace('\'', "''")))
        .collect::<Vec<_>>()
        .join(", ");
    let mut stmt = conn.prepare(&format!(
        "SELECT a.hunt_id, a.occurred_at, a.name, a.round, a.left_item, a.right_item,
            EXISTS (SELECT 1 FROM flares f WHERE f.attack_id = a.id AND f.ours = 1 AND f.name = ?1),
            EXISTS (SELECT 1 FROM flares f WHERE f.attack_id = a.id AND f.ours = 1),
            EXISTS (SELECT 1 FROM hits h WHERE h.attack_id = a.id AND h.flare_id IS NULL AND h.fatal = 1)
         FROM attacks a WHERE a.hunt_id {set} AND a.ours = 1 AND a.name IN ({names})
         ORDER BY a.hunt_id, a.occurred_at, a.id"
    ))?;
    let rows = stmt.query_map(params![real], |r| {
        Ok(Swing {
            hunt: r.get(0)?,
            at: r.get(1)?,
            name: r.get(2)?,
            round: r.get(3)?,
            left_item: r.get(4)?,
            right_item: r.get(5)?,
            fired: r.get(6)?,
            any_flare: r.get(7)?,
            corpse: r.get(8)?,
        })
    })?;
    rows.collect()
}

/// own. Nothing for a flare that is no gemstone's.
fn gemstone_lines(
    conn: &Connection,
    hunts: &Hunts,
    real: &str,
    rode: &[String],
    inbound: bool,
) -> Result<Vec<String>, Error> {
    let Some(property) = hydra_model::state::combat::defs::defs().gemstone_property(real) else {
        return Ok(Vec::new());
    };
    let set = hunts.sql_in();
    let Some(mnemonic) = property else {
        return Ok(vec![
            "  Gemstone flare: its property's word is not yet known.".to_owned(),
        ]);
    };
    // Each hunt's rank for the property, and whether its set was known.
    let mut stmt = conn.prepare(&format!(
        "SELECT h.id,
            (SELECT g.rank FROM hunt_gemstones g WHERE g.hunt_id = h.id AND g.mnemonic = ?1),
            (SELECT g.name FROM hunt_gemstones g WHERE g.hunt_id = h.id AND g.mnemonic = ?1),
            EXISTS (SELECT 1 FROM hunt_gemstones g WHERE g.hunt_id = h.id)
         FROM hunts h WHERE h.id {set} ORDER BY h.id"
    ))?;
    let rows: Vec<(i64, Option<i64>, Option<String>, bool)> = stmt
        .query_map(params![mnemonic], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?
        .collect::<Result<_, _>>()?;
    let name = rows
        .iter()
        .find_map(|(_, _, name, _)| name.clone())
        .unwrap_or_else(|| mnemonic.to_owned());
    let equipped = rows.iter().filter(|(_, rank, _, _)| rank.is_some()).count();
    let mut lines = vec![format!(
        "  Gemstone property: {name} ({mnemonic}), equipped over {equipped} of {} hunts",
        rows.len()
    )];
    // The hunts by rank: `-1` not equipped, `-2` set unknown.
    let mut by_rank: std::collections::BTreeMap<i64, Vec<i64>> = std::collections::BTreeMap::new();
    for (hunt, rank, _, known) in &rows {
        let key = match (rank, known) {
            (Some(rank), _) => *rank,
            (None, true) => -1,
            (None, false) => -2,
        };
        by_rank.entry(key).or_default().push(*hunt);
    }
    let names = rode
        .iter()
        .map(|n| format!("'{}'", n.replace('\'', "''")))
        .collect::<Vec<_>>()
        .join(", ");
    let mut table = Vec::new();
    for (key, ids) in by_rank.iter().rev() {
        let these = Hunts {
            ids: ids.clone(),
            label: String::new(),
            words: String::new(),
        };
        let these = these.sql_in();
        let base: i64 = if inbound {
            conn.query_row(
                &format!("SELECT COUNT(*) FROM attacks a WHERE a.hunt_id {these} AND {INBOUND}"),
                [],
                |r| r.get(0),
            )?
        } else if names.is_empty() {
            0
        } else {
            conn.query_row(
                &format!(
                    "SELECT COUNT(*) FROM attacks a WHERE a.hunt_id {these} AND a.ours = 1 AND a.name IN ({names})"
                ),
                [],
                |r| r.get(0),
            )?
        };
        let fired: i64 = conn.query_row(
            &format!(
                "SELECT COUNT(DISTINCT f.attack_id) FROM flares f JOIN attacks a ON a.id = f.attack_id
                 WHERE a.hunt_id {these} AND f.name = ?1 AND f.ours = 1"
            ),
            params![real],
            |r| r.get(0),
        )?;
        let rank = match key {
            -1 => "not equipped".to_owned(),
            -2 => "before the set was read".to_owned(),
            rank => format!("rank {rank}"),
        };
        table.push(vec![
            rank,
            ids.len().to_string(),
            base.to_string(),
            fired.to_string(),
            pct(fired, base),
        ]);
    }
    lines.extend(section(
        "  By rank:",
        &["Rank", "Hunts", "Base", "Fired", "Rate"],
        &table,
    ));
    Ok(lines)
}

/// A flare's firings by what made them: the weapon in hand (by the
/// item's id, so two bows of one noun are two rows), the volley round,
/// and the source when the gauntlets lent it or a gemstone fired it. The
/// base is own swings of the attacks it rode; a first-flight flare's base
/// leaves a volley's later rounds out.
#[allow(clippy::too_many_lines)] // three tables, one query each
fn gear_lines(
    conn: &Connection,
    hunts: &Hunts,
    real: &str,
    swings: &[Swing],
    first_flight: bool,
) -> Result<Vec<String>, Error> {
    let set = hunts.sql_in();
    if swings.is_empty() {
        return Ok(Vec::new());
    }
    let mut lines = Vec::new();
    if first_flight {
        lines.push(
            "  First flight: fires on a first shot only; a volley's later rounds are not in the base."
                .to_owned(),
        );
    }
    // By source: the weapon's own, the gauntlets', a gemstone's.
    let mut stmt = conn.prepare(&format!(
        "SELECT COALESCE(f.source, 'weapon'), COUNT(DISTINCT f.attack_id) FROM flares f
         JOIN attacks a ON a.id = f.attack_id
         WHERE a.hunt_id {set} AND f.name = ?1 AND f.ours = 1 GROUP BY 1 ORDER BY 2 DESC"
    ))?;
    let sources: Vec<(String, i64)> = stmt
        .query_map(params![real], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    if sources.len() > 1 || sources.first().is_some_and(|(s, _)| s != "weapon") {
        lines.push(format!(
            "  {:<28} {}",
            "Source:",
            sources
                .iter()
                .map(|(s, n)| format!("{s} {n}"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    lines.extend(item_lines(conn, &set, real, swings, first_flight, true)?);
    // By round: ordinary shots, then a volley's rounds.
    let mut by_round: BTreeMap<Option<i64>, (i64, i64)> = BTreeMap::new();
    for s in swings {
        let e = by_round.entry(s.round).or_insert((0, 0));
        e.0 += 1;
        e.1 += i64::from(s.fired);
    }
    let rounds: Vec<(Option<i64>, i64, i64)> = by_round
        .into_iter()
        .map(|(round, (swings, fired))| (round, swings, fired))
        .collect();
    if rounds.iter().any(|(round, _, _)| round.is_some()) {
        let rows: Vec<Vec<String>> = rounds
            .iter()
            .map(|(round, swings, fired)| {
                vec![
                    round.map_or_else(|| "shot".to_owned(), |r| format!("volley round {r}")),
                    swings.to_string(),
                    fired.to_string(),
                    pct(*fired, *swings),
                ]
            })
            .collect();
        lines.push(String::new());
        lines.extend(section(
            "  By round:",
            &["Round", "Swings", "Fired", "Rate"],
            &rows,
        ));
    }
    Ok(lines)
}

/// The flare's rate by the item in hand: the hand whose item the flare
/// named, else the left, where a bow is held. `folded`, one row per item
/// name with its ids counted, the five most swung, and a link to the rest;
/// otherwise every item by id.
fn item_lines(
    conn: &Connection,
    set: &str,
    real: &str,
    swings: &[Swing],
    first_flight: bool,
    folded: bool,
) -> Result<Vec<String>, Error> {
    let mut lines = Vec::new();
    let right_name = "(SELECT n.name FROM names n WHERE n.id = a.right_gear)";
    let left_name = "(SELECT n.name FROM names n WHERE n.id = a.left_gear)";
    let hand = format!("CASE WHEN {right_name} = f.weapon THEN a.right_item ELSE a.left_item END");
    let hand_name =
        format!("CASE WHEN {right_name} = f.weapon THEN {right_name} ELSE {left_name} END");
    let mut stmt = conn.prepare(&format!(
        "SELECT {hand}, {hand_name}, COUNT(DISTINCT f.attack_id) FROM flares f
         JOIN attacks a ON a.id = f.attack_id
         WHERE a.hunt_id {set} AND f.name = ?1 AND f.ours = 1
         GROUP BY 1, 2 ORDER BY 3 DESC"
    ))?;
    let held: Vec<(Option<i64>, Option<String>, i64)> = stmt
        .query_map(params![real], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    if !held.iter().any(|(id, _, _)| id.is_some()) {
        return Ok(lines);
    }
    // Swings with each item in either hand, counted once over the base.
    let mut in_hand: BTreeMap<i64, i64> = BTreeMap::new();
    for s in swings.iter().filter(|s| s.in_base(first_flight)) {
        for item in [s.left_item, s.right_item].into_iter().flatten() {
            *in_hand.entry(item).or_insert(0) += 1;
        }
    }
    let swung = |id: Option<i64>| id.map_or(0, |id| in_hand.get(&id).copied().unwrap_or(0));
    let rate = |fired: i64, swings: i64| {
        if swings > 0 {
            pct(fired, swings)
        } else {
            String::new()
        }
    };
    let unknown = || "(hands not known)".to_owned();
    lines.push(String::new());
    if folded {
        // One row an item name: its ids counted, its swings and procs summed.
        let mut by_name: BTreeMap<String, (i64, i64, i64)> = BTreeMap::new();
        for (id, name, fired) in &held {
            let e = by_name
                .entry(name.clone().unwrap_or_else(unknown))
                .or_insert((0, 0, 0));
            e.0 += 1;
            e.1 += swung(*id);
            e.2 += fired;
        }
        let mut folded: Vec<(String, i64, i64, i64)> = by_name
            .into_iter()
            .map(|(name, (items, swings, fired))| (name, items, swings, fired))
            .collect();
        folded.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| b.3.cmp(&a.3)));
        let more = folded.len() > 5 || folded.iter().any(|(_, items, _, _)| *items > 1);
        let rows: Vec<Vec<String>> = folded
            .iter()
            .take(5)
            .map(|(name, items, swings, fired)| {
                vec![
                    name.clone(),
                    items.to_string(),
                    swings.to_string(),
                    fired.to_string(),
                    rate(*fired, *swings),
                ]
            })
            .collect();
        lines.extend(section(
            "  By the weapon in hand:",
            &["Item", "Items", "Swings", "Fired", "Rate"],
            &rows,
        ));
        if more {
            lines.push(format!(
                "  {}: every item by its id.",
                link("[by item]", format!("cstats flare {real} items"))
            ));
        }
    } else {
        let rows: Vec<Vec<String>> = held
            .iter()
            .map(|(id, name, fired)| {
                let swings = swung(*id);
                vec![
                    name.clone().unwrap_or_else(unknown),
                    id.map_or_else(String::new, |id| id.to_string()),
                    swings.to_string(),
                    fired.to_string(),
                    rate(*fired, swings),
                ]
            })
            .collect();
        lines.extend(section(
            "  By the weapon in hand:",
            &["Item", "Id", "Swings", "Fired", "Rate"],
            &rows,
        ));
    }
    Ok(lines)
}

/// The gear over a scope: every item held as a swing was made, with the
/// flares seen on it; the items worn over the hunts; and the gauntlets'
/// flares, told by `You feel drained.`.
///
/// # Errors
///
/// The file cannot be read.
pub fn gear(conn: &Connection, who: &Who, scope: &Scope) -> Result<Vec<String>, Error> {
    let Some(hunts) = resolve(conn, who, scope)? else {
        return Ok(vec!["No hunts recorded yet.".to_owned()]);
    };
    let set = hunts.sql_in();
    let mut lines = vec![format!("=== GEAR - {} ===", hunts.label)];
    // Held: each item by id, in either hand, over our swings.
    let mut stmt = conn.prepare(&format!(
        "SELECT item, name, COUNT(*) FROM (
            SELECT a.left_item AS item, (SELECT n.name FROM names n WHERE n.id = a.left_gear) AS name
             FROM attacks a WHERE a.hunt_id {set} AND a.ours = 1 AND a.left_item IS NOT NULL
            UNION ALL
            SELECT a.right_item, (SELECT n.name FROM names n WHERE n.id = a.right_gear)
             FROM attacks a WHERE a.hunt_id {set} AND a.ours = 1 AND a.right_item IS NOT NULL)
         GROUP BY item, name ORDER BY 3 DESC LIMIT 40"
    ))?;
    let held: Vec<(i64, String, i64)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    let mut rows = Vec::new();
    for (id, name, swings) in &held {
        let mut stmt = conn.prepare(&format!(
            "SELECT f.name, COUNT(DISTINCT f.attack_id) FROM flares f JOIN attacks a ON a.id = f.attack_id
             WHERE a.hunt_id {set} AND f.ours = 1 AND f.source IS NULL
               AND (a.left_item = ?1 OR a.right_item = ?1)
               AND (f.weapon IS NULL OR f.weapon = ?2)
             GROUP BY f.name ORDER BY 2 DESC"
        ))?;
        let flares: Vec<String> = stmt
            .query_map(params![id, name], |r| {
                Ok(format!(
                    "{} {}",
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?
                ))
            })?
            .collect::<Result<_, _>>()?;
        rows.push(vec![
            name.clone(),
            id.to_string(),
            swings.to_string(),
            flares.join(", "),
        ]);
    }
    if rows.is_empty() {
        lines.push("No swing has its hands on record yet.".to_owned());
    } else {
        lines.extend(section(
            "Held as a swing was made:",
            &["Item", "Id", "Swings", "Flares seen on it"],
            &rows,
        ));
    }
    // The gauntlets' flares.
    let mut stmt = conn.prepare(&format!(
        "SELECT f.name, COUNT(DISTINCT f.attack_id) FROM flares f JOIN attacks a ON a.id = f.attack_id
         WHERE a.hunt_id {set} AND f.ours = 1 AND f.source = 'gloves' GROUP BY f.name ORDER BY 2 DESC"
    ))?;
    let gloves: Vec<String> = stmt
        .query_map([], |r| {
            Ok(format!(
                "{} {}",
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?
            ))
        })?
        .collect::<Result<_, _>>()?;
    if !gloves.is_empty() {
        lines.push(String::new());
        lines.push(format!(
            "The gauntlets' flares (You feel drained.): {}",
            gloves.join(", ")
        ));
    }
    // Worn over the hunts.
    let mut stmt = conn.prepare(&format!(
        "SELECT n.name, w.exist_id, COUNT(DISTINCT w.hunt_id) FROM hunt_gear w
         JOIN names n ON n.id = w.gear_id
         WHERE w.hunt_id {set} AND w.slot = 'worn' GROUP BY n.name, w.exist_id ORDER BY 3 DESC, n.name"
    ))?;
    let worn: Vec<Vec<String>> = stmt
        .query_map([], |r| {
            Ok(vec![
                r.get::<_, String>(0)?,
                r.get::<_, Option<i64>>(1)?
                    .map_or_else(String::new, |id| id.to_string()),
                r.get::<_, i64>(2)?.to_string(),
            ])
        })?
        .collect::<Result<_, _>>()?;
    if !worn.is_empty() {
        lines.push(String::new());
        lines.extend(section(
            "Worn over the hunts:",
            &["Item", "Id", "Hunts"],
            &worn,
        ));
    }
    Ok(lines)
}

/// The thorns' own numbers: blocks over the attacks that came while the
/// wall was up, beside the one in five the spell says; the lash that
/// poisons over the blocks, beside its one in four; and whom it poisoned.
fn thorns_lines(conn: &Connection, set: &str) -> Result<Vec<String>, Error> {
    let thorns_up = effect_up("Wall of Thorns");
    let (came, blocked): (i64, i64) = conn.query_row(
        &format!(
            "SELECT COUNT(*), COALESCE(SUM(EXISTS (SELECT 1 FROM flares f WHERE f.attack_id = a.id
                AND f.ours = 1 AND f.name = 'wthorns640_block')), 0)
             FROM attacks a WHERE a.hunt_id {set} AND {INBOUND} AND {thorns_up}"
        ),
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let blocks_all: i64 = conn.query_row(
        &format!(
            "SELECT COUNT(DISTINCT f.attack_id) FROM flares f JOIN attacks a ON a.id = f.attack_id
             WHERE a.hunt_id {set} AND {INBOUND} AND f.ours = 1 AND f.name = 'wthorns640_block'"
        ),
        [],
        |r| r.get(0),
    )?;
    let lashes: i64 = conn.query_row(
        &format!(
            "SELECT COUNT(DISTINCT f.attack_id) FROM flares f JOIN attacks a ON a.id = f.attack_id
             WHERE a.hunt_id {set} AND f.ours = 1 AND f.name = 'wall_of_thorns'"
        ),
        [],
        |r| r.get(0),
    )?;
    let mut lines = vec![
        format!(
            "While the wall was up: {} of the attacks at you were blocked (the spell says one in five)",
            fraction(blocked, came)
        ),
        format!(
            "Poisoned: {} of the blocks lashed the attacker (the spell says one in four)",
            fraction(lashes, blocks_all)
        ),
    ];
    let mut stmt = conn.prepare(&format!(
        "SELECT COALESCE(c.name, '(unnamed)'), COUNT(DISTINCT f.attack_id) FROM flares f
         JOIN attacks a ON a.id = f.attack_id LEFT JOIN creatures c ON c.id = f.creature_id
         WHERE a.hunt_id {set} AND f.ours = 1 AND f.name = 'wall_of_thorns'
         GROUP BY 1 ORDER BY 2 DESC LIMIT 12"
    ))?;
    let poisoned: Vec<String> = stmt
        .query_map([], |r| {
            Ok(format!(
                "{} {}",
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?
            ))
        })?
        .collect::<Result<_, _>>()?;
    if !poisoned.is_empty() {
        lines.push(format!("Poisoned, by creature: {}", poisoned.join(", ")));
    }
    Ok(lines)
}

/// What was up over a scope: each effect, in how many of the hunts, for
/// how long against the hunts' length, from the intervals the hunts kept.
///
/// # Errors
///
/// The file cannot be read.
pub fn effects(conn: &Connection, who: &Who, scope: &Scope) -> Result<Vec<String>, Error> {
    let Some(hunts) = resolve(conn, who, scope)? else {
        return Ok(vec!["No hunts recorded yet.".to_owned()]);
    };
    let set = hunts.sql_in();
    let mut lines = vec![format!("=== EFFECTS - {} ===", hunts.label)];
    let total: i64 = conn.query_row(
        &format!(
            "SELECT COALESCE(SUM(COALESCE(h.ended_at, (SELECT MAX(a.occurred_at) FROM attacks a WHERE a.hunt_id = h.id), h.started_at) - h.started_at), 0)
             FROM hunts h WHERE h.id {set}"
        ),
        [],
        |r| r.get(0),
    )?;
    // Each recorded text, by hunt: grouped under the effect's name with its
    // value and time left stripped, since the dialog writes those into it.
    let mut stmt = conn.prepare(&format!(
        "SELECT n.kind, n.name, n.number, e.hunt_id, SUM({UP_FOR}) FROM hunt_effects e JOIN names n ON n.id = e.name_id
         WHERE e.hunt_id {set} GROUP BY n.id, e.hunt_id"
    ))?;
    let mut groups: BTreeMap<(String, String), EffectGroup> = BTreeMap::new();
    for row in stmt.query_map([], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
    })? {
        let (kind, name, number, hunt, up): (String, String, Option<i64>, i64, i64) = row?;
        let g = groups
            .entry((kind, effect_key(&name).to_owned()))
            .or_default();
        g.hunts.insert(hunt);
        g.up += up;
        g.texts.insert(name);
        g.number = g.number.or(number);
    }
    if groups.is_empty() {
        lines.push("Nothing was seen up over these hunts.".to_owned());
        return Ok(lines);
    }
    let mut ordered: Vec<(&(String, String), &EffectGroup)> = groups.iter().collect();
    ordered.sort_by(|a, b| {
        a.0.0
            .cmp(&b.0.0)
            .then_with(|| b.1.up.cmp(&a.1.up))
            .then_with(|| a.0.1.cmp(&b.0.1))
    });
    let rows: Vec<Vec<String>> = ordered
        .iter()
        .map(|((kind, name), g)| {
            // One text keeps its number (a spell's); several show a link
            // to each as it was written.
            let shown = if g.texts.len() > 1 {
                format!(
                    "{name} {}",
                    link(
                        format!("[{} values]", g.texts.len()),
                        format!("cstats effect {name} {}", hunts.words)
                    )
                )
            } else {
                match g.number {
                    Some(n) => format!("{name} ({n})"),
                    None => name.clone(),
                }
            };
            vec![
                kind.clone(),
                shown,
                g.hunts.len().to_string(),
                duration(Some(g.up)),
                if total > 0 {
                    pct(g.up, total)
                } else {
                    String::new()
                },
            ]
        })
        .collect();
    lines.push(format!(
        "Over {} of hunting, {} hunts:",
        duration(Some(total)),
        hunts.ids.len()
    ));
    lines.extend(grid(&["Kind", "Effect", "Hunts", "Up for", "Share"], &rows));
    Ok(lines)
}

/// SQL: how long one `hunt_effects` row `e` was up, to the hunt's end when
/// it never ended.
const UP_FOR: &str = "COALESCE(e.ended_at, (SELECT COALESCE(h.ended_at, (SELECT MAX(a.occurred_at) FROM attacks a WHERE a.hunt_id = h.id), h.started_at) FROM hunts h WHERE h.id = e.hunt_id)) - e.began_at";

/// An effect's rows gathered under one name: the hunts it was seen in, the
/// seconds it was up, and every text the dialog wrote it as.
#[derive(Default)]
struct EffectGroup {
    hunts: HashSet<i64>,
    up: i64,
    texts: BTreeSet<String>,
    number: Option<i64>,
}

/// The effect's name as the dialog writes it, without the value or the
/// time left it writes beside it: `Empowered (+29)` and `Hypothermia (4) 9
/// mins` are `Empowered` and `Hypothermia`.
#[must_use]
pub fn effect_key(text: &str) -> &str {
    let mut key = text.split(" (").next().unwrap_or(text).trim_end();
    // A trailing `9 mins`, `30 secs`, `2 hours`.
    if let Some((head, unit)) = key.rsplit_once(' ')
        && matches!(
            unit,
            "min" | "mins" | "sec" | "secs" | "hour" | "hours" | "minute" | "minutes"
        )
        && let Some((head, number)) = head.rsplit_once(' ')
        && number.parse::<u32>().is_ok()
    {
        key = head.trim_end();
    }
    key
}

/// One effect's recorded values over the hunts: each text the dialog wrote
/// it as (`Empowered (+29)`), how many times it went up, its share of the
/// times, and how long it was up in all.
///
/// # Errors
///
/// The file cannot be read.
pub fn effect(
    conn: &Connection,
    who: &Who,
    name: &str,
    scope: &Scope,
) -> Result<Vec<String>, Error> {
    let Some(hunts) = resolve(conn, who, scope)? else {
        return Ok(vec!["No hunts recorded yet.".to_owned()]);
    };
    let set = hunts.sql_in();
    let wanted = effect_key(name.trim()).to_ascii_lowercase();
    let mut stmt = conn.prepare(&format!(
        "SELECT n.kind, n.name, COUNT(*), COUNT(DISTINCT e.hunt_id), SUM({UP_FOR})
         FROM hunt_effects e JOIN names n ON n.id = e.name_id
         WHERE e.hunt_id {set} GROUP BY n.id"
    ))?;
    let mut rows: Vec<(String, String, i64, i64, i64)> = stmt
        .query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?
        .collect::<Result<Vec<(String, String, i64, i64, i64)>, _>>()?
        .into_iter()
        .filter(|(_, text, _, _, _)| effect_key(text).eq_ignore_ascii_case(&wanted))
        .collect();
    if rows.is_empty() {
        return Ok(vec![format!(
            "No effect named '{name}' over {}.",
            hunts.label
        )]);
    }
    rows.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(&b.1)));
    let times: i64 = rows.iter().map(|r| r.2).sum();
    let shown = effect_key(&rows[0].1).to_owned();
    let mut lines = vec![format!(
        "=== {} - {} ===",
        shown.to_uppercase(),
        hunts.label
    )];
    lines.push(format!(
        "Up {times} times over {} hunts, as the dialog wrote it:",
        hunts.ids.len()
    ));
    let grid_rows: Vec<Vec<String>> = rows
        .iter()
        .map(|(kind, text, times_up, in_hunts, up)| {
            vec![
                kind.clone(),
                text.clone(),
                times_up.to_string(),
                pct(*times_up, times),
                in_hunts.to_string(),
                duration(Some(*up)),
            ]
        })
        .collect();
    lines.extend(grid(
        &["Kind", "As written", "Times", "Share", "Hunts", "Up for"],
        &grid_rows,
    ));
    lines.push(link("[effects]", format!("cstats effects {}", hunts.words)));
    Ok(lines)
}

/// Every recorded effect text over `set`, grouped under the effect's name
/// with its value and time left stripped: the labels, and each name row's
/// group. The kind is said when a buff and a cooldown share a name.
fn effect_labels(
    conn: &Connection,
    set: &str,
) -> Result<(Vec<String>, BTreeMap<i64, usize>), Error> {
    let mut stmt = conn.prepare(&format!(
        "SELECT DISTINCT n.id, n.kind, n.name FROM hunt_effects e JOIN names n ON n.id = e.name_id
         WHERE e.hunt_id {set}"
    ))?;
    let texts: Vec<(i64, String, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    let mut kinds_of: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (_, kind, text) in &texts {
        kinds_of
            .entry(effect_key(text).to_owned())
            .or_default()
            .insert(kind.clone());
    }
    let mut labels: Vec<String> = Vec::new();
    let mut group_of: BTreeMap<i64, usize> = BTreeMap::new();
    for (id, kind, text) in &texts {
        let key = effect_key(text);
        let label = if kinds_of.get(key).is_some_and(|k| k.len() > 1) {
            format!("{key} ({kind})")
        } else {
            key.to_owned()
        };
        let index = labels.iter().position(|l| *l == label).unwrap_or_else(|| {
            labels.push(label);
            labels.len() - 1
        });
        group_of.insert(*id, index);
    }
    Ok((labels, group_of))
}

/// A flare's rate with and without each effect that was up for some of
/// the swings that could carry it and not for the rest: what changes the
/// rate, by the hunts' own intervals. The swings and the intervals are
/// read once and walked in time order, hunt by hunt.
fn while_up_lines(
    conn: &Connection,
    hunts: &Hunts,
    swings: &[Swing],
    first_flight: bool,
) -> Result<Vec<String>, Error> {
    /// Swings an effect must be up for, and down for, to say anything.
    const ENOUGH: i64 = 100;
    let swings: Vec<&Swing> = swings.iter().filter(|s| s.in_base(first_flight)).collect();
    if swings.is_empty() {
        return Ok(Vec::new());
    }
    let set = hunts.sql_in();
    let mut stmt = conn.prepare(&format!(
        "SELECT e.hunt_id, e.name_id, e.began_at, e.ended_at FROM hunt_effects e
         WHERE e.hunt_id {set} ORDER BY e.hunt_id, e.began_at"
    ))?;
    let mut intervals: BTreeMap<i64, Vec<(i64, i64, Option<i64>)>> = BTreeMap::new();
    for row in stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))? {
        let (hunt, name, began, ended): (i64, i64, i64, Option<i64>) = row?;
        intervals
            .entry(hunt)
            .or_default()
            .push((name, began, ended));
    }
    let (labels, group_of) = effect_labels(conn, &set)?;
    // (swings up, fired up) per effect, each swing counted once however
    // many of the effect's intervals cover it.
    let mut up: BTreeMap<usize, (i64, i64)> = BTreeMap::new();
    let total = i64::try_from(swings.len()).unwrap_or(0);
    let fired_all = i64::try_from(swings.iter().filter(|s| s.fired).count()).unwrap_or(0);
    let mut covering: HashSet<usize> = HashSet::new();
    for s in &swings {
        let Some(list) = intervals.get(&s.hunt) else {
            continue;
        };
        covering.clear();
        for (name, began, ended) in list {
            if *began > s.at {
                break;
            }
            if ended.is_none_or(|e| s.at < e)
                && let Some(group) = group_of.get(name)
            {
                covering.insert(*group);
            }
        }
        for group in &covering {
            let e = up.entry(*group).or_insert((0, 0));
            e.0 += 1;
            e.1 += i64::from(s.fired);
        }
    }
    let mut by_name: Vec<(&String, i64, i64)> = up
        .iter()
        .filter_map(|(group, (swings_up, fired_up))| {
            labels.get(*group).map(|n| (n, *swings_up, *fired_up))
        })
        .collect();
    by_name.sort_by(|a, b| a.0.cmp(b.0));
    // An effect up for too few swings, or down for too few, says nothing;
    // the rest by the gap between the two rates, the widest first.
    let mut gaps: Vec<(f64, &String, i64, i64, i64, i64)> = by_name
        .into_iter()
        .filter_map(|(name, swings_up, fired_up)| {
            let swings_down = total - swings_up;
            let fired_down = fired_all - fired_up;
            (swings_up >= ENOUGH && swings_down >= ENOUGH).then(|| {
                #[allow(clippy::cast_precision_loss)]
                let gap = (fired_up as f64 / swings_up as f64
                    - fired_down as f64 / swings_down as f64)
                    .abs();
                (gap, name, swings_up, fired_up, swings_down, fired_down)
            })
        })
        .collect();
    gaps.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let rows: Vec<Vec<String>> = gaps
        .iter()
        .take(10)
        .map(|(_, name, swings_up, fired_up, swings_down, fired_down)| {
            vec![
                (*name).clone(),
                format!("{fired_up}/{swings_up}"),
                pct(*fired_up, *swings_up),
                format!("{fired_down}/{swings_down}"),
                pct(*fired_down, *swings_down),
            ]
        })
        .collect();
    if rows.is_empty() {
        return Ok(vec![format!(
            "  No effect was up for {ENOUGH} swings and down for {ENOUGH} more."
        )]);
    }
    let mut lines = vec![format!(
        "With and without each effect, the ten widest gaps (effects up and down for {ENOUGH} swings each):"
    )];
    lines.extend(grid(
        &[
            "Effect",
            "Up: procs/swings",
            "Rate",
            "Down: procs/swings",
            "Rate",
        ],
        &rows,
    ));
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::effect_key;

    #[test]
    fn an_effect_s_key_is_its_name_without_the_value_or_the_time_left() {
        assert_eq!(effect_key("Empowered (+29)"), "Empowered");
        assert_eq!(effect_key("Hypothermia (4) 9 mins"), "Hypothermia");
        assert_eq!(
            effect_key("Resist Nature - Cold (50%"),
            "Resist Nature - Cold"
        );
        assert_eq!(effect_key("Wall of Thorns"), "Wall of Thorns");
        assert_eq!(effect_key("Sigil of Focus 2 mins"), "Sigil of Focus");
    }
}
