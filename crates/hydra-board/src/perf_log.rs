//! The performance log: while *Performance* is on -- switched from the
//! windows' hub or a terminal's, one switch for both -- each live
//! character's stages (`hydra_ui::perf`) every [`EVERY`], a row each, in
//! `perf/<date>.csv` in the data folder, for diagnosing a slow window or
//! terminal. The board's upkeep keeps it, whichever is open.
//!
//! A row says what happened since the character's last: how many game and
//! Lich lines and typed lines, and each stage's count, median and 95th
//! percentile over its samples since. So a burst -- a key held on `look` --
//! is its own rows, not folded into all that came before.

use std::io::Write as _;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use hydra_session::State;
use hydra_session::lich::View;

use crate::seat::Seat;

/// How often a row is written for each character.
pub const EVERY: Duration = Duration::from_secs(10);

/// When the log last wrote, while it writes.
#[derive(Debug, Default)]
pub struct PerfLog {
    since: Option<Instant>,
}

impl PerfLog {
    /// The log, on or off, at `now`: with it on, each of `seats`' rows once
    /// [`EVERY`] has passed, in `data`. When the next is due, while it is on.
    pub fn tick(
        &mut self,
        on: bool,
        data: &Path,
        seats: &[Arc<Seat>],
        now: Instant,
    ) -> Option<Duration> {
        if !on {
            if self.since.take().is_some() {
                // Switched off: nothing more is kept for it.
                for seat in seats {
                    collect(&mut seat.story(), false);
                }
            }
            return None;
        }
        let Some(since) = self.since else {
            // Switched on: what came before is not this log's, and from now
            // every sample is kept for its rows.
            for seat in seats {
                let mut story = seat.story();
                let story = &mut *story;
                let (lich, view) = (story.lich_running(), story.view());
                let _ = story
                    .perf
                    .log_row(lich, view_name(view), &mut story.terminal);
                collect(story, true);
            }
            self.since = Some(now);
            return Some(EVERY);
        };
        // A character seated since the log went on collects too.
        for seat in seats {
            collect(&mut seat.story(), true);
        }
        let waited = now.saturating_duration_since(since);
        if waited < EVERY {
            return Some(EVERY.saturating_sub(waited));
        }
        self.since = Some(now);
        let time = hydra_net::line_time();
        let rows: Vec<String> = seats
            .iter()
            .filter(|seat| seat.lifecycle() != State::Closed)
            .map(|seat| {
                let mut story = seat.story();
                let story = &mut *story;
                let (lich, view) = (story.lich_running(), story.view());
                let row = story
                    .perf
                    .log_row(lich, view_name(view), &mut story.terminal);
                format!("{time},{}:{},{row}", seat.game, seat.name)
            })
            .collect();
        let (folder, day) = (data.join("perf"), hydra_net::date_dir());
        let written = move || {
            if let Err(why) = write(&folder, &day, &rows) {
                eprintln!("[perf] not written: {why}");
            }
        };
        // Off the upkeep's thread; under test, at once.
        if cfg!(test) {
            written();
        } else {
            std::thread::spawn(move || hydra_mem::part(hydra_mem::Part::WindowThreads, written));
        }
        Some(EVERY)
    }
}

/// `story`'s samples, the window's and a terminal's, kept for the log's
/// rows from now, or not.
fn collect(story: &mut hydra_ui::Story, on: bool) {
    story.perf.collect(on);
    story.terminal.collect(on);
}

/// A view as the log names it.
const fn view_name(view: View) -> &'static str {
    match view {
        View::Lich => "lich",
        View::Game => "game",
    }
}

/// Append `rows` to `<folder>/<day>.csv`, its header first when it is new.
fn write(folder: &Path, day: &str, rows: &[String]) -> std::io::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    std::fs::create_dir_all(folder)?;
    let path = folder.join(format!("{day}.csv"));
    let new = !path.exists();
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    let mut text = String::new();
    if new {
        text.push_str("time,character,");
        text.push_str(&hydra_ui::perf::Perf::log_header());
        text.push('\n');
    }
    for row in rows {
        text.push_str(row);
        text.push('\n');
    }
    file.write_all(text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Switched on, nothing before is logged; a row each live character
    /// once its time has come, under a header written once.
    #[test]
    fn a_row_each_character_every_ten_seconds() {
        let data = std::env::temp_dir().join(format!("hydra-perf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let (seat, _lines) = Seat::idle(1, "Ashryn");
        seat.story().perf.game_lines = 99;
        let seats = vec![seat];
        let mut log = PerfLog::default();
        let start = Instant::now();
        assert_eq!(log.tick(true, &data, &seats, start), Some(EVERY));
        seats[0].story().perf.game_lines = 104;
        assert_eq!(
            log.tick(true, &data, &seats, start + Duration::from_secs(4)),
            Some(Duration::from_secs(6))
        );
        log.tick(true, &data, &seats, start + EVERY);
        log.tick(true, &data, &seats, start + EVERY * 2);
        let written = std::fs::read_to_string(
            data.join("perf")
                .join(format!("{}.csv", hydra_net::date_dir())),
        )
        .unwrap();
        let lines: Vec<&str> = written.lines().collect();
        assert_eq!(lines.len(), 3, "{written}");
        assert!(lines[0].starts_with("time,character,lich,view,game_lines"));
        assert!(lines[1].contains(",GS3:Ashryn,off,lich,5,"), "{}", lines[1]);
        assert!(lines[2].contains(",GS3:Ashryn,off,lich,0,"), "{}", lines[2]);
        assert_eq!(log.tick(false, &data, &seats, start + EVERY * 3), None);
        let _ = std::fs::remove_dir_all(&data);
    }
}
