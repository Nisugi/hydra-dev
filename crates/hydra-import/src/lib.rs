//! A recording read back into the ledger.
//!
//! A `.bytes` file is one session's wire, both directions, with the chunk
//! boundaries the live session had; a long session is several parts,
//! `-000`, `-001` and on, that concatenate to the one stream. The import
//! replays a session through the parser and the model as the session did,
//! each closed chunk's combat facts into the combat recorder and each
//! mind-state bar into the exp tracker, every row stamped by the prompt's
//! own time. Nothing is ever sent to a game.
//!
//! # Lich's logs
//!
//! Lich writes the same wire, game to client, as `.xml` files under
//! `logs\<GAME>-<Name>\`, named by when each began: `GSIV-Nisugi\2026\01\
//! xml\2026-01-03_12-28-32.xml`. The folder names the character and its
//! game (`GSIV` is Prime), and the file the stamp. Each file opens and
//! closes with a date line of Lich's own, not the game's, both left out. Lich
//! cuts a login into files by size, and only the first holds the login
//! burst: a file without one is the next part of the session before it,
//! so a hunt across the cut stays one hunt.
//!
//! # Never twice
//!
//! 1. A session imported is noted by its character and stamp, and refused
//!    the next time.
//! 2. A session whose span touches a hunt or a pulse already on file for
//!    that character, one Hydra recorded live, is refused by name.
//! 3. A pulse at a time with a total already on file is skipped.

use std::path::{Path, PathBuf};

use hydra_combat_log::Recorder;
use hydra_exp::Tracker;
use hydra_ledger::{Ledger, Row, Stamp, Who};
use hydra_model::GameState;
use hydra_protocol::{Frame, Parser};

/// What is said as the import goes.
pub type Say<'a> = dyn FnMut(String) + 'a;

/// One session's recording: its character, its stamp, and its parts in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    /// The game code the file name carries, when it does (`GS3`).
    pub game_code: Option<String>,
    /// The character's name.
    pub character: String,
    /// `YYYY-MM-DD_HH-MM-SS`, when the session began.
    pub stamp: String,
    /// Its parts, in order.
    pub parts: Vec<PathBuf>,
}

/// The sessions among `paths`: each a `.bytes` file or a folder searched
/// whole, grouped by character and stamp, oldest first.
#[must_use]
pub fn sessions(paths: &[String]) -> Vec<Session> {
    let mut files = Vec::new();
    for path in paths {
        gather(Path::new(path), &mut files);
    }
    files.sort();
    let mut sessions: Vec<Session> = Vec::new();
    for file in files {
        if let Some((game_code, character, stamp)) = name_of(&file) {
            match sessions
                .iter_mut()
                .find(|s| s.character == character && s.stamp == stamp)
            {
                Some(session) => session.parts.push(file),
                None => sessions.push(Session {
                    game_code,
                    character,
                    stamp,
                    parts: vec![file],
                }),
            }
        } else if let Some((game_code, character, stamp)) = lich_name_of(&file) {
            // A Lich file without a login burst is the next part of the
            // character's last Lich session.
            let last = sessions.iter_mut().rev().find(|s| s.character == character);
            match last {
                Some(session)
                    if session.parts.last().is_some_and(|p| is_lich(p))
                        && !opens_a_login(&file) =>
                {
                    session.parts.push(file);
                }
                _ => sessions.push(Session {
                    game_code,
                    character,
                    stamp,
                    parts: vec![file],
                }),
            }
        }
    }
    sessions.sort_by(|a, b| a.stamp.cmp(&b.stamp).then(a.character.cmp(&b.character)));
    sessions
}

fn gather(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_dir() {
        if let Ok(entries) = std::fs::read_dir(path) {
            for entry in entries.flatten() {
                gather(&entry.path(), out);
            }
        }
    } else if path.extension().is_some_and(|e| e == "bytes") || lich_name_of(path).is_some() {
        out.push(path.to_path_buf());
    }
}

/// Whether `path` is a Lich log.
fn is_lich(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "xml")
}

/// A Lich log's character, game code and stamp: `2026-01-03_12-28-32.xml`
/// under a `GSIV-Nisugi` folder is Nisugi on `GS3`, at that stamp. Lich's
/// code for Prime is `GSIV`; its others are Hydra's own.
#[must_use]
pub fn lich_name_of(path: &Path) -> Option<(Option<String>, String, String)> {
    if !is_lich(path) {
        return None;
    }
    let stamp = path.file_stem()?.to_str()?;
    // `YYYY-MM-DD_HH-MM-SS`.
    let shaped = stamp.len() == 19
        && stamp.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 | 13 | 16 => b == b'-',
            10 => b == b'_',
            _ => b.is_ascii_digit(),
        });
    if !shaped {
        return None;
    }
    let folder = path.ancestors().skip(1).find_map(|dir| {
        let name = dir.file_name()?.to_str()?;
        let (code, character) = name.split_once('-')?;
        (!code.is_empty()
            && code.bytes().all(|b| b.is_ascii_uppercase())
            && !character.is_empty()
            && character.bytes().all(|b| b.is_ascii_alphabetic()))
        .then(|| (code.to_owned(), character.to_owned()))
    })?;
    let (code, character) = folder;
    let code = if code == "GSIV" {
        "GS3".to_owned()
    } else {
        code
    };
    Some((Some(code), character, stamp.to_owned()))
}

/// Whether a Lich log holds a login's opening burst, by its first stretch.
fn opens_a_login(path: &Path) -> bool {
    use std::io::Read as _;
    let mut head = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(1 << 20).read_to_end(&mut head))
        .is_ok()
        && (find(&head, b"<settingsInfo").is_some()
            || find(&head, b"Welcome to GemStone").is_some())
}

/// Whether `line` is one of Lich's own date lines: `2026-01-03 12:28pm`
/// on top, `2026-01-03 12:28:32.521 -06:00` at the end.
fn lich_dated(line: &[u8]) -> bool {
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    line.len() > 10
        && line.len() < 40
        && line[..4].iter().all(u8::is_ascii_digit)
        && line[4] == b'-'
        && line[7] == b'-'
        && line[10] == b' '
}

/// A part's bytes as the game sent them: a Lich log without the date
/// lines Lich puts on top and at the end.
fn game_bytes<'a>(path: &Path, bytes: &'a [u8]) -> &'a [u8] {
    if !is_lich(path) {
        return bytes;
    }
    let mut body = bytes;
    if let Some(end) = body.iter().position(|b| *b == b'\n')
        && lich_dated(&body[..end])
    {
        body = &body[end + 1..];
    }
    let trimmed = body
        .iter()
        .rposition(|b| !matches!(b, b'\r' | b'\n'))
        .map_or(0, |i| i + 1);
    let start = body[..trimmed]
        .iter()
        .rposition(|b| *b == b'\n')
        .map_or(0, |i| i + 1);
    if lich_dated(&body[start..trimmed]) {
        body = &body[..start];
    }
    body
}

/// `GS3_Nisugi-2026-10-14_02-53-24-000.bytes` as its game code, character
/// and stamp; the older `Nisugi-2026-10-01_23-16-16-000.bytes` with no code.
#[must_use]
pub fn name_of(path: &Path) -> Option<(Option<String>, String, String)> {
    let name = path.file_stem()?.to_str()?;
    // `<who>-<YYYY-MM-DD_HH-MM-SS>-<part>`: the stamp is the 19 characters
    // before the part.
    let (rest, part) = name.rsplit_once('-')?;
    if part.len() != 3 || !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if rest.len() < 20 {
        return None;
    }
    let (who, stamp) = rest.split_at(rest.len() - 19);
    let who = who.strip_suffix('-')?;
    if stamp.len() != 19 || stamp.as_bytes()[10] != b'_' {
        return None;
    }
    let (game_code, character) = match who.split_once('_') {
        Some((code, name)) => (Some(code.to_owned()), name.to_owned()),
        None => (None, who.to_owned()),
    };
    Some((game_code, character, stamp.to_owned()))
}

/// The first and last prompt times in `bytes`, by their text alone, so a
/// session's span is known before anything is written.
#[must_use]
pub fn span_of(bytes: &[u8]) -> (Option<i64>, Option<i64>) {
    let needle = b"<prompt time=\"";
    let mut first = None;
    let mut last = None;
    let mut from = 0;
    while let Some(at) = find(&bytes[from..], needle) {
        let start = from + at + needle.len();
        let end = bytes[start..]
            .iter()
            .position(|b| !b.is_ascii_digit())
            .map_or(bytes.len(), |n| start + n);
        if let Ok(time) = std::str::from_utf8(&bytes[start..end])
            && let Ok(time) = time.parse::<i64>()
        {
            first = first.or(Some(time));
            last = Some(time);
        }
        from = end;
    }
    (first, last)
}

/// The instance the login burst names, by its text alone: `<app ...
/// game="Prime" ...>` says it outright; failing that, the code in
/// `<settingsInfo instance='GS3' ...>` mapped, when Hydra knows the code.
/// The wire's own code for Prime is `GS4`, which the table does not carry,
/// so the app tag comes first.
#[must_use]
pub fn instance_of(bytes: &[u8]) -> Option<String> {
    if let Some(game) = attribute_of(bytes, b"<app ", "game=")
        && !game.is_empty()
    {
        return Some(game);
    }
    attribute_of(bytes, b"<settingsInfo ", "instance=")
        .and_then(|code| hydra_net::instance(&code))
        .map(str::to_owned)
}

/// The value of `attribute` on the first tag opening with `open`.
fn attribute_of(bytes: &[u8], open: &[u8], attribute: &str) -> Option<String> {
    let at = find(bytes, open)?;
    let tag_end = find(&bytes[at..], b">")? + at;
    let tag = std::str::from_utf8(&bytes[at..tag_end]).ok()?;
    let (_, rest) = tag.split_once(attribute)?;
    let quote = rest.chars().next()?;
    let rest = &rest[quote.len_utf8()..];
    let (value, _) = rest.split_once(quote)?;
    Some(value.to_owned())
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// What an import added.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Summary {
    /// Sessions read.
    pub sessions: usize,
    /// Sessions refused: imported before, or overlapping what is on file.
    pub refused: usize,
    /// Hunts added.
    pub hunts: i64,
    /// Pulses added.
    pub pulses: i64,
    /// Login rewards found in the recordings, new or already on file.
    pub rewards: usize,
}

/// Import every session among `paths` into the ledger under `data`,
/// saying what happens to each.
///
/// # Errors
///
/// The ledger cannot be opened.
pub async fn import(data: &Path, paths: &[String], say: &mut Say<'_>) -> Result<(), String> {
    let ledger = Ledger::open(Ledger::path_in(data)).map_err(|e| e.to_string())?;
    let summary = import_into(&ledger, paths, say).await?;
    say(format!(
        "{} sessions read, {} refused: {} hunts and {} pulses added; {} login rewards found.",
        summary.sessions, summary.refused, summary.hunts, summary.pulses, summary.rewards
    ));
    Ok(())
}

/// As [`import`], into `ledger`, with what it added.
///
/// # Errors
///
/// The ledger cannot be written.
// One session at a time: its guards, its replay, its note, in order.
#[allow(clippy::too_many_lines)]
pub async fn import_into(
    ledger: &Ledger,
    paths: &[String],
    say: &mut Say<'_>,
) -> Result<Summary, String> {
    let crit = hydra_model::crit::CritTables::load()
        .map(std::sync::Arc::new)
        .ok();
    let writer = ledger.writer().map_err(|e| e.to_string())?;
    let mut summary = Summary::default();
    for session in sessions(paths) {
        let label = format!("{} {}", session.character, session.stamp);
        let mut bytes = Vec::new();
        let mut size = 0;
        for part in &session.parts {
            let read = std::fs::read(part).map_err(|e| format!("{}: {e}", part.display()))?;
            size += read.len();
            bytes.extend_from_slice(game_bytes(part, &read));
        }
        // The wire's word first; the file's name when the burst is cut off.
        let instance = instance_of(&bytes).or_else(|| {
            session
                .game_code
                .as_deref()
                .and_then(hydra_net::instance)
                .map(str::to_owned)
        });
        let Some(instance) = instance else {
            say(format!("{label}: no game named; skipped."));
            summary.refused += 1;
            continue;
        };
        let who = Who::new(instance, session.character.clone());
        // Rewards first, and whatever happens to the rest: a recording that
        // was played live is refused for its hunts and pulses, and its
        // rewards were never on file. The ledger keeps a day's reward once.
        for reward in hydra_rewards::replay::rewards(&bytes, &who) {
            summary.rewards += 1;
            writer
                .record(Row::Reward(reward))
                .await
                .map_err(|e| e.to_string())?;
        }
        let reader = ledger.reader().map_err(|e| e.to_string())?;
        if reader
            .imported(&who, &session.stamp)
            .map_err(|e| e.to_string())?
        {
            say(format!("{label}: imported before; skipped."));
            summary.refused += 1;
            continue;
        }
        let (first, last) = span_of(&bytes);
        if let (Some(first), Some(last)) = (first, last) {
            if let Some(hunt) = reader
                .hunt_overlapping(&who, first, last)
                .map_err(|e| e.to_string())?
            {
                say(format!(
                    "{label}: hunt #{hunt} on file spans the same time, recorded as it was played; skipped."
                ));
                summary.refused += 1;
                continue;
            }
            let pulses = reader
                .pulses_between(&who, first, last)
                .map_err(|e| e.to_string())?;
            if pulses > 0 {
                say(format!(
                    "{label}: {pulses} pulses on file in the same span, recorded as it was played; skipped."
                ));
                summary.refused += 1;
                continue;
            }
        }
        let known = reader.latest_snapshots(&who).map_err(|e| e.to_string())?;
        drop(reader);
        let mut recorder = Recorder::open(ledger, who.clone()).map_err(|e| e.to_string())?;
        let mut tracker = Tracker::new(who.clone());
        tracker.knows(&known);
        let added = replay(
            &bytes,
            crit.clone(),
            &mut recorder,
            &mut tracker,
            ledger,
            &writer,
            &who,
        )
        .await
        .map_err(|e| e.to_string())?;
        // On file before the session is noted as imported, and before the
        // next session's span is checked against what is on file: noted
        // first, a lost write could never be imported again.
        writer.flush().await.map_err(|e| e.to_string())?;
        let path = session
            .parts
            .first()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        ledger
            .note_import(
                &who,
                &session.stamp,
                &path,
                u64::try_from(size).unwrap_or(u64::MAX),
                (first, last),
                added,
            )
            .map_err(|e| e.to_string())?;
        say(format!(
            "{label}: {} hunts, {} pulses, {} parts.",
            added.0,
            added.1,
            session.parts.len()
        ));
        summary.sessions += 1;
        summary.hunts += added.0;
        summary.pulses += added.1;
    }
    writer.flush().await.map_err(|e| e.to_string())?;
    Ok(summary)
}

/// One session's bytes through the parser and the model, into the
/// recorders: the hunts and pulses added.
async fn replay(
    bytes: &[u8],
    crit: Option<std::sync::Arc<hydra_model::crit::CritTables>>,
    recorder: &mut Recorder,
    tracker: &mut Tracker,
    ledger: &Ledger,
    writer: &hydra_ledger::Writer,
    who: &Who,
) -> Result<(i64, i64), hydra_ledger::Error> {
    let mut parser = Parser::new();
    let mut state = GameState::default();
    if let Some(crit) = crit {
        state.combat_mut().set_crit_tables(crit);
    }
    let reader = ledger.reader()?;
    let mut hunts = 0;
    let mut pulses = 0;
    let mut last_time: Option<i64> = None;
    let mut look = false;
    let mut marked = false;
    // The same reads a live session made, so lines split across them take
    // the same path they did.
    for chunk in bytes.chunks(4096).map(Some).chain(std::iter::once(None)) {
        let frames = match chunk {
            Some(chunk) => parser.push_bytes(chunk),
            None => parser.finish(),
        };
        for frame in frames {
            match &frame {
                Frame::ProgressBar(bar) => {
                    look |= tracker.heard(bar);
                }
                Frame::Text(text) => {
                    marked |= hydra_exp::names_a_snapshot(&text.content);
                }
                Frame::Prompt { time, .. } => {
                    if let Ok(time) = time.parse::<i64>() {
                        last_time = Some(time);
                    }
                }
                _ => {}
            }
            let prompt = matches!(frame, Frame::Prompt { .. });
            state.apply(&frame);
            if !prompt {
                continue;
            }
            let now = last_time.unwrap_or(0);
            for facts in state.combat_mut().take_facts() {
                let before = recorder.hunt();
                recorder.record(&facts, now)?;
                if recorder.hunt().is_some() && recorder.hunt() != before {
                    hunts += 1;
                }
            }
            if look || marked {
                look = false;
                marked = false;
                let stamp = Stamp {
                    at: now,
                    game_time: state.game_time(),
                };
                for row in tracker.look(&state, stamp) {
                    if let Row::Pulse(pulse) = &row
                        && reader.has_pulse(who, pulse.stamp.at, pulse.exp)?
                    {
                        continue;
                    }
                    if matches!(row, Row::Pulse(_)) {
                        pulses += 1;
                    }
                    if writer.record(row).await.is_err() {
                        break;
                    }
                }
            }
        }
    }
    recorder.close()?;
    Ok((hunts, pulses))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recording_s_name_says_whose_and_when() {
        assert_eq!(
            name_of(Path::new(
                "logs/2026-10-14/GS3_Nisugi-2026-10-14_02-53-24-000.bytes"
            )),
            Some((
                Some("GS3".to_owned()),
                "Nisugi".to_owned(),
                "2026-10-14_02-53-24".to_owned()
            ))
        );
        assert_eq!(
            name_of(Path::new("Nisugi-2026-10-01_23-16-16-001.bytes")),
            Some((None, "Nisugi".to_owned(), "2026-10-01_23-16-16".to_owned()))
        );
        assert_eq!(name_of(Path::new("Nisugi-2026-10-01_23-16-16.log")), None);
        assert_eq!(name_of(Path::new("notes.bytes")), None);
    }

    #[test]
    fn a_lich_log_s_folder_and_name_say_whose_and_when() {
        let log = Path::new("E:/archive/GSIV-Nisugi/2026/01/xml/2026-01-03_12-28-32.xml");
        assert_eq!(
            lich_name_of(log),
            Some((
                Some("GS3".to_owned()),
                "Nisugi".to_owned(),
                "2026-01-03_12-28-32".to_owned()
            ))
        );
        assert_eq!(
            lich_name_of(Path::new("logs/GST-Nisugi/2026-01-03_12-28-32.xml"))
                .and_then(|(code, _, _)| code),
            Some("GST".to_owned())
        );
        assert_eq!(
            lich_name_of(Path::new("logs/GSIV-Nisugi/2026-01-03_12-28-32.log")),
            None
        );
        assert_eq!(lich_name_of(Path::new("logs/GSIV-Nisugi/notes.xml")), None);
        assert_eq!(
            lich_name_of(Path::new("loose/2026-01-03_12-28-32.xml")),
            None
        );
    }

    #[test]
    fn lich_s_date_lines_are_left_out() {
        let log = Path::new("GSIV-Nisugi/2026-01-03_12-28-32.xml");
        assert_eq!(
            game_bytes(log, b"2026-01-03 12:28pm\n<prompt time=\"1\">"),
            b"<prompt time=\"1\">"
        );
        assert_eq!(
            game_bytes(log, b"<prompt time=\"1\">\nx"),
            b"<prompt time=\"1\">\nx"
        );
        // And the closing one, timed to the millisecond.
        assert_eq!(
            game_bytes(
                log,
                b"2026-01-03 12:03pm\r\nhello\r\n2026-01-03 12:28:32.521 -06:00\r\n"
            ),
            b"hello\r\n"
        );
        let recording = Path::new("GS3_Nisugi-2026-10-14_02-53-24-000.bytes");
        assert_eq!(
            game_bytes(recording, b"2026-01-03 12:28pm\nx"),
            b"2026-01-03 12:28pm\nx"
        );
    }

    #[test]
    fn a_lich_file_without_a_login_joins_the_session_before_it() {
        let dir = std::env::temp_dir().join(format!("hydra-import-lich-{}", std::process::id()));
        let logs = dir.join("GSIV-Nisugi");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&logs).expect("a folder");
        let write = |name: &str, body: &str| std::fs::write(logs.join(name), body).expect("a file");
        write(
            "2026-01-03_12-03-33.xml",
            "2026-01-03 12:03pm\n<settingsInfo instance='GS4'/>\n",
        );
        write(
            "2026-01-03_12-28-32.xml",
            "2026-01-03 12:28pm\n<prompt time=\"1\">&gt;</prompt>\n",
        );
        write(
            "2026-01-03_13-13-53.xml",
            "2026-01-03 1:13pm\nWelcome to GemStone IV\n",
        );
        let found = sessions(&[dir.display().to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(found.len(), 2, "{found:#?}");
        assert_eq!(found[0].stamp, "2026-01-03_12-03-33");
        assert_eq!(found[0].parts.len(), 2);
        assert_eq!(found[1].stamp, "2026-01-03_13-13-53");
        assert_eq!(found[1].game_code.as_deref(), Some("GS3"));
    }

    #[test]
    fn the_span_and_the_game_are_read_off_the_bytes() {
        let bytes = b"<settingsInfo instance='GS3' crc='1'/>\n<prompt time=\"1700000000\">&gt;</prompt>\nhello\n<prompt time=\"1700000090\">&gt;</prompt>\n";
        assert_eq!(span_of(bytes), (Some(1_700_000_000), Some(1_700_000_090)));
        assert_eq!(instance_of(bytes).as_deref(), Some("Prime"));
        assert_eq!(span_of(b"nothing"), (None, None));
        // The wire's own code for Prime is GS4: the app tag says the name.
        let burst = b"<settingsInfo  client='1.0.1.28' instance='GS4'/>
<app char=\"Nisugi\" game=\"Prime\" title=\"GemStone IV: Nisugi [Prime]\"/>
";
        assert_eq!(instance_of(burst).as_deref(), Some("Prime"));
        assert_eq!(instance_of(b"<settingsInfo instance='GS4'/>"), None);
    }
}
