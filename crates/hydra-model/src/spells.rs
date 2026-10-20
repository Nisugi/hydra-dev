//! The spell table: what each spell is, costs, says, and locks out.
//!
//! Cut from an XML spell list by `tools/extract_spells.rb` into
//! `data/spells.tsv`, static game knowledge shipped as data in the same shape
//! as the crit tables, the bestiary and the armament aliases. MEASURED:
//! **515 spells, 628 messages.**
//!
//! # The durations are Ruby, and 40 of them are real code
//!
//! The one place the table cannot be read in full, so it is measured rather
//! than glossed. Of 338 `<duration>` bodies:
//!
//! | | Count | Here |
//! |---|---:|---|
//! | a plain number | 178 | [`Duration::Fixed`] |
//! | arithmetic over circle ranks, level, `known?` | 120 | [`Duration::Derived`] |
//! | **real Ruby** | 40 | [`Duration::Unknown`] |
//!
//! The 40 include five that `reget` the scrollback and re-parse a CS/TD line
//! to work out how long a spell landed for. That is a scripting language
//! embedded in a data file, and Hydra does not embed a scripting language.
//!
//! So they keep their Ruby verbatim and read as `Unknown`. Absent is not
//! zero, and a consumer asking gets `None` rather than a fabricated `0.25`.
//! [`Duration::Derived`] likewise keeps its expression rather than evaluating
//! it — turning `20 + Spells.minorspiritual` into a number needs the
//! character, so it belongs to whoever has one.
//!
//! # Cooldowns are two cast mechanics, not two data sources
//!
//! A cooldown that looks at group members belongs to a spell that is
//! self-cast but affects the whole group.
//!
//! | Kind | Cast | How the target is learned |
//! |---|---|---|
//! | [`CooldownKind::Group`] | **on yourself**, lands on everyone grouped | it is not — stamp all members |
//! | [`CooldownKind::Target`] | at one character | [`Spell::target_start`] names them |
//!
//! VERIFIED as a structural invariant over the whole table, not a coincidence
//! of five rows: **every `target` cooldown has a `target-start` message and no
//! `group` cooldown has one.** There is nothing to capture in a self-cast,
//! because no name appears in the line. Pinned by
//! `tests/spells.rs::the_two_cooldown_kinds_split_on_cast_mechanics`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

pub mod expr;
pub mod extras;

pub use extras::{Cost, Extras, ProcLine, Shape, Span};

const SPELLS_TSV: &str = include_str!("../data/spells.tsv");

/// Between the parts of one packed value, e.g. cast-type / kind / body.
///
/// ASCII US. **Not `|` and not `~`**: the duration bodies are Ruby and four
/// contain a literal `|` inside a block parameter
/// (`history.find { |l| ... }`), so joining with `|` split them mid-expression
/// and this reader would see fragments — misclassifying five as
/// [`Duration::Unknown`]. A test counting the kinds holds that.
const UNIT: char = '\u{1f}';

/// Between packed values in one column. ASCII RS, for the same reason.
const REC: char = '\u{1e}';

/// How long a spell lasts, as the table states it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Duration {
    /// A plain number of minutes.
    Fixed(String),
    /// Arithmetic over facts a character has: circle ranks, level, whether a
    /// spell is known.
    ///
    /// **Kept as its expression, not evaluated.** Resolving
    /// `20 + Spells.minorspiritual` needs a character, so it belongs to
    /// whoever has one rather than to a static table.
    Derived(String),
    /// Ruby Hydra does not evaluate.
    ///
    /// Five of these scrape the scrollback and re-parse a CS/TD line. The
    /// source is kept so nothing is lost, and a consumer gets `None` rather
    /// than a guess.
    Unknown(String),
}

impl Duration {
    /// The expression or number, whatever kind this is.
    #[must_use]
    pub fn source(&self) -> &str {
        match self {
            Self::Fixed(s) | Self::Derived(s) | Self::Unknown(s) => s,
        }
    }

    /// The duration in minutes, when the table stated a plain number.
    ///
    /// `None` for both other kinds — including [`Self::Derived`], which is
    /// knowable but not from here.
    #[must_use]
    pub fn minutes(&self) -> Option<f32> {
        match self {
            Self::Fixed(s) => s.parse().ok(),
            _ => None,
        }
    }
}

/// Which form of a casting a duration describes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CastType {
    /// Cast on yourself. The table's default when it names no form.
    SelfCast,
    /// Cast at someone else.
    Target,
}

/// What a spell is for.
///
/// The table's `type=` tag, parsed. The four that matter: **attack** (a bolt
/// or warding spell), **utility** (floating disk, water walking),
/// **offense** (Heroism) and **defense** (618).
///
/// **This is a closed vocabulary, so it is typed.** The tag has 19 distinct
/// values, but they are not 19 categories — they are these six, joined with
/// `/`, spelled two ways and ordered two ways:
///
/// | Written | Times |
/// |---|---:|
/// | `offense` / `offensive` | 26 / 2 |
/// | `attack/utility` / `utility/attack` | 12 / 1 |
/// | `defense/utility` / `utility/defense` | 5 / 1 |
///
/// Order carries nothing, so [`Spell::roles`] answers a **set**.
///
/// The distinction that matters to a behavior is [`Self::Attack`] against
/// [`Self::Offense`]: one does damage, the other makes you better at doing it.
/// MEASURED — **23 of 34** `offense` spells carry an attack-strength bonus
/// against **2 of 136** `attack` spells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    /// Does damage: a bolt, a warding spell.
    Attack,
    /// Improves your offence without damaging: Heroism.
    Offense,
    /// Improves your defence: 618.
    Defense,
    /// Does something else: floating disk, water walking.
    Utility,
    /// A cooldown, penalty or recovery the game shows as a spell.
    ///
    /// **Not a spell you cast.** 76 of them, and 12 more carry no tag at all
    /// while plainly belonging here — `Celerity Recovery`, `Rapid Fire
    /// Recovery`, `Shadow Mastery Cooldown`. Those are left untagged rather
    /// than reclassified, because guessing which of the 12 are timers is
    /// exactly the invention this project avoids.
    Timer,
    /// A bonus the game grants outside the four above.
    ///
    /// Kept as its own role rather than folded into [`Self::Offense`] or
    /// [`Self::Defense`], because it is genuinely mixed: `REIM Attack Boost`
    /// confers `bolt-as`/`physical-as`, `REIM Defense Boost` confers
    /// `bolt-ds`/`physical-ds`, and seven of the eleven confer nothing the
    /// table records. Mapping them would be a guess.
    Bonus,
}

impl Role {
    /// Every role.
    pub const ALL: [Self; 6] = [
        Self::Attack,
        Self::Offense,
        Self::Defense,
        Self::Utility,
        Self::Timer,
        Self::Bonus,
    ];

    /// Read one tag, accepting both spellings of `offense`.
    #[must_use]
    pub fn parse(tag: &str) -> Option<Self> {
        Some(match tag.trim() {
            "attack" => Self::Attack,
            // The table writes it both ways, 26 and 2. Same word.
            "offense" | "offensive" => Self::Offense,
            "defense" => Self::Defense,
            "utility" => Self::Utility,
            "timer" => Self::Timer,
            "bonus" => Self::Bonus,
            _ => return None,
        })
    }
}

/// Why a character is locked out of a spell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CooldownKind {
    /// Cast **on yourself**, landing on everyone grouped.
    ///
    /// The game tells the caster nothing about who it reached, so a consumer
    /// stamps every member optimistically. See the module doc.
    Group,
    /// Cast at one character, who is named by [`Spell::target_start`].
    Target,
}

/// One spell.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Spell {
    /// The spell number, e.g. 215.
    pub number: u16,
    /// Its name, e.g. `"Heroism"`.
    pub name: String,
    /// The table's `type=` tag, verbatim, e.g. `"attack/area"`.
    ///
    /// Kept so nothing the table said is lost. **Read
    /// [`Self::roles`] instead** — this string spells the same idea more than
    /// one way and in more than one order.
    pub kind: Option<String>,
    /// `all`, `self-cast`, `group`… Absent on one.
    pub availability: Option<String>,
    /// Mana, spirit, stamina and renew costs, when stated.
    pub mana: Option<u16>,
    /// Spirit cost.
    pub spirit: Option<u16>,
    /// Stamina cost.
    pub stamina: Option<u16>,
    /// The cost to renew, which differs from the cost to cast.
    pub renew: Option<u16>,
    /// Durations by cast form.
    pub durations: Vec<(CastType, Duration)>,
    /// Combat bonuses this spell confers, by the table's own type names.
    pub bonuses: Vec<(String, String)>,
    /// The message when it goes up on you.
    pub message_up: Option<String>,
    /// The message when it drops.
    pub message_down: Option<String>,
    /// The third-person message naming who it landed on.
    ///
    /// **Only ever present with a [`CooldownKind::Target`] cooldown** — see
    /// the module doc.
    pub target_start: Option<String>,
    /// Seconds a character is locked out, by kind.
    pub cooldowns: Vec<(CooldownKind, u32)>,
    /// What the table did not keep: each duration's shape, the casting
    /// flags, the costs as written, the cast procedure (`spells/extras.rs`).
    pub extras: Extras,
}

impl Spell {
    /// The spell circle this number belongs to.
    ///
    /// A three-digit number's circle is its first digit, anything else its
    /// first two. So 215 is circle 2 and 1215 is circle 12.
    ///
    /// **Total over every `u16`.** The shipped table's lowest number is 101,
    /// but `number` is a `pub` field, so `Spell { number: 5, .. }.circle()`
    /// must not panic. A number under 100 is its own first two digits, so it
    /// is its own answer; the digits are computed arithmetically rather than
    /// by slicing a string.
    #[must_use]
    pub const fn circle(&self) -> u16 {
        let mut head = self.number;
        if head >= 100 && head < 1000 {
            return head / 100;
        }
        // The first two digits of a 4- or 5-digit number; a number under 100
        // is already its own first two digits.
        while head >= 100 {
            head /= 10;
        }
        head
    }

    /// What this spell is for, as a set.
    ///
    /// The `type=` tag parsed: spelling normalised, order discarded. Empty
    /// when the table states no type, which 12 spells do — and not the same
    /// as "this spell does nothing".
    ///
    /// A tag this cannot read is **skipped rather than guessed at**, and
    /// [`Self::unreadable_roles`] reports it, so a table update that adds a
    /// seventh category is visible instead of silently absent.
    #[must_use]
    pub fn roles(&self) -> BTreeSet<Role> {
        self.kind
            .iter()
            .flat_map(|kind| kind.split('/'))
            .filter_map(Role::parse)
            .collect()
    }

    /// Whether this spell has a role.
    ///
    /// A whole-tag test: a substring test for `attack` would also match a role
    /// named `counterattack`, and this does not.
    #[must_use]
    pub fn is(&self, role: Role) -> bool {
        self.roles().contains(&role)
    }

    /// Whether the spell hits an area rather than one target.
    ///
    /// **A modifier, not a role.** MEASURED: five spells carry `area`, and
    /// every one of them carries `attack` too — `attack/area`,
    /// `attack/area/utility`. It qualifies how an attack lands rather than
    /// naming what the spell is for, so it is a question of its own instead
    /// of a sixth peer in [`Role`].
    #[must_use]
    pub fn is_area(&self) -> bool {
        self.kind
            .iter()
            .flat_map(|kind| kind.split('/'))
            .any(|tag| tag.trim() == "area")
    }

    /// Tags in `type=` that neither [`Role`] nor `area` accounts for.
    ///
    /// Empty across the whole shipped table. It exists so a future
    /// regeneration that introduces a tag reports it rather than dropping it.
    #[must_use]
    pub fn unreadable_roles(&self) -> Vec<&str> {
        self.kind
            .iter()
            .flat_map(|kind| kind.split('/'))
            .map(str::trim)
            .filter(|tag| !tag.is_empty() && *tag != "area" && Role::parse(tag).is_none())
            .collect()
    }

    /// The duration for a cast form, if the table states one.
    #[must_use]
    pub fn duration(&self, cast: CastType) -> Option<&Duration> {
        self.durations
            .iter()
            .find(|(form, _)| *form == cast)
            .map(|(_, duration)| duration)
    }

    /// How long a character is locked out of this spell, by kind.
    #[must_use]
    pub fn cooldown(&self, kind: CooldownKind) -> Option<u32> {
        self.cooldowns
            .iter()
            .find(|(held, _)| *held == kind)
            .map(|(_, seconds)| *seconds)
    }
}

/// The spell table, parsed once.
fn spells_by_number() -> &'static BTreeMap<u16, Spell> {
    &table().spells
}

/// The spells, and the compiled messages that start a cooldown.
///
/// Held by `table()`.
///
/// **One static, holding both.** The landing patterns are a pure function of
/// the same compile-time TSV as the spells, so they are built in the same
/// `get_or_init` rather than behind a second process global; a second would
/// be a second exception to the no-globals rule for no gain.
struct Tables {
    spells: BTreeMap<u16, Spell>,
    /// Each spell's number by its name, lowercased: asked for by every
    /// tracked effect every frame.
    by_name: std::collections::HashMap<String, u16>,
    landings: Vec<Landing>,
    /// The timer effects the game never lists in a dialog, known by their
    /// messages alone.
    timers: Vec<TimerMessage>,
}

/// A timer effect's messages, compiled: the line that puts it up, the line
/// that takes it down, and how long it lasts when the table states it.
struct TimerMessage {
    spell: u16,
    name: String,
    /// `^(?:message)$`: the whole line.
    up: regex::Regex,
    down: Option<regex::Regex>,
    /// How long it lasts, in seconds; none when the table does not say.
    secs: Option<u32>,
}

/// A timer effect's message seen: the effect goes up, or comes down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TimerChange {
    /// Its up message: the effect is on, for `secs` when known.
    Up {
        /// The spell.
        spell: u16,
        /// Its name, as the dialogs would show it.
        name: String,
        /// How long it lasts, in seconds; none when the table does not say.
        secs: Option<u32>,
    },
    /// Its down message: the effect is off.
    Down {
        /// The spell.
        spell: u16,
    },
}

/// One message that starts a per-character cooldown, compiled.
struct Landing {
    spell: u16,
    kind: CooldownKind,
    /// `^(?:message)$`: both kinds of message match the whole line.
    pattern: regex::Regex,
}

fn table() -> &'static Tables {
    static TABLE: OnceLock<Tables> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut spells: BTreeMap<u16, Spell> = SPELLS_TSV
            .lines()
            .filter(|line| !line.starts_with('#'))
            .skip(1) // the header
            .filter(|line| !line.trim().is_empty())
            .filter_map(|line| read_row(line).map(|spell| (spell.number, spell)))
            .collect();
        for (number, extra) in extras::read() {
            if let Some(spell) = spells.get_mut(&number) {
                spell.extras = extra;
            }
        }
        let landings = spells
            .values()
            .flat_map(|spell| {
                spell.cooldowns.iter().filter_map(|(kind, _)| {
                    // A group cooldown starts on the caster's own start
                    // message; a target one on the third-person message that
                    // names who it landed on (see the module doc's table).
                    let source = match kind {
                        CooldownKind::Group => spell.message_up.as_deref()?,
                        CooldownKind::Target => spell.target_start.as_deref()?,
                    };
                    // The messages are Ruby regexes. A pattern that
                    // does not compile is left out, and
                    // `every_cooldown_message_compiles` counts them so that
                    // is loud rather than silent.
                    let pattern = crate::pattern::compile(&format!("^(?:{source})$")).ok()?;
                    Some(Landing {
                        spell: spell.number,
                        kind: *kind,
                        pattern,
                    })
                })
            })
            .collect();
        let timers = spells
            .values()
            .filter(|spell| spell.is(Role::Timer))
            .filter_map(|spell| {
                let up =
                    crate::pattern::compile(&format!("^(?:{})$", spell.message_up.as_deref()?))
                        .ok()?;
                let down = spell
                    .message_down
                    .as_deref()
                    .and_then(|down| crate::pattern::compile(&format!("^(?:{down})$")).ok());
                let secs = spell
                    .duration(CastType::SelfCast)
                    .and_then(Duration::minutes)
                    .and_then(seconds);
                Some(TimerMessage {
                    spell: spell.number,
                    name: spell.name.trim().to_owned(),
                    up,
                    down,
                    secs,
                })
            })
            .collect();
        // The first spell of a name keeps it, as a scan found it.
        let mut by_name = std::collections::HashMap::new();
        for spell in spells.values() {
            by_name
                .entry(spell.name.trim().to_ascii_lowercase())
                .or_insert(spell.number);
        }
        Tables {
            spells,
            by_name,
            landings,
            timers,
        }
    })
}

/// `minutes` as whole seconds; none for a duration that is no length.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // checked in range first
fn seconds(minutes: f32) -> Option<u32> {
    let secs = (minutes * 60.0).round();
    (secs >= 0.0 && secs <= f32::from(u16::MAX)).then_some(secs as u32)
}

/// A line that puts a timer effect up or takes it down: one the game never
/// lists in a dialog, so its messages are the only word of it. `None` for
/// any other line.
#[must_use]
pub fn timer_change(line: &str) -> Option<TimerChange> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    table().timers.iter().find_map(|timer| {
        if timer.up.is_match(line) {
            return Some(TimerChange::Up {
                spell: timer.spell,
                name: timer.name.clone(),
                secs: timer.secs,
            });
        }
        timer
            .down
            .as_ref()
            .is_some_and(|down| down.is_match(line))
            .then_some(TimerChange::Down { spell: timer.spell })
    })
}

/// How many timer effects have an up message that compiles: what
/// [`timer_change`] watches for.
#[must_use]
pub fn timer_messages() -> usize {
    table().timers.len()
}

/// A line that starts a per-character cooldown, and who it lands on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CooldownLanding {
    /// The caster's own start message for a **group** casting: stamp every
    /// member.
    Group {
        /// The spell.
        spell: u16,
    },
    /// The third-person message naming who a targeted cast landed on.
    Target {
        /// The spell.
        spell: u16,
        /// The noun the message named.
        noun: String,
    },
}

/// Read a line as the start of a per-character spell cooldown.
///
/// Two kinds:
///
/// * **Group** -- the caster's own start message for a spell with a group
///   cooldown, **and** the line contains `your group`. The clause is the only
///   thing telling a group casting from a self-cast of the same spell, which
///   is why it is required.
/// * **Target** -- a spell's third-person start message, with the `noun`
///   capture naming who it landed on.
#[must_use]
pub fn cooldown_landing(line: &str) -> Option<CooldownLanding> {
    let line = line.trim();
    // Every main-window line comes through here, so the cheap test runs
    // first: a group landing needs `your group` before its regex is worth
    // trying, and only a target landing needs captures at all.
    let grouped = line.contains("your group");
    table()
        .landings
        .iter()
        .find_map(|landing| match landing.kind {
            CooldownKind::Group => {
                (grouped && landing.pattern.is_match(line)).then_some(CooldownLanding::Group {
                    spell: landing.spell,
                })
            }
            CooldownKind::Target => Some(CooldownLanding::Target {
                spell: landing.spell,
                noun: landing
                    .pattern
                    .captures(line)?
                    .name("noun")?
                    .as_str()
                    .to_owned(),
            }),
        })
}

/// How many cooldown-starting messages compiled, against how many the table
/// declares -- so a pattern that failed to compile is a test failure rather
/// than a cooldown that silently never starts.
#[must_use]
pub fn cooldown_messages_compiled() -> (usize, usize) {
    let declared = spells_by_number().values().map(|s| s.cooldowns.len()).sum();
    (table().landings.len(), declared)
}

/// One TSV row.
fn read_row(line: &str) -> Option<Spell> {
    let mut field = line.split('\t');
    let number: u16 = field.next()?.parse().ok()?;
    let name = field.next()?.to_owned();
    let kind = optional(field.next()?);
    let availability = optional(field.next()?);
    let mana = field.next()?.parse().ok();
    let spirit = field.next()?.parse().ok();
    let stamina = field.next()?.parse().ok();
    let renew = field.next()?.parse().ok();
    let durations = field.next()?.split(REC).filter_map(read_duration).collect();
    let bonuses = field
        .next()?
        .split(REC)
        .filter_map(|b| b.split_once(UNIT))
        .map(|(kind, value)| (kind.to_owned(), value.to_owned()))
        .collect();
    let message_up = optional(field.next()?);
    let message_down = optional(field.next()?);
    let target_start = optional(field.next()?);
    let mut cooldowns = Vec::new();
    if let Some(seconds) = field.next().and_then(|f| f.parse().ok()) {
        cooldowns.push((CooldownKind::Group, seconds));
    }
    if let Some(seconds) = field.next().and_then(|f| f.parse().ok()) {
        cooldowns.push((CooldownKind::Target, seconds));
    }
    Some(Spell {
        number,
        name,
        kind,
        availability,
        mana,
        spirit,
        stamina,
        renew,
        durations,
        bonuses,
        message_up,
        message_down,
        target_start,
        cooldowns,
        extras: Extras::default(),
    })
}

/// One `cast-type~kind~body` duration cell.
fn read_duration(cell: &str) -> Option<(CastType, Duration)> {
    let (cast, rest) = cell.split_once(UNIT)?;
    let (kind, body) = rest.split_once(UNIT)?;
    let cast = match cast {
        "target" => CastType::Target,
        _ => CastType::SelfCast,
    };
    let body = body.to_owned();
    let duration = match kind {
        "fixed" => Duration::Fixed(body),
        "derived" => Duration::Derived(body),
        _ => Duration::Unknown(body),
    };
    Some((cast, duration))
}

/// An empty TSV cell is an absent value, not an empty one.
fn optional(field: &str) -> Option<String> {
    (!field.is_empty()).then(|| field.to_owned())
}

/// A spell by number.
#[must_use]
pub fn spell(number: u16) -> Option<&'static Spell> {
    spells_by_number().get(&number)
}

/// A spell by name, case-insensitively.
#[must_use]
pub fn spell_named(name: &str) -> Option<&'static Spell> {
    let table = table();
    table
        .by_name
        .get(&name.trim().to_ascii_lowercase())
        .and_then(|number| table.spells.get(number))
}

/// Every spell, by number.
pub fn all() -> impl Iterator<Item = &'static Spell> {
    spells_by_number().values()
}

/// Every spell that locks a character out, with its kind and seconds.
///
/// MEASURED: five, and the split is by **cast mechanic** — see the module doc.
pub fn with_cooldowns() -> impl Iterator<Item = &'static Spell> {
    spells_by_number()
        .values()
        .filter(|s| !s.cooldowns.is_empty())
}

/// The name of a spell circle.
///
/// The gaps are real: there is no circle 13, 14 or 15, and the
/// numbering jumps to 65, 66 and then the 90s. A circle the game adds later
/// reads `None` rather than a wrong name.
#[must_use]
pub fn circle_name(circle: u16) -> Option<&'static str> {
    Some(match circle {
        1 => "Minor Spirit",
        2 => "Major Spirit",
        3 => "Cleric",
        4 => "Minor Elemental",
        5 => "Major Elemental",
        6 => "Ranger",
        7 => "Sorcerer",
        8 => "Old Healing List",
        9 => "Wizard",
        10 => "Bard",
        11 => "Empath",
        12 => "Minor Mental",
        16 => "Paladin",
        17 => "Arcane",
        65 => "Imbedded Enchantment",
        66 => "Death",
        // Spelled correctly here even where other sources misspell it
        // "Micellaneous": it is a display string with no wire meaning, and
        // nothing matches on it.
        90 => "Miscellaneous",
        95 => "Armor Specialization",
        96 => "Combat Maneuvers",
        97 => "Guardians of Sunfist",
        98 => "Order of Voln",
        99 => "Council of Light",
        // `None` rather than a placeholder name: a caller that wants
        // "Unknown Circle" can write it, and one that wants to know whether
        // the circle is real can tell.
        _ => return None,
    })
}
