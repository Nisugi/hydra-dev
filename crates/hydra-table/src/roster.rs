//! Which account each character is on, and which game.
//!
//! `hydra gui Nerten` names a character; the login needs its account, and
//! the keyring holds passwords by account (`account.rs`). This is the
//! bridge, and what the hub's Not launched tab lists.
//!
//! **Not a secret, and holds none**: character, account and game code, in
//! `roster.json` in the data directory beside the character stores. Written
//! once a character's login reaches `Ready`, so a mistyped name never lands.
//!
//! # A character is named by game and name
//!
//! The same name on Prime and on Platinum is two characters (the game's
//! `AppInfo` says which game it is). `Nisugi` finds the one entry by that
//! name; when two games both have one, `GS3:Nisugi` says which.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

/// The file, in the data directory.
pub const FILENAME: &str = "roster.json";

/// The schema this code writes.
const SCHEMA_VERSION: u32 = 1;

/// One character, and where it lives.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// As the player spells it.
    pub character: String,
    /// The account it is on.
    pub account: String,
    /// The game code it logs in to (`GS3` is Prime).
    pub game_code: String,
    /// Starred in the window's launcher, which lists it first. Absent from a roster written before there were favourites.
    #[serde(default)]
    pub favourite: bool,
    /// What its tag says where it is tagged, when the player gave it one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nickname: Option<String>,
}

impl Entry {
    /// The entry for a login about to be made.
    #[must_use]
    pub fn of(login: &crate::account::Login) -> Self {
        Self {
            character: login.character.clone(),
            account: login.account.clone(),
            game_code: login.game_code.clone(),
            favourite: false,
            nickname: None,
        }
    }

    /// This character as the window's launcher shows it, with `kept`, whether its account's password is: never the
    /// password.
    #[must_use]
    pub fn card(&self, kept: bool) -> hydra_ui::RosterCard {
        hydra_ui::RosterCard {
            character: self.character.clone(),
            account: self.account.clone(),
            game: self.game_code.clone(),
            kept,
            favourite: self.favourite,
            nickname: self.nickname.clone(),
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct File {
    schema_version: u32,
    /// Keyed `GAME:name`, lowercased.
    characters: BTreeMap<String, Entry>,
}

fn key(game_code: &str, character: &str) -> String {
    format!("{}:{}", game_code.trim(), character.trim()).to_lowercase()
}

fn load(dir: &Path) -> io::Result<File> {
    match std::fs::read_to_string(dir.join(FILENAME)) {
        Ok(text) => serde_json::from_str(&text)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{FILENAME}: {e}"))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(File::default()),
        Err(e) => Err(e),
    }
}

/// The entry `name` means: `Nisugi`, or `GS3:Nisugi` to pick a game.
///
/// # Errors
///
/// The file cannot be read, or the name is on more than one game and did
/// not say which.
pub fn find(dir: &Path, name: &str) -> io::Result<Option<Entry>> {
    find_in(&load(dir)?, name)
}

/// [`find`], in `file` as it was read.
fn find_in(file: &File, name: &str) -> io::Result<Option<Entry>> {
    if let Some((game, character)) = name.split_once(':') {
        return Ok(file.characters.get(&key(game, character)).cloned());
    }
    let matching: Vec<&Entry> = file
        .characters
        .values()
        .filter(|e| e.character.eq_ignore_ascii_case(name.trim()))
        .collect();
    match matching.as_slice() {
        [] => Ok(None),
        [one] => Ok(Some((*one).clone())),
        several => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "{name} is on more than one game ({}); say which, as GAME:{name}",
                several
                    .iter()
                    .map(|e| e.game_code.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        )),
    }
}

/// Every character the roster knows.
///
/// # Errors
///
/// The file cannot be read.
pub fn all(dir: &Path) -> io::Result<Vec<Entry>> {
    Ok(load(dir)?.characters.into_values().collect())
}

/// Remember `entry`, replacing what was known of that character -- but for
/// its star and its nickname, which a login does not know and must not
/// undo ([`nickname`] changes one).
///
/// # Errors
///
/// The file cannot be read or written.
pub fn record(dir: &Path, mut entry: Entry) -> io::Result<()> {
    changing(dir, || {
        let mut file = load(dir)?;
        let key = key(&entry.game_code, &entry.character);
        if let Some(known) = file.characters.get(&key) {
            entry.favourite |= known.favourite;
            if entry.nickname.is_none() {
                entry.nickname.clone_from(&known.nickname);
            }
        }
        file.characters.insert(key, entry);
        save(dir, file)
    })
}

/// Take the character `name` means off the roster (`find`'s names): the
/// entry it had, or `None` when it had none.
///
/// # Errors
///
/// The file cannot be read or written, or the name is ambiguous.
pub fn forget(dir: &Path, name: &str) -> io::Result<Option<Entry>> {
    changing(dir, || {
        let mut file = load(dir)?;
        let Some(entry) = find_in(&file, name)? else {
            return Ok(None);
        };
        file.characters
            .remove(&key(&entry.game_code, &entry.character));
        save(dir, file)?;
        Ok(Some(entry))
    })
}

/// Star the character `name` means, or unstar it: its entry as it is now,
/// or `None` when it has none.
///
/// # Errors
///
/// The file cannot be read or written, or the name is ambiguous.
pub fn favourite(dir: &Path, name: &str, star: bool) -> io::Result<Option<Entry>> {
    changing(dir, || {
        let mut file = load(dir)?;
        let Some(mut entry) = find_in(&file, name)? else {
            return Ok(None);
        };
        entry.favourite = star;
        file.characters
            .insert(key(&entry.game_code, &entry.character), entry.clone());
        save(dir, file)?;
        Ok(Some(entry))
    })
}

/// Call the character `name` means `nickname` where it is tagged; `None`,
/// by its name. The entry as changed, or `None` for a name not on the roster.
///
/// # Errors
///
/// The roster could not be read or written.
pub fn nickname(dir: &Path, name: &str, nickname: Option<String>) -> io::Result<Option<Entry>> {
    changing(dir, || {
        let mut file = load(dir)?;
        let Some(mut entry) = find_in(&file, name)? else {
            return Ok(None);
        };
        entry.nickname = nickname;
        file.characters
            .insert(key(&entry.game_code, &entry.character), entry.clone());
        save(dir, file)?;
        Ok(Some(entry))
    })
}

/// The characters on `roster` the hub may start: not `running` -- each a
/// game and a name -- and with a password `saved` for its account. Each by
/// its name, or as `GAME:Name` when the roster has the name on more than one
/// game. Running is by game and name: a character of one name on another
/// game is not this one, and is still offered.
pub fn available(
    roster: &[Entry],
    running: &[(String, String)],
    saved: impl Fn(&str) -> bool,
) -> Vec<String> {
    roster
        .iter()
        .filter(|e| {
            !running.iter().any(|(game, character)| {
                game.eq_ignore_ascii_case(&e.game_code)
                    && character.eq_ignore_ascii_case(&e.character)
            })
        })
        .filter(|e| saved(&e.account))
        .map(|e| {
            let twice = roster
                .iter()
                .filter(|other| other.character.eq_ignore_ascii_case(&e.character))
                .count()
                > 1;
            if twice {
                format!("{}:{}", e.game_code, e.character)
            } else {
                e.character.clone()
            }
        })
        .collect()
}

/// Run `change` -- a read of the roster, a change and its write -- with no
/// other change to the file between: a login records its character while
/// the launcher stars another, and each keeps its change. One lock for the process, the roster's one writer.
fn changing<T>(_dir: &Path, change: impl FnOnce() -> T) -> T {
    static ROSTER: Mutex<()> = Mutex::new(());
    let _held = ROSTER.lock().unwrap_or_else(PoisonError::into_inner);
    change()
}

/// Write `file`, whole: to a temp file, then renamed over the roster, so a
/// crash mid-write never leaves half a roster.
fn save(dir: &Path, mut file: File) -> io::Result<()> {
    file.schema_version = SCHEMA_VERSION;
    std::fs::create_dir_all(dir)?;
    let text = serde_json::to_string_pretty(&file)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let path = dir.join(FILENAME);
    let temp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    std::fs::write(&temp, text)?;
    std::fs::rename(&temp, &path).inspect_err(|_| {
        let _ = std::fs::remove_file(&temp);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(game: &str, character: &str, account: &str) -> Entry {
        Entry {
            character: character.to_owned(),
            account: account.to_owned(),
            game_code: game.to_owned(),
            favourite: false,
            nickname: None,
        }
    }

    fn scratch(test: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("hydra-roster-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_recorded_character_is_found_by_name_whatever_the_case() {
        let dir = scratch("found");
        assert_eq!(find(&dir, "Nisugi").ok(), Some(None), "no file is no entry");
        record(&dir, entry("GS3", "Nisugi", "ACCT1")).expect("recorded");
        record(&dir, entry("GS3", "Nerten", "ACCT2")).expect("recorded");
        assert_eq!(
            find(&dir, "nisugi").ok().flatten(),
            Some(entry("GS3", "Nisugi", "ACCT1"))
        );
        // Recording again replaces, rather than adding a second.
        record(&dir, entry("GS3", "Nisugi", "ACCT9")).expect("recorded");
        assert_eq!(
            find(&dir, "Nisugi").ok().flatten().map(|e| e.account),
            Some("ACCT9".to_owned())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn one_name_on_two_games_must_say_which() {
        let dir = scratch("two-games");
        record(&dir, entry("GS3", "Nisugi", "ACCT1")).expect("recorded");
        record(&dir, entry("GSX", "Nisugi", "ACCT2")).expect("recorded");
        let Err(e) = find(&dir, "Nisugi") else {
            panic!("an ambiguous name picked a game");
        };
        assert!(e.to_string().contains("GAME:Nisugi"), "{e}");
        assert_eq!(
            find(&dir, "gsx:nisugi").ok().flatten().map(|e| e.account),
            Some("ACCT2".to_owned())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A star outlives the next login, which does not know of it; one
    /// character of a name shared across games is starred or forgotten
    /// alone; and a name the roster has not is said to be absent.
    #[test]
    fn a_star_outlives_a_login_and_forgetting_takes_one() {
        let dir = scratch("stars");
        record(&dir, entry("GS3", "Nisugi", "ACCT1")).expect("recorded");
        record(&dir, entry("GSX", "Nisugi", "ACCT2")).expect("recorded");
        let starred = favourite(&dir, "gs3:nisugi", true).expect("starred");
        assert_eq!(starred.map(|e| e.character), Some("Nisugi".to_owned()));
        record(&dir, entry("GS3", "Nisugi", "ACCT1")).expect("logged in again");
        let starred = |name| find(&dir, name).ok().flatten().map(|e| e.favourite);
        assert_eq!(starred("GS3:Nisugi"), Some(true), "the login kept the star");
        assert_eq!(
            starred("GSX:Nisugi"),
            Some(false),
            "the other game's is apart"
        );

        favourite(&dir, "GS3:Nisugi", false).expect("unstarred");
        assert_eq!(starred("GS3:Nisugi"), Some(false));

        let gone = forget(&dir, "GSX:Nisugi").expect("forgotten");
        assert_eq!(gone.map(|e| e.account), Some("ACCT2".to_owned()));
        assert_eq!(all(&dir).map(|all| all.len()).ok(), Some(1));
        assert_eq!(forget(&dir, "GSX:Nisugi").ok(), Some(None), "not there");
        assert_eq!(favourite(&dir, "Stranger", true).ok(), Some(None));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A nickname outlives the next login, which does not know of it, and
    /// is taken off by clearing it alone.
    #[test]
    fn a_nickname_outlives_a_login() {
        let dir = scratch("nickname");
        record(&dir, entry("GS3", "Nisugi", "ACCT1")).expect("recorded");
        nickname(&dir, "Nisugi", Some("Nis".to_owned())).expect("named");
        record(&dir, entry("GS3", "Nisugi", "ACCT1")).expect("logged in again");
        let called = || find(&dir, "Nisugi").ok().flatten().and_then(|e| e.nickname);
        assert_eq!(called(), Some("Nis".to_owned()), "the login kept it");

        nickname(&dir, "Nisugi", None).expect("cleared");
        record(&dir, entry("GS3", "Nisugi", "ACCT1")).expect("logged in again");
        assert_eq!(called(), None, "cleared stays cleared");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A launcher's card says each of the entry's facts, and whether the
    /// password is kept as it was told.
    #[test]
    fn a_card_is_the_entry_and_whether_it_is_kept() {
        let mut starred = entry("GSX", "Nisugi", "ACCT2");
        starred.favourite = true;
        assert_eq!(
            starred.card(true),
            hydra_ui::RosterCard {
                character: "Nisugi".to_owned(),
                account: "ACCT2".to_owned(),
                game: "GSX".to_owned(),
                kept: true,
                favourite: true,
                nickname: None,
            }
        );
        assert!(!entry("GS3", "Nerten", "ACCT1").card(false).kept);
    }

    /// Run `meanwhile` on another thread while a change to the roster is
    /// being made -- the file read, and written 200 ms later with Nisugi
    /// starred -- and wait for both.
    fn during_a_star(
        dir: &Path,
        meanwhile: impl FnOnce(std::path::PathBuf) -> io::Result<()> + Send + 'static,
    ) -> io::Result<()> {
        let other = changing(dir, || {
            let mut file = load(dir)?;
            let other = {
                let dir = dir.to_owned();
                std::thread::spawn(move || meanwhile(dir))
            };
            std::thread::sleep(std::time::Duration::from_millis(200));
            if let Some(nisugi) = file.characters.get_mut("gs3:nisugi") {
                nisugi.favourite = true;
            }
            save(dir, file)?;
            Ok::<_, io::Error>(other)
        })?;
        other
            .join()
            .map_err(|_| io::Error::other("its thread panicked"))?
    }

    /// A login's entry, a star and a forgetting, each made while another
    /// change to the roster is being made, wait for it, and every change is
    /// kept.
    #[test]
    fn a_change_made_meanwhile_waits_and_both_are_kept() -> io::Result<()> {
        let dir = scratch("meanwhile");
        record(&dir, entry("GS3", "Nisugi", "ACCT1"))?;
        record(&dir, entry("GS3", "Nerten", "ACCT2"))?;
        during_a_star(&dir, |dir| record(&dir, entry("GS3", "Dicate", "ACCT3")))?;
        assert!(find(&dir, "Dicate")?.is_some(), "the login's entry");
        during_a_star(&dir, |dir| favourite(&dir, "Nerten", true).map(drop))?;
        assert!(
            find(&dir, "Nerten")?.is_some_and(|e| e.favourite),
            "the star"
        );
        during_a_star(&dir, |dir| forget(&dir, "Dicate").map(drop))?;
        assert_eq!(find(&dir, "Dicate")?, None, "the forgetting");
        assert!(
            find(&dir, "Nisugi")?.is_some_and(|e| e.favourite),
            "and the first"
        );
        std::fs::remove_dir_all(&dir)
    }

    /// A character of one name on two games: the one playing is not
    /// offered, the other is, by its game.
    #[test]
    fn one_name_on_two_games_is_two_characters() {
        let roster = [
            entry("GS3", "Nisugi", "ACCT1"),
            entry("GSF", "Nisugi", "ACCT2"),
            entry("GS3", "Nerten", "ACCT3"),
            entry("GS3", "Dicate", "LOCKED"),
        ];
        let running = [("GS3".to_owned(), "nisugi".to_owned())];
        assert_eq!(
            available(&roster, &running, |account| account != "LOCKED"),
            ["GSF:Nisugi", "Nerten"]
        );
    }
}
