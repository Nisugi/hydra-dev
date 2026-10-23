//! `.exp` on the command line: what was asked, and its answer from the
//! ledger.

use hydra_ledger::{Ledger, Pulse, Row, SnapshotKind, Source, Stamp, Who, Writer};
use hydra_net::eastern;

use crate::report;

/// What `.exp help` says.
pub const HELP: &[&str] = &[
    "exp session            this session: since the first pulse within the last day",
    "exp today              today's totals, since midnight on the game's clock",
    "exp hour               the last hour's gains and rate",
    "exp daily              ten days of totals, a line each",
    "exp last               the last ten pulses; exp instant, the last ten bounties, brooch rubs and lumps",
    "exp timing             how far apart the pulses came",
    "exp level              the level reached, what is left, and when at today's pace",
    "exp favor              Voln favor as last seen; exp resource, the profession's points",
    "exp report <from> <to>  the whole report over a span: times as 13:05, \"07-20 13:05\" or \"2026-07-20 13:05:52\"",
    "exp addgain <n>        a gain the bar did not state, typed in",
    "exp clean              drop rows with no gain; exp reset, every row of this character's (asks first)",
    "Nothing is ever sent to the game: the bars the game sends on its own are what is recorded.",
];

/// How many pulses `last` and `instant` show.
const SHOWN: usize = 10;
/// How many normal pulses `timing` looks at.
const TIMED: usize = 1000;

/// What was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    /// The words.
    Help,
    /// This session.
    Session,
    /// The last pulses; `true` for lumps and bounties only.
    Last(bool),
    /// Today.
    Today,
    /// Ten days.
    Daily,
    /// The last hour.
    Hour,
    /// Pulse timing.
    Timing,
    /// The level and its ETA.
    Level,
    /// The newest snapshots of a kind.
    Snapshots(SnapshotKind),
    /// The whole report from one time to another, Unix seconds.
    Report(i64, i64),
    /// A gain typed in.
    AddGain(i64),
    /// Drop rows with no gain.
    Clean,
    /// Ask before dropping everything.
    Reset,
    /// Drop everything.
    ConfirmReset,
}

/// The words after `exp`, at `now`. `Err` says what was wrong.
///
/// # Errors
///
/// A word that is not one of the commands, or a time not understood.
pub fn parse(rest: &str, now: i64) -> Result<Asked, String> {
    let words = quoted_words(rest);
    let word = words.first().map(|w| w.to_ascii_lowercase());
    Ok(match word.as_deref() {
        None | Some("help") => Asked::Help,
        Some("session") => Asked::Session,
        Some("last") => Asked::Last(false),
        Some("instant") => Asked::Last(true),
        Some("today") => Asked::Today,
        Some("daily") => Asked::Daily,
        Some("hour") => Asked::Hour,
        Some("timing") => Asked::Timing,
        Some("level") => Asked::Level,
        Some("favor") => Asked::Snapshots(SnapshotKind::Favor),
        Some("resource" | "resources") => Asked::Snapshots(SnapshotKind::Resource),
        Some("suffused") => Asked::Snapshots(SnapshotKind::Suffused),
        Some("report") => {
            let (Some(from), Some(to)) = (words.get(1), words.get(2)) else {
                return Err("say the span: exp report <from> <to>, as 13:05 15:02, \"07-20 13:05\" \"07-22 15:02\" or \"2026-07-20 13:05:52\" \"2026-07-22 15:02:22\".".to_owned());
            };
            let from = parse_time(from, now).ok_or_else(|| format!("`{from}` is not a time."))?;
            let to = parse_time(to, now).ok_or_else(|| format!("`{to}` is not a time."))?;
            Asked::Report(from, to)
        }
        Some("addgain") => {
            let gain = words
                .get(1)
                .and_then(|w| w.parse::<i64>().ok())
                .ok_or_else(|| "say the gain: exp addgain <n>.".to_owned())?;
            Asked::AddGain(gain)
        }
        Some("clean") => Asked::Clean,
        Some("reset") => Asked::Reset,
        Some("confirm_reset") => Asked::ConfirmReset,
        Some(other) => {
            return Err(format!(
                "`{other}` is not an exp word; exp help lists them."
            ));
        }
    })
}

/// Words, a quoted run of them one word.
fn quoted_words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut rest = text.trim();
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('"') {
            let (word, tail) = after.split_once('"').unwrap_or((after, ""));
            words.push(word.to_owned());
            rest = tail.trim_start();
        } else {
            let (word, tail) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            words.push(word.to_owned());
            rest = tail.trim_start();
        }
    }
    words
}

/// `HH:MM[:SS]` today, `MM-DD HH:MM[:SS]` this year, or `YYYY-MM-DD
/// HH:MM[:SS]`, on the game's clock, at `now`.
#[must_use]
pub fn parse_time(text: &str, now: i64) -> Option<i64> {
    let text = text.trim();
    let (day, clock) = match text.split_once(char::is_whitespace) {
        Some((day, clock)) => (Some(day), clock.trim()),
        None => (None, text),
    };
    let mut parts = clock.split(':');
    let h: i64 = parts.next()?.parse().ok()?;
    let m: i64 = parts.next()?.parse().ok()?;
    let s: i64 = parts.next().map_or(Some(0), |s| s.parse().ok())?;
    if parts.next().is_some() || h > 23 || m > 59 || s > 59 {
        return None;
    }
    let (year, month, day_of) = eastern::date(now);
    let date = match day {
        None => (year, month, day_of),
        Some(day) => {
            let mut parts = day.split('-');
            let first: i64 = parts.next()?.parse().ok()?;
            let second: i64 = parts.next()?.parse().ok()?;
            match parts.next() {
                None => (year, first, second),
                Some(third) => (first, second, third.parse().ok()?),
            }
        }
    };
    if !(1..=12).contains(&date.1) || !(1..=31).contains(&date.2) {
        return None;
    }
    Some(eastern::midnight(date) + h * 3600 + m * 60 + s)
}

/// Answer `asked` for `who` out of `ledger`, at `now`. Lines, in fixed
/// width. The reports read; `addgain`, `clean` and `reset` write.
///
/// # Errors
///
/// The ledger cannot be read or written.
pub fn answer(
    ledger: &Ledger,
    writer: &Writer,
    who: &Who,
    asked: &Asked,
    now: i64,
) -> Result<Vec<String>, String> {
    let reader = ledger.reader().map_err(|e| e.to_string())?;
    Ok(match *asked {
        Asked::AddGain(gain) => {
            let latest = reader.last_pulses(who, 1).map_err(|e| e.to_string())?;
            let (exp, axp) = latest.first().map_or((0, 0), |p| (p.exp, p.axp));
            let pulse = Pulse {
                who: who.clone(),
                stamp: Stamp {
                    at: now,
                    game_time: None,
                },
                exp,
                axp,
                exp_gained: gain,
                axp_gained: 0,
                instant: 0,
                fxp: None,
                fxp_max: None,
                until_next: None,
                lumnis: None,
                rpa: None,
                fashlonae: None,
                mind_percent: None,
                mind_text: None,
                source: Source::Manual,
            };
            writer
                .try_record(Row::Pulse(pulse))
                .map_err(|e| e.to_string())?;
            vec![format!("Added an experience gain of {gain} by hand.")]
        }
        Asked::Clean => {
            let dropped = ledger.prune_pulses(who, false).map_err(|e| e.to_string())?;
            vec![format!("Dropped {dropped} rows with no experience gained.")]
        }
        Asked::Reset => vec![
            "This drops every experience row of this character's, for good.".to_owned(),
            "To go on, say: exp confirm_reset".to_owned(),
        ],
        Asked::ConfirmReset => {
            let dropped = ledger.prune_pulses(who, true).map_err(|e| e.to_string())?;
            vec![format!("Dropped {dropped} rows; the next bar starts over.")]
        }
        _ => return read(ledger, who, asked, now),
    })
}

/// A whole line answered, `exp` and its words, as a window asks: the
/// lines, or what was wrong. Only the reports: a word that writes is
/// refused.
///
/// # Errors
///
/// The line is not `exp`, a word is not one of the reports, or the ledger
/// cannot be read.
pub fn run(ledger: &Ledger, who: &Who, line: &str, now: i64) -> Result<Vec<String>, String> {
    let line = line.trim().trim_start_matches(['.', ';']);
    let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    if !word.eq_ignore_ascii_case("exp") {
        return Err(format!("{word} is not an experience report."));
    }
    read(ledger, who, &parse(rest, now)?, now)
}

/// A report read for `who` out of `ledger`, at `now`. Lines, in fixed
/// width.
///
/// # Errors
///
/// The ledger cannot be read, or `asked` writes.
pub fn read(ledger: &Ledger, who: &Who, asked: &Asked, now: i64) -> Result<Vec<String>, String> {
    let name = who.character.as_str();
    let reader = ledger.reader().map_err(|e| e.to_string())?;
    let day = report::day_start(now);
    let read = |from: i64, to: i64| reader.pulses(who, from, to).map_err(|e| e.to_string());
    Ok(match *asked {
        Asked::Help => HELP.iter().map(|&l| l.to_owned()).collect(),
        Asked::Session => {
            let rows = read(now - eastern::DAY, i64::MAX)?;
            report::session(name, &rows)
        }
        Asked::Last(only_instant) => {
            let mut rows = reader
                .last_pulses(who, if only_instant { 1000 } else { SHOWN })
                .map_err(|e| e.to_string())?;
            if only_instant {
                rows.retain(|p| {
                    matches!(p.source, Source::Instant | Source::Bounty | Source::Brooch)
                });
                rows.truncate(SHOWN);
            }
            report::last(name, &rows, only_instant)
        }
        Asked::Today => report::today(name, &read(day, i64::MAX)?),
        Asked::Hour => report::hour(name, &read(now - eastern::HOUR, i64::MAX)?),
        Asked::Daily => report::daily(&read(now - 10 * eastern::DAY, i64::MAX)?, now),
        Asked::Timing => {
            let rows = reader.last_pulses(who, TIMED).map_err(|e| e.to_string())?;
            report::timing(&rows)
        }
        Asked::Level => {
            let latest = reader.last_pulses(who, 1).map_err(|e| e.to_string())?;
            report::level(name, latest.first(), &read(day, i64::MAX)?, now)
        }
        Asked::Snapshots(kind) => {
            let latest = reader.latest_snapshots(who).map_err(|e| e.to_string())?;
            let today = reader
                .snapshots(who, kind, day, i64::MAX)
                .map_err(|e| e.to_string())?;
            report::snapshots(kind, &latest, &today)
        }
        Asked::Report(from, to) => report::range(name, &read(from, to + 1)?, from, to),
        Asked::AddGain(_) | Asked::Clean | Asked::Reset | Asked::ConfirmReset => {
            return Err("that changes the ledger: it is typed, never clicked.".to_owned());
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_read_with_their_quotes() {
        let now = eastern::midnight((2026, 7, 22)) + 10 * 3600;
        assert_eq!(parse("", now), Ok(Asked::Help));
        assert_eq!(parse("Instant", now), Ok(Asked::Last(true)));
        assert_eq!(parse("addgain 250", now), Ok(Asked::AddGain(250)));
        assert!(parse("addgain", now).is_err());
        assert!(parse("bogus", now).is_err());
        assert_eq!(
            parse("report 13:05 15:02", now),
            Ok(Asked::Report(
                eastern::midnight((2026, 7, 22)) + 13 * 3600 + 5 * 60,
                eastern::midnight((2026, 7, 22)) + 15 * 3600 + 2 * 60
            ))
        );
        assert_eq!(
            parse("report \"07-20 13:05\" \"2025-07-22 15:02:22\"", now),
            Ok(Asked::Report(
                eastern::midnight((2026, 7, 20)) + 13 * 3600 + 5 * 60,
                eastern::midnight((2025, 7, 22)) + 15 * 3600 + 2 * 60 + 22
            ))
        );
        assert!(parse("report 13:05", now).is_err());
        assert!(parse("report 25:00 15:02", now).is_err());
    }

    #[test]
    fn the_answers_come_out_of_a_ledger() {
        let dir = std::env::temp_dir().join(format!("hydra-exp-cmd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ledger = Ledger::open(Ledger::path_in(&dir)).unwrap();
        let writer = ledger.writer().unwrap();
        let who = Who::new("prime", "Nisugi");
        let now = eastern::midnight((2026, 7, 22)) + 10 * 3600;

        let said = answer(&ledger, &writer, &who, &Asked::Level, now).unwrap();
        assert_eq!(said, ["No pulses recorded yet for Nisugi."]);
        let said = answer(&ledger, &writer, &who, &Asked::AddGain(300), now).unwrap();
        assert_eq!(said, ["Added an experience gain of 300 by hand."]);
        // The writer's thread has the row; the next read waits for it.
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(writer.flush())
            .unwrap();
        let said = answer(&ledger, &writer, &who, &Asked::Today, now).unwrap();
        assert_eq!(said[1], "  Total gained: 300");
        assert_eq!(said[2], "    Normal:     300");
        let said = answer(&ledger, &writer, &who, &Asked::Reset, now).unwrap();
        assert_eq!(said.len(), 2);
        let said = answer(&ledger, &writer, &who, &Asked::ConfirmReset, now).unwrap();
        assert_eq!(said, ["Dropped 1 rows; the next bar starts over."]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
