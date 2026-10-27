//! Effect chips: a chip is a small summary of the effects it gathers, a
//! mark and a few words, coloured by how soon the first of them runs out.
//! Each chip is a widget of its own, shaped by the player: which of the
//! game's lists it gathers, whether the player's own timers and the
//! effects tracked as missing, and any effect by name, so one spell can be
//! a chip. The window and the page draw the same chips from the same
//! layout file; the gathering here is what both show.

use std::collections::BTreeMap;
use std::path::Path;

use hydra_model::GameState;
use hydra_model::state::custom_timers::List;
use serde::{Deserialize, Serialize};

/// Under this many seconds left, a chip is critical, by default.
pub const CRITICAL_SECONDS: u32 = 30;
/// Under this many seconds left, a chip warns, by default.
pub const WARN_SECONDS: u32 = 120;

/// What a chip says beside its mark.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Says {
    /// How many are up, and the soonest to run out as a clock.
    #[default]
    Count,
    /// The soonest to run out, as a clock.
    Soonest,
    /// The soonest to run out, by name, with its clock.
    Name,
}

impl Says {
    /// Every way, in the order a page lists them.
    pub const ALL: [Says; 3] = [Says::Count, Says::Soonest, Says::Name];

    /// As a layout file writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Says::Count => "count",
            Says::Soonest => "soonest",
            Says::Name => "name",
        }
    }
}

/// What a chip does with nothing to show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Empty {
    /// Not drawn at all.
    #[default]
    Hidden,
    /// Drawn with a count of none.
    Zero,
}

/// How urgently a chip is coloured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// Nothing soon.
    Plain,
    /// The soonest is under the warn seconds.
    Warn,
    /// The soonest is under the critical seconds.
    Critical,
}

/// One chip, as the layout file keeps it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chip {
    /// What the player calls it; the widget's title.
    pub name: String,
    /// The game's lists it gathers, by their dialog ids: `Active Spells`,
    /// `Buffs`, `Debuffs`, `Cooldowns`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lists: Vec<String>,
    /// The player's own timers, the ones filed with no game list.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub timers: bool,
    /// The effects tracked as missing that are not up.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub missing: bool,
    /// Effects by name or number, from any list: `640`, `Barkskin`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub named: Vec<String>,
    /// The mark before the words: a symbol or an emoji.
    #[serde(default)]
    pub mark: String,
    /// Its colour; none, the theme's accent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    /// What it says beside the mark.
    #[serde(default, skip_serializing_if = "is_default_says")]
    pub says: Says,
    /// Under this many seconds left on the soonest, it warns.
    #[serde(default = "warn_seconds", skip_serializing_if = "is_warn_seconds")]
    pub warn: u32,
    /// Under this many seconds left on the soonest, it is critical.
    #[serde(
        default = "critical_seconds",
        skip_serializing_if = "is_critical_seconds"
    )]
    pub critical: u32,
    /// With nothing to show.
    #[serde(default, skip_serializing_if = "is_default_empty")]
    pub empty: Empty,
}

const fn warn_seconds() -> u32 {
    WARN_SECONDS
}

const fn critical_seconds() -> u32 {
    CRITICAL_SECONDS
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if hands a reference"
)]
fn is_warn_seconds(secs: &u32) -> bool {
    *secs == WARN_SECONDS
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if hands a reference"
)]
fn is_critical_seconds(secs: &u32) -> bool {
    *secs == CRITICAL_SECONDS
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if hands a reference"
)]
fn is_default_says(says: &Says) -> bool {
    *says == Says::default()
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if hands a reference"
)]
fn is_default_empty(empty: &Empty) -> bool {
    *empty == Empty::default()
}

impl Default for Chip {
    fn default() -> Self {
        Self {
            name: "Chip".to_owned(),
            lists: Vec::new(),
            timers: false,
            missing: false,
            named: Vec::new(),
            mark: "\u{2726}".to_owned(),
            color: None,
            says: Says::Count,
            warn: WARN_SECONDS,
            critical: CRITICAL_SECONDS,
            empty: Empty::Hidden,
        }
    }
}

/// One effect a chip gathered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// The list it came from, by its dialog id; `Timers` for the player's
    /// own; `Missing` for one tracked as missing.
    pub list: String,
    /// As the game shows it, or the timer's name.
    pub name: String,
    /// Seconds left; none for one with no end, or no clock.
    pub left: Option<u32>,
    /// Up now. A named effect not up, or a missing one, is listed down.
    pub up: bool,
}

/// What a chip gathered: its rows, up first and soonest first, and the
/// soonest to run out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gathered {
    /// Every effect gathered, the ones up first, soonest first.
    pub rows: Vec<Row>,
    /// Seconds left on the soonest effect that has an end.
    pub soonest: Option<u32>,
}

impl Gathered {
    /// How many are up.
    #[must_use]
    pub fn up(&self) -> usize {
        self.rows.iter().filter(|row| row.up).count()
    }
}

impl Chip {
    /// The chips a layout file starts with, when none are placed: the two
    /// the page has always shown, the good and the bad.
    #[must_use]
    pub fn defaults() -> Vec<Chip> {
        vec![
            Chip {
                name: "Spells and buffs".to_owned(),
                lists: vec!["Active Spells".to_owned(), "Buffs".to_owned()],
                mark: "\u{2726}".to_owned(),
                ..Chip::default()
            },
            Chip {
                name: "Debuffs and cooldowns".to_owned(),
                lists: vec!["Debuffs".to_owned(), "Cooldowns".to_owned()],
                mark: "\u{26a0}".to_owned(),
                ..Chip::default()
            },
        ]
    }

    /// Gather over `state` at the game's second `now`, with `missing` the
    /// names tracked as missing that are not up (the window knows them;
    /// the page is told). Each effect once: the listing with the most time
    /// left when a list names one twice.
    #[must_use]
    pub fn gather(&self, state: &GameState, now: Option<u32>, missing: &[String]) -> Gathered {
        let mut rows: Vec<Row> = Vec::new();
        let mut put = |row: Row| match rows
            .iter_mut()
            .find(|had| had.name.eq_ignore_ascii_case(&row.name) && had.list == row.list)
        {
            Some(had) => {
                if row.up && (!had.up || row.left > had.left) {
                    *had = row;
                }
            }
            None => rows.push(row),
        };
        for list in &self.lists {
            for (id, effect) in state.effects.in_category(list) {
                if now.is_some_and(|now| state.effects.active(id, now) == Some(false)) {
                    continue;
                }
                put(Row {
                    list: list.clone(),
                    name: effect.text.clone(),
                    left: now.and_then(|now| state.effects.remaining(id, now)),
                    up: true,
                });
            }
            // The player's own timers filed with the list.
            if let Some(filed) = List::ALL
                .into_iter()
                .find(|l| l.game_id() == Some(list.as_str()))
            {
                for row in own_timers(state, now, filed, list) {
                    put(row);
                }
            }
        }
        if self.timers {
            for row in own_timers(state, now, List::Custom, "Timers") {
                put(row);
            }
        }
        if self.missing {
            for name in missing {
                put(Row {
                    list: "Missing".to_owned(),
                    name: name.clone(),
                    left: None,
                    up: false,
                });
            }
        }
        for wanted in &self.named {
            put(named(state, now, wanted));
        }
        rows.sort_by_key(|row| (!row.up, row.left.map_or(u32::MAX, |left| left)));
        let soonest = rows
            .iter()
            .filter(|row| row.up)
            .filter_map(|row| row.left)
            .min();
        Gathered { rows, soonest }
    }

    /// The words beside the mark for `gathered`.
    #[must_use]
    pub fn words(&self, gathered: &Gathered) -> String {
        let clock_of = |left: Option<u32>| left.map(clock).unwrap_or_default();
        // One named effect alone: its clock, or that it is down.
        if self.lists.is_empty() && !self.timers && !self.missing && self.named.len() == 1 {
            return match gathered.rows.first() {
                Some(row) if row.up => match row.left {
                    Some(left) => clock(left),
                    None => "up".to_owned(),
                },
                _ => "down".to_owned(),
            };
        }
        match self.says {
            Says::Count => {
                let count = gathered.up();
                match gathered.soonest {
                    Some(left) => format!("{count} \u{b7} {}", clock(left)),
                    None => count.to_string(),
                }
            }
            Says::Soonest => clock_of(gathered.soonest),
            Says::Name => gathered
                .rows
                .iter()
                .find(|row| row.up && row.left == gathered.soonest)
                .map(|row| match row.left {
                    Some(left) => format!("{} {}", row.name, clock(left)),
                    None => row.name.clone(),
                })
                .unwrap_or_default(),
        }
    }

    /// How urgently `gathered` colours the chip.
    #[must_use]
    pub fn level(&self, gathered: &Gathered) -> Level {
        match gathered.soonest {
            Some(left) if left < self.critical => Level::Critical,
            Some(left) if left < self.warn => Level::Warn,
            _ => Level::Plain,
        }
    }

    /// Whether the chip is drawn at all for `gathered`.
    #[must_use]
    pub fn shown(&self, gathered: &Gathered) -> bool {
        self.empty == Empty::Zero || gathered.rows.iter().any(|row| row.up)
    }

    /// Every chip the layout file keeps for `character` on `instance`, in
    /// the order placed; the defaults when it keeps none. The file's
    /// `chips` map is by widget id, as the window writes it.
    #[must_use]
    pub fn load(layouts: &Path, instance: Option<&str>, character: &str) -> Vec<Chip> {
        let read = |path: std::path::PathBuf| -> Option<Vec<Chip>> {
            let text = std::fs::read_to_string(path).ok()?;
            let layout: serde_json::Value = serde_json::from_str(&text).ok()?;
            Self::in_layout(&layout)
        };
        read(crate::kept::file(layouts, instance, character))
            .or_else(|| instance.and_then(|_| read(crate::kept::file(layouts, None, character))))
            .unwrap_or_else(Self::defaults)
    }

    /// The chips `layout` keeps, by the widget ids' order; none when it has
    /// no `chips` map or an empty one.
    fn in_layout(layout: &serde_json::Value) -> Option<Vec<Chip>> {
        let map: BTreeMap<u32, Chip> = serde_json::from_value(layout.get("chips")?.clone()).ok()?;
        (!map.is_empty()).then(|| map.into_values().collect())
    }
}

/// The player's own timers filed with `list`, running at `now`, as rows of
/// `label`.
fn own_timers(state: &GameState, now: Option<u32>, list: List, label: &str) -> Vec<Row> {
    let Some(now) = now else {
        return Vec::new();
    };
    state
        .custom_timers
        .timers()
        .filter(|(_, timer)| timer.list == list)
        .filter_map(|(name, timer)| {
            let left = timer.ends.checked_sub(now).filter(|left| *left > 0)?;
            Some(Row {
                list: label.to_owned(),
                name: name.to_owned(),
                left: Some(left),
                up: true,
            })
        })
        .collect()
}

/// The effect `wanted` names, by its text or its number in any list, a
/// timer by its name, or the bark by its lines: up with its time left, or
/// listed down.
fn named(state: &GameState, now: Option<u32>, wanted: &str) -> Row {
    let wanted_trim = wanted.trim();
    let is_bark = wanted_trim == "605" || wanted_trim.eq_ignore_ascii_case("Barkskin");
    let listed = state
        .effects
        .iter()
        .filter(|(id, effect)| *id == wanted_trim || effect.text.eq_ignore_ascii_case(wanted_trim))
        .filter(|(id, _)| now.is_none_or(|now| state.effects.active(id, now) != Some(false)))
        .map(|(id, effect)| Row {
            list: effect.category.clone(),
            name: effect.text.clone(),
            left: now.and_then(|now| state.effects.remaining(id, now)),
            up: true,
        })
        .max_by_key(|row| row.left);
    if let Some(row) = listed {
        return row;
    }
    if let (Some(now), Some(timer)) = (now, state.custom_timers.timer(wanted_trim))
        && let Some(left) = timer.ends.checked_sub(now).filter(|left| *left > 0)
    {
        return Row {
            list: timer.list.game_id().unwrap_or("Timers").to_owned(),
            name: wanted_trim.to_owned(),
            left: Some(left),
            up: true,
        };
    }
    if is_bark && state.bark_up() {
        return Row {
            list: "Active Spells".to_owned(),
            name: "Barkskin".to_owned(),
            left: None,
            up: true,
        };
    }
    Row {
        list: String::new(),
        name: if is_bark {
            "Barkskin".to_owned()
        } else {
            wanted_trim.to_owned()
        },
        left: None,
        up: false,
    }
}

/// Seconds as a clock: `0:45`, `12:03`, `1:02:03`.
#[must_use]
pub fn clock(secs: u32) -> String {
    let (h, m, s) = (secs / 3600, secs % 3600 / 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hydra_model::state::effects::Effect;

    fn effect(category: &str, text: &str, ends_at: Option<u32>) -> Effect {
        Effect {
            category: category.to_owned(),
            text: text.to_owned(),
            ends_at,
            percent: 100,
        }
    }

    /// A chip over two lists counts what is up once each, says the
    /// soonest, and colours by its own seconds; one over a single name says
    /// its clock or that it is down.
    #[test]
    fn a_chip_gathers_its_lists_and_a_named_one_says_its_clock() {
        let mut state = GameState::default();
        state.effects.insert(
            "640".to_owned(),
            effect("Active Spells", "Wall of Thorns", Some(1_100)),
        );
        state
            .effects
            .insert("506".to_owned(), effect("Buffs", "Celerity", Some(1_045)));
        state
            .effects
            .insert("9000".to_owned(), effect("Buffs", "Celerity", Some(1_020)));
        state
            .effects
            .insert("77".to_owned(), effect("Debuffs", "Stunned", Some(1_010)));
        let chip = Chip {
            lists: vec!["Active Spells".to_owned(), "Buffs".to_owned()],
            ..Chip::default()
        };
        let got = chip.gather(&state, Some(1_000), &[]);
        assert_eq!(got.up(), 2, "{got:?}");
        assert_eq!(
            got.soonest,
            Some(45),
            "the longer Celerity listing is the one kept"
        );
        assert_eq!(got.rows[0].name, "Celerity");
        assert_eq!(chip.words(&got), "2 \u{b7} 0:45");
        assert_eq!(chip.level(&got), Level::Warn);
        let tight = Chip {
            warn: 40,
            ..chip.clone()
        };
        assert_eq!(tight.level(&got), Level::Plain);
        let one = Chip {
            named: vec!["640".to_owned()],
            ..Chip::default()
        };
        let got = one.gather(&state, Some(1_000), &[]);
        assert_eq!(one.words(&got), "1:40");
        let down = Chip {
            named: vec!["Barkskin".to_owned()],
            ..Chip::default()
        };
        let got = down.gather(&state, Some(1_000), &[]);
        assert_eq!(down.words(&got), "down");
        assert!(!down.shown(&got));
        assert!(
            Chip {
                empty: Empty::Zero,
                ..down.clone()
            }
            .shown(&got)
        );
    }

    /// The missing names given are listed down; the player's own timers
    /// come with their list or as the chip's timers.
    #[test]
    fn missing_names_and_own_timers_are_rows() {
        let state = GameState::default();
        let chip = Chip {
            missing: true,
            ..Chip::default()
        };
        let got = chip.gather(&state, Some(1_000), &["Spirit Warding II".to_owned()]);
        assert_eq!(got.rows.len(), 1);
        assert!(!got.rows[0].up);
        assert_eq!(got.rows[0].list, "Missing");
        assert_eq!(got.up(), 0);
    }

    /// A layout file's chips come back as written, by widget id; a file
    /// with none gives the two the page always had.
    #[test]
    fn chips_round_trip_through_a_layout_and_default_to_two() {
        let chip = Chip {
            name: "Thorns".to_owned(),
            named: vec!["640".to_owned()],
            mark: "\u{1f33f}".to_owned(),
            color: Some([10, 200, 30]),
            says: Says::Name,
            warn: 60,
            ..Chip::default()
        };
        let text = serde_json::to_string(&chip).expect("written");
        assert!(text.contains("\"warn\":60"), "{text}");
        assert!(
            !text.contains("critical"),
            "the default is not written: {text}"
        );
        let back: Chip = serde_json::from_str(&text).expect("read");
        assert_eq!(back, chip);
        let layout = serde_json::json!({ "chips": { "7": chip, "3": Chip::default() } });
        let read = Chip::in_layout(&layout).expect("two");
        assert_eq!(read.len(), 2);
        assert_eq!(read[0].name, "Chip", "the lower widget id first");
        assert!(Chip::in_layout(&serde_json::json!({})).is_none());
        assert_eq!(Chip::defaults().len(), 2);
        assert_eq!(clock(45), "0:45");
        assert_eq!(clock(3_723), "1:02:03");
    }
}
