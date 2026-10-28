//! Containers and what is in them.
//!
//! ```text
//! <container id='stow' title="My Cloak" target='#64863904' location='right'/>
//! <clearContainer id="stow"/>
//! <inv id='stow'>In the <a exist="64863904" noun="cloak">cloak</a>:</inv>
//! <inv id='stow'> a <a exist="64863935" noun="card">pass card</a></inv>
//! ```
//!
//! `<container>` declares, `<clearContainer>` empties, `<deleteContainer>`
//! removes, and each `<inv>` is one line. An item is a line's link that is
//! not the container itself: the header names the container, and ` nothing`
//! has no link at all. Container ids are kept verbatim: mostly `exist` ids,
//! with `stow` the named exception.

use std::collections::BTreeMap;

use hydra_protocol::frame::LinkKind;
use hydra_protocol::runs::Runs;

use super::room::RoomItem;

/// One container and its contents.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Container {
    /// `<container title=>`, e.g. `My Cloak`. `None` until declared: lines
    /// come for containers not declared this session.
    pub title: Option<String>,
    /// `target=`, less its `#`: the container object's `exist` id. Usually the
    /// container's own id, but `stow`'s is a number, and without it `stow`
    /// would list itself as its own contents.
    pub target: Option<String>,
    /// What is in it, in the game's order.
    pub items: Vec<RoomItem>,
    /// When the game last sent it: declared, emptied or a line added, as
    /// [`Inventory::changes`] counted then. A look in it, or a get or put,
    /// changes it.
    pub changed: u64,
}

/// Every container the session has been told of, by id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inventory {
    containers: BTreeMap<String, Container>,
    /// Every change to any container, counted this session.
    changes: u64,
}

impl Inventory {
    /// One container, if the session has been told of it.
    #[must_use]
    pub fn container(&self, id: &str) -> Option<&Container> {
        self.containers.get(id)
    }

    /// Whether anything is known at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.containers.is_empty()
    }

    /// Every change the game has sent to any container this session, counted:
    /// a container's [`Container::changed`] is this as it was then.
    #[must_use]
    pub fn changes(&self) -> u64 {
        self.changes
    }

    /// The container `id`, made if new, marked changed now.
    fn touch(&mut self, id: &str) -> &mut Container {
        self.changes += 1;
        let entry = self.containers.entry(id.to_owned()).or_default();
        entry.changed = self.changes;
        entry
    }

    /// Every container, in id order.
    pub fn containers(&self) -> impl Iterator<Item = (&str, &Container)> {
        self.containers.iter().map(|(id, c)| (id.as_str(), c))
    }

    /// `<container>`: declare it, keeping what is in it. The wire follows a
    /// declaration with `<clearContainer>` when it means to refill.
    fn declare(&mut self, id: &str, title: Option<&str>, target: Option<&str>) {
        let entry = self.touch(id);
        if let Some(title) = title {
            entry.title = Some(title.to_owned());
        }
        if let Some(target) = target {
            entry.target = Some(target.trim_start_matches('#').to_owned());
        }
    }

    /// `<inv>`: one line of a container's listing.
    fn add_line(&mut self, id: &str, body: &Runs) {
        let entry = self.touch(id);
        for (index, run) in body.runs.iter().enumerate() {
            let Some(link) = run.link.as_ref() else {
                continue;
            };
            let LinkKind::Exist { id: exist, noun } = &link.kind else {
                continue;
            };
            // The header names the container; a container is not in itself.
            if exist == id || entry.target.as_deref() == Some(exist.as_str()) {
                continue;
            }
            entry.items.push(RoomItem {
                id: exist.clone(),
                noun: noun.clone(),
                text: link.text.clone(),
                before: prose(body, index.checked_sub(1)),
                after: prose(body, Some(index + 1)),
                // Things in a container, not people: no status.
                status: None,
            });
        }
    }
}

/// A neighbouring run's text, trimmed, when it is prose and not blank.
fn prose(body: &Runs, index: Option<usize>) -> Option<String> {
    let run = body.runs.get(index?)?;
    if run.link.is_some() {
        return None;
    }
    let trimmed = run.text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

impl super::GameState {
    /// The four container frames: one feed.
    pub(super) fn apply_container(&mut self, frame: &hydra_protocol::Frame) {
        use hydra_protocol::Frame;
        match frame {
            Frame::Container {
                id, title, target, ..
            } => {
                self.inventory
                    .declare(id, title.as_deref(), target.as_deref());
                self.loot.container_declared(id, title.as_deref());
            }
            // Emptied, still declared: a window that lost its title while
            // the wire refills it would flicker.
            Frame::ClearContainer { id } => {
                if self.inventory.containers.contains_key(id) {
                    self.inventory.touch(id).items.clear();
                }
            }
            Frame::DeleteContainer { id } => {
                self.inventory.containers.remove(id);
            }
            Frame::ContainerItem {
                container_id,
                content,
            } => self.inventory.add_line(container_id, content),
            _ => {}
        }
    }
}
