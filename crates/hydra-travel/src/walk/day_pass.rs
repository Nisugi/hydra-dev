//! Reading Chronomage day passes, for the pre-flight: which passes are in
//! the sack, what each says, and the flag the map asks for one that still
//! serves (`day_pass:imt,wl`). **Pure**: the game's answers in, facts out.
//!
//! Upstream finds this out inside a cost script (`day_pass_cost_head.rb`),
//! opening the sack and reading each pass while the pathfinder runs. A
//! price here never sends a command, so the pre-flight asks once, before
//! the first plan ([`super::drive`]).
//!
//! **"Now" is the game's**: upstream compares the expiry with `Time.now`;
//! this with the last prompt's server time, so a replay reads the same.
//!
//! Blueprint: Cena's `cena-behavior/src/travel/routines/day_pass.rs`, its
//! readers. The routine that buys and raises a pass is stage 5's.

use hydra_model::{ChunkLine, GameState};
use hydra_protocol::frame::LinkKind;

/// The most passes looked at: upstream reads every one; nobody keeps this
/// many.
pub(super) const MAX_PASSES: usize = 20;
/// Upstream's ten seconds either side of an expiry.
const MARGIN: i64 = 10;

/// The towns a day pass runs between: the code the map's flags use, and the
/// name a pass spells.
const TOWNS: [(&str, &str); 3] = [
    ("wl", "Wehnimer's Landing"),
    ("imt", "Icemule Trace"),
    ("sol", "Solhaven"),
];

/// When a pass stops working, as far as looking at it says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Expiry {
    /// Stamped `EXPIRED`.
    Stamped,
    /// Server epoch seconds, read as upstream reads it: the stated time at
    /// UTC-5, daylight saving or not.
    At(i64),
    /// The pass did not say.
    Unsaid,
}

/// What looking at one pass said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Pass {
    /// The two towns, as the pass spells them. `None` on a stamped pass.
    pub towns: Option<(String, String)>,
    pub expiry: Expiry,
}

impl Pass {
    /// Upstream's `towns.sort == route.sort and expires > Time.now + 10`.
    /// With no time known, an unstamped pass is taken as good: the game
    /// refuses a dead one when it is raised.
    pub fn serves(&self, one: &str, other: &str, now: Option<i64>) -> bool {
        let named = self
            .towns
            .as_ref()
            .is_some_and(|(a, b)| (a == one && b == other) || (a == other && b == one));
        let live = match (self.expiry, now) {
            (Expiry::At(at), Some(now)) => at > now + MARGIN,
            (Expiry::At(_), None) => true,
            _ => false,
        };
        named && live
    }
}

/// Read the answer to `look #<pass>`. `None` when the lines are not a day
/// pass's.
pub(super) fn read_pass(lines: &[ChunkLine]) -> Option<Pass> {
    let mut pass: Option<Pass> = None;
    for line in lines {
        let text = line.text();
        if text.starts_with("Bold red block letters spelling out \"EXPIRED\"") {
            return Some(Pass {
                towns: None,
                expiry: Expiry::Stamped,
            });
        }
        if text.starts_with("Bold calligraphy states simply") {
            let (_, rest) = text.split_once("between the towns of ")?;
            let (towns, _) = rest.split_once(", commencing")?;
            let (one, other) = towns.split_once(" and ")?;
            pass = Some(Pass {
                towns: Some((one.to_owned(), other.to_owned())),
                expiry: Expiry::Unsaid,
            });
        } else if let (Some(read), Some(rest)) = (
            pass.as_mut(),
            text.strip_prefix("[Your pass will expire on "),
        ) {
            read.expiry = expiry_of(rest).map_or(Expiry::Unsaid, Expiry::At);
        }
    }
    pass
}

/// `Sun Sep 21 14:03:22 ET 2026.` as epoch seconds at UTC-5.
fn expiry_of(stated: &str) -> Option<i64> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mut words = stated.split_whitespace();
    let (_weekday, month, day, clock, zone, year) = (
        words.next()?,
        words.next()?,
        words.next()?,
        words.next()?,
        words.next()?,
        words.next()?,
    );
    (zone == "ET").then_some(())?;
    let month = i64::try_from(MONTHS.iter().position(|is| *is == month)?).ok()? + 1;
    let day: i64 = day.parse().ok()?;
    let year: i64 = year.split('.').next()?.parse().ok()?;
    let mut clock = clock.split(':').map(|part| part.parse::<i64>().ok());
    let (hour, minute, second) = (clock.next()??, clock.next()??, clock.next()??);
    // Days from the civil date (Howard Hinnant's algorithm).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hour * 3_600 + minute * 60 + second + 5 * 3_600)
}

/// The map's flag for a pass between these two towns, named as a pass
/// spells them: `day_pass:imt,wl`, the codes in alphabetical order.
pub(super) fn flag_for(one: &str, other: &str) -> Option<String> {
    let code = |name: &str| {
        TOWNS
            .iter()
            .find(|(_, town)| *town == name)
            .map(|(code, _)| *code)
    };
    let (mut first, mut second) = (code(one)?, code(other)?);
    if first > second {
        std::mem::swap(&mut first, &mut second);
    }
    (first != second).then(|| format!("day_pass:{first},{second}"))
}

/// The ids of the day passes a `look in` answer shows, each once.
pub(super) fn passes_in(lines: &[ChunkLine]) -> Vec<String> {
    let mut ids = Vec::new();
    for link in lines.iter().flat_map(ChunkLine::objects) {
        if let LinkKind::Exist { id, noun } = &link.kind
            && noun == "pass"
            && link.text.contains("day pass")
            && !ids.contains(id)
        {
            ids.push(id.clone());
        }
    }
    ids.truncate(MAX_PASSES);
    ids
}

/// The sack named `named` among what the walker carries, by upstream's four
/// ways of matching, in order: its id.
pub(super) fn sack_in(state: &GameState, named: &str) -> Option<String> {
    let lower = named.to_lowercase();
    let worn = || state.inventory_snapshot.on_person();
    let in_order = |name: &str| {
        let name = name.to_lowercase();
        let mut from = 0;
        lower.split(' ').all(|word| {
            name.get(from..)
                .and_then(|rest| rest.find(word))
                .is_some_and(|found| {
                    from += found + word.len();
                    true
                })
        })
    };
    worn()
        .find(|item| item.noun == named)
        .or_else(|| worn().find(|item| item.name == named))
        .or_else(|| worn().find(|item| item.name.to_lowercase().ends_with(&lower)))
        .or_else(|| worn().find(|item| in_order(&item.name)))
        .map(|item| item.id.clone())
}

#[cfg(test)]
mod tests {
    use hydra_protocol::frame::Link;

    use super::*;

    /// 2026-09-21 14:03:22 at UTC-5.
    const EXPIRES: i64 = 1_790_017_402;
    const CALLIGRAPHY: &str = "Bold calligraphy states simply, \"This pass entitles the original \
        purchaser to one (1) day of unlimited travel between the towns of Wehnimer's Landing and \
        Icemule Trace, commencing at the time of purchase.\"";
    const EXPIRY: &str = "[Your pass will expire on Mon Sep 21 14:03:22 ET 2026.]";
    const STAMPED: &str = "Bold red block letters spelling out \"EXPIRED\" appear to have been \
        stamped across the face and reverse of the pass.";

    fn lines(text: &[&str]) -> Vec<ChunkLine> {
        text.iter().map(|line| ChunkLine::plain(line)).collect()
    }

    fn pass_link(id: &str) -> Link {
        Link {
            kind: LinkKind::Exist {
                id: id.to_owned(),
                noun: "pass".to_owned(),
            },
            text: "Chronomage day pass".to_owned(),
            coord: None,
        }
    }

    #[test]
    fn reading_a_pass_says_its_towns_and_when_it_ends() {
        let read = read_pass(&lines(&["You see nothing unusual.", CALLIGRAPHY, EXPIRY]));
        assert_eq!(
            read,
            Some(Pass {
                towns: Some(("Wehnimer's Landing".into(), "Icemule Trace".into())),
                expiry: Expiry::At(EXPIRES),
            })
        );
        let pass = read.unwrap();
        assert!(pass.serves("Icemule Trace", "Wehnimer's Landing", Some(EXPIRES - 11)));
        assert!(!pass.serves("Icemule Trace", "Wehnimer's Landing", Some(EXPIRES - 10)));
        assert!(!pass.serves("Solhaven", "Wehnimer's Landing", Some(0)));
        assert!(pass.serves("Icemule Trace", "Wehnimer's Landing", None));
        let stamped = read_pass(&lines(&[STAMPED])).unwrap();
        assert!(!stamped.serves("Solhaven", "Icemule Trace", None));
        assert_eq!(read_pass(&lines(&["I could not find that."])), None);
        // A single-digit day is padded with a second space.
        assert_eq!(expiry_of("Thu Jan  1 00:00:00 ET 1970."), Some(18_000));
        assert_eq!(
            expiry_of("Thu Feb 29 12:00:00 ET 2024."),
            Some(1_709_226_000)
        );
        assert_eq!(expiry_of("Thu Jan  1 00:00:00 UTC 1970."), None);
    }

    #[test]
    fn the_flag_names_both_towns_in_alphabetical_order() {
        assert_eq!(
            flag_for("Wehnimer's Landing", "Icemule Trace").as_deref(),
            Some("day_pass:imt,wl")
        );
        assert_eq!(
            flag_for("Icemule Trace", "Wehnimer's Landing").as_deref(),
            Some("day_pass:imt,wl")
        );
        assert_eq!(
            flag_for("Solhaven", "Icemule Trace").as_deref(),
            Some("day_pass:imt,sol")
        );
        assert_eq!(flag_for("Solhaven", "Solhaven"), None);
        assert_eq!(flag_for("Solhaven", "Ta'Illistim"), None);
    }

    #[test]
    fn only_day_passes_are_found_in_the_sack_and_each_once() {
        let mut line = ChunkLine::plain("In the cloak you see a rock");
        for id in ["5", "5", "6"] {
            let mut run = ChunkLine::plain("Chronomage day pass").runs.runs.remove(0);
            run.link = Some(pass_link(id));
            line.runs.runs.push(run);
        }
        let mut other = ChunkLine::plain("hall pass").runs.runs.remove(0);
        other.link = Some(Link {
            text: "hall pass".into(),
            ..pass_link("9")
        });
        line.runs.runs.push(other);
        assert_eq!(passes_in(&[line]), vec!["5".to_owned(), "6".to_owned()]);
    }
}
