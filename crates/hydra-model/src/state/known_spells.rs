//! The spells this character knows: the `Spells` stream.
//!
//! Once per login, after `<clearStream id="Spells"/>`:
//!
//! ```text
//! <stream id="Spells"><a exist="-10966483" coord="2524,1885" noun="">Minor Spiritual</a></stream>
//! <stream id="Spells">Minor Spiritual:</stream>
//! <stream id="Spells">  <a exist="-10966483" coord="2524,1865" noun="101">Spirit Warding I</a></stream>
//! ```
//!
//! A circle link (`noun=""`), a circle header (`Name:`), and a spell: a link
//! whose noun is the spell's number. This is the list the game shows, not one
//! derived from circle ranks.

use std::collections::BTreeMap;

use hydra_protocol::frame::{Link, LinkKind};
use hydra_protocol::runs::Runs;

/// The stream the list comes on.
pub const STREAM: &str = "Spells";

/// One known spell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnownSpell {
    /// As the list names it: `Spirit Warding I`.
    pub name: String,
    /// The circle header it was listed under: `Minor Spiritual`.
    pub circle: Option<String>,
    /// The game's link to it, as the list sent it: what a click on the
    /// spell asks.
    pub link: Link,
}

/// The spells the game lists, by number.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KnownSpells {
    spells: BTreeMap<u32, KnownSpell>,
    /// The circle header the next spell is under.
    circle: Option<String>,
    /// Whether the game has sent the list at all.
    stated: bool,
}

impl KnownSpells {
    /// Whether the list holds `number`; `None` until the game has sent it.
    #[must_use]
    pub fn knows(&self, number: u32) -> Option<bool> {
        self.stated.then(|| self.spells.contains_key(&number))
    }

    /// One spell, if listed.
    #[must_use]
    pub fn get(&self, number: u32) -> Option<&KnownSpell> {
        self.spells.get(&number)
    }

    /// Every listed spell, by number.
    pub fn iter(&self) -> impl Iterator<Item = (u32, &KnownSpell)> {
        self.spells.iter().map(|(number, spell)| (*number, spell))
    }

    /// Forget the list: the next login burst sends it again.
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    /// How many spells are listed.
    #[must_use]
    pub fn len(&self) -> usize {
        self.spells.len()
    }

    /// Whether none are.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.spells.is_empty()
    }

    /// Whether the game has sent the list at all.
    #[must_use]
    pub const fn is_stated(&self) -> bool {
        self.stated
    }

    /// `<clearStream id="Spells"/>`: a new list begins.
    pub(super) fn begin(&mut self) {
        *self = Self {
            stated: true,
            ..Self::default()
        };
    }

    /// One line of the list.
    pub(super) fn read_line(&mut self, line: &Runs) {
        match classify(line) {
            Some(Row::Circle(circle)) => self.circle = Some(circle),
            Some(Row::Spell { number, name, link }) => {
                let circle = self.circle.clone();
                self.spells
                    .insert(number, KnownSpell { name, circle, link });
            }
            None => {}
        }
    }
}

/// What one line of the list is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    /// A circle header, `Minor Spiritual:`, less its colon.
    Circle(String),
    /// A spell: its number (the link's noun) and its name.
    Spell {
        /// The spell's number.
        number: u32,
        /// As the list names it.
        name: String,
        /// The game's link to it.
        link: Link,
    },
}

/// Classify one line of the list: a spell, a circle header, or neither (a
/// circle link has an empty noun, a blank line nothing).
#[must_use]
pub fn classify(line: &Runs) -> Option<Row> {
    for run in &line.runs {
        if let Some(link) = &run.link
            && let LinkKind::Exist { noun, .. } = &link.kind
        {
            let number = noun.parse().ok()?;
            return Some(Row::Spell {
                number,
                name: link.text.clone(),
                link: link.clone(),
            });
        }
    }
    let text = line.plain();
    let circle = text.trim().strip_suffix(':')?;
    (!circle.is_empty()).then(|| Row::Circle(circle.to_owned()))
}
