//! The enhancive items held and worn, from `inventory enhancive list`, and
//! whether their benefits are on.
//!
//! The list names each item with what charges it: a count out of a most,
//! as `(6/11 charges)`; a time, as `(charged until 12/20/2026 19:10:16
//! CST)`; or nothing, a permanent one. After that an item may be marked
//! `(hidden)`, `(tucked)` or `(depleted)`, in any order.
//! The report comes in two parts, held then worn, each either its items or
//! a line saying there are none; a chunk is read as the list only when both
//! parts are in it, so half a report never replaces a whole one.
//!
//! Whether the items' benefits are on is said by `inventory enhancive on`,
//! `off` and the bare `inventory enhancive`, and the lines are read wherever
//! they come: an item loses a charge only while the benefits are on and the
//! item is worn, which is what a rate is counted over.
//!
//! A potion poured on an item charges it, said one of two ways: a short
//! potion's for so many seconds of in-game time, `[Your badge has 14,400
//! seconds out of a possible 14,400 seconds of in-game time.]`; a long
//! one's until a time, `[Your puppies will be charged until 12/25/2026
//! 15:37:19 CST.]`; a locus's oil, `[Your locus will not lose charges
//! until 5/12/2027 22:09:26 CDT.]`. The confirm line before a potion
//! names the item whole; an oil has none.
//! The pour is kept as the last one; the list after it says what the game
//! holds the item charged until.

use serde::{Deserialize, Serialize};

use crate::state::lines::ChunkLine;

/// What charges an enhancive item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Charges {
    /// So many charges left of so many.
    Count {
        /// Charges left.
        current: u32,
        /// The most it holds.
        max: u32,
    },
    /// Charged until a time.
    Until {
        /// The time as the game wrote it: `12/20/2026 19:10:16 CST`.
        said: String,
        /// That time as seconds since the epoch, when its zone is one the
        /// game is known to write; none, the words alone.
        at: Option<i64>,
    },
    /// No charges: permanent.
    Permanent,
}

/// One enhancive item on the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnhanciveItem {
    /// The item as the game names it, article and all, without what charges
    /// it: `a scorched glowbark long bow`.
    pub name: String,
    /// Its wire id, when the line links it.
    pub exist: Option<String>,
    /// The noun a command targets it by, when the line links it.
    pub noun: Option<String>,
    /// What charges it.
    pub charges: Charges,
    /// Marked `(hidden)`.
    pub hidden: bool,
    /// Marked `(tucked)`.
    pub tucked: bool,
    /// Marked `(depleted)`: out of charges and not recharged.
    pub depleted: bool,
}

/// What a pour charged an item with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Charged {
    /// So many seconds of in-game time, of so many at most.
    Seconds {
        /// Seconds of in-game time it is charged for now.
        seconds: u32,
        /// The most it can hold.
        max: u32,
    },
    /// Until a time.
    Until {
        /// The time as the game wrote it.
        said: String,
        /// That time as seconds since the epoch, when its zone is known.
        at: Option<i64>,
    },
}

/// A potion poured on an item: what the game said it charged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Poured {
    /// The item as the confirm line named it, article and all, when that
    /// line was seen: `a veniom-bound witchwood badge`.
    pub name: Option<String>,
    /// The item's noun, as the pour line says it: `badge`.
    pub noun: String,
    /// What it was charged with.
    pub charged: Charged,
}

/// Every enhancive item held and worn, and whether their benefits are on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnhanciveItems {
    /// The items held, in the list's order.
    pub held: Vec<EnhanciveItem>,
    /// The items worn, in the list's order.
    pub worn: Vec<EnhanciveItem>,
    /// Whether the benefits are on; none until the game has said.
    pub active: Option<bool>,
    /// Whether a list has been read.
    pub listed: bool,
    /// The last potion poured on an item, as the game said it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_poured: Option<Poured>,
    /// The item the game asked to confirm charging, named whole, until the
    /// pour line that follows takes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub charging: Option<String>,
}

/// What the list's opening lines say of a part.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Held,
    Worn,
}

impl EnhanciveItems {
    /// Every item, held then worn.
    pub fn all(&self) -> impl Iterator<Item = &EnhanciveItem> {
        self.held.iter().chain(self.worn.iter())
    }

    /// The list read out of a chunk's lines: none when the chunk does not
    /// hold both parts.
    #[must_use]
    pub fn read(lines: &[ChunkLine]) -> Option<(Vec<EnhanciveItem>, Vec<EnhanciveItem>)> {
        let mut held = None;
        let mut worn = None;
        let mut open: Option<Part> = None;
        for line in lines {
            let text = line.text();
            let trimmed = text.trim_end();
            match trimmed {
                "You are holding the following enhancive items:" => {
                    held = Some(Vec::new());
                    open = Some(Part::Held);
                    continue;
                }
                "You are not holding any enhancive items." => {
                    held = Some(Vec::new());
                    open = None;
                    continue;
                }
                "You are wearing the following enhancive items:" => {
                    worn = Some(Vec::new());
                    open = Some(Part::Worn);
                    continue;
                }
                "You are not wearing any enhancive items." => {
                    worn = Some(Vec::new());
                    open = None;
                    continue;
                }
                _ => {}
            }
            let Some(part) = open else { continue };
            if !text.starts_with("  ") || trimmed.trim().is_empty() {
                open = None;
                continue;
            }
            let Some(item) = item_line(line) else {
                continue;
            };
            let into = match part {
                Part::Held => held.as_mut(),
                Part::Worn => worn.as_mut(),
            };
            if let Some(into) = into {
                into.push(item);
            }
        }
        Some((held?, worn?))
    }

    /// The item the game asks to confirm charging, named whole: `[Please
    /// repeat your command within 30 seconds to confirm that you wish to
    /// temporarily charge a veniom-bound witchwood badge.]`
    #[must_use]
    pub fn charging_line(text: &str) -> Option<String> {
        let text = text.trim();
        let rest = text.strip_prefix("[Please repeat your command within ")?;
        let (_, named) = rest.split_once("you wish to temporarily charge ")?;
        let named = named.trim_end_matches(']').trim_end_matches('.').trim();
        (!named.is_empty()).then(|| named.to_owned())
    }

    /// A potion poured, as the game states what it charged: `[Your badge
    /// has 14,400 seconds out of a possible 14,400 seconds of in-game
    /// time.]`, `[Your puppies will be charged until 12/25/2026 15:37:19
    /// CST.]` or `[Your locus will not lose charges until 5/12/2027
    /// 22:09:26 CDT.]`: its noun, and what it was charged with.
    #[must_use]
    pub fn pour_line(text: &str) -> Option<(String, Charged)> {
        let text = text.trim().strip_prefix("[Your ")?;
        let until = text
            .split_once(" will be charged until ")
            .or_else(|| text.split_once(" will not lose charges until "));
        if let Some((noun, rest)) = until {
            let said = rest.trim_end_matches(']').trim_end_matches('.').trim();
            if said.is_empty() {
                return None;
            }
            return Some((
                noun.to_owned(),
                Charged::Until {
                    said: said.to_owned(),
                    at: expiry(said),
                },
            ));
        }
        let (noun, rest) = text.split_once(" has ")?;
        let (seconds, rest) = rest.split_once(" seconds out of a possible ")?;
        let (max, _) = rest.split_once(" seconds of in-game time")?;
        let count = |n: &str| n.replace(',', "").parse::<u32>().ok();
        Some((
            noun.to_owned(),
            Charged::Seconds {
                seconds: count(seconds)?,
                max: count(max)?,
            },
        ))
    }

    /// Whether `text` says the benefits are on or off; none when it says
    /// neither.
    #[must_use]
    pub fn active_line(text: &str) -> Option<bool> {
        const ON: [&str; 5] = [
            "You are now accepting the benefits of your enhancive inventory items.",
            "You are already accepting the benefits of any and all enhancive items in your inventory.",
            "You cannot turn off enhancives while in combat.",
            "You are currently accepting the benefits of any and all enhancive items in your inventory.",
            "You concentrate, but nothing seems to happen.",
        ];
        const OFF: [&str; 3] = [
            "You are no longer accepting the benefits of your enhancive inventory items.",
            "You already are not accepting the benefits of any enhancive items in your inventory.",
            "You are not currently accepting the benefit of any enhancive items in your inventory.",
        ];
        let text = text.trim();
        if ON.contains(&text) {
            Some(true)
        } else if OFF.contains(&text) {
            Some(false)
        } else {
            None
        }
    }
}

/// One item line of the list, which begins with two spaces: the item, what
/// charges it, and whether it is hidden.
fn item_line(line: &ChunkLine) -> Option<EnhanciveItem> {
    let text = line.text();
    let mut name = text.trim().to_owned();
    let (mut hidden, mut tucked, mut depleted) = (false, false, false);
    loop {
        let (before, mark) = match name.rsplit_once(" (") {
            Some((before, after)) if after.ends_with(')') => {
                (before, after[..after.len() - 1].to_owned())
            }
            _ => break,
        };
        let flag = match mark.as_str() {
            "hidden" => &mut hidden,
            "tucked" => &mut tucked,
            "depleted" => &mut depleted,
            _ => break,
        };
        *flag = true;
        name = before.trim_end().to_owned();
    }
    let charges = match name.rsplit_once(" (") {
        Some((before, after)) if after.ends_with(')') => {
            let inside = &after[..after.len() - 1];
            match charges_of(inside) {
                Some(charges) => {
                    name = before.to_owned();
                    charges
                }
                None => Charges::Permanent,
            }
        }
        _ => Charges::Permanent,
    };
    if name.is_empty() {
        return None;
    }
    let object = line.objects().next();
    let (exist, noun) = match object.map(|object| &object.kind) {
        Some(hydra_protocol::frame::LinkKind::Exist { id, noun }) => {
            (Some(id.clone()), Some(noun.clone()))
        }
        _ => (None, None),
    };
    Some(EnhanciveItem {
        name,
        exist,
        noun,
        charges,
        hidden,
        tucked,
        depleted,
    })
}

/// What is inside an item line's last parentheses, as charges: `6/11
/// charges` or `charged until 12/20/2026 19:10:16 CST`.
fn charges_of(inside: &str) -> Option<Charges> {
    if let Some(count) = inside.strip_suffix(" charges") {
        let (current, max) = count.split_once('/')?;
        return Some(Charges::Count {
            current: current.trim().parse().ok()?,
            max: max.trim().parse().ok()?,
        });
    }
    let said = inside.strip_prefix("charged until ")?.trim();
    Some(Charges::Until {
        said: said.to_owned(),
        at: expiry(said),
    })
}

/// The zones the game writes a time in, and their offsets from UTC in
/// seconds.
const ZONES: [(&str, i64); 15] = [
    ("EST", -5 * 3600),
    ("EDT", -4 * 3600),
    ("CST", -6 * 3600),
    ("CDT", -5 * 3600),
    ("MST", -7 * 3600),
    ("MDT", -6 * 3600),
    ("PST", -8 * 3600),
    ("PDT", -7 * 3600),
    ("AST", -4 * 3600),
    ("ADT", -3 * 3600),
    ("HST", -10 * 3600),
    ("AKST", -9 * 3600),
    ("AKDT", -8 * 3600),
    ("UTC", 0),
    ("GMT", 0),
];

/// `12/20/2026 19:10:16 CST` as seconds since the epoch; none when it is
/// not that shape or its zone is not one of `ZONES`.
#[must_use]
pub fn expiry(said: &str) -> Option<i64> {
    let mut words = said.split_whitespace();
    let (date, time, zone) = (words.next()?, words.next()?, words.next()?);
    if words.next().is_some() {
        return None;
    }
    let offset = ZONES.iter().find(|(name, _)| *name == zone)?.1;
    let mut date = date.split('/');
    let (month, day, year) = (
        date.next()?.parse::<i64>().ok()?,
        date.next()?.parse::<i64>().ok()?,
        date.next()?.parse::<i64>().ok()?,
    );
    let mut time = time.split(':');
    let (hour, minute, second) = (
        time.next()?.parse::<i64>().ok()?,
        time.next()?.parse::<i64>().ok()?,
        time.next()?.parse::<i64>().ok()?,
    );
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    let days = days_from_civil(year, month, day);
    Some(days * 86_400 + hour * 3600 + minute * 60 + second - offset)
}

/// Days since 1970-01-01 of a proleptic Gregorian date.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_index = (month + 9) % 12;
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

impl super::Character {
    /// Fold a chunk's `inventory enhancive list`, and any line saying the
    /// benefits are on or off: whether anything changed.
    pub(super) fn consume_enhancive_items(&mut self, lines: &[ChunkLine]) -> bool {
        let mut changed = false;
        for line in lines {
            let text = line.text();
            if let Some(active) = EnhanciveItems::active_line(&text) {
                changed |= self.enhancive_items.active != Some(active);
                self.enhancive_items.active = Some(active);
            }
            if let Some(named) = EnhanciveItems::charging_line(&text) {
                self.enhancive_items.charging = Some(named);
            }
            if let Some((noun, charged)) = EnhanciveItems::pour_line(&text) {
                let name = self.enhancive_items.charging.take();
                self.enhancive_items.last_poured = Some(Poured {
                    name,
                    noun,
                    charged,
                });
                changed = true;
            }
        }
        if let Some((held, worn)) = EnhanciveItems::read(lines) {
            changed |= !self.enhancive_items.listed
                || self.enhancive_items.held != held
                || self.enhancive_items.worn != worn;
            self.enhancive_items.held = held;
            self.enhancive_items.worn = worn;
            self.enhancive_items.listed = true;
            self.taught.insert(super::snapshot::Group::Enhancives);
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_expiry_is_read_in_its_zone() {
        // 2026-12-20 19:10:16 CST is 2026-12-21 01:10:16 UTC.
        assert_eq!(expiry("12/20/2026 19:10:16 CST"), Some(1_797_815_416));
        // The same clock reading an hour earlier in CDT.
        assert_eq!(expiry("4/12/2027 22:09:26 CDT"), Some(1_807_585_766));
        assert_eq!(expiry("1/1/1970 00:00:00 UTC"), Some(0));
        assert_eq!(expiry("12/20/2026 19:10:16 XYZ"), None);
        assert_eq!(expiry("soon"), None);
    }

    #[test]
    fn half_a_list_is_no_list() {
        let lines = [
            ChunkLine::plain("You are wearing the following enhancive items:"),
            ChunkLine::plain("  a cloth necklace (0/17 charges)"),
        ];
        assert_eq!(EnhanciveItems::read(&lines), None);
        let lines = [
            ChunkLine::plain("You are not holding any enhancive items."),
            ChunkLine::plain(""),
            ChunkLine::plain("You are wearing the following enhancive items:"),
            ChunkLine::plain("  a cloth necklace (0/17 charges)"),
            ChunkLine::plain("  a pallid jade green dragonfly tattoo"),
            ChunkLine::plain("  some coal black boots (0/50 charges) (tucked) (depleted)"),
            ChunkLine::plain(
                "  a shackled and distraught elven wizard tattoo (charged until 12/20/2026 19:10:16 CST) (hidden)",
            ),
            ChunkLine::plain(""),
            ChunkLine::plain("(Items: 4)"),
        ];
        let (held, worn) = EnhanciveItems::read(&lines).unwrap_or_else(|| panic!("a list"));
        assert!(held.is_empty());
        assert_eq!(worn.len(), 4);
        assert_eq!(worn[0].name, "a cloth necklace");
        assert_eq!(
            worn[0].charges,
            Charges::Count {
                current: 0,
                max: 17
            }
        );
        assert_eq!(worn[1].charges, Charges::Permanent);
        assert_eq!(worn[1].name, "a pallid jade green dragonfly tattoo");
        let boots = &worn[2];
        assert_eq!(boots.name, "some coal black boots");
        assert!(boots.tucked && boots.depleted && !boots.hidden);
        assert_eq!(
            boots.charges,
            Charges::Count {
                current: 0,
                max: 50
            }
        );
        assert!(worn[3].hidden);
        assert_eq!(
            worn[3].name,
            "a shackled and distraught elven wizard tattoo"
        );
        assert!(matches!(
            &worn[3].charges,
            Charges::Until { at: Some(_), .. }
        ));
    }

    #[test]
    fn a_pour_names_the_item_and_its_seconds() {
        assert_eq!(
            EnhanciveItems::charging_line(
                "[Please repeat your command within 30 seconds to confirm that you wish to temporarily charge a veniom-bound witchwood badge.]"
            ),
            Some("a veniom-bound witchwood badge".to_owned())
        );
        assert_eq!(
            EnhanciveItems::pour_line(
                "[Your badge has 14,400 seconds out of a possible 14,400 seconds of in-game time.]"
            ),
            Some((
                "badge".to_owned(),
                Charged::Seconds {
                    seconds: 14_400,
                    max: 14_400
                }
            ))
        );
        assert_eq!(
            EnhanciveItems::pour_line(
                "[Your locus will not lose charges until 5/12/2027 22:09:26 CDT.]"
            ),
            Some((
                "locus".to_owned(),
                Charged::Until {
                    said: "5/12/2027 22:09:26 CDT".to_owned(),
                    at: expiry("5/12/2027 22:09:26 CDT"),
                }
            ))
        );
        assert_eq!(
            EnhanciveItems::pour_line(
                "[Your puppies will be charged until 12/25/2026 15:37:19 CST.]"
            ),
            Some((
                "puppies".to_owned(),
                Charged::Until {
                    said: "12/25/2026 15:37:19 CST".to_owned(),
                    at: expiry("12/25/2026 15:37:19 CST"),
                }
            ))
        );
        assert_eq!(
            EnhanciveItems::pour_line("[Your badge has no charge.]"),
            None
        );
        assert_eq!(
            EnhanciveItems::charging_line("Please repeat yourself."),
            None
        );
    }

    #[test]
    fn the_benefit_lines_say_on_or_off() {
        assert_eq!(
            EnhanciveItems::active_line(
                "You are not currently accepting the benefit of any enhancive items in your inventory."
            ),
            Some(false)
        );
        assert_eq!(
            EnhanciveItems::active_line(
                "You are now accepting the benefits of your enhancive inventory items."
            ),
            Some(true)
        );
        assert_eq!(
            EnhanciveItems::active_line("You are wearing a cloak."),
            None
        );
    }
}
