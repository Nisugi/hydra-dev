//! `cstats biggest`: the commands that dealt the most, each a chunk of the
//! game's answer to one command, with everything of ours in it: the
//! swings, both hands', the flares and the swings they spawned (blink's
//! strikes), and the mirror image's echoes. And `cstats chunk`: one such
//! command's attacks, one by one.

use std::collections::BTreeMap;

use hydra_ledger::Who;
use hydra_report::Report;
use rusqlite::{Connection, params};

use crate::out::Out;
use crate::report::{Error, Scope, link, resolve, stamp};

/// How many commands the report lists unless told.
pub const SHOWN: usize = 20;

/// A hit counted as ours: our attack's, or our flare's.
const OURS: &str =
    "(a.ours = 1 OR EXISTS (SELECT 1 FROM flares f WHERE f.id = h.flare_id AND f.ours = 1))";

/// One command's sums.
struct Command {
    hunt: i64,
    chunk: i64,
    damage: i64,
    hits: i64,
    creatures: i64,
    attacks: i64,
    at: i64,
}

/// The top `n` commands over `scope` by the damage they dealt.
///
/// # Errors
///
/// The file cannot be read.
pub fn biggest(conn: &Connection, who: &Who, scope: &Scope, n: usize) -> Result<Report, Error> {
    let Some(hunts) = resolve(conn, who, scope)? else {
        return Ok(Report::from_lines(vec![
            "No hunts recorded yet.".to_owned(),
        ]));
    };
    let set = hunts.sql_in();
    let mut stmt = conn.prepare(&format!(
        "SELECT a.hunt_id, a.chunk_seq, SUM(h.damage) AS dmg, COUNT(*),
            COUNT(DISTINCT h.creature_id), COUNT(DISTINCT a.id), MIN(a.occurred_at)
         FROM hits h JOIN attacks a ON a.id = h.attack_id
         WHERE a.hunt_id {set} AND a.chunk_seq IS NOT NULL AND h.creature_id IS NOT NULL AND {OURS}
         GROUP BY a.hunt_id, a.chunk_seq ORDER BY dmg DESC LIMIT ?1"
    ))?;
    let commands: Vec<Command> = stmt
        .query_map(params![i64::try_from(n.max(1)).unwrap_or(20)], |r| {
            Ok(Command {
                hunt: r.get(0)?,
                chunk: r.get(1)?,
                damage: r.get(2)?,
                hits: r.get(3)?,
                creatures: r.get(4)?,
                attacks: r.get(5)?,
                at: r.get(6)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    let mut out = Out::new();
    out.title(format!("Biggest commands - {}", hunts.label));
    if commands.is_empty() {
        out.note("No damage of yours is recorded over these hunts.");
        return Ok(out.into_report());
    }
    let mut rows = Vec::new();
    for c in &commands {
        let (blinks, echoes, made_of) = made_of(conn, c.hunt, c.chunk)?;
        rows.push(vec![
            stamp(c.at),
            link(format!("#{}", c.hunt), format!("cstats {}", c.hunt)),
            c.damage.to_string(),
            c.hits.to_string(),
            c.creatures.to_string(),
            c.attacks.to_string(),
            blinks.to_string(),
            echoes.to_string(),
            made_of,
            link("[attacks]", format!("cstats chunk {} {}", c.hunt, c.chunk)),
        ]);
    }
    out.table(
        &[
            "When",
            "Hunt",
            "Damage",
            "Hits",
            "Creatures",
            "Attacks",
            "Blinks",
            "Echoes",
            "Made of",
            "",
        ],
        &rows,
    );
    out.note(
        "One command: everything the game answered it with, up to its prompt. Damage is yours on creatures: your swings', your flares', and the swings your flares spawned. Echoes are the mirror image's repeats.",
    );
    Ok(out.into_report())
}

/// A command's blinks, its echoes, and what it was made of in words: its
/// attacks and its flares of ours, by name, the most first.
fn made_of(conn: &Connection, hunt: i64, chunk: i64) -> Result<(i64, i64, String), Error> {
    let mut stmt = conn.prepare_cached(
        "SELECT a.name, COUNT(*) FROM attacks a
         WHERE a.hunt_id = ?1 AND a.chunk_seq = ?2 AND a.ours = 1 GROUP BY a.name",
    )?;
    let mut names: BTreeMap<String, i64> = stmt
        .query_map(params![hunt, chunk], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let echoes: i64 = conn.query_row(
        "SELECT COUNT(*) FROM attacks a
         WHERE a.hunt_id = ?1 AND a.chunk_seq = ?2 AND a.ours = 1 AND a.parent = 'mirror_image_atk'",
        params![hunt, chunk],
        |r| r.get(0),
    )?;
    let mut stmt = conn.prepare_cached(
        "SELECT f.name, COUNT(*) FROM flares f JOIN attacks a ON a.id = f.attack_id
         WHERE a.hunt_id = ?1 AND a.chunk_seq = ?2 AND f.ours = 1 GROUP BY f.name",
    )?;
    for row in stmt.query_map(params![hunt, chunk], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
    })? {
        let (name, count) = row?;
        *names.entry(name).or_insert(0) += count;
    }
    let blinks = names.get("blink").copied().unwrap_or(0);
    let mut listed: Vec<(String, i64)> = names.into_iter().collect();
    listed.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let words = listed
        .iter()
        .map(|(name, count)| format!("{count} {}", name.replace('_', " ")))
        .collect::<Vec<_>>()
        .join(", ");
    Ok((blinks, echoes, words))
}

/// One command's attacks of ours, in the order the game said them: each
/// with what spawned it, its target, its damage and its flares.
///
/// # Errors
///
/// The file cannot be read.
pub fn chunk(conn: &Connection, hunt: i64, chunk: i64) -> Result<Report, Error> {
    let mut stmt = conn.prepare(
        "SELECT a.id, a.name, a.parent, c.name, c.exist_id,
            (SELECT COALESCE(SUM(h.damage), 0) FROM hits h
               WHERE h.attack_id = a.id AND h.flare_id IS NULL AND h.creature_id IS NOT NULL),
            (SELECT COALESCE(SUM(h.damage), 0) FROM hits h JOIN flares f ON f.id = h.flare_id
               WHERE h.attack_id = a.id AND f.ours = 1 AND h.creature_id IS NOT NULL),
            (SELECT GROUP_CONCAT(f.name, ', ') FROM flares f WHERE f.attack_id = a.id AND f.ours = 1),
            a.occurred_at
         FROM attacks a LEFT JOIN creatures c ON c.id = a.creature_id
         WHERE a.hunt_id = ?1 AND a.chunk_seq = ?2 AND a.ours = 1 ORDER BY a.seq",
    )?;
    let mut at = None;
    let mut total = 0;
    let rows: Vec<Vec<String>> = stmt
        .query_map(params![hunt, chunk], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, Option<i64>>(4)?,
                r.get::<_, i64>(5)?,
                r.get::<_, i64>(6)?,
                r.get::<_, Option<String>>(7)?,
                r.get::<_, i64>(8)?,
            ))
        })?
        .map(|row| {
            row.map(
                |(id, name, parent, target, exist, direct, flared, flares, when)| {
                    at = at.or(Some(when));
                    total += direct + flared;
                    vec![
                        link(format!("#{id}"), format!("cstats attack #{id}")),
                        name.replace('_', " "),
                        parent.map(|p| p.replace('_', " ")).unwrap_or_default(),
                        match (target, exist) {
                            (Some(t), Some(e)) => {
                                link(format!("{t} #{e}"), format!("cstats creature {e}"))
                            }
                            (Some(t), None) => t,
                            _ => String::new(),
                        },
                        direct.to_string(),
                        flared.to_string(),
                        flares.unwrap_or_default(),
                    ]
                },
            )
        })
        .collect::<Result<_, _>>()?;
    let mut out = Out::new();
    if rows.is_empty() {
        out.note(format!(
            "No attack of yours in command {chunk} of hunt #{hunt}."
        ));
        return Ok(out.into_report());
    }
    out.title(format!(
        "One command, hunt #{hunt}{}",
        at.map_or_else(String::new, |at| format!(", {}", stamp(at)))
    ));
    out.fact("Damage", total.to_string());
    out.fact("Attacks", rows.len().to_string());
    out.table(
        &[
            "Attack",
            "Name",
            "Spawned by",
            "Target",
            "Damage",
            "Flare damage",
            "Flares",
        ],
        &rows,
    );
    out.line(link("[hunt]", format!("cstats {hunt}")));
    Ok(out.into_report())
}
