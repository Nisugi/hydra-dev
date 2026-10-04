//! How long the player log is kept.
//!
//! Forever unless the player says otherwise, and no cap on size. With a number
//! of days set, what is wholly older than that goes: a day-file once its day
//! is, an archive once every day in it is. Never part of an archive.
//!
//! # Never a surprise
//!
//! Retention never surprises: deletion is previewed. The same [`doomed`] that
//! [`prune`] deletes is what the *Player log* page and `.history` show the
//! player first, so what they are told is what goes. It goes at the next login,
//! not when the setting is changed.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use hydra_net::eastern;

use super::{archive, writer};

/// One file that retention removes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Doomed {
    /// Where it is.
    pub path: PathBuf,
    /// Its newest day, `YYYY-MM-DD`: every day in it is this old or older.
    pub newest: String,
    /// Its size.
    pub bytes: u64,
}

/// What [`prune`] did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pruned {
    /// The files removed, oldest first.
    pub removed: Vec<Doomed>,
    /// Archives left alone because what they hold could not be read, each
    /// with why.
    pub skipped: Vec<String>,
}

/// The first day kept when `keep_days` days are kept counting `today`
/// (`YYYY-MM-DD`, the player's date); `None` to keep everything.
///
/// `keep_days` of 0 is *forever*, as the settings page says it.
#[must_use]
pub fn first_kept(today: &str, keep_days: u32) -> Option<String> {
    if keep_days == 0 {
        return None;
    }
    let today = eastern::parse(today)?;
    Some(eastern::format(eastern::civil_from_days(
        eastern::days_from_civil(today) - i64::from(keep_days) + 1,
    )))
}

/// What keeping `keep_days` days, counting `today`, removes: every day-file
/// and archive whose newest day is before the first day kept. Oldest first.
///
/// An archive whose manifest cannot be read is left out: what it holds is
/// not known.
///
/// # Errors
///
/// A failure to read the directory.
pub fn doomed(
    root: &Path,
    character: &str,
    keep_days: u32,
    today: &str,
) -> io::Result<Vec<Doomed>> {
    survey(root, character, keep_days, today).map(|(doomed, _)| doomed)
}

/// [`doomed`], and each archive left out because it could not be read.
fn survey(
    root: &Path,
    character: &str,
    keep_days: u32,
    today: &str,
) -> io::Result<(Vec<Doomed>, Vec<String>)> {
    let mut skipped = Vec::new();
    let Some(first) = first_kept(today, keep_days) else {
        return Ok((Vec::new(), skipped));
    };
    let size = |path: &Path| fs::metadata(path).map_or(0, |m| m.len());
    let mut doomed = Vec::new();
    for path in writer::days(root, character)? {
        if let Some(day) = writer::day_of(&path).filter(|day| *day < first) {
            doomed.push(Doomed {
                bytes: size(&path),
                newest: day,
                path,
            });
        }
    }
    for path in archive::archives(root, character)? {
        let names = match archive::names(&path) {
            Ok(names) => names,
            Err(e) => {
                skipped.push(format!("{}: {e}", path.display()));
                continue;
            }
        };
        let newest = names
            .iter()
            .filter_map(|name| writer::piece(name).map(|(day, _)| day))
            .max();
        if let Some(newest) = newest.filter(|day| *day < first) {
            doomed.push(Doomed {
                bytes: size(&path),
                newest,
                path,
            });
        }
    }
    doomed.sort_by(|a, b| a.newest.cmp(&b.newest).then_with(|| a.path.cmp(&b.path)));
    Ok((doomed, skipped))
}

/// Remove what [`doomed`] names, and say what went, and what was left
/// alone: an archive that cannot be read, or a file that would not go, does
/// not stop the rest.
///
/// # Errors
///
/// A failure to list the directory.
pub fn prune(root: &Path, character: &str, keep_days: u32, today: &str) -> io::Result<Pruned> {
    let (doomed, mut skipped) = survey(root, character, keep_days, today)?;
    let mut removed = Vec::new();
    for file in doomed {
        match fs::remove_file(&file.path) {
            Ok(()) => removed.push(file),
            Err(e) => skipped.push(format!("{}: {e}", file.path.display())),
        }
    }
    Ok(Pruned { removed, skipped })
}

/// What [`doomed`] found, as one line a player reads: `nothing`, or how many
/// files, how much, and back to when.
#[must_use]
pub fn preview(doomed: &[Doomed]) -> String {
    let (Some(oldest), Some(newest)) = (doomed.first(), doomed.last()) else {
        return "Nothing is old enough to remove.".to_owned();
    };
    let bytes: u64 = doomed.iter().map(|d| d.bytes).sum();
    format!(
        "The next login removes {} file{} ({} KB), the days up to {} (the oldest {}).",
        doomed.len(),
        if doomed.len() == 1 { "" } else { "s" },
        bytes.div_ceil(1024),
        newest.newest,
        oldest.newest
    )
}
