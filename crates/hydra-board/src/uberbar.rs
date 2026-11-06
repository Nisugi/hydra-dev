//! The Uberbar: one panel of what a hunter glances at, beside the injury
//! doll. Labels for the day (experience gained today, the rate an hour,
//! the last pulse, the room's number, today's silver and bounty points,
//! the Voln favor) and bars under them (the vitals, the next level, the
//! mind, the stance, the burden, the profession's resource, a sorcerer's
//! shadow essence, how far to the experience cap, the next ascension
//! point). Each row has a look of its own on the widget's page: on or
//! off, its label, its colours, and a bar's fill, the theme's or chosen
//! there, or by how full it is.
//!
//! The vitals, the mind, the stance, the burden, the next level, the
//! resources, the favor and the room are the model's. The day's numbers
//! are the ledger's: [`Facts`] read from it by whoever draws the panel, no
//! oftener than [`FACTS_EVERY`], so a frame never waits on the database.

use std::collections::BTreeMap;
use std::time::Duration;

use hydra_ledger::{Error, Reader, TransactionKind, Who};
use serde::{Deserialize, Serialize};

use crate::rows::{RowLook, RowLooks};

/// How often the day's numbers are read from the ledger at most.
pub const FACTS_EVERY: Duration = Duration::from_secs(10);

/// Total experience at the cap, against which the capped percent is said.
pub const CAP_EXPERIENCE: u64 = 7_572_500;

/// The panel's look, as chosen on its page: each row's look
/// (`crate::rows`), its own way being shown, saying what the row says;
/// and whether the field experience is said on the mind's bar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Written")]
pub struct UberbarLook {
    /// The field experience, in numbers, on the mind's bar.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub field_experience: bool,
    /// Each row's look, by its key in [`ROWS`].
    #[serde(default, skip_serializing_if = "RowLooks::is_unset")]
    pub rows: RowLooks,
}

/// The look as a layout file writes it, or once wrote it: a switch a row
/// and a colour a bar, which are read in as the rows' looks.
#[derive(Default, Deserialize)]
struct Written {
    #[serde(default = "yes")]
    field_experience: bool,
    #[serde(default)]
    rows: RowLooks,
    #[serde(flatten)]
    switches: BTreeMap<String, bool>,
    #[serde(default)]
    colors: BTreeMap<String, Rgb>,
}

impl From<Written> for UberbarLook {
    fn from(written: Written) -> Self {
        let mut rows = written.rows;
        for (key, on) in written.switches {
            let keys: &[&str] = if key == "vitals" {
                &["health", "mana", "stamina", "spirit"]
            } else if ROWS.iter().any(|(each, ..)| *each == key) {
                &[key.as_str()]
            } else {
                continue;
            };
            for key in keys {
                let row = rows.rows.entry((*key).to_owned()).or_default();
                row.shown.get_or_insert(on);
            }
        }
        for (key, color) in written.colors {
            if ROWS.iter().any(|(each, _, _, bar)| *each == key && *bar) {
                let row = rows.rows.entry(key).or_default();
                row.color.get_or_insert(color);
            }
        }
        rows.rows.retain(|_, row| *row != RowLook::default());
        Self {
            field_experience: written.field_experience,
            rows,
        }
    }
}

/// A colour as red, green and blue, each 0 to 255.
pub type Rgb = [u8; 3];

const fn yes() -> bool {
    true
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if takes a reference"
)]
fn is_yes(on: &bool) -> bool {
    *on
}

impl Default for UberbarLook {
    fn default() -> Self {
        Self {
            field_experience: true,
            rows: RowLooks::default(),
        }
    }
}

/// Each row, as the page names it: its key, what a player calls it, a
/// line of what it is, and whether it is a bar. The day's numbers first,
/// then the bars.
pub const ROWS: [(&str, &str, &str, bool); 19] = [
    (
        "today",
        "Today",
        "Experience gained since midnight, Eastern.",
        false,
    ),
    (
        "per_hour",
        "AVG/Hr",
        "Experience an hour, over today's pulses.",
        false,
    ),
    ("pulse", "Pulse", "What the last pulse brought.", false),
    ("room", "Room", "The room's number.", false),
    (
        "silver",
        "Silver",
        "Today's silver, in less out, from the ledger.",
        false,
    ),
    (
        "bounty",
        "Bounty",
        "Today's bounty points, from the ledger.",
        false,
    ),
    (
        "favor",
        "Favor",
        "The Voln favor, when the character has any.",
        false,
    ),
    ("health", "Health", "Health, as a bar.", true),
    ("mana", "Mana", "Mana, as a bar.", true),
    ("stamina", "Stamina", "Stamina, as a bar.", true),
    ("spirit", "Spirit", "Spirit, as a bar.", true),
    (
        "ascension",
        "Ascension",
        "How near the next ascension point, and the points held.",
        true,
    ),
    ("next_level", "Next level", "How near the next level.", true),
    ("mind", "Mind", "How full the mind is.", true),
    ("stance", "Stance", "The stance.", true),
    ("encumbrance", "Encumbrance", "The burden.", true),
    (
        "resources",
        "Resources",
        "The profession's resource, this week and in all, side by side.",
        true,
    ),
    (
        "shadow_essence",
        "Shadow essence",
        "A sorcerer's shadow essence, out of five, when the character has any.",
        true,
    ),
    (
        "percent_capped",
        "Percent capped",
        "How far to the experience cap.",
        true,
    ),
];

/// The page's sections: the row each begins at, and its name.
pub const SECTIONS: [(&str, &str); 2] = [("today", "The day's numbers"), ("health", "Bars")];

/// The page's key for the field experience on the mind's bar.
pub const FIELD_EXPERIENCE: &str = "field_experience";

impl UberbarLook {
    /// Whether the row `key` names is shown.
    #[must_use]
    pub fn shows(&self, key: &str) -> bool {
        self.rows.of(key).shown
    }

    /// Whether any of the day's numbers is shown, so the ledger is read.
    #[must_use]
    pub fn wants_facts(&self) -> bool {
        ["today", "per_hour", "pulse", "silver", "bounty"]
            .iter()
            .any(|key| self.shows(key))
    }
}

/// The day's numbers, read from the ledger.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// Experience and ascension experience gained since midnight.
    pub today: i64,
    /// Experience an hour, over today's pulses, by the time spent absorbing.
    pub per_hour: i64,
    /// What the last pulse brought, experience and ascension together.
    pub pulse: i64,
    /// Today's silver: income less outgo, as the ledger has it.
    pub silver: i64,
    /// Today's bounty points.
    pub bounty: i64,
}

impl Facts {
    /// The day's numbers for `who` at `now`, read from `reader`.
    ///
    /// # Errors
    ///
    /// The ledger cannot be read.
    pub fn read(reader: &Reader, who: &Who, now: i64) -> Result<Self, Error> {
        let pulses = reader.pulses(who, hydra_exp::report::day_start(now), now + 1)?;
        let today = hydra_exp::report::Totals::of(&pulses).map_or(0, |totals| totals.total());
        let (per_hour, _, _) = hydra_exp::report::rate(&pulses);
        let pulse = reader
            .last_pulses(who, 1)?
            .first()
            .map_or(0, |last| last.exp_gained + last.axp_gained);
        let day = hydra_net::eastern::format(hydra_net::eastern::date(now));
        let sums = reader.transaction_sums(who, &day)?;
        let total = |picks: fn(TransactionKind) -> bool| -> i64 {
            sums.iter()
                .filter(|(kind, _)| picks(*kind))
                .map(|(_, amount)| amount)
                .sum()
        };
        let bounty = sums
            .iter()
            .filter(|(kind, _)| *kind == TransactionKind::Bounty)
            .map(|(_, amount)| amount)
            .sum();
        Ok(Self {
            today,
            per_hour,
            pulse,
            silver: total(TransactionKind::is_income) - total(TransactionKind::is_outgo),
            bounty,
        })
    }
}

/// A number with its thousands marked, as the labels say them.
#[must_use]
pub fn grouped(n: i64) -> String {
    let digits = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 {
        out.insert(0, '-');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_is_shown_until_its_look_says_and_the_default_writes_nothing() {
        let mut look = UberbarLook::default();
        for (key, ..) in ROWS {
            assert!(look.shows(key), "{key}");
        }
        assert!(look.wants_facts());
        let written = serde_json::to_string(&look).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(written, "{}", "the default is left out of the file");
        let rgb = |_: &str| None;
        for key in ["today", "per_hour", "pulse", "silver", "bounty"] {
            look.rows
                .set(&format!("row:{key}:shown"), Some("off"), rgb)
                .unwrap_or_else(|e| panic!("{e}"));
        }
        assert!(!look.wants_facts(), "no day's number shown, no ledger read");
    }

    /// A layout written before the rows had looks: a switch a row and a
    /// colour a bar, read in as the rows' looks; the vitals switch as four
    /// rows'.
    #[test]
    fn an_old_file_is_read_as_the_rows_looks() {
        let look: UberbarLook = serde_json::from_str(
            r#"{"vitals":false,"room":false,"shadow_essence":true,"field_experience":false,
                "colors":{"mind":[1,2,3],"favor":[4,5,6]}}"#,
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert!(!look.field_experience);
        for key in ["health", "mana", "stamina", "spirit", "room"] {
            assert!(!look.shows(key), "{key}");
        }
        assert!(look.shows("shadow_essence") && look.shows("today"));
        assert_eq!(look.rows.of("mind").color, Some([1, 2, 3]));
        assert_eq!(look.rows.of("favor").color, None, "a label has no bar");
        let written = serde_json::to_string(&look).unwrap_or_else(|e| panic!("{e}"));
        assert!(
            written.contains(r#""rows":{"rows":{"health":{"shown":false}"#),
            "{written}"
        );
        assert!(
            !written.contains("vitals"),
            "written in the new shape: {written}"
        );
        let again: UberbarLook = serde_json::from_str(&written).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(again, look);
    }

    #[test]
    fn numbers_are_grouped() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(1234), "1,234");
        assert_eq!(grouped(-1_234_567), "-1,234,567");
    }
}
