//! The player log's reader.
//!
//! Day listing, the tail, a time window, and literal or regex search, over the
//! files [`super::writer`] leaves:
//! `<root>/player/<character>/<character>_<day>.log`, one
//! [`format_line`](super::writer::format_line) per line.
//!
//! # Off the actor, always
//!
//! Every function here is plain blocking file I/O and touches no session state.
//! One task owns every session's socket, so a synchronous multi-file scan there
//! would freeze EVERY connected character at once. A caller in async code runs
//! these on a blocking task, and asks the writer to flush first
//! ([`PlayerLog::flush`](super::PlayerLog::flush)), or a search of the live
//! session misses its last second.
//!
//! # A time window is a time window
//!
//! [`window`] compares stamps; it never counts lines back from the end.
//! A window approximated by a line count falls short: an 8,000-line tail
//! reaches back 6.2 minutes of a requested 11 when a busy character logs ~820
//! lines a minute. The stamp is `HH:MM:SS.mmm`, fixed width, so within a day
//! text order IS time order, and the day is the file's.
//!
//! # Bounded
//!
//! At most [`MAX_HITS`] lines come back from any read, and at most [`MAX_DAYS`]
//! files are opened by one. A read that stopped at the cap says so
//! ([`Found::more`]).
//!
//! # Plain or archived, one day
//!
//! A day is read from wherever its files are: plain `.log` files, or members
//! of a month's or a week's archive ([`super::archive`]). Only
//! [`days`] and [`read_day`] know there is a difference.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;

use hydra_net::eastern::{self, Date};

use super::archive::{self, Archive};
use super::writer;
use crate::stream_rules::{Compiled, Line};

/// The most lines one read returns.
pub const MAX_HITS: usize = 1000;

/// The most day-files one read opens: a year, and a leap day.
pub const MAX_DAYS: usize = 366;

/// A moment in the log: the day's file and the stamp within it.
///
/// Ordered as the files are, day then stamp, both compared as text; that is
/// right because both are fixed width (`YYYY-MM-DD`, `HH:MM:SS.mmm`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moment {
    /// `YYYY-MM-DD`.
    pub day: String,
    /// `HH:MM:SS.mmm`, or any prefix of it: `06:47` is the start of that
    /// minute, since a shorter string sorts before every longer one it begins.
    pub at: String,
}

impl Moment {
    /// The moment `at` on `day`.
    #[must_use]
    pub fn new(day: impl Into<String>, at: impl Into<String>) -> Self {
        Self {
            day: day.into(),
            at: at.into(),
        }
    }
}

/// One line read back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The day of the file it was in, `YYYY-MM-DD`.
    pub day: String,
    /// When it arrived, `HH:MM:SS.mmm`.
    pub at: String,
    /// Its tag: `main`, `thoughts`, `cmd`, `hydra`, `main/combat`.
    pub stream: String,
    /// What it said.
    pub text: String,
    /// Its links, by where they sit in `text`.
    pub links: Vec<super::LogLink>,
}

impl Entry {
    fn after_or_at(&self, moment: &Moment) -> bool {
        (self.day.as_str(), self.at.as_str()) >= (moment.day.as_str(), moment.at.as_str())
    }

    fn before(&self, moment: &Moment) -> bool {
        (self.day.as_str(), self.at.as_str()) < (moment.day.as_str(), moment.at.as_str())
    }
}

/// Which tags a read keeps.
///
/// A tag is matched by any of its `/`-separated parts, so `main` keeps
/// `main/combat` as well as `main`, and `combat` keeps only `main/combat`. Case
/// does not matter: the game's own ids are mixed (`Spells`).
///
/// Or, made with [`Streams::classes`], by the tag's class alone
/// ([`super::class`]): what the log window ticks, where `main` is the story
/// without its combat and `cmd` is every command.
///
/// Either way, the commands of the senders [`Streams::without_senders`]
/// names are left out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Streams {
    names: Vec<String>,
    by_class: bool,
    /// The senders whose commands are left out.
    left_out: Vec<String>,
}

impl Streams {
    /// Every tag.
    #[must_use]
    pub fn all() -> Self {
        Self::default()
    }

    /// Only these tags, by any part. None named is every tag.
    #[must_use]
    pub fn only<S: Into<String>>(names: impl IntoIterator<Item = S>) -> Self {
        Self {
            names: names.into_iter().map(Into::into).collect(),
            by_class: false,
            left_out: Vec::new(),
        }
    }

    /// Only tags whose class is one of these: `main` keeps `main` and not
    /// `main/combat`, `cmd` every command whoever sent it. None named is
    /// every tag.
    #[must_use]
    pub fn classes<S: Into<String>>(names: impl IntoIterator<Item = S>) -> Self {
        Self {
            by_class: true,
            ..Self::only(names)
        }
    }

    /// These, without the commands `senders` sent (`lich`, `travel`).
    #[must_use]
    pub fn without_senders<S: Into<String>>(
        mut self,
        senders: impl IntoIterator<Item = S>,
    ) -> Self {
        self.left_out = senders.into_iter().map(Into::into).collect();
        self
    }

    /// The tags named; none for every tag.
    #[must_use]
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// Whether a line tagged `tag` is kept.
    #[must_use]
    pub fn admits(&self, tag: &str) -> bool {
        let named = |part: &str| self.names.iter().any(|w| w.eq_ignore_ascii_case(part));
        let left_out = super::sender(tag)
            .is_some_and(|sender| self.left_out.iter().any(|s| s.eq_ignore_ascii_case(sender)));
        !left_out
            && (self.names.is_empty()
                || if self.by_class {
                    named(super::class(tag))
                } else {
                    tag.split('/').any(named)
                })
    }
}

/// What a search looks for in a line's text.
#[derive(Clone, Debug)]
pub struct Pattern(regex::Regex);

impl Pattern {
    /// The text itself, ignoring case: what a player types to find a word.
    ///
    /// # Errors
    ///
    /// Only past the regex crate's size limit, for a literal of megabytes:
    /// an escaped literal is otherwise always a valid expression.
    pub fn literal(text: &str) -> Result<Self, String> {
        Self::build(&regex::escape(text), true)
    }

    /// A regular expression, as written: case matters unless it says `(?i)`.
    ///
    /// # Errors
    ///
    /// Why the expression is not one, in the regex crate's words.
    pub fn regex(expression: &str) -> Result<Self, String> {
        Self::build(expression, false)
    }

    fn build(expression: &str, fold: bool) -> Result<Self, String> {
        regex::RegexBuilder::new(expression)
            .case_insensitive(fold)
            .build()
            .map(Self)
            .map_err(|e| e.to_string())
    }

    /// Whether `text` holds a match.
    #[must_use]
    pub fn matches(&self, text: &str) -> bool {
        self.0.is_match(text)
    }
}

/// What a bounded read found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// The lines, in the order the read gives them.
    pub entries: Vec<Entry>,
    /// Whether the read stopped at [`MAX_HITS`] or [`MAX_DAYS`] with more
    /// left: *"the first thousand"* is not *"all of them"*, and a reader
    /// must be able to tell.
    pub more: bool,
}

/// Every day this character has a log for, `YYYY-MM-DD`, newest first.
///
/// An archive that cannot be read is left out, so the days elsewhere are
/// still listed: [`archive::usage`] names it.
///
/// # Errors
///
/// A failure to read the directory. None at all is not one: a character who
/// has never played has no days.
pub fn days(root: &Path, character: &str) -> io::Result<Vec<String>> {
    let mut days: BTreeSet<String> = writer::days(root, character)?
        .iter()
        .filter_map(|path| writer::day_of(path))
        .collect();
    for path in archive::archives(root, character)? {
        let Ok(names) = archive::names(&path) else {
            continue;
        };
        days.extend(
            names
                .iter()
                .filter_map(|name| writer::piece(name).map(|(day, _)| day)),
        );
    }
    Ok(days.into_iter().rev().collect())
}

/// One day's lines, in the order they were written; none for a day with no
/// file.
///
/// A day may be in more than one file (the writer cuts where an Eastern week
/// or month begins, [`writer::file_key`]) and each may be plain or archived.
/// They are read in the order of the stretches they hold; a plain file wins
/// over an archived one of the same name, which exists only for the moment
/// between an archive being written and the day-files it replaces being
/// removed.
///
/// A line that is not ours is skipped, and so is a last line with no newline:
/// the writer ends every line with one, so a line without it is a write still
/// under way (or cut off by a power loss), and half a line would read as a
/// whole one.
///
/// An archive that cannot be read is passed over: what it held of the day
/// is not given, and the rest is.
///
/// # Errors
///
/// A failure to read a day-file that exists.
pub fn read_day(root: &Path, character: &str, day: &str) -> io::Result<Vec<Entry>> {
    read_day_from(root, character, day, None).map(|(lines, _)| lines)
}

/// How far a day's plain files were read: each file's name, and its bytes
/// read, to the end of its last whole line. The next read of the day starts
/// there ([`read_day_from`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tail(BTreeMap<String, u64>);

/// [`read_day`], and how far its plain files were read; or, from `tail`, a
/// read before, only the lines written since, as a day being played adds
/// them. An archive holds only closed days, so is read only when the day
/// is read whole.
///
/// # Errors
///
/// A failure to read a day-file that exists.
pub fn read_day_from(
    root: &Path,
    character: &str,
    day: &str,
    tail: Option<&Tail>,
) -> io::Result<(Vec<Entry>, Tail)> {
    let ours = |name: &str| writer::piece(name).filter(|(of, _)| of == day);
    let mut parts: BTreeMap<(Date, String), Vec<u8>> = BTreeMap::new();
    let mut read = Tail::default();
    for path in writer::days(root, character)? {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some((_, stretch)) = ours(name) else {
            continue;
        };
        let from = tail.and_then(|tail| tail.0.get(name)).copied().unwrap_or(0);
        match read_from(&path, from) {
            Ok(mut bytes) => {
                // Whole lines only: a line still being written is read
                // next time.
                let whole = bytes
                    .iter()
                    .rposition(|b| *b == b'\n')
                    .map_or(0, |at| at + 1);
                bytes.truncate(whole);
                read.0.insert(name.to_owned(), from + bytes.len() as u64);
                parts.insert((stretch, name.to_owned()), bytes);
            }
            // Archived and removed since it was listed: the archive has it.
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => return Err(err),
        }
    }
    if tail.is_some() {
        let lines = parts
            .values()
            .flat_map(|bytes| entries(day, bytes))
            .collect();
        return Ok((lines, read));
    }
    for path in archives_for(root, character, day) {
        // One that cannot be read gives none of its lines, and the rest of
        // the day is still read: the disk-use summary names it
        // ([`archive::usage`]).
        let Ok(members) = archive::read(&path, |name| ours(name).is_some()) else {
            continue;
        };
        for (name, bytes) in members {
            if let Some((_, stretch)) = ours(&name) {
                parts.entry((stretch, name)).or_insert(bytes);
            }
        }
    }
    let lines = parts
        .values()
        .flat_map(|bytes| entries(day, bytes))
        .collect();
    Ok((lines, read))
}

/// The bytes of the file at `path` from byte `from` on: none when it holds
/// no more.
fn read_from(path: &Path, from: u64) -> io::Result<Vec<u8>> {
    use std::io::{Read as _, Seek as _};
    let mut file = fs::File::open(path)?;
    file.seek(io::SeekFrom::Start(from))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The lines of one file's bytes, as [`read_day`] describes: a line
/// written with blank lines before it ([`writer::blanks_before`]) is read
/// back under them, each a line of its own with no text, at the line's
/// own time and stream.
fn entries(day: &str, bytes: &[u8]) -> Vec<Entry> {
    // Lossy: a byte the writer never wrote (a hand edit, a torn sector) costs
    // that character, not the day.
    let text = String::from_utf8_lossy(bytes);
    let whole = text.rfind('\n').map_or("", |end| &text[..end]);
    whole
        .lines()
        .filter_map(writer::parse_line)
        .flat_map(|(at, stream, text)| {
            let (text, links) = super::links::read(text.trim_end_matches('\r'));
            let (blanks, text) = writer::blanks_before(text);
            // Counted on the text as written: moved back by the marks.
            let moved = blanks * writer::BLANK.len();
            let links = links
                .into_iter()
                .filter(|link| link.from >= moved)
                .map(|link| super::LogLink {
                    from: link.from - moved,
                    to: link.to - moved,
                    does: link.does,
                })
                .collect();
            let blank = || Entry {
                day: day.to_owned(),
                at: at.to_owned(),
                stream: stream.to_owned(),
                text: String::new(),
                links: Vec::new(),
            };
            std::iter::repeat_with(blank)
                .take(blanks)
                .chain(std::iter::once(Entry {
                    day: day.to_owned(),
                    at: at.to_owned(),
                    stream: stream.to_owned(),
                    text: text.to_owned(),
                    links,
                }))
        })
        .collect()
}

/// The archives that can hold any of `day`'s files, whichever way they were
/// archived: a file of that date holds a stretch from six days before it
/// (the week began earlier) to the day after (a player west of Eastern, past
/// midnight there).
fn archives_for(root: &Path, character: &str, day: &str) -> Vec<std::path::PathBuf> {
    let Some(date) = eastern::parse(day) else {
        return Vec::new();
    };
    let days = eastern::days_from_civil(date);
    let periods: BTreeSet<String> = (days - 6..=days + 1)
        .map(eastern::civil_from_days)
        .flat_map(|d| [Archive::Monthly, Archive::Weekly].map(|choice| choice.period(d)))
        .flatten()
        .collect();
    periods
        .iter()
        .map(|period| archive::path(root, character, period))
        .filter(|path| path.is_file())
        .collect()
}

/// The last `count` lines kept by `streams`, oldest first, across as many
/// days as it takes (at most [`MAX_DAYS`]). `count` is capped at
/// [`MAX_HITS`].
///
/// # Errors
///
/// A failure to read the directory or a day's file.
pub fn tail(
    root: &Path,
    character: &str,
    count: usize,
    streams: &Streams,
) -> io::Result<Vec<Entry>> {
    let count = count.min(MAX_HITS);
    let mut kept: Vec<Entry> = Vec::new();
    for day in days(root, character)?.iter().take(MAX_DAYS) {
        if kept.len() >= count {
            break;
        }
        let mut earlier: Vec<Entry> = read_day(root, character, day)?
            .into_iter()
            .filter(|e| streams.admits(&e.stream))
            .collect();
        earlier.append(&mut kept);
        kept = earlier;
    }
    let cut = kept.len().saturating_sub(count);
    kept.drain(..cut);
    // The buffer is a whole day's: what is returned keeps only its own.
    kept.shrink_to_fit();
    Ok(kept)
}

/// The lines from `from` up to but not including `to`, kept by `streams`,
/// oldest first: the first [`MAX_HITS`] of them, with [`Found::more`] set when
/// there were others after.
///
/// Chosen by stamp, never by counting lines (the module doc).
///
/// # Errors
///
/// A failure to read the directory or a day's file.
pub fn window(
    root: &Path,
    character: &str,
    from: &Moment,
    to: &Moment,
    streams: &Streams,
) -> io::Result<Found> {
    let mut found = Found::default();
    let mut within: Vec<String> = days(root, character)?
        .into_iter()
        .filter(|day| *day >= from.day && *day <= to.day)
        .collect();
    within.reverse();
    found.more = within.len() > MAX_DAYS;
    for day in within.iter().take(MAX_DAYS) {
        for entry in read_day(root, character, day)? {
            if !entry.after_or_at(from) || !entry.before(to) || !streams.admits(&entry.stream) {
                continue;
            }
            if found.entries.len() == MAX_HITS {
                found.more = true;
                return Ok(found);
            }
            found.entries.push(entry);
        }
    }
    Ok(found)
}

/// The lines whose text matches `pattern`, kept by `streams`, **newest
/// first**, from the days on or after `since` (every day when `None`): the
/// first [`MAX_HITS`] found, over at most [`MAX_DAYS`] days.
///
/// # Errors
///
/// A failure to read the directory or a day's file.
pub fn search(
    root: &Path,
    character: &str,
    pattern: &Pattern,
    streams: &Streams,
    since: Option<&str>,
) -> io::Result<Found> {
    let mut found = Found::default();
    let within: Vec<String> = days(root, character)?
        .into_iter()
        .filter(|day| since.is_none_or(|since| day.as_str() >= since))
        .collect();
    for day in within.iter().take(MAX_DAYS) {
        let hits = read_day(root, character, day)?
            .into_iter()
            .rev()
            .filter(|e| streams.admits(&e.stream) && pattern.matches(&e.text));
        for hit in hits {
            if found.entries.len() == MAX_HITS {
                found.more = true;
                return Ok(found);
            }
            found.entries.push(hit);
        }
    }
    found.more = within.len() > MAX_DAYS;
    Ok(found)
}

/// Where a page of a search stopped: the day, and how many of its lines,
/// counted from its last, were looked through. The next page starts there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resume {
    /// The day, `YYYY-MM-DD`.
    pub day: String,
    /// Its lines looked through, from the newest.
    pub looked: usize,
}

/// One page of a search: what it found, newest first, and where the next
/// page starts when there is more.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    /// The lines found.
    pub entries: Vec<Entry>,
    /// Where the next page starts; `None` when nothing is left.
    pub resume: Option<Resume>,
}

/// The lines whose text matches `pattern`, kept by `streams`, **newest
/// first**, from the days `from` to `to` (both kept, `YYYY-MM-DD`): one page,
/// at most [`MAX_HITS`] lines from at most [`MAX_DAYS`] days, starting where
/// `resume`, the last page's, says. Where the next page starts is said when
/// there is more.
///
/// # Errors
///
/// A failure to read the directory or a day's file.
pub fn search_days(
    root: &Path,
    character: &str,
    (pattern, streams): (&Pattern, &Streams),
    (from, to): (&str, &str),
    resume: Option<&Resume>,
    rules: Option<&Compiled>,
) -> io::Result<Page> {
    let mut page = Page::default();
    let within: Vec<String> = days(root, character)?
        .into_iter()
        .filter(|day| day.as_str() >= from && day.as_str() <= to)
        .filter(|day| resume.is_none_or(|resume| *day <= resume.day))
        .collect();
    for day in within.iter().take(MAX_DAYS) {
        let skip = resume
            .filter(|resume| resume.day == *day)
            .map_or(0, |resume| resume.looked);
        let mut lines = read_day(root, character, day)?;
        if let Some(rules) = rules {
            sort_again(&mut lines, rules);
        }
        for (looked, entry) in lines.into_iter().rev().enumerate().skip(skip) {
            if !streams.admits(&entry.stream) || !pattern.matches(&entry.text) {
                continue;
            }
            if page.entries.len() == MAX_HITS {
                page.resume = Some(Resume {
                    day: day.clone(),
                    looked,
                });
                return Ok(page);
            }
            page.entries.push(entry);
        }
    }
    // More days in the range than one page opens.
    page.resume = within.get(MAX_DAYS).map(|day| Resume {
        day: day.clone(),
        looked: 0,
    });
    Ok(page)
}

/// The lines of `day` around the first written at `at` under `tag` saying
/// `text`: up to `radius` lines before it and as many after, as they were
/// written, and where it is among them. `None` when the day holds no such
/// line.
///
/// # Errors
///
/// A failure to read the day's files.
pub fn around(
    root: &Path,
    character: &str,
    day: &str,
    (at, tag, text): (&str, &str, &str),
    (radius, rules): (usize, Option<&Compiled>),
) -> io::Result<Option<(Vec<Entry>, usize)>> {
    let mut lines = read_day(root, character, day)?;
    if let Some(rules) = rules {
        sort_again(&mut lines, rules);
    }
    let Some(hit) = lines
        .iter()
        .position(|entry| entry.at == at && entry.stream == tag && entry.text == text)
    else {
        return Ok(None);
    };
    let first = hit.saturating_sub(radius);
    let last = hit.saturating_add(radius).min(lines.len() - 1);
    let kept = lines
        .into_iter()
        .skip(first)
        .take(last - first + 1)
        .collect();
    Ok(Some((kept, hit - first)))
}

/// `entries` read back as the stream rules sort them now: a line of the
/// game's written with no class, before a rule that takes it was made,
/// takes the class the first rule a past line can be tried by gives it
/// ([`Compiled::sort_past`]), as a line sorted as it came is written:
/// `main` becomes `main/ambients`. A command, Hydra's word, or a line
/// written with a class is left as it is; the files are never changed.
pub fn sort_again(entries: &mut [Entry], rules: &Compiled) {
    for entry in entries {
        let source = entry.stream.as_str();
        if source.contains('/')
            || source == super::COMMANDS
            || source == super::NOTICES
            || super::READOUTS.contains(&source)
        {
            continue;
        }
        let line = Line {
            stream: source,
            text: &entry.text,
            links: &entry.links,
            fighting: false,
            looted: false,
            marked: false,
        };
        let Some(to) = rules
            .sort_past(&line)
            .map(|sorted| sorted.to.to_owned())
            .filter(|to| to != source)
        else {
            continue;
        };
        entry.stream = format!("{source}/{to}");
    }
}

/// What an export wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exported {
    /// The file.
    pub path: std::path::PathBuf,
    /// Lines written.
    pub lines: usize,
    /// Days they came from.
    pub days: usize,
}

/// What an export writes of each line before its text: every part unless
/// one is left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parts {
    /// The day and the time it was written.
    pub time: bool,
    /// Its tag, `main/combat`, `cmd` for a command.
    pub tag: bool,
    /// A command's sender, after its tag: `cmd/lich`.
    pub sender: bool,
}

impl Default for Parts {
    fn default() -> Self {
        Self {
            time: true,
            tag: true,
            sender: true,
        }
    }
}

/// `entry` as an export writes it: the `parts` asked for, then its text.
/// A sender without its tag is bracketed alone: `[lich] stand`.
fn exported(entry: &Entry, parts: Parts) -> String {
    // A blank line the game sent is written as one.
    if entry.text.is_empty() {
        return String::new();
    }
    let mut line = String::new();
    if parts.time {
        line.push_str(&entry.day);
        line.push(' ');
        line.push_str(&entry.at);
        line.push(' ');
    }
    line.push_str(&tagged(entry, parts));
    line
}

/// `entry` after its time, as an export writes it and as a copy of the
/// line takes it: its tag as `parts` asks (`[cmd/lich]`, `[lich]`, none),
/// then its text. One form, so a copy and an export of the same lines
/// read alike.
#[must_use]
pub fn tagged(entry: &Entry, parts: Parts) -> String {
    // A blank line the game sent is copied as one.
    if entry.text.is_empty() {
        return String::new();
    }
    let mut line = String::new();
    let tag = match (parts.tag, parts.sender, super::sender(&entry.stream)) {
        (true, false, Some(_)) => Some(super::COMMANDS),
        (true, _, _) => Some(entry.stream.as_str()),
        (false, true, sender) => sender,
        (false, false, _) => None,
    };
    if let Some(tag) = tag {
        line.push('[');
        line.push_str(tag);
        line.push_str("] ");
    }
    line.push_str(&entry.text);
    line
}

/// Write every line from the days `from` to `to` (both kept, `YYYY-MM-DD`) kept
/// by `streams` to one plain file at `out`, oldest first. The caller gives the
/// range and the streams; this does all the I/O. At most [`MAX_DAYS`] days, the
/// newest dropped past that.
///
/// Each line is `YYYY-MM-DD HH:MM:SS.mmm [tag] text`, the day in front, since
/// an export may span many, less the `parts` left out. Its links are never
/// written. `out` is written whole or not at all: beside its name first, then
/// renamed.
///
/// # Errors
///
/// A failure to read the log or to write `out`.
pub fn export(
    root: &Path,
    character: &str,
    (from, to): (&str, &str),
    (streams, rules): (&Streams, Option<&Compiled>),
    parts: Parts,
    out: &Path,
) -> io::Result<Exported> {
    // Each export's own name beside `out`: see below.
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut within: Vec<String> = days(root, character)?
        .into_iter()
        .filter(|day| day.as_str() >= from && day.as_str() <= to)
        .collect();
    within.reverse();
    within.truncate(MAX_DAYS);
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent)?;
    }
    // Its own beside `out`: two exports to one file, asked at once, each
    // write their own and the last renamed in wins, neither finding the
    // other's gone from under it.
    let partial = out.with_extension(format!(
        "{}.{}.partial",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let written = write_export(root, character, &within, (streams, rules, parts), &partial);
    let lines = match written {
        Ok(lines) => lines,
        Err(e) => {
            let _ = fs::remove_file(&partial);
            return Err(e);
        }
    };
    if let Err(e) = fs::rename(&partial, out) {
        let _ = fs::remove_file(&partial);
        return Err(e);
    }
    Ok(Exported {
        path: out.to_owned(),
        lines,
        days: within.len(),
    })
}

/// The lines of `days` that `streams` keeps, written to `to` with the
/// `parts` asked for: how many.
fn write_export(
    root: &Path,
    character: &str,
    days: &[String],
    (streams, rules, parts): (&Streams, Option<&Compiled>, Parts),
    to: &Path,
) -> io::Result<usize> {
    use std::io::Write as _;
    let mut file = io::BufWriter::new(fs::File::create(to)?);
    let mut lines = 0;
    for day in days {
        let mut read = read_day(root, character, day)?;
        if let Some(rules) = rules {
            sort_again(&mut read, rules);
        }
        for entry in read {
            if streams.admits(&entry.stream) {
                writeln!(file, "{}", exported(&entry, parts))?;
                lines += 1;
            }
        }
    }
    file.into_inner()
        .map_err(io::IntoInnerError::into_error)?
        .sync_all()?;
    Ok(lines)
}

/// Where an export of `from` to `to` goes when the player names no place:
/// `exports/` in the character's log folder, which no read of the log looks
/// in.
#[must_use]
pub fn export_path(root: &Path, character: &str, (from, to): (&str, &str)) -> std::path::PathBuf {
    let name = writer::file_name(character, &format!("{from}_to_{to}"));
    writer::dir(root, character)
        .join("exports")
        .join(Path::new(&name).with_extension("txt"))
}
