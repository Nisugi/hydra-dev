//! The character's gemstones: the collection `gem list all` prints, which of
//! them are equipped, and each one's properties with their ranks.
//!
//! The game says nothing of gemstones on its own: the listing comes when it
//! is asked for, and an equip or unequip answers with one line naming the
//! jewel. So the collection is read from the listing whenever one passes,
//! and the two answers flip the jewel they name between listings. The
//! properties' mnemonics come from the listing's own links: each property
//! is a `gem info <mnemonic>` link, so the name a report shows and the
//! word the game uses for it arrive together.
//!
//! A set cannot change in combat: the game asks for thirty seconds with no
//! hostile creature about before a gemstone is equipped or unequipped. A
//! hunt therefore has one set, which is what the combat recorder keeps of
//! it.

use serde::{Deserialize, Serialize};

use super::super::lines::ChunkLine;

/// How a gemstone is bound to the character.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Binding {
    /// `(greater binding)`.
    Greater,
    /// `(lesser binding)`.
    Lesser,
    /// A binding the listing did not say, or one not known here.
    #[default]
    Unknown,
}

/// One property a gemstone grants.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Property {
    /// The word the game knows it by: `mirrorimage`, `hunterafter`. From
    /// the listing's `gem info <mnemonic>` link; empty when the line had
    /// none.
    pub mnemonic: String,
    /// Its name as printed: `Mirror Image`, `Hunter's Afterimage`.
    pub name: String,
    /// `(Rank 1 of 5)`: the rank held, and the ranks there are. `None` for
    /// a property with no ranks (`Journey's Beginning`).
    pub rank: Option<(u8, u8)>,
}

/// One gemstone in the collection.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gemstone {
    /// Its number in the collection, as `gem equip <n>` takes it.
    pub number: u32,
    /// `a broken sanguine jewel`, as the listing prints it.
    pub description: String,
    /// How it is bound.
    pub binding: Binding,
    /// Equipped, so its properties are in force.
    pub equipped: bool,
    /// What it grants, in the listing's order.
    pub properties: Vec<Property>,
}

impl Gemstone {
    /// The listing's `Gemstone 6: a broken sanguine jewel (equipped)
    /// (greater binding)` line, when `line` is one.
    fn from_line(line: &ChunkLine) -> Option<Self> {
        let text = line.runs.plain();
        let rest = text.strip_prefix("Gemstone ")?;
        let (number, rest) = rest.split_once(':')?;
        let number = number.trim().parse().ok()?;
        // The jewel is the line's link (`gem equip <n>` or `gem unequip
        // <n>`); without one, the words before the first parenthesis.
        let description = line.links().next().map_or_else(
            || rest.split('(').next().unwrap_or("").trim().to_owned(),
            |link| link.text.trim().to_owned(),
        );
        let binding = if rest.contains("(greater binding)") {
            Binding::Greater
        } else if rest.contains("(lesser binding)") {
            Binding::Lesser
        } else {
            Binding::Unknown
        };
        Some(Self {
            number,
            description,
            binding,
            equipped: rest.contains("(equipped)"),
            properties: Vec::new(),
        })
    }

    /// Whether the equip answer's `your sanguine jewel` names this one:
    /// the answer keeps only the jewel's last word before `jewel`.
    fn is_called(&self, jewel: &str) -> bool {
        self.description
            .strip_suffix(jewel)
            .is_some_and(|before| before.is_empty() || before.ends_with(' '))
    }
}

/// A property line: `    * Mirror Image (Rank 1 of 5)`.
fn property_from_line(line: &ChunkLine) -> Option<Property> {
    let text = line.runs.plain();
    let rest = text.trim_start().strip_prefix("* ")?;
    let (name, rank) = match rest.split_once(" (Rank ") {
        Some((name, rank)) => {
            let rank = rank.trim_end_matches(')');
            let (held, of) = rank.split_once(" of ")?;
            (
                name,
                Some((held.trim().parse().ok()?, of.trim().parse().ok()?)),
            )
        }
        None => (rest.trim(), None),
    };
    let mnemonic = line
        .links()
        .find_map(|link| link.command()?.strip_prefix("gem info "))
        .unwrap_or_default()
        .trim()
        .to_owned();
    Some(Property {
        mnemonic,
        name: name.trim().to_owned(),
        rank,
    })
}

/// The collection as last listed, kept current by the equip answers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gemstones {
    /// Every gemstone, by number.
    pub collection: Vec<Gemstone>,
    /// Moved by every listing and every flip: zero until the first
    /// listing, so a reader tells "never listed" from "listed, none".
    /// Kept in the character's file, so a set read back from it counts as
    /// a change to whoever saw none.
    #[serde(default)]
    pub generation: u64,
}

impl Gemstones {
    /// A listing has been read, this session or an earlier one.
    #[must_use]
    pub const fn known(&self) -> bool {
        self.generation > 0
    }

    /// The equipped gemstones' properties, each with its gemstone: what a
    /// hunt is recorded with, and what a change is judged by.
    #[must_use]
    pub fn equipped_properties(&self) -> Vec<(&Gemstone, &Property)> {
        self.equipped()
            .flat_map(|g| g.properties.iter().map(move |p| (g, p)))
            .collect()
    }

    /// The gemstones equipped, in order.
    pub fn equipped(&self) -> impl Iterator<Item = &Gemstone> {
        self.collection.iter().filter(|g| g.equipped)
    }

    /// The equipped property called `mnemonic`, when one is.
    #[must_use]
    pub fn equipped_property(&self, mnemonic: &str) -> Option<(&Gemstone, &Property)> {
        self.equipped().find_map(|gemstone| {
            gemstone
                .properties
                .iter()
                .find(|p| p.mnemonic == mnemonic)
                .map(|p| (gemstone, p))
        })
    }

    /// A closed chunk read: a listing in it replaces the collection, and an
    /// equip or unequip answer flips the jewel it names. Whether a listing
    /// was read.
    pub fn read_chunk(&mut self, lines: &[ChunkLine]) -> bool {
        let mut listed: Vec<Gemstone> = Vec::new();
        for line in lines {
            if let Some(gemstone) = Gemstone::from_line(line) {
                listed.push(gemstone);
            } else if let Some(last) = listed.last_mut()
                && let Some(property) = property_from_line(line)
            {
                last.properties.push(property);
            } else {
                self.read_answer(&line.runs.plain());
            }
        }
        if listed.is_empty() {
            return false;
        }
        // A listing starts at 1; one that does not is a tail of the last,
        // and its numbers replace what was listed before under them.
        if listed.first().is_some_and(|g| g.number == 1) {
            self.collection = listed;
        } else {
            for gemstone in listed {
                match self
                    .collection
                    .iter_mut()
                    .find(|g| g.number == gemstone.number)
                {
                    Some(kept) => *kept = gemstone,
                    None => self.collection.push(gemstone),
                }
            }
            self.collection.sort_by_key(|g| g.number);
        }
        self.generation += 1;
        true
    }

    /// `Focusing briefly, you prepare your sanguine jewel for use.` and
    /// `Focusing briefly, you release your attunement on your hematite
    /// jewel and cease to benefit from its powers.`: the jewel named flips.
    /// A name that fits none or more than one of the collection changes
    /// nothing: the next listing says.
    fn read_answer(&mut self, text: &str) {
        let Some(rest) = text.strip_prefix("Focusing briefly, you ") else {
            return;
        };
        let (jewel, equipped) = if let Some(rest) = rest.strip_prefix("prepare your ") {
            (rest.strip_suffix(" for use."), true)
        } else if let Some(rest) = rest.strip_prefix("release your attunement on your ") {
            (
                rest.strip_suffix(" and cease to benefit from its powers."),
                false,
            )
        } else {
            return;
        };
        let Some(jewel) = jewel else {
            return;
        };
        let mut named = self.collection.iter_mut().filter(|g| g.is_called(jewel));
        if let (Some(gemstone), None) = (named.next(), named.next())
            && gemstone.equipped != equipped
        {
            gemstone.equipped = equipped;
            self.generation += 1;
        }
    }
}
