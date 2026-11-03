//! The player log's writer.
//!
//! Takes lines off [`super::LogSink`] and puts them on disk, one file
//! per character per day.
//!
//! # The shape
//!
//! ```text
//! <log_dir>/player/<Character>/<Character>_2026-09-21.log
//! [06:47:12.481][main] You see a rock.
//! ```
//!
//! Three choices make it:
//!
//! - **A file per character per day.** A day is the unit a person searches in,
//!   and it makes rotation implicit rather than a size heuristic that cuts a
//!   hunt in half.
//! - **The date is in the filename, not the line.** The wire log does the
//!   same: repeating the date on every line is waste. The stamp is
//!   [`hydra_net::line_time`]'s, so the two logs of one session line up by
//!   eye.
//! - **The stream tag is in brackets.** A reader greps `[death]`; a future
//!   parser splits on the same bracket. One format serves both.
//!
//! # Buffered, and written every few minutes
//!
//! A flush hands the lines to the operating system, whose cache decides when
//! the disk is touched. Rather than hand it every line as it comes, lines
//! gather in a [`BUFFER`]-byte buffer, which goes to the file when it fills,
//! every [`FLUSH_EVERY`] while anything waits, when a reader asks first
//! ([`PlayerLog::flush`](super::PlayerLog::flush), so the log window never
//! reads short, and `.savelogs`), and when the session ends. A crash loses at
//! most the last [`FLUSH_EVERY`]. The interval is minutes, not seconds, so a
//! spinning disk is not woken for every character every few seconds. The
//! timer lives in [`PlayerWriter::run`], which owns the writer and so is the
//! only thing that can flush it.
//!
//! # Blank lines
//!
//! A blank line the game sent is its spacing, and the story shows it; but
//! a line of its own in the file would be a time and a tag around nothing.
//! So a blank is not written: the next line with words on its stream
//! carries it, as the two characters [`BLANK`] in front of its text, one
//! pair for each blank before it. The reader puts the blanks back above
//! the line ([`blanks_before`]), so the log window reads as the story did.
//! A line's links are counted on the text as written, markers included.
//!
//! # What this does NOT do
//!
//! **It does not decide what gets logged.** It writes what arrives. Deciding is
//! the actor's, and keeping that out of here is what lets a test drive the
//! writer with three synthetic lines and no session at all.
//!
//! **It does not compress or prune.** That is [`super::archive`] and
//! [`super::retention`].

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use hydra_net::Redactions;

use super::{Arrival, LogLine, LogSink};

/// How many bytes gather before they go to the file on their own, between
/// the timer's flushes.
pub const BUFFER: usize = 64 * 1024;

/// What stands in front of a line's text in the file for each blank line
/// the game sent before it: the two characters `\n`, which no game text
/// begins with. The reader turns each back into a blank line above.
pub const BLANK: &str = "\\n";

/// `text` as it is written with `blanks` blank lines before it: one
/// [`BLANK`] in front for each.
#[must_use]
pub fn with_blanks(blanks: usize, text: &str) -> String {
    let mut written = String::with_capacity(blanks * BLANK.len() + text.len());
    for _ in 0..blanks {
        written.push_str(BLANK);
    }
    written.push_str(text);
    written
}

/// How many blank lines a written line carries before it, and its text
/// without their marks.
#[must_use]
pub fn blanks_before(text: &str) -> (usize, &str) {
    let mut blanks = 0;
    let mut rest = text;
    while let Some(after) = rest.strip_prefix(BLANK) {
        blanks += 1;
        rest = after;
    }
    (blanks, rest)
}

/// Flush at least this often while anything is buffered: how much an abrupt
/// exit can lose. Not how stale a read is: a reader asks for a flush first.
pub const FLUSH_EVERY: std::time::Duration = std::time::Duration::from_mins(5);

/// The subdirectory under the log directory that player logs live in.
///
/// Beside the wire log's captures rather than mixed among them: the two have
/// different lifetimes (`sink/mod.rs:10` -- one *"churns freely"*, this is
/// *"kept; searched years later"*), and a retention sweep over one must not be
/// able to reach the other.
pub const SUBDIR: &str = "player";

/// One character's player log on disk.
///
/// Holds a file open for the current day and rolls when the date changes.
#[derive(Debug)]
pub struct PlayerWriter {
    root: PathBuf,
    character: String,
    /// The day the open file is for, `YYYY-MM-DD`. `None` before the first
    /// line, because a writer that has never been handed anything has not
    /// created a file -- an empty log for a character who never played is a
    /// lie about which characters were used.
    day: Option<String>,
    /// How often the buffer is flushed while anything waits:
    /// [`FLUSH_EVERY`], or what a test set.
    flush_every: std::time::Duration,
    file: Option<BufWriter<File>>,
    buffered: usize,
    redactions: Redactions,
}

impl PlayerWriter {
    /// A writer for one character under `root`.
    ///
    /// Creates nothing: the directory and the file appear on the first line.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>, character: &str) -> Self {
        Self {
            root: root.into(),
            character: character.to_owned(),
            day: None,
            flush_every: FLUSH_EVERY,
            file: None,
            buffered: 0,
            redactions: Redactions::new(),
        }
    }

    /// Flush every `every` while anything is buffered, instead of
    /// [`FLUSH_EVERY`]: a test that waits for the timer cannot wait minutes.
    #[must_use]
    pub fn with_flush_every(mut self, every: std::time::Duration) -> Self {
        self.flush_every = every;
        self
    }

    /// Register a secret to strip from every line before it is written.
    ///
    /// **A player log needs this exactly as the wire log does.** The launch key
    /// arrives as game text during login, and a log kept for years is the worst
    /// place for it. `sink/writer.rs:650` records the matching hazard: one log
    /// spans every generation, and each reconnect brings a NEW key, so the set
    /// must be able to grow after the file is open.
    ///
    /// # One hazard the wire log has and this does not
    ///
    /// `SessionSink` holds back a suffix (`pending`) so that a secret split
    /// across two *chunk* boundaries is still caught -- found by review after
    /// a rotation between a chunk ending `SEC` and one starting `RET` wrote
    /// both halves in clear.
    ///
    /// That cannot happen here: the unit is a **line**, already finished by
    /// the model (`route_text`) before it reaches [`LogLine`], and
    /// [`Redactions::apply`] sees each one whole. Recorded so nobody later
    /// reads the missing `pending` as an oversight -- and so that anyone who
    /// changes the unit from a line to something smaller knows what they are
    /// giving up.
    pub fn redact(&mut self, secret: &str, replacement: &'static str) {
        self.redactions.add(secret, replacement);
    }

    /// The directory this character's files live in.
    #[must_use]
    pub fn dir(&self) -> PathBuf {
        dir(&self.root, &self.character)
    }

    /// The file one day's lines go to.
    #[must_use]
    pub fn path_for(&self, day: &str) -> PathBuf {
        day_path(&self.root, &self.character, day)
    }

    /// Write one line, opening or rolling the file if the day changed.
    ///
    /// # Errors
    ///
    /// Any failure to create the directory, open the file, or write.
    pub fn write(&mut self, line: &LogLine) -> io::Result<()> {
        let day = today();
        if self.day.as_deref() != Some(day.as_str()) {
            self.roll(&day)?;
        }
        let Some(file) = self.file.as_mut() else {
            // Unreachable: `roll` sets it or returns an error. Not an
            // `unwrap`, because a panic here would take down the session over
            // a log line, and a session survives a failed log.
            return Err(io::Error::other("player log: no open file after roll"));
        };
        let text = self.redactions.apply(&line.text);
        let links: &[super::LogLink] = if text == line.text { &line.links } else { &[] };
        writeln!(
            file,
            "[{}][{}] {}",
            line.at,
            line.stream,
            super::links::written(&text, links)
        )?;
        self.buffered += 1;
        Ok(())
    }

    /// Close the current day's file and open the next.
    ///
    /// # Two behaviours here are unenforced, and deliberately so
    ///
    /// MEASURED by mutation: making this roll only on the FIRST
    /// line (`self.day.is_none()`) passes all 14 tests, and so does deleting
    /// the final flush in [`Self::run_reporting`].
    ///
    /// Neither is a hole in the tests so much as a limit on what a test can
    /// reach. The day comes from the wall clock ([`today`]), so a suite that
    /// runs in a second cannot cross midnight; and `Drop` flushes too, so a
    /// missing explicit flush is invisible whenever the writer is dropped
    /// afterwards -- which every test does.
    ///
    /// Testing them needs an injected clock, which nothing else calls for and
    /// which would exist only for the test. Recorded here rather than covered
    /// by a test that would pass either way: the dangerous test is the one
    /// that cannot reach the code it names.
    fn roll(&mut self, day: &str) -> io::Result<()> {
        // Flush the old day BEFORE opening the new one. A line written at
        // 23:59:59 belongs in yesterday's file, and losing it to an
        // unflushed buffer would put a hole exactly at the boundary a reader
        // is most likely to be looking at.
        self.flush()?;
        let dir = self.dir();
        fs::create_dir_all(&dir)?;
        let path = self.path_for(day);
        // Append, never truncate. A second session for the same character on
        // the same day continues the file; `create(true).truncate(true)`
        // would silently erase the morning's play.
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        self.file = Some(BufWriter::with_capacity(BUFFER, file));
        self.day = Some(day.to_owned());
        Ok(())
    }

    /// Push everything buffered to the OS.
    ///
    /// # Errors
    ///
    /// Any write failure.
    pub fn flush(&mut self) -> io::Result<()> {
        if let Some(file) = self.file.as_mut() {
            file.flush()?;
        }
        self.buffered = 0;
        Ok(())
    }

    /// How many lines are written but not yet flushed.
    #[must_use]
    pub fn buffered(&self) -> usize {
        self.buffered
    }

    /// Drain a sink until it ends, writing what arrives.
    ///
    /// **A write failure is counted, not propagated**: a session survives a
    /// failed log. The count reaches
    /// [`PlayerLog::dropped`](super::PlayerLog::dropped), so a frontend can
    /// say *"your history has a hole in it"*, rather than the error going to
    /// a console nobody reads.
    pub async fn run(self, sink: LogSink) {
        let _ = self.run_reporting(sink).await;
    }

    /// [`Self::run`], returning the total lines lost.
    ///
    /// **Ends only once every [`PlayerLog`](super::PlayerLog) has been
    /// dropped**, because that is what closes the channel. A caller holding a
    /// handle in order to read the count afterwards will wait forever -- which
    /// is exactly how this method came to exist, after a test did that and hung
    /// the suite. The count comes back from here instead.
    pub async fn run_reporting(mut self, mut sink: LogSink) -> u64 {
        // The timer is HERE because `run` owns the writer: nobody outside can
        // flush it. Without this an idle character's last lines sat in the
        // buffer until the session ended, and a crash lost them.
        // From one interval out: an interval's first tick is at once, which
        // wrote the first lines the moment they came.
        let every = self.flush_every;
        let mut tick = tokio::time::interval_at(tokio::time::Instant::now() + every, every);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                arrival = sink.next() => match arrival {
                    None => break,
                    Some(Arrival::Line(line)) => {
                        if self.write(&scrubbed(&sink, line)).is_err() {
                            sink.note_dropped();
                        }
                    }
                    // A reader wants the file whole. What was recorded before
                    // it asked may still be queued behind the request, so
                    // that is written first.
                    Some(Arrival::Flush(ack)) => {
                        while let Some(line) = sink.try_recv() {
                            if self.write(&scrubbed(&sink, line)).is_err() {
                                sink.note_dropped();
                            }
                        }
                        if self.flush().is_err() {
                            sink.note_dropped();
                        }
                        let _ = ack.send(());
                    }
                },
                _ = tick.tick() => {
                    if self.buffered > 0 && self.flush().is_err() {
                        sink.note_dropped();
                    }
                }
            }
        }
        // The senders are gone, so the session has ended. Anything buffered is
        // the last thing that happened, which is the part of a log people
        // actually go looking for.
        if self.flush().is_err() {
            sink.note_dropped();
        }
        sink.dropped()
    }
}

/// `line` with the secrets its log was given stripped: a launch key that
/// arrived after the writer started.
fn scrubbed(sink: &LogSink, line: LogLine) -> LogLine {
    let text = sink.redacted(&line.text);
    // A secret taken out moves what follows it: its links are let go
    // rather than kept in the wrong places.
    let links = if text == line.text {
        line.links
    } else {
        Vec::new()
    };
    LogLine {
        text,
        links,
        ..line
    }
}

impl Drop for PlayerWriter {
    /// Flush on drop, so a writer that is simply dropped still leaves a
    /// complete file. `sink/writer.rs:213` does the same, for the same reason,
    /// and swallows the error for the same one: `Drop` cannot report.
    fn drop(&mut self) {
        let _ = self.flush();
    }
}

/// The character's name as a path component: ASCII alphanumerics, lowercased.
///
/// **The same rule as every other per-character file**
/// ([`crate::store::safe_component`]), and it was not always. This stripped
/// only the characters Windows forbids, which left three defects (review
/// finding 12):
///
/// * **Case.** `Nisugi` and `nisugi` -- the wire's spelling and a typed one --
///   are one directory on NTFS and two on ext4, so a Linux player's history
///   split silently. The exact bug `store.rs` records fixing for the
///   character store.
/// * **Dots.** `..` passed the filter, so a name of `..` put the log one
///   level above its own `player/` directory.
/// * **Reserved names.** `Con`, `Aux`, `Nul`, `Prn` are devices on Windows,
///   and a directory by that name cannot be created there.
///
/// Lowercase ASCII alphanumerics answer the first two -- no separator or dot
/// survives. They do not answer the third, because the directory is the bare
/// name, so a device name gets a trailing `_`. `store.rs` does not need that:
/// its names always carry an `<instance>_` prefix. Game names are alphabetic,
/// so no real character loses anything here.
fn safe_name(character: &str) -> String {
    let cleaned = crate::store::safe_component(character);
    // Windows reserves these as device names in any case and with any
    // extension. `com1`-`com9` and `lpt1`-`lpt9` are the same family.
    let reserved = matches!(cleaned.as_str(), "con" | "aux" | "nul" | "prn")
        || ((cleaned.starts_with("com") || cleaned.starts_with("lpt"))
            && cleaned.len() == 4
            && cleaned.as_bytes()[3].is_ascii_digit()
            && cleaned.as_bytes()[3] != b'0');
    if reserved {
        return format!("{cleaned}_");
    }
    if cleaned.is_empty() {
        // A name that was ENTIRELY forbidden characters would otherwise
        // produce `_2026-09-21.log` in the log root's parent -- a path outside
        // this feature's directory. Never silently.
        "unnamed".to_owned()
    } else {
        cleaned
    }
}

/// Which file a line written now belongs in: [`file_key`] of today.
///
/// **This reads a clock rather than the line.** `LogLine::at` is
/// `HH:MM:SS.mmm` and deliberately carries no date, so there is nothing in
/// the record to take a day from.
///
/// That is right for what this feature does -- lines are written within
/// milliseconds of arriving -- and it is the one thing that would have to
/// change to replay an old capture into a log, because every line would then
/// land in today's file. Recorded here rather than discovered later.
fn today() -> String {
    file_key(&hydra_net::date_dir(), hydra_net::eastern::now())
}

/// The file a line written at Unix time `now`, on the player's local date
/// `local_day`, goes to: the local date, and after it the Eastern stretch the
/// line falls in whenever that is not the local date's own.
///
/// **Why a second part.** The log keeps the player's clock
/// and the archives keep the server's: an archive is an Eastern month or a
/// Sunday-to-Saturday Eastern week, and a file must never straddle two. So
/// the file is also cut at midnight Eastern wherever a week or a month
/// begins ([`starts_period`](hydra_net::eastern::starts_period)), for
/// every choice of archive, so that a change of choice later has nothing to
/// split. Between two such cuts is a *stretch*, named by the date it begins.
///
/// For a player on Eastern time the two clocks agree and every file is just
/// its date. A Pacific player's Saturday that runs past 21:00 local, which is
/// Sunday in Eastern, continues in `<date>_<Sunday>`; a player in London who
/// plays in the small hours of a Sunday, still Saturday in Eastern, starts
/// the day in `<date>_<last stretch>` and continues in `<date>`.
#[must_use]
pub fn file_key(local_day: &str, now: i64) -> String {
    use hydra_net::eastern;
    let stretch = eastern::stretch_start(eastern::date(now));
    match eastern::parse(local_day) {
        Some(local) if eastern::stretch_start(local) != stretch => {
            format!("{local_day}_{}", eastern::format(stretch))
        }
        _ => local_day.to_owned(),
    }
}

/// The default root for player logs, matching the wire log's.
#[must_use]
pub fn root() -> PathBuf {
    hydra_net::log_dir()
}

/// The line one [`LogLine`] becomes on disk, without writing it.
///
/// Exposed so a test can assert the format without a filesystem, and so the
/// reader ([`super::reader`]) has one place to look for what it must parse.
#[must_use]
pub fn format_line(line: &LogLine) -> String {
    format!(
        "[{}][{}] {}",
        line.at,
        line.stream,
        super::links::written(&line.text, &line.links)
    )
}

/// Read a written line back into its three parts.
///
/// **Both formats this project will ever write are accepted here, forever.**
/// Today there is one, which makes this look like speculation -- it is not: a
/// format changes eventually, and a format migration over years of archive is
/// not a thing anyone wants to write. The place to add the second is here, and
/// the test that both parse is what makes the promise real.
///
/// Returns `(time, stream, text)`, or `None` for a line that is not ours;
/// the text with its links after it, when it has any
/// ([`super::links::read`]).
#[must_use]
pub fn parse_line(line: &str) -> Option<(&str, &str, &str)> {
    let rest = line.strip_prefix('[')?;
    let (at, rest) = rest.split_once(']')?;
    let rest = rest.strip_prefix('[')?;
    let (stream, rest) = rest.split_once(']')?;
    Some((at, stream, rest.strip_prefix(' ').unwrap_or(rest)))
}

/// Every day-file this character has, newest first.
///
/// # Errors
///
/// Any failure to read the directory. A missing directory is **not** an error:
/// a character who has never played has no logs, which is a fact rather than a
/// failure.
pub fn days(root: &Path, character: &str) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(dir(root, character)) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "log"))
        .collect();
    // Newest first. The names embed an ISO date, so lexical order IS date
    // order -- which is the reason for that format rather than a locale one.
    paths.sort_unstable_by(|a, b| b.cmp(a));
    Ok(paths)
}

/// The directory one character's day-files live in, under `root`.
///
/// A character is named as the roster names it, `GAME:Name`, and its log is
/// kept under its game: `player/gs3/nisugi/`. One name may be a character on
/// two games, each with its own log and its own retention, which must never
/// reach the other's files. A name with no game is kept as
/// `player/<name>/`, where logs were kept before games were told apart.
#[must_use]
pub fn dir(root: &Path, character: &str) -> PathBuf {
    match whose(character) {
        (Some(game), name) => root
            .join(SUBDIR)
            .join(safe_name(game))
            .join(safe_name(name)),
        (None, name) => root.join(SUBDIR).join(safe_name(name)),
    }
}

/// `GAME:Name` as its game and its name; a name alone has no game.
fn whose(character: &str) -> (Option<&str>, &str) {
    match character.split_once(':') {
        Some((game, name)) if !game.trim().is_empty() && !name.trim().is_empty() => {
            (Some(game.trim()), name.trim())
        }
        _ => (None, character),
    }
}

/// The game logs were kept for before games were told apart: Prime's.
const UNSCOPED_GAME: &str = "GS3";

/// What [`adopt_unscoped`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Adopted {
    /// There was nothing kept under the name alone.
    Nothing,
    /// This many files moved to Prime's folder.
    Moved(usize),
    /// A log is kept under the name alone, at this folder, and taken to be
    /// Prime's: this character is on another game, and starts its own.
    LeftForPrime(PathBuf),
}

/// Move `character`'s log from where logs were kept before games were told
/// apart, `player/<name>/`, to its game's folder: for Prime's character
/// only, whose those logs almost always are.
///
/// File by file, none written over, and the old folder removed once empty:
/// a move cut short -- or one the writer's own folder got in the way of --
/// is finished the next time, and a file of the same name in both stays
/// where it was.
///
/// # Errors
///
/// The folders could not be read or made.
pub fn adopt_unscoped(root: &Path, character: &str) -> io::Result<Adopted> {
    let (Some(game), name) = whose(character) else {
        return Ok(Adopted::Nothing);
    };
    let (old, new) = (dir(root, name), dir(root, character));
    if !old.is_dir() {
        return Ok(Adopted::Nothing);
    }
    if !game.eq_ignore_ascii_case(UNSCOPED_GAME) {
        return Ok(Adopted::LeftForPrime(old));
    }
    fs::create_dir_all(&new)?;
    let mut moved = 0;
    for entry in fs::read_dir(&old)? {
        let from = entry?.path();
        let Some(file) = from.file_name() else {
            continue;
        };
        let to = new.join(file);
        if !to.exists() && fs::rename(&from, &to).is_ok() {
            moved += 1;
        }
    }
    // Empty now, or holding what was left: removed only when empty.
    let _ = fs::remove_dir(&old);
    Ok(Adopted::Moved(moved))
}

/// The file one character's lines for `key` go to, under `root`: a
/// [`file_key`], which for most files is just the date, `YYYY-MM-DD`.
#[must_use]
pub fn day_path(root: &Path, character: &str, key: &str) -> PathBuf {
    dir(root, character).join(file_name(character, key))
}

/// The name of the file for `key`: `<name>_<key>.log`, the character's
/// name without its game.
#[must_use]
pub fn file_name(character: &str, key: &str) -> String {
    format!("{}_{key}.log", safe_name(whose(character).1))
}

/// The day a day-file is for, `YYYY-MM-DD`, read off its name; `None` for a
/// file not named as the writer names them.
#[must_use]
pub fn day_of(path: &Path) -> Option<String> {
    piece(path.file_name()?.to_str()?).map(|(day, _)| day)
}

/// A day-file's name read back: its local date, and the Eastern stretch it
/// holds ([`file_key`]). `None` for a name the writer did not give.
///
/// The stretch is what orders two files of one local date, and what decides
/// which archive a file belongs in.
#[must_use]
pub fn piece(file_name: &str) -> Option<(String, hydra_net::eastern::Date)> {
    use hydra_net::eastern;
    let stem = file_name.strip_suffix(".log")?;
    // From the end: the name before them may itself hold `_` (a device name
    // gets one, `safe_name`).
    let mut parts = stem.rsplitn(3, '_');
    let last = parts.next()?;
    let before = parts.next()?;
    match (eastern::parse(before), eastern::parse(last)) {
        (Some(_), Some(stretch)) if parts.next().is_some() => Some((before.to_owned(), stretch)),
        (_, Some(local)) => Some((last.to_owned(), eastern::stretch_start(local))),
        _ => None,
    }
}
