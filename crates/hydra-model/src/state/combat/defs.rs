//! The definition tables: four TSVs, compiled once, matched in data order.
//!
//! See the parent module for what the files are and how they were made. This
//! file owns loading them, substituting the hand-written patterns, and the one
//! operation every family needs: *the first def in this family that matches
//! this text, with its captures*.
//!
//! # The gate
//!
//! Each family carries a [`RegexSet`] over its compiled patterns. One pass of
//! the set says *which* defs match a line; only those are then run for their
//! captures, lowest order first, so first-match-wins is exactly what a linear
//! scan gives. Gating on a union of each pattern's longest literal would do
//! the same job; the set does it with no literal extraction to get wrong.
//!
//! MEASURED (release, warm, the 85 replay blobs, `first_match` once per
//! family per line): **105 us/line linear, 3.6 us/line gated**; the `attack`
//! family alone went 42.6 -> 0.9. `tests/combat_gate.rs` prints its own
//! figure and proves the two agree on every fixture line in every family.
//!
//! # Nothing is dropped without saying so
//!
//! A row whose pattern will not compile under this crate's `regex` is kept
//! with `regex: None` and listed in [`Defs::compile_failures`]; a flagged
//! `markup=1` row with no hand-written replacement likewise. Both are
//! counted, and `tests/combat_defs.rs` asserts the counts are what is
//! expected -- zero and zero -- so a data update that adds a lookbehind or a
//! new tag-reading pattern goes red rather than silently shrinking the
//! grammar.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use regex::{Captures, Regex, RegexSet, RegexSetBuilder};

const ATTACKS_TSV: &str = include_str!("../../../data/combat_attacks.tsv");
const RESULTS_TSV: &str = include_str!("../../../data/combat_results.tsv");
const EFFECTS_TSV: &str = include_str!("../../../data/combat_effects.tsv");
/// The further flare wordings, family `flare_mirror`: read only when no
/// main flare matches (`flare.rs`).
const FLARE_MIRROR_TSV: &str = include_str!("../../../data/combat_flare_mirror.tsv");

/// A pattern re-expressed by hand, replacing the data's row at `(family, order)`.
#[derive(Debug, Clone, Copy)]
pub struct HandPort {
    /// The family whose row this replaces.
    pub family: &'static str,
    /// The row's position in that family's lookup, 1-based -- so first-match
    /// order stays exactly the data's.
    pub order: u32,
    /// The plain-text pattern.
    pub pattern: &'static str,
    /// A line-level veto: when it matches, the row does not.
    ///
    /// The shape `crit/match_index.rs` built for the one lookahead in the crit
    /// tables, reused for the one lookbehind here. Rust's `regex` has neither,
    /// by design (linear time), and a positive match plus a separate veto says
    /// the same thing.
    pub veto: Option<&'static str>,
}

/// The nine patterns the extractor could not make plain, and their
/// replacements.
///
/// Eight read an `exist` id out of the tag (`markup=1` in the data); the
/// ninth is the single lookbehind in 954 rows. The id each tag-reader needs
/// comes from the line's links (`target.rs`), which is the point: the
/// pattern finds the sentence, the runs say who.
///
/// | Data | Here |
/// |---|---|
/// | `(?<target>.+?</a>) .+?!` (energy, sprite) | `(?<target>[^!]+)!` -- capture to the bang; the link inside it is the target. The data pattern's `</a>` was the boundary; overcapturing the text is harmless because the id is the link's, not the text's. |
/// | `Your <a exist="(?<id>\d+)" ...>(?<name>[^<]+)</a>` | `^\*\* Your ` / `^Your ` -- the weapon is the first link whose run follows `Your `; see `flare.rs` |
/// | the five UCS `<a exist="([0-9]+)"` forms | the sentence without the tag; the creature is the line's first link |
/// | `(?<target>.+?)(?<! dazed and)(?<! paralyzed and) is (?:knocked\|driven) to ... knees!` | the same without the lookbehinds, plus a veto on `(?:dazed\|paralyzed) and is ...` -- a line where the "target" would have ended in the excluded words is refused whole |
///
/// The orders are read from the data, not remembered: the loader's own test
/// checks them.
pub const HAND_PORTED: &[HandPort] = &[
    HandPort {
        family: "flare",
        order: 39,
        pattern: r"\*\* A beam of .+? energy emits from the tip of your .+? and collides with (?<target>[^!]+)! \*\*",
        veto: None,
    },
    HandPort {
        family: "flare",
        order: 90,
        pattern: r"\*\* The .+? sprite on your shoulder sends forth a cylindrical, .+? blast of magic at (?<target>[^!]+)! \*\*",
        veto: None,
    },
    HandPort {
        family: "flare_weapon_link",
        order: 1,
        pattern: r"^(?:\*\* )?Your ",
        veto: None,
    },
    HandPort {
        family: "ucs",
        order: 1,
        pattern: r"^You have (?<tier>decent|good|excellent) positioning against ",
        veto: None,
    },
    HandPort {
        family: "ucs",
        order: 2,
        pattern: r" has (?<tier>decent|good|excellent) positioning against you\.",
        veto: None,
    },
    HandPort {
        family: "ucs",
        order: 4,
        pattern: r"^ *A crimson mist suddenly surrounds ",
        veto: None,
    },
    HandPort {
        family: "ucs",
        order: 5,
        pattern: r"The crimson mist surrounding .+held in the corporeal plane",
        veto: None,
    },
    HandPort {
        family: "ucs",
        order: 6,
        pattern: r"^ *The crimson mist surrounding .+returns to an ethereal state",
        veto: None,
    },
    HandPort {
        family: "status",
        order: KNEELING_ORDER,
        pattern: r"(?<target>.+?) is (?:knocked|driven) to (?:his|her|its) knees!",
        veto: Some(r"(?:dazed|paralyzed) and is (?:knocked|driven) to (?:his|her|its) knees!"),
    },
];

/// The `status` row carrying the lookbehinds, by position.
///
/// Written by the loader's own report (`every_pattern_compiles` names the
/// row) rather than by hand.
const KNEELING_ORDER: u32 = 32;

/// What part a pattern plays within its family.
///
/// Most families have none. Statuses are `add`/`remove` pairs; brackets
/// (assaults, sequences) are `start`/`end` pairs; the `attack_class` rows are
/// name lists under three roles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    /// No role: the family is flat.
    None,
    /// A status onset line.
    Add,
    /// A status expiry line.
    Remove,
    /// A bracket's opening line.
    Start,
    /// A bracket's closing line.
    End,
    /// `foreign_spell`: our own opening of the spell, which lets a nearby
    /// player's latch on it go.
    Own,
    /// `attack_class`: the world did it (frigid wind).
    Environmental,
    /// `attack_class`: our own gear did it (thorn recoil).
    SelfInflicted,
    /// `attack_class`: a creature maneuver aimed at the whole room.
    RoomTargeted,
    /// `attack_class`: a shot from hiding, told without naming who: another
    /// player's when it flies at a creature, a creature's when at a player.
    Anothers,
}

impl Role {
    fn parse(text: &str) -> Self {
        match text {
            "add" => Self::Add,
            "remove" => Self::Remove,
            "start" => Self::Start,
            "end" => Self::End,
            "own" => Self::Own,
            "environmental" => Self::Environmental,
            "self_inflicted" => Self::SelfInflicted,
            "room_targeted" => Self::RoomTargeted,
            "anothers" => Self::Anothers,
            _ => Self::None,
        }
    }
}

/// One definition row.
#[derive(Debug)]
pub struct Def {
    /// The family: `attack`, `flare`, `status`, ...
    pub family: String,
    /// The def's name within its family: an attack name, a status, a
    /// resolution type, a spell number.
    pub name: String,
    /// Its role, where the family has roles.
    pub role: Role,
    /// Position in the family's first-match-wins lookup, 1-based.
    pub order: u32,
    /// Family-specific facts: `damaging`, `aoe`, `spawns`, `spell_name`,
    /// `group`, `tier`.
    pub extra: BTreeMap<String, String>,
    /// The plain-text pattern, after the extractor's stripping or the
    /// hand-port's substitution.
    pub pattern: String,
    /// Compiled, or `None` when the pattern could not be (see
    /// [`Defs::compile_failures`]) or the row is a name list with no pattern.
    pub regex: Option<Regex>,
    /// A hand-port's veto: when it matches the line, this def does not.
    pub veto: Option<Regex>,
}

impl Def {
    /// A family-specific fact, as text.
    #[must_use]
    pub fn extra(&self, key: &str) -> Option<&str> {
        self.extra.get(key).map(String::as_str)
    }

    /// A family-specific flag: `1` is true, anything else false.
    #[must_use]
    pub fn flag(&self, key: &str) -> bool {
        self.extra(key) == Some("1")
    }

    /// This def's captures over `text`, unless its veto refuses the line.
    fn captures<'t>(&self, text: &'t str) -> Option<Captures<'t>> {
        let caps = self.regex.as_ref()?.captures(text)?;
        if self.veto.as_ref().is_some_and(|v| v.is_match(text)) {
            return None;
        }
        Some(caps)
    }
}

/// One family: its defs in first-match order, and the gate over them.
#[derive(Debug, Default)]
struct Family {
    defs: Vec<Def>,
    /// The set over every def that compiled, or `None` when it would not
    /// build -- the family then scans linearly and [`Defs::ungated`] says so.
    gate: Option<RegexSet>,
    /// Set index -> index into `defs`.
    gated: Vec<usize>,
}

impl Family {
    /// The gate's size limits. The defaults refuse the 362-pattern `attack`
    /// family. The lazy DFA's cache keeps what it learns until this limit, a
    /// copy for every thread that ever matches, never given back, so it is
    /// the memory a family costs. Over a four-character afternoon's
    /// recordings (135 MB of game stream, through the whole model), 8 MB
    /// against 32 took each matching thread's gates from about 50 MB to
    /// about 40 for a quarter more time, a few seconds an hour of play; at
    /// 2 MB the gates thrash, five times slower.
    const SIZE_LIMIT: usize = 1 << 30;
    const DFA_SIZE_LIMIT: usize = 1 << 23;

    fn build_gate(&mut self) {
        self.gated = (0..self.defs.len())
            .filter(|&i| self.defs[i].regex.is_some())
            .collect();
        let sources = self
            .gated
            .iter()
            .filter_map(|&i| self.defs[i].regex.as_ref().map(Regex::as_str));
        self.gate = RegexSetBuilder::new(sources)
            .size_limit(Self::SIZE_LIMIT)
            .dfa_size_limit(Self::DFA_SIZE_LIMIT)
            .build()
            .ok();
    }

    /// The defs that can match `text`, in first-match order. Empty -- and
    /// unallocated -- for the great majority of lines.
    fn candidates(&self, text: &str) -> Vec<&Def> {
        match &self.gate {
            // `SetMatches` iterates ascending, and `gated` is ascending.
            Some(gate) => hydra_mem::part(hydra_mem::Part::CombatGates, || gate.matches(text))
                .into_iter()
                .filter_map(|i| self.gated.get(i).and_then(|&d| self.defs.get(d)))
                .collect(),
            None => self.defs.iter().collect(),
        }
    }
}

/// The loaded tables.
#[derive(Debug, Default)]
pub struct Defs {
    by_family: BTreeMap<String, Family>,
    /// `(family, name, pattern, error)` for every row that did not compile.
    failures: Vec<(String, String, String, String)>,
    /// `markup=1` rows with no entry in [`HAND_PORTED`].
    unported: Vec<(String, u32)>,
    /// Whether a pattern addresses us, compiled beside the tables so it
    /// shares their one static rather than owning a second.
    addresses_self: Option<Regex>,
    /// The weapon a swing or fire line names, likewise.
    swing_weapon: Option<Regex>,
    /// Creature-linked lines that carry no combat fact and must not drive
    /// the target switcher.
    narration: Vec<Regex>,
    /// *"You nock `<ammo>` in your `<bow>`."* -- the only clue a pre-empted
    /// fire was a fire.
    nock: Option<Regex>,
}

fn table() -> &'static Defs {
    static DEFS: OnceLock<Defs> = OnceLock::new();
    DEFS.get_or_init(build)
}

/// The tables, loaded once.
#[must_use]
pub fn defs() -> &'static Defs {
    table()
}

/// Every name a flare is read as, from the flare families' rows, without
/// compiling a pattern: what a frontend lists to give each flare a colour
/// of its own.
#[must_use]
pub fn flare_names() -> std::collections::BTreeSet<&'static str> {
    [EFFECTS_TSV, FLARE_MIRROR_TSV]
        .into_iter()
        .flat_map(|tsv| tsv.lines().skip(1))
        .filter_map(|line| {
            let cols: Vec<&str> = line.splitn(3, '\t').collect();
            let family = column(&cols, 0)?;
            matches!(family, "flare" | "flare_mirror").then_some(column(&cols, 1)?)
        })
        .collect()
}

/// A TSV column, or `None` when absent or empty.
fn column<'a>(cols: &[&'a str], index: usize) -> Option<&'a str> {
    cols.get(index)
        .map(|c| c.trim_end_matches('\r'))
        .filter(|c| !c.is_empty())
}

fn build() -> Defs {
    let mut out = Defs::default();
    for tsv in [ATTACKS_TSV, RESULTS_TSV, EFFECTS_TSV, FLARE_MIRROR_TSV] {
        for line in tsv.lines().skip(1).filter(|l| !l.is_empty()) {
            let cols: Vec<&str> = line.splitn(7, '\t').collect();
            let (Some(family), Some(name)) = (column(&cols, 0), column(&cols, 1)) else {
                continue;
            };
            let role = column(&cols, 2).map_or(Role::None, Role::parse);
            let order = column(&cols, 3)
                .and_then(|o| o.parse::<u32>().ok())
                .unwrap_or(0);
            let flags = column(&cols, 4).unwrap_or("");
            let extra: BTreeMap<String, String> = column(&cols, 5)
                .unwrap_or("")
                .split(';')
                .filter_map(|kv| kv.split_once('='))
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .collect();
            let mut pattern = column(&cols, 6).unwrap_or("").to_owned();

            // A hand-written row replaces the data's at the same position. A
            // tag-reading row with no replacement is a fact, not an error,
            // until the test says otherwise.
            let port = HAND_PORTED
                .iter()
                .find(|p| p.family == family && p.order == order);
            let mut veto = None;
            match port {
                Some(p) => {
                    p.pattern.clone_into(&mut pattern);
                    veto = p.veto.and_then(|v| crate::pattern::compile_gated(v).ok());
                }
                None if extra.get("markup").map(String::as_str) == Some("1") => {
                    out.unported.push((family.to_owned(), order));
                    continue;
                }
                None => {}
            }

            let regex = if pattern.is_empty() {
                None
            } else {
                let source = if flags.contains('i') {
                    format!("(?i){pattern}")
                } else {
                    pattern.clone()
                };
                match crate::pattern::compile_gated(&source) {
                    Ok(re) => Some(re),
                    Err(e) => {
                        out.failures.push((
                            family.to_owned(),
                            name.to_owned(),
                            pattern.clone(),
                            e.to_string(),
                        ));
                        None
                    }
                }
            };

            out.by_family
                .entry(family.to_owned())
                .or_default()
                .defs
                .push(Def {
                    family: family.to_owned(),
                    name: name.to_owned(),
                    role,
                    order,
                    extra,
                    pattern,
                    regex,
                    veto,
                });
        }
    }
    for family in out.by_family.values_mut() {
        family.defs.sort_by_key(|d| d.order);
        family.build_gate();
    }
    out.addresses_self =
        crate::pattern::compile(r"(?i)\b(?:at|towards?|upon|around|near|on)\s+your?\b").ok();
    // The capture ends at the ` at ` that precedes the target. In plain text
    // the target simply follows; there is no link tag to stop at.
    out.swing_weapon = crate::pattern::compile(
        r"^You(?: take aim and)? (?:swing|fire) (?:an? |your |some )?(?<weapon>.+?) at \S",
    )
    .ok();
    out.narration = [
        r" leaps from the back of .+? as .+? topples, narrowly avoiding being pinned",
        r" looks a little bit more wary after that display!",
        // a hidden creature revealed by an AoE flare: printed BEFORE the
        // bloom line that names it (seen in a recorded hunt)
        r" is forced out of hiding!",
        r" gurgles out an animalistic shriek of rage, ",
        // a sanguine ooze splitting on the hit (seen in a recorded hunt)
        r" splatter across the ground, wobbling disconcertingly as they twitch together to form ",
        r" pulses larger, bubbling grotesquely with new mass\.",
        r" pulses monstrously as .+? swells to its full size!",
        r"^You are now targeting ",
    ]
    .iter()
    .filter_map(|p| crate::pattern::compile(p).ok())
    .collect();
    out.nock = crate::pattern::compile(r"^You nock .+? in your (?<weapon>[^.]+)\.\s*$").ok();
    out
}

impl Defs {
    /// Every def in a family, in first-match order. Empty for an unknown family.
    #[must_use]
    pub fn family(&self, name: &str) -> &[Def] {
        self.by_family.get(name).map_or(&[], |f| f.defs.as_slice())
    }

    /// How the barrier flare `name` stops an attack (`barrier=` on its
    /// row): `block`, before any roll, so the attack may or may not have
    /// hit (the thorns, the mirror image); `absorb`, a hit taken instead
    /// (bark). `None` for a flare that is no barrier, or one not yet known.
    #[must_use]
    pub fn barrier(&self, name: &str) -> Option<&str> {
        ["flare", "flare_mirror"]
            .into_iter()
            .flat_map(|family| self.family(family))
            .find_map(|def| (def.name == name).then(|| def.extra("barrier")).flatten())
    }

    /// Whether the flare `name` fires on a first flight only
    /// (`first_flight=1` on its row): an arrow of a volley's later rounds
    /// cannot carry it, where an older flare rides every round.
    #[must_use]
    pub fn first_flight(&self, name: &str) -> bool {
        ["flare", "flare_mirror"]
            .into_iter()
            .flat_map(|family| self.family(family))
            .any(|def| def.name == name && def.flag("first_flight"))
    }

    /// Whether the flare `name`'s line says whose it is: some row of it
    /// captures the attacker, or speaks to us (`you`, `your`). A flare
    /// whose every row names no one is ours only on a named swing of ours.
    #[must_use]
    pub fn names_its_owner(&self, name: &str) -> bool {
        // The main table's rows say it when the flare has any there: a
        // mirror row's other wording ("echo in your ears") is no owner.
        let main: Vec<&Def> = self
            .family("flare")
            .iter()
            .filter(|d| d.name == name)
            .collect();
        let rows: Vec<&Def> = if main.is_empty() {
            self.family("flare_mirror")
                .iter()
                .filter(|d| d.name == name)
                .collect()
        } else {
            main
        };
        rows.iter().any(|def| {
            def.pattern.contains("(?<attacker>")
                || def
                    .pattern
                    .split(|c: char| !c.is_ascii_alphabetic())
                    .any(|w| matches!(w.to_ascii_lowercase().as_str(), "you" | "your" | "yourself"))
        })
    }

    /// For a flare that is a lasting effect's tick (`lowsteel_dot`,
    /// `minorfire906_burn`, `telepathy_loreflaredot`), the start every
    /// flare that sets it off begins with: `lowsteel`, `minorfire906`,
    /// `telepathy`. A tick is whoever's set it off on that creature.
    #[must_use]
    pub fn tick_of(name: &str) -> Option<&str> {
        if let Some(lore) = name.strip_suffix("_loreflaredot") {
            return Some(lore);
        }
        name.strip_suffix("_dot")
            .or_else(|| name.strip_suffix("_burn"))
    }

    /// Whether the flare `name` spreads to creatures beyond the one its
    /// swing was at (`spreads=1` on its row): what a firing could have
    /// reached is counted for it alone. The `aoe` flag is not this: it
    /// says a flare may ride each target of a multi-target swing.
    #[must_use]
    pub fn spreads(&self, name: &str) -> bool {
        ["flare", "flare_mirror"]
            .into_iter()
            .flat_map(|family| self.family(family))
            .any(|def| def.name == name && def.flag("spreads"))
    }

    /// Whether the flare `name` is a gemstone's (`gemstone=1` on its row,
    /// in the main table or the mirror), and the property's mnemonic when
    /// the row names it (`property=`): `Some(None)` for a gemstone flare
    /// whose property is not yet known by its game word.
    #[must_use]
    pub fn gemstone_property(&self, name: &str) -> Option<Option<&str>> {
        ["flare", "flare_mirror"]
            .into_iter()
            .flat_map(|family| self.family(family))
            .find(|def| def.name == name && def.flag("gemstone"))
            .map(|def| def.extra("property"))
    }

    /// The defs in `family` that can match `text`, in first-match order.
    fn candidates(&self, family: &str, text: &str) -> Vec<&Def> {
        self.by_family
            .get(family)
            .map_or_else(Vec::new, |f| f.candidates(text))
    }

    /// Families with patterns whose gate did not build: they scan linearly.
    /// `tests/combat_gate.rs` asserts there are none.
    pub fn ungated(&self) -> impl Iterator<Item = &str> {
        self.by_family
            .iter()
            .filter(|(_, f)| f.gate.is_none() && !f.gated.is_empty())
            .map(|(name, _)| name.as_str())
    }

    /// The family names the tables declare.
    pub fn families(&self) -> impl Iterator<Item = &str> {
        self.by_family.keys().map(String::as_str)
    }

    /// Rows whose pattern did not compile: `(family, name, pattern, error)`.
    #[must_use]
    pub fn compile_failures(&self) -> &[(String, String, String, String)] {
        &self.failures
    }

    /// Flagged `markup=1` rows with no hand-port: `(family, order)`.
    #[must_use]
    pub fn unported(&self) -> &[(String, u32)] {
        &self.unported
    }

    /// The first def in `family` whose pattern matches `text`, with captures.
    ///
    /// First match wins, in data order.
    #[must_use]
    pub fn first_match<'t>(&self, family: &str, text: &'t str) -> Option<(&Def, Captures<'t>)> {
        self.candidates(family, text)
            .into_iter()
            .find_map(|d| d.captures(text).map(|c| (d, c)))
    }

    /// The first def in `family` with the given role that matches `text`.
    #[must_use]
    pub fn first_match_with_role<'t>(
        &self,
        family: &str,
        role: Role,
        text: &'t str,
    ) -> Option<(&Def, Captures<'t>)> {
        self.candidates(family, text)
            .into_iter()
            .filter(|d| d.role == role)
            .find_map(|d| d.captures(text).map(|c| (d, c)))
    }

    /// Does any def in `family` match `text`?
    #[must_use]
    pub fn any_match(&self, family: &str, text: &str) -> bool {
        self.candidates(family, text)
            .into_iter()
            .any(|d| d.captures(text).is_some())
    }

    /// Does a def's own pattern text address us?
    ///
    /// `\b(?:at|towards?|upon|around|near|on)\s+your?\b`, case-insensitive,
    /// tested against the def's **source**: some inbound defs name us in the
    /// literal rather than a capture (*"springs from the shadows and strikes
    /// at you!"*), and have an attacker capture and no target capture.
    #[must_use]
    pub fn pattern_addresses_self(&self, pattern: &str) -> bool {
        self.addresses_self
            .as_ref()
            .is_some_and(|re| re.is_match(pattern))
    }

    /// The weapon a 2p swing or fire line names in prose.
    ///
    /// Swing lines do not capture the weapon in their def -- `You swing a
    /// kelyn-edged slim short sword at ...` -- and the state machine needs it
    /// to claim pre-flares by weapon.
    #[must_use]
    pub fn swing_weapon(&self, text: &str) -> Option<String> {
        self.swing_weapon
            .as_ref()?
            .captures(text)?
            .name("weapon")
            .map(|m| m.as_str().to_owned())
    }

    /// Is this narration that links a creature but states no combat fact?
    ///
    /// A rider leaping clear of its toppling mount, bystanders growing wary,
    /// our own target-set echo. Fed to the target switcher, these would split
    /// the open attack into phantom per-creature events.
    #[must_use]
    pub fn is_narration(&self, text: &str) -> bool {
        self.narration.iter().any(|re| re.is_match(text))
    }

    /// The bow a *"You nock ... in your `<bow>`."* line names.
    #[must_use]
    pub fn nock_weapon(&self, text: &str) -> Option<String> {
        self.nock
            .as_ref()?
            .captures(text)?
            .name("weapon")
            .map(|m| m.as_str().to_owned())
    }

    /// The names in an `attack_class` role: which attacks are environmental,
    /// self-inflicted, or room-targeted.
    pub fn attack_class(&self, role: Role) -> impl Iterator<Item = &str> {
        self.family("attack_class")
            .iter()
            .filter(move |d| d.role == role)
            .map(|d| d.name.as_str())
    }
}
