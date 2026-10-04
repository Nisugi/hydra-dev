//! Can this character act? The four injury predicates.
//!
//! The rules here encode game mechanics: which injuries at which ranks stop
//! casting, sneaking, searching and ranged attacks, and which of those Sigil
//! of Determination lets a character ignore.
//!
//! # Arithmetic only
//!
//! The predicates are arithmetic over values the `injuries` dialog already
//! gave. Nothing here sends a command, caches, or toggles the game's injury
//! display mode: a model crate does not send commands
//! (`model_does_no_file_io` makes the same point about the filesystem).
//!
//! # How wounds and scars relate
//!
//! The game's documentation on wounds states the whole model:
//!
//! **1. A part carries a wound AND a scar at once, and both are readable.**
//!
//! > *"Scars are the remnants of old wounds that have been partially healed
//! > through herbs or empathic self-healing. ... if there is both a scar and a
//! > fresh wound on the same location then **the wound must be healed
//! > first**."*
//!
//! So healing a rank-2 wound runs: R2 wound, then R1 wound with an R2 scar,
//! then an R2 scar alone, then an R1 scar, then healthy. `character.rs`
//! retains a known scar when a new wound image arrives rather than writing
//! `scar: 0` over it.
//!
//! **2. Scars come only from healing**, so one cannot appear mid-hunt:
//!
//! > *"A character who is healed by an empath will not have a scar."*
//!
//! **3. `effective = max(wound, scar unless rank 1)`:**
//!
//! > *"Rank 1 scars never have any mechanical penalties. More significant
//! > scars have penalties **similar to wounds of the same level**."*
//!
//! There is no `Unknown` answer: a scar under a wound is observable, as two
//! coexisting facts per part, so every predicate can answer.
//!
//! # One rule, not two
//!
//! Spellcasting merges each arm with its hand as `max(arm, hand)` and ignores
//! rank-1 scars. Summing wound and scar separately across the pair, or
//! counting rank-1 scars, would be a different rule, and not the game's.

use std::collections::BTreeMap;

use super::Injury;

/// A body part's wire id, as the `injuries` dialog names it.
///
/// Not an enum: the wire's part list is the game's, `nsys` sits in it beside
/// anatomical parts, and a part we have never seen must still be storable.
/// The groups below name the ones the rules care about.
pub type PartId = str;

/// The parts each rule reasons about.
pub mod groups {
    /// Both eyes.
    pub const EYES: [&str; 2] = ["leftEye", "rightEye"];
    /// Both arms.
    pub const ARMS: [&str; 2] = ["leftArm", "rightArm"];
    /// Both hands.
    pub const HANDS: [&str; 2] = ["leftHand", "rightHand"];
    /// Both legs.
    pub const LEGS: [&str; 2] = ["leftLeg", "rightLeg"];
    /// Both feet.
    pub const FEET: [&str; 2] = ["leftFoot", "rightFoot"];
    /// The head and the nervous system.
    ///
    /// `nsys` is a body part on this wire, not a separate mechanism --
    /// `character.rs`'s module doc records the same thing.
    pub const HEAD_AND_NERVES: [&str; 2] = ["head", "nsys"];
}

/// Why an action is blocked, or that it is not.
///
/// **Three-valued, and the third is the point.** A predicate returning `bool`
/// would have to answer `true` or `false` for a character whose scars are
/// hidden under wounds, and both answers can be wrong. `Unknown` is the same
/// distinction `PsmSet::has_table` and `Effects::active_in` draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Able {
    /// The character can perform the action.
    Yes,
    /// A rank-3 injury blocks it, and Sigil of Determination cannot bypass.
    ///
    /// Certain regardless of hidden scars: a wound at rank 3 blocks whatever
    /// is underneath it.
    NoCritical,
    /// Blocked by a rank-2 injury or a cumulative total.
    NoInjured,
}

impl Able {
    /// Can the character do it?
    ///
    /// The two `No` variants are kept distinct because Sigil of Determination
    /// bypasses one and not the other, and a caller deciding whether to cast
    /// Sigil needs to know which it is looking at.
    #[must_use]
    pub const fn is_yes(self) -> bool {
        matches!(self, Self::Yes)
    }

    /// Would Sigil of Determination unblock this?
    ///
    /// The game's documentation: *"Sigil of Determination allows you to ignore penalties from
    /// rank 2 and lower wounds, including combined penalties from multiple
    /// wounds. It does not allow you to ignore penalties from rank 3 wounds."*
    #[must_use]
    pub const fn sigil_would_help(self) -> bool {
        matches!(self, Self::NoInjured)
    }
}

/// The injury state the predicates read.
///
/// Borrows the model's map rather than copying it, and carries an optional
/// overlay of scars a `_injury` round trip revealed.
#[derive(Debug, Clone, Copy)]
pub struct Injuries<'a> {
    parts: &'a BTreeMap<String, Injury>,
    /// Whether Sigil of Determination is active.
    sigil: bool,
}

impl<'a> Injuries<'a> {
    /// Read the predicates against what the `injuries` dialog showed.
    ///
    /// Scars under wounds are invisible; see the module docs.
    #[must_use]
    pub const fn new(parts: &'a BTreeMap<String, Injury>) -> Self {
        Self {
            parts,
            sigil: false,
        }
    }

    /// Whether Sigil of Determination is active.
    ///
    /// The caller reads it from the Buffs dialog. Passed in rather than read
    /// here, because this crate's effects live beside it and a classifier
    /// that reached for them would no longer be stateless.
    #[must_use]
    pub const fn with_sigil(mut self, active: bool) -> Self {
        self.sigil = active;
        self
    }

    /// The rank that governs one part.
    ///
    /// **Rank-1 scars are ignored**, and the worse of wound and scar wins.
    /// Both facts are the game's.
    #[must_use]
    pub fn effective_rank(&self, part: &PartId) -> u8 {
        let injury = self.parts.get(part).copied().unwrap_or_default();
        // A rank-1 scar carries no penalty.
        let scar = if injury.scar == 1 { 0 } else { injury.scar };
        injury.wound.max(scar)
    }

    /// The worse of a matched pair, as the arm/hand rules require.
    ///
    /// `max(arm, hand)` **per side** rather than summing them: a rank-2 arm and
    /// a rank-2 hand on one side is a rank-2
    /// side, not a rank-4 one.
    fn side(&self, arm: &PartId, hand: &PartId) -> u8 {
        self.effective_rank(arm).max(self.effective_rank(hand))
    }

    /// Any of these parts at exactly this rank.
    fn any_at(&self, rank: u8, parts: &[&PartId]) -> bool {
        parts.iter().any(|p| self.effective_rank(p) == rank)
    }

    /// Any of these parts at this rank or worse.
    fn any_at_or_above(&self, rank: u8, parts: &[&PartId]) -> bool {
        parts.iter().any(|p| self.effective_rank(p) >= rank)
    }

    /// Can the character cast spells?
    ///
    /// The most involved of the four, and the only one with a cumulative rule.
    #[must_use]
    pub fn able_to_cast(&self) -> Able {
        let critical: Vec<&PartId> = ["head", "nsys"].into_iter().chain(groups::EYES).collect();
        if self.any_at(3, &critical) {
            return Able::NoCritical;
        }

        let left = self.side("leftArm", "leftHand");
        let right = self.side("rightArm", "rightHand");
        if left == 3 || right == 3 {
            return Able::NoCritical;
        }

        if self.sigil {
            return Able::Yes;
        }

        if self.any_at_or_above(2, &groups::HEAD_AND_NERVES) {
            return Able::NoInjured;
        }

        // **Cumulative**, and this is where a hidden scar bites: two rank-1
        // wounds each covering a rank-2 scar total 2 here and 4 in the game.
        let eyes: u8 = groups::EYES.iter().map(|p| self.effective_rank(p)).sum();
        if eyes >= 3 {
            return Able::NoInjured;
        }
        if left.saturating_add(right) >= 3 {
            return Able::NoInjured;
        }

        Able::Yes
    }

    /// Can the character sneak?
    ///
    /// Rank-3 legs or feet block sneaking and Sigil does not help -- which is
    /// what every other action's "critical" means -- so it answers
    /// [`Able::NoCritical`], although legs and feet are on no other action's
    /// critical list.
    #[must_use]
    pub fn able_to_sneak(&self) -> Able {
        let parts: Vec<&PartId> = groups::LEGS.into_iter().chain(groups::FEET).collect();
        if self.any_at(3, &parts) {
            return Able::NoCritical;
        }
        if self.sigil {
            return Able::Yes;
        }
        if self.any_at_or_above(2, &parts) {
            return Able::NoInjured;
        }
        Able::Yes
    }

    /// Can the character search?
    #[must_use]
    pub fn able_to_search(&self) -> Able {
        let critical: Vec<&PartId> = ["head", "nsys"].into_iter().chain(groups::EYES).collect();
        if self.any_at(3, &critical) {
            return Able::NoCritical;
        }
        if self.sigil {
            return Able::Yes;
        }
        if self.any_at_or_above(2, &groups::HEAD_AND_NERVES) {
            return Able::NoInjured;
        }
        Able::Yes
    }

    /// Can the character use ranged weapons?
    ///
    /// The widest critical list: head, nerves, eyes, arms **and** hands.
    #[must_use]
    pub fn able_to_use_ranged(&self) -> Able {
        let critical: Vec<&PartId> = ["head", "nsys"]
            .into_iter()
            .chain(groups::EYES)
            .chain(groups::ARMS)
            .chain(groups::HANDS)
            .collect();
        if self.any_at(3, &critical) {
            return Able::NoCritical;
        }
        if self.sigil {
            return Able::Yes;
        }
        // **`nsys` is in this list and not in `HEAD_AND_NERVES`'s usage
        // above** -- the rank-2 check here is arms, hands and nerves, with the
        // head excluded. **VERIFIED in the game**, against a documentation
        // table that lists only spellcasting and searching for rank-2
        // nerves: the table is incomplete, not contradictory.
        let blocking: Vec<&PartId> = groups::ARMS
            .into_iter()
            .chain(groups::HANDS)
            .chain(["nsys"])
            .collect();
        if self.any_at_or_above(2, &blocking) {
            return Able::NoInjured;
        }
        Able::Yes
    }
}
