//! What is in each hand: `<left>` and `<right>`.
//!
//! Blueprint: Cena's `cena-model/src/state/hands.rs`.

use hydra_protocol::frame::{Link, LinkKind};

/// The `exist` id a link names, when it names an object.
#[must_use]
pub fn object_id(link: Option<&Link>) -> Option<String> {
    match link.map(|link| &link.kind) {
        Some(LinkKind::Exist { id, .. }) => Some(id.clone()),
        _ => None,
    }
}

/// One hand. Three states: not told, told empty, holding something.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Hand {
    /// No `<left>`/`<right>` yet.
    #[default]
    Unknown,
    /// `<left>Empty</left>`.
    Empty,
    /// Something, with the `exist` id and noun when the wire gave them.
    Holding {
        /// `exist=`.
        id: Option<String>,
        /// `noun=`: what a command names it by.
        noun: Option<String>,
        /// The element's text, e.g. `plain gift`.
        name: String,
    },
}

impl Hand {
    /// Read a hand frame. `Empty` with no link is the empty hand; anything
    /// else is held, even a thing named "Empty", which would carry its id.
    #[must_use]
    pub fn read(item: &str, link: Option<&Link>) -> Self {
        if item == "Empty" && link.is_none() {
            return Self::Empty;
        }
        let (id, noun) = match link.map(|link| &link.kind) {
            Some(LinkKind::Exist { id, noun }) => (Some(id.clone()), Some(noun.clone())),
            _ => (None, None),
        };
        Self::Holding {
            id,
            noun,
            name: item.to_owned(),
        }
    }

    /// The held thing's name, when holding.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Holding { name, .. } => Some(name),
            _ => None,
        }
    }

    /// The held thing's `exist` id, when the wire gave one.
    #[must_use]
    pub fn id(&self) -> Option<&str> {
        match self {
            Self::Holding { id, .. } => id.as_deref(),
            _ => None,
        }
    }

    /// Told empty.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        matches!(self, Self::Empty)
    }

    /// Holding something.
    #[must_use]
    pub const fn is_holding(&self) -> bool {
        matches!(self, Self::Holding { .. })
    }

    /// Told at all.
    #[must_use]
    pub const fn is_known(&self) -> bool {
        !matches!(self, Self::Unknown)
    }

    /// Holding the object with this `exist` id.
    #[must_use]
    pub fn holds(&self, id: &str) -> bool {
        self.id() == Some(id)
    }

    /// The held thing's noun, when the wire gave one.
    #[must_use]
    pub fn noun(&self) -> Option<&str> {
        match self {
            Self::Holding { noun, .. } => noun.as_deref(),
            _ => None,
        }
    }
}
