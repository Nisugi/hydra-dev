//! Floating disks: whose they are, and what they are called.
//!
//! # A disk is a room object named for someone
//!
//! `Bagagwa disk`, `fiery red Vasstryke disk`, `four-toned Desorceri coffret`.
//! Eleven nouns carry them ([`DISK_NOUNS`]), and the display text puts the owner's
//! name, capitalised, right before the noun -- which is what makes a disk
//! findable without the game ever labelling one as such. The noun comes
//! typed off the link, so only the owner's word is read: the word before the
//! noun, a capital then lowercase letters (`[A-Z][a-z]+`). The game allows no
//! other shape of name: no `McTavish`, no `D'iel`.
//!
//! **There is no possessive.** MEASURED over 45 wire logs (`logs/**/*.bytes`,
//! every `<a ... noun="<disk noun>">...</a>`): 2,953 links, 83 distinct;
//! **0** possessive (`Ryeka's disk`), 76 a capitalised name before the noun
//! (`Bagagwa disk`, `rusty iron Duffield disk`), and 7 furniture or loot
//! (`iron-bound walnut chest`, `crimson sphere`). A test written from an
//! invented possessive line would agree with code written from the same
//! invention and find no disk on the wire; the tests here use the wire's
//! shape (`faenor Demandred disk`).

use super::room::RoomItem;

/// The eleven nouns a floating disk can be.
///
/// All eleven. A twelfth would be a visible change here rather than a
/// silent miss.
pub const DISK_NOUNS: [&str; 11] = [
    "cassone", "chest", "coffer", "coffin", "coffret", "disk", "hamper", "saucer", "sphere",
    "trunk", "tureen",
];

/// One floating disk seen in the room.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disk {
    /// `exist=`, verbatim -- what a command targets.
    pub id: String,
    /// The noun, one of [`DISK_NOUNS`].
    pub noun: String,
    /// Whose it is, the name before the noun: `Bagagwa disk` -> `Bagagwa`.
    pub owner: String,
}

impl Disk {
    /// Read a room object as a disk, or `None` if it is not one.
    ///
    /// Requires BOTH halves: a disk noun, and an owner's name before it. A
    /// plain `chest` sitting in a room is furniture, not somebody's disk, and
    /// treating it as one would have a behavior try to loot the scenery.
    #[must_use]
    pub fn read(item: &RoomItem) -> Option<Self> {
        if !DISK_NOUNS.contains(&item.noun.as_str()) {
            return None;
        }
        let owner = owner_of(&item.text, &item.noun)?;
        Some(Self {
            id: item.id.clone(),
            noun: item.noun.clone(),
            owner,
        })
    }
}

/// `"fiery red Vasstryke disk"` -> `"Vasstryke"`, given the noun: the word
/// before it, when it is a name, `[A-Z][a-z]+`.
fn owner_of(text: &str, noun: &str) -> Option<String> {
    let before = text.strip_suffix(noun)?.strip_suffix(' ')?;
    let owner = before.rsplit(' ').next()?;
    let mut letters = owner.chars();
    let named = letters
        .next()
        .is_some_and(|first| first.is_ascii_uppercase())
        && owner.len() > 1
        && letters.all(|letter| letter.is_ascii_lowercase());
    named.then(|| owner.to_owned())
}

impl crate::state::Room {
    /// Every disk in the room, in wire order.
    pub fn disks(&self) -> impl Iterator<Item = Disk> + '_ {
        self.objects.iter().filter_map(Disk::read)
    }

    /// The disk belonging to `owner`, if it is here.
    ///
    /// Exact, not a substring: with a substring match a character called
    /// `Rye` would find `Ryeka disk` and try to loot a stranger's property.
    #[must_use]
    pub fn disk_of(&self, owner: &str) -> Option<Disk> {
        self.disks().find(|disk| disk.owner == owner)
    }
}
