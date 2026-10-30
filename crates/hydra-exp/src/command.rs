//! `.exp` on the command line: what was asked, and its answer from the
//! ledger.

use hydra_ledger::{Ledger, Pulse, Row, SnapshotKind, Source, Stamp, Who, Writer};
use hydra_net::eastern;
use hydra_report::Report;

use crate::{analysis, report};

/// What `.exp help` says.
pub const HELP: &[&str] = &[
    "exp session            this session: since the first pulse within the last day",
    "exp today              today's totals, since midnight on the game's clock",
    "exp hours [n]          the last 24 hours (or n), a bar an hour, with the mind state and the idle time",
    "exp mind [span]        where the time went: each mind state's share, the pool at its cap, the pulses' spacing",
    "exp week               seven days, a bar each, against the seven before",
    "exp clock [days]       the average by hour of the day over 14 days (or days)",
    "exp hunts [n|span]     the last ten hunts (or n): length, kills, what was absorbed, the rate",
    "exp bonus [span]       each bonus on against off, a pulse's worth either way; where the gains came from",
    "exp all                every character today on one table",
    "exp daily              ten days of totals, a line each",
    "exp last               the last ten pulses; exp instant, the last ten bounties, brooch rubs and lumps",
    "exp level              the level reached, what is left, and when at today's, the week's and the best day's pace",
    "a span is today (the default), week, or two times as exp report takes them",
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
/// How many hours `hours` shows unasked, and the most it will.
const HOURS: usize = 24;
const HOURS_MOST: usize = 24 * 14;
/// How many days `clock` averages over unasked, and the most it will.
const CLOCK_DAYS: i64 = 14;
const CLOCK_MOST: i64 = 90;
/// How many hunts `hunts` shows unasked.
const HUNTS: usize = 10;

/// A span a report covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Span {
    /// Since midnight on the game's clock.
    Today,
    /// The last seven days, today included.
    Week,
    /// From one time to another, Unix seconds.
    Between(i64, i64),
}

impl Span {
    /// The words after a report's own: nothing for today, `today`,
    /// `week`, or two times.
    fn parse(words: &[String], now: i64) -> Result<Self, String> {
        Ok(
            match words.first().map(|w| w.to_ascii_lowercase()).as_deref() {
                None | Some("today") => Self::Today,
                Some("week") => Self::Week,
                Some(from) => {
                    let to = words
                        .get(1)
                        .ok_or_else(|| "say the span: today, week, or two times.".to_owned())?;
                    Self::Between(
                        parse_time(from, now).ok_or_else(|| format!("`{from}` is not a time."))?,
                        parse_time(to, now).ok_or_else(|| format!("`{to}` is not a time."))? + 1,
                    )
                }
            },
        )
    }

    /// `from <= at < to` at `now`.
    #[must_use]
    pub fn bounds(self, now: i64) -> (i64, i64) {
        let day = report::day_start(now);
        match self {
            Self::Today => (day, i64::MAX),
            Self::Week => (day - 6 * eastern::DAY, i64::MAX),
            Self::Between(from, to) => (from, to),
        }
    }

    /// Said after a report's title.
    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::Today => "today".to_owned(),
            Self::Week => "this week".to_owned(),
            Self::Between(from, to) => {
                format!("{} to {}", report::stamp(from), report::stamp(to - 1))
            }
        }
    }
}

/// Which hunts `hunts` lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HuntPick {
    /// The newest so many.
    Last(usize),
    /// Those that opened in a span.
    In(Span),
}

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
    /// The last so many hours, a bar each.
    Hours(usize),
    /// Where the time went, by mind state.
    Mind(Span),
    /// Seven days against the seven before.
    Week,
    /// By hour of the day, over so many days.
    Clock(i64),
    /// By hunt.
    Hunts(HuntPick),
    /// Each bonus on against off.
    Bonus(Span),
    /// Every character today.
    All,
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
        Some("hours") => Asked::Hours(match words.get(1) {
            None => HOURS,
            Some(n) => n
                .parse::<usize>()
                .ok()
                .filter(|n| (1..=HOURS_MOST).contains(n))
                .ok_or_else(|| format!("`{n}` is not a count of hours, 1 to {HOURS_MOST}."))?,
        }),
        Some("mind") => Asked::Mind(Span::parse(&words[1..], now)?),
        Some("week") => Asked::Week,
        Some("clock") => Asked::Clock(match words.get(1) {
            None => CLOCK_DAYS,
            Some(n) => n
                .parse::<i64>()
                .ok()
                .filter(|n| (1..=CLOCK_MOST).contains(n))
                .ok_or_else(|| format!("`{n}` is not a count of days, 1 to {CLOCK_MOST}."))?,
        }),
        Some("hunts" | "hunt") => Asked::Hunts(match words.get(1) {
            None => HuntPick::Last(HUNTS),
            Some(n) if n.parse::<usize>().is_ok() => {
                HuntPick::Last(n.parse::<usize>().unwrap_or(HUNTS).max(1))
            }
            Some(_) => HuntPick::In(Span::parse(&words[1..], now)?),
        }),
        Some("bonus" | "bonuses") => Asked::Bonus(Span::parse(&words[1..], now)?),
        Some("all" | "everyone") => Asked::All,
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
    run_report(ledger, who, line, now).map(|report| report.text())
}

/// A whole line answered as blocks, for a window that draws them.
///
/// # Errors
///
/// The line is not `exp`, a word is not one of the reports, or the ledger
/// cannot be read.
pub fn run_report(ledger: &Ledger, who: &Who, line: &str, now: i64) -> Result<Report, String> {
    let line = line.trim().trim_start_matches(['.', ';']);
    let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    if !word.eq_ignore_ascii_case("exp") {
        return Err(format!("{word} is not an experience report."));
    }
    read_report(ledger, who, &parse(rest, now)?, now)
}

/// A report read for `who` out of `ledger`, at `now`. Lines, in fixed
/// width.
///
/// # Errors
///
/// The ledger cannot be read, or `asked` writes.
pub fn read(ledger: &Ledger, who: &Who, asked: &Asked, now: i64) -> Result<Vec<String>, String> {
    read_report(ledger, who, asked, now).map(|report| report.text())
}

/// A report read for `who` out of `ledger`, at `now`, as blocks. The
/// reports that add a span up are lines still; the ones across time are
/// charts and tables.
///
/// # Errors
///
/// The ledger cannot be read, or `asked` writes.
pub fn read_report(ledger: &Ledger, who: &Who, asked: &Asked, now: i64) -> Result<Report, String> {
    let name = who.character.as_str();
    let reader = ledger.reader().map_err(|e| e.to_string())?;
    let day = report::day_start(now);
    let read = |from: i64, to: i64| reader.pulses(who, from, to).map_err(|e| e.to_string());
    let lines = Report::from_lines;
    Ok(match *asked {
        Asked::Help => lines(HELP.iter().map(|&l| l.to_owned()).collect()),
        Asked::Session => {
            let rows = read(now - eastern::DAY, i64::MAX)?;
            lines(report::session(name, &rows))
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
            lines(report::last(name, &rows, only_instant))
        }
        Asked::Today => lines(report::today(name, &read(day, i64::MAX)?)),
        Asked::Hour => lines(report::hour(name, &read(now - eastern::HOUR, i64::MAX)?)),
        Asked::Hours(count) => {
            let hours = i64::try_from(count).unwrap_or(24);
            let rows = read(now - hours * eastern::HOUR, i64::MAX)?;
            analysis::hours(name, &rows, now, count)
        }
        Asked::Mind(span) => {
            let (from, to) = span.bounds(now);
            analysis::mind(name, &read(from, to)?, &span.label())
        }
        Asked::Week => analysis::week(name, &read(day - 13 * eastern::DAY, i64::MAX)?, now),
        Asked::Clock(days) => {
            let rows = read(day - (days - 1) * eastern::DAY, i64::MAX)?;
            analysis::clock_of_day(name, &rows, days)
        }
        Asked::Hunts(pick) => hunts_report(&reader, who, name, pick, now)?,
        Asked::Bonus(span) => {
            let (from, to) = span.bounds(now);
            analysis::bonus(name, &read(from, to)?, &span.label())
        }
        Asked::All => {
            let mut seats = Vec::new();
            for who in reader.characters().map_err(|e| e.to_string())? {
                let today = reader
                    .pulses(&who, day, i64::MAX)
                    .map_err(|e| e.to_string())?;
                let latest = reader
                    .last_pulses(&who, 1)
                    .map_err(|e| e.to_string())?
                    .pop();
                seats.push(analysis::Seat { who, today, latest });
            }
            analysis::everyone(&seats, now)
        }
        Asked::Daily => lines(report::daily(
            &read(now - 10 * eastern::DAY, i64::MAX)?,
            now,
        )),
        Asked::Timing => {
            let rows = reader.last_pulses(who, TIMED).map_err(|e| e.to_string())?;
            lines(report::timing(&rows))
        }
        Asked::Level => {
            let latest = reader.last_pulses(who, 1).map_err(|e| e.to_string())?;
            let week = read(day - 6 * eastern::DAY, i64::MAX)?;
            let today: Vec<Pulse> = week.iter().filter(|p| p.stamp.at >= day).cloned().collect();
            analysis::level(name, latest.first(), &today, &week, now)
        }
        Asked::Snapshots(kind) => {
            let latest = reader.latest_snapshots(who).map_err(|e| e.to_string())?;
            let today = reader
                .snapshots(who, kind, day, i64::MAX)
                .map_err(|e| e.to_string())?;
            lines(report::snapshots(kind, &latest, &today))
        }
        Asked::Report(from, to) => lines(report::range(name, &read(from, to + 1)?, from, to)),
        Asked::AddGain(_) | Asked::Clean | Asked::Reset | Asked::ConfirmReset => {
            return Err("that changes the ledger: it is typed, never clicked.".to_owned());
        }
    })
}

/// `exp hunts`: the hunts `pick` names, with the pulses while they ran.
fn hunts_report(
    reader: &hydra_ledger::Reader,
    who: &Who,
    name: &str,
    pick: HuntPick,
    now: i64,
) -> Result<Report, String> {
    let (hunts, label) = match pick {
        HuntPick::Last(n) => (
            reader
                .hunts(who, 0, i64::MAX, n)
                .map_err(|e| e.to_string())?,
            format!("the last {n}"),
        ),
        HuntPick::In(span) => {
            let (from, to) = span.bounds(now);
            (
                reader
                    .hunts(who, from, to, usize::MAX)
                    .map_err(|e| e.to_string())?,
                span.label(),
            )
        }
    };
    let first = hunts.iter().map(|h| h.started_at).min().unwrap_or(0);
    let last = hunts.iter().map(|h| h.ended_at).max().unwrap_or(0);
    let pulses = reader
        .pulses(who, first, last + 1)
        .map_err(|e| e.to_string())?;
    Ok(analysis::hunts(name, &hunts, &pulses, &label))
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
        assert_eq!(parse("hours", now), Ok(Asked::Hours(24)));
        assert_eq!(parse("hours 12", now), Ok(Asked::Hours(12)));
        assert!(parse("hours 0", now).is_err());
        assert_eq!(parse("mind", now), Ok(Asked::Mind(Span::Today)));
        assert_eq!(parse("mind week", now), Ok(Asked::Mind(Span::Week)));
        assert_eq!(
            parse("bonus 13:05 15:02", now),
            Ok(Asked::Bonus(Span::Between(
                eastern::midnight((2026, 7, 22)) + 13 * 3600 + 5 * 60,
                eastern::midnight((2026, 7, 22)) + 15 * 3600 + 2 * 60 + 1
            )))
        );
        assert!(parse("mind 13:05", now).is_err());
        assert_eq!(parse("clock 30", now), Ok(Asked::Clock(30)));
        assert_eq!(parse("hunts", now), Ok(Asked::Hunts(HuntPick::Last(10))));
        assert_eq!(parse("hunts 20", now), Ok(Asked::Hunts(HuntPick::Last(20))));
        assert_eq!(
            parse("hunts week", now),
            Ok(Asked::Hunts(HuntPick::In(Span::Week)))
        );
        assert_eq!(parse("all", now), Ok(Asked::All));
        assert_eq!(parse("week", now), Ok(Asked::Week));
        assert_eq!(Span::Week.bounds(now).0, eastern::midnight((2026, 7, 16)));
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
