//! The survey's log: JSON Lines, append-only, one file per run, every
//! record stamped with the run, the time, the server and the character.
//!
//! Four kinds of record. A `room` is written once, on the first arrival:
//! what the game states about it, and what the verbs asked there said in
//! their own fields. A `verb` is one line asked and its reply verbatim. An
//! `edge` is one exit walked: where it led, or how it was refused. An
//! `event` is a death, a heal, a resume or a stop. The log is the survey's
//! only memory: a run resumes by reading it back.

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// A survey's own id for a room: `s1`, `s2`, ...
pub type Sid = String;

/// One record, with what every record carries.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    /// The run's stamp, the file's.
    pub run: String,
    /// When, as the wall clock reads, RFC 3339.
    pub t: String,
    /// The game instance: `GST`, `GS3`.
    pub server: String,
    /// The character.
    #[serde(rename = "char")]
    pub character: String,
    /// The record itself.
    #[serde(flatten)]
    pub body: Body,
}

/// What a record says, by its kind.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Body {
    /// A room on its first arrival.
    Room(Box<RoomRecord>),
    /// A verb asked in a room, and its reply.
    Verb(VerbRecord),
    /// An exit walked from a room.
    Edge(EdgeRecord),
    /// Something that happened to the walk.
    Event(EventRecord),
}

/// A room as first seen.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RoomRecord {
    /// The survey's id.
    pub sid: Sid,
    /// `<nav rm=>` exactly as given; `None` for a bare `<nav/>`.
    pub uid: Option<String>,
    /// The room's title, as the window subtitle gives it.
    pub title: String,
    /// The `room desc` component only.
    pub desc: String,
    /// The "Obvious exits/paths" line.
    pub paths: String,
    /// The compass's direction tokens.
    pub compass: Vec<String>,
    /// Every command the survey will try from here: the compass, then
    /// `go <noun>` for what `anal room`, SENSE and the room's objects
    /// name as ways out.
    pub exits: Vec<String>,
    /// `<roommeta>` as a raw attribute map.
    pub roommeta: BTreeMap<String, String>,
    /// How the room was reached; `None` for the starting room.
    pub via: Option<Via>,
    /// A first guess at where it lies on the survey's own grid.
    pub pos: Option<[i32; 3]>,
    /// From a Ranger's SENSE: the climate as the game words it.
    pub climate: Option<String>,
    /// From a Ranger's SENSE: the terrain as the game words it.
    pub terrain: Option<String>,
    /// From a Ranger's SENSE: the animals whose signs are about.
    pub animals: Vec<String>,
    /// From a Ranger's SENSE: what circles overhead.
    pub overhead: Option<String>,
    /// From a Ranger's SENSE: the exit it tacks on.
    pub sensed_exit: Option<String>,
    /// From a Ranger's TRACK AREA: the creatures that have been about.
    #[serde(default)]
    pub tracked: Vec<String>,
    /// From LOCATION: the name the game guesses.
    pub location: Option<String>,
}

/// The exit a room was reached by.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Via {
    /// The room left.
    pub from: Sid,
    /// The command sent.
    pub cmd: String,
}

/// A verb asked, and its reply.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VerbRecord {
    /// Where.
    pub sid: Sid,
    /// The line as sent.
    pub verb: String,
    /// The reply, verbatim.
    pub lines: Vec<String>,
    /// Seconds of roundtime it cost.
    pub rt: Option<u32>,
    /// Seconds of cast roundtime it cost.
    pub cast_rt: Option<u32>,
    /// A prompt closed the reply; `false` when the wait ran out first.
    pub prompt_closed: bool,
}

/// An exit walked.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EdgeRecord {
    /// The room left.
    pub from: Sid,
    /// The command sent.
    pub cmd: String,
    /// The room arrived in, the same room when nothing happened, or `None`
    /// when refused.
    pub to: Option<Sid>,
    /// Seconds of roundtime it cost.
    pub rt: Option<u32>,
    /// The compass token when `cmd` is a direction.
    pub dir: Option<String>,
    /// How it went.
    pub result: EdgeResult,
    /// The game's lines: the refusal, or what came with the arrival.
    pub lines: Vec<String>,
}

/// How an exit went.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EdgeResult {
    /// The character arrived somewhere.
    #[default]
    Arrived,
    /// The game refused it.
    Failed,
    /// Nothing happened and nothing was refused.
    Stayed,
}

/// Something that happened to the walk.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventRecord {
    /// Where.
    pub sid: Sid,
    /// What.
    pub what: Happening,
}

/// What can happen to the walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Happening {
    /// The character died.
    Died,
    /// `healme` brought it back.
    Healed,
    /// A run was resumed from this log.
    Resumed,
    /// The walk stopped, told to or done.
    Stopped,
}

/// The file name of a run: `survey-<character>-<stamp>.jsonl`.
#[must_use]
pub fn file_name(character: &str, stamp: &str) -> String {
    format!("survey-{}-{stamp}.jsonl", character.to_lowercase())
}

/// A stamp for a run starting now: `YYYYMMDD-HHMMSS`.
#[must_use]
pub fn stamp_now() -> String {
    let now = jiff::Zoned::now();
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        now.year(),
        now.month(),
        now.day(),
        now.hour(),
        now.minute(),
        now.second()
    )
}

/// The time on a record, now.
#[must_use]
pub fn time_now() -> String {
    jiff::Timestamp::now().to_string()
}

/// The newest run file of `character` in `dir`, if any.
#[must_use]
pub fn newest(dir: &Path, character: &str) -> Option<PathBuf> {
    let prefix = format!("survey-{}-", character.to_lowercase());
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    name.starts_with(&prefix)
                        && std::path::Path::new(name)
                            .extension()
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("jsonl"))
                })
        })
        .collect();
    found.sort();
    found.pop()
}

/// The records of a run file, in order. A line that does not parse is
/// skipped: the log is append-only, and a cut-off last line is expected.
///
/// # Errors
///
/// The file cannot be read.
pub fn read(path: &Path) -> Result<Vec<Record>, String> {
    let file = File::open(path).map_err(|why| format!("{}: {why}", path.display()))?;
    Ok(BufReader::new(file)
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str(&line).ok())
        .collect())
}

/// A run's file, written to as the walk goes.
pub struct Log {
    file: File,
    path: PathBuf,
    run: String,
    server: String,
    character: String,
}

impl Log {
    /// Open `path` for appending, or create it, for a run stamped `run`.
    ///
    /// # Errors
    ///
    /// The file cannot be opened.
    pub fn open(
        path: PathBuf,
        run: String,
        server: String,
        character: String,
    ) -> Result<Self, String> {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|why| format!("{}: {why}", path.display()))?;
        Ok(Self {
            file,
            path,
            run,
            server,
            character,
        })
    }

    /// Where it is written.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The run's stamp.
    #[must_use]
    pub fn run(&self) -> &str {
        &self.run
    }

    /// Append one record, flushed at once: a stop or a crash loses nothing
    /// before it.
    ///
    /// # Errors
    ///
    /// The file cannot be written.
    pub fn write(&mut self, body: Body) -> Result<(), String> {
        let record = Record {
            run: self.run.clone(),
            t: time_now(),
            server: self.server.clone(),
            character: self.character.clone(),
            body,
        };
        let mut line = serde_json::to_string(&record).map_err(|why| why.to_string())?;
        line.push('\n');
        self.file
            .write_all(line.as_bytes())
            .and_then(|()| self.file.flush())
            .map_err(|why| format!("{}: {why}", self.path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every kind of record round-trips through a file, and a cut-off last
    /// line is skipped rather than failing the read.
    #[test]
    fn records_round_trip_and_a_cut_line_is_skipped() {
        let dir = std::env::temp_dir().join(format!("hydra-survey-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("made");
        let path = dir.join(file_name("Nisugi", "20261008-120000"));
        let mut log = Log::open(
            path.clone(),
            "20261008-120000".to_owned(),
            "GST".to_owned(),
            "Nisugi".to_owned(),
        )
        .expect("opened");
        let room = RoomRecord {
            sid: "s1".to_owned(),
            uid: Some("2022626".to_owned()),
            title: "[Emberthorn Refuge, Glade]".to_owned(),
            desc: "Sunlight filters through.".to_owned(),
            paths: "Obvious paths: out".to_owned(),
            compass: vec!["out".to_owned()],
            roommeta: BTreeMap::from([("inside".to_owned(), "0".to_owned())]),
            via: None,
            pos: Some([0, 0, 0]),
            animals: vec!["lop-eared sable tigrina".to_owned()],
            ..RoomRecord::default()
        };
        log.write(Body::Room(Box::new(room.clone())))
            .expect("written");
        log.write(Body::Verb(VerbRecord {
            sid: "s1".to_owned(),
            verb: "splash".to_owned(),
            lines: vec!["You just splashed yourself!".to_owned()],
            rt: None,
            cast_rt: None,
            prompt_closed: true,
        }))
        .expect("written");
        log.write(Body::Edge(EdgeRecord {
            from: "s1".to_owned(),
            cmd: "out".to_owned(),
            to: Some("s2".to_owned()),
            rt: None,
            dir: Some("out".to_owned()),
            result: EdgeResult::Arrived,
            lines: Vec::new(),
        }))
        .expect("written");
        log.write(Body::Event(EventRecord {
            sid: "s2".to_owned(),
            what: Happening::Stopped,
        }))
        .expect("written");
        drop(log);
        let mut file = OpenOptions::new().append(true).open(&path).expect("opened");
        file.write_all(b"{\"kind\":\"room\",\"run\":\"x")
            .expect("cut");
        drop(file);
        let records = read(&path).expect("read");
        assert_eq!(records.len(), 4, "{records:#?}");
        assert_eq!(records[0].body, Body::Room(Box::new(room)));
        assert_eq!(records[0].server, "GST");
        assert!(matches!(&records[2].body, Body::Edge(edge) if edge.result == EdgeResult::Arrived));
        let text = std::fs::read_to_string(&path).expect("text");
        assert!(text.contains("\"kind\":\"edge\""), "{text}");
        assert!(text.contains("\"char\":\"Nisugi\""), "{text}");
        assert_eq!(newest(&dir, "nisugi"), Some(path));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
