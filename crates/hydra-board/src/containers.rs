//! How a character's Containers widget shows the containers the game has
//! opened: as a list of sections or as tabs, which are hidden, folded or
//! moved to the top, and the labels shown in place of their names.
//!
//! **Which container is which.** By its full name, as the worn list names it
//! (`a shaggy dark grey wolf fur satchel`): two satchels are told apart by
//! their names, and a label survives the container being replaced by
//! another of that name.
//!
//! Kept per character beside its layout, in `<game>_<name>.containers.json`.
//! Labels may also be kept for every character, in `containers.json` in the
//! layouts' folder; a character's own label is used over a shared one.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The files' version: one that reads another is not this one's.
const VERSION: u32 = 1;

/// How the containers are laid out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    /// One list, a section for each container, each folded or open.
    #[default]
    List,
    /// A tab for each container.
    Tabs,
}

/// A character's choices for its containers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Containers {
    version: u32,
    /// How they are laid out.
    #[serde(default)]
    pub layout: Layout,
    /// Whether a hidden container is shown again when the game sends it
    /// anew: looked in, or put into or taken from.
    #[serde(default = "yes")]
    pub show_on_look: bool,
    /// The containers moved to the top, by full name, in order; the rest
    /// follow in the game's order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
    /// The label shown for a container, by its full name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub labels: BTreeMap<String, String>,
    /// The containers shown folded, by full name.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub folded: BTreeSet<String>,
    /// The containers not shown, by full name.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub hidden: BTreeSet<String>,
}

impl Default for Containers {
    fn default() -> Self {
        Self {
            version: VERSION,
            layout: Layout::default(),
            show_on_look: true,
            order: Vec::new(),
            labels: BTreeMap::new(),
            folded: BTreeSet::new(),
            hidden: BTreeSet::new(),
        }
    }
}

fn yes() -> bool {
    true
}

/// A change to a character's containers, from the widget or its settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// List or tabs.
    Layout(Layout),
    /// Whether a hidden container comes back when the game sends it anew.
    ShowOnLook(bool),
    /// A container's label, by its full name; `None` for its name.
    Label(String, Option<String>),
    /// A container hidden, by its full name.
    Hide(String),
    /// A hidden container shown again, by its full name.
    Unhide(String),
    /// A container folded, or opened, by its full name.
    Fold(String, bool),
    /// A container moved one place up or down among `shown`, the full names
    /// in the order they are shown: every one shown is then in `order`.
    Move {
        /// The one moved.
        name: String,
        /// Every container shown, in the order shown.
        shown: Vec<String>,
        /// Up, else down.
        up: bool,
    },
}

impl Containers {
    /// Apply `change`; whether anything changed.
    pub fn apply(&mut self, change: Change) -> bool {
        let before = self.clone();
        match change {
            Change::Layout(layout) => self.layout = layout,
            Change::ShowOnLook(on) => self.show_on_look = on,
            Change::Label(name, label) => {
                match label
                    .map(|label| label.trim().to_owned())
                    .filter(|label| !label.is_empty())
                {
                    Some(label) => {
                        self.labels.insert(name, label);
                    }
                    None => {
                        self.labels.remove(&name);
                    }
                }
            }
            Change::Hide(name) => {
                self.hidden.insert(name);
            }
            Change::Unhide(name) => {
                self.hidden.remove(&name);
            }
            Change::Fold(name, true) => {
                self.folded.insert(name);
            }
            Change::Fold(name, false) => {
                self.folded.remove(&name);
            }
            Change::Move { name, shown, up } => self.move_one(&name, shown, up),
        }
        *self != before
    }

    /// `name` moved a place among `shown`, which becomes the order.
    fn move_one(&mut self, name: &str, mut shown: Vec<String>, up: bool) {
        let Some(at) = shown.iter().position(|each| each == name) else {
            return;
        };
        let to = if up {
            at.checked_sub(1)
        } else {
            Some(at + 1).filter(|to| *to < shown.len())
        };
        if let Some(to) = to {
            shown.swap(at, to);
        }
        self.order = shown;
    }

    /// The label for `name`: the character's own, else `shared`'s.
    #[must_use]
    pub fn label<'a>(&'a self, name: &str, shared: &'a SharedLabels) -> Option<&'a str> {
        self.labels
            .get(name)
            .or_else(|| shared.labels.get(name))
            .map(String::as_str)
    }

    /// Read from `dir`, as `character` on `instance` keeps them; the defaults
    /// when there is no file, or one of another version.
    #[must_use]
    pub fn load(dir: &Path, instance: Option<&str>, character: &str) -> Self {
        Self::read(&file(dir, instance, character)).unwrap_or_default()
    }

    /// The file at `path`, when it is there and of this version.
    #[must_use]
    pub fn read(path: &Path) -> Option<Self> {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str::<Self>(&text).ok())
            .filter(|kept| kept.version == VERSION)
    }

    /// Write to `dir`. A file already there that [`Self::load`] could not
    /// read is kept beside it as `.unread`.
    ///
    /// # Errors
    ///
    /// It could not be put into words.
    pub fn save(&self, dir: &Path, instance: Option<&str>, character: &str) -> std::io::Result<()> {
        let path = file(dir, instance, character);
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::store::whole_keeping_unread(dir, &path, text.into_bytes(), |text| {
            serde_json::from_str::<Self>(text).is_ok_and(|kept| kept.version == VERSION)
        });
        Ok(())
    }
}

/// What the whole inventory, when asked for, said of a container: its
/// weight with what is in it, what it holds, and whether it is closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Detail {
    /// The pounds inside it, when the game says.
    pub held: Option<u32>,
    /// What it holds at most.
    pub capacity: Option<hydra_protocol::Capacity>,
    /// Whether it is closed.
    pub closed: bool,
}

/// One container as the widget shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arranged<'a> {
    /// Its full name, which its choices are kept by.
    pub name: String,
    /// What it is shown as: its label, else its name, numbered when another
    /// shown before it is shown as the same (`Satchel 2`).
    pub shown: String,
    /// The container object's id: its link is to it, and what is put into
    /// it goes into it.
    pub target: String,
    /// Its noun.
    pub noun: String,
    /// What it holds, in the game's order.
    pub items: &'a [hydra_model::state::room::RoomItem],
    /// Whether it is shown folded.
    pub folded: bool,
    /// What the whole inventory said of it, when it has said.
    pub detail: Option<Detail>,
}

impl Containers {
    /// The containers the game has opened, as the widget shows them: those
    /// moved to the top first, in order, then the rest in the game's order;
    /// each labelled, folded as chosen, with what the whole inventory said
    /// of it. Hidden ones are left out; with show-on-look on, one the game
    /// has sent anew since it was first laid out hidden this session is
    /// shown, and named among those to unhide, so the widget unhides it.
    /// `who` is the character, whose hidden containers are watched apart.
    #[must_use]
    pub fn arrange<'a>(
        &self,
        who: &str,
        state: &'a hydra_model::GameState,
        shared: &SharedLabels,
    ) -> (Vec<Arranged<'a>>, Vec<String>) {
        let mut unhidden = Vec::new();
        let mut listed = Vec::new();
        for shown in hydra_ui::inventory::containers_shown(state) {
            if self.hidden.contains(&shown.name) {
                let changed = state
                    .inventory
                    .containers()
                    .find(|(id, container)| {
                        container.target.as_deref().unwrap_or(id) == shown.target
                    })
                    .map_or(0, |(_, container)| container.changed);
                let seen = first_seen_hidden(who, &shown.name, changed);
                if !(self.show_on_look && changed > seen) {
                    continue;
                }
                forget_seen(who, &shown.name);
                unhidden.push(shown.name.clone());
            }
            listed.push(shown);
        }
        let place = |name: &str| self.order.iter().position(|each| each == name);
        listed.sort_by_key(|shown| place(&shown.name).unwrap_or(usize::MAX));
        let mut counted: BTreeMap<String, usize> = BTreeMap::new();
        let arranged = listed
            .into_iter()
            .map(|shown| {
                let base = self
                    .label(&shown.name, shared)
                    .map_or_else(|| shown.name.clone(), str::to_owned);
                let count = counted.entry(base.clone()).or_insert(0);
                *count += 1;
                let label = if *count > 1 {
                    format!("{base} {count}")
                } else {
                    base
                };
                Arranged {
                    folded: self.folded.contains(&shown.name),
                    detail: detail(state, &shown.target),
                    name: shown.name,
                    shown: label,
                    target: shown.target,
                    noun: shown.noun,
                    items: shown.items,
                }
            })
            .collect();
        (arranged, unhidden)
    }
}

/// For each character and hidden container, the model's change count for it
/// when it was first laid out hidden this session: sent anew past that, it
/// was looked in. Not kept: a session's counts start again.
fn seen_hidden() -> &'static std::sync::Mutex<BTreeMap<(String, String), u64>> {
    static SEEN: std::sync::OnceLock<std::sync::Mutex<BTreeMap<(String, String), u64>>> =
        std::sync::OnceLock::new();
    SEEN.get_or_init(Default::default)
}

/// The change count `who`'s hidden container `name` was first laid out at,
/// `now` when this is the first time.
fn first_seen_hidden(who: &str, name: &str, now: u64) -> u64 {
    let mut seen = seen_hidden()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *seen.entry((who.to_owned(), name.to_owned())).or_insert(now)
}

/// `who`'s container `name` no longer watched as hidden.
fn forget_seen(who: &str, name: &str) {
    seen_hidden()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&(who.to_owned(), name.to_owned()));
}

/// What the whole inventory said of the container `target`, when it listed
/// it.
fn detail(state: &hydra_model::GameState, target: &str) -> Option<Detail> {
    let snapshot = &state.inventory_snapshot;
    let item = snapshot.get(target)?;
    Some(Detail {
        held: item.in_encum,
        capacity: item.in_capacity(),
        closed: snapshot
            .is_closed(target)
            .unwrap_or_else(|| item.is_closed()),
    })
}

/// Labels kept for every character, by a container's full name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedLabels {
    version: u32,
    /// The label shown for a container, by its full name.
    #[serde(default)]
    pub labels: BTreeMap<String, String>,
}

impl Default for SharedLabels {
    fn default() -> Self {
        Self {
            version: VERSION,
            labels: BTreeMap::new(),
        }
    }
}

impl SharedLabels {
    /// A container's label for every character, by its full name; `None`
    /// for its name. Whether it changed.
    pub fn set(&mut self, name: String, label: Option<String>) -> bool {
        match label
            .map(|label| label.trim().to_owned())
            .filter(|label| !label.is_empty())
        {
            Some(label) => self.labels.insert(name, label.clone()) != Some(label),
            None => self.labels.remove(&name).is_some(),
        }
    }

    /// Read from `dir`, the layouts' folder; none when there is no file,
    /// or one of another version.
    #[must_use]
    pub fn load(dir: &Path) -> Self {
        std::fs::read_to_string(shared_file(dir))
            .ok()
            .and_then(|text| serde_json::from_str::<Self>(&text).ok())
            .filter(|kept| kept.version == VERSION)
            .unwrap_or_default()
    }

    /// Write to `dir`, the layouts' folder. A file already there that
    /// [`Self::load`] could not read is kept beside it as `.unread`.
    ///
    /// # Errors
    ///
    /// They could not be put into words.
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::store::whole_keeping_unread(dir, &shared_file(dir), text.into_bytes(), |text| {
            serde_json::from_str::<Self>(text).is_ok_and(|kept| kept.version == VERSION)
        });
        Ok(())
    }
}

/// The file `character` on `instance` keeps its containers' choices in, in
/// `dir`, the layouts' folder: beside its layout.
#[must_use]
pub fn file(dir: &Path, instance: Option<&str>, character: &str) -> PathBuf {
    crate::kept::file(dir, instance, character).with_extension("containers.json")
}

/// The file labels for every character are kept in, in `dir`, the layouts'
/// folder.
#[must_use]
pub fn shared_file(dir: &Path) -> PathBuf {
    dir.join("containers.json")
}

#[cfg(test)]
mod tests;
