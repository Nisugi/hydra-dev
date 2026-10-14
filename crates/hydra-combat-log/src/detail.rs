//! The feeds and the trees: recent attacks and creatures, one creature's
//! attack tree, one attack's detail, one spawn tree.
//!
//! A creature is named by its `exist` id (the newest instance) or by its
//! noun with an optional index, 1-based from the first seen, negative from
//! the last. Everything is scoped to this character's hunts.

use std::collections::HashSet;
use std::fmt::Write as _;

use hydra_ledger::Who;
use rusqlite::{Connection, OptionalExtension, params};

use crate::report::{Error, Hunts, Scope, clock, duration, grid, link, resolve, section};

/// A hit's crit as `[LEFT ARM R5 PUNCTURE]`.
fn crit_str(location: Option<&str>, rank: Option<i64>, kind: Option<&str>) -> String {
    let Some(location) = location else {
        return String::new();
    };
    let mut parts = vec![location.replace('_', " ").to_uppercase()];
    if let Some(rank) = rank {
        parts.push(format!("R{rank}"));
    }
    if let Some(kind) = kind {
        parts.push(kind.to_uppercase());
    }
    format!("[{}]", parts.join(" "))
}

/// `+520`, `-12`, `?`.
fn sgn(n: Option<i64>) -> String {
    n.map_or_else(|| "?".to_owned(), |n| format!("{n:+}"))
}

/// One roll line, by its grammar.
#[allow(clippy::too_many_arguments)]
pub(crate) fn resolution_line(
    kind: &str,
    att: Option<i64>,
    def: Option<i64>,
    modifier: Option<i64>,
    roll: Option<i64>,
    bonus: Option<i64>,
    penalty: Option<i64>,
    result: Option<i64>,
    total: Option<f64>,
) -> String {
    match kind {
        "as_ds" => format!(
            "AS: {} vs DS: {} with AvD: {} + d100: {} = {}",
            sgn(att),
            sgn(def),
            sgn(modifier),
            sgn(roll),
            sgn(result)
        ),
        "cs_td" => format!(
            "CS: {} - TD: {} + CvA: {} + d100: {} = {}",
            sgn(att),
            sgn(def),
            sgn(modifier),
            sgn(roll),
            sgn(result)
        ),
        "uaf_udf" => format!(
            "UAF: {} vs UDF: {} = {} + MM: {} + d100: {} = {}",
            sgn(att),
            sgn(def),
            total.map_or_else(|| "?".to_owned(), |t| format!("{t}")),
            sgn(modifier),
            sgn(roll),
            sgn(result)
        ),
        "fear" => format!(
            "FS: {} vs FD: {} with FvP: {} + d100: {} = {}",
            sgn(att),
            sgn(def),
            sgn(modifier),
            sgn(roll),
            sgn(result)
        ),
        other => {
            let mut parts = vec![format!("d100: {}", roll.unwrap_or(0))];
            if let Some(b) = bonus {
                parts.push(format!("Bonus: {b:+}"));
            }
            if let Some(p) = penalty {
                parts.push(format!("Penalty: {p:+}"));
            }
            format!(
                "{} result: {} ({})",
                other.to_uppercase(),
                result.unwrap_or(0),
                parts.join(", ")
            )
        }
    }
}

/// The resolution rows of an attack, or of one of its flares, as lines.
fn resolution_lines(
    conn: &Connection,
    attack: i64,
    flare: Option<i64>,
) -> Result<Vec<String>, Error> {
    let mut stmt = conn.prepare_cached(
        "SELECT type, attacker_stat, defender_stat, modifier, roll, bonus, penalty, result, total
         FROM resolutions WHERE attack_id = ?1 AND ((?2 IS NULL AND flare_id IS NULL) OR flare_id = ?2)
         ORDER BY seq",
    )?;
    let rows = stmt.query_map(params![attack, flare], |r| {
        Ok(resolution_line(
            &r.get::<_, String>(0)?,
            r.get(1)?,
            r.get(2)?,
            r.get(3)?,
            r.get(4)?,
            r.get(5)?,
            r.get(6)?,
            r.get(7)?,
            r.get(8)?,
        ))
    })?;
    rows.collect()
}

/// The last `n` own attacks of the latest hunt, newest first.
///
/// # Errors
///
/// The file cannot be read.
pub fn recent_attacks(conn: &Connection, who: &Who, n: usize) -> Result<Vec<String>, Error> {
    let Some(hunts) = resolve(conn, who, &Scope::Latest)? else {
        return Ok(vec!["No hunts recorded yet.".to_owned()]);
    };
    let n = i64::try_from(n.max(1)).unwrap_or(15);
    let mut stmt = conn.prepare(&format!(
        "SELECT a.id, a.name, a.occurred_at, a.outcome, c.name, c.exist_id,
            (SELECT COALESCE(SUM(h.damage), 0) FROM hits h WHERE h.attack_id = a.id),
            (SELECT COUNT(*) FROM flares f WHERE f.attack_id = a.id),
            a.parent_attack_id IS NOT NULL
         FROM attacks a LEFT JOIN creatures c ON c.id = a.creature_id
         WHERE a.hunt_id {} AND a.ours = 1 ORDER BY a.seq DESC LIMIT ?1",
        hunts.sql_in()
    ))?;
    let rows: Vec<Vec<String>> = stmt
        .query_map(params![n], |r| {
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
    if rows.is_empty() {
        return Ok(vec!["No attacks recorded this hunt.".to_owned()]);
    }
    Ok(section(
        &format!(
            "Last {} attacks (newest first; cstats attack #<id> for one, cstats creature <id> for its target)",
            rows.len()
        ),
        &["#", "Attack", "Dmg", "Outcome", "Flares", "Target", "When"],
        &rows,
    ))
}

/// The last `n` creatures of the latest hunt, newest first.
///
/// # Errors
///
/// The file cannot be read.
pub fn recent_creatures(conn: &Connection, who: &Who, n: usize) -> Result<Vec<String>, Error> {
    let Some(hunts) = resolve(conn, who, &Scope::Latest)? else {
        return Ok(vec!["No hunts recorded yet.".to_owned()]);
    };
    let n = i64::try_from(n.max(1)).unwrap_or(15);
    let mut stmt = conn.prepare(&format!(
        "SELECT c.exist_id, c.name, c.killed_at, c.first_seen, c.last_seen,
            (SELECT COUNT(*) FROM attacks a WHERE a.creature_id = c.id AND a.ours = 1),
            (SELECT COALESCE(SUM(h.damage), 0) FROM hits h JOIN attacks a ON a.id = h.attack_id
              WHERE h.creature_id = c.id AND (a.ours = 1 OR EXISTS (SELECT 1 FROM flares f WHERE f.id = h.flare_id AND f.ours = 1)))
         FROM creatures c WHERE c.hunt_id {} AND c.exist_id IS NOT NULL
         ORDER BY c.last_seen DESC LIMIT ?1",
        hunts.sql_in()
    ))?;
    let rows: Vec<Vec<String>> = stmt
        .query_map(params![n], |r| {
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
    if rows.is_empty() {
        return Ok(vec!["No creatures recorded this hunt.".to_owned()]);
    }
    Ok(section(
        &format!(
            "Last {} creatures (newest first; cstats creature <id> for its tree)",
            rows.len()
        ),
        &[
            "ID", "Creature", "Status", "Attacks", "Damage", "Duration", "Last",
        ],
        &rows,
    ))
}

/// A creature row resolved: its row id, `exist` id, name and noun.
pub(crate) struct Found {
    pub id: i64,
    pub exist: Option<i64>,
    pub name: String,
    pub noun: String,
}

/// Which creature `arg` names: an `exist` id (newest instance), or a noun
/// with `idx`. `Err` is what to say instead.
pub(crate) fn find_creature(
    conn: &Connection,
    all: &Hunts,
    arg: &str,
    idx: Option<i64>,
) -> Result<Result<Found, Vec<String>>, Error> {
    let set = all.sql_in();
    let found = |r: &rusqlite::Row<'_>| {
        Ok(Found {
            id: r.get(0)?,
            exist: r.get(1)?,
            name: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
            noun: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
        })
    };
    let number = arg.trim_start_matches('#').parse::<i64>().ok();
    if let (Some(exist), None) = (number, idx) {
        let row = conn
            .query_row(
                &format!(
                    "SELECT id, exist_id, name, noun FROM creatures
                     WHERE hunt_id {set} AND exist_id = ?1 ORDER BY first_seen DESC LIMIT 1"
                ),
                params![exist],
                found,
            )
            .optional()?;
        return Ok(row.ok_or_else(|| vec![format!("No creature with id {arg}.")]));
    }
    let noun: Option<String> = conn
        .query_row(
            &format!(
                "SELECT noun FROM creatures WHERE hunt_id {set} AND upper(noun) = upper(?1) LIMIT 1"
            ),
            params![arg],
            |r| r.get(0),
        )
        .optional()?;
    let Some(noun) = noun else {
        let mut stmt = conn.prepare(&format!(
            "SELECT DISTINCT noun FROM creatures WHERE hunt_id {set} AND noun IS NOT NULL ORDER BY noun"
        ))?;
        let nouns: Vec<String> = stmt
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        let mut lines = vec![format!("Unknown creature '{arg}'. The nouns recorded:")];
        for chunk in nouns.chunks(6) {
            let clicks: Vec<String> = chunk
                .iter()
                .map(|n| link(format!("[{n}]"), format!("cstats creature {n}")))
                .collect();
            lines.push(format!("  {}", clicks.join("  ")));
        }
        return Ok(Err(lines));
    };
    let mut stmt = conn.prepare(&format!(
        "SELECT id FROM creatures WHERE hunt_id {set} AND noun = ?1 ORDER BY first_seen"
    ))?;
    let ids: Vec<i64> = stmt
        .query_map(params![noun], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let i = idx.unwrap_or(-1);
    let len = i64::try_from(ids.len()).unwrap_or(0);
    let zero = if i > 0 { i - 1 } else { len + i };
    if zero < 0 || zero >= len {
        return Ok(Err(vec![format!(
            "Index {i} is out of range for {noun} ({len} seen)."
        )]));
    }
    let id = ids[usize::try_from(zero).unwrap_or(0)];
    let row = conn.query_row(
        "SELECT id, exist_id, name, noun FROM creatures WHERE id = ?1",
        params![id],
        found,
    )?;
    Ok(Ok(row))
}

/// The statuses an attack put on a creature: `stunned(5), prone`. `flare`
/// picks the ones that rode that flare; `None`, the swing's own.
fn attack_statuses(
    conn: &Connection,
    attack: i64,
    creature: Option<i64>,
    flare: Option<i64>,
) -> Result<String, Error> {
    let mut stmt = conn.prepare_cached(
        "SELECT kind, status, value FROM statuses
         WHERE attack_id = ?1 AND (?2 IS NULL OR creature_id = ?2) AND action IS NOT 'remove'
           AND ((?3 IS NULL AND flare_id IS NULL) OR flare_id = ?3)
         ORDER BY id",
    )?;
    let rows: Vec<(String, Option<String>, Option<i64>)> = stmt
        .query_map(params![attack, creature, flare], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?
        .collect::<Result<_, _>>()?;
    let mut seen: Vec<String> = Vec::new();
    for (kind, status, value) in rows {
        let Some(status) = status.filter(|s| !s.is_empty()) else {
            continue;
        };
        let said = match (kind.as_str(), value) {
            ("stun", Some(rounds)) => format!("stunned({rounds})"),
            _ => status.clone(),
        };
        if seen.iter().any(|s| s.starts_with(&status)) {
            continue;
        }
        seen.push(said);
    }
    Ok(seen.join(", "))
}

/// The hits of an attack (or one of its flares) on a creature:
/// `(damage, location, crit rank, crit type, fatal)`.
type HitRow = (i64, Option<String>, Option<i64>, Option<String>, bool);

fn hits_of(
    conn: &Connection,
    attack: i64,
    flare: Option<i64>,
    creature: Option<i64>,
) -> Result<Vec<HitRow>, Error> {
    let mut stmt = conn.prepare_cached(
        "SELECT damage, location, crit_rank, crit_type, fatal FROM hits
         WHERE attack_id = ?1 AND ((?2 IS NULL AND flare_id IS NULL) OR flare_id = ?2)
           AND (?3 IS NULL OR creature_id = ?3) ORDER BY seq",
    )?;
    let rows = stmt.query_map(params![attack, flare, creature], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
    })?;
    rows.collect()
}

/// Rows for one attack, its flares, and the attacks those flares spawned,
/// in the tree grid: `Attack | DMG | STATUS | CRIT | FATAL? [| TARGET]`.
/// `only` limits the children rendered; `seen` collects every attack
/// rendered.
#[allow(clippy::too_many_arguments)]
// One attack, its flares and the swings they spawned, in one walk.
#[allow(clippy::too_many_lines)]
fn attack_rows(
    conn: &Connection,
    attack: i64,
    indent: usize,
    creature: Option<i64>,
    only: Option<&HashSet<i64>>,
    seen: &mut HashSet<i64>,
    with_target: bool,
    rows: &mut Vec<Vec<String>>,
) -> Result<(), Error> {
    seen.insert(attack);
    let Some((name, outcome, target_creature, unbound)) = conn
        .query_row(
            "SELECT name, outcome, creature_id, parent_attack_id IS NULL AND parent IS NOT NULL
             FROM attacks WHERE id = ?1",
            params![attack],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, Option<i64>>(2)?,
                    r.get::<_, bool>(3)?,
                ))
            },
        )
        .optional()?
    else {
        return Ok(());
    };
    let pad = " ".repeat(indent);
    let mut label = format!("{pad}{}", link(&name, format!("cstats attack #{attack}")));
    if unbound {
        label.push_str(" (echo)");
    }
    let status = attack_statuses(conn, attack, creature, None)?;
    let target = if with_target {
        target_creature
            .map(|id| creature_name(conn, id))
            .transpose()?
            .unwrap_or_default()
    } else {
        String::new()
    };
    let row = |cells: Vec<String>, first: bool| {
        if with_target {
            let mut cells = cells;
            cells.push(if first { target.clone() } else { String::new() });
            cells
        } else {
            cells
        }
    };
    let hits = hits_of(conn, attack, None, creature)?;
    if hits.is_empty() {
        if let (Some(cid), Some(tcid)) = (creature, target_creature)
            && tcid != cid
        {
            let (exist, name) = creature_exist_name(conn, tcid)?;
            let exist = exist.unwrap_or(0);
            let _ = write!(
                label,
                " -> {}",
                link(
                    format!("{name} #{exist}"),
                    format!("cstats creature {exist}")
                )
            );
        }
        rows.push(row(
            vec![
                label,
                String::new(),
                status,
                outcome.unwrap_or_default().to_uppercase(),
                String::new(),
            ],
            true,
        ));
    } else {
        for (i, (dmg, loc, rank, kind, fatal)) in hits.iter().enumerate() {
            rows.push(row(
                vec![
                    if i == 0 { label.clone() } else { String::new() },
                    dmg.to_string(),
                    if i == 0 {
                        status.clone()
                    } else {
                        String::new()
                    },
                    crit_str(loc.as_deref(), *rank, kind.as_deref()),
                    if *fatal { "Y" } else { "" }.to_owned(),
                ],
                i == 0,
            ));
        }
    }
    let mut stmt = conn.prepare_cached(
        "SELECT id, parent FROM attacks WHERE parent_attack_id = ?1 ORDER BY seq",
    )?;
    let mut children: Vec<(i64, Option<String>)> = stmt
        .query_map(params![attack], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    if let Some(only) = only {
        children.retain(|(id, _)| only.contains(id));
    }
    let mut stmt = conn.prepare_cached(
        "SELECT f.id, f.name, f.outcome, f.creature_id, c.exist_id, c.name
         FROM flares f LEFT JOIN creatures c ON c.id = f.creature_id
         WHERE f.attack_id = ?1 ORDER BY f.seq",
    )?;
    let flares: Vec<FlareRow> = stmt
        .query_map(params![attack], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })?
        .collect::<Result<_, _>>()?;
    for (fid, fname, foutcome, fcid, feid, fcname) in flares {
        let fhits = hits_of(conn, attack, Some(fid), creature)?;
        let flabel = format!("{pad}  {}", link(&fname, format!("cstats flare {fname}")));
        let fstatus = attack_statuses(conn, attack, creature, Some(fid))?;
        if fhits.is_empty() {
            let other = match (creature, fcid) {
                (Some(cid), Some(f)) if f != cid => format!(
                    " -> {}",
                    link(
                        format!("{} #{}", fcname.unwrap_or_default(), feid.unwrap_or(0)),
                        format!("cstats creature {}", feid.unwrap_or(0))
                    )
                ),
                _ => String::new(),
            };
            rows.push(row(
                vec![
                    format!("{flabel}{other}"),
                    String::new(),
                    fstatus,
                    foutcome.unwrap_or_default().to_uppercase(),
                    String::new(),
                ],
                false,
            ));
        } else {
            for (i, (dmg, loc, rank, kind, fatal)) in fhits.iter().enumerate() {
                rows.push(row(
                    vec![
                        if i == 0 {
                            flabel.clone()
                        } else {
                            String::new()
                        },
                        dmg.to_string(),
                        if i == 0 {
                            fstatus.clone()
                        } else {
                            String::new()
                        },
                        crit_str(loc.as_deref(), *rank, kind.as_deref()),
                        if *fatal { "Y" } else { "" }.to_owned(),
                    ],
                    false,
                ));
            }
        }
        // The attack this flare spawned (a mirror image's echo).
        if let Some(pos) = children
            .iter()
            .position(|(_, p)| p.as_deref() == Some(fname.as_str()))
        {
            let (child, _) = children.remove(pos);
            attack_rows(
                conn,
                child,
                indent + 4,
                creature,
                only,
                seen,
                with_target,
                rows,
            )?;
        }
    }
    for (child, _) in children {
        attack_rows(
            conn,
            child,
            indent + 4,
            creature,
            only,
            seen,
            with_target,
            rows,
        )?;
    }
    Ok(())
}

fn creature_name(conn: &Connection, id: i64) -> Result<String, Error> {
    Ok(conn
        .query_row(
            "SELECT name FROM creatures WHERE id = ?1",
            params![id],
            |r| r.get::<_, Option<String>>(0),
        )
        .optional()?
        .flatten()
        .unwrap_or_default())
}

fn creature_exist_name(conn: &Connection, id: i64) -> Result<(Option<i64>, String), Error> {
    Ok(conn
        .query_row(
            "SELECT exist_id, name FROM creatures WHERE id = ?1",
            params![id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                ))
            },
        )
        .optional()?
        .unwrap_or((None, String::new())))
}

/// Crit counts by body region, drawn on a small figure: each region shows
/// the worst wound left on it once struck.
fn wound_map(conn: &Connection, creature: i64) -> Result<Vec<String>, Error> {
    let mut stmt = conn.prepare_cached(
        "SELECT body_part, MAX(COALESCE(wound_rank, 0)) FROM hits
         WHERE creature_id = ?1 AND body_part IS NOT NULL GROUP BY body_part",
    )?;
    let worst: Vec<(String, i64)> = stmt
        .query_map(params![creature], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    if worst.is_empty() {
        return Ok(Vec::new());
    }
    let rank = |keys: &[&str]| -> Option<i64> {
        worst
            .iter()
            .filter(|(k, _)| keys.contains(&k.as_str()))
            .map(|(_, r)| *r)
            .max()
    };
    let g =
        |key: &str, glyph: &str| rank(&[key]).map_or_else(|| glyph.to_owned(), |r| r.to_string());
    let side = |label: &str, keys: &[&str]| {
        rank(keys).map_or_else(String::new, |r| format!("{label} {r}"))
    };
    Ok(vec![
        String::new(),
        "Wounds:".to_owned(),
        format!(
            "    {}   {}      {}",
            g("leftEye", "e"),
            g("rightEye", "e"),
            side("nk", &["neck"])
        ),
        format!(
            "      {}        {}",
            g("head", "o"),
            side("arms", &["leftArm", "rightArm"])
        ),
        format!(
            "     /{}\\       {}",
            g("chest", "|"),
            side("bk", &["back"])
        ),
        format!(
            "    {} {} {}      {}",
            g("leftHand", "o"),
            g("abdomen", "|"),
            g("rightHand", "o"),
            side("legs", &["leftLeg", "rightLeg"])
        ),
        format!(
            "     / \\       {}",
            side("feet", &["leftFoot", "rightFoot"])
        )
        .trim_end()
        .to_owned(),
        format!("    {}   {}", g("leftFoot", "o"), g("rightFoot", "o"))
            .trim_end()
            .to_owned(),
    ])
}

/// A creature's attack tree: every spawn tree that touched it. No `arg`:
/// the top twenty by damage. `full` draws the whole tree; otherwise one
/// line per sequence, `all` of them rather than the first and last three.
///
/// # Errors
///
/// The file cannot be read.
// The header, the wounds and the trees, in order.
#[allow(clippy::too_many_lines)]
pub fn creature(
    conn: &Connection,
    who: &Who,
    arg: Option<&str>,
    idx: Option<i64>,
    full: bool,
    all_rows: bool,
) -> Result<Vec<String>, Error> {
    let Some(all) = resolve(conn, who, &Scope::All)? else {
        return Ok(vec!["No hunts recorded yet.".to_owned()]);
    };
    let set = all.sql_in();
    let Some(arg) = arg.map(str::trim).filter(|a| !a.is_empty()) else {
        let mut stmt = conn.prepare(&format!(
            "SELECT c.exist_id, c.name,
                COALESCE((SELECT SUM(h.damage) FROM hits h JOIN attacks a ON a.id = h.attack_id
                          WHERE h.creature_id = c.id AND (a.ours = 1 OR EXISTS (SELECT 1 FROM flares f WHERE f.id = h.flare_id AND f.ours = 1))), 0) AS dmg,
                c.killed_at IS NOT NULL
             FROM creatures c WHERE c.hunt_id {set} AND c.exist_id IS NOT NULL
             ORDER BY dmg DESC LIMIT 20"
        ))?;
        let rows: Vec<Vec<String>> = stmt
            .query_map([], |r| {
                let exist: i64 = r.get(0)?;
                Ok(vec![
                    link(format!("#{exist}"), format!("cstats creature {exist}")),
                    r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    r.get::<_, i64>(2)?.to_string(),
                    if r.get::<_, bool>(3)? {
                        "DEAD"
                    } else {
                        "ALIVE"
                    }
                    .to_owned(),
                ])
            })?
            .collect::<Result<_, _>>()?;
        if rows.is_empty() {
            return Ok(vec!["No creatures recorded yet.".to_owned()]);
        }
        return Ok(section(
            "cstats creature <id>|<noun>: the top 20 by damage",
            &["ID", "Creature", "Damage", "Status"],
            &rows,
        ));
    };
    let found = match find_creature(conn, &all, arg, idx)? {
        Ok(found) => found,
        Err(said) => return Ok(said),
    };
    let cid = found.id;
    let (first, last, killed, slayer, hunt): CreatureSpan =
        conn.query_row(
            "SELECT first_seen, last_seen, killed_at, killed_by_attack_id, hunt_id FROM creatures WHERE id = ?1",
            params![cid],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )?;
    let (dmg, nhits): (i64, i64) = conn.query_row(
        "SELECT COALESCE(SUM(h.damage), 0), COUNT(*) FROM hits h JOIN attacks a ON a.id = h.attack_id
         WHERE h.creature_id = ?1 AND (a.ours = 1 OR EXISTS (SELECT 1 FROM flares f WHERE f.id = h.flare_id AND f.ours = 1))",
        params![cid],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let killer_name: Option<String> = match slayer {
        Some(k) => conn
            .query_row("SELECT name FROM attacks WHERE id = ?1", params![k], |r| {
                r.get(0)
            })
            .optional()?,
        None => None,
    };
    let mut lines = vec![
        format!(" Name: {}", found.name),
        format!(
            " Noun: {:<18} ID: {}   Session: {}",
            found.noun,
            found
                .exist
                .map_or_else(|| "?".to_owned(), |e| e.to_string()),
            link(hunt.to_string(), format!("cstats {hunt}"))
        ),
        format!(
            "First: {:<18} Last: {}   Duration: {}",
            first.map_or_else(String::new, clock),
            last.map_or_else(String::new, clock),
            duration(first.zip(last).map(|(f, l)| l - f))
        ),
        format!(
            "  DMG: {dmg:<18} Hits: {nhits:<6} Alive: {}",
            match killed {
                Some(at) => format!(
                    "False ({}{})",
                    clock(at),
                    match (slayer, killer_name) {
                        (Some(k), Some(name)) => format!(", by {name} #{k}"),
                        _ => String::new(),
                    }
                ),
                None => "True".to_owned(),
            }
        ),
    ];
    lines.extend(wound_map(conn, cid)?);
    // Every attack that hit or targeted this creature, by spawn tree.
    let mut stmt = conn.prepare(
        "SELECT DISTINCT a.id, COALESCE(a.root_attack_id, a.id) AS root, a.seq
         FROM attacks a
         WHERE (a.creature_id = ?1 AND a.ours = 1)
            OR EXISTS (SELECT 1 FROM hits h WHERE h.attack_id = a.id AND h.creature_id = ?1
                       AND (a.ours = 1 OR EXISTS (SELECT 1 FROM flares f WHERE f.id = h.flare_id AND f.ours = 1)))
         ORDER BY a.seq",
    )?;
    let touched: Vec<(i64, i64)> = stmt
        .query_map(params![cid], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    if touched.is_empty() {
        lines.push(String::new());
        lines.push("  (no attacks recorded)".to_owned());
        return Ok(lines);
    }
    let mut roots: Vec<(i64, Vec<i64>)> = Vec::new();
    for (id, root) in &touched {
        match roots.iter_mut().find(|(r, _)| r == root) {
            Some((_, members)) => members.push(*id),
            None => roots.push((*root, vec![*id])),
        }
    }
    if !full {
        return compact_creature(conn, &found, first, &roots, lines, all_rows, hunt);
    }
    let mut rows: Vec<Vec<String>> = Vec::new();
    for (gi, (root, members)) in roots.iter().enumerate() {
        if gi > 0 {
            rows.push(vec![String::new(); 5]);
        }
        let only: HashSet<i64> = members.iter().copied().collect();
        let mut seen = HashSet::new();
        if only.contains(root) {
            attack_rows(
                conn,
                *root,
                0,
                Some(cid),
                Some(&only),
                &mut seen,
                false,
                &mut rows,
            )?;
        } else {
            let (rname, rtarget): (String, Option<String>) = conn.query_row(
                "SELECT a.name, c.name FROM attacks a LEFT JOIN creatures c ON c.id = a.creature_id WHERE a.id = ?1",
                params![root],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            rows.push(vec![
                format!(
                    "{} (root, on {})",
                    link(&rname, format!("cstats attack #{root}")),
                    rtarget.unwrap_or_else(|| "no target".to_owned())
                ),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ]);
            seen.insert(*root);
        }
        for id in members {
            if !seen.contains(id) {
                attack_rows(
                    conn,
                    *id,
                    4,
                    Some(cid),
                    Some(&only),
                    &mut seen,
                    false,
                    &mut rows,
                )?;
            }
        }
    }
    lines.push(String::new());
    lines.extend(grid(&["Attack", "DMG", "STATUS", "CRIT", "FATAL?"], &rows));
    Ok(lines)
}

/// One line per sequence: when, the root, direct and flare damage, and the
/// statuses landed.
fn compact_creature(
    conn: &Connection,
    found: &Found,
    first: Option<i64>,
    roots: &[(i64, Vec<i64>)],
    mut lines: Vec<String>,
    all_rows: bool,
    hunt: i64,
) -> Result<Vec<String>, Error> {
    let cid = found.id;
    let mut rows: Vec<Vec<String>> = Vec::new();
    for (root, members) in roots {
        let marks = members
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let (name, at): (String, i64) = conn.query_row(
            "SELECT name, occurred_at FROM attacks WHERE id = ?1",
            params![root],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let mut stmt = conn.prepare(&format!(
            "SELECT flare_id, damage, fatal, location FROM hits WHERE creature_id = ?1 AND attack_id IN ({marks})"
        ))?;
        let hits: Vec<(Option<i64>, i64, bool, Option<String>)> = stmt
            .query_map(params![cid], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })?
            .collect::<Result<_, _>>()?;
        let mut stmt = conn.prepare(&format!(
            "SELECT DISTINCT status FROM statuses WHERE creature_id = ?1 AND attack_id IN ({marks})
             AND action = 'add' AND status IS NOT NULL"
        ))?;
        let mut statuses: Vec<String> = stmt
            .query_map(params![cid], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        if let Some((_, _, _, loc)) = hits.iter().find(|h| h.2) {
            statuses.push(format!(
                "Fatal: {}",
                loc.as_deref().unwrap_or("crit").replace('_', " ")
            ));
        }
        #[allow(clippy::cast_precision_loss)]
        let offset = (at - first.unwrap_or(at)) as f64;
        rows.push(vec![
            format!("+{offset:.1}s"),
            link(&name, format!("cstats tree {root}")),
            hits.iter()
                .filter(|h| h.0.is_none())
                .map(|h| h.1)
                .sum::<i64>()
                .to_string(),
            hits.iter()
                .filter(|h| h.0.is_some())
                .map(|h| h.1)
                .sum::<i64>()
                .to_string(),
            statuses.join(", "),
        ]);
    }
    let other: i64 = conn.query_row(
        "SELECT COALESCE(SUM(h.damage), 0) FROM hits h JOIN attacks a ON a.id = h.attack_id
         WHERE h.creature_id = ?1 AND NOT (a.ours = 1 OR EXISTS (SELECT 1 FROM flares f WHERE f.id = h.flare_id AND f.ours = 1))",
        params![cid],
        |r| r.get(0),
    )?;
    if other > 0 {
        lines.push(format!("Other recorded damage: {other}"));
    }
    let reference = found
        .exist
        .map_or_else(|| found.noun.clone(), |e| e.to_string());
    if !all_rows && rows.len() > 10 {
        let count = rows.len();
        let tail: Vec<_> = rows[count - 3..].to_vec();
        rows.truncate(3);
        rows.push(vec![
            "...".to_owned(),
            format!("{} sequences omitted", count - 6),
            String::new(),
            String::new(),
            String::new(),
        ]);
        rows.extend(tail);
    }
    lines.push("Sequences (direct includes spawned attacks; flare damage is separate):".to_owned());
    lines.extend(grid(
        &["Time", "Sequence", "Direct", "Flares", "Result"],
        &rows,
    ));
    lines.push(format!(
        "{}  {}  {}",
        link("[show all]", format!("cstats creature {reference} all")),
        link("[full tree]", format!("cstats creature full {reference}")),
        link("[session]", format!("cstats {hunt}"))
    ));
    Ok(lines)
}

/// The attack names recorded, for a pick.
fn attack_names(
    conn: &Connection,
    all: &Hunts,
    prefix: Option<&str>,
) -> Result<Vec<String>, Error> {
    let mut stmt = conn.prepare(&format!(
        "SELECT DISTINCT name FROM attacks WHERE hunt_id {} AND ours = 1 ORDER BY name",
        all.sql_in()
    ))?;
    let names: Vec<String> = stmt
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut lines = vec![format!(
        "{}Attacks recorded (cstats attack <name> for one):",
        prefix.map_or_else(String::new, |p| format!("{p} "))
    )];
    for chunk in names.chunks(6) {
        let clicks: Vec<String> = chunk
            .iter()
            .map(|n| link(format!("[{n}]"), format!("cstats attack {n}")))
            .collect();
        lines.push(format!("  {}", clicks.join("  ")));
    }
    Ok(lines)
}

/// The `idx`-th instance of the attack `name` (the latest by default), or
/// the names recorded when `name` is none.
///
/// # Errors
///
/// The file cannot be read.
pub fn attack_by_name(
    conn: &Connection,
    who: &Who,
    name: Option<&str>,
    idx: Option<i64>,
) -> Result<Vec<String>, Error> {
    let Some(all) = resolve(conn, who, &Scope::All)? else {
        return Ok(vec!["No hunts recorded yet.".to_owned()]);
    };
    let Some(name) = name else {
        return attack_names(conn, &all, None);
    };
    let set = all.sql_in();
    let real: Option<String> = conn
        .query_row(
            &format!(
                "SELECT name FROM attacks WHERE hunt_id {set} AND upper(name) = upper(?1) LIMIT 1"
            ),
            params![name],
            |r| r.get(0),
        )
        .optional()?;
    let Some(real) = real else {
        return attack_names(conn, &all, Some(&format!("Unknown attack '{name}'.")));
    };
    let mut stmt = conn.prepare(&format!(
        "SELECT id FROM attacks WHERE hunt_id {set} AND name = ?1 AND ours = 1 ORDER BY id"
    ))?;
    let ids: Vec<i64> = stmt
        .query_map(params![real], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    if ids.is_empty() {
        return Ok(vec![format!("No recorded {real}.")]);
    }
    let i = idx.unwrap_or(-1);
    let len = i64::try_from(ids.len()).unwrap_or(0);
    let zero = if i > 0 { i - 1 } else { len + i };
    if zero < 0 || zero >= len {
        return Ok(vec![format!("Index {i} is out of range ({len} {real}).")]);
    }
    let at = usize::try_from(zero).unwrap_or(0);
    attack_detail(conn, ids[at], Some(&format!("{}/{len}", at + 1)))
}

/// One attack: type, outcome, sequence, target, its rolls, damage
/// components, statuses, flares, and its spawn tree.
///
/// # Errors
///
/// The file cannot be read.
#[allow(clippy::too_many_lines)]
pub fn attack_detail(
    conn: &Connection,
    attack: i64,
    ordinal: Option<&str>,
) -> Result<Vec<String>, Error> {
    let row = conn
        .query_row(
            "SELECT a.name, a.outcome, a.outcomes_all, a.seq, a.occurred_at, a.hunt_id, a.creature_id,
                c.name, c.exist_id, a.root_attack_id, a.parent_attack_id, a.parent, a.parent_weapon,
                a.parent_confidence, a.via, a.target_kind, a.attacker, a.weapon, a.aimed, a.ambush,
                a.inbound, a.foreign_caster, a.unowned, a.orphan
             FROM attacks a LEFT JOIN creatures c ON c.id = a.creature_id WHERE a.id = ?1",
            params![attack],
            |r| {
                Ok(AttackRow {
                    name: r.get(0)?,
                    outcome: r.get(1)?,
                    outcomes_all: r.get(2)?,
                    seq: r.get(3)?,
                    at: r.get(4)?,
                    hunt: r.get(5)?,
                    creature: r.get(6)?,
                    creature_name: r.get(7)?,
                    exist: r.get(8)?,
                    root: r.get(9)?,
                    parent_id: r.get(10)?,
                    parent: r.get(11)?,
                    parent_weapon: r.get(12)?,
                    parent_confidence: r.get(13)?,
                    via: r.get(14)?,
                    target_kind: r.get(15)?,
                    attacker: r.get(16)?,
                    weapon: r.get(17)?,
                    aimed: r.get(18)?,
                    ambush: r.get(19)?,
                    inbound: r.get(20)?,
                    foreign: r.get(21)?,
                    unowned: r.get(22)?,
                    orphan: r.get(23)?,
                })
            },
        )
        .optional()?;
    let Some(a) = row else {
        return Ok(vec![format!("No attack #{attack}.")]);
    };
    let mut flags = Vec::new();
    for (on, word) in [
        (a.inbound, "INBOUND"),
        (a.foreign, "FOREIGN CASTER"),
        (a.unowned, "UNOWNED"),
        (a.orphan, "ORPHAN"),
        (a.aimed, "AIMED"),
        (a.ambush, "AMBUSH"),
    ] {
        if on {
            flags.push(word);
        }
    }
    let mut lines = vec![
        format!(
            "=== ATTACK REPORT #{attack} ==={}",
            ordinal.map_or_else(String::new, |o| format!("  ({} {o})", a.name))
        ),
        format!(
            "Type: {}{}{}",
            a.name.to_uppercase(),
            a.via
                .as_deref()
                .map_or_else(String::new, |v| format!(" (via {v})")),
            a.weapon
                .as_deref()
                .map_or_else(String::new, |w| format!("  Weapon: {w}"))
        ),
        format!(
            "Outcome: {}",
            a.outcomes_all
                .clone()
                .or(a.outcome.clone())
                .unwrap_or_else(|| "HIT".to_owned())
                .to_uppercase()
        ),
        format!(
            "Sequence: {}   Session: {}",
            a.seq,
            link(a.hunt.to_string(), format!("cstats {}", a.hunt))
        ),
        format!("Occurred: {}", crate::report::stamp(a.at)),
        format!(
            "Target: {}",
            match (a.creature, a.exist, &a.creature_name, &a.attacker) {
                (Some(_), Some(exist), Some(name), _) => {
                    format!(
                        "{} (#{exist})",
                        link(name, format!("cstats creature {exist}"))
                    )
                }
                (Some(_), None, Some(name), _) => format!("{name} (#?)"),
                (None, _, _, Some(attacker)) => format!("{} (attacker: {attacker})", a.target_kind),
                _ => a.target_kind.clone(),
            }
        ),
    ];
    if let (Some(attacker), Some(_)) = (&a.attacker, a.creature) {
        lines.push(format!("Attacker: {attacker}"));
    }
    if !flags.is_empty() {
        lines.push(format!("Flags: {}", flags.join(", ")));
    }
    let rolls = resolution_lines(conn, attack, None)?;
    lines.push(String::new());
    if rolls.is_empty() {
        lines.push("RESOLUTION: NONE".to_owned());
    } else {
        lines.push("RESOLUTION:".to_owned());
        lines.extend(rolls.into_iter().map(|r| format!("  {r}")));
    }
    let mut stmt = conn.prepare_cached(
        "SELECT damage, location, crit_rank, crit_type, wound_rank, fatal, amputated,
            secondary_location, secondary_rank
         FROM hits WHERE attack_id = ?1 AND flare_id IS NULL ORDER BY seq",
    )?;
    let hits: Vec<HitDetail> = stmt
        .query_map(params![attack], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
                r.get(8)?,
            ))
        })?
        .collect::<Result<_, _>>()?;
    lines.push(String::new());
    lines.push(format!("DAMAGE COMPONENTS ({}):", hits.len()));
    for (i, (dmg, loc, rank, kind, wrank, fatal, amp, sloc, srank)) in hits.iter().enumerate() {
        lines.push(format!(
            "  [{}] Damage: {dmg}{}",
            i + 1,
            if *fatal { " [FATAL]" } else { "" }
        ));
        if let Some(loc) = loc {
            lines.push(format!(
                "      Crit: {}{}{}",
                crit_str(Some(loc), *rank, kind.as_deref()),
                wrank.map_or_else(String::new, |w| format!(" (wound {w})")),
                if *amp { " AMPUTATED" } else { "" }
            ));
        }
        if let Some(sloc) = sloc {
            lines.push(format!(
                "      Secondary: {} R{}",
                sloc.replace('_', " ").to_uppercase(),
                srank.unwrap_or(0)
            ));
        }
    }
    let mut stmt = conn.prepare_cached(
        "SELECT s.kind, s.status, s.action, s.value, s.subject, s.source, f.name, s.spell_name, s.cause
         FROM statuses s LEFT JOIN flares f ON f.id = s.flare_id WHERE s.attack_id = ?1 ORDER BY s.id",
    )?;
    let statuses: Vec<Vec<Option<String>>> = stmt
        .query_map(params![attack], |r| {
            Ok(vec![
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get::<_, Option<i64>>(3)?.map(|v| v.to_string()),
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
                r.get(8)?,
            ])
        })?
        .collect::<Result<_, _>>()?;
    lines.push(String::new());
    if statuses.is_empty() {
        lines.push("STATUS EFFECTS: NONE".to_owned());
    } else {
        lines.push(format!("STATUS EFFECTS ({}):", statuses.len()));
        for s in &statuses {
            let get = |i: usize| s.get(i).cloned().flatten().unwrap_or_default();
            let desc = match get(0).as_str() {
                "stun" => format!("stunned {} rounds", get(3)),
                "spell_loss" => format!(
                    "lost {}{}",
                    s.get(7)
                        .cloned()
                        .flatten()
                        .unwrap_or_else(|| "a spell".to_owned()),
                    s.get(8)
                        .cloned()
                        .flatten()
                        .map_or_else(String::new, |c| format!(" ({c})"))
                ),
                _ => format!(
                    "{}{} {}",
                    get(1),
                    s.get(3)
                        .cloned()
                        .flatten()
                        .map_or_else(String::new, |v| format!(" {v}")),
                    get(2)
                ),
            };
            let tag = match (s.get(6).cloned().flatten(), get(5).as_str()) {
                (Some(flare), _) => format!("  (via {flare})"),
                (None, "window") => "  (window)".to_owned(),
                _ => String::new(),
            };
            lines.push(format!("  {desc:<28} {}{tag}", get(4)));
        }
    }
    let mut stmt = conn.prepare_cached(
        "SELECT f.id, f.name, f.damaging, f.outcome, f.weapon, c.name, f.creature_id, c.exist_id, f.eligible
         FROM flares f LEFT JOIN creatures c ON c.id = f.creature_id WHERE f.attack_id = ?1 ORDER BY f.seq",
    )?;
    let flares: Vec<FlareDetail> = stmt
        .query_map(params![attack], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
                r.get(8)?,
            ))
        })?
        .collect::<Result<_, _>>()?;
    lines.push(String::new());
    if flares.is_empty() {
        lines.push("FLARES: NONE".to_owned());
    } else {
        lines.push(format!("FLARES ({}):", flares.len()));
        for (fid, fname, damaging, foutcome, fweapon, fcreature, fcid, feid, eligible) in &flares {
            let mut head = format!(
                "  {} (flare #{fid})",
                link(fname.to_uppercase(), format!("cstats flare {fname}"))
            );
            if *damaging {
                head.push_str(" [damaging]");
            }
            if let Some(o) = foutcome {
                let _ = write!(head, " outcome: {o}");
            }
            if let (Some(f), Some(c)) = (fcid, a.creature)
                && *f != c
            {
                let _ = write!(
                    head,
                    " on {} (another creature)",
                    link(
                        format!(
                            "{} #{}",
                            fcreature.as_deref().unwrap_or(""),
                            feid.unwrap_or(0)
                        ),
                        format!("cstats creature {}", feid.unwrap_or(0))
                    )
                );
            }
            if let Some(w) = fweapon {
                let _ = write!(head, " via {w}");
            }
            if let Some(e) = eligible {
                let _ = write!(head, " [{e} other eligible]");
            }
            lines.push(head);
            for r in resolution_lines(conn, attack, Some(*fid))? {
                lines.push(format!("      {r}"));
            }
            for (dmg, loc, rank, kind, fatal) in hits_of(conn, attack, Some(*fid), None)? {
                lines.push(format!(
                    "      Damage: {dmg} {}{}",
                    crit_str(loc.as_deref(), rank, kind.as_deref()),
                    if fatal { " [FATAL]" } else { "" }
                ));
            }
        }
    }
    lines.push(String::new());
    let mut lineage = Vec::new();
    if let Some(p) = &a.parent {
        lineage.push(format!(
            "parent flare: {p}{}",
            a.parent_weapon
                .as_deref()
                .map_or_else(String::new, |w| format!(" ({w})"))
        ));
    }
    if let Some(p) = a.parent_id {
        lineage.push(format!(
            "parent attack: #{p} ({})",
            a.parent_confidence.as_deref().unwrap_or("unproven")
        ));
    }
    let root = a.root.unwrap_or(attack);
    let mut stmt = conn.prepare_cached(
        "SELECT id, name, outcome, occurred_at, creature_id FROM attacks WHERE root_attack_id = ?1 ORDER BY seq",
    )?;
    let members: Vec<Member> = stmt
        .query_map(params![root], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?
        .collect::<Result<_, _>>()?;
    if members.len() > 1 || !lineage.is_empty() {
        lines.push(format!(
            "SEQUENCE: root {}{}",
            link(format!("#{root}"), format!("cstats tree {root}")),
            if lineage.is_empty() {
                String::new()
            } else {
                format!("  ({})", lineage.join("; "))
            }
        ));
        if let (Some(first), Some(last)) = (members.first(), members.last()) {
            lines.push(format!(
                "  Started: {}   Ended: {}",
                crate::report::stamp(first.3),
                crate::report::stamp(last.3)
            ));
        }
        lines.push("  Steps:".to_owned());
        for (i, (mid, mname, moutcome, mat, mcid)) in members.iter().enumerate() {
            let target = match (mcid, a.creature) {
                (Some(m), c) if Some(*m) != c => format!("  -> {}", creature_name(conn, *m)?),
                _ => String::new(),
            };
            lines.push(format!(
                "    [{}] {} - {} | {} | {}{target}{}",
                i + 1,
                link(format!("Attack #{mid}"), format!("cstats attack #{mid}")),
                mname.to_uppercase(),
                moutcome.as_deref().unwrap_or("hit").to_uppercase(),
                clock(*mat),
                if *mid == attack {
                    "  (this attack)"
                } else {
                    ""
                }
            ));
        }
    } else {
        lines.push("SEQUENCE: single attack (no spawn tree)".to_owned());
    }
    Ok(lines)
}

/// A flare of an attack, for the tree: `(id, name, outcome, creature row, exist, creature name)`.
type FlareRow = (
    i64,
    String,
    Option<String>,
    Option<i64>,
    Option<i64>,
    Option<String>,
);
/// A flare in the detail: `(id, name, damaging, outcome, weapon, creature name, creature row, exist, eligible)`.
type FlareDetail = (
    i64,
    String,
    bool,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
);
/// A hit in the detail: damage, location, crit rank, crit type, wound rank, fatal, amputated, secondary location and rank.
type HitDetail = (
    i64,
    Option<String>,
    Option<i64>,
    Option<String>,
    Option<i64>,
    bool,
    bool,
    Option<String>,
    Option<i64>,
);
/// A creature's span: first seen, last seen, killed at, killer attack, hunt.
type CreatureSpan = (Option<i64>, Option<i64>, Option<i64>, Option<i64>, i64);
/// A member of a spawn tree: `(id, name, outcome, at, creature row)`.
type Member = (i64, String, Option<String>, i64, Option<i64>);

/// One attack row, as `attack_detail` reads it.
// The reader's flags, each an independent fact; see the model's own note.
#[allow(clippy::struct_excessive_bools)]
struct AttackRow {
    name: String,
    outcome: Option<String>,
    outcomes_all: Option<String>,
    seq: i64,
    at: i64,
    hunt: i64,
    creature: Option<i64>,
    creature_name: Option<String>,
    exist: Option<i64>,
    root: Option<i64>,
    parent_id: Option<i64>,
    parent: Option<String>,
    parent_weapon: Option<String>,
    parent_confidence: Option<String>,
    via: Option<String>,
    target_kind: String,
    attacker: Option<String>,
    weapon: Option<String>,
    aimed: bool,
    ambush: bool,
    inbound: bool,
    foreign: bool,
    unowned: bool,
    orphan: bool,
}

/// A spawn tree as a grid: the root, then every member with its flares.
///
/// # Errors
///
/// The file cannot be read.
pub fn tree(conn: &Connection, root: i64) -> Result<Vec<String>, Error> {
    let mut stmt = conn.prepare_cached(
        "SELECT id FROM attacks WHERE root_attack_id = ?1 OR id = ?1 ORDER BY seq",
    )?;
    let members: Vec<i64> = stmt
        .query_map(params![root], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    if members.is_empty() {
        return Ok(vec![format!("No spawn tree rooted at #{root}.")]);
    }
    let mut seen = HashSet::new();
    let mut rows = Vec::new();
    attack_rows(conn, root, 0, None, None, &mut seen, true, &mut rows)?;
    for id in &members {
        if !seen.contains(id) {
            attack_rows(conn, *id, 4, None, None, &mut seen, true, &mut rows)?;
        }
    }
    Ok(section(
        &format!("Spawn tree #{root} ({} attacks)", members.len()),
        &["Attack", "DMG", "STATUS", "CRIT", "FATAL?", "TARGET"],
        &rows,
    ))
}
