//! A character's facts on disk: what `info`, `skills`, the PSM lists,
//! `wealth` and the rest taught, kept so a restart does not show a character
//! with no stats until someone types them again.
//!
//! Blueprint: Cena's `cena-session/src/character_store.rs` and
//! `dirty_groups.rs`. The shape on disk is `hydra-model`'s
//! [`CharacterSnapshot`]; this is the filesystem and when to touch it.
//!
//! # One file per character, by instance and name
//!
//! ```text
//! <data>/<instance>_<character>.json
//! ```
//!
//! Both halves, as Lich keys its table (`infomon.rb:86`): two characters of
//! one name on different instances are different characters.
//!
//! # Read once a session, at `<app>`
//!
//! The file is named after the character, and the name arrives with `<app>`
//! partway into the login burst. **Once per session, not per connection**:
//! `<app>` comes again on a reconnect, and a second read would put the disk's
//! older values over what the session learned since.
//!
//! # Written five minutes after it stops changing
//!
//! The author, 2026-09-20: *"written to a queue that gets drained 5 minutes
//! after it stops changing"*, and *"we do want bulk writes"*. A group taught
//! pushes the write out to five minutes from then; a sync teaches every group
//! within a second and they collapse into one write. A connection's end
//! writes what is waiting, whatever the clock says.
//!
//! What is stored is merged into what was: a group this session never taught
//! keeps the stamp an earlier one wrote.
//!
//! # A refused file is a character never synced
//!
//! A file from another [`SCHEMA_VERSION`], or naming another character, is
//! refused rather than read; the model stays empty, as for a character never
//! stored, and the ordinary commands fill it again.
//!
//! [`SCHEMA_VERSION`]: hydra_model::state::character::snapshot::SCHEMA_VERSION

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use hydra_model::state::character::snapshot::{CharacterSnapshot, Group, SCHEMA_VERSION};

/// How long a taught group waits for the next before they are written.
pub const IDLE_WINDOW: Duration = Duration::from_mins(5);

/// Where `character` on `instance` is kept in `dir`; `None` when either has
/// nothing a filename can carry.
#[must_use]
pub fn store_path(dir: &Path, instance: &str, character: &str) -> Option<PathBuf> {
    crate::store::character_path(dir, instance, character, ".json")
}

/// Why a character's facts were not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadError {
    /// Nothing is stored: a character never synced.
    Missing,
    /// Written by another schema version: refused, not migrated.
    WrongVersion {
        /// What the file says it is.
        found: u32,
    },
    /// The file names another character: renamed or copied by hand.
    WrongCharacter {
        /// Who it describes, `instance/name`.
        found: String,
    },
    /// The file cannot be read, or is not a snapshot.
    Unreadable(String),
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing => f.write_str("nothing stored for this character yet"),
            Self::WrongVersion { found } => {
                write!(
                    f,
                    "stored by schema {found}, this build reads {SCHEMA_VERSION}"
                )
            }
            Self::WrongCharacter { found } => write!(f, "the file describes {found}"),
            Self::Unreadable(why) => write!(f, "unreadable: {why}"),
        }
    }
}

impl std::error::Error for LoadError {}

/// Read `character` on `instance` from `dir`.
///
/// # Errors
///
/// [`LoadError`]: nothing stored, another version, another character, or a
/// file that does not read. Each leaves the character as never synced.
pub fn load(dir: &Path, instance: &str, character: &str) -> Result<CharacterSnapshot, LoadError> {
    let path = store_path(dir, instance, character)
        .ok_or_else(|| LoadError::Unreadable("no usable filename".to_owned()))?;
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Err(LoadError::Missing),
        Err(err) => return Err(LoadError::Unreadable(err.to_string())),
    };
    let snapshot: CharacterSnapshot =
        serde_json::from_str(&text).map_err(|err| LoadError::Unreadable(err.to_string()))?;
    if !snapshot.is_current() {
        return Err(LoadError::WrongVersion {
            found: snapshot.schema_version,
        });
    }
    if !snapshot.describes(instance, character) {
        return Err(LoadError::WrongCharacter {
            found: format!("{}/{}", snapshot.instance, snapshot.character),
        });
    }
    Ok(snapshot)
}

/// Write `snapshot` into `dir`, atomically.
///
/// # Errors
///
/// It has no usable filename, or the file cannot be written.
pub fn save(dir: &Path, snapshot: &CharacterSnapshot) -> io::Result<PathBuf> {
    let path = store_path(dir, &snapshot.instance, &snapshot.character).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "character or instance has no usable filename",
        )
    })?;
    crate::store::save_json(dir, &path, snapshot)?;
    Ok(path)
}

/// `snapshot`, with `groups` stamped `now` over the stamps already stored in
/// `dir`, written: what a save does, off the actor.
///
/// # Errors
///
/// As [`save`].
pub fn merge_and_save(
    dir: &Path,
    mut snapshot: CharacterSnapshot,
    groups: &[Group],
    now: SystemTime,
) -> io::Result<PathBuf> {
    let mut updated_at = load(dir, &snapshot.instance, &snapshot.character)
        .map(|stored| stored.updated_at)
        .unwrap_or_default();
    for group in groups {
        updated_at.insert(*group, now);
    }
    snapshot.updated_at = updated_at;
    save(dir, &snapshot)
}

/// What the actor keeps of the store: where, whether it has been read, what
/// is waiting to be written and when.
#[derive(Debug, Default)]
pub(crate) struct Persistence {
    /// The data folder; `None` keeps nothing, as in every test that does not
    /// ask.
    pub(crate) dir: Option<PathBuf>,
    /// Whether this session has read the stored facts yet.
    pub(crate) loaded: bool,
    /// Groups taught since the last write.
    pub(crate) groups: BTreeSet<Group>,
    /// When they are written; `None` when nothing waits.
    pub(crate) deadline: Option<tokio::time::Instant>,
}

impl Persistence {
    /// `groups` were just taught: the write moves to five minutes from now.
    pub(crate) fn mark(&mut self, groups: Vec<Group>) {
        if groups.is_empty() {
            return;
        }
        self.groups.extend(groups);
        self.deadline = Some(tokio::time::Instant::now() + IDLE_WINDOW);
    }

    /// What is waiting, taken: the write is under way.
    pub(crate) fn take(&mut self) -> Vec<Group> {
        self.deadline = None;
        std::mem::take(&mut self.groups).into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hydra-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_snapshot_is_written_and_read_back_in_any_case() {
        let dir = scratch("round");
        let mut snapshot = CharacterSnapshot::new("Prime", "Ashryn");
        snapshot.currency.silver = Some(81);
        let path = save(&dir, &snapshot).expect("written");
        assert_eq!(path, dir.join("prime_ashryn.json"));
        let read = load(&dir, "prime", "ASHRYN").expect("read");
        assert_eq!(read.currency.silver, Some(81));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nothing_stored_another_version_and_another_character_are_refused() {
        let dir = scratch("refused");
        assert_eq!(load(&dir, "Prime", "Ashryn"), Err(LoadError::Missing));

        let mut old = CharacterSnapshot::new("Prime", "Ashryn");
        old.schema_version = SCHEMA_VERSION + 1;
        save(&dir, &old).expect("written");
        assert_eq!(
            load(&dir, "Prime", "Ashryn"),
            Err(LoadError::WrongVersion {
                found: SCHEMA_VERSION + 1
            })
        );

        let other = CharacterSnapshot::new("Prime", "Bob");
        let text = serde_json::to_string(&other).expect("json");
        std::fs::write(dir.join("prime_ashryn.json"), text).expect("written");
        assert!(matches!(
            load(&dir, "Prime", "Ashryn"),
            Err(LoadError::WrongCharacter { .. })
        ));

        std::fs::write(dir.join("prime_ashryn.json"), "{").expect("written");
        assert!(matches!(
            load(&dir, "Prime", "Ashryn"),
            Err(LoadError::Unreadable(_))
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A group this save did not teach keeps the stamp stored before.
    #[test]
    fn a_save_keeps_the_stamps_of_groups_it_did_not_teach() {
        let dir = scratch("merge");
        let then = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);
        let now = then + Duration::from_mins(1);
        let snapshot = CharacterSnapshot::new("Prime", "Ashryn");
        merge_and_save(&dir, snapshot.clone(), &[Group::Skills], then).expect("first");
        merge_and_save(&dir, snapshot, &[Group::Currency], now).expect("second");
        let read = load(&dir, "Prime", "Ashryn").expect("read");
        assert_eq!(read.group_updated_at(Group::Skills), Some(then));
        assert_eq!(read.group_updated_at(Group::Currency), Some(now));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
