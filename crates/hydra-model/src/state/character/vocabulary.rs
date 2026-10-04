//! The closed vocabularies of a character sheet.
//!
//! Closed-vocabulary values get typed named fields. These are the sets that
//! are genuinely closed -- the game has a fixed list and the wire spells them
//! exactly one way.
//!
//! # Why enums
//!
//! **Every set below is the game's own list, spelled as the wire spells it.**
//! An enum makes a typo a compile error and an unknown value a visible `None`
//! rather than a row that silently never matches.
//!
//! What is NOT here, and deliberately:
//!
//! * **Race** -- one or two words. No fixed list is worth trusting. Genuinely
//!   open.
//! * **Profession** -- one word, hyphens allowed. Also unenumerated.
//! * **Citizenship town** -- free text.
//!
//! Those three stay `String`. Inventing an enum for them would turn a new
//! Simutronics race into a parse failure, which is worse than a string.
//!
//! # The pattern
//!
//! Each enum carries the `crit/types.rs` trio -- `ALL`, `as_str`, `parse` -- so
//! round-tripping is testable and the list lives in one place. `parse` is an
//! inherent fn returning `Option<Self>`, matching `DamageType::parse`
//! (`crit/types.rs`) rather than `FromStr`, because a wire value that is not
//! in the set is data we have not seen, not an error to propagate.

use std::fmt;

/// How badly death has worn on the character.
///
/// From the experience report's `Death's Sting:` field: `None`, `Light`,
/// `Moderate`, `Sharp`, `Harsh`, `Piercing` or `Crushing`.
///
/// Ordered as the game orders it, least to worst, and `Ord` follows that order
/// so a behavior can ask whether the sting is worse than `Light` without a
/// lookup table.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum DeathsSting {
    /// Printed `None`: no sting at all, the least severe value.
    None,
    /// Printed `Light`.
    Light,
    /// Printed `Moderate`.
    Moderate,
    /// Printed `Sharp`.
    Sharp,
    /// Printed `Harsh`.
    Harsh,
    /// Printed `Piercing`.
    Piercing,
    /// Printed `Crushing`: the most severe value.
    Crushing,
}

impl DeathsSting {
    /// Every variant, in the game's own severity order.
    pub const ALL: [Self; 7] = [
        Self::None,
        Self::Light,
        Self::Moderate,
        Self::Sharp,
        Self::Harsh,
        Self::Piercing,
        Self::Crushing,
    ];

    /// The wire spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Light => "Light",
            Self::Moderate => "Moderate",
            Self::Sharp => "Sharp",
            Self::Harsh => "Harsh",
            Self::Piercing => "Piercing",
            Self::Crushing => "Crushing",
        }
    }

    /// Parse the wire spelling.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.as_str() == text)
    }
}

impl fmt::Display for DeathsSting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The three societies a character may belong to.
///
/// Printed `Order of Voln`, `Council of Light` or `Guardians of Sunfist`.
///
/// **"Not a member" is absence, not a variant.** A string sentinel such as
/// `'None'` is something a reader must know to special-case;
/// `Option<Society>` says the same thing in the type. See [`Society::max_rank`]
/// for the one piece of arithmetic the
/// societies do not share.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Society {
    /// Printed `Order of Voln`; a Master holds rank 26.
    OrderOfVoln,
    /// Printed `Council of Light`; a Master holds rank 20.
    CouncilOfLight,
    /// Printed `Guardians of Sunfist`; a Master holds rank 20.
    GuardiansOfSunfist,
}

impl Society {
    /// Every society.
    pub const ALL: [Self; 3] = [
        Self::OrderOfVoln,
        Self::CouncilOfLight,
        Self::GuardiansOfSunfist,
    ];

    /// The wire spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OrderOfVoln => "Order of Voln",
            Self::CouncilOfLight => "Council of Light",
            Self::GuardiansOfSunfist => "Guardians of Sunfist",
        }
    }

    /// Parse the wire spelling.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.as_str() == text)
    }

    /// The rank a Master holds, which differs by society.
    ///
    /// **The wire does not send it.** The rank is absent for a Master -- the
    /// line reads "You are a Master in the Order of Voln." with no number --
    /// so the rank has to be supplied from knowledge of the game: Voln 26,
    /// the other two 20.
    ///
    /// That asymmetry is real (Voln has 26 steps, the others 20) and is the
    /// reason this is a method rather than one constant.
    #[must_use]
    pub const fn max_rank(self) -> u8 {
        match self {
            Self::OrderOfVoln => 26,
            Self::CouncilOfLight | Self::GuardiansOfSunfist => 20,
        }
    }
}

impl fmt::Display for Society {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The per-profession resource, one each.
///
/// Named by the `resource` report's amounts line and its `Suffused` line.
///
/// **The amounts line does not reliably say which one it is**, so the type is
/// only learned from a `Suffused` line. A
/// character with no suffused resource has amounts but no type, which is why
/// the type is stored separately and independently optional.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum ResourceType {
    /// Printed `Essence`.
    Essence,
    /// Printed `Necrotic Energy`.
    NecroticEnergy,
    /// Printed `Lore Knowledge`.
    LoreKnowledge,
    /// Printed `Motes of Tranquility`.
    MotesOfTranquility,
    /// Printed `Devotion`.
    Devotion,
    /// Printed `Nature's Grace`.
    NaturesGrace,
    /// Printed `Grit`.
    Grit,
    /// Printed `Luck Inspiration`.
    LuckInspiration,
    /// Printed `Guile`.
    Guile,
    /// Printed `Vitality`.
    Vitality,
}

impl ResourceType {
    /// Every resource type, in the wire's own alternation order.
    pub const ALL: [Self; 10] = [
        Self::Essence,
        Self::NecroticEnergy,
        Self::LoreKnowledge,
        Self::MotesOfTranquility,
        Self::Devotion,
        Self::NaturesGrace,
        Self::Grit,
        Self::LuckInspiration,
        Self::Guile,
        Self::Vitality,
    ];

    /// The wire spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Essence => "Essence",
            Self::NecroticEnergy => "Necrotic Energy",
            Self::LoreKnowledge => "Lore Knowledge",
            Self::MotesOfTranquility => "Motes of Tranquility",
            Self::Devotion => "Devotion",
            Self::NaturesGrace => "Nature's Grace",
            Self::Grit => "Grit",
            Self::LuckInspiration => "Luck Inspiration",
            Self::Guile => "Guile",
            Self::Vitality => "Vitality",
        }
    }

    /// Parse the wire spelling.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.as_str() == text)
    }
}

impl fmt::Display for ResourceType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The six Warrior Guild war cries.
///
/// # One identity per war cry
///
/// A war cry has two spellings, its full name ("Bertrandt's Bellow") and its
/// one-word command form (`bellow`). Storing learning under one and
/// un-learning under the other would mean a learned war cry could never be
/// un-learned. A named variant has one identity and that bug cannot be
/// expressed.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Warcry {
    /// Printed `Bertrandt's Bellow`; typed as `bellow`.
    BertrandtsBellow,
    /// Printed `Yertie's Yowlp`; typed as `yowlp`.
    YertiesYowlp,
    /// Printed `Gerrelle's Growl`; typed as `growl`.
    GerrellesGrowl,
    /// Printed `Seanette's Shout`; typed as `shout`.
    SeanettesShout,
    /// Printed `Carn's Cry`; typed as `cry`.
    CarnsCry,
    /// Printed `Horland's Holler`; typed as `holler`.
    HorlandsHoller,
}

impl Warcry {
    /// Every war cry, in the wire's own alternation order.
    pub const ALL: [Self; 6] = [
        Self::BertrandtsBellow,
        Self::YertiesYowlp,
        Self::GerrellesGrowl,
        Self::SeanettesShout,
        Self::CarnsCry,
        Self::HorlandsHoller,
    ];

    /// The wire spelling, as the `warcry` command prints it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::BertrandtsBellow => "Bertrandt's Bellow",
            Self::YertiesYowlp => "Yertie's Yowlp",
            Self::GerrellesGrowl => "Gerrelle's Growl",
            Self::SeanettesShout => "Seanette's Shout",
            Self::CarnsCry => "Carn's Cry",
            Self::HorlandsHoller => "Horland's Holler",
        }
    }

    /// The one-word command form, e.g. `bellow`.
    ///
    /// This is the PSM short name, and what the cost table is keyed by. Kept
    /// because it is what the player types.
    #[must_use]
    pub const fn short_name(self) -> &'static str {
        match self {
            Self::BertrandtsBellow => "bellow",
            Self::YertiesYowlp => "yowlp",
            Self::GerrellesGrowl => "growl",
            Self::SeanettesShout => "shout",
            Self::CarnsCry => "cry",
            Self::HorlandsHoller => "holler",
        }
    }

    /// Parse the wire spelling.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.as_str() == text)
    }
}

impl fmt::Display for Warcry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The five PSM categories.
///
/// `cman`, `feat`, `armor`, `shield` and `weapon`. Ascension is **not** one,
/// although its `<x> list all` command sits beside theirs -- see
/// [`AscensionTable`](super::psm::AscensionTable) for the three ways
/// ascension's output differs.
///
/// Each PSM has its own `<category> list all` command and its own rank table.
///
/// **The header phrase and the key prefix differ**, and not uniformly:
/// "Combat Maneuvers" is stored under `cman`. Here they are two methods on
/// one value, so the pair cannot drift apart.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum PsmCategory {
    /// Key prefix `armor`; `list all` heading `Armor Specializations`.
    Armor,
    /// Key prefix `cman`; `list all` heading `Combat Maneuvers`.
    CombatManeuver,
    /// Key prefix `feat`; `list all` heading `Feats`.
    Feat,
    /// Key prefix `shield`; `list all` heading `Shield Specializations`.
    Shield,
    /// Key prefix `weapon`; `list all` heading `Weapon Techniques`.
    Weapon,
}

impl PsmCategory {
    /// Every category.
    pub const ALL: [Self; 5] = [
        Self::Armor,
        Self::CombatManeuver,
        Self::Feat,
        Self::Shield,
        Self::Weapon,
    ];

    /// The key prefix, e.g. `cman`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Armor => "armor",
            Self::CombatManeuver => "cman",
            Self::Feat => "feat",
            Self::Shield => "shield",
            Self::Weapon => "weapon",
        }
    }

    /// The phrase the game prints in the `list all` header.
    ///
    /// As in "the following `<heading>` are available:".
    #[must_use]
    pub const fn heading(self) -> &'static str {
        match self {
            Self::Armor => "Armor Specializations",
            Self::CombatManeuver => "Combat Maneuvers",
            Self::Feat => "Feats",
            Self::Shield => "Shield Specializations",
            Self::Weapon => "Weapon Techniques",
        }
    }

    /// Parse the key prefix.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.as_str() == text)
    }

    /// Parse the `list all` header phrase.
    #[must_use]
    pub fn parse_heading(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.heading() == text)
    }
}

impl fmt::Display for PsmCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The account's subscription tier.
///
/// The wire says `F2P`, `Standard`, `Premium` or `Platinum`.
///
/// # This is four wire values, not three
///
/// All four are kept. Platinum is a different game instance with different
/// mechanics, so folding it into Premium would lose a fact a behavior may
/// need, with no way back.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum AccountType {
    /// Wire `F2P`.
    Free,
    /// Wire `Standard`.
    Normal,
    /// Wire `Premium`.
    Premium,
    /// Wire `Platinum`. Kept distinct from Premium.
    Platinum,
}

impl AccountType {
    /// Every tier.
    pub const ALL: [Self; 4] = [Self::Free, Self::Normal, Self::Premium, Self::Platinum];

    /// The canonical name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Free => "Free",
            Self::Normal => "Normal",
            Self::Premium => "Premium",
            Self::Platinum => "Platinum",
        }
    }

    /// Parse the **wire** spelling, which is not the canonical name.
    ///
    /// The wire says `F2P` and `Standard` where this type says `Free` and
    /// `Normal`; both spellings are accepted so a caller need not know which
    /// side it is on.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "F2P" | "Free" => Some(Self::Free),
            "Standard" | "Normal" => Some(Self::Normal),
            "Premium" => Some(Self::Premium),
            "Platinum" => Some(Self::Platinum),
            _ => None,
        }
    }
}

impl fmt::Display for AccountType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The seventeen Chronicles of Elanthia Houses (CHE).
///
/// There are three ways of learning the house, and all three name it from
/// this one list.
///
/// **Absence is `Option::None`, not a variant**: "No House affiliation" is
/// not a house, and a `'none'` string sentinel would be one more thing a
/// reader must special-case.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Che {
    /// Printed `Argent Aspis`.
    ArgentAspis,
    /// Printed `Rising Phoenix`.
    RisingPhoenix,
    /// Printed `Paupers`.
    Paupers,
    /// Printed `Arcane Masters`.
    ArcaneMasters,
    /// Printed `Brigatta`.
    Brigatta,
    /// Printed `Twilight Hall`.
    TwilightHall,
    /// Printed `Silvergate Inn`.
    SilvergateInn,
    /// Printed `Sovyn`.
    Sovyn,
    /// Printed `Sylvanfair`.
    Sylvanfair,
    /// Printed `Helden Hall`.
    HeldenHall,
    /// Printed `White Haven`.
    WhiteHaven,
    /// Printed `Beacon Hall`.
    BeaconHall,
    /// Printed `Rone Academy`.
    RoneAcademy,
    /// Printed `Willow Hall`.
    WillowHall,
    /// Printed `Moonstone Abbey`.
    MoonstoneAbbey,
    /// Printed `Obsidian Tower`.
    ObsidianTower,
    /// Printed `Cairnfang Manor`.
    CairnfangManor,
}

impl Che {
    /// Every House, in the regex's own order.
    pub const ALL: [Self; 17] = [
        Self::ArgentAspis,
        Self::RisingPhoenix,
        Self::Paupers,
        Self::ArcaneMasters,
        Self::Brigatta,
        Self::TwilightHall,
        Self::SilvergateInn,
        Self::Sovyn,
        Self::Sylvanfair,
        Self::HeldenHall,
        Self::WhiteHaven,
        Self::BeaconHall,
        Self::RoneAcademy,
        Self::WillowHall,
        Self::MoonstoneAbbey,
        Self::ObsidianTower,
        Self::CairnfangManor,
    ];

    /// The wire spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ArgentAspis => "Argent Aspis",
            Self::RisingPhoenix => "Rising Phoenix",
            Self::Paupers => "Paupers",
            Self::ArcaneMasters => "Arcane Masters",
            Self::Brigatta => "Brigatta",
            Self::TwilightHall => "Twilight Hall",
            Self::SilvergateInn => "Silvergate Inn",
            Self::Sovyn => "Sovyn",
            Self::Sylvanfair => "Sylvanfair",
            Self::HeldenHall => "Helden Hall",
            Self::WhiteHaven => "White Haven",
            Self::BeaconHall => "Beacon Hall",
            Self::RoneAcademy => "Rone Academy",
            Self::WillowHall => "Willow Hall",
            Self::MoonstoneAbbey => "Moonstone Abbey",
            Self::ObsidianTower => "Obsidian Tower",
            Self::CairnfangManor => "Cairnfang Manor",
        }
    }

    /// Parse the wire spelling.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.as_str() == text)
    }
}

impl fmt::Display for Che {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
