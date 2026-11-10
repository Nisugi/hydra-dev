//! When a claim may be made, and whose: `rewards.toml`, and the rules over
//! it, pure.
//!
//! ```toml
//! time = "19:05"                       # the local time to log in for the login reward at
//! skip = ["GS3:Dicate", "Nerten"]      # characters never logged in for it
//! store = true                         # the month's store Simucoins
//! ```
//!
//! The login reward and the store are two switches. The login reward is on
//! when `time` is set; the store, when `store` is true (off when absent). With
//! no file, neither is claimed. With a time, every character on the roster
//! whose account has a kept password is logged in for, but for those skipped.
//!
//! The rules, in the order they are asked:
//!
//! 1. The set time has passed today (the player's own clock).
//! 2. Hydra was running when it came, or has since been quiet for
//!    [`QUIET`]: no character connected or disconnected through it that
//!    long. A Hydra started after the time waits for the quiet, so a launch
//!    to play is never met by a login of its own; a character playing on
//!    keeps nothing waiting.
//! 3. The character's account has no character connected through Hydra.
//!    The account is left alone while anyone is on it: it is not to be
//!    logged out, and its day's reward came with the play.
//! 4. Today's reward (the game's day, Eastern) is not already in.

use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// The file, in the data folder.
pub const FILE: &str = "rewards.toml";

/// How long Hydra goes with no character connecting or disconnecting
/// through it before it claims, when it was started after the set time.
pub const QUIET: Duration = Duration::from_mins(5);

/// What `rewards.toml` says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// The login reward's set time, in minutes past local midnight; none
    /// when the login reward is off.
    pub minute: Option<u32>,
    /// Characters never claimed for: `Name` or `GAME:Name`.
    pub skip: Vec<String>,
    /// Whether the month's store Simucoins are claimed.
    pub store: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    time: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    skip: Vec<String>,
    #[serde(default)]
    store: bool,
}

impl Settings {
    /// The file's text, read.
    ///
    /// # Errors
    ///
    /// The text is not TOML of this shape, or its time is not `HH:MM`.
    pub fn parse(text: &str) -> Result<Self, String> {
        let raw: Raw = toml::from_str(text).map_err(|e| e.to_string())?;
        let minute = raw
            .time
            .map(|time| {
                time_of_day(&time)
                    .ok_or_else(|| format!("`{time}` is not a time of day: say it as 19:05."))
            })
            .transpose()?;
        Ok(Self {
            minute,
            skip: raw.skip,
            store: raw.store,
        })
    }

    /// The file's text, written.
    #[must_use]
    pub fn to_toml(&self) -> String {
        let raw = Raw {
            time: self
                .minute
                .map(|minute| format!("{:02}:{:02}", minute / 60, minute % 60)),
            skip: self.skip.clone(),
            store: self.store,
        };
        toml::to_string(&raw).unwrap_or_default()
    }

    /// The file in `dir`, written; with `None`, taken away, so nothing is
    /// claimed. A file that holds neither switch is taken away too.
    ///
    /// # Errors
    ///
    /// The file cannot be written or removed.
    pub fn write(dir: &Path, settings: Option<&Self>) -> Result<(), String> {
        let path = dir.join(FILE);
        let done = match settings {
            Some(settings) if settings.minute.is_some() || settings.store => {
                hydra_session::store::save_bytes(dir, &path, settings.to_toml().as_bytes())
            }
            _ => match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            },
        };
        done.map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The file in `dir`: `None` when there is none, so nothing is claimed.
    ///
    /// # Errors
    ///
    /// The file cannot be read, or is not what it should be.
    pub fn read(dir: &Path) -> Result<Option<Self>, String> {
        let path = dir.join(FILE);
        match std::fs::read_to_string(&path) {
            Ok(text) => Self::parse(&text)
                .map(Some)
                .map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    /// Unix time of the set time today by the player's own clock; none when
    /// the login reward is off.
    #[must_use]
    pub fn today_now(&self) -> Option<i64> {
        self.today(&jiff::Zoned::now())
    }

    /// Unix time of the set time today by `now`'s own clock; none when the
    /// login reward is off.
    #[must_use]
    pub fn today(&self, now: &jiff::Zoned) -> Option<i64> {
        let minute = self.minute?;
        let (hour, minute) = (minute / 60, minute % 60);
        let at = now.date().at(
            i8::try_from(hour).unwrap_or(0),
            i8::try_from(minute).unwrap_or(0),
            0,
            0,
        );
        Some(at.to_zoned(now.time_zone().clone()).map_or_else(
            |_| now.timestamp().as_second(),
            |z| z.timestamp().as_second(),
        ))
    }
}

/// `19:05` as minutes past midnight.
fn time_of_day(text: &str) -> Option<u32> {
    let (hour, minute) = text.trim().split_once(':')?;
    let (hour, minute): (u32, u32) = (hour.parse().ok()?, minute.parse().ok()?);
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}

/// Rules 1 and 2: whether claims may be made at `now`. `set_at` is the set
/// time today, `started` when Hydra began, `quiet` how long no character
/// has connected or disconnected through it; all Unix seconds but `quiet`.
#[must_use]
pub fn may_claim(set_at: i64, now: i64, started: i64, quiet: Duration) -> bool {
    now >= set_at && (started < set_at || quiet >= QUIET)
}

/// A character on the roster that has a password kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Character {
    /// The game it logs in to (`GS3`).
    pub game_code: String,
    /// Its name.
    pub name: String,
    /// Its account.
    pub account: String,
}

impl Character {
    /// Whether `skip` names it: by `Name` or `GAME:Name`.
    fn skipped(&self, skip: &[String]) -> bool {
        skip.iter().any(|entry| {
            entry.eq_ignore_ascii_case(&self.name)
                || entry.eq_ignore_ascii_case(&format!("{}:{}", self.game_code, self.name))
        })
    }
}

/// Rules 3 and 4: the next character to claim for, in roster order. `busy`
/// is the accounts with a character connected; `done` says a character needs
/// nothing more today, or should wait.
#[must_use]
pub fn next<'a>(
    roster: &'a [Character],
    settings: &Settings,
    busy: &[String],
    done: impl Fn(&Character) -> bool,
) -> Option<&'a Character> {
    roster.iter().find(|c| {
        !c.skipped(&settings.skip)
            && !busy.iter().any(|a| a.eq_ignore_ascii_case(&c.account))
            && !done(c)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn character(game: &str, name: &str, account: &str) -> Character {
        Character {
            game_code: game.to_owned(),
            name: name.to_owned(),
            account: account.to_owned(),
        }
    }

    #[test]
    fn the_file_is_a_time_and_a_skip_list() {
        let s = Settings::parse("time = \"19:05\"\nskip = [\"GS3:Dicate\"]\n").unwrap();
        assert_eq!(s.minute, Some(19 * 60 + 5));
        assert_eq!(s.skip, ["GS3:Dicate"]);
        assert_eq!(Settings::parse("time = \"07:00\"").unwrap().skip.len(), 0);
        // The two switches are separate: a file may hold only the store.
        let only_store = Settings::parse("store = true").unwrap();
        assert_eq!((only_store.minute, only_store.store), (None, true));
        assert_eq!(only_store.today_now(), None);
        assert!(!Settings::parse("time = \"07:00\"").unwrap().store);
        for bad in [
            "time = \"25:00\"",
            "time = \"7\"",
            "time = \"07:00\"\nwhen = 1",
        ] {
            assert!(Settings::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_hydra_up_at_the_time_claims_at_it() {
        let set = 1_000_000;
        // Started before the time, the time not yet come: no.
        assert!(!may_claim(set, set - 1, set - 500, Duration::ZERO));
        // The time comes: yes, quiet or not.
        assert!(may_claim(set, set, set - 500, Duration::ZERO));
    }

    #[test]
    fn a_hydra_started_late_waits_for_five_quiet_minutes() {
        let set = 1_000_000;
        let started = set + 3600;
        let now = started + 60;
        assert!(!may_claim(set, now, started, Duration::from_mins(4)));
        assert!(may_claim(set, now, started, Duration::from_mins(5)));
    }

    #[test]
    fn a_busy_account_is_left_alone_and_its_other_accounts_are_not() {
        let roster = [
            character("GS3", "Nerten", "one"),
            character("GS3", "Dicate", "one"),
            character("GS3", "Monstr", "two"),
        ];
        let settings = Settings {
            minute: Some(0),
            skip: vec![],
            store: true,
        };
        let busy = ["ONE".to_owned()];
        let next = next(&roster, &settings, &busy, |_| false).unwrap();
        assert_eq!(next.name, "Monstr");
        // Nothing left when the other account's character is done.
        assert!(super::next(&roster, &settings, &busy, |c| c.name == "Monstr").is_none());
    }

    #[test]
    fn a_skipped_character_is_never_chosen() {
        let roster = [
            character("GS3", "Nerten", "one"),
            character("GS3", "Dicate", "one"),
        ];
        let settings = Settings {
            minute: Some(0),
            skip: vec!["gs3:nerten".to_owned()],
            store: true,
        };
        assert_eq!(
            next(&roster, &settings, &[], |_| false).unwrap().name,
            "Dicate"
        );
        let settings = Settings {
            minute: Some(0),
            skip: vec!["Dicate".to_owned(), "Nerten".to_owned()],
            store: true,
        };
        assert!(next(&roster, &settings, &[], |_| false).is_none());
    }

    #[test]
    fn the_set_time_is_today_on_the_players_clock() {
        let now: jiff::Zoned = "2026-10-20T21:30:00-05:00[America/Chicago]"
            .parse()
            .unwrap();
        let s = Settings::parse("time = \"19:05\"").unwrap();
        let at: jiff::Zoned = "2026-10-20T19:05:00-05:00[America/Chicago]"
            .parse()
            .unwrap();
        assert_eq!(s.today(&now), Some(at.timestamp().as_second()));
    }
}

#[cfg(test)]
mod file_tests {
    use super::*;

    #[test]
    fn the_file_is_written_and_read_back_and_taken_away() {
        let dir = std::env::temp_dir().join(format!("hydra-rewards-file-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(Settings::read(&dir).unwrap(), None);
        let settings = Settings {
            minute: Some(7 * 60 + 5),
            skip: vec!["GS3:Dicate".to_owned()],
            store: false,
        };
        Settings::write(&dir, Some(&settings)).unwrap();
        assert_eq!(Settings::read(&dir).unwrap(), Some(settings));
        Settings::write(&dir, None).unwrap();
        assert_eq!(Settings::read(&dir).unwrap(), None);
        // Taking away what is not there is no error.
        Settings::write(&dir, None).unwrap();
        // Only the store: the file keeps it. Neither switch: no file.
        let store_only = Settings {
            minute: None,
            skip: vec![],
            store: true,
        };
        Settings::write(&dir, Some(&store_only)).unwrap();
        assert_eq!(Settings::read(&dir).unwrap(), Some(store_only));
        let neither = Settings {
            minute: None,
            skip: vec![],
            store: false,
        };
        Settings::write(&dir, Some(&neither)).unwrap();
        assert_eq!(Settings::read(&dir).unwrap(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
