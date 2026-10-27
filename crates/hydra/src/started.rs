//! How long Hydra takes to start, stage by stage, written to its log: the
//! wall clock as `main` began, then each stage with the time since, up to
//! the first frame the windows draw. A start that is slow on one computer
//! says in its log where the time went, before `main` ran included: that
//! is the clock's first line against the moment Hydra was asked for.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

/// When `main` began, and the log once the data folder is known.
struct Start {
    began: Instant,
    log: Option<PathBuf>,
}

static START: OnceLock<Mutex<Start>> = OnceLock::new();

/// `main` has begun: the clock starts, before anything else.
pub(crate) fn begin() {
    let _ = START.set(Mutex::new(Start {
        began: Instant::now(),
        log: None,
    }));
}

/// The data folder is known: the log is there, and its first line is when
/// `main` began, by the wall clock, and how long ago that was.
pub(crate) fn log_in(data: &Path) {
    let now = jiff::Zoned::now();
    let Some(start) = START.get() else { return };
    let Ok(mut start) = start.lock() else { return };
    let since = start.began.elapsed();
    start.log = Some(data.join(crate::startup::LOG));
    let began = now
        .checked_sub(jiff::SignedDuration::try_from(since).unwrap_or_default())
        .unwrap_or(now);
    write(
        start.log.as_deref(),
        &format!(
            "[start] main began at {}",
            began.strftime("%Y-%m-%d %H:%M:%S%.3f")
        ),
    );
    write(
        start.log.as_deref(),
        &line(since, "the data folder is claimed"),
    );
}

/// `what` is done: a line with the time since `main` began.
pub(crate) fn stage(what: &str) {
    let Some(start) = START.get() else { return };
    let Ok(start) = start.lock() else { return };
    write(start.log.as_deref(), &line(start.began.elapsed(), what));
}

fn line(since: std::time::Duration, what: &str) -> String {
    format!("[start] +{:>7.3}s {what}", since.as_secs_f64())
}

/// A line to the log, and to stderr: a terminal sees it too. Nothing is
/// said when the log cannot be written; a start is not stopped for it.
fn write(log: Option<&Path>, text: &str) {
    eprintln!("{text}");
    if let Some(log) = log
        && let Ok(mut file) = crate::startup::open_log(log)
    {
        use std::io::Write as _;
        let _ = writeln!(file, "{text}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stage's line carries the seconds since the start, to the
    /// millisecond, aligned.
    #[test]
    fn a_stage_says_how_long_since_the_start() {
        assert_eq!(
            line(std::time::Duration::from_millis(1234), "tray started"),
            "[start] +  1.234s tray started"
        );
    }
}
