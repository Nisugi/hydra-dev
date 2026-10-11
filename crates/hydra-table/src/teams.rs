//! Teams: roster characters started together, each of its windows kept
//! where it was put for that team.
//!
//! Kept in `teams.json` in the data directory, written as the roster is:
//! whole, to a temp file renamed over it. A team names its characters as
//! the roster does, `GAME:Name`, one per account, since an account plays one
//! at a time. Its name keys its windows' places (`team:<name>:play:...`), so
//! it holds no colon; a team renamed starts its windows over from where
//! each character's own go.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use hydra_ui::{TeamCard, TeamMode};
use serde::{Deserialize, Serialize};

use crate::roster;

/// The file, in the data directory.
pub const FILENAME: &str = "teams.json";

/// The schema this code writes.
const SCHEMA_VERSION: u32 = 1;

/// One team, as the file keeps it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Team {
    /// As the player spells it.
    name: String,
    /// Its characters, each `GAME:Name`.
    members: Vec<String>,
    /// How its characters are shown as it starts. Absent from a team kept
    /// before there were modes: its play windows.
    #[serde(default)]
    mode: TeamMode,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct File {
    schema_version: u32,
    /// Keyed by name, lowercased.
    teams: BTreeMap<String, Team>,
}

fn key(name: &str) -> String {
    name.trim().to_lowercase()
}

fn card(team: Team) -> TeamCard {
    TeamCard {
        name: team.name,
        members: team.members,
        mode: team.mode,
    }
}

fn load(dir: &Path) -> io::Result<File> {
    match std::fs::read_to_string(dir.join(FILENAME)) {
        Ok(text) => serde_json::from_str(&text)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{FILENAME}: {e}"))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(File::default()),
        Err(e) => Err(e),
    }
}

/// Every team kept, by name.
///
/// # Errors
///
/// The file cannot be read.
pub fn all(dir: &Path) -> io::Result<Vec<TeamCard>> {
    Ok(load(dir)?.teams.into_values().map(card).collect())
}

/// The team called `name`, whatever its case.
///
/// # Errors
///
/// The file cannot be read.
pub fn find(dir: &Path, name: &str) -> io::Result<Option<TeamCard>> {
    Ok(load(dir)?.teams.remove(&key(name)).map(card))
}

/// Keep `team`, in place of the team called `was` when it is an edit: what
/// was done, in words.
///
/// # Errors
///
/// The team cannot be kept as it is -- no name, a colon in it, no
/// character, a character not on the roster, two on one account, the name
/// another team's -- or the files cannot be read or written: why, in words.
pub fn keep(dir: &Path, was: Option<&str>, team: &TeamCard) -> Result<String, String> {
    let name = team.name.trim();
    if name.is_empty() {
        return Err("A team needs a name.".to_owned());
    }
    if name.contains(':') {
        return Err("A team's name cannot hold a colon.".to_owned());
    }
    if team.members.is_empty() {
        return Err(format!("{name} needs a character."));
    }
    let mut members: Vec<roster::Entry> = Vec::new();
    for member in &team.members {
        let entry = roster::find(dir, member)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("{member} is not on the roster."))?;
        if let Some(other) = members
            .iter()
            .find(|other| other.account.eq_ignore_ascii_case(&entry.account))
        {
            return Err(format!(
                "{} and {} are on one account, which plays one at a time.",
                other.character, entry.character
            ));
        }
        members.push(entry);
    }
    let kept = Team {
        name: name.to_owned(),
        members: members
            .iter()
            .map(|entry| format!("{}:{}", entry.game_code, entry.character))
            .collect(),
        mode: team.mode,
    };
    changing(|| {
        let mut file = load(dir).map_err(|e| e.to_string())?;
        let new = key(name);
        let old = was.map(key);
        if old.as_deref() != Some(new.as_str()) && file.teams.contains_key(&new) {
            return Err(format!("A team called {name} is kept already."));
        }
        if let Some(old) = old {
            file.teams.remove(&old);
        }
        file.teams.insert(new, kept);
        save(dir, file).map_err(|e| e.to_string())
    })?;
    Ok(format!("{name} is kept."))
}

/// Forget the team called `name`: what was done, in words.
///
/// # Errors
///
/// The file cannot be read or written.
pub fn forget(dir: &Path, name: &str) -> io::Result<String> {
    changing(|| {
        let mut file = load(dir)?;
        match file.teams.remove(&key(name)) {
            Some(team) => {
                save(dir, file)?;
                Ok(format!("{} is forgotten.", team.name))
            }
            None => Ok(format!("No team is called {name}.")),
        }
    })
}

/// Run `change` with no other change to the file between its read and its
/// write. One lock for the process, the file's one writer.
fn changing<T>(change: impl FnOnce() -> T) -> T {
    static TEAMS: Mutex<()> = Mutex::new(());
    let _held = TEAMS.lock().unwrap_or_else(PoisonError::into_inner);
    change()
}

/// Write `file`, whole: to a temp file, then renamed over the teams, so a
/// crash mid-write never leaves half the file.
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

    fn scratch(test: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("hydra-teams-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// Nisugi and Nerten on one account, Ashryn on another.
    fn roster(dir: &Path) {
        for (character, account) in [("Nisugi", "ONE"), ("Nerten", "one"), ("Ashryn", "TWO")] {
            roster::record(
                dir,
                roster::Entry {
                    character: character.to_owned(),
                    account: account.to_owned(),
                    game_code: "GS3".to_owned(),
                    favourite: false,
                    nickname: None,
                },
            )
            .unwrap();
        }
    }

    fn team(name: &str, members: &[&str]) -> TeamCard {
        TeamCard {
            name: name.to_owned(),
            members: members.iter().map(|m| (*m).to_owned()).collect(),
            mode: TeamMode::Gui,
        }
    }

    /// A team's mode is kept; a team kept before there were modes starts
    /// with its play windows.
    #[test]
    fn a_teams_mode_is_kept_and_an_old_team_has_its_play_windows() {
        let dir = scratch("mode");
        roster(&dir);
        let web = TeamCard {
            mode: TeamMode::Web,
            ..team("Hunt", &["GS3:Ashryn"])
        };
        keep(&dir, None, &web).unwrap();
        assert_eq!(find(&dir, "Hunt").unwrap(), Some(web));
        std::fs::write(
            dir.join(FILENAME),
            r#"{"schema_version":1,"teams":{"old":{"name":"Old","members":["GS3:Ashryn"]}}}"#,
        )
        .unwrap();
        assert_eq!(
            find(&dir, "old").unwrap().map(|team| team.mode),
            Some(TeamMode::Gui)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_team_is_kept_found_renamed_and_forgotten() {
        let dir = scratch("kept");
        roster(&dir);
        // Named as the roster finds them; kept as the roster names them.
        keep(&dir, None, &team("Hunt", &["nisugi", "GS3:Ashryn"])).unwrap();
        assert_eq!(
            find(&dir, "hunt").unwrap(),
            Some(team("Hunt", &["GS3:Nisugi", "GS3:Ashryn"]))
        );
        keep(&dir, Some("Hunt"), &team("Bounty", &["GS3:Ashryn"])).unwrap();
        assert_eq!(all(&dir).unwrap(), [team("Bounty", &["GS3:Ashryn"])]);
        assert_eq!(forget(&dir, "BOUNTY").unwrap(), "Bounty is forgotten.");
        assert!(all(&dir).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_team_takes_one_character_per_account() {
        let dir = scratch("account");
        roster(&dir);
        let refused = keep(&dir, None, &team("Hunt", &["GS3:Nisugi", "GS3:Nerten"]));
        assert_eq!(
            refused,
            Err("Nisugi and Nerten are on one account, which plays one at a time.".to_owned())
        );
        assert!(all(&dir).unwrap().is_empty(), "nothing kept");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_team_needs_a_name_of_its_own_and_characters_on_the_roster() {
        let dir = scratch("refused");
        roster(&dir);
        assert!(keep(&dir, None, &team(" ", &["GS3:Ashryn"])).is_err());
        assert!(keep(&dir, None, &team("A:B", &["GS3:Ashryn"])).is_err());
        assert!(keep(&dir, None, &team("Hunt", &[])).is_err());
        assert_eq!(
            keep(&dir, None, &team("Hunt", &["GS3:Nobody"])),
            Err("GS3:Nobody is not on the roster.".to_owned())
        );
        keep(&dir, None, &team("Hunt", &["GS3:Ashryn"])).unwrap();
        assert_eq!(
            keep(&dir, None, &team("hunt", &["GS3:Nisugi"])),
            Err("A team called hunt is kept already.".to_owned())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
