//! What each character's Travel widget shows: the names `.go2 save` keeps,
//! read from the travel file (`hydra_travel::file`) off the window's thread
//! (`crate::disk`) when the file has changed, since `.go2 save` writes it
//! from the command line; and the way travel shows
//! (`hydra_map::shown_route`).

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use hydra_travel::file::{self, Targets};

use crate::seat::Seat;
use crate::widget::travel::TravelView;

/// Each character's saved places, as the disk last read them.
pub(super) struct Saved;

impl Saved {
    /// What `seat`'s Travel widget shows at `now`; `None` for a character
    /// with no instance yet, whose file entry has no name.
    pub(super) fn view(data: &Path, seat: &Seat, now: Instant) -> Option<TravelView> {
        let instance = seat.instance.as_deref()?;
        let path = file::travel_path(data);
        let key = format!("travel:{}:{}:{}", seat.game, seat.name, path.display());
        let (dir, instance, name) = (data.to_owned(), instance.to_owned(), seat.name.clone());
        let read = crate::disk::Disk::hydras().kept_at(&key, &path, (now, None), move |_| {
            Some(Arc::new(
                file::load(&dir, &instance, &name)
                    .map(|notes| notes.targets)
                    .unwrap_or_default(),
            ))
        });
        let places: Arc<Targets> = read.map_or_else(Arc::default, |(_, places)| places);
        Some(TravelView {
            places,
            route: hydra_map::shown_route(&format!("{}:{}", seat.game, seat.name)),
        })
    }
}
