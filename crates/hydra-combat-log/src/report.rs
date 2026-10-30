//! What the hunts show, as lines: queries over the ledger's combat tables.
//!
//! Every report takes the reader's connection and the character, resolves
//! which hunts it is over ([`Scope`]), and says what it found in fixed
//! width. Ownership is the recorder's word: `attacks.ours`, `flares.ours`,
//! and the kill credit on a creature.

use hydra_ledger::Who;
use rusqlite::{Connection, params};

/// Why a report could not be made: `SQLite`'s word for it.
pub type Error = rusqlite::Error;

/// `HH:MM:SS` on the game's clock.
#[must_use]
pub fn clock(at: i64) -> String {
    let seconds = (at + hydra_net::eastern::offset(at)).rem_euclid(hydra_net::eastern::DAY);
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds % 3600 / 60,
        seconds % 60
    )
}

/// `YYYY-MM-DD HH:MM:SS` on the game's clock.
#[must_use]
pub fn stamp(at: i64) -> String {
    format!(
        "{} {}",
        hydra_net::eastern::format(hydra_net::eastern::date(at)),
        clock(at)
    )
}

/// `Xm YYs`, or `Xs` under a minute; `open` for a hunt not yet ended.
#[must_use]
pub fn duration(seconds: Option<i64>) -> String {
    match seconds {
        None => "open".to_owned(),
        Some(s) if s >= 60 => format!("{}m{:02}s", s / 60, s % 60),
        Some(s) => format!("{s}s"),
    }
}

/// Words a click sends as one of Hydra's commands, inside a report line:
/// `command` without the symbol, which the window adds. The marker characters
/// never occur in the game's text.
#[must_use]
pub fn link(text: impl Into<String>, command: impl Into<String>) -> String {
    format!("\u{1}{}\u{2}{}\u{3}", text.into(), command.into())
}

/// How many characters a line shows: its links' words, not their commands.
#[must_use]
pub fn visible(line: &str) -> usize {
    let mut shown = 0;
    let mut hidden = false;
    for c in line.chars() {
        match c {
            '\u{1}' | '\u{3}' => hidden = false,
            '\u{2}' => hidden = true,
            _ if !hidden => shown += 1,
            _ => {}
        }
    }
    shown
}

/// The lines as spans, each link a click that sends its command as one of
/// Hydra's (the window adds the symbol), for a notice whose cells may be
/// links.
#[must_use]
pub fn linked(lines: &[String]) -> Vec<Vec<hydra_session::notice::Span>> {
    use hydra_session::notice::Span;
    lines
        .iter()
        .map(|line| {
            let mut spans = Vec::new();
            let mut rest = line.as_str();
            while let Some(start) = rest.find('\u{1}') {
                if start > 0 {
                    spans.push(Span::plain(&rest[..start]));
                }
                let after = &rest[start + 1..];
                let Some((text, tail)) = after.split_once('\u{2}') else {
                    rest = after;
                    break;
                };
                let Some((command, tail)) = tail.split_once('\u{3}') else {
                    spans.push(Span::plain(text));
                    rest = "";
                    break;
                };
                spans.push(Span::hydra(text, command));
                rest = tail;
            }
            if !rest.is_empty() {
                spans.push(Span::plain(rest));
            }
            spans
        })
        .collect()
}

/// The links every report ends with, over `hunts`' words.
#[must_use]
pub fn quick_actions(hunts: Option<&Hunts>) -> Vec<String> {
    let words = hunts.map_or_else(String::new, |h| format!(" {}", h.words));
    let one = hunts
        .and_then(Hunts::single)
        .map_or_else(String::new, |id| format!(" {id}"));
    vec![
        "-".repeat(60),
        "QUICK ACTIONS:".to_owned(),
        format!(
            "  {}  {}  {}  {}  {}  {}  {}  {}  {}  {}",
            link("[sessions]", "cstats sessions"),
            link("[all hunts]", "cstats all"),
            link("[abilities]", format!("cstats abilities{words}")),
            link("[attacks]", format!("cstats attacks{words}")),
            link("[creatures]", format!("cstats creatures{words}")),
            link("[flares]", "cstats flare"),
            link("[defenses]", "cstats def"),
            link("[hp]", format!("cstats hp{one}")),
            link("[accuracy]", format!("cstats accuracy{words}")),
            link("[kill efficiency]", format!("cstats ttk{words}")),
        ),
    ]
}

/// `n/d (p%)`.
#[must_use]
pub fn fraction(n: i64, d: i64) -> String {
    if d == 0 {
        format!("{n}/{d} (-)")
    } else {
        #[allow(clippy::cast_precision_loss)]
        let pct = n as f64 * 100.0 / d as f64;
        format!("{n}/{d} ({pct:.1}%)")
    }
}

/// A grid: a header, a rule, the rows, each column as wide as its widest.
#[must_use]
pub fn grid(cols: &[&str], rows: &[Vec<String>]) -> Vec<String> {
    let widths: Vec<usize> = cols
        .iter()
        .enumerate()
        .map(|(i, col)| {
            rows.iter()
                .map(|r| r.get(i).map_or(0, |c| visible(c)))
                .max()
                .unwrap_or(0)
                .max(col.chars().count())
        })
        .collect();
    let rule = format!(
        "+{}+",
        widths
            .iter()
            .map(|w| "-".repeat(w + 2))
            .collect::<Vec<_>>()
            .join("+")
    );
    let line = |cells: Vec<String>| {
        format!(
            "|{}|",
            widths
                .iter()
                .enumerate()
                .map(|(i, w)| {
                    let cell = cells.get(i).map_or("", String::as_str);
                    let pad = " ".repeat(w.saturating_sub(visible(cell)));
                    format!(" {cell}{pad} ")
                })
                .collect::<Vec<_>>()
                .join("|")
        )
    };
    let mut out = vec![
        rule.clone(),
        line(cols.iter().map(|c| (*c).to_owned()).collect()),
        rule.clone(),
    ];
    out.extend(rows.iter().map(|r| line(r.clone())));
    out.push(rule);
    out
}

/// A titled grid.
#[must_use]
pub fn section(title: &str, cols: &[&str], rows: &[Vec<String>]) -> Vec<String> {
    let mut out = vec![title.to_owned()];
    out.extend(grid(cols, rows));
    out
}

/// Which hunts a report is over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    /// The latest.
    Latest,
    /// One, by id.
    One(i64),
    /// Every hunt of this character's.
    All,
    /// The last N.
    Last(usize),
    /// Every hunt from one id to another, both in.
    Between(i64, i64),
}

/// The hunts resolved: their ids, and a label for the title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hunts {
    /// The ids, oldest first.
    pub ids: Vec<i64>,
    /// `SESSION #3`, `LAST 5 SESSIONS (#2-#6)`, `ALL 12 SESSIONS`.
    pub label: String,
    /// The scope as typed: `3`, `last 5`, `all`.
    pub words: String,
}

impl Hunts {
    /// `IN (...)` over the ids, for a query's `WHERE`.
    #[must_use]
    pub fn sql_in(&self) -> String {
        if self.ids.is_empty() {
            return "IN (NULL)".to_owned();
        }
        format!(
            "IN ({})",
            self.ids
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(",")
        )
    }

    /// The one hunt, when the scope was one.
    #[must_use]
    pub fn single(&self) -> Option<i64> {
        match self.ids.as_slice() {
            [id] => Some(*id),
            _ => None,
        }
    }
}

/// The instance a character is named on to mean every instance it plays
/// on: its hunts on Prime and on Test together.
pub const EVERY_INSTANCE: &str = "*";

/// `who` on every instance it plays on.
#[must_use]
pub fn on_every_instance(who: &Who) -> Who {
    Who::new(EVERY_INSTANCE, who.character.clone())
}

/// The hunts `scope` names for `who`, on every instance when `who` is
/// named on [`EVERY_INSTANCE`]. `None`: nothing recorded, or no such hunt.
///
/// # Errors
///
/// The file cannot be read.
pub fn resolve(conn: &Connection, who: &Who, scope: &Scope) -> Result<Option<Hunts>, Error> {
    let mut stmt = conn.prepare_cached(
        "SELECT id FROM hunts WHERE (?1 = '*' OR instance = ?1) AND character = ?2 ORDER BY id",
    )?;
    let all: Vec<i64> = stmt
        .query_map(params![who.instance, who.character], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    if all.is_empty() {
        return Ok(None);
    }
    let every = who.instance == EVERY_INSTANCE;
    Ok(resolved(all, scope).map(|mut hunts| {
        if every {
            hunts.label.push_str(", EVERY INSTANCE");
        }
        hunts
    }))
}

/// The hunts `scope` names among `all`, oldest first.
fn resolved(all: Vec<i64>, scope: &Scope) -> Option<Hunts> {
    match scope {
        Scope::Latest => all.last().map(|&id| Hunts {
            ids: vec![id],
            label: format!("SESSION #{id}"),
            words: id.to_string(),
        }),
        Scope::One(id) => all.contains(id).then(|| Hunts {
            ids: vec![*id],
            label: format!("SESSION #{id}"),
            words: id.to_string(),
        }),
        Scope::All => Some(Hunts {
            label: format!("ALL {} SESSIONS", all.len()),
            ids: all,
            words: "all".to_owned(),
        }),
        Scope::Last(n) => {
            let n = (*n).clamp(1, all.len());
            let ids = all[all.len() - n..].to_vec();
            let (label, words) = if n == 1 {
                (format!("SESSION #{}", ids[0]), ids[0].to_string())
            } else {
                (
                    format!("LAST {n} SESSIONS (#{}-#{})", ids[0], ids[n - 1]),
                    format!("last {n}"),
                )
            };
            Some(Hunts { ids, label, words })
        }
        Scope::Between(a, b) => {
            let (a, b) = (*a.min(b), *a.max(b));
            let ids: Vec<i64> = all.into_iter().filter(|id| (a..=b).contains(id)).collect();
            (!ids.is_empty()).then(|| Hunts {
                label: format!("SESSIONS #{a}-#{b} ({})", ids.len()),
                ids,
                words: format!("between {a} {b}"),
            })
        }
    }
}

/// A hit we dealt: its attack is ours, or it rode a flare of ours.
pub(crate) const OWN_HIT: &str =
    "(a.ours = 1 OR EXISTS (SELECT 1 FROM flares f WHERE f.id = h.flare_id AND f.ours = 1))";
/// Damage we dealt to a creature.
const OUR_DMG: &str = "h.creature_id IS NOT NULL AND (a.ours = 1 OR EXISTS (SELECT 1 FROM flares f WHERE f.id = h.flare_id AND f.ours = 1))";
/// The kill is ours: the crediting attack `a` is our own swing, or a hit of
/// ours on creature `c` rode it.
const OUR_KILL: &str = "(a.ours = 1 OR EXISTS (SELECT 1 FROM hits h JOIN flares f ON f.id = h.flare_id WHERE h.attack_id = a.id AND h.creature_id = c.id AND f.ours = 1))";

/// A creature's attack at us: not a nearby player's, not an unowned tick,
/// and not what we do to ourselves (the thorns' recoil) or the room does
/// (the cold), which the reader files as inbound from `self` and
/// `environment`.
pub const INBOUND: &str = "a.inbound = 1 AND a.foreign_caster = 0 AND a.unowned = 0 \
    AND COALESCE(a.attacker, '') NOT IN ('self', 'environment') \
    AND COALESCE(a.outcome, '') <> 'already_dead' \
    AND NOT (COALESCE(a.attacker_exist_id, 0) < 0 AND a.outcome IS NULL \
             AND NOT EXISTS (SELECT 1 FROM hits h WHERE h.attack_id = a.id))";
/// The flares that stop a creature's attack on us, by name: bark, the
/// image, the thorns' block, the evanescent shield, the stone barrier.
pub const REACTIVE_FLARES: &str = "('barkskin', 'mirror_image_def', 'wthorns640_block', 'sward319', 'edefenseiii414_lorebenefit')";
/// The barrier flares that stop an attack before any roll: the thorns,
/// the image, and the two whose way is not yet known. A block says nothing
/// of whether the attack would have hit.
pub const BLOCK_FLARES: &str =
    "('mirror_image_def', 'wthorns640_block', 'sward319', 'edefenseiii414_lorebenefit')";
/// An inbound attack a barrier blocked before any roll: a block flare of
/// ours on it, or the game's own intercept outcome with no bark absorb.
pub const BLOCKED: &str = concat!(
    "(EXISTS (SELECT 1 FROM flares f WHERE f.attack_id = a.id AND f.ours = 1 AND f.name IN ",
    "('mirror_image_def', 'wthorns640_block', 'sward319', 'edefenseiii414_lorebenefit')) ",
    "OR (a.outcome = 'intercept' AND NOT EXISTS (SELECT 1 FROM flares f ",
    "WHERE f.attack_id = a.id AND f.ours = 1 AND f.name = 'barkskin')))"
);
/// An inbound attack the bark absorbed: it would have hit.
pub const ABSORBED: &str = "EXISTS (SELECT 1 FROM flares f WHERE f.attack_id = a.id \
    AND f.ours = 1 AND f.name = 'barkskin')";
/// An inbound attack something of ours took before it landed: blocked
/// before any roll, or absorbed when it would have hit.
pub const INTERCEPTED: &str = concat!(
    "(a.outcome = 'intercept' OR EXISTS (SELECT 1 FROM flares f ",
    "WHERE f.attack_id = a.id AND f.ours = 1 AND f.name IN ",
    "('barkskin', 'mirror_image_def', 'wthorns640_block', 'sward319', 'edefenseiii414_lorebenefit')))"
);
/// An inbound attack that landed: a hit on us, or an outcome of hit, and
/// not intercepted.
pub const LANDED: &str = concat!(
    "NOT (a.outcome = 'intercept' OR EXISTS (SELECT 1 FROM flares f ",
    "WHERE f.attack_id = a.id AND f.ours = 1 AND f.name IN ",
    "('barkskin', 'mirror_image_def', 'wthorns640_block', 'sward319', 'edefenseiii414_lorebenefit'))) ",
    "AND (a.outcome IN ('hit', 'ward_failed') OR EXISTS (SELECT 1 FROM hits h WHERE h.attack_id = a.id AND h.creature_id IS NULL))"
);

/// SQL: the effect named `name` (as its dialog shows it) was up as attack
/// `a` came, by the hunt's intervals.
#[must_use]
pub fn effect_up(name: &str) -> String {
    format!(
        "EXISTS (SELECT 1 FROM hunt_effects e JOIN names n ON n.id = e.name_id \
         WHERE e.hunt_id = a.hunt_id AND n.name = '{name}' \
         AND e.began_at <= a.occurred_at AND (e.ended_at IS NULL OR a.occurred_at < e.ended_at))"
    )
}

/// Inbound attacks over `hunts`: all, landed, missed and intercepted.
///
/// # Errors
///
/// The file cannot be read.
pub fn inbound_of(conn: &Connection, hunts: &Hunts) -> Result<Inbound, Error> {
    let set = hunts.sql_in();
    let count = |more: &str| -> Result<i64, Error> {
        one(
            conn,
            &format!("SELECT COUNT(*) FROM attacks a WHERE a.hunt_id {set} AND {INBOUND} {more}"),
            [],
        )
    };
    let all = count("")?;
    let intercepted = count(&format!("AND {INTERCEPTED}"))?;
    let landed = count(&format!("AND {LANDED}"))?;
    Ok(Inbound {
        all,
        landed,
        missed: all - landed - intercepted,
        intercepted,
    })
}

/// Inbound attacks, sorted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Inbound {
    /// Every one ours to receive.
    pub all: i64,
    /// Hit us.
    pub landed: i64,
    /// Evaded, parried, blocked, or short of the roll.
    pub missed: i64,
    /// Taken by a reactive flare of ours: would have hit.
    pub intercepted: i64,
}

impl Inbound {
    /// `16 (3 landed, 12 missed, 1 intercepted)`.
    #[must_use]
    pub fn said(&self) -> String {
        format!(
            "{} ({} landed, {} missed, {} intercepted)",
            self.all, self.landed, self.missed, self.intercepted
        )
    }
}

/// A session's start, end and last event.
struct HuntRow {
    id: i64,
    started: i64,
    ended: Option<i64>,
    last: Option<i64>,
}

fn hunt_row(conn: &Connection, id: i64) -> Result<Option<HuntRow>, Error> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, started_at, ended_at,
            (SELECT MAX(occurred_at) FROM attacks WHERE hunt_id = hunts.id)
         FROM hunts WHERE id = ?1",
    )?;
    let mut rows = stmt.query_map(params![id], |r| {
        Ok(HuntRow {
            id: r.get(0)?,
            started: r.get(1)?,
            ended: r.get(2)?,
            last: r.get(3)?,
        })
    })?;
    rows.next().transpose()
}

fn one<T: rusqlite::types::FromSql + Default>(
    conn: &Connection,
    sql: &str,
    params: impl rusqlite::Params,
) -> Result<T, Error> {
    match conn.query_row(sql, params, |r| r.get::<_, Option<T>>(0)) {
        Ok(value) => Ok(value.unwrap_or_default()),
        Err(Error::QueryReturnedNoRows) => Ok(T::default()),
        Err(e) => Err(e),
    }
}

/// Kills and assists over `hunts`: a kill, the creature died and our attack
/// landed the blow; an assist, we damaged it and someone else did.
fn kills_and_assists(conn: &Connection, hunts: &Hunts) -> Result<(i64, i64), Error> {
    let set = hunts.sql_in();
    let kills: i64 = one(
        conn,
        &format!(
            "SELECT COUNT(*) FROM creatures c JOIN attacks a ON a.id = c.killed_by_attack_id
             WHERE c.hunt_id {set} AND c.killed_at IS NOT NULL AND {OUR_KILL}"
        ),
        [],
    )?;
    let assists: i64 = one(
        conn,
        &format!(
            "SELECT COUNT(*) FROM creatures c
             WHERE c.hunt_id {set} AND c.killed_at IS NOT NULL
               AND EXISTS (SELECT 1 FROM hits h JOIN attacks a ON a.id = h.attack_id
                           WHERE h.creature_id = c.id AND {OWN_HIT})
               AND (c.killed_by_attack_id IS NULL
                    OR NOT EXISTS (SELECT 1 FROM attacks a WHERE a.id = c.killed_by_attack_id AND {OUR_KILL}))"
        ),
        [],
    )?;
    Ok((kills, assists))
}

/// The headline numbers over `hunts`.
struct Totals {
    attacks: i64,
    sequences: i64,
    inbound: Inbound,
    kills: i64,
    assists: i64,
    dealt: i64,
    taken: i64,
}

fn totals(conn: &Connection, hunts: &Hunts) -> Result<Totals, Error> {
    let set = hunts.sql_in();
    let (attacks, sequences): (i64, i64) = conn.query_row(
        &format!(
            "SELECT COUNT(*), COUNT(DISTINCT COALESCE(a.root_attack_id, a.id)) FROM attacks a
             WHERE a.hunt_id {set} AND a.ours = 1"
        ),
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let inbound = inbound_of(conn, hunts)?;
    let (kills, assists) = kills_and_assists(conn, hunts)?;
    let dealt = one(
        conn,
        &format!(
            "SELECT COALESCE(SUM(h.damage), 0) FROM hits h JOIN attacks a ON a.id = h.attack_id
             WHERE h.hunt_id {set} AND {OUR_DMG}"
        ),
        [],
    )?;
    let taken = one(
        conn,
        &format!(
            "SELECT COALESCE(SUM(h.damage), 0) FROM hits h JOIN attacks a ON a.id = h.attack_id
             WHERE h.hunt_id {set} AND h.creature_id IS NULL AND a.inbound = 1"
        ),
        [],
    )?;
    Ok(Totals {
        attacks,
        sequences,
        inbound,
        kills,
        assists,
        dealt,
        taken,
    })
}

/// One creature of a hunt, with what we did to it.
struct CreatureRow {
    exist: Option<i64>,
    noun: String,
    name: String,
    first: Option<i64>,
    last: Option<i64>,
    killed: Option<i64>,
    attacks: i64,
    damage: i64,
    our_kill: bool,
}

fn creatures_of(conn: &Connection, hunts: &Hunts) -> Result<Vec<CreatureRow>, Error> {
    let set = hunts.sql_in();
    let mut stmt = conn.prepare(&format!(
        "SELECT c.exist_id, c.noun, c.name, c.first_seen, c.last_seen, c.killed_at,
            (SELECT COUNT(*) FROM attacks a WHERE a.creature_id = c.id AND a.ours = 1),
            (SELECT COALESCE(SUM(h.damage), 0) FROM hits h JOIN attacks a ON a.id = h.attack_id
              WHERE h.creature_id = c.id AND {OWN_HIT}),
            COALESCE((SELECT {OUR_KILL} FROM attacks a WHERE a.id = c.killed_by_attack_id), 0)
         FROM creatures c WHERE c.hunt_id {set} ORDER BY c.noun, c.first_seen"
    ))?;
    let rows = stmt.query_map([], |r| {
        Ok(CreatureRow {
            exist: r.get(0)?,
            noun: r
                .get::<_, Option<String>>(1)?
                .unwrap_or_else(|| "(unknown)".to_owned()),
            name: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
            first: r.get(3)?,
            last: r.get(4)?,
            killed: r.get(5)?,
            attacks: r.get(6)?,
            damage: r.get(7)?,
            our_kill: r.get::<_, i64>(8)? == 1,
        })
    })?;
    rows.collect()
}

/// Creatures grouped by kind: `Kind Seen Kills Other-dead Alive Attacks Damage`.
fn kind_rows(creatures: &[CreatureRow], per_hour: Option<f64>) -> Vec<Vec<String>> {
    let mut kinds: Vec<(&str, Vec<&CreatureRow>)> = Vec::new();
    for c in creatures {
        match kinds.iter_mut().find(|(k, _)| *k == c.noun) {
            Some((_, group)) => group.push(c),
            None => kinds.push((c.noun.as_str(), vec![c])),
        }
    }
    if per_hour.is_some() {
        kinds.sort_by_key(|(_, g)| std::cmp::Reverse(g.iter().filter(|c| c.our_kill).count()));
    }
    kinds
        .into_iter()
        .map(|(noun, group)| {
            let kills = group.iter().filter(|c| c.our_kill).count();
            let dead = group.iter().filter(|c| c.killed.is_some()).count();
            let mut row = vec![
                link(noun.to_uppercase(), format!("cstats creature {noun}")),
                group.len().to_string(),
                kills.to_string(),
                (dead - kills).to_string(),
                (group.len() - dead).to_string(),
                group.iter().map(|c| c.attacks).sum::<i64>().to_string(),
                group.iter().map(|c| c.damage).sum::<i64>().to_string(),
            ];
            if let Some(hours) = per_hour {
                #[allow(clippy::cast_precision_loss)]
                let rate = if hours > 0.0 {
                    format!("{:.1}", kills as f64 / hours)
                } else {
                    "-".to_owned()
                };
                row.push(rate);
            }
            row
        })
        .collect()
}

/// Kills, assists, damage dealt and taken over `hunts`, for a report that
/// lays hunts side by side.
///
/// # Errors
///
/// The file cannot be read.
pub fn totals_of(conn: &Connection, hunts: &Hunts) -> Result<(i64, i64, i64, i64), Error> {
    let t = totals(conn, hunts)?;
    Ok((t.kills, t.assists, t.dealt, t.taken))
}

/// The last `n` hunts, a line each.
///
/// # Errors
///
/// The file cannot be read.
pub fn sessions(conn: &Connection, who: &Who, scope: &Scope) -> Result<Vec<String>, Error> {
    let Some(all) = resolve(conn, who, scope)? else {
        return Ok(vec!["No hunts recorded yet.".to_owned()]);
    };
    let mut rows = Vec::new();
    for &id in all.ids.iter().rev() {
        let Some(hunt) = hunt_row(conn, id)? else {
            continue;
        };
        let one_hunt = Hunts {
            ids: vec![id],
            label: String::new(),
            words: id.to_string(),
        };
        let t = totals(conn, &one_hunt)?;
        rows.push(vec![
            link(id.to_string(), format!("cstats {id}")),
            stamp(hunt.started),
            stamp(hunt.last.unwrap_or(hunt.started)),
            hunt.ended.map_or_else(|| "ACTIVE".to_owned(), stamp),
            t.attacks.to_string(),
            t.kills.to_string(),
            t.dealt.to_string(),
        ]);
    }
    Ok(section(
        &format!("Hunts - {} (cstats <id> for one):", all.label),
        &[
            "ID",
            "Started At",
            "Last Event",
            "Ended At",
            "Attacks",
            "Kills",
            "Damage",
        ],
        &rows,
    ))
}

/// The gemstones a hunt ran with, as one line: each equipped gemstone and
/// its properties with their ranks. Nothing when the hunt's set was never
/// known.
///
/// # Errors
///
/// The file cannot be read.
pub fn gemstones_line(conn: &Connection, hunt: i64) -> Result<Vec<String>, Error> {
    let mut stmt = conn.prepare_cached(
        "SELECT description, name, rank, ranks FROM hunt_gemstones WHERE hunt_id = ?1 ORDER BY number, id",
    )?;
    let rows: Vec<(String, String, Option<i64>, Option<i64>)> = stmt
        .query_map(params![hunt], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?
        .collect::<Result<_, _>>()?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let mut gems: Vec<(String, Vec<String>)> = Vec::new();
    for (description, name, rank, ranks) in rows {
        let property = match (rank, ranks) {
            (Some(rank), Some(ranks)) => format!("{name} {rank}/{ranks}"),
            _ => name,
        };
        match gems.last_mut() {
            Some((last, properties)) if *last == description => properties.push(property),
            _ => gems.push((description, vec![property])),
        }
    }
    let said: Vec<String> = gems
        .into_iter()
        .map(|(description, properties)| format!("{description} ({})", properties.join(", ")))
        .collect();
    Ok(vec![format!("  Gemstones: {}", said.join("; "))])
}

/// The items worn as the hunt opened, as one line; a change during the
/// hunt is noted with its time. Nothing when no list was known.
///
/// # Errors
///
/// The file cannot be read.
pub fn worn_line(conn: &Connection, hunt: i64) -> Result<Vec<String>, Error> {
    let mut stmt = conn.prepare_cached(
        "SELECT w.began_at, w.ended_at, n.name FROM hunt_gear w JOIN names n ON n.id = w.gear_id
         WHERE w.hunt_id = ?1 AND w.slot = 'worn' ORDER BY w.began_at, w.id",
    )?;
    let rows: Vec<(i64, Option<i64>, String)> = stmt
        .query_map(params![hunt], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    let Some((first, _, _)) = rows.first() else {
        return Ok(Vec::new());
    };
    let first = *first;
    let opened: Vec<&str> = rows
        .iter()
        .filter(|(at, _, _)| *at == first)
        .map(|(_, _, name)| name.as_str())
        .collect();
    // A change is an item put on after the opening or taken off before
    // the hunt's end; the close stamps every open row alike, so an end
    // shared by all is the hunt's, not a change.
    let ends: Vec<i64> = rows.iter().filter_map(|(_, end, _)| *end).collect();
    let common_end = (ends.len() == rows.len())
        .then(|| ends.iter().max().copied())
        .flatten();
    let changes = rows
        .iter()
        .flat_map(|(at, end, _)| {
            let mut when = Vec::new();
            if *at != first {
                when.push(*at);
            }
            if let Some(end) = end
                && Some(*end) != common_end
            {
                when.push(*end);
            }
            when
        })
        .collect::<std::collections::BTreeSet<_>>();
    let mut lines = vec![format!("  Worn: {}", opened.join(", "))];
    if !changes.is_empty() {
        lines.push(format!(
            "  Worn list changed at {}",
            changes
                .iter()
                .map(|at| clock(*at))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    Ok(lines)
}

/// The effects up as the hunt opened, as one line, and how many came or
/// went during it. Nothing when none was known.
///
/// # Errors
///
/// The file cannot be read.
pub fn effects_line(conn: &Connection, hunt: i64) -> Result<Vec<String>, Error> {
    let started: i64 = conn.query_row(
        "SELECT started_at FROM hunts WHERE id = ?1",
        params![hunt],
        |r| r.get(0),
    )?;
    let mut stmt = conn.prepare_cached(
        "SELECT n.name, e.began_at FROM hunt_effects e JOIN names n ON n.id = e.name_id
         WHERE e.hunt_id = ?1 ORDER BY e.began_at, n.kind, n.name",
    )?;
    let rows: Vec<(String, i64)> = stmt
        .query_map(params![hunt], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let opened: Vec<&str> = rows
        .iter()
        .filter(|(_, at)| *at == started)
        .map(|(name, _)| name.as_str())
        .collect();
    let later = rows.len() - opened.len();
    let mut lines = vec![format!("  Up: {}", opened.join(", "))];
    if later > 0 {
        lines.push(format!(
            "  {later} more came up during the hunt {}",
            link("[effects]", format!("cstats effects {hunt}"))
        ));
    }
    Ok(lines)
}

/// What the hunt ran with: its gemstones, what was worn, what was up.
///
/// # Errors
///
/// The file cannot be read.
pub fn kit_lines(conn: &Connection, hunt: i64) -> Result<Vec<String>, Error> {
    let mut lines = gemstones_line(conn, hunt)?;
    lines.extend(worn_line(conn, hunt)?);
    lines.extend(effects_line(conn, hunt)?);
    Ok(lines)
}

/// A hunt's report: header, the numbers, the creatures by kind; `full`
/// lists every creature instance instead.
///
/// # Errors
///
/// The file cannot be read.
pub fn session(
    conn: &Connection,
    who: &Who,
    id: Option<i64>,
    full: bool,
) -> Result<Vec<String>, Error> {
    let scope = id.map_or(Scope::Latest, Scope::One);
    let Some(hunts) = resolve(conn, who, &scope)? else {
        return Ok(vec![match id {
            Some(id) => format!("No hunt #{id}."),
            None => "No hunts recorded yet.".to_owned(),
        }]);
    };
    let Some(id) = hunts.single() else {
        return Ok(vec!["No hunts recorded yet.".to_owned()]);
    };
    let Some(hunt) = hunt_row(conn, id)? else {
        return Ok(vec![format!("No hunt #{id}.")]);
    };
    let t = totals(conn, &hunts)?;
    let creatures = creatures_of(conn, &hunts)?;
    let mut lines = vec![
        format!("=== SESSION REPORT #{id} ==="),
        format!("Character: {}", who.character),
        format!("Started: {}", stamp(hunt.started)),
        format!("Last Event: {}", stamp(hunt.last.unwrap_or(hunt.started))),
        match hunt.ended {
            Some(ended) => format!(
                "Ended: {} ({})",
                stamp(ended),
                duration(Some(ended - hunt.started))
            ),
            None => "Ended: ACTIVE".to_owned(),
        },
        String::new(),
        "SESSION STATS:".to_owned(),
        format!(
            "  Total Attacks: {}    Sequences: {}    Inbound: {}",
            t.attacks,
            t.sequences,
            t.inbound.said()
        ),
        format!(
            "  Kills: {}    Assists: {}    Damage Dealt: {}    Damage Taken: {}",
            t.kills, t.assists, t.dealt, t.taken
        ),
    ];
    lines.extend(kit_lines(conn, id)?);
    lines.push(String::new());
    if full {
        lines.push(format!("CREATURES ENCOUNTERED ({}):", creatures.len()));
        lines.push("-".repeat(60));
        let mut kinds: Vec<&str> = Vec::new();
        for c in &creatures {
            if !kinds.contains(&c.noun.as_str()) {
                kinds.push(c.noun.as_str());
            }
        }
        for kind in kinds {
            let group: Vec<&CreatureRow> = creatures.iter().filter(|c| c.noun == kind).collect();
            lines.push(String::new());
            lines.push(format!("{} ({}):", kind.to_uppercase(), group.len()));
            for (i, c) in group.iter().enumerate() {
                let label = c.exist.map_or_else(
                    || "#?".to_owned(),
                    |e| link(format!("#{e}"), format!("cstats creature {e}")),
                );
                let status = match (c.killed, c.our_kill, c.damage > 0) {
                    (None, _, _) => "ALIVE",
                    (Some(_), true, _) => "DEAD (kill)",
                    (Some(_), false, true) => "DEAD (assist)",
                    (Some(_), false, false) => "DEAD",
                };
                let lasted = match (c.first, c.last) {
                    (Some(first), Some(last)) => duration(Some(last - first)),
                    _ => "?".to_owned(),
                };
                lines.push(format!("  [{}] {label} - {}", i + 1, c.name));
                lines.push(format!(
                    "      Status: {status} | Attacks: {} | Damage: {} | Duration: {lasted}",
                    c.attacks, c.damage
                ));
            }
        }
    } else {
        lines.push(format!(
            "CREATURES ENCOUNTERED ({}) - {} lists every instance:",
            creatures.len(),
            link("[full report]", format!("cstats full {id}"))
        ));
        lines.extend(grid(
            &[
                "Kind",
                "Seen",
                "Kills",
                "Other-dead",
                "Alive",
                "Attacks",
                "Damage",
            ],
            &kind_rows(&creatures, None),
        ));
    }
    lines.extend(quick_actions(Some(&hunts)));
    Ok(lines)
}

/// The numbers summed over a scope, with per-hour rates and a per-hunt
/// grid; creature kinds pooled across the hunts.
///
/// # Errors
///
/// The file cannot be read.
// The report is one piece: its header, totals and grids read in order.
#[allow(clippy::too_many_lines)]
pub fn aggregate(conn: &Connection, who: &Who, scope: &Scope) -> Result<Vec<String>, Error> {
    let Some(hunts) = resolve(conn, who, scope)? else {
        return Ok(vec!["No hunts recorded yet.".to_owned()]);
    };
    let mut rows = Vec::new();
    let mut hunt_time = 0_i64;
    let mut first = None;
    let mut last = None;
    for &id in &hunts.ids {
        let Some(hunt) = hunt_row(conn, id)? else {
            continue;
        };
        let end = hunt.ended.or(hunt.last).unwrap_or(hunt.started);
        hunt_time += end - hunt.started;
        first = first.or(Some(hunt.started));
        last = Some(end);
        rows.push(hunt);
    }
    let t = totals(conn, &hunts)?;
    let creatures = creatures_of(conn, &hunts)?;
    #[allow(clippy::cast_precision_loss)]
    let hours = hunt_time as f64 / 3600.0;
    let per_hour = |n: i64| {
        if hunt_time > 0 {
            #[allow(clippy::cast_precision_loss)]
            let rate = n as f64 / hours;
            format!("{rate:.1}")
        } else {
            "-".to_owned()
        }
    };
    let mut lines = vec![
        format!("=== AGGREGATE REPORT - {} ===", hunts.label),
        format!("Character: {}", who.character),
        format!(
            "Hunts: {}    First: {}    Last: {}",
            rows.len(),
            first.map_or_else(String::new, stamp),
            last.map_or_else(String::new, stamp)
        ),
        format!(
            "Hunt time: {} (avg {} per hunt)",
            duration(Some(hunt_time)),
            duration(Some(
                hunt_time / i64::try_from(rows.len().max(1)).unwrap_or(1)
            ))
        ),
        String::new(),
        "TOTALS:".to_owned(),
        format!(
            "  Total Attacks: {}    Sequences: {}    Inbound: {}",
            t.attacks,
            t.sequences,
            t.inbound.said()
        ),
        format!(
            "  Kills: {}    Assists: {}    Damage Dealt: {}    Damage Taken: {}",
            t.kills, t.assists, t.dealt, t.taken
        ),
        format!(
            "  Per hour: {} kills    {} damage    {} attacks    {} taken",
            per_hour(t.kills),
            per_hour(t.dealt),
            per_hour(t.attacks),
            per_hour(t.taken)
        ),
        String::new(),
        format!("CREATURES ENCOUNTERED ({}):", creatures.len()),
    ];
    lines.extend(grid(
        &[
            "Kind",
            "Seen",
            "Kills",
            "Other-dead",
            "Alive",
            "Attacks",
            "Damage",
            "Kills/hr",
        ],
        &kind_rows(&creatures, Some(hours)),
    ));
    if rows.len() <= 20 {
        lines.push(String::new());
        lines.push("PER HUNT:".to_owned());
        let mut per = Vec::new();
        for hunt in &rows {
            let one_hunt = Hunts {
                ids: vec![hunt.id],
                label: String::new(),
                words: hunt.id.to_string(),
            };
            let t = totals(conn, &one_hunt)?;
            per.push(vec![
                link(hunt.id.to_string(), format!("cstats {}", hunt.id)),
                stamp(hunt.started),
                hunt.ended
                    .map_or_else(|| "ACTIVE".to_owned(), |e| duration(Some(e - hunt.started))),
                t.attacks.to_string(),
                t.kills.to_string(),
                t.dealt.to_string(),
            ]);
        }
        lines.extend(grid(
            &["ID", "Started", "Duration", "Attacks", "Kills", "Damage"],
            &per,
        ));
    } else {
        lines.push(String::new());
        lines.push(format!(
            "{} hunts; {} lists them.",
            rows.len(),
            link("[sessions]", format!("cstats sessions {}", rows.len()))
        ));
    }
    lines.extend(quick_actions(Some(&hunts)));
    Ok(lines)
}

/// Damage by ability and the flares' rollup over a scope, and the attacks
/// against us.
///
/// # Errors
///
/// The file cannot be read.
// Three grids, one query each, said in order.
#[allow(clippy::too_many_lines)]
pub fn abilities(conn: &Connection, who: &Who, scope: &Scope) -> Result<Vec<String>, Error> {
    let Some(hunts) = resolve(conn, who, scope)? else {
        return Ok(vec!["No hunts recorded yet.".to_owned()]);
    };
    let set = hunts.sql_in();
    let mut lines = vec![format!("=== ABILITIES - {} ===", hunts.label)];
    let mut stmt = conn.prepare(&format!(
        "SELECT a.name, a.parent, COUNT(*),
            COALESCE(SUM(EXISTS (SELECT 1 FROM hits h WHERE h.attack_id = a.id AND h.flare_id IS NULL AND h.creature_id IS NOT NULL)), 0),
            COALESCE(SUM((SELECT COUNT(*) FROM hits h WHERE h.attack_id = a.id AND h.flare_id IS NULL AND h.creature_id IS NOT NULL)), 0),
            COALESCE(SUM((SELECT COALESCE(SUM(h.damage), 0) FROM hits h WHERE h.attack_id = a.id AND h.flare_id IS NULL AND h.creature_id IS NOT NULL)), 0),
            COALESCE(SUM((SELECT COUNT(*) FROM hits h WHERE h.attack_id = a.id AND h.flare_id IS NULL AND h.creature_id IS NOT NULL AND h.crit_rank IS NOT NULL)), 0),
            COALESCE(SUM((SELECT COUNT(*) FROM hits h WHERE h.attack_id = a.id AND h.flare_id IS NULL AND h.creature_id IS NOT NULL AND h.fatal = 1)), 0)
         FROM attacks a WHERE a.hunt_id {set} AND a.ours = 1
         GROUP BY a.name, a.parent ORDER BY 6 DESC"
    ))?;
    let rows: Vec<Vec<String>> = stmt
        .query_map([], |r| {
            let name: String = r.get(0)?;
            let parent: Option<String> = r.get(1)?;
            let attempts: i64 = r.get(2)?;
            let landed: i64 = r.get(3)?;
            let hits: i64 = r.get(4)?;
            let total: i64 = r.get(5)?;
            let crits: i64 = r.get(6)?;
            let fatal: i64 = r.get(7)?;
            let label = match parent {
                Some(p) => format!("{} (via {p})", link(&name, format!("cstats attack {name}"))),
                None => link(&name, format!("cstats attack {name}")),
            };
            #[allow(clippy::cast_precision_loss)]
            let avg = if hits > 0 {
                format!("{:.1}", total as f64 / hits as f64)
            } else {
                "-".to_owned()
            };
            Ok(vec![
                label,
                attempts.to_string(),
                landed.to_string(),
                hits.to_string(),
                total.to_string(),
                avg,
                crits.to_string(),
                fatal.to_string(),
            ])
        })?
        .collect::<Result<_, _>>()?;
    if !rows.is_empty() {
        lines.push(
            "Damage by ability (own swings; Landed = swings with a hit, Hits = damage components):"
                .to_owned(),
        );
        lines.extend(grid(
            &[
                "Ability", "Attempts", "Landed", "Hits", "Dmg", "Avg", "Crits", "Fatal",
            ],
            &rows,
        ));
    }
    let mut stmt = conn.prepare(&format!(
        "SELECT f.name, COUNT(DISTINCT f.id), COUNT(h.id), COALESCE(SUM(h.damage), 0),
            COALESCE(SUM(h.fatal), 0)
         FROM flares f JOIN attacks a ON a.id = f.attack_id
         LEFT JOIN hits h ON h.flare_id = f.id
         WHERE a.hunt_id {set} AND f.ours = 1
         GROUP BY f.name ORDER BY 4 DESC, 2 DESC"
    ))?;
    let rows: Vec<Vec<String>> = stmt
        .query_map([], |r| {
            Ok(vec![
                {
                    let name: String = r.get(0)?;
                    link(&name, format!("cstats flare {name}"))
                },
                r.get::<_, i64>(1)?.to_string(),
                r.get::<_, i64>(2)?.to_string(),
                r.get::<_, i64>(3)?.to_string(),
                r.get::<_, i64>(4)?.to_string(),
            ])
        })?
        .collect::<Result<_, _>>()?;
    if !rows.is_empty() {
        lines.push(String::new());
        lines.push("Flares (own; cstats flare <name> for one):".to_owned());
        lines.extend(grid(&["Flare", "Procs", "Hits", "Dmg", "Fatal"], &rows));
    }
    let mut stmt = conn.prepare(&format!(
        "SELECT a.name, a.attacker, COUNT(*),
            COALESCE(SUM({LANDED}), 0), COALESCE(SUM({INTERCEPTED}), 0),
            GROUP_CONCAT(DISTINCT a.outcome),
            COALESCE(SUM((SELECT COALESCE(SUM(h.damage), 0) FROM hits h WHERE h.attack_id = a.id AND h.creature_id IS NULL)), 0)
         FROM attacks a WHERE a.hunt_id {set} AND {INBOUND}
         GROUP BY a.name, a.attacker ORDER BY 3 DESC"
    ))?;
    let rows: Vec<Vec<String>> = stmt
        .query_map([], |r| {
            let all: i64 = r.get(2)?;
            let landed: i64 = r.get(3)?;
            let intercepted: i64 = r.get(4)?;
            Ok(vec![
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                all.to_string(),
                landed.to_string(),
                (all - landed - intercepted).to_string(),
                intercepted.to_string(),
                r.get::<_, Option<String>>(5)?.unwrap_or_default(),
                r.get::<_, i64>(6)?.to_string(),
            ])
        })?
        .collect::<Result<_, _>>()?;
    if !rows.is_empty() {
        lines.push(String::new());
        lines.push("Attacks against you:".to_owned());
        lines.extend(grid(
            &[
                "Attack",
                "Attacker",
                "N",
                "Landed",
                "Missed",
                "Intercepted",
                "Outcomes",
                "Dmg",
            ],
            &rows,
        ));
    }
    lines.extend(quick_actions(Some(&hunts)));
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_shows_its_words_and_clicks_its_command() {
        let line = format!("see {} now", link("[report]", "cstats 3"));
        assert_eq!(visible(&line), "see [report] now".len());
        let spans = linked(&[line]);
        assert_eq!(spans.len(), 1);
        let texts: Vec<&str> = spans[0].iter().map(|s| s.text.as_str()).collect();
        assert_eq!(texts, ["see ", "[report]", " now"]);
        assert_eq!(
            spans[0][1].link,
            Some(hydra_session::notice::NoticeLink::Hydra(
                "cstats 3".to_owned()
            ))
        );
        assert!(spans[0][0].link.is_none());
    }

    #[test]
    fn a_grid_pads_by_what_is_shown() {
        let rows = vec![vec![link("#7", "cstats 7"), "x".to_owned()]];
        let lines = grid(&["ID", "Y"], &rows);
        assert_eq!(visible(&lines[3]), visible(&lines[1]), "{lines:?}");
    }
}
