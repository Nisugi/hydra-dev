//! The map, for the minimaps: loaded on a thread of its own the first time
//! a play window has a minimap, every area then laid out on the spare cores
//! (`hydra_map::Atlas`); and each character followed across it. The atlas
//! is the windows': it is closed as they close, and goes.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use hydra_map::{Atlas, Follower, Map, MinimapView, Overrides};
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
                    saved: self.saved_places(seat),
                })
            })
            .collect();
        let loaded = self.mapped.loaded().cloned();
        let overrides = self.mapped.overrides().clone();
        let explorer = &mut self.explorer;
        let mut asked = Vec::new();
        let mut edits = Vec::new();
        let closed = self.placements.show(
            context,
            EXPLORER,
            egui::ViewportId::from_hash_of(EXPLORER),
            ([1100.0, 720.0], format!("Map — {}", super::TITLE)),
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    let (asks, made) = explorer.show(ui, loaded.as_ref(), &standing, &overrides);
                    asked.extend(asks);
                    edits.extend(made);
                });
            },
        );
        if closed {
            self.explorer.open = false;
        }
        for edit in edits {
            let said = match edit {
                crate::explorer::Edit::File { rooms, area } => {
                    self.mapped.reassign(&self.data, &rooms, area.as_deref())
                }
                crate::explorer::Edit::Export => self.mapped.export(&self.data),
            };
            self.explorer.said = Some(said.unwrap_or_else(|why| why));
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

/// The Survey window's placement key.
const SURVEYOR: &str = "surveyor";

impl super::App {
    /// The Survey window, when open: the map a survey is making.
    pub(super) fn survey_window(&mut self, context: &egui::Context) {
        if !self.surveyor.open {
            return;
        }
        let data = self.data.clone();
        let surveyor = &mut self.surveyor;
        let closed = self.placements.show(
            context,
            SURVEYOR,
            egui::ViewportId::from_hash_of(SURVEYOR),
            ([900.0, 640.0], format!("Survey — {}", super::TITLE)),
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| surveyor.show(ui, &data));
            },
        );
        if closed {
            self.surveyor.open = false;
        }
    }
}

impl super::App {
    /// The places `seat`'s character saved (`.go2 save`), everyone's and
    /// its own, as its travel file last read; read again once a second at
    /// most, through the disk reader.
    fn saved_places(&self, seat: &Seat) -> Vec<(String, Vec<u32>)> {
        let Some(instance) = seat.instance.as_deref() else {
            return Vec::new();
        };
        let (dir, instance, name) = (self.data.clone(), instance.to_owned(), seat.name.clone());
        let key = format!("travel-targets:{instance}:{}", name.to_lowercase());
        let file = hydra_travel::file::travel_path(&dir);
        crate::disk::Disk::hydras()
            .kept(&key, &file, None, move |_| {
                hydra_travel::file::load(&dir, &instance, &name)
                    .ok()
                    .map(|notes| notes.targets.into_iter().collect::<Vec<_>>())
            })
            .map(|(_, kept)| kept)
            .unwrap_or_default()
    }
}

/// The map, once asked for, and each character's follower.
#[derive(Default)]
pub(super) struct Mapped {
    /// Set by the loading thread; `None` until the map is asked for.
    ready: Option<Arc<OnceLock<Ready>>>,
    /// Each character followed, by session.
    followers: HashMap<u32, Follower>,
    /// The player's corrections to the map, laid over it as it loads.
    overrides: Overrides,
    /// The corrections were read from the data folder.
    read_overrides: bool,
}

/// The atlas `ready` holds, once it does, closed: its workers stop, and it
/// goes with the last of its owners. Every area of the map laid out would
/// otherwise stay for the life of the process, held by its workers.
fn close(ready: &OnceLock<Ready>) {
    if let Some(Ok((_, atlas))) = ready.get() {
        atlas.close();
    }
}

/// The windows close, and their map's atlas with them.
impl Drop for Mapped {
    fn drop(&mut self) {
        if let Some(ready) = &self.ready {
            close(ready);
        }
    }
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
        if !self.read_overrides {
            self.overrides = Overrides::load(data);
            self.read_overrides = true;
        }
        let ready = Arc::new(OnceLock::new());
        let (filled, data): (_, PathBuf) = (Arc::clone(&ready), data.to_owned());
        let overrides = self.overrides.clone();
        let started = std::thread::Builder::new()
            .name("map".to_owned())
            .spawn(move || {
                let loaded = hydra_mem::part(hydra_mem::Part::Map, || {
                    hydra_map::shared().clone().map(|loaded| {
                        // The corrections laid over the map before it is laid
                        // out; the atlas's cache is keyed by each area's rooms.
                        let map = Arc::new(overrides.applied(&loaded.map));
                        let atlas = Atlas::start(&map, &loaded.hash, &data);
                        (map, atlas)
                    })
                });
                let _ = filled.set(loaded);
                // The windows closed while it loaded: nothing will draw from
                // it, and nothing else would close it.
                if Arc::strong_count(&filled) == 1 {
                    close(&filled);
                }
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

    /// The player's corrections, as applied.
    pub(super) fn overrides(&self) -> &Overrides {
        &self.overrides
    }

    /// `rooms` filed in `area`, or back where the map files them (`None`):
    /// kept in the data folder, and the map loaded again with the
    /// corrections laid over it. What was done, or why not.
    pub(super) fn reassign(
        &mut self,
        data: &Path,
        rooms: &[u32],
        area: Option<&str>,
    ) -> Result<String, String> {
        for room in rooms {
            match area {
                Some(area) => {
                    self.overrides.areas.insert(*room, area.to_owned());
                }
                None => {
                    self.overrides.areas.remove(room);
                }
            }
        }
        self.overrides.save(data)?;
        if let Some(ready) = self.ready.take() {
            close(&ready);
        }
        self.start(data);
        Ok(match area {
            Some(area) => format!(
                "{} room{} filed in {}; the map is laid out again.",
                rooms.len(),
                if rooms.len() == 1 { "" } else { "s" },
                area.replace('-', " ")
            ),
            None => format!(
                "{} room{} filed as the map has {}; the map is laid out again.",
                rooms.len(),
                if rooms.len() == 1 { "" } else { "s" },
                if rooms.len() == 1 { "it" } else { "them" }
            ),
        })
    }

    /// The corrections written for the mapper. Where.
    pub(super) fn export(&self, data: &Path) -> Result<String, String> {
        let (map, _) = self
            .loaded()
            .ok_or_else(|| "The map is not loaded.".to_owned())?;
        self.overrides
            .export(map, data)
            .map(|path| format!("Written to {}.", path.display()))
    }

    /// The map and its atlas, once loaded.
    /// Whether the map is still being loaded or laid out: a view waiting on
    /// it may be drawn soon with no event to say so.
    pub(super) fn busy(&self) -> bool {
        let Some(ready) = &self.ready else {
            return false;
        };
        match ready.get() {
            None => true,
            Some(Ok((_, atlas))) => {
                let (done, all) = atlas.progress();
                done < all
            }
            Some(Err(_)) => false,
        }
    }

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
