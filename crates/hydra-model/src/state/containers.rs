//! Which container holds what, and which weapon comes to hand.
//!
//! Two lists the game keeps for you, taught by `stow list` and `ready list`
//! and by the one-line confirmations that follow a `stow set` or `ready`.
//!
//! # Patterns match the prose, not the markup
//!
//! Each line names its container or item as a link. [`ChunkLine::links`]
//! yields [`LinkKind::Exist`] typed, so a pattern here only has to say
//! **which slot** a line is about; nothing re-tokenizes `<a exist= noun=>`.
//!
//! # One store-mode, two spellings
//!
//! The two messages that teach the store-mode disagree about its wording:
//!
//! | Taught by | "wear it if you can" is spelled |
//! |---|---|
//! | `ready list` | `worn if possible, stowed otherwise` |
//! | `store set` | `worn if possible and stowed if not` |
//!
//! Same state, two spellings. Kept as a raw string, a consumer comparing it
//! would get a different answer depending on which message happened to teach
//! it last. The sheath spelling splits the same way -- `put in secondary
//! sheath` against `stored in your secondary sheath`. [`StoreMode`] reads
//! both and stores one value, so the question "will this be worn?" has one
//! answer.
//!
//! # What is deliberately NOT here
//!
//! Re-checking every held id against the inventory, and clearing the
//! `checked` flag if one has gone, is a *cache-coherence* check, and it
//! belongs to whoever owns inventory -- not to a record of what the game
//! said. `Containers`'s `checked` flag reports whether the list was ever
//! taught; a consumer that needs "and the items still exist" asks inventory,
//! which is the layer that knows.

use hydra_protocol::frame::LinkKind;

use crate::state::lines::ChunkLine;

/// An item the game named, held by the id a command targets it with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemRef {
    /// `exist=`, verbatim. The identity.
    pub id: String,
    /// `noun=`. What a command targets it by.
    pub noun: String,
    /// The link's display text, e.g. `"leather backpack"`.
    pub text: String,
}

impl ItemRef {
    /// Read the first game object named on a line, if there is one.
    ///
    /// [`ChunkLine::objects`], not `links`: in `ready list` the item's own
    /// text is clickable and clicking it sends `store WEAPON clear`, so the
    /// markup states both what the text NAMES and what a click SENDS. `links`
    /// gives the command; `objects` gives the thing. Asking for links here
    /// would report no item at all.
    fn first_on(line: &ChunkLine) -> Option<Self> {
        line.objects().find_map(|link| match &link.kind {
            LinkKind::Exist { id, noun } => Some(Self {
                id: id.clone(),
                noun: noun.clone(),
                text: link.text.clone(),
            }),
            _ => None,
        })
    }
}

/// A stow category: which container a kind of loot goes into.
///
/// All of the game's categories. A new
/// category added by the game is a compile error at [`StowSlot::parse`]'s
/// match rather than a silent miss.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StowSlot {
    /// `box`: boxes.
    Box,
    /// `gem`: gems.
    Gem,
    /// `herb`: herbs.
    Herb,
    /// `skin`: skins.
    Skin,
    /// `wand`: wands.
    Wand,
    /// `scroll`: scrolls.
    Scroll,
    /// `potion`: potions.
    Potion,
    /// `trinket`: trinkets.
    Trinket,
    /// `reagent`: reagents.
    Reagent,
    /// `lockpick`: lockpicks.
    Lockpick,
    /// `treasure`: treasure.
    Treasure,
    /// `forageable`: foraged items.
    Forageable,
    /// `collectible`: collectibles.
    Collectible,
    /// Where anything uncategorised goes -- and where the bank's notes go
    /// when nothing better is set.
    Default,
}

impl StowSlot {
    /// Every slot, in the game's order.
    pub const ALL: [Self; 14] = [
        Self::Box,
        Self::Gem,
        Self::Herb,
        Self::Skin,
        Self::Wand,
        Self::Scroll,
        Self::Potion,
        Self::Trinket,
        Self::Reagent,
        Self::Lockpick,
        Self::Treasure,
        Self::Forageable,
        Self::Collectible,
        Self::Default,
    ];

    /// The wire's word for this slot, lowercase.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Box => "box",
            Self::Gem => "gem",
            Self::Herb => "herb",
            Self::Skin => "skin",
            Self::Wand => "wand",
            Self::Scroll => "scroll",
            Self::Potion => "potion",
            Self::Trinket => "trinket",
            Self::Reagent => "reagent",
            Self::Lockpick => "lockpick",
            Self::Treasure => "treasure",
            Self::Forageable => "forageable",
            Self::Collectible => "collectible",
            Self::Default => "default",
        }
    }

    /// Read a slot from the wire's word.
    ///
    /// **Case-insensitive**, because the game shouts it in one message and
    /// whispers it in the other: `stow list` prints `(box)` and the
    /// confirmation prints `your STOW BOX container`. Folding case here
    /// rather than at each call site keeps the knowledge in the type.
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|slot| slot.as_str().eq_ignore_ascii_case(word))
    }
}

/// A ready slot: which item comes to hand for a job.
///
/// All nine of the game's slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ReadySlot {
    /// `shield`. Has a store-mode.
    Shield,
    /// `weapon`. Has a store-mode.
    Weapon,
    /// `secondary weapon`. Has a store-mode.
    SecondaryWeapon,
    /// `ranged weapon`. Has a store-mode.
    RangedWeapon,
    /// `ammo bundle`. Has a store-mode.
    AmmoBundle,
    /// `ammo2 bundle`: a second ammo bundle. No store-mode.
    Ammo2Bundle,
    /// `sheath`: a place items are stored into. No store-mode.
    Sheath,
    /// `secondary sheath`: a place items are stored into. No store-mode.
    SecondarySheath,
    /// `wand`. Has a store-mode.
    Wand,
}

impl ReadySlot {
    /// Every slot, in the game's order.
    pub const ALL: [Self; 9] = [
        Self::Shield,
        Self::Weapon,
        Self::SecondaryWeapon,
        Self::RangedWeapon,
        Self::AmmoBundle,
        Self::Ammo2Bundle,
        Self::Sheath,
        Self::SecondarySheath,
        Self::Wand,
    ];

    /// The wire's phrase for this slot, as `ready list` labels its rows.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Shield => "shield",
            Self::Weapon => "weapon",
            Self::SecondaryWeapon => "secondary weapon",
            Self::RangedWeapon => "ranged weapon",
            Self::AmmoBundle => "ammo bundle",
            Self::Ammo2Bundle => "ammo2 bundle",
            Self::Sheath => "sheath",
            Self::SecondarySheath => "secondary sheath",
            Self::Wand => "wand",
        }
    }

    /// Read a slot from the wire's phrase.
    ///
    /// A table rather than a string rewrite (downcasing and turning spaces
    /// into underscores, `"ammo bundle"` into `ammo_bundle`), so a phrase the
    /// game adds later returns `None` instead of inventing a key nothing
    /// reads.
    #[must_use]
    pub fn parse(phrase: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|slot| slot.as_str().eq_ignore_ascii_case(phrase))
    }

    /// Whether this slot has a store-mode.
    ///
    /// Six of the nine have one: the two
    /// sheaths and the second ammo bundle are *where things go*, so asking
    /// where to store them is not a question the game offers.
    #[must_use]
    pub fn has_store_mode(self) -> bool {
        matches!(
            self,
            Self::Shield
                | Self::Weapon
                | Self::SecondaryWeapon
                | Self::RangedWeapon
                | Self::AmmoBundle
                | Self::Wand
        )
    }
}

/// Where an item goes when you store it.
///
/// **Three states, two vocabularies.** See the module doc: `ready list` and
/// `store set` word the same fact differently. This type reads both
/// spellings into one value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StoreMode {
    /// Worn if it can be, stowed if not.
    WornIfPossible,
    /// Stowed, into the stow container for its kind.
    Stowed,
    /// Into the sheath.
    Sheath,
    /// Into the secondary sheath.
    SecondarySheath,
}

impl StoreMode {
    /// Read either vocabulary.
    ///
    /// The secondary spellings are tested **before** their primaries, because
    /// `"stored in your secondary sheath"` contains `"sheath"` and would
    /// otherwise answer [`Self::Sheath`].
    #[must_use]
    pub fn parse(phrase: &str) -> Option<Self> {
        let phrase = phrase.trim();
        if phrase.starts_with("worn if possible") {
            return Some(Self::WornIfPossible);
        }
        if phrase == "stowed" {
            return Some(Self::Stowed);
        }
        if phrase.ends_with("secondary sheath") {
            return Some(Self::SecondarySheath);
        }
        if phrase.ends_with("sheath") {
            return Some(Self::Sheath);
        }
        None
    }
}

/// What one line said about the two lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContainerEvent {
    /// `You have the following containers set as stow targets:` -- the list
    /// is about to be restated, so forget what is held.
    StowListBegins,
    /// One row of `stow list`, or a `stow set` confirmation.
    StowSet {
        /// Which category.
        slot: StowSlot,
        /// The container it goes in.
        item: ItemRef,
    },
    /// `Your current settings are:` -- `ready list` is about to restate.
    ReadyListBegins,
    /// One row of `ready list`, or a `ready` confirmation.
    ReadySet {
        /// Which slot.
        slot: ReadySlot,
        /// The item, or `None` where the row said `none`.
        item: Option<ItemRef>,
        /// The store-mode, where the row carried one.
        store: Option<StoreMode>,
    },
    /// `Cleared your default <slot>.`
    ReadyCleared(ReadySlot),
    /// `When storing your <slot>, it will be <mode>.`
    StoreModeSet {
        /// Which slot.
        slot: ReadySlot,
        /// Where it will go.
        store: StoreMode,
    },
    /// The closing line of `ready list`, which is how we know it was whole.
    ReadyListEnds,
}

/// Read a line as a container event, or `None` if it is not one.
#[must_use]
pub fn classify(line: &ChunkLine) -> Option<ContainerEvent> {
    classify_text(line, &line.text())
}

/// [`classify`], given the line's text already rendered (the chunk renders
/// each line once and shares it).
#[allow(clippy::too_many_lines)]
pub(crate) fn classify_text(line: &ChunkLine, text: &str) -> Option<ContainerEvent> {
    let trimmed = text.trim();

    if trimmed == "You have the following containers set as stow targets:" {
        return Some(ContainerEvent::StowListBegins);
    }
    if trimmed == "Your current settings are:" {
        return Some(ContainerEvent::ReadyListBegins);
    }
    if trimmed.starts_with("To change your default item for a category") {
        return Some(ContainerEvent::ReadyListEnds);
    }

    // `Cleared your default shield.` -- no link, so it is checked before the
    // arms that need one.
    if let Some(rest) = trimmed.strip_prefix("Cleared your default ") {
        let slot = ReadySlot::parse(rest.trim_end_matches('.'))?;
        return Some(ContainerEvent::ReadyCleared(slot));
    }

    // `When storing your weapon, it will be stowed.`
    if let Some(rest) = trimmed.strip_prefix("When storing your ") {
        let (slot, mode) = rest.split_once(", it will be ")?;
        return Some(ContainerEvent::StoreModeSet {
            slot: ReadySlot::parse(slot)?,
            store: StoreMode::parse(mode.trim_end_matches('.'))?,
        });
    }

    // **The two list rows are INDENTED, and that is required.** Both
    // listings open each row with two spaces, their own layout. Matching the
    // trimmed text would let any main-window line ending `(gem)` with a link
    // on it teach a stow container, and any line shaped `shield: ...` teach a
    // ready slot. Indentation is what separates the listing from prose that
    // happens to look like a row.
    let indented = text.starts_with("  ");

    // A `stow list` row: `  <a ...>my backpack</a> (gem)`. The category is
    // the parenthesised word at the end, and the container is the link.
    if indented && let Some(slot) = trailing_parenthetical(trimmed).and_then(StowSlot::parse) {
        return Some(ContainerEvent::StowSet {
            slot,
            item: ItemRef::first_on(line)?,
        });
    }

    // `Set "<a ...>a pouch</a>" to be your STOW GEM container.` and the
    // `default` spelling. Both begin `Set "`, so both require it here.
    if trimmed.contains("Set \"")
        && trimmed.contains("\" to be your ")
        && trimmed.ends_with(" STOW container.")
    {
        let slot = trimmed
            .rsplit_once("\" to be your ")
            .map(|(_, tail)| tail.trim_end_matches(" STOW container."))
            .and_then(StowSlot::parse)?;
        return Some(ContainerEvent::StowSet {
            slot,
            item: ItemRef::first_on(line)?,
        });
    }
    if trimmed.starts_with("Set \"")
        && let Some((_, tail)) = trimmed.rsplit_once("\" to be your STOW ")
    {
        let slot = StowSlot::parse(tail.trim_end_matches(" container."))?;
        return Some(ContainerEvent::StowSet {
            slot,
            item: ItemRef::first_on(line)?,
        });
    }

    // `Setting <a ...>a sword</a> to be your default weapon.`
    //
    // The link is required, so a line with none is not this event -- `?`, not
    // an `Option` that would clear.
    if trimmed.starts_with("Setting ")
        && let Some((_, tail)) = trimmed.rsplit_once(" to be your default ")
    {
        return Some(ContainerEvent::ReadySet {
            slot: ReadySlot::parse(tail.trim_end_matches('.'))?,
            item: Some(ItemRef::first_on(line)?),
            store: None,
        });
    }

    // A `ready list` row: `  weapon: (<a ...>a sword</a>) (stowed)`, or with
    // `none` where nothing is set, or with no store-mode at all for the
    // sheaths and the second ammo bundle.
    //
    // Indented, and carrying the row's own `<d cmd='store ...'>` or
    // `<d cmd='ready ...'>` link around the item or the `none`: that command
    // is what makes the row a row of THIS listing.
    if !indented || !has_slot_command(line) {
        return None;
    }
    let (label, rest) = trimmed.split_once(": ")?;
    let slot = ReadySlot::parse(label)?;
    let store = trailing_parenthetical(rest).and_then(StoreMode::parse);
    Some(ContainerEvent::ReadySet {
        slot,
        item: ItemRef::first_on(line),
        store,
    })
}

/// Whether the line carries a `ready list` row's slot command:
/// `<d cmd='store WEAPON clear'>`, `<d cmd='ready SHIELD'>`. The store-mode
/// link, `<d cmd='store set'>`, is on every row too and is not this.
fn has_slot_command(line: &ChunkLine) -> bool {
    line.links().any(|link| match &link.kind {
        LinkKind::Direct { cmd } => {
            (cmd.starts_with("store ") || cmd.starts_with("ready ")) && cmd != "store set"
        }
        _ => false,
    })
}

/// The contents of a trailing `(...)`, if the line ends in one.
fn trailing_parenthetical(text: &str) -> Option<&str> {
    let inner = text.strip_suffix(')')?;
    let (_, last) = inner.rsplit_once('(')?;
    Some(last)
}

/// The two lists the game keeps: stow targets and ready items.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Containers {
    stow: Vec<(StowSlot, ItemRef)>,
    ready: Vec<(ReadySlot, ItemRef)>,
    store: Vec<(ReadySlot, StoreMode)>,
    stow_checked: bool,
    ready_checked: bool,
}

impl Containers {
    /// A new connection: every id in both lists is dead (every item id
    /// changes at a login), so both are emptied and unchecked, to be asked
    /// again. The store modes are settings and are kept (`reconnect.rs`).
    pub(super) fn lapse(&mut self) {
        self.stow.clear();
        self.ready.clear();
        self.stow_checked = false;
        self.ready_checked = false;
    }

    /// Apply one event. Returns whether anything changed.
    pub fn apply(&mut self, event: &ContainerEvent) -> bool {
        let before = self.clone();
        match event {
            // A restated list replaces the old one: a slot the game no
            // longer lists has been cleared, and keeping it would report a
            // container that is not a target any more.
            ContainerEvent::StowListBegins => {
                self.stow.clear();
                self.stow_checked = true;
            }
            ContainerEvent::ReadyListBegins => {
                self.ready.clear();
                self.store.clear();
                self.ready_checked = false;
            }
            // `checked` is set by the listing's closing line, not its start:
            // a list cut off by a disconnect is not a list you have read.
            ContainerEvent::ReadyListEnds => self.ready_checked = true,
            ContainerEvent::StowSet { slot, item } => set(&mut self.stow, *slot, item.clone()),
            ContainerEvent::ReadySet { slot, item, store } => {
                // **A row with no item leaves the slot as it was**: it writes
                // only when the row named something. A `none` row inside a
                // listing finds the slot already emptied by the opener, so
                // nothing is lost; outside one, it is not evidence enough to
                // throw away an item a confirmation taught.
                if let Some(item) = item {
                    set(&mut self.ready, *slot, item.clone());
                }
                if let Some(store) = store {
                    set(&mut self.store, *slot, *store);
                }
            }
            // **Clearing an item clears its store-mode too.** Leaving the
            // mode behind would have a slot with no item still report where
            // that item would be stored -- an answer about nothing.
            ContainerEvent::ReadyCleared(slot) => {
                self.ready.retain(|(held, _)| held != slot);
                self.store.retain(|(held, _)| held != slot);
            }
            ContainerEvent::StoreModeSet { slot, store } => set(&mut self.store, *slot, *store),
        }
        before != *self
    }

    /// The container a kind of loot stows into, if the game has said.
    #[must_use]
    pub fn stow(&self, slot: StowSlot) -> Option<&ItemRef> {
        find(&self.stow, slot)
    }

    /// The item readied for a slot, if the game has said.
    #[must_use]
    pub fn ready(&self, slot: ReadySlot) -> Option<&ItemRef> {
        find(&self.ready, slot)
    }

    /// Where a slot's item goes when stored, if the game has said.
    #[must_use]
    pub fn store_mode(&self, slot: ReadySlot) -> Option<StoreMode> {
        find(&self.store, slot).copied()
    }

    /// Whether a whole `stow list` has been read.
    ///
    /// **Not "and the containers still exist"** -- see the module doc on
    /// `valid?`. This says the game stated the list; whether those ids are
    /// still in inventory is inventory's question.
    #[must_use]
    pub fn stow_checked(&self) -> bool {
        self.stow_checked
    }

    /// Whether a whole `ready list` has been read, closing line included.
    #[must_use]
    pub fn ready_checked(&self) -> bool {
        self.ready_checked
    }

    /// Forget everything.
    ///
    /// Both lists are per-character settings the game holds, so a reconnect
    /// does **not** clear them -- they are re-taught by the sync, not
    /// invalidated by the disconnect.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// Set a key in an association list, replacing any value already held.
fn set<K: PartialEq, V>(list: &mut Vec<(K, V)>, key: K, value: V) {
    match list.iter_mut().find(|(held, _)| *held == key) {
        Some(slot) => slot.1 = value,
        None => list.push((key, value)),
    }
}

/// Look a key up in an association list.
fn find<K: PartialEq + Copy, V>(list: &[(K, V)], key: K) -> Option<&V> {
    list.iter()
        .find(|(held, _)| *held == key)
        .map(|(_, value)| value)
}
