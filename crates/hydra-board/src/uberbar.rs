//! The Uberbar: one panel of what a hunter glances at, beside the injury
//! doll. Labels for the day (experience gained today, the rate an hour,
//! the last pulse, the room's number, today's silver and bounty points,
//! the Voln favor) and bars under them (the vitals, the next level, the
//! mind, the stance, the burden, the profession's resource, a sorcerer's
//! shadow essence, how far to the experience cap, the next ascension
//! point). Each row is on or off on the widget's page, and each bar's fill
//! is the theme's or a colour chosen there.
//!
//! The vitals, the mind, the stance, the burden, the next level, the
//! resources, the favor and the room are the model's. The day's numbers
//! are the ledger's: [`Facts`] read from it by whoever draws the panel, no
//! oftener than [`FACTS_EVERY`], so a frame never waits on the database.

use std::collections::BTreeMap;
use std::time::Duration;

use hydra_ledger::{Error, Reader, TransactionKind, Who};
use serde::{Deserialize, Serialize};

/// How often the day's numbers are read from the ledger at most.
pub const FACTS_EVERY: Duration = Duration::from_secs(10);

/// Total experience at the cap, against which the capped percent is said.
pub const CAP_EXPERIENCE: u64 = 7_572_500;

/// Which rows the panel shows, as chosen on its page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a switch on the page, and reads as one"
)]
pub struct UberbarLook {
    /// Today's experience gained.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub today: bool,
    /// The rate an hour, over today's pulses.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub per_hour: bool,
    /// What the last pulse brought.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub pulse: bool,
    /// The room's number.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub room: bool,
    /// Today's silver, in less out.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub silver: bool,
    /// Today's bounty points.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub bounty: bool,
    /// The Voln favor, when the character has any.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub favor: bool,
    /// The four vitals as bars.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub vitals: bool,
    /// How near the next ascension point.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub ascension: bool,
    /// How near the next level.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub next_level: bool,
    /// The mind's fill.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub mind: bool,
    /// The field experience, in numbers, on the mind's bar.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub field_experience: bool,
    /// The stance.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub stance: bool,
    /// The burden.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub encumbrance: bool,
    /// The profession's resource, this week and in all.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub resources: bool,
    /// A sorcerer's shadow essence, out of five.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shadow_essence: bool,
    /// How far to the experience cap, as a percent.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub percent_capped: bool,
    /// A colour chosen for a bar's fill, by the bar's key in [`BARS`]; a
    /// bar not here is filled in the theme's colour.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub colors: BTreeMap<String, Rgb>,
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
            today: true,
            per_hour: true,
            pulse: true,
            room: true,
            silver: true,
            bounty: true,
            favor: true,
            vitals: true,
            ascension: true,
            next_level: true,
            mind: true,
            field_experience: true,
            stance: true,
            encumbrance: true,
            resources: true,
            shadow_essence: false,
            percent_capped: true,
            colors: BTreeMap::new(),
        }
    }
}

/// Each bar a colour can be chosen for: its key, what a player calls it,
/// and a line of what it is. The vitals are four bars, so four keys.
pub const BARS: [(&str, &str, &str); 12] = [
    (
        "health",
        "Health bar",
        "The health bar's fill; empty, the theme's.",
    ),
    (
        "mana",
        "Mana bar",
        "The mana bar's fill; empty, the theme's.",
    ),
    (
        "stamina",
        "Stamina bar",
        "The stamina bar's fill; empty, the theme's.",
    ),
    (
        "spirit",
        "Spirit bar",
        "The spirit bar's fill; empty, the theme's.",
    ),
    (
        "ascension",
        "Ascension bar",
        "The next ascension point's fill; empty, the theme's level colour.",
    ),
    (
        "next_level",
        "Next level bar",
        "The next level's fill; empty, the theme's level colour.",
    ),
    (
        "mind",
        "Mind bar",
        "The mind's fill; empty, the theme's mind colour.",
    ),
    (
        "stance",
        "Stance bar",
        "The stance's fill; empty, the theme's stance colour.",
    ),
    (
        "encumbrance",
        "Encumbrance bar",
        "The burden's fill; empty, the theme's encumbrance colour.",
    ),
    (
        "resources",
        "Resources bars",
        "The profession's resource bars' fill; empty, the theme's mind colour.",
    ),
    (
        "shadow_essence",
        "Shadow essence bar",
        "The shadow essence's fill; empty, the theme's mana colour.",
    ),
    (
        "percent_capped",
        "Capped bar",
        "The way to the cap's fill; empty, the theme's level colour.",
    ),
];

/// What begins a page row that is a bar's colour, before the bar's key.
pub const COLOR_PREFIX: &str = "color:";

/// Each row, as the page names it: its key, what a player calls it, and a
/// line of what it is.
pub const ROWS: [(&str, &str, &str); 17] = [
    (
        "today",
        "Today",
        "Experience gained since midnight, Eastern.",
    ),
    (
        "per_hour",
        "AVG/Hr",
        "Experience an hour, over today's pulses.",
    ),
    ("pulse", "Pulse", "What the last pulse brought."),
    ("room", "Room", "The room's number."),
    (
        "silver",
        "Silver",
        "Today's silver, in less out, from the ledger.",
    ),
    (
        "bounty",
        "Bounty",
        "Today's bounty points, from the ledger.",
    ),
    (
        "favor",
        "Favor",
        "The Voln favor, when the character has any.",
    ),
    (
        "vitals",
        "Vitals",
        "Health, mana, stamina and spirit as bars.",
    ),
    (
        "ascension",
        "Ascension",
        "How near the next ascension point, and the points held.",
    ),
    ("next_level", "Next level", "How near the next level."),
    ("mind", "Mind", "How full the mind is."),
    (
        "field_experience",
        "Field experience on the mind",
        "The field experience held, in numbers, on the mind's bar.",
    ),
    ("stance", "Stance", "The stance."),
    ("encumbrance", "Encumbrance", "The burden."),
    (
        "resources",
        "Resources",
        "The profession's resource, this week and in all.",
    ),
    (
        "shadow_essence",
        "Shadow essence",
        "A sorcerer's shadow essence, out of five.",
    ),
    (
        "percent_capped",
        "Percent capped",
        "How far to the experience cap.",
    ),
];

impl UberbarLook {
    /// The switch the page's `key` names.
    fn switch(&mut self, key: &str) -> Option<&mut bool> {
        Some(match key {
            "today" => &mut self.today,
            "per_hour" => &mut self.per_hour,
            "pulse" => &mut self.pulse,
            "room" => &mut self.room,
            "silver" => &mut self.silver,
            "bounty" => &mut self.bounty,
            "favor" => &mut self.favor,
            "vitals" => &mut self.vitals,
            "ascension" => &mut self.ascension,
            "next_level" => &mut self.next_level,
            "mind" => &mut self.mind,
            "field_experience" => &mut self.field_experience,
            "stance" => &mut self.stance,
            "encumbrance" => &mut self.encumbrance,
            "resources" => &mut self.resources,
            "shadow_essence" => &mut self.shadow_essence,
            "percent_capped" => &mut self.percent_capped,
            _ => return None,
        })
    }

    /// Whether the row `key` names is on.
    #[must_use]
    pub fn shows(&self, key: &str) -> bool {
        self.clone().switch(key).is_some_and(|on| *on)
    }

    /// The row `key` names set `on`; or back to its own when `on` is none.
    ///
    /// # Errors
    ///
    /// A key that names no row.
    pub fn set(&mut self, key: &str, on: Option<bool>) -> Result<(), String> {
        let shown = on.unwrap_or_else(|| Self::default().shows(key));
        *self
            .switch(key)
            .ok_or_else(|| format!("The Uberbar has no row {key}."))? = shown;
        Ok(())
    }

    /// The colour chosen for the bar `bar` names; none, the theme's.
    #[must_use]
    pub fn color(&self, bar: &str) -> Option<Rgb> {
        self.colors.get(bar).copied()
    }

    /// The bar `bar` names filled in `color`; or the theme's again with
    /// none.
    ///
    /// # Errors
    ///
    /// A key that names no bar.
    pub fn set_color(&mut self, bar: &str, color: Option<Rgb>) -> Result<(), String> {
        if !BARS.iter().any(|(key, _, _)| *key == bar) {
            return Err(format!("The Uberbar has no bar {bar}."));
        }
        match color {
            Some(color) => self.colors.insert(bar.to_owned(), color),
            None => self.colors.remove(bar),
        };
        Ok(())
    }

    /// Whether any of the day's numbers is shown, so the ledger is read.
    #[must_use]
    pub const fn wants_facts(&self) -> bool {
        self.today || self.per_hour || self.pulse || self.silver || self.bounty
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
    fn every_row_switches_and_the_default_writes_nothing() {
        let mut look = UberbarLook::default();
        for (key, _, _) in ROWS {
            let was = look.shows(key);
            look.set(key, Some(!was)).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(look.shows(key), !was, "{key}");
            look.set(key, None).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(look.shows(key), was, "{key}");
        }
        assert!(look.set("doll", Some(true)).is_err());
        let written = serde_json::to_string(&look).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(written, "{}", "every default row is left out of the file");
    }

    #[test]
    fn every_bar_takes_a_colour_and_gives_it_back() {
        let mut look = UberbarLook::default();
        for (bar, _, _) in BARS {
            assert_eq!(look.color(bar), None, "{bar} starts as the theme's");
            look.set_color(bar, Some([1, 2, 3]))
                .unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(look.color(bar), Some([1, 2, 3]), "{bar}");
            let written = serde_json::to_string(&look).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(written, format!("{{\"colors\":{{\"{bar}\":[1,2,3]}}}}"));
            look.set_color(bar, None).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(look.color(bar), None, "{bar} back to the theme's");
        }
        assert!(
            look.set_color("favor", Some([0, 0, 0])).is_err(),
            "favor is a label"
        );
        let written = serde_json::to_string(&look).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(written, "{}", "no colour chosen writes nothing");
    }

    #[test]
    fn numbers_are_grouped() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(1234), "1,234");
        assert_eq!(grouped(-1_234_567), "-1,234,567");
    }
}
