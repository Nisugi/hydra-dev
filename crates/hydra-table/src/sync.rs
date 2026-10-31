//! The one-time sync, and `.sync`: the reports that teach a character's
//! groups (`hydra_model`'s snapshot groups), sent to the game.
//!
//! A character's facts are kept in its file and kept current by play, so
//! the reports are sent once: the first time a character is seated with no
//! file, or with a group its file has never been taught. Every login after
//! that sends nothing. `.sync` sends them again by hand: every group, one
//! group by name, or `reset`, which drops the file first.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use hydra_model::state::character::snapshot::Group;
use hydra_session::claimant::Claimed;
use hydra_session::{Event, Notice, NoticeKind, Origin, SessionHandle};

use crate::commands::Handler;

/// How long a sync command is waited for before the next goes.
const ANSWER: Duration = Duration::from_secs(10);

/// What `.sync help` says.
const HELP: &[&str] = &[
    "sync                   send every report that teaches the character's facts again: info, skills, the PSM lists, enhancives, gemstones, society, wealth",
    "sync <group>           one group's: stats, identity, skills, psms, enhancives, gemstones, standing, currency",
    "sync reset             drop the character's stored facts, then send them all",
    "The reports are sent once on their own: the first time a character is seated with nothing stored.",
];

/// The group called `word`, as `.sync <group>` names it.
fn group_named(word: &str) -> Option<Group> {
    Group::ALL
        .into_iter()
        .find(|group| format!("{group:?}").eq_ignore_ascii_case(word))
}

/// The groups `dir`'s file for the character has never been taught: every
/// one when there is no file.
pub(crate) fn never_taught(dir: &Path, instance: &str, character: &str) -> Vec<Group> {
    match hydra_session::character_store::load(dir, instance, character) {
        Ok(snapshot) => Group::ALL
            .into_iter()
            .filter(|group| !snapshot.is_known(*group))
            .collect(),
        Err(_) => Group::ALL.to_vec(),
    }
}

/// The commands that teach `groups`, in send order, each once.
pub(crate) fn commands(groups: &[Group]) -> Vec<&'static str> {
    let mut lines: Vec<&'static str> = Vec::new();
    for group in groups {
        for command in group.sync_commands() {
            if !lines.contains(command) {
                lines.push(command);
            }
        }
    }
    lines
}

/// How long a report quiet from its first line is waited for before a
/// prompt with that line never come ends it: the session's own wait.
const UNBEGUN: Duration = Duration::from_secs(3);

/// What the first line of a sync report's answer holds, for those whose
/// first line recorded play has shown: the story shows what the game says
/// before it, a login's news among it. The rest are quiet from the line
/// written.
fn answer_start(line: &str) -> Option<&'static str> {
    Some(match line {
        "info full" => "Name: ",
        "skills full" => "Skill Name",
        "armor list all all" => "the following Armor Specializations are available",
        "cman list all all" => "the following Combat Maneuvers are available",
        "feat list all all" => "the following Feats are available",
        "shield list all all" => "the following Shield Specializations are available",
        "weapon list all all" => "the following Weapon Techniques are available",
        "ascension list all all" => "your Ascension Abilities are as follows",
        "inventory enhancive totals" => "Stats:",
        "gem list all" => "Gemstone 1:",
        "society" => "Current society status:",
        "resource" => "Health: ",
        _ => return None,
    })
}

/// Ask the game each of `lines` quietly, one after another, each answer
/// waited for before the next goes: the reports are read into the
/// character's facts and kept out of the story, which is told each stage
/// as it goes and when all are done.
async fn send_all(handle: &SessionHandle, lines: &[&str]) {
    use tokio::sync::broadcast::error::RecvError;
    let Some((_, mut events)) = handle.join().await else {
        return;
    };
    let count = lines.len();
    for (at, line) in lines.iter().enumerate() {
        handle.say(Notice::line(
            NoticeKind::Info,
            format!("Sync {}/{count}: {line}", at + 1),
        ));
        let start = answer_start(line);
        let written = match start {
            Some(start) => handle.write_quietly_from(line, Origin::Player, start).await,
            None => handle.write_quietly(line, Origin::Player).await,
        };
        if !written {
            handle.say(Notice::line(
                NoticeKind::Error,
                "Sync stopped: the connection went away.",
            ));
            return;
        }
        // The prompt after the answer ends the quiet. An answer quiet from
        // its first line is quiet only once that line has come; one whose
        // first line never comes is over at a prompt a while on. A report
        // never answered lets the next go after a while.
        let asked = tokio::time::Instant::now();
        let answered = async {
            let mut sent = false;
            let mut begun = false;
            loop {
                match events.recv().await {
                    Ok(Event::Sent { line: echoed, .. }) if echoed == *line => sent = true,
                    Ok(Event::Quiet(true)) if sent => begun = true,
                    Ok(Event::Quiet(false)) if sent && (begun || start.is_none()) => break,
                    Ok(Event::Prompt(_))
                        if sent && !begun && start.is_some() && asked.elapsed() >= UNBEGUN =>
                    {
                        break;
                    }
                    Err(RecvError::Closed) => break,
                    Ok(_) | Err(RecvError::Lagged(_)) => {}
                }
            }
        };
        let _ = tokio::time::timeout(ANSWER, answered).await;
    }
    handle.say(Notice::line(
        NoticeKind::Info,
        format!("Sync done: {count} reports read."),
    ));
}

/// The one-time sync for the character on `handle`, whose file lives under
/// `dir`: once the game has named the character, the groups its file has
/// never been taught are asked for. A file with every group taught sends
/// nothing.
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
        let Some((instance, name)) = named else {
            return;
        };
        let groups = never_taught(&dir, &instance, &name);
        if groups.is_empty() {
            return;
        }
        send_all(&handle, &commands(&groups)).await;
    });
}

/// The family: `sync`, for the character on `handle`, whose file lives
/// under `dir`.
pub(crate) fn family(handle: SessionHandle, dir: PathBuf) -> Handler {
    Arc::new(move |line: &str, _| {
        let line = line.trim();
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        if !word.eq_ignore_ascii_case("sync") {
            return None;
        }
        let rest = rest.trim().to_owned();
        if rest.eq_ignore_ascii_case("help") {
            handle.say(Notice::help_table(NoticeKind::Info, HELP).answering());
            return Some(Claimed::Done);
        }
        let groups = if rest.is_empty() || rest.eq_ignore_ascii_case("reset") {
            Group::ALL.to_vec()
        } else if let Some(group) = group_named(&rest) {
            vec![group]
        } else {
            handle.say(
                Notice::line(
                    NoticeKind::Error,
                    format!("`{rest}` is not a group; sync help lists them."),
                )
                .answering(),
            );
            return Some(Claimed::Done);
        };
        let dropping = rest.eq_ignore_ascii_case("reset");
        let handle = handle.clone();
        let dir = dir.clone();
        crate::commands::spawn(async move {
            if dropping
                && let Some(snapshot) = handle.snapshot().await
                && let (Some(instance), Some(name)) = (
                    snapshot.state.character.instance.as_deref(),
                    snapshot.state.character.name.as_deref(),
                )
                && let Some(path) = hydra_session::character_store::store_path(&dir, instance, name)
                && let Err(why) = std::fs::remove_file(&path)
                && why.kind() != std::io::ErrorKind::NotFound
            {
                handle.say(
                    Notice::line(
                        NoticeKind::Error,
                        format!("{} not dropped: {why}", path.display()),
                    )
                    .answering(),
                );
                return;
            }
            send_all(&handle, &commands(&groups)).await;
        });
        Some(Claimed::Done)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each PSM list's answer begins where the game names its category, as
    /// the model reads that heading; the other reports sent have the start
    /// recorded play showed, or none.
    #[test]
    fn a_reports_answer_starts_at_its_first_line() {
        use hydra_model::state::character::vocabulary::PsmCategory;
        for category in PsmCategory::ALL {
            let line = format!("{} list all all", category.as_str());
            assert_eq!(
                answer_start(&line).map(str::to_owned),
                Some(format!(
                    "the following {} are available",
                    category.heading()
                )),
                "{line}"
            );
        }
        assert_eq!(answer_start("society"), Some("Current society status:"));
        assert_eq!(answer_start("warcry"), None, "never recorded");
    }
    use hydra_model::state::character::snapshot::CharacterSnapshot;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hydra-sync-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// No file: every group. A file: only the groups it was never taught.
    #[test]
    fn the_groups_never_taught_are_every_one_without_a_file_and_the_rest_with_one() {
        let dir = scratch("never");
        assert_eq!(never_taught(&dir, "Prime", "Nisugi"), Group::ALL.to_vec());
        let mut snapshot = CharacterSnapshot::new("Prime", "Nisugi");
        let now = std::time::SystemTime::now();
        for group in Group::ALL {
            if group != Group::Gemstones && group != Group::Currency {
                snapshot.touch(group, now);
            }
        }
        hydra_session::character_store::save(&dir, &snapshot).expect("saved");
        assert_eq!(
            never_taught(&dir, "Prime", "Nisugi"),
            [Group::Gemstones, Group::Currency]
        );
        assert_eq!(
            commands(&[Group::Gemstones, Group::Currency]),
            ["gem list all", "wealth", "tickets"]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Stats and identity share `info full`, sent once; a group is named
    /// by its word, any case.
    #[test]
    fn the_commands_are_each_sent_once_and_a_group_is_named_by_its_word() {
        let all = commands(&Group::ALL);
        assert_eq!(all.iter().filter(|c| **c == "info full").count(), 1);
        assert!(all.contains(&"gem list all"));
        assert_eq!(group_named("Gemstones"), Some(Group::Gemstones));
        assert_eq!(group_named("psms"), Some(Group::Psms));
        assert_eq!(group_named("loot"), None);
    }
}
