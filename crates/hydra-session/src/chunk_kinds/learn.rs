//! The chunk kinds learned again from the recordings: every `.bytes` file
//! under the logs folder replayed through the parser, the model and the
//! player log's feed as a session plays them, each chunk the readers know
//! counted (`hydra chunks learn`).
//!
//! A recording keeps every command sent, whoever sent it, so each chunk's
//! cause is found as it was live. Each game's table is learned afresh and
//! written over the one before: the counts are what the recordings say,
//! never a recording counted twice. The player's marks are not touched.

use std::path::{Path, PathBuf};

use hydra_model::GameState;
use hydra_protocol::Parser;
use hydra_protocol::frame::Frame;

use super::{Shared, Table};
use crate::player_log::feed::{Capture, Chunk, Feed};
use crate::stream_rules::StreamRules;

/// What a learning of one game read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Learned {
    /// The game, as its table is named: `Prime`.
    pub game: String,
    /// The recordings read.
    pub files: usize,
    /// The chunks closed.
    pub chunks: u64,
    /// The sentences its table counts now.
    pub sentences: usize,
}

/// Every game's table in `data` learned afresh from the recordings under
/// `logs`, the logs folder, sorted by `rules`; each written. `say` is told
/// each recording as it is read.
///
/// # Errors
///
/// The logs could not be listed, or a table could not be written.
pub fn learn(
    logs: &Path,
    data: &Path,
    rules: &StreamRules,
    say: &mut dyn FnMut(&str),
) -> Result<Vec<Learned>, String> {
    let mut games: Vec<(&'static str, Vec<PathBuf>)> = Vec::new();
    for file in recordings(logs)? {
        let Some(game) = game_of(&file) else {
            continue;
        };
        match games.iter_mut().find(|(had, _)| *had == game) {
            Some((_, files)) => files.push(file),
            None => games.push((game, vec![file])),
        }
    }
    let mut learned = Vec::new();
    for (game, files) in games {
        let table: Shared = std::sync::Arc::new(std::sync::Mutex::new(Table {
            path: Some(super::path(data, game)),
            marks: Table::read(data, game).marks,
            ..Table::default()
        }));
        let mut chunks = 0;
        for file in &files {
            let bytes = std::fs::read(file).map_err(|why| format!("{}: {why}", file.display()))?;
            let closed = replay(&bytes, rules, &table);
            chunks += closed;
            say(&format!("{}: {closed} chunks", file.display()));
        }
        let mut table = super::lock(&table);
        table.dirty = true;
        table.save()?;
        learned.push(Learned {
            game: game.to_owned(),
            files: files.len(),
            chunks,
            sentences: table.len(),
        });
    }
    Ok(learned)
}

/// One recording's bytes through the parser, the model and a feed that
/// counts into `table`: how many chunks closed.
#[must_use]
pub fn replay(bytes: &[u8], rules: &StreamRules, table: &Shared) -> u64 {
    let mut parser = Parser::new();
    let mut state = GameState::default();
    let mut feed = Feed::new(None, Capture::default(), rules.clone());
    feed.learn_into(std::sync::Arc::clone(table));
    let mut chunks = 0;
    // The same reads a live session made, so lines split across them take
    // the same path they did.
    for read in bytes.chunks(4096).map(Some).chain(std::iter::once(None)) {
        let frames = match read {
            Some(read) => parser.push_bytes(read),
            None => parser.finish(),
        };
        for frame in frames {
            if let Frame::ClientCommand { command } = &frame {
                feed.command(command, crate::Origin::Player);
                continue;
            }
            feed.frame(&frame);
            if !state.apply(&frame) {
                continue;
            }
            let facts = state.combat_mut().take_facts();
            let chunk = Chunk {
                fighting: crate::stream_rules::fought(&facts),
                hostile: state.creatures().targets().next().is_some(),
                looted: state
                    .loot
                    .events()
                    .iter()
                    .any(hydra_model::state::loot::LootEvent::is_search_or_skin),
                ours: crate::stream_rules::ours(&facts),
            };
            let marks: Vec<_> = facts
                .iter()
                .flat_map(|facts| facts.marks.iter().cloned())
                .collect();
            feed.close(chunk, &marks);
            let _ = state.loot.take_events();
            let _ = feed.take_sorted();
            let _ = feed.take_noticed();
            chunks += 1;
        }
    }
    chunks
}

/// Every `.bytes` file in the folders of `logs`, a folder a day, in order.
fn recordings(logs: &Path) -> Result<Vec<PathBuf>, String> {
    let listed = |dir: &Path| -> Result<Vec<PathBuf>, String> {
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(why) => return Err(format!("{}: {why}", dir.display())),
        };
        let mut paths: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .collect();
        paths.sort();
        Ok(paths)
    };
    let mut files = Vec::new();
    for day in listed(logs)?.into_iter().filter(|path| path.is_dir()) {
        files.extend(
            listed(&day)?
                .into_iter()
                .filter(|path| path.extension().is_some_and(|ext| ext == "bytes")),
        );
    }
    Ok(files)
}

/// The game a recording is of, by the code its name begins with:
/// `GS3_Nisugi-...bytes` is Prime's. `None` for one with no code.
fn game_of(file: &Path) -> Option<&'static str> {
    let name = file.file_name()?.to_str()?;
    let (code, _) = name.split_once('_')?;
    hydra_net::instance(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recording_is_of_the_game_its_name_begins_with() {
        assert_eq!(
            game_of(Path::new("GS3_Nisugi-2026-10-29_00-16-27-000.bytes")),
            Some("Prime")
        );
        assert_eq!(
            game_of(Path::new("GST_Nisugi-2026-10-29_00-16-27-000.bytes")),
            Some("Test")
        );
        assert_eq!(
            game_of(Path::new("Nisugi-2026-10-01_23-16-16-000.bytes")),
            None
        );
    }

    #[test]
    fn a_recordings_fights_are_counted_by_the_sentences_in_them() {
        let wire = concat!(
            "<!-- CLIENT --><c>look<!-- ENDCLIENT -->\n",
            "<style id=\"roomName\" />[Town Square]\n",
            "<style id=\"\"/>Obvious paths: north\n",
            "<prompt time=\"1700000000\">&gt;</prompt>\n",
        );
        let table: Shared = std::sync::Arc::new(std::sync::Mutex::new(Table::default()));
        let chunks = replay(wire.as_bytes(), &StreamRules::default(), &table);
        assert_eq!(chunks, 1);
        let table = super::super::lock(&table);
        assert_eq!(
            table.tally(&super::super::sentence("Obvious paths: north", &[])),
            super::super::Tally {
                other: 1,
                ..super::super::Tally::default()
            },
            "a look's answer is something else's"
        );
    }
}
