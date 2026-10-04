//! Creatures that hide, and the ones the game forgets to give back.
//!
//! When a creature hides it is removed from the room's creatures. If it is
//! seen to hide, or it disappears without dying and without being seen to
//! leave, it hid. And when a creature attacks from hiding, the game sometimes
//! fails to add it back to the room's creatures, so a script cannot target
//! it. This module watches for the attack and puts the creature back.
//!
//! Two mechanisms, and the second is the one that earns the module:
//!
//! | | What it does | Why |
//! |---|---|---|
//! | **Hiding** | remembers *something is hidden here* | so a behavior can reveal it before leaving |
//! | **Reveal** | puts the creature **back on the roster** | **a game bug** drops it, and a script cannot target what is not there |
//!
//! # A creature can hide without saying so
//!
//! The prose is not the only signal, and it is not the reliable one. A
//! creature that **vanishes from `room creatures` without dying and without
//! being seen to leave has hidden** — that is an inference the roster already
//! supports, because [`Creatures`](super::creatures::Creatures) keeps the
//! previous roster and flags the dead
//! ([`Classification::Dead`](crate::state::creature::status::Classification::Dead)).
//!
//! **That inference does not live here.** It is
//! [`Creatures::vanished_unaccounted`](super::creatures::Creatures::vanished_unaccounted),
//! on the roster that owns the facts it reasons over: one home per fact.
//!
//! # Patterns are prose; participants are links
//!
//! Every hiding and reveal line names its creature the same way:
//!
//! ```text
//! <pushBold/>a <a exist="123" noun="troll">troll</a><popBold/> slips into hiding.
//! ```
//!
//! The parser already yields both the link and the bold depth, so a rule here
//! is the prose alone and the participants are the links. No pattern
//! re-tokenizes that fragment.
//!
//! # Monsterbold is the creature test
//!
//! A reveal requires bold **and** a positive `exist` id, deliberately: this
//! re-targets hidden *creatures*, and a player stepping out of hiding is not a
//! hunt target.
//!
//! VERIFIED against the corpus: **every line of these shapes from a player**
//! has a negative id and no bold, and none of them is read as a reveal:
//!
//! ```text
//! <a exist="-10319971" noun="Riend">Riend</a> comes out of hiding.
//! <a exist="-11182674" noun="Clairebie">Clairebie</a> leaps from hiding to attack!
//! ```
//!
//! Players hiding are tracked separately, by the `room players` status that
//! `RoomPlayer::is_hiding` reads, and this must not overwrite it.
//!
//! # Per-creature messages collapse
//!
//! Each creature has its own reveal and strike wording; they collapse into
//! the shared prose below.

use hydra_protocol::frame::LinkKind;
use hydra_protocol::runs::Run;

use crate::state::lines::ChunkLine;

/// A creature revealed from hiding, or the fact that one hid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sighting {
    /// Something hid in this room. No creature is named — that is the point.
    Hid,
    /// A creature came out of hiding, or struck from it.
    Revealed {
        /// The creature's `exist` id.
        id: String,
        /// Its noun, for targeting.
        noun: String,
        /// Its display name.
        name: String,
        /// Whether this was an attack from hiding rather than a plain reveal.
        ///
        /// A creature that strikes from hiding may re-hide immediately, so a behavior that
        /// wants to answer has to be quicker.
        struck: bool,
    },
}

/// Prose that means something hid, when it follows a creature.
///
/// # Anchored to the creature
///
/// The fifteen hiding lines are not one flat list. Most put the phrase
/// **straight after a bolded creature link** (`<pushBold/>a <a exist="123"
/// ...>...</a><popBold/> slips into hiding.`), and only the rest are bare
/// prose. Matching all of them anywhere in the text, with no link required,
/// would let `Bob says, "Something stirs in the shadows."` record a hider.
///
/// [`AFTER_CREATURE`] is the first kind: the phrase must be the text that
/// immediately follows a bolded, positive-id link. [`PROSE`] is the second,
/// matched anywhere -- **except in speech**: a player quoting the line must
/// not trip it. The `<preset id='speech'>` markup says who is talking, and a
/// line someone SAID is not the game narrating.
const AFTER_CREATURE: [&str; 7] = [
    " slips into hiding.",
    // `With a barely audible hiss, <creature> fades...`.
    " fades into the surroundings.",
    // `With a sibilant exhalation, <creature> slips...`.
    " slips into the shadows.",
    // One form ends in `.`, and another's pronoun link ends in `!`; both
    // follow a bolded positive-id link.
    " darts into the shadows",
    " disperses into roiling shadows!",
    " blends with the shadows, moving too swiftly for the eye to follow.",
    // `You notice the hiding place of <creature>, but do not ...`.
    ", but do not reveal your hidden position.",
];

/// The bare-prose hiding lines, which name no creature and are matched
/// anywhere in the text.
const PROSE: [&str; 5] = [
    "flies out of the shadows toward you!",
    "A faint silvery light flickers from the shadows.",
    "Suddenly, a tiny shard of jet black crystal flies from the shadows toward you!",
    "Something stirs in the shadows.",
    "The figure quickly disappears from view.",
];

/// What precedes the target in `... flies out of the shadows toward
/// <someone>!` -- a player's link directly, or a creature's after its
/// article. The one hiding shape with text on BOTH sides of the link, so it
/// is checked apart from [`AFTER_CREATURE`].
const FLIES_TOWARD: &str = "flies out of the shadows toward";

/// Prose that means a creature was revealed, collapsed from the twenty
/// per-creature reveal messages.
const REVEALED: [&str; 14] = [
    " is revealed from hiding.",
    " is forced from hiding!",
    " comes out of hiding.",
    " leaps out of",
    " suddenly leaps from",
    "The shadows melt away to reveal",
    "You discover the hiding place of",
    "You reveal ",
    "The thorny barrier surrounding you blocks the attack from the",
    ", who is forced into view!",
    " explodes from the shadows!",
    ", who was hidden!",
    " glides from the shadows and",
    " twists fluidly to spear you with",
];

/// Prose that means a creature struck from hiding, collapsed from the six
/// per-creature strike messages.
///
/// Tested before [`REVEALED`], though **VERIFIED that the order cannot
/// matter**: no `STRUCK` phrase contains any `REVEALED` phrase, so no line
/// reaches both. A mutation swapping the two passed the whole suite, which is
/// how that was found.
///
/// The order is kept because it states the intent — a strike *is* a reveal,
/// and the specific answer is the useful one — and because the two lists are
/// prose that will grow. It is **not** claimed to be load-bearing today, and
/// no test pretends otherwise: an unreachable branch given a test only to
/// satisfy a mutation would be a test of nothing.
const STRUCK: [&str; 6] = [
    " leaps from hiding to attack!",
    " springs upon you from behind",
    " leaps from the shadows and hurtles at you",
    " leaps from the shadows and throws",
    " glides past you in a single fluid motion, interposing",
    "Caught unaware, you can only stare in fascination as",
];

/// Read a line as a sighting, or `None` if it is not one.
///
/// A reveal needs a **bolded** creature link — see the module doc on why a
/// player coming out of hiding is not this.
#[must_use]
pub fn classify(line: &ChunkLine) -> Option<Sighting> {
    classify_text(line, &line.text())
}

/// [`classify`], given the line's text already rendered.
///
/// The chunk consumers render each line once and share it, rather than
/// rebuilding a line's text in every classifier it passes through.
pub(crate) fn classify_text(line: &ChunkLine, text: &str) -> Option<Sighting> {
    // A strike is also a reveal, so the specific test comes first.
    for (phrases, struck) in [(STRUCK.as_slice(), true), (REVEALED.as_slice(), false)] {
        if phrases.iter().any(|phrase| text.contains(phrase))
            && let Some((id, noun, name)) = bolded_creature(line)
        {
            return Some(Sighting::Revealed {
                id,
                noun,
                name,
                struck,
            });
        }
    }
    hid(line, text).then_some(Sighting::Hid)
}

/// Whether the line is one of the fifteen hiding lines, anchored as
/// [`AFTER_CREATURE`] describes.
fn hid(line: &ChunkLine, text: &str) -> bool {
    if line.is_spoken() {
        return false;
    }
    if PROSE.iter().any(|phrase| text.contains(phrase)) {
        return true;
    }
    after_links(line, text).any(|(run, before, after)| {
        let creature = bolded_positive(run);
        if flies_toward(before) {
            // One form is toward a PLAYER -- a negative id, no bold -- and
            // one toward a creature. Both end `!` straight after the link.
            let player = matches!(run.object().map(|l| &l.kind),
                Some(LinkKind::Exist { id, .. }) if id.starts_with('-'));
            return (creature || player) && after.starts_with('!');
        }
        creature
            && AFTER_CREATURE
                .iter()
                .any(|phrase| after.starts_with(phrase))
    })
}

/// Whether the text before a link ends `flies out of the shadows toward `,
/// with or without one word (a creature's article) between.
fn flies_toward(before: &str) -> bool {
    let before = before.trim_end();
    before.ends_with(FLIES_TOWARD)
        || before
            .rsplit_once(' ')
            .is_some_and(|(head, _article)| head.ends_with(FLIES_TOWARD))
}

/// Whether a run is a bolded link to a positive `exist` id: the
/// `<pushBold/>... <a exist="123" ...>` creature shape.
fn bolded_positive(run: &Run) -> bool {
    run.style.bold_depth > 0
        && matches!(run.object().map(|l| &l.kind),
            Some(LinkKind::Exist { id, .. }) if !id.starts_with('-'))
}

/// Every object link on the line, with the text before and after it.
///
/// A link can span several runs (a style change inside it), so the "after"
/// is taken from the LAST run of each span.
fn after_links<'a>(
    line: &'a ChunkLine,
    text: &'a str,
) -> impl Iterator<Item = (&'a Run, &'a str, &'a str)> + 'a {
    let runs = &line.runs.runs;
    let mut at = 0;
    let mut span_start = 0;
    runs.iter().enumerate().filter_map(move |(i, run)| {
        let object = run.object();
        // A run continuing the previous run's link keeps the span's start.
        if i == 0 || object.is_none() || runs[i - 1].object() != object {
            span_start = at;
        }
        at += run.text.len();
        let object = object?;
        if runs.get(i + 1).and_then(Run::object) == Some(object) {
            return None;
        }
        // `text` is these runs concatenated, so the offsets line up; `get`
        // rather than indexing so a caller passing other text degrades to
        // "no match" instead of a panic.
        Some((run, text.get(..span_start)?, text.get(at..)?))
    })
}

/// The first bolded creature link on a line.
///
/// **Bold is the creature test.** `Run::style.bold_depth` is the
/// `<pushBold/>` around the creature's link, already typed.
fn bolded_creature(line: &ChunkLine) -> Option<(String, String, String)> {
    line.runs
        .runs
        .iter()
        .filter(|run| run.style.bold_depth > 0)
        .find_map(|run| match run.object().map(|link| &link.kind) {
            Some(LinkKind::Exist { id, noun }) => {
                Some((id.clone(), noun.clone(), run.text.clone()))
            }
            _ => None,
        })
}

/// Where something was last seen hiding: exactly one room id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Overwatch {
    room: Option<String>,
}

impl Overwatch {
    /// Record that something hid in this room.
    pub fn hid_in(&mut self, room: Option<String>) {
        self.room = room;
    }

    /// The room something was last seen hiding in.
    #[must_use]
    pub fn room(&self) -> Option<&str> {
        self.room.as_deref()
    }

    /// Whether something is hiding in this room.
    ///
    /// **False when nothing has been seen**,
    /// and false in any other room: the tracker holds one room, so leaving
    /// and returning answers false until something hides again.
    #[must_use]
    pub fn hiders_in(&self, room: Option<&str>) -> bool {
        self.room.is_some() && self.room.as_deref() == room
    }

    /// Forget it.
    pub fn clear(&mut self) {
        self.room = None;
    }
}

// **Hiding-by-vanishing is `Creatures::vanished_unaccounted`, not here.**
//
// Departed-and-not-dead is not enough: gone just means not in the room, not
// hid. The third condition is **not seen to leave**, and a departure is read
// off the MARKUP (`departure.rs`), not matched
// against `creature_messages.tsv`'s 1,067 flee lines: the creature's `exist` id
// and the `<d>` direction are both in the line. No name lookup, no placeholder
// expansion, and a creature whose flee prose nobody recorded is handled as well
// as one in the table.
//
// The inference lives on `Creatures`, where the roster and the death state are,
// rather than here: this type knows about a ROOM something hid in and no ids at
// all. `Creatures::vanished_unaccounted` is the three-condition answer.
//
// The primitive under it, [`Creatures::departed`], says only what left, which
// is true; the flee classifier joins it to what that means.
