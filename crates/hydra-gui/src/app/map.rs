//! The map, for the minimaps: loaded on a thread of its own the first time
//! a play window has a minimap, every area then laid out on the spare cores
//! (`hydra_map::Atlas`); and each character followed across it.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use hydra_map::{Atlas, Follower, Map, MinimapView};
use hydra_session::Snapshot;

use crate::seat::Seat;

/// The map and its areas, or why there is none.
type Ready = Result<(Arc<Map>, Arc<Atlas>), String>;

/// The Map Explorer's window, while it is open: any area, a room found,
/// and where every character stands.
impl super::App {
    pub(super) fn explorer_window(&mut self, context: &egui::Context, seats: &[Arc<Seat>]) {
        if !self.explorer.open {
            return;
        }
        let standing: Vec<crate::explorer::Standing> = seats
            .iter()
            .filter_map(|seat| {
                Some(crate::explorer::Standing {
                    session: seat.id,
                    name: seat.name.clone(),
                    room: self.mapped.room_of(seat.id)?,
                })
            })
            .collect();
        let loaded = self.mapped.loaded().cloned();
        let explorer = &mut self.explorer;
        let mut asked = Vec::new();
        let closed = self.placements.show(
            context,
            EXPLORER,
            egui::ViewportId::from_hash_of(EXPLORER),
            ([1100.0, 720.0], format!("Map — {}", super::TITLE)),
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    asked.extend(explorer.show(ui, loaded.as_ref(), &standing));
                });
            },
        );
        if closed {
            self.explorer.open = false;
        }
        for (session, ask) in asked {
            if let Some(seat) = seats.iter().find(|seat| seat.id == session) {
                self.asked(context, seats, seat, ask);
            }
        }
    }
}

/// The Explorer's window, kept where it was left.
const EXPLORER: &str = "explorer";

/// The map, once asked for, and each character's follower.
#[derive(Default)]
pub(super) struct Mapped {
    /// Set by the loading thread; `None` until the map is asked for.
    ready: Option<Arc<OnceLock<Ready>>>,
    /// Each character followed, by session.
    followers: HashMap<u32, Follower>,
}

impl std::fmt::Debug for Mapped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Mapped")
            .field("asked", &self.ready.is_some())
            .finish_non_exhaustive()
    }
}

impl Mapped {
    /// Load the map on a thread of its own, its areas' layouts kept in the
    /// data folder `data`. Once.
    fn start(&mut self, data: &Path) {
        if self.ready.is_some() {
            return;
        }
        let ready = Arc::new(OnceLock::new());
        let (filled, data): (_, PathBuf) = (Arc::clone(&ready), data.to_owned());
        let started = std::thread::Builder::new()
            .name("map".to_owned())
            .spawn(move || {
                let loaded = hydra_map::shared().clone().map(|loaded| {
                    let atlas = Atlas::start(&loaded.map, &loaded.hash, &data);
                    (loaded.map, atlas)
                });
                let _ = filled.set(loaded);
            });
        if let Err(why) = started {
            let _ = ready.set(Err(format!("the map could not be loaded: {why}")));
        }
        self.ready = Some(ready);
    }

    /// Load the map if it is not yet: the Explorer opened before any
    /// minimap asked.
    pub(super) fn wanted(&mut self, data: &Path) {
        self.start(data);
    }

    /// The map and its atlas, once loaded.
    pub(super) fn loaded(&self) -> Option<&(Arc<Map>, Arc<Atlas>)> {
        self.ready
            .as_ref()
            .and_then(|ready| ready.get())
            .and_then(|ready| ready.as_ref().ok())
    }

    /// Where `session`'s character was last found, by the map's number.
    pub(super) fn room_of(&self, session: u32) -> Option<u32> {
        self.followers.get(&session).and_then(Follower::room)
    }

    /// The ways out of the room `session`'s character was last found in that
    /// are not the compass's, as the controller's portals wheel's slices: a
    /// crossing Hydra walks itself is its `go2` there. None before the map
    /// is loaded.
    pub(super) fn portals(&self, session: u32) -> Vec<crate::pad::Slice> {
        let (Some(Some(Ok((map, _)))), Some(follower)) = (
            self.ready.as_ref().map(|ready| ready.get()),
            self.followers.get(&session),
        ) else {
            return Vec::new();
        };
        follower
            .ways_out(map)
            .into_iter()
            .map(|way| {
                let (command, hydra) = match way.command {
                    Some(command) => (command, false),
                    None => (format!("go2 {}", way.to), true),
                };
                crate::pad::Slice {
                    label: way.label,
                    command,
                    hydra,
                    ..crate::pad::Slice::default()
                }
            })
            .collect()
    }

    /// Where each of `seen` (a session, and its last snapshot) is on the
    /// map, the map loaded from `data` the first time `wanted`; nothing
    /// before.
    pub(super) fn views(
        &mut self,
        data: &Path,
        wanted: bool,
        seen: &[(u32, Option<Arc<Snapshot>>)],
    ) -> BTreeMap<u32, MinimapView> {
        if wanted {
            self.start(data);
        }
        let Some(ready) = &self.ready else {
            return BTreeMap::new();
        };
        self.followers
            .retain(|id, _| seen.iter().any(|(session, _)| session == id));
        seen.iter()
            .map(|(id, snapshot)| {
                let view = match (ready.get(), snapshot) {
                    (None, _) => MinimapView::Waiting("Loading the map.".to_owned()),
                    (Some(Err(why)), _) => MinimapView::Waiting(format!("No map: {why}.")),
                    (Some(Ok(_)), None) => {
                        MinimapView::Waiting("Where you are is not known yet.".to_owned())
                    }
                    (Some(Ok((map, atlas))), Some(snapshot)) => self
                        .followers
                        .entry(*id)
                        .or_default()
                        .view(map, atlas, &snapshot.state),
                };
                (*id, view)
            })
            .collect()
    }

    /// Room `id` of the map in words, as the story says it; `None` before
    /// the map is loaded, or when it has no such room.
    pub(super) fn described(&self, id: u32, brief: bool) -> Option<Vec<String>> {
        let (map, _) = self.ready.as_ref()?.get()?.as_ref().ok()?;
        hydra_map::described(map, id, brief)
    }
}
