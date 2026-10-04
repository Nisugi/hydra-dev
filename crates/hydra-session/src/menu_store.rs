//! The learned menu dictionary on disk: one supplemental TSV for every
//! character, beside the table Hydra ships.
//!
//! Nothing prunes it: a save writes only rows the shipped table lacks, so a
//! release that absorbs them empties the file at the next push anyway.
//!
//! # One file, rewritten whole
//!
//! The file is global: every character gets the same command list. When another
//! push comes in, the file is rewritten with the existing rows plus the new,
//! under the new timestamp. A coordinate's meaning is a fact about the game,
//! and every character receives the same push, so the file is one and always
//! *is* the answer: load, merge the push, write back.
//!
//! # Written the moment a push arrives
//!
//! The server pushes `<cmdlist>` when it decides the client is behind, not
//! on every connection, so a crash must not lose one. A push is rare (once
//! in a month of logs, measured), so the write costs nothing.
//!
//! # Read when a session starts
//!
//! A session starts from the file, so a learned row helps every session
//! after the one that heard it, not only that one.
//!
//! # The shipped table's format
//!
//! `coord label command category` under that header, as
//! `hydra-model/data/menu_commands.tsv`, so folding the file back into the
//! shipped table is a concatenate and sort. The version is a leading
//! `# cmdtimestamp` comment.

use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};

use hydra_model::{LearnedCommands, MenuCommand};

/// The supplemental dictionary's name in the data folder.
pub const FILE_NAME: &str = "menu_commands_learned.tsv";

/// The header, the shipped table's.
const HEADER: &str = "coord\tlabel\tcommand\tcategory";

/// The version comment's start.
const VERSION_PREFIX: &str = "# cmdtimestamp\t";

/// Where the dictionary is kept in `dir`.
#[must_use]
pub fn store_path(dir: &Path) -> PathBuf {
    dir.join(FILE_NAME)
}

/// The dictionary kept in `dir`; empty when there is none, which is the
/// ordinary state of an install whose shipped table is current. A row that
/// cannot be looked up -- too few columns, no coordinate -- is skipped
/// rather than the whole file refused.
///
/// # Errors
///
/// The file is there and cannot be read.
pub fn load(dir: &Path) -> io::Result<LearnedCommands> {
    match std::fs::read_to_string(store_path(dir)) {
        Ok(text) => Ok(parse(&text)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(LearnedCommands::default()),
        Err(err) => Err(err),
    }
}

fn parse(text: &str) -> LearnedCommands {
    let mut learned = LearnedCommands::default();
    let mut rows = Vec::new();
    for line in text.lines() {
        if let Some(version) = line.strip_prefix(VERSION_PREFIX) {
            learned.set_version(version.trim());
            continue;
        }
        if line.starts_with('#') || line.is_empty() || line == HEADER {
            continue;
        }
        let mut cols = line.split('\t');
        let (Some(coord), Some(label), Some(command), Some(category)) =
            (cols.next(), cols.next(), cols.next(), cols.next())
        else {
            continue;
        };
        if coord.is_empty() {
            continue;
        }
        rows.push(MenuCommand {
            coord: coord.to_owned(),
            label: label.to_owned(),
            command: command.to_owned(),
            category: category.to_owned(),
        });
    }
    learned.absorb(&rows);
    learned
}

/// The text of `learned` as kept: its version, the header, and the rows the
/// shipped table does not already hold.
fn text(learned: &LearnedCommands) -> String {
    let mut text = String::new();
    if let Some(version) = learned.version() {
        text.push_str(VERSION_PREFIX);
        text.push_str(version);
        text.push('\n');
    }
    text.push_str(HEADER);
    text.push('\n');
    for row in learned.novel() {
        let _ = writeln!(
            text,
            "{}\t{}\t{}\t{}",
            row.coord, row.label, row.command, row.category
        );
    }
    text
}

/// Fold `session`'s rows -- what one push taught -- into the file in `dir`:
/// load, merge, write back, its version winning, with no other change to the
/// file made meanwhile ([`crate::store::changing`]). `None` when nothing is
/// novel, and
/// then **no file is left**: a server that restores a command to its shipped
/// value must not have the old override come back after a restart.
///
/// # Errors
///
/// The file cannot be read, written or removed.
pub fn merge_and_save(dir: &Path, session: &LearnedCommands) -> io::Result<Option<PathBuf>> {
    crate::store::changing(&store_path(dir), || merge_and_save_now(dir, session))
}

fn merge_and_save_now(dir: &Path, session: &LearnedCommands) -> io::Result<Option<PathBuf>> {
    let mut merged = load(dir)?;
    let rows: Vec<MenuCommand> = session.all().cloned().collect();
    merged.absorb(&rows);
    if let Some(version) = session.version() {
        merged.set_version(version);
    }
    let path = store_path(dir);
    if merged.novel().next().is_none() {
        return match std::fs::remove_file(&path) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
            _ => Ok(None),
        };
    }
    crate::store::save_bytes(dir, &path, text(&merged).as_bytes())?;
    Ok(Some(path))
}

/// `learned`, a session's, with the rows kept in `dir` under it: what the
/// session heard wins over what the file says, and the file's version stands
/// until the session hears one.
///
/// # Errors
///
/// As [`load`].
pub fn underlay(dir: &Path, learned: &mut LearnedCommands) -> io::Result<()> {
    let mut kept = load(dir)?;
    let heard: Vec<MenuCommand> = learned.all().cloned().collect();
    kept.absorb(&heard);
    if let Some(version) = learned.version() {
        kept.set_version(version);
    }
    *learned = kept;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hydra-menu-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// A row the shipped table does not hold.
    fn novel(coord: &str, command: &str) -> MenuCommand {
        MenuCommand {
            coord: coord.to_owned(),
            label: "test".to_owned(),
            command: command.to_owned(),
            category: "test".to_owned(),
        }
    }

    fn learned(rows: &[MenuCommand], version: Option<&str>) -> LearnedCommands {
        let mut learned = LearnedCommands::default();
        learned.absorb(rows);
        if let Some(version) = version {
            learned.set_version(version);
        }
        learned
    }

    #[test]
    fn a_push_is_kept_merged_and_read_back() {
        let dir = scratch("merge");
        assert!(load(&dir).expect("none is empty").is_empty());
        let first = learned(&[novel("zz1", "poke @")], Some("1"));
        assert!(merge_and_save(&dir, &first).expect("saved").is_some());
        let second = learned(&[novel("zz2", "prod @")], Some("2"));
        merge_and_save(&dir, &second).expect("saved");
        let read = load(&dir).expect("read");
        assert_eq!(read.version(), Some("2"));
        assert_eq!(
            read.entry("zz1").map(|row| row.command.as_str()),
            Some("poke @")
        );
        assert_eq!(
            read.entry("zz2").map(|row| row.command.as_str()),
            Some("prod @")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The server restoring a command to its shipped value takes the
    /// override away, and the file with it.
    #[test]
    fn nothing_novel_leaves_no_file() {
        let dir = scratch("empty");
        let shipped = hydra_model::MenuCommands::get()
            .entry("2524,1541")
            .cloned()
            .expect("a shipped row");
        let overridden = novel(&shipped.coord, "ambush differently #");
        merge_and_save(&dir, &learned(&[overridden], None)).expect("saved");
        assert!(store_path(&dir).exists());
        assert_eq!(
            merge_and_save(&dir, &learned(&[shipped], Some("3"))).expect("ran"),
            None
        );
        assert!(!store_path(&dir).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_bad_row_is_skipped_and_the_rest_read() {
        let read = parse(
            "# cmdtimestamp\t9\ncoord\tlabel\tcommand\tcategory\nshort\trow\n\tno\tcoord\there\nzz1\tl\tpoke @\tc\n",
        );
        assert_eq!(read.version(), Some("9"));
        assert_eq!(read.len(), 1);
    }

    /// What the session heard stands over the file; the file fills the rest.
    #[test]
    fn a_session_starts_from_the_file_under_what_it_heard() {
        let dir = scratch("underlay");
        merge_and_save(
            &dir,
            &learned(&[novel("zz1", "old @"), novel("zz2", "kept @")], Some("1")),
        )
        .expect("saved");
        let mut session = learned(&[novel("zz1", "new @")], None);
        underlay(&dir, &mut session).expect("read");
        assert_eq!(
            session.entry("zz1").map(|row| row.command.as_str()),
            Some("new @")
        );
        assert_eq!(
            session.entry("zz2").map(|row| row.command.as_str()),
            Some("kept @")
        );
        assert_eq!(session.version(), Some("1"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
