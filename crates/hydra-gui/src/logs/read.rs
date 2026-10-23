//! The reads a log window asks for, and running one: blocking file I/O over
//! `hydra_session::player_log`, never on the window's thread.

use std::path::Path;
use std::sync::{Arc, Mutex};

use hydra_session::player_log::archive::{self, Usage};
use hydra_session::player_log::reader::{
    self, Entry, Exported, Page, Parts, Pattern, Resume, Streams, Tail,
};
use hydra_session::player_log::writer;
use hydra_session::stream_rules::Compiled;

/// A search as asked: the text, whether it is a regular expression, the
/// days it looks through, first and last (`YYYY-MM-DD`), and the tags it
/// keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Search {
    pub(crate) query: String,
    pub(crate) regex: bool,
    pub(crate) days: (String, String),
    pub(crate) streams: Streams,
}

/// One line of a day, known by its day, its stamp, its tag and its text: a
/// result picked, or the line *Show in day* went to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Hit {
    pub(crate) day: String,
    pub(crate) at: String,
    pub(crate) stream: String,
    pub(crate) text: String,
}

impl Hit {
    /// `entry`, as a hit.
    pub(crate) fn of(entry: &Entry) -> Self {
        Self {
            day: entry.day.clone(),
            at: entry.at.clone(),
            stream: entry.stream.clone(),
            text: entry.text.clone(),
        }
    }

    /// Whether `entry` is this line.
    pub(crate) fn is(&self, entry: &Entry) -> bool {
        entry.at == self.at
            && entry.stream == self.stream
            && entry.text == self.text
            && entry.day == self.day
    }
}

/// A read the window wants done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Ask {
    /// The days kept, and the disk they take.
    Days,
    /// One day's lines, and how far its files were read.
    Day(String),
    /// The lines a day being played added since it was read this far.
    More(String, Tail),
    /// A page of a search: the first, or the one after where the last
    /// stopped.
    Search(Search, Option<Resume>),
    /// The lines around a line, this many before it and after.
    Around(Hit, usize),
    /// An export of these days, `from` to `to`, of these tags, with these
    /// parts of each line.
    Export(String, String, Streams, Parts),
}

/// What a read answered.
#[derive(Clone, Debug)]
pub(crate) enum Reply {
    /// The days kept, and the disk used.
    Days(Result<(Days, Usage), String>),
    /// A day's lines, and how far its files were read.
    Day(String, Result<(Vec<Entry>, Tail), String>),
    /// The lines a day added since the read it was asked from, and how far
    /// its files are read now.
    More(String, Tail, Result<(Vec<Entry>, Tail), String>),
    /// A page of a search, with the search it answers, and whether it is a
    /// page after the first.
    Found(Search, bool, Result<Page, String>),
    /// The lines around a line, and where it is among them; `None` when its
    /// day no longer holds it.
    Around(Hit, Result<Option<(Vec<Entry>, usize)>, String>),
    /// What an export wrote.
    Exported(Result<Exported, String>),
}

/// The days kept, newest first, each with its plain size (`None`: archived).
pub(crate) type Days = Vec<(String, Option<u64>)>;

/// Where answers land for the window to take: shared with the read.
pub(crate) type Inbox = Arc<Mutex<Vec<Reply>>>;

/// Do `ask` against `character`'s log under `root`, a line written with no
/// class read back as `rules`, the stream rules now, sort it
/// (`reader::sort_again`). Blocking file I/O: never on the window's thread.
pub(crate) fn run(root: &Path, (character, rules): (&str, &Compiled), ask: Ask) -> Reply {
    let text = |e: std::io::Error| e.to_string();
    match ask {
        Ask::Days => Reply::Days(days(root, character).map_err(text)),
        Ask::Day(day) => {
            let lines = reader::read_day_from(root, character, &day, None).map_err(text);
            Reply::Day(day, sorted(lines, rules))
        }
        Ask::More(day, tail) => {
            let lines = reader::read_day_from(root, character, &day, Some(&tail)).map_err(text);
            Reply::More(day, tail, sorted(lines, rules))
        }
        Ask::Search(search, resume) => {
            let further = resume.is_some();
            let page = if search.regex {
                Pattern::regex(&search.query)
            } else {
                Pattern::literal(&search.query)
            }
            .and_then(|pattern| {
                reader::search_days(
                    root,
                    character,
                    (&pattern, &search.streams),
                    (&search.days.0, &search.days.1),
                    resume.as_ref(),
                    Some(rules),
                )
                .map_err(text)
            });
            Reply::Found(search, further, page)
        }
        Ask::Around(hit, radius) => {
            let read = reader::around(
                root,
                character,
                &hit.day,
                (&hit.at, &hit.stream, &hit.text),
                (radius, Some(rules)),
            )
            .map_err(text);
            Reply::Around(hit, read)
        }
        Ask::Export(from, to, streams, parts) => {
            let (from, to) = if from <= to { (from, to) } else { (to, from) };
            let out = reader::export_path(root, character, (&from, &to));
            Reply::Exported(
                reader::export(
                    root,
                    character,
                    (&from, &to),
                    (&streams, Some(rules)),
                    parts,
                    &out,
                )
                .map_err(text),
            )
        }
    }
}

/// A day's `lines` as `rules` sort them now, once read.
fn sorted<T>(
    lines: Result<(Vec<Entry>, T), String>,
    rules: &Compiled,
) -> Result<(Vec<Entry>, T), String> {
    lines.map(|(mut lines, tail)| {
        reader::sort_again(&mut lines, rules);
        (lines, tail)
    })
}

/// The days kept with their plain sizes, and the disk used.
fn days(root: &Path, character: &str) -> std::io::Result<(Days, Usage)> {
    let plain = writer::days(root, character)?;
    let days = reader::days(root, character)?
        .into_iter()
        .map(|day| {
            let sizes: Vec<u64> = plain
                .iter()
                .filter(|path| writer::day_of(path).as_deref() == Some(day.as_str()))
                .map(|path| std::fs::metadata(path).map_or(0, |m| m.len()))
                .collect();
            let size = (!sizes.is_empty()).then(|| sizes.iter().sum());
            (day, size)
        })
        .collect();
    Ok((days, archive::usage(root, character)?))
}
