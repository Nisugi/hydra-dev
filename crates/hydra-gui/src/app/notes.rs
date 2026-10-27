//! What each character's Notes widget shows: every note, read from the
//! notes file (`hydra_session::notes`) off the window's thread
//! (`crate::disk`) when the file has changed, since `.note` writes it from
//! the command line and the widget writes it too.

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use hydra_session::notes::{self, Notes};

use crate::seat::Seat;
use crate::widget::notes::NotesView;

/// Every note, as the disk last read them.
pub(super) struct Saved;

impl Saved {
    /// What `seat`'s Notes widget shows at `now`; `None` for a character
    /// with no instance yet, who could write under no name.
    pub(super) fn view(data: &Path, seat: &Seat, now: Instant) -> Option<NotesView> {
        let instance = seat.instance.as_deref()?;
        let path = notes::notes_path(data);
        let key = format!("notes:{}", path.display());
        let dir = data.to_owned();
        let read = crate::disk::Disk::hydras().kept_at(&key, &path, (now, None), move |_| {
            Some(Arc::new(notes::load(&dir).unwrap_or_default()))
        });
        let notes: Arc<Notes> = read.map_or_else(Arc::default, |(_, notes)| notes);
        Some(NotesView {
            dir: data.to_owned(),
            instance: instance.to_owned(),
            name: seat.name.clone(),
            notes,
        })
    }
}
