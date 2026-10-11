//! The map laid out, held for whatever draws it: loaded on a thread of its
//! own the first time it is asked for, the player's corrections laid over
//! it, every area then laid out on the spare cores ([`Atlas`]).
//!
//! One for the process: the windows and every terminal draw from the same
//! ([`laid`]), and its atlas is closed when the last of them lets it go --
//! every area of the map laid out would otherwise stay for the life of the
//! process, held by its workers. The corrections changed, the map is laid
//! out again ([`laid_again`]) for everyone who asks after.

use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};

use hydra_model::GameState;

use crate::{Atlas, Follower, Map, MinimapView, Overrides};

/// The map and its areas, or why there is none.
pub type Ready = Result<(Arc<Map>, Arc<Atlas>), String>;

/// The map being laid out, or laid out, with the corrections laid over it.
pub struct Laid {
    /// Set by the loading thread.
    ready: OnceLock<Ready>,
    /// The player's corrections, laid over the map before it is laid out:
    /// the atlas's cache is keyed by each area's rooms.
    overrides: Overrides,
}

impl std::fmt::Debug for Laid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Laid")
            .field("loaded", &self.ready.get().map(Result::is_ok))
            .finish_non_exhaustive()
    }
}

/// The last holder lets go, and the atlas's workers stop with it.
impl Drop for Laid {
    fn drop(&mut self) {
        if let Some(Ok((_, atlas))) = self.ready.get() {
            atlas.close();
        }
    }
}

impl Laid {
    /// The map and its atlas, or why there is none; `None` while it loads.
    #[must_use]
    pub fn ready(&self) -> Option<&Ready> {
        self.ready.get()
    }

    /// The map and its atlas, once loaded.
    #[must_use]
    pub fn loaded(&self) -> Option<&(Arc<Map>, Arc<Atlas>)> {
        self.ready.get().and_then(|ready| ready.as_ref().ok())
    }

    /// The player's corrections, as laid over the map.
    #[must_use]
    pub fn overrides(&self) -> &Overrides {
        &self.overrides
    }

    /// What a minimap shows of the character in `state`, followed by
    /// `follower`: where it is, once the map is loaded and the game has
    /// said; else what it waits for.
    #[must_use]
    pub fn view(&self, follower: &mut Follower, state: Option<&GameState>) -> MinimapView {
        match (self.ready.get(), state) {
            (None, _) => MinimapView::Waiting("Loading the map.".to_owned()),
            (Some(Err(why)), _) => MinimapView::Waiting(format!("No map: {why}.")),
            (Some(Ok(_)), None) => {
                MinimapView::Waiting("Where you are is not known yet.".to_owned())
            }
            (Some(Ok((map, atlas))), Some(state)) => follower.view(map, atlas, state),
        }
    }
}

/// The map laid out for the process, while anyone holds it.
static HELD: Mutex<Weak<Laid>> = Mutex::new(Weak::new());

/// The one held, else the one `start` makes, held from now on.
fn held_or(start: impl FnOnce() -> Arc<Laid>) -> Arc<Laid> {
    let mut held = HELD.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(laid) = held.upgrade() {
        return laid;
    }
    let laid = start();
    *held = Arc::downgrade(&laid);
    laid
}

/// The map laid out, its areas' layouts kept in the data folder `data`:
/// the one held, else one started now with the corrections `data` keeps.
/// Drawn from while held; let go, it goes with its last holder.
#[must_use]
pub fn laid(data: &Path) -> Arc<Laid> {
    held_or(|| start(data, Overrides::load(data)))
}

/// The map laid out again with `overrides`, kept in `data` first, and held
/// for everyone who asks after; the one held before goes as its holders
/// let it go.
///
/// # Errors
///
/// The corrections could not be kept: nothing is laid out again.
pub fn laid_again(data: &Path, overrides: Overrides) -> Result<Arc<Laid>, String> {
    overrides.save(data)?;
    let laid = start(data, overrides);
    *HELD.lock().unwrap_or_else(PoisonError::into_inner) = Arc::downgrade(&laid);
    Ok(laid)
}

/// The map loaded on a thread of its own with `overrides` laid over it,
/// then laid out, its layouts kept in `data`.
fn start(data: &Path, overrides: Overrides) -> Arc<Laid> {
    let laid = Arc::new(Laid {
        ready: OnceLock::new(),
        overrides,
    });
    let (filled, data) = (Arc::clone(&laid), data.to_owned());
    let started = std::thread::Builder::new()
        .name("map".to_owned())
        .spawn(move || {
            let loaded = hydra_mem::part(hydra_mem::Part::Map, || {
                crate::shared().clone().map(|loaded| {
                    let map = Arc::new(filled.overrides.applied(&loaded.map));
                    let atlas = Atlas::start(&map, &loaded.hash, &data);
                    (map, atlas)
                })
            });
            let _ = filled.ready.set(loaded);
            // Let go here: when everyone else let go while it loaded,
            // nothing will draw from it, and its atlas closes now.
            drop(filled);
        });
    if let Err(why) = started {
        let _ = laid
            .ready
            .set(Err(format!("the map could not be loaded: {why}")));
    }
    laid
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A map that failed to load, made at once, for the holding alone.
    fn failed() -> Arc<Laid> {
        let laid = Arc::new(Laid {
            ready: OnceLock::new(),
            overrides: Overrides::default(),
        });
        let _ = laid.ready.set(Err("none in a test".to_owned()));
        laid
    }

    /// Everyone who asks while it is held shares the one; let go by all,
    /// the next to ask starts another. What waits says why.
    #[test]
    fn one_map_is_held_for_everyone_while_anyone_holds_it() {
        let first = held_or(failed);
        let again = held_or(|| panic!("held: not started again"));
        assert!(Arc::ptr_eq(&first, &again));
        assert!(matches!(
            first.view(&mut Follower::default(), None),
            MinimapView::Waiting(why) if why == "No map: none in a test."
        ));
        assert!(first.loaded().is_none());
        drop((first, again));
        let mut started = false;
        let _next = held_or(|| {
            started = true;
            failed()
        });
        assert!(started, "let go by all, another is started");
    }
}
