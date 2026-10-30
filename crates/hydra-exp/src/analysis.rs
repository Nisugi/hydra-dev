//! The reports that look across time rather than add a span up: by the
//! hour, by the day, by the hour of the day, by the mind's state, by the
//! hunt, by the bonus, and every character at once. Each is said as
//! blocks (`hydra_report`): a chart, a table, a card of facts, a note.

use std::fmt::Write as _;

use hydra_ledger::row::HuntSummary;
use hydra_ledger::{Pulse, Source, Who};
use hydra_net::eastern;
use hydra_report::{Block, Cell, Chart, ChartKind, Column, Hue, Report, Series, Table, grouped};

use crate::levels;
use crate::report::{GAP, PULSE_STAND_IN, clock, rate, stamp};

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

/// The colour a mind state draws in: a step on the scale from cool,
/// clear as a bell, to hot, saturated.
fn mind_hue(state: &str) -> Hue {
    match MIND_ORDER.iter().position(|m| *m == state) {
        Some(step) => Hue::Scale(u8::try_from(step).unwrap_or(7)),
        None => Hue::Muted,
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

/// A number as a chart value.
#[allow(clippy::cast_precision_loss)]
fn f(n: i64) -> f64 {
    n as f64
}

/// A fact: a name and a number.
fn fact(name: &str, n: i64) -> (String, Cell) {
    (name.to_owned(), Cell::Number(n))
}

/// A fact in words.
fn said(name: &str, words: impl Into<String>) -> (String, Cell) {
    (name.to_owned(), Cell::Text(words.into()))
}

/// The last `count` hours, a bar each, newest last: what was gained,
/// coloured by the mind state the hour mostly sat in, and the time idle.
/// `pulses` oldest first, from the first of those hours.
#[must_use]
pub fn hours(name: &str, pulses: &[Pulse], now: i64, count: usize) -> Report {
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
    let mut chart = Chart::one(
        ChartKind::Rows,
        format!("{unit} by hour, newest last"),
        unit,
        Vec::new(),
        Vec::new(),
        Hue::Primary,
    );
    let mut hues = Vec::new();
    let mut active_hours = 0;
    let mut total = 0;
    let mut best = 0;
    for (start, got, in_hour) in &rows {
        let owned: Vec<Pulse> = in_hour.iter().map(|p| (*p).clone()).collect();
        let spent = active(&owned);
        let elapsed = if *start == last {
            now - start
        } else {
            eastern::HOUR
        };
        let idle = (elapsed - spent).max(0);
        let mut note = String::new();
        let mut hue = Hue::Muted;
        if let Some((state, share)) = mostly(in_hour) {
            hue = mind_hue(&state);
            note = if share == 100 {
                state
            } else {
                format!("{state} {share}%")
            };
        }
        if in_hour.is_empty() {
            note.push_str("away");
        } else if idle >= IDLE_SAID {
            let _ = write!(note, "  (idle {})", hydra_report::duration(idle));
        }
        if *got > 0 {
            active_hours += 1;
            total += got;
            best = best.max(*got);
        }
        let day = if seconds_into_day(*start) < eastern::HOUR {
            format!("{} ", weekday(*start))
        } else {
            String::new()
        };
        chart
            .categories
            .push(format!("{day}{}", &clock(*start)[..5]));
        chart.series[0].values.push(f(*got));
        chart.notes.push(note.trim_end().to_owned());
        hues.push(hue);
    }
    chart.series[0].hues = Some(hues);
    let mut report = Report::default();
    report.heading(format!("{name}, the last {count} hours"));
    report.push(Block::Chart(chart));
    if active_hours > 0 {
        report.push(Block::Facts(vec![
            fact("best hour", best),
            fact("mean of the active hours", total / active_hours),
            said("active hours", format!("{active_hours} of {count}")),
            fact("total", total),
        ]));
    } else {
        report.note(format!("Nothing absorbed in the last {count} hours."));
    }
    report.note(
        "A bar's colour is the mind state the hour mostly sat in, cool when clear, hot when full.",
    );
    report
}

/// Where the time went: the share of it at each mind state and what a
/// pulse absorbed there, the field pool at its cap or empty, and how far
/// apart the pulses came. `pulses` oldest first; `span` names them.
#[must_use]
pub fn mind(name: &str, pulses: &[Pulse], span: &str) -> Report {
    let mut report = Report::default();
    if pulses.is_empty() {
        report.note(format!("No pulses for {name} {span}."));
        return report;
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
    report.heading(format!(
        "{name}, the mind {span} ({} absorbing)",
        hydra_report::duration(all_time)
    ));
    report.push(Block::Chart(Chart {
        kind: ChartKind::Stacked,
        title: "the time at each state".to_owned(),
        unit: "s".to_owned(),
        categories: vec!["time".to_owned()],
        series: states
            .iter()
            .map(|(state, secs, _, _)| Series {
                name: (*state).to_owned(),
                values: vec![f(*secs)],
                hue: mind_hue(state),
                hues: None,
            })
            .collect(),
        notes: Vec::new(),
    }));
    let mut table = Table::new(vec![
        Column::left("state"),
        Column::right("time"),
        Column::right("share"),
        Column::right("pulses"),
        Column::right(format!("{unit} a pulse")),
        Column::right(unit),
    ]);
    for (state, secs, n, got) in &states {
        table.rows.push(vec![
            Cell::Text((*state).to_owned()),
            Cell::Duration(*secs),
            Cell::Percent(f(*secs) * 100.0 / f(all_time.max(1))),
            Cell::Number(*n),
            if *n > 0 {
                Cell::Number(got / n)
            } else {
                Cell::Empty
            },
            Cell::Number(*got),
        ]);
    }
    report.push(Block::Table(table));
    if let Some(pool) = pool_line(pulses, &times) {
        report.note(pool);
    }
    if let Some(spacing) = spacing_line(pulses) {
        report.note(spacing);
    }
    report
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
    let fullness = pools
        .iter()
        .map(|(secs, fx, m)| f(*secs) * f64::from((*fx).min(*m)) / f64::from(*m))
        .sum::<f64>()
        * 100.0
        / f(pooled);
    Some(format!(
        "Field pool: at its cap {}% of the time (a kill past the cap absorbs nothing), empty {}%, {fullness:.0}% full on average.",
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
        "Pulses: {} absorbing, {}s apart in the middle, {}s at the closest, {}s at the widest short of a break.",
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

/// Midnight of the day `back` days before `today`'s.
fn days_back(today: i64, back: i64) -> i64 {
    eastern::midnight(eastern::date(
        today - back * eastern::DAY + eastern::HOUR * 12,
    ))
}

/// A series with no values yet.
fn empty_series(name: &str, hue: Hue) -> Series {
    Series {
        name: name.to_owned(),
        values: Vec::new(),
        hue,
        hues: None,
    }
}

/// The last seven days, a bar each beside the same weekday the week
/// before, with each day's rate and time absorbing. `pulses` oldest
/// first, from fourteen days back.
#[must_use]
pub fn week(name: &str, pulses: &[Pulse], now: i64) -> Report {
    let unit = unit_of(pulses);
    let today = eastern::midnight(eastern::date(now));
    let days = by_day(pulses, unit);
    let day_at = |midnight: i64| days.iter().find(|d| d.0 == midnight).map(|d| &d.1);
    let mut chart = Chart {
        kind: ChartKind::Bars,
        title: format!("{unit} by day, this week beside the week before"),
        unit: unit.to_owned(),
        categories: Vec::new(),
        series: vec![
            empty_series("this week", Hue::Primary),
            empty_series("week before", Hue::Muted),
        ],
        notes: Vec::new(),
    };
    let mut table = Table::new(vec![
        Column::left("day"),
        Column::right(unit),
        Column::right("an hour"),
        Column::right("absorbing"),
        Column::right("pulses"),
    ]);
    let (mut total, mut then, mut played, mut played_then) = (0, 0, 0, 0);
    let mut best: Option<(i64, i64)> = None;
    let mut worst: Option<(i64, i64)> = None;
    for back in (0..7).rev() {
        let midnight = days_back(today, back);
        let before = day_at(days_back(today, back + 7));
        let label = format!(
            "{} {}{}",
            weekday(midnight),
            &eastern::format(eastern::date(midnight))[5..],
            if midnight == today { "*" } else { "" }
        );
        chart.categories.push(weekday(midnight).to_owned());
        let day = day_at(midnight);
        chart.series[0].values.push(day.map_or(0.0, |d| f(d.got)));
        chart.series[1]
            .values
            .push(before.map_or(0.0, |d| f(d.got)));
        if let Some(b) = before {
            then += b.got;
            played_then += 1;
        }
        match day {
            Some(day) => {
                let (per_hour, spent, _) = rate(&day.pulses);
                total += day.got;
                played += 1;
                if best.is_none_or(|b| day.got > b.1) {
                    best = Some((midnight, day.got));
                }
                if worst.is_none_or(|w| day.got < w.1) {
                    worst = Some((midnight, day.got));
                }
                table.rows.push(vec![
                    Cell::Text(label),
                    Cell::Number(day.got),
                    Cell::Number(per_hour),
                    Cell::Duration(spent),
                    Cell::Number(i64::try_from(day.pulses.len()).unwrap_or(0)),
                ]);
            }
            None => table.rows.push(vec![
                Cell::Text(label),
                Cell::Empty,
                Cell::Empty,
                Cell::Empty,
                Cell::Empty,
            ]),
        }
    }
    table.footer = Some(vec![
        Cell::Text("this week".to_owned()),
        Cell::Number(total),
        Cell::Empty,
        Cell::Empty,
        Cell::Empty,
    ]);
    let mut report = Report::default();
    report.heading(format!("{name}, this week"));
    report.push(Block::Chart(chart));
    report.push(Block::Table(table));
    report.push(Block::Facts(week_facts(
        (total, played),
        (then, played_then),
        best,
        worst,
    )));
    report.note("* today. An hour is the time absorbing, a break counted as one pulse.");
    report
}

/// The week's facts: its total and days played against the week
/// before's, and the best and worst day.
fn week_facts(
    (total, played): (i64, i32),
    (then, played_then): (i64, i32),
    best: Option<(i64, i64)>,
    worst: Option<(i64, i64)>,
) -> Vec<(String, Cell)> {
    let mut facts = vec![
        said(
            "this week",
            format!(
                "{}, {} a day played, {played} of 7 played",
                grouped(total),
                grouped(total / i64::from(played.max(1)))
            ),
        ),
        said(
            "week before",
            if played_then > 0 {
                format!(
                    "{}, {} a day played, {played_then} of 7 played{}",
                    grouped(then),
                    grouped(then / i64::from(played_then)),
                    if then > 0 {
                        format!(", {:+}% since", (total - then) * 100 / then)
                    } else {
                        String::new()
                    }
                )
            } else {
                "nothing".to_owned()
            },
        ),
    ];
    if let (Some(best), Some(worst)) = (best, worst)
        && best.0 != worst.0
    {
        facts.push(said(
            "best day",
            format!("{} {}", weekday(best.0), grouped(best.1)),
        ));
        facts.push(said(
            "worst day",
            format!("{} {}", weekday(worst.0), grouped(worst.1)),
        ));
    }
    facts
}

/// When in the day the gains come: the average over `days` for each hour
/// of the clock, a bar each. `pulses` oldest first, from `days` back.
#[must_use]
pub fn clock_of_day(name: &str, pulses: &[Pulse], days: i64) -> Report {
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
    let mut chart = Chart::one(
        ChartKind::Bars,
        format!("{unit} a day by hour of the day, averaged over {days} days"),
        unit,
        Vec::new(),
        Vec::new(),
        Hue::Primary,
    );
    let mut best: Option<(usize, i64)> = None;
    for (hour, (got, on)) in hours.iter().enumerate() {
        let average = got / days;
        if average > 0 && best.is_none_or(|b| average > b.1) {
            best = Some((hour, average));
        }
        chart.categories.push(format!("{hour:02}"));
        chart.series[0].values.push(f(average));
        chart.notes.push(if on.is_empty() {
            String::new()
        } else {
            format!("played on {} of {days} days", on.len())
        });
    }
    let mut report = Report::default();
    report.heading(format!("{name}, by hour of the day"));
    report.push(Block::Chart(chart));
    match best {
        Some((hour, average)) => {
            report.push(Block::Facts(vec![said(
                "best hour",
                format!("{hour:02}:00, {} a day", grouped(average)),
            )]));
        }
        None => {
            report.note(format!("Nothing absorbed in the last {days} days."));
        }
    }
    report.note("An hour not played counts as nothing, so the bars are what a day brings, not what an hour played does.");
    report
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
) -> Report {
    let mut report = Report::default();
    let Some(latest) = latest else {
        report.note(format!("No pulses recorded yet for {name}."));
        return report;
    };
    report.heading(format!("{name}: {}", levels::label(latest.exp)));
    let mut facts = vec![
        fact("total exp", i64::try_from(latest.exp).unwrap_or(i64::MAX)),
        fact("ascension", i64::try_from(latest.axp).unwrap_or(i64::MAX)),
        said("last pulse", ago(now - latest.stamp.at)),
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
        facts.push(fact("to next level", left));
        // Today's pace is on the time absorbing; the week's and the best
        // day's are a calendar day's worth.
        let (per_hour, spent, _) = rate(today);
        if per_hour > 0 && spent >= 60 {
            let hours = left / per_hour;
            facts.push(said(
                "at today's pace",
                format!(
                    "{} of play ({} an hour absorbing)",
                    hydra_report::duration(hours * 3600 + (left % per_hour) * 3600 / per_hour),
                    grouped(per_hour)
                ),
            ));
        }
        let played = i64::try_from(week_days.len()).unwrap_or(1).max(1);
        if week_total > 0 {
            let per_day = week_total / played;
            let days = left / per_day.max(1);
            facts.push(said(
                "at this week's pace",
                format!(
                    "{days} days, {} ({} a day played, {played} of 7 played)",
                    eastern::format(eastern::date(now + days * eastern::DAY)),
                    grouped(per_day)
                ),
            ));
        }
        if let Some(best) = week_days.iter().max_by_key(|d| d.1.got)
            && best.1.got > 0
            && week_days.len() > 1
        {
            let days = left / best.1.got;
            facts.push(said(
                "at the best day's pace",
                format!(
                    "{days} days, {} ({} {})",
                    eastern::format(eastern::date(now + days * eastern::DAY)),
                    weekday(best.0),
                    grouped(best.1.got)
                ),
            ));
        }
    }
    facts.push(said(
        "today",
        format!(
            "{} exp, {} ascension",
            grouped(today_total),
            grouped(today_axp)
        ),
    ));
    facts.push(said(
        "this week",
        format!(
            "{} exp, {} ascension",
            grouped(week_total),
            grouped(week_axp)
        ),
    ));
    // At the cap the pace is in whatever still moves, ascension or the
    // experience past the last level.
    if capped {
        let unit = unit_of(week);
        let played = i64::try_from(week_days.len()).unwrap_or(1).max(1);
        let a_day = if unit == "exp" { week_total } else { week_axp } / played;
        let (per_hour, spent, _) = rate(today);
        facts.push(said(
            "at the cap",
            format!(
                "{unit} {} a day played, {} an hour absorbing today ({} of it)",
                grouped(a_day),
                grouped(if spent >= 60 { per_hour } else { 0 }),
                hydra_report::duration(spent)
            ),
        ));
    }
    report.push(Block::Facts(facts));
    report
}

/// Each hunt with what was absorbed while it ran: its length, its kills,
/// the gains and the rate, the creature seen most, its id a link to its
/// combat report. `hunts` newest first; `pulses` cover them, oldest first.
#[must_use]
pub fn hunts(name: &str, hunts: &[HuntSummary], pulses: &[Pulse], span: &str) -> Report {
    let mut report = Report::default();
    if hunts.is_empty() {
        report.note(format!("No hunts for {name} {span}."));
        return report;
    }
    let unit = unit_of(pulses);
    report.heading(format!("{name}, by hunt {span}"));
    let mut table = Table::new(vec![
        Column::left("hunt"),
        Column::left("started"),
        Column::right("length"),
        Column::right("kills"),
        Column::right("exp"),
        Column::right("asc"),
        Column::right(format!("{unit} an hour")),
        Column::left("mostly"),
    ]);
    table.sortable = true;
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
        table.rows.push(vec![
            Cell::Link(format!("#{}", h.id), format!("cstats session {}", h.id)),
            Cell::Time(stamp(h.started_at)[5..16].to_owned(), h.started_at),
            Cell::Duration(secs),
            Cell::Number(h.kills),
            Cell::Number(exp),
            Cell::Number(axp),
            if secs > 0 {
                Cell::Number(per_hour)
            } else {
                Cell::Empty
            },
            Cell::Text(h.mostly.clone().unwrap_or_default()),
        ]);
    }
    let all_got = if unit == "exp" { total.2 } else { total.3 };
    table.footer = Some(vec![
        Cell::Text(format!("{} hunts", hunts.len())),
        Cell::Empty,
        Cell::Duration(total.0),
        Cell::Number(total.1),
        Cell::Number(total.2),
        Cell::Number(total.3),
        if total.0 > 0 {
            Cell::Number(all_got * 3600 / total.0)
        } else {
            Cell::Empty
        },
        Cell::Empty,
    ]);
    report.push(Block::Table(table));
    if rated.len() > 1
        && let (Some(best), Some(worst)) = (
            rated.iter().max_by_key(|r| r.1),
            rated.iter().min_by_key(|r| r.1),
        )
    {
        report.push(Block::Facts(vec![
            said(
                "best",
                format!("#{} at {} an hour", best.0, grouped(best.1)),
            ),
            said(
                "worst",
                format!("#{} at {} an hour", worst.0, grouped(worst.1)),
            ),
        ]));
        report.note("Best and worst among hunts of five minutes or more with a kill.");
    }
    report.note("What a hunt absorbed is the pulses while it ran: the pool carries some of a hunt's kills into the next.");
    report
}

/// Whether a bonus was on for a pulse.
type Test = fn(&Pulse) -> bool;

/// A bonus's two sides.
fn sides(pulses: &[Pulse], unit: &str, on: impl Fn(&Pulse) -> bool) -> [(i64, i64); 2] {
    let mut out = [(0i64, 0i64); 2];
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
pub fn bonus(name: &str, pulses: &[Pulse], span: &str) -> Report {
    let mut report = Report::default();
    if pulses.is_empty() {
        report.note(format!("No pulses for {name} {span}."));
        return report;
    }
    let unit = unit_of(pulses);
    report.heading(format!("{name}, the bonuses {span}"));
    let mut table = Table::new(vec![
        Column::left("bonus"),
        Column::right("pulses on"),
        Column::right(format!("{unit} a pulse")),
        Column::right(unit),
        Column::right("pulses off"),
        Column::right(format!("{unit} a pulse")),
        Column::right(unit),
        Column::right("a pulse, on against off"),
    ]);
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
        let per = |s: (i64, i64)| {
            if s.0 > 0 {
                Cell::Number(s.1 / s.0)
            } else {
                Cell::Empty
            }
        };
        let lift = if without.0 > 0 && without.1 > 0 {
            let a = with.1 * without.0;
            let b = without.1 * with.0;
            Cell::Text(format!("{:+}%", (a - b) * 100 / b))
        } else {
            Cell::Empty
        };
        table.rows.push(vec![
            Cell::Text((*label).to_owned()),
            Cell::Number(with.0),
            per(with),
            Cell::Number(with.1),
            Cell::Number(without.0),
            per(without),
            Cell::Number(without.1),
            lift,
        ]);
    }
    if table.rows.is_empty() {
        report.note("No bonus was on.");
    } else {
        report.push(Block::Table(table));
    }
    // Where it came from.
    let total: i64 = pulses.iter().map(|p| p.exp_gained + p.axp_gained).sum();
    let mut sources: Vec<(&str, i64, i64)> = Vec::new();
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
    let mut chart = Chart::one(
        ChartKind::Rows,
        "where the gains came from, exp and ascension together",
        "gained",
        sources.iter().map(|s| s.0.to_owned()).collect(),
        sources.iter().map(|s| f(s.1)).collect(),
        Hue::Secondary,
    );
    chart.notes = sources
        .iter()
        .map(|s| format!("{}% over {} pulses", s.1 * 100 / total.max(1), s.2))
        .collect();
    report.push(Block::Chart(chart));
    report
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

/// Every character today on one table, the most gained first.
#[must_use]
pub fn everyone(seats: &[Seat], now: i64) -> Report {
    let mut report = Report::default();
    if seats.is_empty() {
        report.note("No character has a pulse on file.");
        return report;
    }
    report.heading(format!(
        "Everyone today ({})",
        eastern::format(eastern::date(now))
    ));
    let gain = |s: &Seat| {
        s.today
            .iter()
            .map(|p| p.exp_gained + p.axp_gained)
            .sum::<i64>()
    };
    let max = seats.iter().map(gain).max().unwrap_or(0);
    let mut table = Table::new(vec![
        Column::left("character"),
        Column::left("today"),
        Column::right("exp"),
        Column::right("asc"),
        Column::right("an hour"),
        Column::left("mind"),
        Column::left("last pulse"),
    ]);
    table.sortable = true;
    let (mut sum_exp, mut sum_asc) = (0, 0);
    let mut ranked: Vec<&Seat> = seats.iter().collect();
    ranked.sort_by(|a, b| {
        gain(b)
            .cmp(&gain(a))
            .then_with(|| a.who.character.cmp(&b.who.character))
    });
    let repeated = |s: &Seat| {
        ranked
            .iter()
            .filter(|o| o.who.character == s.who.character)
            .count()
            > 1
    };
    for s in &ranked {
        let got: i64 = s.today.iter().map(|p| p.exp_gained).sum();
        let axp: i64 = s.today.iter().map(|p| p.axp_gained).sum();
        sum_exp += got;
        sum_asc += axp;
        let (per_hour, _, unit) = rate(&s.today);
        let name = if repeated(s) {
            format!("{} ({})", s.who.character, s.who.instance)
        } else {
            s.who.character.clone()
        };
        let (state, seen) = s.latest.as_ref().map_or_else(
            || (Cell::Empty, Cell::Empty),
            |p| {
                (
                    p.mind_text.clone().map_or(Cell::Empty, Cell::Text),
                    Cell::Time(ago(now - p.stamp.at), p.stamp.at),
                )
            },
        );
        table.rows.push(vec![
            Cell::Text(name),
            Cell::Bar(f(got + axp), f(max), grouped(got + axp)),
            Cell::Number(got),
            Cell::Number(axp),
            if per_hour > 0 {
                Cell::Text(format!(
                    "{} {}",
                    grouped(per_hour),
                    if unit == "exp" { "exp" } else { "asc" }
                ))
            } else {
                Cell::Empty
            },
            state,
            seen,
        ]);
    }
    table.footer = Some(vec![
        Cell::Text("all".to_owned()),
        Cell::Empty,
        Cell::Number(sum_exp),
        Cell::Number(sum_asc),
        Cell::Empty,
        Cell::Empty,
        Cell::Empty,
    ]);
    report.push(Block::Table(table));
    report
}

#[cfg(test)]
#[allow(clippy::float_cmp)]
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

    /// The chart a report holds.
    fn chart(report: &Report) -> &Chart {
        report
            .blocks
            .iter()
            .find_map(|b| match b {
                Block::Chart(c) => Some(c),
                _ => None,
            })
            .expect("a chart")
    }

    /// The table a report holds.
    fn table(report: &Report) -> &Table {
        report
            .blocks
            .iter()
            .find_map(|b| match b {
                Block::Table(t) => Some(t),
                _ => None,
            })
            .expect("a table")
    }

    /// The facts a report holds, as words.
    fn facts(report: &Report) -> Vec<(String, String)> {
        report
            .blocks
            .iter()
            .find_map(|b| match b {
                Block::Facts(f) => Some(f.iter().map(|(n, c)| (n.clone(), c.words())).collect()),
                _ => None,
            })
            .expect("facts")
    }

    #[test]
    fn hours_put_each_pulse_in_its_hour() {
        let noon = eastern::midnight((2026, 7, 4)) + 12 * 3600;
        let rows = [
            pulse(noon - 3600 + 10, 100, "must rest", 1400),
            pulse(noon - 3600 + 40, 100, "must rest", 1400),
            pulse(noon + 5, 50, "clear", 0),
        ];
        let report = hours("Nisugi", &rows, noon + 60, 3);
        let chart = chart(&report);
        assert_eq!(chart.categories, ["10:00", "11:00", "12:00"]);
        assert_eq!(chart.series[0].values, [0.0, 200.0, 50.0]);
        assert_eq!(chart.notes[0], "away");
        assert_eq!(chart.notes[1], "must rest  (idle 59m)");
        assert_eq!(chart.notes[2], "clear");
        assert_eq!(
            chart.series[0].hues.as_deref(),
            Some(&[Hue::Muted, Hue::Scale(6), Hue::Scale(2)][..])
        );
        assert_eq!(
            facts(&report)[0],
            ("best hour".to_owned(), "200".to_owned())
        );
        let text = report.text();
        assert_eq!(text[1], "exp by hour, newest last:", "{text:?}");
        assert!(
            text[2].starts_with("  10:00") && text[2].ends_with("away"),
            "{text:?}"
        );
    }

    #[test]
    fn the_mind_report_shares_the_time_out() {
        let rows = [
            pulse(0, 40, "must rest", 1400),
            pulse(30, 40, "must rest", 1400),
            pulse(60, 20, "clear", 0),
        ];
        let report = mind("Nisugi", &rows, "today");
        let chart = chart(&report);
        assert_eq!(chart.kind, ChartKind::Stacked);
        assert_eq!(chart.series[0].name, "clear");
        assert_eq!(chart.series[1].values, [60.0]);
        let table = table(&report);
        assert_eq!(table.rows[1][0].words(), "must rest");
        assert_eq!(table.rows[1][2].words(), "67%");
        assert_eq!(table.rows[1][4].words(), "40");
        let text = report.text();
        assert!(
            text.iter()
                .any(|l| l.contains("at its cap 66%") && l.contains("empty 33%")),
            "{text:?}"
        );
        assert!(
            text.iter()
                .any(|l| l.starts_with("Pulses: 3 absorbing, 30s apart")),
            "{text:?}"
        );
        assert_eq!(
            mind("Nisugi", &[], "today").text(),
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
        let report = week("Nisugi", &rows, today);
        let chart = chart(&report);
        assert_eq!(chart.categories[6], "Sat");
        assert_eq!(chart.series[0].values[5..], [100.0, 500.0]);
        assert_eq!(chart.series[1].values[4], 300.0);
        let table = table(&report);
        assert_eq!(table.rows[6][0].words(), "Sat 07-04*");
        assert_eq!(table.footer.as_ref().unwrap()[1].words(), "600");
        let facts = facts(&report);
        assert_eq!(facts[0].1, "600, 300 a day played, 2 of 7 played");
        assert_eq!(
            facts[1].1,
            "300, 300 a day played, 1 of 7 played, +100% since"
        );
        assert_eq!(facts[2].1, "Sat 500");
        assert_eq!(facts[3].1, "Fri 100");
    }

    #[test]
    fn the_clock_averages_over_the_days() {
        let midnight = eastern::midnight((2026, 7, 4));
        let rows = [
            pulse(midnight + 13 * 3600, 200, "clear", 0),
            pulse(midnight + 13 * 3600 + 30, 200, "clear", 0),
            pulse(midnight - eastern::DAY + 13 * 3600, 400, "clear", 0),
        ];
        let report = clock_of_day("Nisugi", &rows, 2);
        let chart = chart(&report);
        assert_eq!(chart.categories.len(), 24);
        assert_eq!(chart.series[0].values[13], 400.0);
        assert_eq!(chart.notes[13], "played on 2 of 2 days");
        assert_eq!(chart.series[0].values[0], 0.0);
        assert_eq!(facts(&report)[0].1, "13:00, 400 a day");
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
        let report = level("Nisugi", today.last(), &today, &week, now);
        let facts = facts(&report);
        assert_eq!(facts[3], ("to next level".to_owned(), "10,000".to_owned()));
        assert_eq!(facts[4].1, "50m of play (12,000 an hour absorbing)");
        assert_eq!(
            facts[5].1,
            "3 days, 2026-07-07 (2,600 a day played, 2 of 7 played)"
        );
        assert_eq!(facts[6].1, "2 days, 2026-07-06 (Wed 5,000)");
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
        let report = self::hunts("Nisugi", &hunts, &rows, "the last 2");
        let table = table(&report);
        assert!(table.sortable);
        assert_eq!(
            table.rows[0][0],
            Cell::Link("#7".to_owned(), "cstats session 7".to_owned())
        );
        assert_eq!(table.rows[0][4].words(), "600");
        assert_eq!(table.rows[0][6].words(), "3,600");
        assert_eq!(table.rows[0][7].words(), "triton brawler");
        assert_eq!(table.rows[1][6].words(), "1,200");
        let footer = table.footer.as_ref().unwrap();
        assert_eq!(footer[0].words(), "2 hunts");
        assert_eq!(footer[2].words(), "20m");
        let facts = facts(&report);
        assert_eq!(facts[0].1, "#7 at 3,600 an hour");
        assert_eq!(facts[1].1, "#5 at 1,200 an hour");
        let text = report.text();
        assert!(text[1].starts_with("hunt "), "{text:?}");
        assert!(
            text[2].starts_with("\u{1}#7\u{2}cstats session 7\u{3}"),
            "{text:?}"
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
        let report = bonus("Nisugi", &rows, "today");
        let table = table(&report);
        assert_eq!(table.rows[0][0].words(), "lumnis");
        assert_eq!(table.rows[0][7].words(), "+100%");
        let chart = chart(&report);
        assert_eq!(chart.categories, ["bounty", "absorbed"]);
        assert_eq!(chart.notes[0], "89% over 1 pulses");
        assert_eq!(chart.notes[1], "10% over 3 pulses");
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
        let report = everyone(&seats, now);
        let table = table(&report);
        assert_eq!(table.rows[0][0].words(), "Zoleta");
        assert_eq!(table.rows[0][5].words(), "numbed");
        assert_eq!(table.rows[0][6].words(), "1 min ago");
        assert_eq!(table.rows[1][0].words(), "Nisugi");
        assert_eq!(table.footer.as_ref().unwrap()[2].words(), "500");
    }
}
