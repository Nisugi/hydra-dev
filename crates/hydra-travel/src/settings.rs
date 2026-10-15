//! The travel settings, kept in the character's settings file under
//! [`SECTION`] and shown on its **Travel** page, in the settings menu like
//! every other setting.
//!
//! # Every setting the map asks about, and the walker's own
//!
//! [`TABLE`] names each once. The map's are every name the built-in map asks
//! (`Map::setting_names`, held to this table by a test); the walker's own are
//! the ones Hydra's walk reads and the map never asks. The map spells two of
//! its names two ways (`keysack`, `Mularos_Lover`): one row answers to both
//! (`Key::also`).
//!
//! # Unset is not unknown
//!
//! A setting never set is simply not set: not `true`, and not a question
//! without an answer. So a walker is given **every** setting
//! ([`TravelSettings::for_walker`]), an unset one as its default -- empty for
//! a switch that is off or words not given, `auto` for the ice -- and the
//! map's questions about them always have an answer.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

/// The section of the character's settings file these are kept in.
pub const SECTION: &str = "travel";

/// The settings as the file keeps them: each by name, as text. A switch is
/// `true` when on and absent when off.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TravelSettings(pub BTreeMap<String, String>);

/// What sort of value a setting takes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KeyKind {
    /// On or off.
    Toggle,
    /// Words, or nothing.
    Text,
    /// A whole number from `min` to `max`.
    Whole {
        /// The least.
        min: u32,
        /// The most.
        max: u32,
    },
    /// A number of seconds from `min` to `max`.
    Seconds {
        /// The least.
        min: f64,
        /// The most.
        max: f64,
    },
    /// One of these: the value, and what a player calls it.
    Choice(&'static [(&'static str, &'static str)]),
}

/// One setting.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Key {
    /// Its name, as the map spells it.
    pub name: &'static str,
    /// Its other spellings in the map, answered by the same value.
    pub also: &'static [&'static str],
    /// What the page calls it.
    pub label: &'static str,
    /// What the page says of it.
    pub help: &'static str,
    /// What it takes.
    pub kind: KeyKind,
    /// Its value when unset: for a switch, the word the map asks for when
    /// it is on (`true`, or `yes` where the map asks for that).
    pub default: &'static str,
}

impl Key {
    const fn toggle(name: &'static str, label: &'static str, help: &'static str) -> Key {
        Key {
            name,
            also: &[],
            label,
            help,
            kind: KeyKind::Toggle,
            default: "true",
        }
    }

    const fn text(name: &'static str, label: &'static str, help: &'static str) -> Key {
        Key {
            name,
            also: &[],
            label,
            help,
            kind: KeyKind::Text,
            default: "",
        }
    }

    const fn also(mut self, also: &'static [&'static str]) -> Key {
        self.also = also;
        self
    }

    #[expect(
        dead_code,
        reason = "a switch the map asks for by another word than true: none on the page now (docs/revisit.md)"
    )]
    const fn on_word(mut self, word: &'static str) -> Key {
        self.default = word;
        self
    }
}

/// How ice is crossed (`ice_mode`): the three ways.
pub const ICE_MODES: &[(&str, &str)] = &[
    ("auto", "Auto: wait on ice when likely to slip"),
    ("run", "Run: never wait"),
    ("wait", "Wait: always wait"),
];

/// A private property's help, the same for each: the map routes through it
/// only for a character that may go in.
const PROPERTY: &str = "A private property the map can route through: set it only if this \
                        character may go in.";

/// Every travel setting, in the page's order.
pub const TABLE: &[Key] = &[
    Key::toggle(
        "use_urchins",
        "Use the urchin guides",
        "Let a route use the urchin guides, while the game says they are paid for.",
    ),
    Key::toggle(
        "use_portmasters",
        "Use the portmasters",
        "Let a route sail with the portmasters.",
    ),
    Key::toggle(
        "use_own_ship",
        "Use your own ship",
        "Let a walk with no way by land sail your own ship there. A dock handler's fee is \
         paid when the ship is not out.",
    ),
    Key::toggle(
        "call_wind",
        "Call wind into the sail",
        "Sailing your own ship, cast Breeze (612) into the sail now and then, when this \n         character knows it.",
    ),
    Key::toggle(
        "use_seeking",
        "Use Voln's symbol of seeking",
        "Let a route use the Order of Voln's symbol of seeking.",
    ),
    Key {
        name: "ice_mode",
        also: &[],
        label: "Ice",
        help: "How icy paths are crossed: run, wait for footing, or wait only when likely to \
               slip (heavily loaded, or untrained in survival without Haste).",
        kind: KeyKind::Choice(ICE_MODES),
        default: "auto",
    },
    Key::toggle(
        "vaalor_shortcut",
        "Vaalor shortcut",
        "Let a route take the rocky trail into Ta'Vaalor.",
    ),
    Key::toggle(
        "car_to_sos",
        "Caravan to Sanctum of Scales",
        "Let a route ride the caravan to the Sanctum of Scales.",
    ),
    Key::toggle(
        "car_from_sos",
        "Caravan from Sanctum of Scales",
        "Let a route ride the caravan back from the Sanctum of Scales.",
    ),
    Key::toggle(
        "use_day_pass",
        "Use day passes",
        "Travel between towns on a Chronomage day pass from the day pass sack.",
    ),
    Key::text(
        "day_pass_sack",
        "Day pass sack",
        "The container day passes are kept in.",
    ),
    Key::text(
        "buy_day_pass",
        "Buy day passes",
        "yes to buy a pass when none held serves; or the routes to buy for, such as imt,wl.",
    ),
    Key::text(
        "fwi_trinket",
        "Mist Harbor trinket",
        "The trinket that takes this character to Mist Harbor, by its name.",
    ),
    Key::text(
        "rogue_password",
        "Rogue guild password",
        "The rogue guild's password, for its doors.",
    ),
    Key::text(
        "key",
        "House key",
        "The key a private property's door takes, by its name.",
    ),
    Key::text(
        "key_sack",
        "House key sack",
        "The container that key is kept in.",
    )
    .also(&["keysack"]),
    Key::toggle(
        "allow_vornavis",
        "Allow Vornavis",
        "Let a route pass through Vornavis.",
    ),
    Key::toggle(
        "hate_familiar",
        "Send the familiar home",
        "After the familiar has opened the Vaalorn ring doors, send it home to stay.",
    )
    .also(&["mapdb_hate_familiar"]),
    Key::text("mularos_lover", "Mularos' Lover", PROPERTY).also(&["Mularos_Lover"]),
    Key::text("peregrine", "Peregrine", PROPERTY),
    Key::text("journeys_end", "Journey's End", PROPERTY),
    Key::text("safe_harbor", "Safe Harbor", PROPERTY),
    Key::text("spindrift", "Spindrift", PROPERTY),
    Key::text("sunset_cabin", "Sunset Cabin", PROPERTY),
    Key::toggle("black_swan", "Black Swan", PROPERTY),
    Key::toggle("prestidigitorium", "Prestidigitorium", PROPERTY),
    Key::toggle("cuddfan_hollow", "Cuddfan Hollow", PROPERTY).also(&["Cuddfan_Hollow"]),
    Key::toggle("elaienaran_haven", "Elaienaran Haven", PROPERTY).also(&["Elaienaran_Haven"]),
    Key::toggle("oleander_house", "Oleander House", PROPERTY).also(&["Oleander_House"]),
    Key::toggle("shivergale", "Shivergale", PROPERTY).also(&["Shivergale"]),
    // The walker's own: what Hydra's walk reads, not the map.
    Key::toggle(
        "get_silvers",
        "Fetch silver from the bank",
        "Short of what a route charges, walk to a bank first. Off, go anyway.",
    ),
    Key::toggle(
        "get_return_trip_silvers",
        "Fetch silver for the way back",
        "Count the return trip in the silver fetched.",
    ),
    Key::toggle(
        "use_gigas_hwtravel",
        "Use gigas fragments to the Hinterwilds",
        "Cross to and from the Hinterwilds by gigas fragments.",
    ),
    Key {
        name: "gigas_min_number",
        also: &[],
        label: "Gigas fragments kept back",
        help: "Take the fragment crossing only with at least this many.",
        kind: KeyKind::Whole { min: 0, max: 1000 },
        default: "4",
    },
    Key {
        name: "typeahead",
        also: &[],
        label: "Moves sent ahead",
        help: "How many moves the game holds beyond the one it is doing: plain moves go \
               1 + this at a time. 0 for one move at a time.",
        kind: KeyKind::Whole { min: 0, max: 5 },
        default: "2",
    },
    Key {
        name: "delay",
        also: &[],
        label: "Pause in each room",
        help: "Seconds to wait in every room walked into.",
        kind: KeyKind::Seconds {
            min: 0.0,
            max: 30.0,
        },
        default: "0",
    },
    Key::toggle(
        "stop_for_dead",
        "Stop beside the dead",
        "Halt the walk beside a dead character, rather than walking on.",
    ),
];

/// One group of the Travel page: its heading, whether it starts folded
/// shut, and its settings in order, each with whether it sits under the
/// setting before it (a sub-setting the page indents).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Group {
    /// Its heading.
    pub title: &'static str,
    /// Folded shut until the heading is clicked.
    pub folded: bool,
    /// Its settings, by name, each with whether it is indented under the
    /// one before.
    pub keys: &'static [(&'static str, bool)],
    /// The group that shows [`MEMORIES`] instead of settings.
    pub memories: bool,
}

/// The Travel page, top to bottom.
pub const GROUPS: &[Group] = &[
    Group {
        title: "Walking",
        folded: false,
        keys: &[
            ("typeahead", false),
            ("delay", false),
            ("stop_for_dead", false),
            ("ice_mode", false),
            ("get_silvers", false),
            ("get_return_trip_silvers", true),
        ],
        memories: false,
    },
    Group {
        title: "Ways between towns",
        folded: false,
        keys: &[
            ("use_urchins", false),
            ("use_portmasters", false),
            ("use_own_ship", false),
            ("call_wind", true),
            ("use_day_pass", false),
            ("day_pass_sack", true),
            ("buy_day_pass", true),
            ("fwi_trinket", false),
            ("use_gigas_hwtravel", false),
            ("gigas_min_number", true),
            ("use_seeking", false),
            ("car_to_sos", false),
            ("car_from_sos", false),
            ("vaalor_shortcut", false),
            ("allow_vornavis", false),
            ("hate_familiar", false),
        ],
        memories: false,
    },
    Group {
        title: "Where you came in from",
        folded: false,
        keys: &[],
        memories: true,
    },
    Group {
        title: "Keys and passwords",
        folded: false,
        keys: &[
            ("rogue_password", false),
            ("key", false),
            ("key_sack", true),
        ],
        memories: false,
    },
    Group {
        title: "Private properties",
        folded: true,
        keys: &[
            ("mularos_lover", false),
            ("peregrine", false),
            ("journeys_end", false),
            ("safe_harbor", false),
            ("spindrift", false),
            ("sunset_cabin", false),
            ("black_swan", false),
            ("prestidigitorium", false),
            ("cuddfan_hollow", false),
            ("elaienaran_haven", false),
            ("oleander_house", false),
            ("shivergale", false),
        ],
        memories: false,
    },
];

/// What a memory takes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MemoryKind {
    /// One of these: the value the map asks for, and what a player calls it.
    Choice(&'static [(&'static str, &'static str)]),
    /// A room of the map, by its number.
    Room,
}

/// A memory the map keys on: which side of a place the character came in
/// by, or where it left from. **The memory is the setting**: Hydra writes
/// it on the crossing and clears it on the way out, and the page shows the
/// same value for the player to set between. Blank is unknown, and the way
/// back is then priced impassable.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Memory {
    /// Its name, as the map spells it.
    pub name: &'static str,
    /// What the page calls it.
    pub label: &'static str,
    /// What the page says of it.
    pub help: &'static str,
    /// What it takes.
    pub kind: MemoryKind,
}

/// The towns an event ground is entered from, each the room the map
/// remembers for it.
const EVENT_TOWNS: &[(&str, &str)] = &[
    ("284", "Wehnimer's Landing, Town Square"),
    ("9652", "Wehnimer's Landing, Wayside Inn"),
    ("1448", "Solhaven"),
    ("10862", "River's Rest"),
    ("1944", "Kharam-Dzu"),
    ("2426", "Icemule Trace"),
    ("28908", "Kraken's Fall"),
    ("3669", "Mist Harbor"),
    ("4651", "Cysaegir"),
    ("7", "Ta'Illistim"),
    ("9410", "Zul Logoth"),
];

/// Every memory the map keys on, in the page's order.
pub const MEMORIES: &[Memory] = &[
    Memory {
        name: "hinterwilds_location",
        label: "Hinterwilds side",
        help: "Which side the Hinterwilds was entered from: the caravan home goes back there.",
        kind: MemoryKind::Choice(&[("IM", "Icemule Trace"), ("EN", "Elven Nations")]),
    },
    Memory {
        name: "redforest_location",
        label: "Red Forest side",
        help: "Which side the Red Forest was entered from, by the symbol of seeking.",
        kind: MemoryKind::Choice(&[("WL", "Wehnimer's Landing"), ("EN", "Elven Nations")]),
    },
    Memory {
        name: "duskruin_origin",
        label: "Duskruin entered from",
        help: "The town Duskruin was entered from: the way back lands there.",
        kind: MemoryKind::Choice(EVENT_TOWNS),
    },
    Memory {
        name: "ebon_gate_origin",
        label: "Ebon Gate entered from",
        help: "The town Ebon Gate was entered from: the way back lands there.",
        kind: MemoryKind::Choice(EVENT_TOWNS),
    },
    Memory {
        name: "talondown_origin",
        label: "Talondown entered from",
        help: "The town Talondown Arena was entered from: the way back lands there.",
        kind: MemoryKind::Choice(&[
            ("417", "Wehnimer's Landing"),
            ("17425", "Solhaven"),
            ("10883", "River's Rest"),
            ("1955", "Kharam-Dzu"),
            ("3660", "Mist Harbor"),
            ("1005", "Zul Logoth"),
            ("13920", "Ravelin"),
            ("682", "Sylvarraend"),
            ("3158", "the Frozen Garden"),
        ]),
    },
    Memory {
        name: "marksofthebeast_origin",
        label: "Marks of the Beast entered from",
        help: "Where the Marks of the Beast quest was entered from.",
        kind: MemoryKind::Choice(&[("28802", "Talondown Arena")]),
    },
    Memory {
        name: "fwi_return_room",
        label: "Mist Harbor return room",
        help: "The room the trinket was turned in, by its number: the trinket goes back there.",
        kind: MemoryKind::Room,
    },
];

/// The memory called `name`, without regard to case.
#[must_use]
pub fn memory(name: &str) -> Option<&'static Memory> {
    MEMORIES
        .iter()
        .find(|memory| memory.name.eq_ignore_ascii_case(name))
}

impl Memory {
    /// `to` as this memory keeps it: a choice by its value or its name, a
    /// room by its number; `None` for blank, which forgets it.
    ///
    /// # Errors
    ///
    /// A value it does not take.
    pub fn accept(&self, to: Option<&str>) -> Result<Option<String>, String> {
        let Some(to) = to.map(str::trim).filter(|to| !to.is_empty()) else {
            return Ok(None);
        };
        match self.kind {
            MemoryKind::Choice(choices) => choices
                .iter()
                .find(|(value, said)| {
                    value.eq_ignore_ascii_case(to) || said.eq_ignore_ascii_case(to)
                })
                .map(|(value, _)| Some((*value).to_owned()))
                .ok_or_else(|| {
                    let names: Vec<&str> = choices.iter().map(|(_, said)| *said).collect();
                    format!("{} is one of {}, or blank.", self.label, names.join(", "))
                }),
            MemoryKind::Room => to
                .parse::<u32>()
                .map(|room| Some(room.to_string()))
                .map_err(|_| format!("{} is a room number, or blank.", self.label)),
        }
    }

    /// The value as the page calls it: a choice's name, a room's number.
    #[must_use]
    pub fn called(&self, value: &str) -> String {
        match self.kind {
            MemoryKind::Choice(choices) => choices
                .iter()
                .find(|(is, _)| *is == value)
                .map_or_else(|| value.to_owned(), |(_, said)| (*said).to_owned()),
            MemoryKind::Room => value.to_owned(),
        }
    }
}

/// Call wind into the sail while Hydra sails the character's ship.
pub const CALL_WIND: &str = "call_wind";
/// Walk to a bank for the silver a route or a routine charges, when short.
pub const GET_SILVERS: &str = "get_silvers";
/// The container day passes are kept in.
pub const DAY_PASS_SACK: &str = "day_pass_sack";
/// Buy a day pass when none that serves is held: `yes`, or the routes.
pub const BUY_DAY_PASS: &str = "buy_day_pass";
/// The trinket that takes the walker to Mist Harbor.
pub const FWI_TRINKET: &str = "fwi_trinket";

/// Whether the switch `name` is on among a walker's settings, as a routine
/// reads them ([`TravelSettings::for_walker`]): `true`, `yes` or `on`.
#[must_use]
pub fn on<S: std::hash::BuildHasher>(settings: &HashMap<String, String, S>, name: &str) -> bool {
    settings
        .get(name)
        .is_some_and(|is| on_word(is) == Some(true))
}

/// The setting called `name`, by any of its spellings, without regard to
/// case.
#[must_use]
pub fn key(name: &str) -> Option<&'static Key> {
    TABLE.iter().find(|key| {
        key.name.eq_ignore_ascii_case(name)
            || key.also.iter().any(|also| also.eq_ignore_ascii_case(name))
    })
}

/// Whether `word` turns a switch on (`on`, `true`, `yes`) or off (`off`,
/// `false`, `no`); anything else is neither.
fn on_word(word: &str) -> Option<bool> {
    match word.trim().to_ascii_lowercase().as_str() {
        "on" | "true" | "yes" => Some(true),
        "off" | "false" | "no" => Some(false),
        _ => None,
    }
}

impl TravelSettings {
    /// Whether the switch `name` is on.
    #[must_use]
    pub fn on(&self, name: &str) -> bool {
        self.0.get(name).is_some_and(|is| on_word(is) == Some(true))
    }

    /// The value of `key` as the page shows it: what is set, else its
    /// default (a switch's default is off).
    #[must_use]
    pub fn shown(&self, key: &Key) -> String {
        match (self.0.get(key.name), key.kind) {
            (Some(set), _) => set.clone(),
            (None, KeyKind::Toggle) => "false".to_owned(),
            (None, _) => key.default.to_owned(),
        }
    }

    /// Every setting as the map asks: each of [`TABLE`] by every spelling,
    /// a switch that is on as the word the map asks for and one that is off
    /// as nothing, the rest as set or by default. Unset is not unknown
    /// (module docs).
    #[must_use]
    pub fn for_walker(&self) -> HashMap<String, String> {
        let mut settings = HashMap::new();
        for key in TABLE {
            let value = match key.kind {
                KeyKind::Toggle if self.on(key.name) => key.default.to_owned(),
                KeyKind::Toggle => String::new(),
                _ => self.shown(key),
            };
            for name in std::iter::once(key.name).chain(key.also.iter().copied()) {
                settings.insert(name.to_owned(), value.clone());
            }
        }
        settings
    }

    /// Set `name` to `to`, or back to its default (`None`). What was done,
    /// in words; why not, when `to` is not a value it takes.
    ///
    /// # Errors
    ///
    /// No such setting, or a value it does not take.
    pub fn set(&mut self, name: &str, to: Option<&str>) -> Result<String, String> {
        let key = key(name).ok_or_else(|| format!("Travel has no setting {name}."))?;
        let Some(to) = to.map(str::trim) else {
            self.0.remove(key.name);
            return Ok(format!("{} is back to {}.", key.label, self.said(key)));
        };
        let value = match key.kind {
            KeyKind::Toggle => match on_word(to) {
                Some(true) => "true".to_owned(),
                Some(false) => {
                    self.0.remove(key.name);
                    return Ok(format!("{} is off.", key.label));
                }
                None => return Err(format!("{} is on or off.", key.label)),
            },
            KeyKind::Text => to.to_owned(),
            KeyKind::Whole { min, max } => match to.parse::<u32>() {
                Ok(number) if (min..=max).contains(&number) => number.to_string(),
                _ => return Err(format!("{} is a whole number, {min} to {max}.", key.label)),
            },
            KeyKind::Seconds { min, max } => match to.parse::<f64>() {
                Ok(seconds) if (min..=max).contains(&seconds) => seconds.to_string(),
                _ => {
                    return Err(format!(
                        "{} is a number of seconds, {min} to {max}.",
                        key.label
                    ));
                }
            },
            KeyKind::Choice(choices) => {
                let Some((value, _)) = choices
                    .iter()
                    .find(|(value, _)| value.eq_ignore_ascii_case(to))
                else {
                    let values: Vec<&str> = choices.iter().map(|(value, _)| *value).collect();
                    return Err(format!("{} is one of {}.", key.label, values.join(", ")));
                };
                (*value).to_owned()
            }
        };
        if value.is_empty() {
            self.0.remove(key.name);
        } else {
            self.0.insert(key.name.to_owned(), value);
        }
        Ok(format!("{} is {}.", key.label, self.said(key)))
    }

    /// `key`'s value now, as a sentence says it.
    fn said(&self, key: &Key) -> String {
        match key.kind {
            KeyKind::Toggle if self.on(key.name) => "on".to_owned(),
            KeyKind::Toggle => "off".to_owned(),
            _ => match self.shown(key) {
                shown if shown.is_empty() => "not set".to_owned(),
                shown => shown,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use cena_map::Cond;

    use super::*;

    /// Every setting stands in one group of the page, and no group names a
    /// setting that is not there.
    #[test]
    fn every_setting_is_on_the_page_once() {
        let mut seen = std::collections::HashMap::new();
        for group in GROUPS {
            for (name, _) in group.keys {
                assert!(key(name).is_some(), "{name} is no setting");
                *seen.entry(*name).or_insert(0) += 1;
            }
        }
        for key in TABLE {
            assert_eq!(
                seen.get(key.name),
                Some(&1),
                "{} on the page once",
                key.name
            );
        }
        assert!(GROUPS.iter().filter(|group| group.memories).count() == 1);
    }

    /// A memory takes a choice by its value or its name, a room by its
    /// number, and blank to forget.
    #[test]
    fn a_memory_takes_its_choices_a_room_or_blank() {
        let side = memory("Hinterwilds_Location").expect("the side");
        assert_eq!(side.accept(Some("im")), Ok(Some("IM".to_owned())));
        assert_eq!(
            side.accept(Some("Elven Nations")),
            Ok(Some("EN".to_owned()))
        );
        assert_eq!(side.accept(Some("  ")), Ok(None));
        assert_eq!(side.accept(None), Ok(None));
        assert!(side.accept(Some("WL")).is_err());
        assert_eq!(side.called("IM"), "Icemule Trace");
        let room = memory("fwi_return_room").expect("the room");
        assert_eq!(room.accept(Some("3669")), Ok(Some("3669".to_owned())));
        assert!(room.accept(Some("Mist Harbor")).is_err());
        assert!(memory("nothing").is_none());
    }

    /// Every name the built-in map asks about is a setting here, so none is
    /// left unknown to every walker, but for the two answered elsewhere:
    /// `premium`, which the account the game named answers
    /// (`crate::facts`), and `annoy_ylandra`, a way never taken; and each
    /// is named once.
    #[test]
    fn every_setting_the_map_asks_about_is_here() {
        let map = cena_map::binary::decode(cena_gs_map::GS_MAP).expect("the built-in map");
        let missing: Vec<String> = map
            .setting_names()
            .into_iter()
            .filter(|name| {
                !TABLE
                    .iter()
                    .any(|key| key.name == name || key.also.contains(&name.as_str()))
            })
            .collect();
        assert_eq!(missing, ["annoy_ylandra", "premium"]);
        let mut names: Vec<&str> = TABLE
            .iter()
            .flat_map(|key| std::iter::once(key.name).chain(key.also.iter().copied()))
            .collect();
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count, "a name twice");
    }

    #[test]
    fn unset_is_not_set_and_not_unknown() {
        let walker = cena_map::Walker {
            settings: TravelSettings::default().for_walker(),
            ..cena_map::Walker::default()
        };
        // An unset switch is not `true`, and an unset word is not set.
        assert_eq!(
            Cond::Setting("use_urchins".into(), "true".into()).ask(&walker),
            Some(false)
        );
        assert_eq!(
            Cond::SettingIsSet("rogue_password".into()).ask(&walker),
            Some(false)
        );
        assert!(Cond::Setting("ice_mode".into(), "auto".into()).holds(&walker));
    }

    #[test]
    fn a_switch_is_on_as_the_map_asks_and_by_every_spelling() {
        let mut settings = TravelSettings::default();
        assert_eq!(
            settings.set("use_portmasters", Some("on")),
            Ok("Use the portmasters is on.".into())
        );
        settings
            .set("Cuddfan_Hollow", Some("true"))
            .expect("a switch");
        settings.set("keysack", Some("cloak")).expect("words");
        let walker = cena_map::Walker {
            settings: settings.for_walker(),
            ..cena_map::Walker::default()
        };
        assert!(Cond::Setting("use_portmasters".into(), "true".into()).holds(&walker));
        assert!(Cond::Setting("Cuddfan_Hollow".into(), "true".into()).holds(&walker));
        assert!(Cond::SettingIsSet("key_sack".into()).holds(&walker));
        assert!(Cond::SettingIsSet("keysack".into()).holds(&walker));
        assert_eq!(
            settings.0.get("key_sack").map(String::as_str),
            Some("cloak")
        );
    }

    #[test]
    fn off_and_unset_are_the_same_and_a_bad_value_is_refused() {
        let mut settings = TravelSettings::default();
        settings.set("use_urchins", Some("on")).expect("a switch");
        settings.set("use_urchins", Some("off")).expect("a switch");
        assert_eq!(settings, TravelSettings::default());
        assert!(settings.set("use_urchins", Some("maybe")).is_err());
        assert!(settings.set("ice_mode", Some("skate")).is_err());
        assert!(settings.set("typeahead", Some("9")).is_err());
        assert!(settings.set("nonsense", Some("on")).is_err());
        assert_eq!(
            settings.set("ice_mode", Some("WAIT")),
            Ok("Ice is wait.".into())
        );
        assert_eq!(
            settings.set("ice_mode", None),
            Ok("Ice is back to auto.".into())
        );
    }
}
