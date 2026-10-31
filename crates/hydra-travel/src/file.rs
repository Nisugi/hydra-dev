//! The travel file, `<data>/travel.json`: what travel remembers, and the
//! names the player gave rooms.
//!
//! The travel settings are not kept here: they are on the character's
//! Travel page ([`crate::settings`]).
//!
//! ```text
//! { "schema_version": 3,
//!   "targets":    { "bank alley": [7120] },
//!   "characters": { "GS3_Nerten": { "memories": {…}, "targets": { "my shop": [228] },
//!                                   "last_room": 228 } } }
//! ```
//!
//! - **A character's spot**: what earlier crossings wrote down (`memories`:
//!   which town Duskruin was entered from), where it was last known to be
//!   (`last_room`), the ships it owns (`ships`), and **its own `targets`**.
//! - **The top-level `targets` are everyone's**, on every instance:
//!   a person running one session or twenty-five wants the same shortcuts
//!   for every character. A character's own name is looked for first.
//!
//! Places the map names -- `bank`, `town` -- are not kept here: they are the
//! map's tags ([`crate::route::destination`]).
//!
//! # Never written over when it cannot be read
//!
//! This is **what Hydra did and what the player chose**, which the game never
//! teaches again: a lost memory strands a character at an event, since the
//! way back is priced on it. So a file that cannot be read, or that a newer
//! Hydra wrote, is refused **and left alone**, and a schema change migrates.
//!
//! # Many characters, one file
//!
//! **Nothing here writes back the file it read.** A save changes one thing
//! -- one character's spot, or one target -- by reading the file afresh,
//! changing that, and writing it back, under the file's lock
//! (`hydra_session::store::changing`).

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use hydra_session::store::{changing, safe_component, save_json};
use serde::{Deserialize, Serialize};

/// The version this build writes. Bump it **with a migration**.
pub const TRAVEL_SCHEMA_VERSION: u32 = 3;

/// Targets by name: the room or rooms each means. Several mean the nearest.
pub type Targets = BTreeMap<String, Vec<u32>>;

/// What one character sees of the travel file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Notes {
    /// What earlier crossings wrote down: `duskruin_origin` -> `228`.
    pub memories: BTreeMap<String, String>,
    /// Everyone's targets, and this character's own over them. **A copy to
    /// read**: [`save_target`] writes them.
    pub targets: Targets,
    /// The map room the character was last known to be in: **a hint, never a
    /// fact**, which only breaks a tie between rooms that already fit what
    /// the game shows.
    pub last_room: Option<u32>,
    /// The ships the character owns, by hull, and the port each was last
    /// said to be docked at: `Sloop` -> `Solhaven`. Kept so a login need not
    /// ask `SHIP INFO` again; written by [`save_ships`].
    pub ships: BTreeMap<String, String>,
}

/// The file, as it is written.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Shared {
    schema_version: u32,
    /// Everyone's, by name.
    #[serde(default)]
    targets: Targets,
    /// By `<instance>_<character>`, as the character's other files are named.
    #[serde(default)]
    characters: BTreeMap<String, Spot>,
    /// The instabilities onto the Elemental Confluence seen lately, by
    /// instance, which every character on that instance shares
    /// (`crate::walk::instability`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    instabilities: BTreeMap<String, Vec<crate::walk::instability::Seen>>,
}

/// One character's spot.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Spot {
    #[serde(default)]
    memories: BTreeMap<String, String>,
    /// The character's own targets, looked for before everyone's.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    targets: Targets,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_room: Option<u32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    ships: BTreeMap<String, String>,
    /// Anything a later Hydra keeps here, kept as it is.
    #[serde(flatten)]
    rest: BTreeMap<String, serde_json::Value>,
}

/// Where the travel file lives.
#[must_use]
pub fn travel_path(dir: &Path) -> PathBuf {
    dir.join("travel.json")
}

/// Why the travel file cannot be used. A missing file is not one: it is a
/// Hydra nobody has travelled with yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Written by a newer Hydra. Not overwritten.
    Newer(u32),
    /// Not readable, or not JSON. Not overwritten: a person can mend a file
    /// and cannot mend a lost memory.
    Unreadable(String),
    /// The character or instance has no name a file can hold.
    Unnamed,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::Newer(found) => write!(
                f,
                "travel.json is schema {found}, and this build of Hydra reads up to {TRAVEL_SCHEMA_VERSION}"
            ),
            Refused::Unreadable(why) => write!(f, "travel.json cannot be read: {why}"),
            Refused::Unnamed => write!(f, "the character has no name a file can hold"),
        }
    }
}

impl From<Refused> for io::Error {
    fn from(refused: Refused) -> io::Error {
        io::Error::new(io::ErrorKind::InvalidData, refused.to_string())
    }
}

/// `<instance>_<character>`.
fn spot_name(instance: &str, character: &str) -> Result<String, Refused> {
    let (instance, character) = (safe_component(instance), safe_component(character));
    if instance.is_empty() || character.is_empty() {
        return Err(Refused::Unnamed);
    }
    Ok(format!("{instance}_{character}"))
}

/// The file as it stands; an empty one if there is none yet.
fn read(dir: &Path) -> Result<Shared, Refused> {
    let text = match fs::read_to_string(travel_path(dir)) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Ok(Shared {
                schema_version: TRAVEL_SCHEMA_VERSION,
                ..Shared::default()
            });
        }
        Err(err) => return Err(Refused::Unreadable(err.to_string())),
    };
    let shared: Shared =
        serde_json::from_str(&text).map_err(|err| Refused::Unreadable(err.to_string()))?;
    if shared.schema_version > TRAVEL_SCHEMA_VERSION {
        return Err(Refused::Newer(shared.schema_version));
    }
    Ok(shared)
}

/// The key a spot is under, however the file spells it: a person editing
/// it may change a name's case.
fn key_in<V>(map: &BTreeMap<String, V>, wanted: &str) -> Option<String> {
    map.keys()
        .find(|key| key.eq_ignore_ascii_case(wanted))
        .cloned()
}

/// What `character` on `instance` sees of the file. Writes nothing.
///
/// # Errors
///
/// [`Refused`]: the caller must then save nothing.
pub fn load(dir: &Path, instance: &str, character: &str) -> Result<Notes, Refused> {
    let name = spot_name(instance, character)?;
    let shared = read(dir)?;
    let spot = key_in(&shared.characters, &name)
        .and_then(|key| shared.characters.get(&key).cloned())
        .unwrap_or_default();
    let mut targets = shared.targets;
    targets.extend(spot.targets);
    Ok(Notes {
        memories: spot.memories,
        targets,
        last_room: spot.last_room,
        ships: spot.ships,
    })
}

/// The places `.go2 save` keeps that `character` on `instance` sees, as a
/// widget lists them: everyone's, and its own over them; none when the
/// file is not there or does not read.
#[must_use]
pub fn places(dir: &Path, instance: &str, character: &str) -> Targets {
    load(dir, instance, character)
        .map(|notes| notes.targets)
        .unwrap_or_default()
}

/// Read the file afresh, change it, and write it back, with nobody else in
/// this process doing the same in between.
fn change(dir: &Path, with: impl FnOnce(&mut Shared) -> Result<(), Refused>) -> io::Result<()> {
    let path = travel_path(dir);
    changing(&path, || {
        let mut shared = read(dir)?;
        shared.schema_version = TRAVEL_SCHEMA_VERSION;
        with(&mut shared)?;
        save_json(dir, &path, &shared)
    })
}

/// This character's spot, to change.
fn spot_in<'a>(
    shared: &'a mut Shared,
    instance: &str,
    character: &str,
) -> Result<&'a mut Spot, Refused> {
    let name = spot_name(instance, character)?;
    let key = key_in(&shared.characters, &name).unwrap_or(name);
    Ok(shared.characters.entry(key).or_default())
}

/// Where `character` was last known to be.
///
/// # Errors
///
/// The file cannot be read or written; it is then left as it was.
pub fn save_last_room(dir: &Path, instance: &str, character: &str, room: u32) -> io::Result<()> {
    change(dir, |shared| {
        spot_in(shared, instance, character)?.last_room = Some(room);
        Ok(())
    })
}

/// What `character`'s crossings have written down, all of it, in place of
/// what was: kept the moment a crossing changes it.
///
/// # Errors
///
/// As [`save_last_room`].
pub fn save_memories(
    dir: &Path,
    instance: &str,
    character: &str,
    memories: &BTreeMap<String, String>,
) -> io::Result<()> {
    change(dir, |shared| {
        memories.clone_into(&mut spot_in(shared, instance, character)?.memories);
        Ok(())
    })
}

/// The ships `character` owns, by hull, and where each is docked, in place
/// of what was.
///
/// # Errors
///
/// As [`save_last_room`].
pub fn save_ships(
    dir: &Path,
    instance: &str,
    character: &str,
    ships: &BTreeMap<String, String>,
) -> io::Result<()> {
    change(dir, |shared| {
        ships.clone_into(&mut spot_in(shared, instance, character)?.ships);
        Ok(())
    })
}

/// The travel settings an earlier Hydra kept in `character`'s spot, taken
/// out of the file: what is on the Travel page now lived here once, under
/// `settings`. Empty when there were none; the file is then not written.
///
/// # Errors
///
/// As [`save_last_room`].
pub fn take_settings(
    dir: &Path,
    instance: &str,
    character: &str,
) -> io::Result<BTreeMap<String, String>> {
    let mut taken = BTreeMap::new();
    let name = spot_name(instance, character)?;
    let shared = read(dir)?;
    let Some(key) = key_in(&shared.characters, &name) else {
        return Ok(taken);
    };
    if !shared.characters[&key].rest.contains_key("settings") {
        return Ok(taken);
    }
    change(dir, |shared| {
        let settings = spot_in(shared, instance, character)?
            .rest
            .remove("settings");
        if let Some(serde_json::Value::Object(settings)) = settings {
            taken = settings
                .into_iter()
                .filter_map(|(name, value)| match value {
                    serde_json::Value::String(value) => Some((name, value)),
                    serde_json::Value::Bool(on) => Some((name, on.to_string())),
                    serde_json::Value::Number(number) => Some((name, number.to_string())),
                    _ => None,
                })
                .collect();
        }
        Ok(())
    })?;
    Ok(taken)
}

/// The instabilities seen lately on `instance`, as the file keeps them.
///
/// # Errors
///
/// [`Refused`], as [`load`].
pub fn instabilities(
    dir: &Path,
    instance: &str,
) -> Result<Vec<crate::walk::instability::Seen>, Refused> {
    let shared = read(dir)?;
    Ok(key_in(&shared.instabilities, instance)
        .and_then(|key| shared.instabilities.get(&key).cloned())
        .unwrap_or_default())
}

/// Keep `seen` as the instabilities seen lately on `instance`, in place of
/// what was.
///
/// # Errors
///
/// As [`save_last_room`].
pub fn save_instabilities(
    dir: &Path,
    instance: &str,
    seen: &[crate::walk::instability::Seen],
) -> io::Result<()> {
    change(dir, |shared| {
        let key = key_in(&shared.instabilities, instance).unwrap_or_else(|| instance.to_owned());
        shared.instabilities.insert(key, seen.to_vec());
        Ok(())
    })
}

/// Whose a saved name is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whose<'a> {
    /// One character's: its instance and name.
    Own(&'a str, &'a str),
    /// Everyone's.
    Everyone,
}

/// From now on `name` means `rooms` for `whose`. A name that already means
/// several rooms gains these, so a list of rooms grows one save at a time;
/// a name that means one room is replaced.
///
/// # Errors
///
/// As [`save_last_room`].
pub fn save_target(dir: &Path, whose: Whose<'_>, name: &str, rooms: &[u32]) -> io::Result<()> {
    change(dir, |shared| {
        let targets = match whose {
            Whose::Own(instance, character) => &mut spot_in(shared, instance, character)?.targets,
            Whose::Everyone => &mut shared.targets,
        };
        let key = key_in(targets, name).unwrap_or_else(|| name.to_owned());
        let kept = targets.entry(key).or_default();
        if kept.len() > 1 {
            for room in rooms {
                if !kept.contains(room) {
                    kept.push(*room);
                }
            }
        } else {
            rooms.clone_into(kept);
        }
        Ok(())
    })
}

/// Forget `name` of `whose`'s. Whether there was one.
///
/// # Errors
///
/// As [`save_last_room`].
pub fn forget_target(dir: &Path, whose: Whose<'_>, name: &str) -> io::Result<bool> {
    let mut was = false;
    change(dir, |shared| {
        let targets = match whose {
            Whose::Own(instance, character) => &mut spot_in(shared, instance, character)?.targets,
            Whose::Everyone => &mut shared.targets,
        };
        if let Some(key) = key_in(targets, name) {
            was = targets.remove(&key).is_some();
        }
        Ok(())
    })?;
    Ok(was)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hydra-travel-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("a test folder");
        dir
    }

    #[test]
    fn nobody_has_travelled_yet() {
        let dir = dir("empty");
        assert_eq!(load(&dir, "GS3", "Nerten"), Ok(Notes::default()));
        assert!(!travel_path(&dir).exists(), "loading writes nothing");
    }

    #[test]
    fn a_name_is_one_characters_unless_everyones_and_its_own_comes_first() {
        let dir = dir("targets");
        save_target(&dir, Whose::Everyone, "den", &[100]).expect("saved");
        save_target(&dir, Whose::Own("GS3", "Nerten"), "den", &[228]).expect("saved");
        save_target(&dir, Whose::Own("GS3", "Nerten"), "shop", &[7]).expect("saved");
        let nerten = load(&dir, "GS3", "nerten").expect("loads");
        assert_eq!(nerten.targets.get("den"), Some(&vec![228]));
        assert_eq!(nerten.targets.get("shop"), Some(&vec![7]));
        let other = load(&dir, "GS3", "Ashryn").expect("loads");
        assert_eq!(other.targets.get("den"), Some(&vec![100]));
        assert_eq!(other.targets.get("shop"), None);

        assert!(forget_target(&dir, Whose::Own("GS3", "Nerten"), "DEN").expect("saved"));
        let nerten = load(&dir, "GS3", "Nerten").expect("loads");
        assert_eq!(
            nerten.targets.get("den"),
            Some(&vec![100]),
            "everyone's shows again"
        );
    }

    /// The places a widget lists are a character's, everyone's under its
    /// own; none when the file does not read.
    /// The ships kept for one character come back to it, and a walk saving
    /// its memories leaves them be.
    #[test]
    fn the_ships_owned_are_kept_apart_from_the_memories() {
        let dir = dir("ships");
        let ships = BTreeMap::from([("Sloop".to_owned(), "Solhaven".to_owned())]);
        save_ships(&dir, "GS3", "Nerten", &ships).expect("saved");
        save_memories(&dir, "GS3", "Nerten", &BTreeMap::new()).expect("saved");
        assert_eq!(load(&dir, "GS3", "Nerten").expect("loads").ships, ships);
        assert!(load(&dir, "GS3", "Ashryn").expect("loads").ships.is_empty());
    }

    #[test]
    fn the_places_listed_are_everyones_and_its_own() {
        let dir = dir("places");
        assert!(places(&dir, "GS3", "Nerten").is_empty(), "no file");
        save_target(&dir, Whose::Everyone, "den", &[100]).expect("saved");
        save_target(&dir, Whose::Own("GS3", "Nerten"), "shop", &[7]).expect("saved");
        let listed = places(&dir, "GS3", "Nerten");
        assert_eq!(listed.get("den"), Some(&vec![100]));
        assert_eq!(listed.get("shop"), Some(&vec![7]));
        fs::write(travel_path(&dir), "{ not json").expect("written");
        assert!(places(&dir, "GS3", "Nerten").is_empty(), "unreadable");
    }

    /// Settings an earlier Hydra kept in the spot come out once, and the
    /// rest of the spot stays.
    #[test]
    fn old_settings_are_taken_out_of_the_spot_once() {
        let dir = dir("old-settings");
        fs::write(
            travel_path(&dir),
            r#"{"schema_version":3,"targets":{},"characters":{"GS3_Nerten":{
                "settings":{"fwi_trinket":"scarab","get_silvers":"true","delay":2},
                "memories":{"duskruin_origin":"228"},"last_room":228}}}"#,
        )
        .expect("written");
        let taken = take_settings(&dir, "GS3", "nerten").expect("taken");
        assert_eq!(taken.get("fwi_trinket").map(String::as_str), Some("scarab"));
        assert_eq!(taken.get("get_silvers").map(String::as_str), Some("true"));
        assert_eq!(taken.get("delay").map(String::as_str), Some("2"));
        let kept = load(&dir, "GS3", "Nerten").expect("loads");
        assert_eq!(kept.last_room, Some(228));
        assert_eq!(
            kept.memories.get("duskruin_origin").map(String::as_str),
            Some("228")
        );
        assert!(
            take_settings(&dir, "GS3", "Nerten")
                .expect("taken")
                .is_empty()
        );
        assert!(
            !fs::read_to_string(travel_path(&dir))
                .expect("read")
                .contains("settings")
        );
        assert!(
            take_settings(&dir, "GS3", "Ashryn")
                .expect("taken")
                .is_empty()
        );
    }

    /// One room is replaced, several are added to.
    #[test]
    fn several_rooms_gain_and_one_is_replaced() {
        let dir = dir("several");
        save_target(&dir, Whose::Everyone, "bank", &[1]).expect("saved");
        save_target(&dir, Whose::Everyone, "bank", &[2]).expect("saved");
        assert_eq!(
            load(&dir, "GS3", "N").expect("loads").targets["bank"],
            vec![2]
        );
        save_target(&dir, Whose::Everyone, "bank", &[2, 3]).expect("saved");
        save_target(&dir, Whose::Everyone, "bank", &[4]).expect("saved");
        assert_eq!(
            load(&dir, "GS3", "N").expect("loads").targets["bank"],
            vec![2, 3, 4]
        );
    }

    #[test]
    fn a_file_that_cannot_be_trusted_is_left_alone() {
        let dir = dir("refused");
        fs::write(travel_path(&dir), "{ not json").expect("written");
        assert!(matches!(
            load(&dir, "GS3", "N"),
            Err(Refused::Unreadable(_))
        ));
        assert!(save_last_room(&dir, "GS3", "N", 5).is_err());
        assert_eq!(
            fs::read_to_string(travel_path(&dir)).expect("read"),
            "{ not json"
        );

        fs::write(travel_path(&dir), r#"{"schema_version": 9}"#).expect("written");
        assert_eq!(load(&dir, "GS3", "N"), Err(Refused::Newer(9)));
        assert!(save_target(&dir, Whose::Everyone, "x", &[1]).is_err());
    }

    /// Two characters each save what they hold, and neither loses the
    /// other's; and what a later Hydra keeps in a spot is kept.
    #[test]
    fn a_save_changes_one_thing_and_keeps_the_rest() {
        let dir = dir("one-thing");
        fs::write(
            travel_path(&dir),
            r#"{"schema_version":3,"characters":{"GS3_A":{"memories":{"duskruin_origin":"228"},"later":1}}}"#,
        )
        .expect("written");
        save_last_room(&dir, "GS3", "A", 10).expect("saved");
        save_last_room(&dir, "GS3", "B", 20).expect("saved");
        let a = load(&dir, "GS3", "A").expect("loads");
        assert_eq!(
            a.memories.get("duskruin_origin").map(String::as_str),
            Some("228")
        );
        assert_eq!(a.last_room, Some(10));
        assert_eq!(load(&dir, "GS3", "B").expect("loads").last_room, Some(20));
        assert!(
            fs::read_to_string(travel_path(&dir))
                .expect("read")
                .contains("\"later\"")
        );
    }
}
