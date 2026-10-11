//! The keys, as the windows have them: Hydra's defaults, every character's
//! keybinds file over them, and a character's own file over that, in the
//! macro set it has chosen (`hydra_board::keys`). A key pressed on a
//! character's screen does what its binding says before anything else sees
//! it; one bound to nothing types, or moves the line, as keys do.
//!
//! The files are read again when they change, looked at no oftener than
//! every [`LOOK_EVERY`]: a key changed on the windows' Keys page, or by
//! hand, works here a moment later.
//!
//! A terminal names the key that typed a character, not always the key: a
//! numpad key is told apart only in the Windows console and in the
//! terminals that speak the kitty keyboard protocol. A numpad key bound
//! does its binding; unbound, it types its digit.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use hydra_board::Seat;
use hydra_board::binding::Macro;
use hydra_board::keys::{Chord, KeyFile, Keybinds, Whose};

use crate::wire::Key;

/// How often the files are looked at again.
const LOOK_EVERY: Duration = Duration::from_secs(2);

/// A file as last read: when it was changed, and what it says.
#[derive(Debug)]
struct Read<T> {
    modified: Option<SystemTime>,
    held: T,
}

/// The keys every screen of one terminal presses.
#[derive(Debug)]
pub struct Keys {
    data: PathBuf,
    every: Read<Keybinds>,
    /// What is wrong in the keybinds file, not yet told.
    pub problems: Vec<String>,
    mine: HashMap<PathBuf, Read<KeyFile>>,
    looked: Option<Instant>,
}

/// When the file at `path` was last changed; `None` for none there.
fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
}

impl Keys {
    /// The keys of the data folder `data`, read now.
    #[must_use]
    pub fn read(data: &Path) -> Self {
        let mut keys = Self {
            data: data.to_path_buf(),
            every: Read {
                modified: None,
                held: Keybinds::default(),
            },
            problems: Vec::new(),
            mine: HashMap::new(),
            looked: None,
        };
        keys.read_every();
        keys
    }

    /// Every character's file read again.
    fn read_every(&mut self) {
        let path = hydra_board::keys::path(&self.data);
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let (binds, problems) = Keybinds::read(&text);
        self.every = Read {
            modified: modified(&path),
            held: binds,
        };
        self.problems = problems
            .into_iter()
            .map(|why| format!("{}: {why}", hydra_board::keys::FILE))
            .collect();
    }

    /// The files read again where they have changed, once [`LOOK_EVERY`]
    /// has passed since they were last looked at.
    fn look(&mut self, now: Instant) {
        if self
            .looked
            .is_some_and(|at| now.saturating_duration_since(at) < LOOK_EVERY)
        {
            return;
        }
        self.looked = Some(now);
        if modified(&hydra_board::keys::path(&self.data)) != self.every.modified {
            self.read_every();
        }
        self.mine
            .retain(|path, read| modified(path) == read.modified);
    }

    /// `seat`'s own keys file.
    fn own(&mut self, seat: &Seat) -> &KeyFile {
        let path = hydra_board::keys::character_path(
            &self.data.join("layouts"),
            seat.instance.as_deref(),
            &seat.name,
        );
        let read = self.mine.entry(path.clone()).or_insert_with(|| {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            Read {
                modified: modified(&path),
                held: KeyFile::read(&text, Whose::Character).0,
            }
        });
        &read.held
    }

    /// What `key` does on `seat`'s screen, if it is bound.
    pub fn does(&mut self, key: &Key, seat: &Seat) -> Option<Macro> {
        self.look(Instant::now());
        let chord = Chord::new(&key.name, key.mods.0);
        // A key that types is never bound; Shift held with one types too.
        if chord.refused().is_some() {
            return None;
        }
        let mine = self.own(seat).clone();
        self.every.held.of(Some(&mine)).does(&chord).cloned()
    }

    /// The macro set `seat` has chosen.
    pub fn chosen(&mut self, seat: &Seat) -> u8 {
        self.own(seat).chosen
    }
}

/// `.keys`, its words after it `rest`, typed on `seat`'s screen with the
/// data folder `data`: what was done, a line at a time.
#[must_use]
pub fn command(rest: &str, seat: &Seat, data: &Path) -> Vec<String> {
    let _ = (rest, seat, data);
    vec!["keys: the Keys page is the windows' for now.".to_owned()]
}

#[cfg(test)]
mod tests {
    use hydra_board::binding::Action;

    use super::*;
    use crate::wire::Mods;

    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("hydra-tui-keys-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("layouts")).expect("made");
        dir
    }

    /// Hydra's own keys work with no file; a letter is never bound; the
    /// file binds over them.
    #[test]
    fn the_defaults_and_the_file_bind() {
        let dir = folder("bind");
        let (seat, _typed) = Seat::idle(1, "Ashryn");
        let mut keys = Keys::read(&dir);
        assert_eq!(
            keys.does(&Key::named("Numpad8"), &seat),
            Some(Macro::Send("north".to_owned()))
        );
        assert_eq!(
            keys.does(&Key::named("ArrowUp"), &seat),
            Some(Macro::Act(Action::HistoryBack))
        );
        assert_eq!(keys.does(&Key::typing('a'), &seat), None, "a letter types");
        std::fs::write(
            dir.join(hydra_board::keys::FILE),
            "[keys]\nF2 = \"stance offensive\"\n",
        )
        .expect("written");
        let mut keys = Keys::read(&dir);
        assert_eq!(
            keys.does(&Key::named("F2"), &seat),
            Some(Macro::Send("stance offensive".to_owned()))
        );
        let ctrl_f = Key {
            name: "KeyF".to_owned(),
            text: None,
            mods: Mods(Mods::CTRL),
        };
        assert_eq!(keys.does(&ctrl_f, &seat), Some(Macro::Act(Action::Find)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
