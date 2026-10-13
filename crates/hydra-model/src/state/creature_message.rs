//! Matching a game line against the bestiary's messages: **every kind** --
//! arrival, flee, death, decay, the attacks, the triggers, the casting
//! preparations, standing up, shaking off a stun, searching, the description
//! and the ambient flavor.
//!
//! # The gap this closes
//!
//! `creature_messages.tsv` holds **7,158** lines, joined onto every creature
//! by [`Creature::messages_of`](super::creature::Creature::messages_of).
//! This is what matches a line against them.
//!
//! A match of an [`MessageKind::Attack`] or [`MessageKind::Trigger`] line
//! also says **which**: the attack's name, or the effect -- `bind`, `web`,
//! `silence` -- the creature is about to land. That is the cause behind a
//! symptom, available before the symptom.
//!
//! # What this is for, and what it is NOT for
//!
//! **It is not how arrivals, departures and hides are told apart.** Leaving
//! a room carries a direction in `<d>`; arriving does not, and hiding does
//! not. MEASURED over eight combat logs: of the lines carrying a creature
//! link, all **195** departures carry a direction `<d>`, and **0** of 142
//! arrivals and 0 of 38 hides do. So `departure.rs` reads all three apart
//! from the markup alone.
//!
//! **It is not the earliest death signal either.** `<crtrStatus>` carries
//! `dead="1"` at the start of the blob, and the death line is usually
//! towards the end -- the status tag and the prose are in one blob, the tag
//! first. `<crtrStatus dead="1">` is the authority on death and this is not.
//! MEASURED for what it is worth: 184 `dead=` attributes across three logs,
//! every one inside a `room objs` component.
//!
//! So what this is for is narrow: it recognises a creature's prose as prose
//! -- which a log reader, a transcript or a highlight rule wants, and which
//! nothing else can do. It is not how a behavior learns that something died.
//!
//! # Who calls it
//!
//! The story marks a creature's own lines with it -- its death, a spell it
//! is preparing, a special about to land, its recovery -- for the theme to
//! colour (`hydra-ui`'s `creature_line`). Nothing in this crate calls it:
//! wiring death prose into `Creatures` would mean choosing between it and
//! `<crtrStatus>` as the authority on one creature's death, a decision with
//! no caller to justify it.
//!
//! # Placeholders, and why matching is not a plain compare
//!
//! MEASURED: **2,633 of the 7,158 lines carry a placeholder** -- 1,119 attack,
//! 802 flee, 171 death, 162 arrival, 121 spell prep, 88 stun break, the rest
//! scattered -- so two thirds of flee lines cannot be compared as text:
//!
//! ```text
//! An Agresh bear lumbers {direction}.
//! An Agresh bear slowly backs away, {pronoun} teeth bared.
//! ```
//!
//! Each placeholder has a closed list of forms, and a form missing from a
//! list makes an otherwise-correct message unmatchable -- `its` and `their`
//! (possessives) and `out` (a flee direction) must be there.
//!
//! The template's literal text is matched as is, and each `{name}` as one of
//! its forms. It is done without a regex engine -- the template is split on
//! its placeholders and the parts are matched in order, which is the same
//! decision `afflictions.rs` made for the same reason.
//!
//! # `{target}` and `{weapon}` are wildcards
//!
//! MEASURED: 362 lines carry `{target}` and 337 carry `{weapon}`, most of them
//! attacks. Neither has a closed list of forms.
//!
//! Both are treated here as **wildcards over a single segment**: any run of
//! text with no line break. The alternative is silently never matching 362
//! real lines.

use super::creature::MessageKind;

/// Pronoun forms, lowercase.
const PRONOUN: &[&str] = &[
    "he",
    "she",
    "it",
    "his",
    "her",
    "its",
    "their",
    "him",
    "them",
    "himself",
    "herself",
    "itself",
    "themselves",
];

/// Reflexive forms, lowercase.
const REFLEXIVE: &[&str] = &["himself", "herself", "itself", "themselves"];

/// Flee and arrival directions.
///
/// **`out` is in this list and is not a compass point.** Without it, every
/// "rides {target} out" line is unmatchable.
const DIRECTION: &[&str] = &[
    "north",
    "south",
    "east",
    "west",
    "up",
    "down",
    "out",
    "northeast",
    "northwest",
    "southeast",
    "southwest",
];

/// What one placeholder can be.
enum Slot {
    /// One of a closed list of forms, matched case-insensitively at the start
    /// of a line.
    OneOf(&'static [&'static str]),
    /// Any run of text: `{weapon}` and `{target}`.
    Wildcard,
}

fn slot_for(name: &str) -> Option<Slot> {
    match name {
        "pronoun" | "Pronoun" => Some(Slot::OneOf(PRONOUN)),
        "reflexive" | "Reflexive" => Some(Slot::OneOf(REFLEXIVE)),
        "direction" => Some(Slot::OneOf(DIRECTION)),
        "weapon" | "target" => Some(Slot::Wildcard),
        _ => None,
    }
}

/// What a matched message says happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    /// Which kind of message matched.
    pub kind: MessageKind,
    /// Which attack or which special, for [`MessageKind::Attack`] and
    /// [`MessageKind::Trigger`]: `claw`, `bind`. `None` for every other kind.
    pub key: Option<String>,
    /// The direction a `{direction}` placeholder captured, lowercased.
    ///
    /// **`None` for a message with no direction in it**, which is a real case:
    /// `A bear slowly backs away, its teeth bared.` is a flee line that names
    /// no direction. A consumer wanting "which way did it go" must handle that.
    pub direction: Option<String>,
}

/// Whether `line` is this template, and what it captured.
///
/// The template may carry placeholders; a literal one is a plain comparison.
#[must_use]
pub fn match_template(template: &str, line: &str) -> Option<Option<String>> {
    let line = line.trim();
    let mut direction = None;
    let mut rest = line;
    let mut tail = template;

    while let Some(open) = tail.find('{') {
        let close = tail[open..].find('}')? + open;
        let name = &tail[open + 1..close];
        let literal = &tail[..open];

        // The literal run before the placeholder must be exactly next.
        let head = rest.get(..literal.len())?;
        if !head.eq_ignore_ascii_case(literal) {
            return None;
        }
        rest = &rest[literal.len()..];

        let slot = slot_for(name)?;
        let after = &tail[close + 1..];
        // What the literal text after this placeholder starts with, up to the
        // next placeholder: the anchor a wildcard stops at.
        let anchor = after.split('{').next().unwrap_or("");

        match slot {
            Slot::OneOf(options) => {
                // Longest first, so `northeast` is not matched as `north`.
                let mut sorted: Vec<&&str> = options.iter().collect();
                sorted.sort_by_key(|o| std::cmp::Reverse(o.len()));
                let found = sorted.into_iter().find(|option| {
                    rest.get(..option.len())
                        .is_some_and(|head| head.eq_ignore_ascii_case(option))
                })?;
                if name == "direction" {
                    direction = Some((*found).to_ascii_lowercase());
                }
                rest = &rest[found.len()..];
            }
            Slot::Wildcard => {
                // Shortest match, as `RAW:.+?` is lazy: stop at the next
                // literal run. An empty anchor means the wildcard runs to the
                // end of the line.
                if anchor.is_empty() {
                    rest = "";
                } else {
                    let at = rest.find(anchor)?;
                    if at == 0 {
                        // `.+?` requires at least one character.
                        return None;
                    }
                    rest = &rest[at..];
                }
            }
        }
        tail = after;
    }

    rest.eq_ignore_ascii_case(tail).then_some(direction)
}

/// Match a line against one creature's messages of the given kinds.
///
/// Kinds are tried in the order given, and the first whole match wins. The
/// caller supplies the order because it knows what it is asking: a hunting
/// behavior cares whether a creature died before whether it fled.
#[must_use]
pub fn classify(
    creature: &super::creature::Creature,
    line: &str,
    kinds: &[MessageKind],
) -> Option<Match> {
    for kind in kinds {
        for message in creature.messages_of(*kind) {
            if let Some(direction) = match_template(&message.text, line) {
                return Some(Match {
                    kind: *kind,
                    key: message.key.clone(),
                    direction,
                });
            }
        }
    }
    None
}
