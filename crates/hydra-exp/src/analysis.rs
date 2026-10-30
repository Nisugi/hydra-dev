//! The reports that look across time rather than add a span up: by the
//! hour, by the day, by the hour of the day, by the mind's state, by the
//! hunt, by the bonus, and every character at once. Each draws its bars
//! in text, for a pane of fixed-width lines.

use std::fmt::Write as _;

use hydra_ledger::row::HuntSummary;
use hydra_ledger::{Pulse, Source, Who};
use hydra_net::eastern;

use crate::levels;
use crate::report::{GAP, PULSE_STAND_IN, clock, rate, stamp};

/// How wide the widest bar is drawn.
const BAR: usize = 24;

/// The mind's states, emptiest first, as the bar words them.
const MIND_ORDER: [&str; 8] = [
    "clear as a bell",
    "fresh and clear",
    "clear",
    "muddled",
    "becoming numbed",
    "numbed",
    "must rest",
    "saturated",
];

/// Idle this long inside an hour is said.
const IDLE_SAID: i64 = 10 * 60;

/// A hunt shorter than this, or with no kill, is left out of the best and
/// worst.
const HUNT_COUNTS: i64 = 5 * 60;

/// The row of `rows` that `same` picks, made by `new` when none is.
fn slot<T>(rows: &mut Vec<T>, same: impl Fn(&T) -> bool, new: impl FnOnce() -> T) -> &mut T {
    let i = rows.iter().position(same).unwrap_or_else(|| {
        rows.push(new());
        rows.len() - 1
    });
    &mut rows[i]
}

/// A bar `value` long against `max`, `BAR` wide at most.
fn bar(value: i64, max: i64) -> String {
    let wide = i64::try_from(BAR).unwrap_or(0);
    let cells = if max > 0 && value > 0 {
        usize::try_from((value * wide + max - 1) / max).unwrap_or(0)
    } else {
        0
    };
    format!("{:<BAR$}", "█".repeat(cells.min(BAR)))
}

/// `1,234,567`.
fn commas(n: i64) -> String {
    let digits = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// `2h 05m`, or `41m`, or `30s`.
fn length(seconds: i64) -> String {
    if seconds >= 3600 {
        format!("{}h {:02}m", seconds / 3600, seconds % 3600 / 60)
    } else if seconds >= 60 {
        format!("{}m", seconds / 60)
    } else {
        format!("{seconds}s")
    }
}

/// `3 min ago`, `2 h ago`, `4 d ago`.
fn ago(seconds: i64) -> String {
    if seconds < 60 {
        "just now".to_owned()
    } else if seconds < 3600 {
        format!("{} min ago", seconds / 60)
    } else if seconds < eastern::DAY {
        format!("{} h ago", seconds / 3600)
    } else {
        format!("{} d ago", seconds / eastern::DAY)
    }
}

/// Which gain the span is about: whichever moved more, which is
/// ascension once the character is capped and experience before.
fn unit_of(pulses: &[Pulse]) -> &'static str {
    let exp: i64 = pulses.iter().map(|p| p.exp_gained).sum();
    let axp: i64 = pulses.iter().map(|p| p.axp_gained).sum();
    if axp > exp { "ascension" } else { "exp" }
}

/// The pulse's gain in `unit`.
fn gained(p: &Pulse, unit: &str) -> i64 {
    if unit == "exp" {
        p.exp_gained
    } else {
        p.axp_gained
    }
}

/// A normal pulse that absorbed something.
fn absorbed(p: &Pulse) -> bool {
    p.source == Source::Normal && (p.exp_gained > 0 || p.axp_gained > 0)
}

/// The seconds each pulse stands for: up to the next one, a gap counting
/// as one pulse's worth. `pulses` oldest first.
fn dwell(pulses: &[Pulse]) -> Vec<i64> {
    let mut out: Vec<i64> = pulses
        .windows(2)
        .map(|w| {
            let gap = w[1].stamp.at - w[0].stamp.at;
            if gap <= GAP { gap } else { PULSE_STAND_IN }
        })
        .collect();
    if !pulses.is_empty() {
        out.push(PULSE_STAND_IN);
    }
    out
}

/// Seconds spent absorbing over `pulses`, oldest first.
fn active(pulses: &[Pulse]) -> i64 {
    dwell(pulses).iter().sum()
}

/// Seconds since midnight Eastern at `at`.
fn seconds_into_day(at: i64) -> i64 {
    (at + eastern::offset(at)).rem_euclid(eastern::DAY)
}

/// The Eastern hour `at` falls in, as the Unix time of its start.
fn hour_start(at: i64) -> i64 {
    at - seconds_into_day(at) % eastern::HOUR
}

/// The mind state most of `pulses` sat in, with its share of them.
fn mostly(pulses: &[&Pulse]) -> Option<(String, usize)> {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for p in pulses {
        let Some(text) = p.mind_text.as_deref() else {
            continue;
        };
        match counts.iter_mut().find(|(t, _)| *t == text) {
            Some(c) => c.1 += 1,
            None => counts.push((text, 1)),
        }
    }
    let all: usize = counts.iter().map(|c| c.1).sum();
    counts
        .into_iter()
        .max_by_key(|c| c.1)
        .map(|(text, n)| (text.to_owned(), n * 100 / all.max(1)))
}

/// The day of the week's name for the Unix time `at`, Eastern.
fn weekday(at: i64) -> &'static str {
    let days = (at + eastern::offset(at)).div_euclid(eastern::DAY);
    ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
        [usize::try_from(eastern::weekday(days)).unwrap_or(0)]
}

/// The last `count` hours, one bar each, newest last: what was gained,
/// the mind state the hour mostly sat in, and the time idle. `pulses`
/// oldest first, from the first of those hours.
#[must_use]
pub fn hours(name: &str, pulses: &[Pulse], now: i64, count: usize) -> Vec<String> {
    let unit = unit_of(pulses);
    let count = i64::try_from(count.max(1)).unwrap_or(24);
    let last = hour_start(now);
    let first = last - (count - 1) * eastern::HOUR;
    let mut rows: Vec<(i64, i64, Vec<&Pulse>)> = (0..count)
        .map(|i| (first + i * eastern::HOUR, 0, Vec::new()))
        .collect();
    for p in pulses {
        let at = hour_start(p.stamp.at);
        if let Some(row) = rows.iter_mut().find(|r| r.0 == at) {
            row.1 += gained(p, unit);
            row.2.push(p);
        }
    }
    let max = rows.iter().map(|r| r.1).max().unwrap_or(0);
    let mut lines = vec![format!(
        "{name}, {unit} by hour, the last {count} (newest last):"
    )];
    let mut active_hours = 0;
    let mut total = 0;
    for (start, got, in_hour) in &rows {
        let owned: Vec<Pulse> = in_hour.iter().map(|p| (*p).clone()).collect();
        let spent = active(&owned);
        let elapsed = if *start == last {
            now - start
        } else {
            eastern::HOUR
        };
        let idle = (elapsed - spent).max(0);
        let mut tail = String::new();
        if let Some((state, share)) = mostly(in_hour) {
            tail = if share == 100 {
                state
            } else {
                format!("{state} {share}%")
            };
        }
        if idle >= IDLE_SAID && !in_hour.is_empty() {
            let _ = write!(tail, "  (idle {})", length(idle));
        } else if in_hour.is_empty() {
            tail.push_str("away");
        }
        if *got > 0 {
            active_hours += 1;
            total += got;
        }
        let day = if seconds_into_day(*start) < eastern::HOUR {
            weekday(*start)
        } else {
            ""
        };
        lines.push(format!(
            "{:>3} {}  {} {:>8}  {}",
            day,
            &clock(*start)[..5],
            bar(*got, max),
            commas(*got),
            tail.trim_end()
        ));
    }
    if active_hours > 0 {
        lines.push(format!(
            "best {}   mean of the {active_hours} active hours {}   total {}",
            commas(max),
            commas(total / active_hours),
            commas(total)
        ));
    } else {
        lines.push(format!("Nothing absorbed in the last {count} hours."));
    }
    lines
}

/// Where the time went: the share of it at each mind state and what a
/// pulse absorbed there, the field pool at its cap or empty, and how far
/// apart the pulses came. `pulses` oldest first; `span` names them.
#[must_use]
pub fn mind(name: &str, pulses: &[Pulse], span: &str) -> Vec<String> {
    if pulses.is_empty() {
        return vec![format!("No pulses for {name} {span}.")];
    }
    let unit = unit_of(pulses);
    let times = dwell(pulses);
    let all_time: i64 = times.iter().sum();
    // (state, seconds, pulses absorbing, gained on those)
    let mut states: Vec<(&str, i64, i64, i64)> = Vec::new();
    for (p, &secs) in pulses.iter().zip(&times) {
        let state = p.mind_text.as_deref().unwrap_or("unknown");
        let row = slot(&mut states, |s| s.0 == state, || (state, 0, 0, 0));
        row.1 += secs;
        if absorbed(p) {
            row.2 += 1;
            row.3 += gained(p, unit);
        }
    }
    states.sort_by_key(|s| {
        MIND_ORDER
            .iter()
            .position(|m| *m == s.0)
            .unwrap_or(MIND_ORDER.len())
    });
    let max = states.iter().map(|s| s.1).max().unwrap_or(0);
    let mut lines = vec![
        format!("{name}, the mind {span} ({} absorbing):", length(all_time)),
        format!(
            "{:<16} {:<BAR$} {:>5} {:>7} {:>9} {:>10}",
            "state",
            "",
            "time",
            "pulses",
            &format!("{unit}/pulse"),
            unit
        ),
    ];
    for (state, secs, n, got) in &states {
        lines.push(format!(
            "{:<16} {} {:>4}% {:>7} {:>9} {:>10}",
            state,
            bar(*secs, max),
            secs * 100 / all_time.max(1),
            n,
            if *n > 0 {
                commas(got / n)
            } else {
                "-".to_owned()
            },
            commas(*got)
        ));
    }
    if let Some(pool) = pool_line(pulses, &times) {
        lines.push(String::new());
        lines.push(pool);
    }
    lines.extend(spacing_line(pulses));
    lines
}

/// The field pool over `pulses` with the seconds each stands for: at its
/// cap the kills are wasted, empty there is nothing to absorb.
fn pool_line(pulses: &[Pulse], times: &[i64]) -> Option<String> {
    let pools: Vec<(i64, u32, u32)> = pulses
        .iter()
        .zip(times)
        .filter_map(|(p, &secs)| Some((secs, p.fxp?, p.fxp_max?)))
        .filter(|(_, _, max)| *max > 0)
        .collect();
    if pools.is_empty() {
        return None;
    }
    let pooled: i64 = pools.iter().map(|p| p.0).sum::<i64>().max(1);
    let capped: i64 = pools.iter().filter(|(_, f, m)| f >= m).map(|p| p.0).sum();
    let empty: i64 = pools.iter().filter(|(_, f, _)| *f == 0).map(|p| p.0).sum();
    #[allow(clippy::cast_precision_loss)]
    let fullness = pools
        .iter()
        .map(|(secs, f, m)| *secs as f64 * f64::from((*f).min(*m)) / f64::from(*m))
        .sum::<f64>()
        * 100.0
        / pooled as f64;
    Some(format!(
        "field pool: at its cap {}% of the time (kills past it absorb nothing), empty {}%, {fullness:.0}% full on average",
        capped * 100 / pooled,
        empty * 100 / pooled
    ))
}

/// How far apart the absorbing pulses came, short of a break.
fn spacing_line(pulses: &[Pulse]) -> Option<String> {
    let mut gaps: Vec<i64> = pulses
        .iter()
        .filter(|p| absorbed(p))
        .map(|p| p.stamp.at)
        .collect::<Vec<_>>()
        .windows(2)
        .map(|w| w[1] - w[0])
        .filter(|gap| *gap <= GAP)
        .collect();
    if gaps.is_empty() {
        return None;
    }
    gaps.sort_unstable();
    Some(format!(
        "pulses: {} absorbing, {}s apart in the middle, {}s at the closest, {}s at the widest short of a break",
        gaps.len() + 1,
        gaps[gaps.len() / 2],
        gaps[0],
        gaps[gaps.len() - 1]
    ))
}

/// What a day added up to.
#[derive(Default, Clone)]
struct Day {
    got: i64,
    axp: i64,
    pulses: Vec<Pulse>,
}

/// `pulses` by Eastern day, as (midnight, day), oldest first.
fn by_day(pulses: &[Pulse], unit: &str) -> Vec<(i64, Day)> {
    let mut days: Vec<(i64, Day)> = Vec::new();
    for p in pulses {
        let midnight = eastern::midnight(eastern::date(p.stamp.at));
        let day = &mut slot(
            &mut days,
            |d| d.0 == midnight,
            || (midnight, Day::default()),
        )
        .1;
        day.got += gained(p, unit);
        day.axp += p.axp_gained;
        day.pulses.push(p.clone());
    }
    days.sort_by_key(|d| d.0);
    days
}

/// The line for the seven days before this week's, against `total`.
fn week_before(days: &[(i64, Day)], today: i64, total: i64) -> String {
    let before: Vec<&Day> = (7..14)
        .filter_map(|back| {
            let midnight = eastern::midnight(eastern::date(
                today - back * eastern::DAY + eastern::HOUR * 12,
            ));
            days.iter().find(|d| d.0 == midnight).map(|d| &d.1)
        })
        .collect();
    if before.is_empty() {
        return format!("{:<14} {:<BAR$} {:>10}", "week before", "", "-");
    }
    let then: i64 = before.iter().map(|d| d.got).sum();
    let change = if then > 0 {
        format!("  {:+}%", (total - then) * 100 / then)
    } else {
        String::new()
    };
    format!(
        "{:<14} {:<BAR$} {:>10}   {} a day played, {} of 7 played{change}",
        "week before",
        "",
        commas(then),
        commas(then / i64::try_from(before.len()).unwrap_or(1)),
        before.len()
    )
}

/// The last seven days, a bar each, against the seven before them.
/// `pulses` oldest first, from fourteen days back.
#[must_use]
pub fn week(name: &str, pulses: &[Pulse], now: i64) -> Vec<String> {
    let unit = unit_of(pulses);
    let today = eastern::midnight(eastern::date(now));
    let days = by_day(pulses, unit);
    let day_at = |midnight: i64| days.iter().find(|d| d.0 == midnight).map(|d| &d.1);
    let this: Vec<(i64, Option<&Day>)> = (0..7)
        .rev()
        .map(|back| {
            let midnight = eastern::midnight(eastern::date(
                today - back * eastern::DAY + eastern::HOUR * 12,
            ));
            (midnight, day_at(midnight))
        })
        .collect();
    let max = this
        .iter()
        .filter_map(|d| d.1.map(|d| d.got))
        .max()
        .unwrap_or(0);
    let mut lines = vec![
        format!("{name}, {unit} by day, this week:"),
        format!(
            "{:<14} {:<BAR$} {:>10} {:>10} {:>8} {:>7}",
            "day", "", unit, "per hour", "active", "pulses"
        ),
    ];
    let mut total = 0;
    let mut best: Option<(i64, i64)> = None;
    let mut worst: Option<(i64, i64)> = None;
    for (midnight, day) in &this {
        let label = format!(
            "{} {}{}",
            weekday(*midnight),
            &eastern::format(eastern::date(*midnight))[5..],
            if *midnight == today { "*" } else { "" }
        );
        match day {
            Some(day) => {
                let (per_hour, spent, _) = rate(&day.pulses);
                total += day.got;
                if best.is_none_or(|b| day.got > b.1) {
                    best = Some((*midnight, day.got));
                }
                if worst.is_none_or(|w| day.got < w.1) {
                    worst = Some((*midnight, day.got));
                }
                lines.push(format!(
                    "{label:<14} {} {:>10} {:>10} {:>8} {:>7}",
                    bar(day.got, max),
                    commas(day.got),
                    commas(per_hour),
                    length(spent),
                    day.pulses.len()
                ));
            }
            None => lines.push(format!("{label:<14} {:<BAR$} {:>10}", "", "-")),
        }
    }
    let played = this.iter().filter(|d| d.1.is_some()).count().max(1);
    lines.push(format!(
        "{:<14} {:<BAR$} {:>10}   {} a day played, {played} of 7 played",
        "this week",
        "",
        commas(total),
        commas(total / i64::try_from(played).unwrap_or(1))
    ));
    lines.push(week_before(&days, today, total));
    if let (Some(best), Some(worst)) = (best, worst)
        && best.0 != worst.0
    {
        lines.push(format!(
            "best {} {}, worst {} {}",
            weekday(best.0),
            commas(best.1),
            weekday(worst.0),
            commas(worst.1)
        ));
    }
    lines.push("* today; per hour is on the time absorbing".to_owned());
    lines
}

/// When in the day the gains come: the average over `days` for each hour
/// of the clock, a bar each. `pulses` oldest first, from `days` back.
#[must_use]
pub fn clock_of_day(name: &str, pulses: &[Pulse], days: i64) -> Vec<String> {
    let unit = unit_of(pulses);
    let days = days.max(1);
    let mut hours: [(i64, Vec<i64>); 24] = std::array::from_fn(|_| (0, Vec::new()));
    for p in pulses {
        let hour = usize::try_from(seconds_into_day(p.stamp.at) / eastern::HOUR).unwrap_or(0) % 24;
        hours[hour].0 += gained(p, unit);
        let day = (p.stamp.at + eastern::offset(p.stamp.at)).div_euclid(eastern::DAY);
        if !hours[hour].1.contains(&day) {
            hours[hour].1.push(day);
        }
    }
    let max = hours.iter().map(|h| h.0 / days).max().unwrap_or(0);
    let mut lines = vec![
        format!("{name}, {unit} by hour of the day, averaged over {days} days:"),
        format!("{:<5} {:<BAR$} {:>10} {}", "hour", "", "a day", "played on"),
    ];
    let mut best: Option<(usize, i64)> = None;
    for (hour, (got, on)) in hours.iter().enumerate() {
        let average = got / days;
        if average > 0 && best.is_none_or(|b| average > b.1) {
            best = Some((hour, average));
        }
        lines.push(format!(
            "{hour:02}:00 {} {:>10} {}",
            bar(average, max),
            if *got > 0 {
                commas(average)
            } else {
                "-".to_owned()
            },
            if on.is_empty() {
                String::new()
            } else {
                format!("{} of {days} days", on.len())
            }
        ));
    }
    if let Some((hour, average)) = best {
        lines.push(format!(
            "best hour {hour:02}:00, {} a day; an hour not played counts as nothing",
            commas(average)
        ));
    } else {
        lines.push(format!("Nothing absorbed in the last {days} days."));
    }
    lines
}

/// The level reached, what is left, and when it comes at today's pace,
/// at the week's, and at the best day's. `today` and `week` oldest first.
#[must_use]
pub fn level(
    name: &str,
    latest: Option<&Pulse>,
    today: &[Pulse],
    week: &[Pulse],
    now: i64,
) -> Vec<String> {
    let Some(latest) = latest else {
        return vec![format!("No pulses recorded yet for {name}.")];
    };
    let mut lines = vec![
        format!("{name}: {}", levels::label(latest.exp)),
        format!(
            "  total exp {} (ascension {}), last pulse {}",
            commas(i64::try_from(latest.exp).unwrap_or(i64::MAX)),
            commas(i64::try_from(latest.axp).unwrap_or(i64::MAX)),
            ago(now - latest.stamp.at)
        ),
    ];
    let capped = levels::level_for(latest.exp) >= 100;
    let left = if capped {
        0
    } else {
        latest.until_next.map_or(0, i64::from)
    };
    let week_days = by_day(week, "exp");
    let week_total: i64 = week_days.iter().map(|d| d.1.got).sum();
    let today_total: i64 = today.iter().map(|p| p.exp_gained).sum();
    let week_axp: i64 = week.iter().map(|p| p.axp_gained).sum();
    let today_axp: i64 = today.iter().map(|p| p.axp_gained).sum();
    if left > 0 {
        lines.push(format!("  to next level: {}", commas(left)));
        // Today's pace is on the time absorbing; the week's and the best
        // day's are a calendar day's worth.
        let (per_hour, spent, _) = rate(today);
        if per_hour > 0 && spent >= 60 {
            let hours = left / per_hour;
            lines.push(format!(
                "  at today's pace ({} an hour absorbing): {} of play",
                commas(per_hour),
                length(hours * 3600 + (left % per_hour) * 3600 / per_hour)
            ));
        }
        let played = i64::try_from(week_days.len()).unwrap_or(1).max(1);
        if week_total > 0 {
            let per_day = week_total / played;
            let days = left / per_day.max(1);
            lines.push(format!(
                "  at this week's pace ({} a day played, {played} of 7 played): {days} days, {}",
                commas(per_day),
                eastern::format(eastern::date(now + days * eastern::DAY))
            ));
        }
        if let Some(best) = week_days.iter().max_by_key(|d| d.1.got)
            && best.1.got > 0
            && week_days.len() > 1
        {
            let days = left / best.1.got;
            lines.push(format!(
                "  at the best day's pace ({} {}): {days} days, {}",
                weekday(best.0),
                commas(best.1.got),
                eastern::format(eastern::date(now + days * eastern::DAY))
            ));
        }
    }
    lines.push(format!(
        "  today {} exp, {} ascension; this week {} exp, {} ascension",
        commas(today_total),
        commas(today_axp),
        commas(week_total),
        commas(week_axp)
    ));
    // At the cap the pace is in whatever still moves, ascension or the
    // experience past the last level.
    if capped {
        let unit = unit_of(week);
        let played = i64::try_from(week_days.len()).unwrap_or(1).max(1);
        let a_day = if unit == "exp" { week_total } else { week_axp } / played;
        let (per_hour, spent, _) = rate(today);
        lines.push(format!(
            "  at the cap: {unit} {} a day played, {} an hour absorbing today ({} of it)",
            commas(a_day),
            commas(if spent >= 60 { per_hour } else { 0 }),
            length(spent)
        ));
    }
    lines
}

/// Each hunt with what was absorbed while it ran: its length, its kills,
/// the gain and the rate, the creature seen most, its id a link to its
/// combat report. `hunts` newest first; `pulses` cover them, oldest first.
#[must_use]
pub fn hunts(name: &str, hunts: &[HuntSummary], pulses: &[Pulse], span: &str) -> Vec<String> {
    if hunts.is_empty() {
        return vec![format!("No hunts for {name} {span}.")];
    }
    let unit = unit_of(pulses);
    let mut lines = vec![
        format!("{name}, by hunt {span} (the rate in {unit}):"),
        format!(
            "{:<6} {:<16} {:>7} {:>6} {:>9} {:>9} {:>9}  {}",
            "hunt", "started", "length", "kills", "exp", "asc", "per hour", "mostly"
        ),
    ];
    let mut rated: Vec<(i64, i64)> = Vec::new();
    let mut total = (0i64, 0i64, 0i64, 0i64);
    for h in hunts {
        let within: Vec<&Pulse> = pulses
            .iter()
            .filter(|p| p.stamp.at >= h.started_at && p.stamp.at <= h.ended_at)
            .collect();
        let exp: i64 = within.iter().map(|p| p.exp_gained).sum();
        let axp: i64 = within.iter().map(|p| p.axp_gained).sum();
        let got = if unit == "exp" { exp } else { axp };
        let secs = (h.ended_at - h.started_at).max(0);
        let per_hour = if secs > 0 { got * 3600 / secs } else { 0 };
        if secs >= HUNT_COUNTS && h.kills > 0 {
            rated.push((h.id, per_hour));
        }
        total = (
            total.0 + secs,
            total.1 + h.kills,
            total.2 + exp,
            total.3 + axp,
        );
        lines.push(format!(
            "{:<6} {:<16} {:>7} {:>6} {:>9} {:>9} {:>9}  {}",
            // The link's markup is not seen: the id alone fills the column.
            format!(
                "\u{1}#{}\u{2}cstats session {}\u{3}{}",
                h.id,
                h.id,
                " ".repeat(6usize.saturating_sub(h.id.to_string().len() + 1))
            ),
            &stamp(h.started_at)[5..16],
            length(secs),
            h.kills,
            commas(exp),
            commas(axp),
            if secs > 0 {
                commas(per_hour)
            } else {
                "-".to_owned()
            },
            h.mostly.as_deref().unwrap_or("")
        ));
    }
    let all_got = if unit == "exp" { total.2 } else { total.3 };
    lines.push(format!(
        "{:<6} {:<16} {:>7} {:>6} {:>9} {:>9} {:>9}",
        "all",
        format!("{} hunts", hunts.len()),
        length(total.0),
        total.1,
        commas(total.2),
        commas(total.3),
        if total.0 > 0 {
            commas(all_got * 3600 / total.0)
        } else {
            "-".to_owned()
        }
    ));
    if rated.len() > 1
        && let (Some(best), Some(worst)) = (
            rated.iter().max_by_key(|r| r.1),
            rated.iter().min_by_key(|r| r.1),
        )
    {
        lines.push(format!(
            "best #{} at {} an hour, worst #{} at {}, among hunts of five minutes or more with a kill",
            best.0,
            commas(best.1),
            worst.0,
            commas(worst.1)
        ));
    }
    lines.push(
        "What a hunt absorbed is the pulses while it ran: the pool carries some of a hunt's kills into the next."
            .to_owned(),
    );
    lines
}

/// Whether a bonus was on for a pulse.
type Test = fn(&Pulse) -> bool;

/// A bonus's two sides.
fn sides(pulses: &[Pulse], unit: &str, on: impl Fn(&Pulse) -> bool) -> [(usize, i64); 2] {
    let mut out = [(0usize, 0i64); 2];
    for p in pulses.iter().filter(|p| absorbed(p)) {
        let side = usize::from(!on(p));
        out[side].0 += 1;
        out[side].1 += gained(p, unit);
    }
    out
}

/// What each bonus was worth: a pulse's gain with it on against off, and
/// how much of the span each source brought. `pulses` oldest first.
#[must_use]
pub fn bonus(name: &str, pulses: &[Pulse], span: &str) -> Vec<String> {
    if pulses.is_empty() {
        return vec![format!("No pulses for {name} {span}.")];
    }
    let unit = unit_of(pulses);
    let mut lines = vec![format!("{name}, the bonuses {span}:")];
    let header = format!(
        "{:<12} {:>5} {:>7} {:>9} {:>10}   {:>5} {:>7} {:>9} {:>10}",
        "bonus",
        "",
        "pulses",
        &format!("{unit}/pulse"),
        unit,
        "",
        "pulses",
        &format!("{unit}/pulse"),
        unit
    );
    let named: [(&str, Test); 3] = [
        ("lumnis", |p| p.lumnis.is_some()),
        ("rpa", |p| p.rpa.is_some()),
        ("fashlonae", |p| p.fashlonae == Some(2)),
    ];
    for (label, on) in &named {
        let [with, without] = sides(pulses, unit, on);
        if with.0 == 0 {
            continue;
        }
        if lines.len() == 1 {
            lines.push(header.clone());
        }
        let per = |s: (usize, i64)| {
            if s.0 > 0 {
                commas(s.1 / i64::try_from(s.0).unwrap_or(1))
            } else {
                "-".to_owned()
            }
        };
        let lift = if with.0 > 0 && without.0 > 0 && without.1 > 0 {
            let a = with.1 * i64::try_from(without.0).unwrap_or(1);
            let b = without.1 * i64::try_from(with.0).unwrap_or(1);
            format!("   {:+}% a pulse", (a - b) * 100 / b)
        } else {
            String::new()
        };
        lines.push(format!(
            "{label:<12} {:>5} {:>7} {:>9} {:>10}   {:>5} {:>7} {:>9} {:>10}{lift}",
            "on",
            with.0,
            per(with),
            commas(with.1),
            "off",
            without.0,
            per(without),
            commas(without.1)
        ));
    }
    if lines.len() == 1 {
        lines.push("no bonus was on".to_owned());
    }
    // Where it came from.
    let total: i64 = pulses.iter().map(|p| p.exp_gained + p.axp_gained).sum();
    let mut sources: Vec<(&str, i64, usize)> = Vec::new();
    for p in pulses {
        let label = match p.source {
            Source::Normal => "absorbed",
            Source::Bounty => "bounty",
            Source::Brooch => "brooch",
            Source::Instant => "instant",
            Source::Manual => "by hand",
        };
        let row = slot(&mut sources, |s| s.0 == label, || (label, 0, 0));
        row.1 += p.exp_gained + p.axp_gained;
        row.2 += 1;
    }
    sources.sort_by_key(|s| std::cmp::Reverse(s.1));
    lines.push(String::new());
    lines.push(format!(
        "{:<12} {:<BAR$} {:>10} {:>5} {:>7}",
        "source", "", "gained", "", "pulses"
    ));
    let max = sources.iter().map(|s| s.1).max().unwrap_or(0);
    for (label, got, n) in &sources {
        lines.push(format!(
            "{label:<12} {} {:>10} {:>4}% {:>7}",
            bar(*got, max),
            commas(*got),
            got * 100 / total.max(1),
            n
        ));
    }
    lines
}

/// One character's day, for the table of everyone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seat {
    /// Whose.
    pub who: Who,
    /// Today's pulses, oldest first.
    pub today: Vec<Pulse>,
    /// The newest pulse on file.
    pub latest: Option<Pulse>,
}

/// One line of the table of everyone: name, experience, ascension, the
/// rate in its unit, the mind state, when the last pulse was.
type SeatLine = (String, i64, i64, String, String, String);

/// Every character today on one table, the most gained first.
#[must_use]
pub fn everyone(seats: &[Seat], now: i64) -> Vec<String> {
    let mut rows: Vec<SeatLine> = seats
        .iter()
        .map(|s| {
            let got: i64 = s.today.iter().map(|p| p.exp_gained).sum();
            let axp: i64 = s.today.iter().map(|p| p.axp_gained).sum();
            let (per_hour, _, unit) = rate(&s.today);
            let per_hour = if per_hour > 0 {
                format!(
                    "{} {}",
                    commas(per_hour),
                    if unit == "exp" { "exp" } else { "asc" }
                )
            } else {
                "-".to_owned()
            };
            let (state, seen) = s.latest.as_ref().map_or_else(
                || ("-".to_owned(), "never".to_owned()),
                |p| {
                    (
                        p.mind_text.clone().unwrap_or_else(|| "-".to_owned()),
                        ago(now - p.stamp.at),
                    )
                },
            );
            let name = if seats
                .iter()
                .filter(|o| o.who.character == s.who.character)
                .count()
                > 1
            {
                format!("{} ({})", s.who.character, s.who.instance)
            } else {
                s.who.character.clone()
            };
            (name, got, axp, per_hour, state, seen)
        })
        .collect();
    if rows.is_empty() {
        return vec!["No character has a pulse on file.".to_owned()];
    }
    rows.sort_by(|a, b| (b.1 + b.2).cmp(&(a.1 + a.2)).then_with(|| a.0.cmp(&b.0)));
    let max = rows.iter().map(|r| r.1 + r.2).max().unwrap_or(0);
    let mut lines = vec![
        format!("Everyone today ({}):", eastern::format(eastern::date(now))),
        format!(
            "{:<18} {:<BAR$} {:>9} {:>9} {:>14}  {:<16} {}",
            "character", "", "exp", "asc", "per hour", "mind", "last pulse"
        ),
    ];
    for (name, got, axp, per_hour, state, seen) in &rows {
        lines.push(format!(
            "{name:<18} {} {:>9} {:>9} {per_hour:>14}  {state:<16} {seen}",
            bar(got + axp, max),
            commas(*got),
            commas(*axp)
        ));
    }
    let (exp, axp): (i64, i64) = rows.iter().fold((0, 0), |t, r| (t.0 + r.1, t.1 + r.2));
    lines.push(format!(
        "{:<18} {:<BAR$} {:>9} {:>9}",
        "all",
        "",
        commas(exp),
        commas(axp)
    ));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use hydra_ledger::Stamp;

    fn pulse(at: i64, gained: i64, mind: &str, fxp: u32) -> Pulse {
        Pulse {
            who: Who::new("prime", "Nisugi"),
            stamp: Stamp {
                at,
                game_time: None,
            },
            exp: 1_000_000,
            axp: 0,
            exp_gained: gained,
            axp_gained: 0,
            instant: 0,
            fxp: Some(fxp),
            fxp_max: Some(1400),
            until_next: Some(10_000),
            lumnis: None,
            rpa: None,
            fashlonae: None,
            mind_percent: Some(50),
            mind_text: Some(mind.to_owned()),
            source: Source::Normal,
        }
    }

    #[test]
    fn a_bar_is_drawn_against_the_widest() {
        assert_eq!(bar(0, 10).trim_end(), "");
        assert_eq!(bar(10, 10).chars().filter(|c| *c == '█').count(), BAR);
        assert_eq!(bar(5, 10).chars().filter(|c| *c == '█').count(), BAR / 2);
        assert_eq!(bar(1, 1000).chars().filter(|c| *c == '█').count(), 1);
        assert_eq!(bar(3, 0).trim_end(), "");
        assert_eq!(commas(1_234_567), "1,234,567");
        assert_eq!(commas(-12), "-12");
        assert_eq!(length(7500), "2h 05m");
        assert_eq!(length(90), "1m");
    }

    #[test]
    fn hours_put_each_pulse_in_its_hour() {
        let noon = eastern::midnight((2026, 7, 4)) + 12 * 3600;
        let rows = [
            pulse(noon - 3600 + 10, 100, "must rest", 1400),
            pulse(noon - 3600 + 40, 100, "must rest", 1400),
            pulse(noon + 5, 50, "clear", 0),
        ];
        let lines = hours("Nisugi", &rows, noon + 60, 3);
        assert_eq!(lines.len(), 5, "{lines:?}");
        assert!(
            lines[1].contains("10:00") && lines[1].contains("away"),
            "{lines:?}"
        );
        assert!(
            lines[2].contains("11:00") && lines[2].contains("200"),
            "{lines:?}"
        );
        assert!(
            lines[2].contains("must rest") && lines[2].contains("idle 59m"),
            "{lines:?}"
        );
        assert!(
            lines[3].contains("12:00") && lines[3].contains("clear"),
            "{lines:?}"
        );
        assert!(lines[4].starts_with("best 200"), "{lines:?}");
    }

    #[test]
    fn the_mind_report_shares_the_time_out() {
        let rows = [
            pulse(0, 40, "must rest", 1400),
            pulse(30, 40, "must rest", 1400),
            pulse(60, 20, "clear", 0),
        ];
        let lines = mind("Nisugi", &rows, "today");
        assert!(lines[2].starts_with("clear"), "{lines:?}");
        assert!(
            lines[3].starts_with("must rest") && lines[3].contains(" 66%"),
            "{lines:?}"
        );
        assert!(
            lines[5].contains("at its cap 66%") && lines[5].contains("empty 33%"),
            "{lines:?}"
        );
        assert!(
            lines[6].starts_with("pulses: 3 absorbing, 30s apart"),
            "{lines:?}"
        );
        assert_eq!(
            mind("Nisugi", &[], "today"),
            ["No pulses for Nisugi today."]
        );
    }

    #[test]
    fn the_week_names_today_and_the_week_before() {
        let today = eastern::midnight((2026, 7, 4)) + 10 * 3600;
        let rows = [
            pulse(today - 9 * eastern::DAY, 300, "clear", 0),
            pulse(today - eastern::DAY, 100, "clear", 0),
            pulse(today, 500, "clear", 0),
        ];
        let lines = week("Nisugi", &rows, today);
        assert!(lines[8].starts_with("Sat 07-04*"), "{lines:?}");
        assert!(
            lines[9].starts_with("this week") && lines[9].contains("600"),
            "{lines:?}"
        );
        assert!(
            lines[10].starts_with("week before") && lines[10].contains("+100%"),
            "{lines:?}"
        );
        assert!(
            lines[11].starts_with("best Sat 500, worst Fri 100"),
            "{lines:?}"
        );
    }

    #[test]
    fn the_clock_averages_over_the_days() {
        let midnight = eastern::midnight((2026, 7, 4));
        let rows = [
            pulse(midnight + 13 * 3600, 200, "clear", 0),
            pulse(midnight + 13 * 3600 + 30, 200, "clear", 0),
            pulse(midnight - eastern::DAY + 13 * 3600, 400, "clear", 0),
        ];
        let lines = clock_of_day("Nisugi", &rows, 2);
        assert!(
            lines[15].starts_with("13:00")
                && lines[15].contains("400")
                && lines[15].ends_with("2 of 2 days"),
            "{lines:?}"
        );
        assert!(
            lines[2].starts_with("00:00") && lines[2].trim_end().ends_with('-'),
            "{lines:?}"
        );
        assert!(
            lines[26].starts_with("best hour 13:00, 400 a day"),
            "{lines:?}"
        );
    }

    #[test]
    fn the_level_paces_three_ways() {
        let now = eastern::midnight((2026, 7, 4)) + 10 * 3600;
        let today = [
            pulse(now - 120, 100, "clear", 0),
            pulse(now - 60, 100, "clear", 0),
        ];
        let week = [
            pulse(now - 3 * eastern::DAY, 5000, "clear", 0),
            today[0].clone(),
            today[1].clone(),
        ];
        let lines = level("Nisugi", today.last(), &today, &week, now);
        assert!(lines[2].ends_with("to next level: 10,000"), "{lines:?}");
        assert!(
            lines[3].contains("at today's pace (12,000 an hour absorbing): 50m"),
            "{lines:?}"
        );
        assert!(
            lines[4].contains(
                "this week's pace (2,600 a day played, 2 of 7 played): 3 days, 2026-07-07"
            ),
            "{lines:?}"
        );
        assert!(
            lines[5].contains("best day's pace (Wed 5,000): 2 days"),
            "{lines:?}"
        );
    }

    #[test]
    fn hunts_take_the_pulses_while_they_ran() {
        let start = eastern::midnight((2026, 7, 4)) + 10 * 3600;
        let hunts = [
            HuntSummary {
                id: 7,
                started_at: start + 1200,
                ended_at: start + 1800,
                kills: 3,
                mostly: Some("triton brawler".to_owned()),
            },
            HuntSummary {
                id: 5,
                started_at: start,
                ended_at: start + 600,
                kills: 10,
                mostly: None,
            },
        ];
        let rows = [
            pulse(start + 30, 100, "clear", 0),
            pulse(start + 60, 100, "clear", 0),
            pulse(start + 1500, 600, "clear", 0),
        ];
        let lines = self::hunts("Nisugi", &hunts, &rows, "the last 2");
        assert!(
            lines[2].contains("\u{1}#7\u{2}cstats session 7\u{3}"),
            "{lines:?}"
        );
        assert!(
            lines[2].contains("600")
                && lines[2].contains("3,600")
                && lines[2].ends_with("triton brawler"),
            "{lines:?}"
        );
        assert!(lines[0].ends_with("(the rate in exp):"), "{lines:?}");
        assert!(
            lines[3].contains("#5") && lines[3].contains("200") && lines[3].contains("1,200"),
            "{lines:?}"
        );
        assert!(
            lines[4].starts_with("all    2 hunts") && lines[4].contains("20m"),
            "{lines:?}"
        );
        assert!(
            lines[5].starts_with("best #7 at 3,600 an hour, worst #5 at 1,200"),
            "{lines:?}"
        );
    }

    #[test]
    fn a_bonus_is_on_against_off() {
        let mut lit = pulse(0, 60, "clear", 0);
        lit.lumnis = Some(2);
        let mut bounty = pulse(90, 1000, "clear", 0);
        bounty.source = Source::Bounty;
        let rows = [
            lit,
            pulse(30, 30, "clear", 0),
            pulse(60, 30, "clear", 0),
            bounty,
        ];
        let lines = bonus("Nisugi", &rows, "today");
        assert!(
            lines[2].starts_with("lumnis") && lines[2].ends_with("+100% a pulse"),
            "{lines:?}"
        );
        assert!(
            lines[5].starts_with("bounty") && lines[5].contains("89%"),
            "{lines:?}"
        );
        assert!(
            lines[6].starts_with("absorbed") && lines[6].contains("10%"),
            "{lines:?}"
        );
    }

    #[test]
    fn everyone_is_one_table() {
        let now = eastern::midnight((2026, 7, 4)) + 10 * 3600;
        let seats = [
            Seat {
                who: Who::new("prime", "Nisugi"),
                today: vec![pulse(now - 300, 100, "clear", 0)],
                latest: Some(pulse(now - 300, 100, "clear", 0)),
            },
            Seat {
                who: Who::new("prime", "Zoleta"),
                today: vec![pulse(now - 60, 400, "numbed", 0)],
                latest: Some(pulse(now - 60, 400, "numbed", 0)),
            },
        ];
        let lines = everyone(&seats, now);
        assert!(
            lines[2].starts_with("Zoleta")
                && lines[2].contains("numbed")
                && lines[2].ends_with("1 min ago"),
            "{lines:?}"
        );
        assert!(lines[3].starts_with("Nisugi"), "{lines:?}");
        assert!(
            lines[4].starts_with("all") && lines[4].contains("500") && lines[4].ends_with('0'),
            "{lines:?}"
        );
    }
}
