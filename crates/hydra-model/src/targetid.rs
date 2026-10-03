//! Creature tags: `targetid.lic`'s idea (the author, 2026-09-30: *"it adds a
//! unique identifier to each creature and shows it after their name. It's a
//! way to distinguish them apart since you can't see their id and their id is
//! just a string of numbers"*).
//!
//! Blueprint: Cena's `cena-model/src/targetid.rs`, its data side.
//!
//! **A tag is handed out, not worked out from the id.** The author: *"the
//! first character being unique is more important, so you don't have to base
//! the tag off their id, just assign it to their id and make sure it's unique
//! with a unique starting character. creatures that get cleaned up release
//! their tag."* So each creature is given a [`Mark`] when the registry first
//! sees it: a character no other creature in the room has, and random ones,
//! kept in its instance and gone with it.
//!
//! **What a tag shows is the player's to choose** ([`Style`]): three slots,
//! each the unique character, a random one, a separator of the player's
//! (`-`, `/`), or nothing; and the creature's health as a percent, three
//! digits, before or after, or not at all. `A7-042`, `042/A`, `A7K`.
//!
//! Not here yet: writing the tag into the lines a player is shown (it comes
//! with the lines published to viewers), and the commands that name a creature
//! by its tag (`tkill A7`; with the extras).

/// The characters a tag is made of: the letters first, then the digits.
const ALPHABET: &[u8; 36] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

/// The characters handed to one creature: the one no other creature in its
/// room had when it was first seen, and a random one for each slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    /// Unique in the room it was first seen in.
    pub unique: char,
    /// Random, one for each of the three slots.
    pub random: [char; 3],
}

/// What one of a tag's three slots shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    /// The creature's unique character.
    Unique,
    /// A random character of its own.
    Random,
    /// This character, the same for every creature: `-`, `/`.
    Separator(char),
    /// Nothing.
    None,
}

impl Slot {
    /// As the settings write it: `unique`, `random`, `none`, or the
    /// separator itself.
    #[must_use]
    pub fn word(self) -> String {
        match self {
            Self::Unique => "unique".to_owned(),
            Self::Random => "random".to_owned(),
            Self::None => "none".to_owned(),
            Self::Separator(c) => c.to_string(),
        }
    }

    /// From the settings' `word`: a separator is one character that is not
    /// a letter or a digit, so it is never taken for part of a tag.
    #[must_use]
    pub fn of(word: &str) -> Option<Self> {
        let word = word.trim();
        match word.to_ascii_lowercase().as_str() {
            "unique" => Some(Self::Unique),
            "random" => Some(Self::Random),
            "none" | "" => Some(Self::None),
            _ => {
                let mut chars = word.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) if !c.is_alphanumeric() && !c.is_whitespace() => {
                        Some(Self::Separator(c))
                    }
                    _ => None,
                }
            }
        }
    }
}

/// Where a tag shows the creature's health.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Health {
    /// Not at all.
    #[default]
    Off,
    /// Before its characters: `042/A`.
    Front,
    /// After them: `A7-042`.
    Back,
}

impl Health {
    /// As the settings write it.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Front => "front",
            Self::Back => "back",
        }
    }

    /// From the settings' `word`.
    #[must_use]
    pub fn of(word: &str) -> Option<Self> {
        match word.trim().to_ascii_lowercase().as_str() {
            "off" | "none" => Some(Self::Off),
            "front" => Some(Self::Front),
            "back" => Some(Self::Back),
            _ => None,
        }
    }
}

/// A character's settings file's `targetid` section: whether its creatures'
/// tags are shown (`.targetid`, the General page). Only the switch so far
/// (the author, 2026-10-02: *"targetid, just the switch for now"*); the
/// look is [`Style`]'s default.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Shown {
    /// Shown; off when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
}

impl Shown {
    /// The section's name in the settings file.
    pub const SECTION: &str = "targetid";

    /// How tags look while shown; `None` while off.
    #[must_use]
    pub fn style(&self) -> Option<Style> {
        self.enabled.unwrap_or(false).then(Style::default)
    }
}

/// How a tag looks: its three slots and its health.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    /// The three slots, in order.
    pub slots: [Slot; 3],
    /// Where the health goes.
    pub health: Health,
}

impl Default for Style {
    /// Three characters, the first unique: `A7K`.
    fn default() -> Self {
        Self {
            slots: [Slot::Unique, Slot::Random, Slot::Random],
            health: Health::Off,
        }
    }
}

/// A mark for a new creature, `id`, in a room whose other creatures'
/// unique characters are `taken`: the first letter free, a digit when the
/// letters are gone, and when all are (never yet), the first again. Its
/// random characters are drawn from the id, so the same creature seen
/// twice from nothing gets the same ones.
#[must_use]
pub fn assign(id: i64, taken: impl IntoIterator<Item = char>) -> Mark {
    let taken: Vec<char> = taken.into_iter().collect();
    let unique = ALPHABET
        .iter()
        .map(|b| char::from(*b))
        .find(|c| !taken.contains(c))
        .unwrap_or('A');
    let mut bits = id.unsigned_abs().wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut random = ['A'; 3];
    for slot in &mut random {
        *slot = char::from(ALPHABET[usize::try_from(bits % 36).unwrap_or(0)]);
        bits /= 36;
    }
    Mark { unique, random }
}

/// A creature's mark and its health, a whole percent 0 to 100, as a tag
/// wants them; `None` before the registry has handed it a mark.
#[must_use]
pub fn of(creature: &crate::state::creatures::CreatureInstance) -> Option<(Mark, u32)> {
    // Clamped first, so the cast neither wraps nor truncates past the range.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 0..=100 before the cast"
    )]
    let health = creature.hp_percent().round().clamp(0.0, 100.0) as u32;
    Some((creature.mark()?, health))
}

/// The tag `style` makes of `mark`, with `health` a percent when it shows.
#[must_use]
pub fn tag(mark: Mark, style: Style, health: Option<u32>) -> String {
    let characters: String = style
        .slots
        .iter()
        .enumerate()
        .filter_map(|(at, slot)| match slot {
            Slot::Unique => Some(mark.unique),
            Slot::Random => Some(mark.random[at]),
            Slot::Separator(c) => Some(*c),
            Slot::None => None,
        })
        .collect();
    let health = health.map(|percent| format!("{:03}", percent.min(100)));
    match (style.health, health) {
        (Health::Front, Some(health)) => format!("{health}{characters}"),
        (Health::Back, Some(health)) => format!("{characters}{health}"),
        _ => characters,
    }
}

#[cfg(test)]
mod tests {
    use super::{Health, Mark, Slot, Style, assign, tag};

    const MARK: Mark = Mark {
        unique: 'A',
        random: ['K', '7', 'Q'],
    };

    /// The unique character is the first letter no other creature here
    /// has, then the digits; the random ones come from the id, the same
    /// each time.
    #[test]
    fn a_mark_is_handed_out_letters_first() {
        assert_eq!(assign(5, []).unique, 'A');
        assert_eq!(assign(5, ['A', 'B']).unique, 'C');
        let letters: Vec<char> = ('A'..='Z').collect();
        assert_eq!(assign(5, letters).unique, '0');
        assert_eq!(assign(99, []).random, assign(99, []).random);
    }

    /// The author's shapes: the slots in order, a separator as given,
    /// nothing for none, the health three digits before or after.
    #[test]
    fn a_tag_is_its_slots_and_its_health() {
        let style = |slots, health| Style { slots, health };
        assert_eq!(tag(MARK, Style::default(), Some(42)), "A7Q");
        assert_eq!(
            tag(
                MARK,
                style(
                    [Slot::Unique, Slot::Random, Slot::Separator('-')],
                    Health::Back
                ),
                Some(42)
            ),
            "A7-042"
        );
        assert_eq!(
            tag(
                MARK,
                style(
                    [Slot::Separator('/'), Slot::Unique, Slot::None],
                    Health::Front
                ),
                Some(100)
            ),
            "100/A"
        );
        assert_eq!(Slot::of("-"), Some(Slot::Separator('-')));
        assert_eq!(Slot::of("unique"), Some(Slot::Unique));
        assert_eq!(Slot::of("7"), None, "never a letter or digit");
        assert_eq!(Health::of("front"), Some(Health::Front));
    }
}
