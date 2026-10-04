//! What each character's Travel widget shows: the names `.go2 save` keeps,
//! read from the travel file (`hydra_travel::file`) again every few seconds
//! while a window has one, since `.go2 save` writes it from the command
//! line; and the way travel shows (`hydra_map::shown_route`).

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use hydra_travel::file::{self, Targets};

use crate::seat::Seat;
use crate::widget::travel::TravelView;

/// How long a read of the travel file serves before it is read again.
const READ_EVERY: Duration = Duration::from_secs(2);

/// Each character's saved places as last read, by seat, and when.
#[derive(Default)]
pub(super) struct Saved {
    read: HashMap<u32, (Instant, Arc<Targets>)>,
}

impl Saved {
    /// What `seat`'s Travel widget shows at `now`; `None` for a character
    /// with no instance yet, whose file entry has no name.
    pub(super) fn view(&mut self, data: &Path, seat: &Seat, now: Instant) -> Option<TravelView> {
        let instance = seat.instance.as_deref()?;
        let kept = self
            .read
            .get(&seat.id)
            .filter(|(at, _)| now.duration_since(*at) < READ_EVERY)
            .map(|(_, places)| Arc::clone(places));
        let places = kept.unwrap_or_else(|| {
            let places = Arc::new(
                file::load(data, instance, &seat.name)
                    .map(|notes| notes.targets)
                    .unwrap_or_default(),
            );
            self.read.insert(seat.id, (now, Arc::clone(&places)));
            places
        });
        Some(TravelView {
            places,
            route: hydra_map::shown_route(&format!("{}:{}", seat.game, seat.name)),
        })
    }
}
