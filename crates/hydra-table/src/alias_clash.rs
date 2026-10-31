//! An alias named like one of Hydra's commands, told once: a trigger that
//! is the command symbol and a command's word (`.go2`) runs in place of the
//! command, as it did before the command was there. When a character is in,
//! each such alias it has that it was not yet told of is said, and kept as
//! told in the data folder, so a Hydra that brings a new command says which
//! alias now stands in its way, once.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use hydra_session::{Notice, NoticeKind, SessionHandle};

/// The told clashes' file in the data folder: a character's key and a
/// trigger, a tab between, a line each.
const FILE: &str = "alias_clashes.txt";

/// When the character on `handle` is in, say each alias of its, from the
/// data folder `dir`, that clashes and was not said before.
pub(crate) fn start(handle: &SessionHandle, dir: PathBuf) {
    let handle = handle.clone();
    crate::commands::spawn(async move {
        let Some((snapshot, mut events)) = handle.join().await else {
            return;
        };
        let mut named = snapshot
            .state
            .character
            .instance
            .clone()
            .zip(snapshot.state.character.name.clone());
        // Seated before the login burst named the character: wait for it.
        while named.is_none() {
            match events.recv().await {
                Ok(event) if event.ends() => return,
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
            }
            let Some(snapshot) = handle.snapshot().await else {
                return;
            };
            named = snapshot
                .state
                .character
                .instance
                .clone()
                .zip(snapshot.state.character.name.clone());
        }
        let (Some((instance, name)), Some(symbol)) = (named, handle.symbol()) else {
            return;
        };
        let key = hydra_session::alias::character(&instance, &name);
        let Ok(file) = hydra_session::alias::AliasFile::load(&dir) else {
            return;
        };
        let clashes = file.clashes(&key, symbol, &crate::commands::words());
        let mut told = told(&dir);
        let fresh: Vec<String> = clashes
            .into_iter()
            .filter(|trigger| told.insert((key.clone(), trigger.to_ascii_lowercase())))
            .collect();
        if fresh.is_empty() {
            return;
        }
        for trigger in &fresh {
            handle.say(Notice::line(
                NoticeKind::Info,
                format!(
                    "{trigger} is now one of Hydra's commands too; your alias still runs \
                     when it is typed. Rename the alias for Hydra's {trigger}."
                ),
            ));
        }
        keep(&dir, &told);
    });
}

/// The clashes told so far: a character's key and a trigger, lower case.
fn told(dir: &Path) -> BTreeSet<(String, String)> {
    std::fs::read_to_string(dir.join(FILE))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .map(|(key, trigger)| (key.to_owned(), trigger.to_ascii_lowercase()))
        .collect()
}

/// Keep `told` as the told clashes; a file that cannot be written is told
/// again at the next login.
fn keep(dir: &Path, told: &BTreeSet<(String, String)>) {
    let text = told.iter().fold(String::new(), |mut text, (key, trigger)| {
        let _ = writeln!(text, "{key}\t{trigger}");
        text
    });
    let _ = std::fs::write(dir.join(FILE), text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn told_clashes_read_back_as_kept() {
        let dir = std::env::temp_dir().join(format!("hydra-alias-clash-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut set = BTreeSet::new();
        set.insert(("Prime_Ashryn".to_owned(), ".go2".to_owned()));
        keep(&dir, &set);
        assert_eq!(told(&dir), set);
        assert!(told(&dir.join("none")).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
