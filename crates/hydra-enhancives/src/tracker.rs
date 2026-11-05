//! Readings from lists, pure: what each list says that the last did not.
//!
//! The tracker keeps the last reading of every item by its name, since an
//! item's id changes with each login while its name stays. A list handed
//! to it yields a row for each item first seen or back after being gone, a
//! row for each charge lost, one for each charged-until time that moved,
//! and one for each item the list no longer has. The benefits switching on
//! or off yields a row for every item listed, so a rate can be counted
//! over the stretches they were on. A list that changes nothing yields
//! nothing.

use std::collections::BTreeMap;

use hydra_ledger::{EnhanciveEvent, EnhanciveReading, Stamp, Who};
use hydra_model::{Charges, EnhanciveItem, EnhanciveItems};

/// What is known of one item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Known {
    /// Where it was: `held` or `worn`.
    pub place: String,
    /// The noun a command targets it by, when the list linked it.
    pub noun: Option<String>,
    /// Charges left, for an item charged by count.
    pub current: Option<i64>,
    /// The most it holds, for an item charged by count.
    pub max: Option<i64>,
    /// When it is charged until, for an item charged by time.
    pub expires_at: Option<i64>,
    /// That time as the game wrote it.
    pub expires_said: Option<String>,
    /// Whether it was on the last list.
    pub listed: bool,
}

/// The tracker: whose readings, what is known of each item, and whether
/// the benefits are on.
#[derive(Clone, Debug)]
pub struct Tracker {
    who: Who,
    known: BTreeMap<String, Known>,
    active: Option<bool>,
}

impl Tracker {
    /// A tracker that knows nothing of `who`'s items yet.
    #[must_use]
    pub fn new(who: Who) -> Self {
        Self {
            who,
            known: BTreeMap::new(),
            active: None,
        }
    }

    /// What the ledger already holds, oldest first, replayed so the first
    /// list of a session is read against the last of the one before.
    pub fn knows(&mut self, rows: &[EnhanciveReading]) {
        for row in rows {
            self.active = row.active.or(self.active);
            let known = Known {
                place: row.place.clone(),
                noun: row.noun.clone(),
                current: row.current,
                max: row.max,
                expires_at: row.expires_at,
                expires_said: row.expires_said.clone(),
                listed: row.event != EnhanciveEvent::Gone,
            };
            self.known.insert(row.name.clone(), known);
        }
    }

    /// What is known of the item `name`.
    #[must_use]
    pub fn known(&self, name: &str) -> Option<&Known> {
        self.known.get(name)
    }

    /// Whether the benefits are on, as last said.
    #[must_use]
    pub const fn active(&self) -> Option<bool> {
        self.active
    }

    /// A list read at `stamp`: the rows it yields.
    pub fn listed(&mut self, items: &EnhanciveItems, stamp: Stamp) -> Vec<EnhanciveReading> {
        let mut rows = Vec::new();
        let mut seen: Vec<&str> = Vec::new();
        let listed = items
            .held
            .iter()
            .map(|item| ("held", item))
            .chain(items.worn.iter().map(|item| ("worn", item)));
        for (place, item) in listed {
            seen.push(item.name.as_str());
            let now = known_of(place, item);
            let event = match self.known.get(&item.name) {
                None => Some(EnhanciveEvent::Seen),
                Some(was) if !was.listed => Some(EnhanciveEvent::Seen),
                Some(was) => match (was.current, now.current) {
                    (Some(before), Some(after)) if after < before => Some(EnhanciveEvent::Lost),
                    (Some(before), Some(after)) if after > before => Some(EnhanciveEvent::Seen),
                    _ if was.expires_at != now.expires_at
                        || was.expires_said != now.expires_said =>
                    {
                        Some(EnhanciveEvent::Expiry)
                    }
                    _ => None,
                },
            };
            if let Some(event) = event {
                rows.push(self.row(&item.name, &now, event, stamp));
            }
            self.known.insert(item.name.clone(), now);
        }
        let gone: Vec<String> = self
            .known
            .iter()
            .filter(|(name, known)| known.listed && !seen.contains(&name.as_str()))
            .map(|(name, _)| name.clone())
            .collect();
        for name in gone {
            if let Some(known) = self.known.get_mut(&name) {
                known.listed = false;
                let known = known.clone();
                rows.push(self.row(&name, &known, EnhanciveEvent::Gone, stamp));
            }
        }
        rows
    }

    /// The benefits said `on` at `stamp`: a row for every item listed when
    /// that is news, none when it is what was known.
    pub fn active_said(&mut self, on: bool, stamp: Stamp) -> Vec<EnhanciveReading> {
        if self.active == Some(on) {
            return Vec::new();
        }
        self.active = Some(on);
        let event = if on {
            EnhanciveEvent::On
        } else {
            EnhanciveEvent::Off
        };
        self.known
            .iter()
            .filter(|(_, known)| known.listed)
            .map(|(name, known)| self.row(name, known, event, stamp))
            .collect()
    }

    /// The items at or under `charges` left, and those charged until a
    /// time within `days` of `now`: each with a line saying so.
    #[must_use]
    pub fn due(&self, charges: u32, days: u32, now: i64) -> Vec<(String, String)> {
        let within = now + i64::from(days) * 86_400;
        let mut due = Vec::new();
        for (name, known) in &self.known {
            if !known.listed {
                continue;
            }
            if let (Some(current), Some(max)) = (known.current, known.max)
                && current <= i64::from(charges)
            {
                due.push((
                    name.clone(),
                    format!("{name} has {current} of {max} charges left."),
                ));
            }
            if let Some(at) = known.expires_at
                && at <= within
            {
                let said = known.expires_said.clone().unwrap_or_default();
                let line = if at <= now {
                    format!("{name} ran out: it was charged until {said}.")
                } else {
                    format!(
                        "{name} is charged until {said}: {} left.",
                        hydra_report::duration(at - now)
                    )
                };
                due.push((name.clone(), line));
            }
        }
        due
    }

    fn row(
        &self,
        name: &str,
        known: &Known,
        event: EnhanciveEvent,
        stamp: Stamp,
    ) -> EnhanciveReading {
        EnhanciveReading {
            who: self.who.clone(),
            stamp,
            name: name.to_owned(),
            noun: known.noun.clone(),
            place: known.place.clone(),
            current: known.current,
            max: known.max,
            expires_at: known.expires_at,
            expires_said: known.expires_said.clone(),
            active: self.active,
            event,
        }
    }
}

/// What a list says of `item`, in `place`.
fn known_of(place: &str, item: &EnhanciveItem) -> Known {
    let (current, max, expires_at, expires_said) = match &item.charges {
        Charges::Count { current, max } => {
            (Some(i64::from(*current)), Some(i64::from(*max)), None, None)
        }
        Charges::Until { said, at } => (None, None, *at, Some(said.clone())),
        Charges::Permanent => (None, None, None, None),
    };
    Known {
        place: place.to_owned(),
        noun: item.noun.clone(),
        current,
        max,
        expires_at,
        expires_said,
        listed: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, charges: Charges) -> EnhanciveItem {
        EnhanciveItem {
            name: name.to_owned(),
            exist: None,
            noun: name.split_whitespace().last().map(str::to_owned),
            charges,
            hidden: false,
            tucked: false,
            depleted: false,
        }
    }

    fn count(current: u32, max: u32) -> Charges {
        Charges::Count { current, max }
    }

    fn list(worn: Vec<EnhanciveItem>) -> EnhanciveItems {
        EnhanciveItems {
            held: Vec::new(),
            worn,
            active: None,
            listed: true,
            ..EnhanciveItems::default()
        }
    }

    fn at(seconds: i64) -> Stamp {
        Stamp {
            at: seconds,
            game_time: None,
        }
    }

    fn events(rows: &[EnhanciveReading]) -> Vec<(String, EnhanciveEvent)> {
        rows.iter()
            .map(|row| (row.name.clone(), row.event))
            .collect()
    }

    #[test]
    fn a_list_yields_only_what_changed() {
        let mut tracker = Tracker::new(Who::new("prime", "Nisugi"));
        let first = tracker.listed(
            &list(vec![
                item("a long bow", count(6, 11)),
                item("a cloth necklace", count(0, 17)),
            ]),
            at(1_000),
        );
        assert_eq!(
            events(&first),
            [
                ("a long bow".to_owned(), EnhanciveEvent::Seen),
                ("a cloth necklace".to_owned(), EnhanciveEvent::Seen)
            ]
        );
        assert!(
            first[0].active.is_none(),
            "the list says nothing of on or off"
        );
        let same = tracker.listed(
            &list(vec![
                item("a long bow", count(6, 11)),
                item("a cloth necklace", count(0, 17)),
            ]),
            at(2_000),
        );
        assert!(same.is_empty(), "nothing changed");
        let lost = tracker.listed(&list(vec![item("a long bow", count(5, 11))]), at(3_000));
        assert_eq!(
            events(&lost),
            [
                ("a long bow".to_owned(), EnhanciveEvent::Lost),
                ("a cloth necklace".to_owned(), EnhanciveEvent::Gone)
            ]
        );
        assert_eq!(lost[0].current, Some(5));
        assert_eq!(lost[1].current, Some(0), "gone, as last seen");
        let back = tracker.listed(
            &list(vec![
                item("a long bow", count(11, 11)),
                item("a cloth necklace", count(0, 17)),
            ]),
            at(4_000),
        );
        assert_eq!(
            events(&back),
            [
                ("a long bow".to_owned(), EnhanciveEvent::Seen),
                ("a cloth necklace".to_owned(), EnhanciveEvent::Seen)
            ],
            "recharged, and back from the armoire"
        );
    }

    #[test]
    fn the_benefits_switching_rows_every_listed_item_once() {
        let mut tracker = Tracker::new(Who::new("prime", "Nisugi"));
        assert!(
            tracker.active_said(true, at(1)).is_empty(),
            "nothing listed yet"
        );
        assert_eq!(tracker.active(), Some(true));
        tracker.listed(&list(vec![item("a long bow", count(6, 11))]), at(2));
        assert!(tracker.active_said(true, at(3)).is_empty(), "already on");
        let off = tracker.active_said(false, at(4));
        assert_eq!(
            events(&off),
            [("a long bow".to_owned(), EnhanciveEvent::Off)]
        );
        assert_eq!(off[0].active, Some(false));
        let lost = tracker.listed(&list(vec![item("a long bow", count(5, 11))]), at(5));
        assert_eq!(
            lost[0].active,
            Some(false),
            "a row carries the state at its reading"
        );
    }

    #[test]
    fn an_expiry_moving_is_a_row_and_a_time_charged_item_is_due_within_the_days() {
        let mut tracker = Tracker::new(Who::new("prime", "Nisugi"));
        let until = |said: &str, at: i64| Charges::Until {
            said: said.to_owned(),
            at: Some(at),
        };
        tracker.listed(
            &list(vec![item(
                "a gilded locus",
                until("1/1/2027 00:00:00 CST", 1_798_000_000),
            )]),
            at(1_797_000_000),
        );
        let moved = tracker.listed(
            &list(vec![item(
                "a gilded locus",
                until("2/1/2027 00:00:00 CST", 1_800_000_000),
            )]),
            at(1_797_000_100),
        );
        assert_eq!(
            events(&moved),
            [("a gilded locus".to_owned(), EnhanciveEvent::Expiry)]
        );
        assert!(tracker.due(5, 7, 1_797_000_200).is_empty(), "a month off");
        let due = tracker.due(5, 7, 1_800_000_000 - 3600);
        assert_eq!(due.len(), 1);
        assert!(
            due[0]
                .1
                .contains("is charged until 2/1/2027 00:00:00 CST: 1h 00m left"),
            "{}",
            due[0].1
        );
        let out = tracker.due(5, 7, 1_800_000_001);
        assert!(
            out[0].1.starts_with("a gilded locus ran out"),
            "{}",
            out[0].1
        );
    }

    #[test]
    fn what_the_ledger_holds_is_the_baseline() {
        let mut tracker = Tracker::new(Who::new("prime", "Nisugi"));
        let mut fresh = Tracker::new(Who::new("prime", "Nisugi"));
        let rows = tracker.listed(&list(vec![item("a long bow", count(6, 11))]), at(1));
        let on = tracker.active_said(true, at(2));
        let mut all = rows;
        all.extend(on);
        fresh.knows(&all);
        assert_eq!(fresh.active(), Some(true));
        assert!(
            fresh
                .listed(&list(vec![item("a long bow", count(6, 11))]), at(3))
                .is_empty(),
            "the same list after a relog is no news"
        );
        let due = fresh.due(6, 7, 4);
        assert_eq!(
            due,
            [(
                "a long bow".to_owned(),
                "a long bow has 6 of 11 charges left.".to_owned()
            )]
        );
    }
}
