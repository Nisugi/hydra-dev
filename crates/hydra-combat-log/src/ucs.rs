//! `cstats ucs`: unarmed positioning over a scope. Every own jab, punch,
//! kick and grapple is paired with the positioning the game said for it
//! (said before its roll: the tier the strike was made at) and any
//! follow-up it opened. A strike's tier after is the tier of the next
//! strike at the same creature in the same hunt.
//!
//! Over the landed strikes below excellent, a tier that rose is told
//! apart by its strike: the offered follow-up taken, or not. A rise with
//! no follow-up taken is counted as rising without it.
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

/// The words that pick what the report shows: one attack, or `combined`
/// for the four together.
pub const SHOWN: [&str; 5] = ["jab", "punch", "kick", "grapple", "combined"];

/// The gemstone property the arms are split by.
const PROPERTY: &str = "boldbrawler";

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
    /// Landed below excellent with the follow-up not taken, and those
    /// whose next strike was a tier higher.
    eligible: i64,
    rose: i64,
}

/// What one strike's lines said: its tier, and the follow-up it named.
type Slot = (Option<u8>, Option<String>);

/// The UCS lines of one hunt, creature and second, as written: each
/// line's status and its word.
type Lines = HashMap<(i64, i64, i64), Vec<(String, Option<String>)>>;

/// What the strikes of one hunt, creature and second said, in the order
/// they were said: a second with a jab and its echo holds two.
type Said = HashMap<(i64, i64, i64), Vec<Slot>>;

/// A second's UCS lines, in order, as one slot a strike: a positioning
/// line opens the next strike's slot, and an offer belongs to the strike
/// whose positioning came before it.
fn slots<'a>(lines: impl IntoIterator<Item = (&'a str, Option<&'a str>)>) -> Vec<Slot> {
    let mut out: Vec<Slot> = Vec::new();
    for (status, action) in lines {
        if status == "position" {
            out.push((action.and_then(tier_of), None));
        } else if let Some(last) = out.last_mut().filter(|s| s.1.is_none()) {
            last.1 = action.map(str::to_owned);
        } else {
            out.push((None, action.map(str::to_owned)));
        }
    }
    out
}

/// An attack and an arm: 0 for one attack or 1 for all of them (so the
/// whole comes last), the attack, and the arm's label. Ordered so each
/// attack's arms sit side by side, the comparison a row apart.
type Key = (u8, String, String);

/// The rows `show` keeps: one attack's, the four together (`combined`),
/// or each attack's; and the four together too, unless one attack is all
/// there is, when they would only say its rows again.
fn shown(counted: &mut BTreeMap<Key, Arm>, show: Option<&str>) {
    match show {
        Some("combined") => counted.retain(|(order, _, _), _| *order == 1),
        Some(attack) => counted.retain(|(order, name, _), _| *order == 0 && name == attack),
        None => {
            let attacks: std::collections::BTreeSet<&String> = counted
                .keys()
                .filter(|(order, _, _)| *order == 0)
                .map(|(_, name, _)| name)
                .collect();
            if attacks.len() == 1 {
                counted.retain(|(order, _, _), _| *order == 0);
            }
        }
    }
}

/// The report; `show` picks one attack's rows, `combined`, or each.
///
/// # Errors
///
/// The file cannot be read.
pub fn ucs(
    conn: &Connection,
    who: &Who,
    scope: &Scope,
    show: Option<&str>,
) -> Result<Report, Error> {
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
    let arms = arms_of(conn, &set, who.instance == crate::report::EVERY_INSTANCE)?;
    let mut counted = count(&strikes, &arms);
    shown(&mut counted, show);
    let rows: Vec<Vec<String>> = counted
        .iter()
        .map(|((_, attack, label), arm)| {
            let (eligible, rose) = (arm.eligible, arm.rose);
            vec![
                attack.clone(),
                label.clone(),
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
        "By attack and Bold Brawler rank",
        &[
            "Attack",
            "Arm",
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
        "Arm: Bold Brawler's rank in the hunt's gemstone set; off, not equipped; unread, the set not yet read. No strike at excellent opens a follow-up, so the offer rate counts the landed strikes below it. Decent and good offer at different rates: between arms, compare them tier by tier (the table below). Eligible: a landed strike below excellent, followed by another at the same creature, the offered follow-up not taken. Intervals are 95% (Wilson).",
    );
    let rows: Vec<Vec<String>> = counted
        .iter()
        .map(|((_, attack, label), arm)| {
            vec![
                attack.clone(),
                label.clone(),
                arm.eligible.to_string(),
                share(arm.rose, arm.eligible),
            ]
        })
        .collect();
    out.section(
        "Rose without the follow-up",
        &["Attack", "Arm", "Eligible", "Rose (95%)"],
        &rows,
    );
    tier_tables(&mut out, &counted);
    Ok(out.into_report())
}

/// The offer rate by the tier a strike was made at, and the follow-up
/// each strike named.
fn tier_tables(out: &mut Out, counted: &BTreeMap<Key, Arm>) {
    // Rows by attack, then tier or follow-up, then arm: the arms of one
    // comparison side by side.
    let mut rows: BTreeMap<(u8, String, u8, String), Vec<String>> = BTreeMap::new();
    for ((order, attack, label), arm) in counted {
        for (tier, (landed, offered)) in &arm.by_tier {
            rows.insert(
                (*order, attack.clone(), *tier, label.clone()),
                vec![
                    attack.clone(),
                    word_of(*tier).to_owned(),
                    label.clone(),
                    landed.to_string(),
                    share(*offered, *landed),
                ],
            );
        }
    }
    out.section(
        "Follow-up offered, by the tier the strike was made at: the fair comparison between arms",
        &["Attack", "Tier", "Arm", "Landed", "Offered (95%)"],
        &rows.into_values().collect::<Vec<_>>(),
    );
    let mut rows: BTreeMap<(u8, String, String, String), Vec<String>> = BTreeMap::new();
    for ((order, attack, label), arm) in counted {
        for (named, n) in &arm.named {
            rows.insert(
                (*order, attack.clone(), named.clone(), label.clone()),
                vec![attack.clone(), named.clone(), label.clone(), n.to_string()],
            );
        }
    }
    out.section(
        "The follow-up named",
        &["Strike", "Follow-up named", "Arm", "Offers"],
        &rows.into_values().collect::<Vec<_>>(),
    );
}

/// Every landed strike counted into its arm by attack, and into the
/// arm's whole.
fn count(strikes: &[Strike], arms: &BTreeMap<i64, String>) -> BTreeMap<Key, Arm> {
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
            (0, a.name.clone(), label.clone()),
            (1, "all".to_owned(), label.clone()),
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
                arm.eligible += 1;
                arm.rose += i64::from(after > tier);
            }
        }
    }
    counted
}

/// Every own UCS strike over `set`, by creature and time, with the tier
/// and the offer its chunk said.
fn strikes_of(conn: &Connection, set: &str) -> Result<Vec<Strike>, Error> {
    // The status rows of a strike's second: same hunt and creature, in the
    // order they were written, a slot a strike.
    let mut stmt = conn.prepare(&format!(
        "SELECT hunt_id, creature_id, occurred_at, status, action FROM statuses
         WHERE hunt_id {set} AND kind = 'ucs' AND status IN ('position', 'tierup')
           AND creature_id IS NOT NULL
         ORDER BY id"
    ))?;
    let mut lines: Lines = HashMap::new();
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
        lines
            .entry((hunt, creature, at))
            .or_default()
            .push((status, action));
    }
    let said: Said = lines
        .into_iter()
        .map(|(key, rows)| {
            (
                key,
                slots(rows.iter().map(|(s, a)| (s.as_str(), a.as_deref()))),
            )
        })
        .collect();
    // The strikes of one second take its slots in turn.
    let mut taken: HashMap<(i64, i64, i64), usize> = HashMap::new();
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
        let key = (hunt, creature, at);
        let index = taken.entry(key).or_insert(0);
        let (tier, offer) = said
            .get(&key)
            .and_then(|s| s.get(*index))
            .cloned()
            .unwrap_or_default();
        *index += 1;
        strikes.push(Strike {
            hunt,
            creature,
            name,
            landed,
            tier,
            offer,
        });
    }
    Ok(strikes)
}

/// Each hunt's arm: Bold Brawler's rank, `off` when not equipped, or
/// `unread` when the set was not yet read; with the hunt's instance before
/// it when `by_instance`, so a test run on two instances keeps its arms
/// apart.
fn arms_of(
    conn: &Connection,
    set: &str,
    by_instance: bool,
) -> Result<BTreeMap<i64, String>, Error> {
    let mut stmt = conn.prepare(&format!(
        "SELECT h.id, h.instance,
            (SELECT g.rank FROM hunt_gemstones g WHERE g.hunt_id = h.id AND g.mnemonic = '{PROPERTY}'),
            EXISTS (SELECT 1 FROM hunt_gemstones g WHERE g.hunt_id = h.id)
         FROM hunts h WHERE h.id {set}"
    ))?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, Option<i64>>(2)?,
            r.get::<_, bool>(3)?,
        ))
    })?;
    let mut arms = BTreeMap::new();
    for row in rows {
        let (hunt, instance, rank, known) = row?;
        let arm = match (rank, known) {
            (Some(rank), _) => format!("rank {rank}"),
            (None, true) => "off".to_owned(),
            (None, false) => "unread".to_owned(),
        };
        arms.insert(
            hunt,
            if by_instance {
                format!("{instance}, {arm}")
            } else {
                arm
            },
        );
    }
    Ok(arms)
}

#[cfg(test)]
mod tests {
    use super::{Arm, Key, share, shown, slots};
    use std::collections::BTreeMap;

    fn rows(keys: &[(u8, &str)]) -> BTreeMap<Key, Arm> {
        keys.iter()
            .map(|(order, attack)| {
                (
                    (*order, (*attack).to_owned(), "rank 5".to_owned()),
                    Arm::default(),
                )
            })
            .collect()
    }

    fn kept(counted: &BTreeMap<Key, Arm>) -> Vec<String> {
        counted
            .keys()
            .map(|(_, attack, _)| attack.clone())
            .collect()
    }

    #[test]
    fn the_report_shows_what_was_picked() {
        let both = [(0, "jab"), (0, "kick"), (1, "all")];
        let mut each = rows(&both);
        shown(&mut each, None);
        assert_eq!(kept(&each), ["jab", "kick", "all"]);
        let mut jab = rows(&both);
        shown(&mut jab, Some("jab"));
        assert_eq!(kept(&jab), ["jab"]);
        let mut combined = rows(&both);
        shown(&mut combined, Some("combined"));
        assert_eq!(kept(&combined), ["all"]);
        // One attack alone: its combined rows would only repeat it.
        let mut alone = rows(&[(0, "jab"), (1, "all")]);
        shown(&mut alone, None);
        assert_eq!(kept(&alone), ["jab"]);
    }

    #[test]
    fn a_second_s_lines_are_one_slot_a_strike_in_order() {
        // A jab at decent that opened a jab follow-up, then its echo at
        // excellent that opened nothing.
        let said = slots([
            ("position", Some("decent")),
            ("tierup", Some("jab")),
            ("position", Some("excellent")),
        ]);
        assert_eq!(said, [(Some(1), Some("jab".to_owned())), (Some(3), None)]);
        assert_eq!(slots([("position", Some("good"))]), [(Some(2), None)]);
    }

    #[test]
    fn a_share_carries_its_interval() {
        assert_eq!(share(32, 235), "13.6% (9.8-18.6)");
        assert_eq!(share(0, 0), "-");
        assert_eq!(share(0, 10), "0.0% (0.0-27.8)");
    }
}
