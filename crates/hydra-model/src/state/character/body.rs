//! Body parts, and the wound/scar accessors over them.
//!
//! Wounds and scars are the same shape read two ways: one type, and a
//! [`Track`] to say which. The one real difference is which the game's
//! injury mode shows ([`InjuryMode`]).
//!
//! # Sixteen parts, not fourteen
//!
//! The game's documentation lists fourteen body locations. The wire carries
//! **sixteen**: it adds `leftFoot` and `rightFoot`, which the sneaking rule
//! reads (`injured.rs`). The documentation is authoritative where it speaks
//! and incomplete elsewhere.
//!
//! # The composites are not the obvious groupings
//!
//! Three of them, and two are surprising enough that the tests assert their
//! membership rather than their results:
//!
//! | Composite | Parts | Note |
//! |---|---|---|
//! | `arms` | arms **and hands** | four parts, not two |
//! | `limbs` | arms, hands, legs | **no feet**, though the wire has them |
//! | `torso` | chest, abdomen, back **and both eyes** | eyes are not torso anatomically |
//!
//! The shapes carry meaning: a rank-3 `limbs` scar is a severed limb and a
//! rank-3 eye scar a missing eye, which is why `limbs` excluding feet matters
//! -- a severed foot is not a severed limb for that purpose.
//!
//! Each takes the **maximum**, not a sum. A character with four rank-1 wounds
//! has `arms == 1`.

use std::collections::BTreeMap;

use super::Injury;

/// Which injuries the game's injury window shows: its three radio buttons,
/// `injrRad`, `scarRad` and `bothRad`, the one set with `value='1'`.
/// VERIFIED in a month of captures: Both 140 times, Scars 29, Injuries
/// never; the radios come in the window's `openDialog`, before any image.
/// Both is the useful mode, since a wound covers a scar otherwise.
///
/// **What a mode hides, the model keeps.** In those captures a hand wounded
/// and scarred shows `Injury1` under Both and `Scar1` under Scars, and a part
/// only wounded shows whole under Scars. Read as if every image said
/// everything, switching to Scars would erase the wounds, and back to Both
/// the scars under them: wounds and scars would flash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InjuryMode {
    /// `injrRad`: wounds.
    Wounds,
    /// `scarRad`: scars.
    Scars,
    /// `bothRad`: both, a wound over a scar.
    Both,
}

impl InjuryMode {
    /// `wounds`, `scars` or `both`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Wounds => "wounds",
            Self::Scars => "scars",
            Self::Both => "both",
        }
    }
}

/// Read the injury window's radio buttons: the one set names the mode.
pub(crate) fn read_radios(
    character: &mut super::Character,
    widgets: &hydra_protocol::frame::DialogWidgets,
) {
    for attrs in &widgets.widgets {
        let get = |name: &str| {
            attrs
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
        };
        let mode = match get("id") {
            Some("injrRad") => InjuryMode::Wounds,
            Some("scarRad") => InjuryMode::Scars,
            Some("bothRad") => InjuryMode::Both,
            _ => continue,
        };
        if get("value") == Some("1") {
            character.injury_mode = Some(mode);
        }
    }
}

/// Fold one injury image into `character`, as its injury window's mode
/// allows ([`InjuryMode`]), and note the part as observed. An unrecognized
/// image clears the part, as it always has, but cannot prove it healthy.
pub(super) fn apply_image(character: &mut super::Character, part: &str, name: &str) {
    if let Some(index) = ALL_PARTS.iter().position(|id| *id == part) {
        if name == part
            || matches!(
                name,
                "Injury1"
                    | "Injury2"
                    | "Injury3"
                    | "Scar1"
                    | "Scar2"
                    | "Scar3"
                    | "Nsys1"
                    | "Nsys2"
                    | "Nsys3"
            )
        {
            character.observed_body_parts |= 1 << index;
        } else {
            character.observed_body_parts &= !(1 << index);
        }
    }
    let rank = |prefix: &str| -> Option<u8> { name.strip_prefix(prefix)?.parse().ok() };
    if part == "nsys" {
        // The nerves' image says one rank, wound or scar as the window's
        // mode has it. Under Scars it says nothing of the wound: a script
        // that switches the window to Scars and back every move would
        // otherwise heal the nerves and hurt them again each time. Under
        // Wounds a whole image says the wound is healed, and nothing of a
        // scar.
        let nerve = match character.injury_mode {
            Some(InjuryMode::Scars) => None,
            Some(InjuryMode::Wounds) if name == part => {
                character.nerves_wound_healed();
                None
            }
            _ if name == part => Some(0),
            _ => rank("Nsys"),
        };
        if let Some(nerve) = nerve {
            character.apply_nerve_rank(nerve);
        }
        if name == part || name.starts_with("Nsys") {
            return;
        }
    }
    let known = character.injuries.get(part).copied().unwrap_or_default();
    let scars_only = character.injury_mode == Some(InjuryMode::Scars);
    let injury = if let Some(wound) = rank("Injury") {
        // A wound covers a scar; it is not evidence the old scar healed.
        Injury {
            wound,
            scar: known.scar,
        }
    } else if let Some(scar) = rank("Scar") {
        // Shown both ways, a scar image means no wound remains over it;
        // showing scars only, it says nothing about the wound.
        Injury {
            wound: if scars_only { known.wound } else { 0 },
            scar,
        }
    } else {
        // Whole, in what the window shows: under Scars no scar, under
        // Wounds no wound, the other track kept; shown both ways, whole.
        match character.injury_mode {
            Some(InjuryMode::Scars) => Injury {
                wound: known.wound,
                scar: 0,
            },
            Some(InjuryMode::Wounds) => Injury {
                wound: 0,
                scar: known.scar,
            },
            Some(InjuryMode::Both) | None => Injury::default(),
        }
    };
    if injury.is_hurt() {
        character.injuries.insert(part.to_owned(), injury);
    } else {
        character.injuries.remove(part);
    }
}

/// The sixteen body parts the `injuries` dialog names.
///
/// Wire spelling, which is what the dialog's `id` attribute carries and what
/// [`Character::injuries`](super::Character::injuries) is keyed by.
pub const ALL_PARTS: [&str; 16] = [
    "leftEye",
    "rightEye",
    "head",
    "neck",
    "back",
    "chest",
    "abdomen",
    "leftArm",
    "rightArm",
    "rightHand",
    "leftHand",
    "leftLeg",
    "rightLeg",
    "leftFoot",
    "rightFoot",
    "nsys",
];

/// `arms`: both arms **and both hands**.
pub const ARMS: [&str; 4] = ["leftArm", "rightArm", "leftHand", "rightHand"];

/// `limbs`: arms, hands and legs -- **not feet**.
///
/// The omission is load-bearing rather than an oversight to correct: a
/// rank-3 `limbs` scar is a severed limb ([`Body::has_severed_limb`]), and a
/// severed foot is not one for that purpose.
pub const LIMBS: [&str; 6] = [
    "leftArm",
    "rightArm",
    "leftHand",
    "rightHand",
    "leftLeg",
    "rightLeg",
];

/// `torso`: chest, abdomen, back **and both eyes**.
///
/// The eyes are not anatomically torso, but the herbs group them the same
/// way -- `'minor organ wound'` covers the same set -- so the grouping is the
/// game's.
pub const TORSO: [&str; 5] = ["rightEye", "leftEye", "chest", "abdomen", "back"];

/// Which of an [`Injury`]'s two tracks to read.
///
/// The one thing wounds and scars differ in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Track {
    /// Fresh injuries. Heal to nothing, or to a scar.
    Wound,
    /// What a partially-healed wound left behind.
    ///
    /// **Only visible once no wound covers it** in the game's default injury
    /// mode, which is what `Scars.all_scars` swaps modes to defeat. The model
    /// retains the last scar it was shown (`character.rs`'s
    /// `apply_injury_image`), so this reports what is known rather than what
    /// is currently displayed.
    Scar,
}

/// Wound and scar ranks by body part.
///
/// A thin reader over [`Character::injuries`](super::Character::injuries),
/// so it holds a borrow rather than a copy.
#[derive(Debug, Clone, Copy)]
pub struct Body<'a> {
    parts: &'a BTreeMap<String, Injury>,
}

impl<'a> Body<'a> {
    /// Read over one character's injuries.
    #[must_use]
    pub const fn new(parts: &'a BTreeMap<String, Injury>) -> Self {
        Self { parts }
    }

    /// One part's rank on one track.
    ///
    /// **Zero for a part that is whole**, and zero for a part the wire has
    /// never mentioned. Those are the same thing here: the dialog sends every
    /// part it knows about, and `apply_injury_image` removes a part that heals
    /// rather than storing a zero, so absence IS "no injury".
    #[must_use]
    pub fn rank(&self, part: &str, track: Track) -> u8 {
        let injury = self.parts.get(part).copied().unwrap_or_default();
        match track {
            Track::Wound => injury.wound,
            Track::Scar => injury.scar,
        }
    }

    /// The worst rank across a group, as the composites do.
    ///
    /// **Maximum, not sum.** Four rank-1 wounds give 1.
    #[must_use]
    pub fn worst(&self, parts: &[&str], track: Track) -> u8 {
        parts.iter().map(|p| self.rank(p, track)).max().unwrap_or(0)
    }

    /// `arms`: the worst of both arms and both hands.
    #[must_use]
    pub fn arms(&self, track: Track) -> u8 {
        self.worst(&ARMS, track)
    }

    /// `limbs`: the worst of arms, hands and legs. **Feet excluded.**
    #[must_use]
    pub fn limbs(&self, track: Track) -> u8 {
        self.worst(&LIMBS, track)
    }

    /// `torso`: the worst of chest, abdomen, back and both eyes.
    #[must_use]
    pub fn torso(&self, track: Track) -> u8 {
        self.worst(&TORSO, track)
    }

    /// Every part's rank on one track, including the whole ones.
    ///
    /// Unlike
    /// [`Character::injuries`](super::Character::injuries) -- which holds only
    /// hurt parts, so `is_empty` answers "unhurt" without a scan -- this lists
    /// all sixteen, because a caller asking for "all wounds" wants a complete
    /// picture rather than a sparse one.
    #[must_use]
    pub fn all(&self, track: Track) -> BTreeMap<&'static str, u8> {
        ALL_PARTS
            .into_iter()
            .map(|part| (part, self.rank(part, track)))
            .collect()
    }

    /// Is anything hurt on this track?
    #[must_use]
    pub fn any(&self, track: Track) -> bool {
        ALL_PARTS.iter().any(|p| self.rank(p, track) > 0)
    }

    /// **A severed limb.**
    ///
    /// A rank-3 limb SCAR, which the game describes as *"a missing right
    /// arm"*. Named here because the herb that treats it is its own type
    /// (`'severed limb'`) and a caller should not have to know the magic
    /// number.
    #[must_use]
    pub fn has_severed_limb(&self) -> bool {
        self.limbs(Track::Scar) == 3
    }

    /// **A missing eye.**
    ///
    /// A rank-3 eye scar -- *"a missing right eye"*. Note this reads the eyes
    /// directly rather than through [`Self::torso`], which would also match a
    /// rank-3 chest scar.
    #[must_use]
    pub fn has_missing_eye(&self) -> bool {
        self.rank("leftEye", Track::Scar) == 3 || self.rank("rightEye", Track::Scar) == 3
    }
}
