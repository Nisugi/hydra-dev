//! `cstats ucs`: unarmed positioning over a scope. Every own jab, punch,
//! kick and grapple is paired with the positioning the game said for it
//! (said before its roll: the tier the strike was made at) and any
//! follow-up it opened. A strike's tier after is the tier of the next
//! strike at the same creature in the same hunt.
//!
//! Over the landed strikes below excellent, a tier that rose is told
//! apart by its strike: the offered follow-up taken, or not. A rise with
//! no follow-up taken is counted as rising without it. What landed on the
//! creature between the two strikes, a knockdown or a stun, is shown
//! beside that count as something to watch: the report never offers it
//! as the cause.
//!
//! The arms are Bold Brawler's rank as each hunt's gemstone set said it,
//! so a test with the gem off and on splits on its own. The game's line
//! is kept in the status row: its tier, or the follow-up attack it named,
//! in the row's `action`.

use std::collections::{BTreeMap, HashMap};

use hydra_ledger::Who;
use hydra_report::Report;
use rusqlite::Connection;

use crate::out::Out;
use crate::report::{Error, Scope, resolve};

/// The attacks UCS positions.
const ATTACKS: &str = "'jab', 'punch', 'kick', 'grapple'";

/// The gemstone property the arms are split by.
const PROPERTY: &str = "boldbrawler";

/// A status that leaves a creature off its feet, and one that stuns it.
const DOWN: &[&str] = &["prone", "sitting", "kneeling"];
const STUN: &[&str] = &["stunned"];

/// A tier's word as the game says it, and its rank.
fn tier_of(word: &str) -> Option<u8> {
    match word {
        "decent" => Some(1),
        "good" => Some(2),
        "excellent" => Some(3),
        _ => None,
    }
}

/// A tier's rank as its word.
fn word_of(tier: u8) -> &'static str {
    match tier {
        1 => "decent",
        2 => "good",
        _ => "excellent",
    }
}

/// One own UCS strike.
struct Strike {
    hunt: i64,
    creature: i64,
    at: i64,
    name: String,
    landed: bool,
    tier: Option<u8>,
    offer: Option<String>,
}

/// A share with its 95% interval (Wilson's), in words: `13.6% (9.8-18.6)`.
fn share(count: i64, of: i64) -> String {
    if of == 0 {
        return "-".to_owned();
    }
    #[allow(clippy::cast_precision_loss)]
    let (count, of) = (count as f64, of as f64);
    let rate = count / of;
    let z = 1.96_f64;
    let scale = 1.0 + z * z / of;
    let centre = (rate + z * z / (2.0 * of)) / scale;
    let half = z * (rate * (1.0 - rate) / of + z * z / (4.0 * of * of)).sqrt() / scale;
    format!(
        "{:.1}% ({:.1}-{:.1})",
        rate * 100.0,
        (centre - half).max(0.0) * 100.0,
        (centre + half).min(1.0) * 100.0
    )
}

impl Arm {
    /// The landed strikes made at `tier`, and those that offered.
    fn at(&self, tier: u8) -> (i64, i64) {
        self.by_tier.get(&tier).copied().unwrap_or((0, 0))
    }

    /// The landed strikes below excellent, and those that offered.
    fn below(&self) -> (i64, i64) {
        let (d, g) = (self.at(1), self.at(2));
        (d.0 + g.0, d.1 + g.1)
    }
}

/// What one arm counted.
#[derive(Default)]
struct Arm {
    hunts: std::collections::BTreeSet<i64>,
    landed: i64,
    by_tier: BTreeMap<u8, (i64, i64)>,
    named: BTreeMap<String, i64>,
    taken: i64,
    taken_rose: i64,
    /// Below excellent, the follow-up not taken: by what landed between,
    /// `(eligible, rose)`.
    between: BTreeMap<&'static str, (i64, i64)>,
}

/// What a strike's chunk said: its tier and the follow-up it named, by
/// hunt, creature and second.
type Said = HashMap<(i64, i64, i64), (Option<u8>, Option<String>)>;

/// What landed on each creature, by its row: when, and what.
type Landed = HashMap<i64, Vec<(i64, &'static str)>>;

/// An arm and an attack: the arm's label, 0 for one attack or 1 for
/// all of them (so the arm's whole comes last), and the attack.
type Key = (String, u8, String);

/// What landed on `a`'s creature between strike `a` and strike `b`: a
/// knockdown before a stun, else nothing.
fn between(landed_on: &Landed, a: &Strike, b: &Strike) -> &'static str {
    let mut said = "nothing";
    for (at, what) in landed_on.get(&a.creature).into_iter().flatten() {
        if *at >= a.at && *at < b.at {
            if *what == "a knockdown" {
                return "a knockdown";
            }
            said = what;
        }
    }
    said
}

/// The report.
///
/// # Errors
///
/// The file cannot be read.
pub fn ucs(conn: &Connection, who: &Who, scope: &Scope) -> Result<Report, Error> {
    let Some(hunts) = resolve(conn, who, scope)? else {
        return Ok(Report::from_lines(vec![
            "No hunts recorded yet.".to_owned(),
        ]));
    };
    let set = hunts.sql_in();
    let strikes = strikes_of(conn, &set)?;
    let mut out = Out::new();
    out.title(format!("UCS positioning - {}", hunts.label));
    if strikes.is_empty() {
        out.note("No jab, punch, kick or grapple of yours is recorded over these hunts.");
        return Ok(out.into_report());
    }
    let arms = arms_of(conn, &set)?;
    let landed_on = landings(conn, &set)?;
    let counted = count(&strikes, &arms, &landed_on);
    let rows: Vec<Vec<String>> = counted
        .iter()
        .map(|((label, _, attack), arm)| {
            let (eligible, rose) = arm
                .between
                .values()
                .fold((0, 0), |t, (e, r)| (t.0 + e, t.1 + r));
            vec![
                label.clone(),
                attack.clone(),
                arm.hunts.len().to_string(),
                arm.landed.to_string(),
                share(arm.at(3).0, arm.landed),
                share(arm.below().1, arm.below().0),
                format!("{}/{}", arm.taken_rose, arm.taken),
                eligible.to_string(),
                share(rose, eligible),
            ]
        })
        .collect();
    out.section(
        "By Bold Brawler rank and attack",
        &[
            "Arm",
            "Attack",
            "Hunts",
            "Landed",
            "At excellent",
            "Follow-up offered below excellent (95%)",
            "Follow-ups taken that rose",
            "Eligible",
            "Rose without the follow-up (95%)",
        ],
        &rows,
    );
    out.note(
        "No strike at excellent opens a follow-up, so the offer rate counts the landed strikes below it. Decent and good offer at different rates: between arms, compare them tier by tier (the table below). Eligible: a landed strike below excellent, followed by another at the same creature, the offered follow-up not taken. Intervals are 95% (Wilson).",
    );
    let mut rows = Vec::new();
    for ((label, _, attack), arm) in &counted {
        for (between, (eligible, rose)) in &arm.between {
            rows.push(vec![
                label.clone(),
                attack.clone(),
                (*between).to_owned(),
                eligible.to_string(),
                share(*rose, *eligible),
            ]);
        }
    }
    out.section(
        "Rose without the follow-up, by what landed between",
        &[
            "Arm",
            "Attack",
            "Landed on it between",
            "Eligible",
            "Rose (95%)",
        ],
        &rows,
    );
    out.note("Shown to watch, not as a cause: what landed between the two strikes and the rise may only travel together.");
    tier_tables(&mut out, &counted);
    Ok(out.into_report())
}

/// The offer rate by the tier a strike was made at, and the follow-up
/// each strike named.
fn tier_tables(out: &mut Out, counted: &BTreeMap<Key, Arm>) {
    let mut rows = Vec::new();
    for ((label, _, attack), arm) in counted {
        for (tier, (landed, offered)) in &arm.by_tier {
            rows.push(vec![
                label.clone(),
                attack.clone(),
                word_of(*tier).to_owned(),
                landed.to_string(),
                share(*offered, *landed),
            ]);
        }
    }
    out.section(
        "Follow-up offered, by the tier the strike was made at: the fair comparison between arms",
        &["Arm", "Attack", "Tier", "Landed", "Offered (95%)"],
        &rows,
    );
    let mut rows = Vec::new();
    for ((label, _, attack), arm) in counted {
        for (named, n) in &arm.named {
            rows.push(vec![
                label.clone(),
                attack.clone(),
                named.clone(),
                n.to_string(),
            ]);
        }
    }
    out.section(
        "The follow-up named",
        &["Arm", "Strike", "Follow-up named", "Offers"],
        &rows,
    );
}

/// Every landed strike counted into its arm by attack, and into the
/// arm's whole.
fn count(
    strikes: &[Strike],
    arms: &BTreeMap<i64, String>,
    landed_on: &Landed,
) -> BTreeMap<Key, Arm> {
    // Each arm by attack, and every attack of the arm together, last.
    let mut counted: BTreeMap<Key, Arm> = BTreeMap::new();
    for (i, a) in strikes.iter().enumerate() {
        let Some(label) = arms.get(&a.hunt) else {
            continue;
        };
        let Some(tier) = a.tier.filter(|_| a.landed) else {
            continue;
        };
        // The next strike at the same creature in the same hunt, and what
        // it made of this one.
        let next = strikes
            .get(i + 1)
            .filter(|b| b.creature == a.creature && b.hunt == a.hunt)
            .and_then(|b| b.tier.map(|t| (b, t)));
        for key in [
            (label.clone(), 0, a.name.clone()),
            (label.clone(), 1, "all".to_owned()),
        ] {
            let arm = counted.entry(key).or_default();
            arm.landed += 1;
            arm.hunts.insert(a.hunt);
            let t = arm.by_tier.entry(tier).or_insert((0, 0));
            t.0 += 1;
            if let Some(offer) = &a.offer {
                t.1 += 1;
                *arm.named.entry(offer.clone()).or_insert(0) += 1;
            }
            let Some((b, after)) = next else {
                continue;
            };
            if a.offer.as_deref() == Some(b.name.as_str()) {
                arm.taken += 1;
                arm.taken_rose += i64::from(after > tier);
            } else if tier < 3 {
                let between = between(landed_on, a, b);
                let e = arm.between.entry(between).or_insert((0, 0));
                e.0 += 1;
                e.1 += i64::from(after > tier);
            }
        }
    }
    counted
}

/// Every own UCS strike over `set`, by creature and time, with the tier
/// and the offer its chunk said.
fn strikes_of(conn: &Connection, set: &str) -> Result<Vec<Strike>, Error> {
    // The status rows of a strike's chunk: same hunt, creature and second.
    let mut stmt = conn.prepare(&format!(
        "SELECT hunt_id, creature_id, occurred_at, status, action FROM statuses
         WHERE hunt_id {set} AND kind = 'ucs' AND status IN ('position', 'tierup')
           AND creature_id IS NOT NULL"
    ))?;
    let mut said: Said = HashMap::new();
    for row in stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, Option<String>>(4)?,
        ))
    })? {
        let (hunt, creature, at, status, action) = row?;
        let e = said.entry((hunt, creature, at)).or_default();
        match status.as_str() {
            "position" => e.0 = action.as_deref().and_then(tier_of),
            _ => e.1 = action,
        }
    }
    let mut stmt = conn.prepare(&format!(
        "SELECT a.hunt_id, a.creature_id, a.occurred_at, a.name,
            EXISTS (SELECT 1 FROM hits h WHERE h.attack_id = a.id AND h.flare_id IS NULL
                    AND h.creature_id IS NOT NULL)
         FROM attacks a WHERE a.hunt_id {set} AND a.ours = 1 AND a.name IN ({ATTACKS})
           AND a.creature_id IS NOT NULL
         ORDER BY a.hunt_id, a.creature_id, a.occurred_at, a.id"
    ))?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, bool>(4)?,
        ))
    })?;
    let mut strikes = Vec::new();
    for row in rows {
        let (hunt, creature, at, name, landed) = row?;
        let (tier, offer) = said.get(&(hunt, creature, at)).cloned().unwrap_or_default();
        strikes.push(Strike {
            hunt,
            creature,
            at,
            name,
            landed,
            tier,
            offer,
        });
    }
    Ok(strikes)
}

/// Each hunt's arm: Bold Brawler's rank, not equipped, or the set not
/// yet read.
fn arms_of(conn: &Connection, set: &str) -> Result<BTreeMap<i64, String>, Error> {
    let mut stmt = conn.prepare(&format!(
        "SELECT h.id,
            (SELECT g.rank FROM hunt_gemstones g WHERE g.hunt_id = h.id AND g.mnemonic = '{PROPERTY}'),
            EXISTS (SELECT 1 FROM hunt_gemstones g WHERE g.hunt_id = h.id)
         FROM hunts h WHERE h.id {set}"
    ))?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, Option<i64>>(1)?,
            r.get::<_, bool>(2)?,
        ))
    })?;
    let mut arms = BTreeMap::new();
    for row in rows {
        let (hunt, rank, known) = row?;
        arms.insert(
            hunt,
            match (rank, known) {
                (Some(rank), _) => format!("rank {rank}"),
                (None, true) => "not equipped".to_owned(),
                (None, false) => "before the set was read".to_owned(),
            },
        );
    }
    Ok(arms)
}

/// What landed on each creature, and when: a knockdown or a stun.
fn landings(conn: &Connection, set: &str) -> Result<Landed, Error> {
    let names: Vec<String> = DOWN.iter().chain(STUN).map(|s| format!("'{s}'")).collect();
    let mut stmt = conn.prepare(&format!(
        "SELECT creature_id, occurred_at, status FROM statuses
         WHERE hunt_id {set} AND kind = 'status' AND action = 'add' AND creature_id IS NOT NULL
           AND status IN ({})
         ORDER BY creature_id, occurred_at",
        names.join(", ")
    ))?;
    let mut by: Landed = HashMap::new();
    for row in stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, String>(2)?,
        ))
    })? {
        let (creature, at, status) = row?;
        let what = if DOWN.contains(&status.as_str()) {
            "a knockdown"
        } else {
            "a stun"
        };
        by.entry(creature).or_default().push((at, what));
    }
    Ok(by)
}

#[cfg(test)]
mod tests {
    use super::share;

    #[test]
    fn a_share_carries_its_interval() {
        assert_eq!(share(32, 235), "13.6% (9.8-18.6)");
        assert_eq!(share(0, 0), "-");
        assert_eq!(share(0, 10), "0.0% (0.0-27.8)");
    }
}
