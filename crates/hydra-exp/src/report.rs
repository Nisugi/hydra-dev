//! The reports: lines from rows, with no file and no game.
//!
//! Every function takes the rows a query returned and says what they
//! show. Times are shown on the game's clock, Eastern, and a day is the
//! game's day, midnight to midnight Eastern.

use hydra_ledger::{Pulse, Snapshot, SnapshotKind, Source};
use hydra_net::eastern;

use crate::levels;

/// Seconds between two normal pulses beyond which the character was not
/// absorbing: a gap, left out of timing and of active time.
pub const GAP: i64 = 90;

/// Pulses this many seconds apart or closer count as consecutive.
pub(crate) const PULSE_STAND_IN: i64 = 30;

/// `HH:MM:SS`, Eastern.
#[must_use]
pub fn clock(at: i64) -> String {
    let seconds = (at + eastern::offset(at)).rem_euclid(eastern::DAY);
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds % 3600 / 60,
        seconds % 60
    )
}

/// `YYYY-MM-DD HH:MM:SS`, Eastern.
#[must_use]
pub fn stamp(at: i64) -> String {
    format!("{} {}", eastern::format(eastern::date(at)), clock(at))
}

/// Midnight Eastern of the day `at` falls on.
#[must_use]
pub fn day_start(at: i64) -> i64 {
    eastern::midnight(eastern::date(at))
}

/// What a run of pulses adds up to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Totals {
    /// Experience gained, all sources.
    pub exp_gained: i64,
    /// Ascension experience gained.
    pub axp_gained: i64,
    /// Both kinds, on the bounty pulses.
    pub bounty: i64,
    /// Absorbed at once on the brooch pulses, as the game said it.
    pub brooch: i64,
    /// Absorbed at once on the other pulses, as the game said it.
    pub instant: i64,
    /// How many rows.
    pub pulses: usize,
    /// The totals after the last row.
    pub end_exp: u64,
    /// The ascension total after the last row.
    pub end_axp: u64,
}

impl Totals {
    /// Over `pulses`, oldest first; `None` when there are none.
    #[must_use]
    pub fn of(pulses: &[Pulse]) -> Option<Self> {
        let last = pulses.last()?;
        let mut totals = Self {
            pulses: pulses.len(),
            end_exp: last.exp,
            end_axp: last.axp,
            ..Self::default()
        };
        for p in pulses {
            totals.exp_gained += p.exp_gained;
            totals.axp_gained += p.axp_gained;
            totals.add_source(p);
        }
        Some(totals)
    }

    /// Where a pulse's gain came from, told by its source.
    fn add_source(&mut self, p: &Pulse) {
        match p.source {
            Source::Bounty => self.bounty += p.exp_gained + p.axp_gained,
            Source::Brooch => self.brooch += p.instant,
            Source::Instant => self.instant += p.instant,
            Source::Normal | Source::Manual => {}
        }
    }

    /// Experience and ascension together.
    #[must_use]
    pub const fn total(&self) -> i64 {
        self.exp_gained + self.axp_gained
    }

    /// The totals, said under `title`.
    #[must_use]
    pub fn said(&self, title: &str) -> Vec<String> {
        vec![
            format!("{title}:"),
            format!("  Total gained: {}", self.total()),
            format!("    Normal:     {}", self.exp_gained),
            format!("    Ascension:  {}", self.axp_gained),
            "  Of which:".to_owned(),
            format!("    Bounty:     {}", self.bounty),
            format!("    Brooch:     {}", self.brooch),
            format!("    Instant:    {}", self.instant),
            format!("  Pulses:       {}", self.pulses),
            format!("  Current exp: {} (axp {})", self.end_exp, self.end_axp),
        ]
    }
}

/// The bonuses a pulse carried, as a word or two.
#[must_use]
pub fn bonuses(p: &Pulse) -> String {
    let mut parts = Vec::new();
    if let Some(lumnis) = p.lumnis {
        parts.push(format!("lumnis {lumnis}x"));
    }
    if let Some(rpa) = &p.rpa {
        parts.push(format!("rpa {rpa}x"));
    }
    if p.fashlonae == Some(2) {
        parts.push("fashlonae".to_owned());
    }
    if parts.is_empty() {
        "none".to_owned()
    } else {
        parts.join(" + ")
    }
}

/// A session: the pulses since the first within the last day.
#[must_use]
pub fn session(name: &str, pulses: &[Pulse]) -> Vec<String> {
    match (pulses.first(), Totals::of(pulses)) {
        (Some(first), Some(totals)) => totals.said(&format!(
            "Session report for {name} (since {})",
            stamp(first.stamp.at)
        )),
        _ => vec![format!("No session data yet for {name}.")],
    }
}

/// Today's pulses.
#[must_use]
pub fn today(name: &str, pulses: &[Pulse]) -> Vec<String> {
    Totals::of(pulses).map_or_else(
        || vec![format!("No experience data today for {name}.")],
        |totals| totals.said(&format!("Today's totals for {name} (since midnight)")),
    )
}

/// The last hour's pulses.
#[must_use]
pub fn hour(name: &str, pulses: &[Pulse]) -> Vec<String> {
    Totals::of(pulses).map_or_else(
        || vec![format!("No experience data in the last hour for {name}.")],
        |totals| {
            let mut lines = totals.said(&format!("Last hour for {name}"));
            lines.push(format!("  Rate:        {} exp/hour", totals.exp_gained));
            lines
        },
    )
}

/// The newest pulses, newest first, as a table.
#[must_use]
pub fn last(name: &str, pulses: &[Pulse], only_instant: bool) -> Vec<String> {
    let kind = if only_instant {
        "bounty/brooch/instant "
    } else {
        ""
    };
    if pulses.is_empty() {
        return vec![format!("No {kind}entries found for {name}.")];
    }
    let mut lines = vec![
        format!("Last {} {kind}pulses:", pulses.len()),
        format!(
            "{:<10} {:>12} {:>8} {:>8} {:<9} {}",
            "Time", "Total Exp", "Gained", "Asc", "Type", "Bonuses"
        ),
        "-".repeat(68),
    ];
    for p in pulses {
        lines.push(format!(
            "{:<10} {:>12} {:>8} {:>8} {:<9} {}",
            clock(p.stamp.at),
            p.exp,
            p.exp_gained,
            p.axp_gained,
            p.source.as_str(),
            bonuses(p)
        ));
    }
    lines
}

/// Ten days of totals, the newest first; `now` says which day is today.
#[must_use]
pub fn daily(pulses: &[Pulse], now: i64) -> Vec<String> {
    if pulses.is_empty() {
        return vec!["No experience data found for the last 10 days.".to_owned()];
    }
    let mut days: Vec<(eastern::Date, Totals)> = Vec::new();
    for p in pulses {
        let date = eastern::date(p.stamp.at);
        let index = days
            .iter()
            .position(|(d, _)| *d == date)
            .unwrap_or_else(|| {
                days.push((date, Totals::default()));
                days.len() - 1
            });
        let day = &mut days[index].1;
        day.exp_gained += p.exp_gained;
        day.axp_gained += p.axp_gained;
        day.pulses += 1;
        day.add_source(p);
    }
    days.sort_by_key(|day| std::cmp::Reverse(day.0));
    days.truncate(10);
    let today = eastern::date(now);
    let mut lines = vec![
        "=".repeat(89),
        format!(
            "{:<12} {:>10} {:>10} {:>10} {:>10} {:>10} {:>10} {:>6}",
            "Date", "Total", "Normal", "Asc", "Bounty", "Brooch", "Instant", "Pulses"
        ),
        "-".repeat(89),
    ];
    let mut grand = 0;
    for (date, day) in &days {
        grand += day.total();
        let mark = if *date == today { "*" } else { "" };
        lines.push(format!(
            "{:<12} {:>10} {:>10} {:>10} {:>10} {:>10} {:>10} {:>6}",
            format!("{}{mark}", eastern::format(*date)),
            day.total(),
            day.exp_gained,
            day.axp_gained,
            day.bounty,
            day.brooch,
            day.instant,
            day.pulses
        ));
    }
    lines.push("-".repeat(89));
    lines.push(format!("{:<12} {grand:>10}", "Total:"));
    lines.push("=".repeat(89));
    if days.iter().any(|(d, _)| *d == today) {
        lines.push("* = Today".to_owned());
    }
    lines
}

/// A normal pulse that absorbed something: experience, or ascension alone
/// at the cap.
fn absorbed(p: &Pulse) -> bool {
    p.source == Source::Normal && (p.exp_gained > 0 || p.axp_gained > 0)
}

/// Seconds between consecutive normal pulses, gaps left out. `pulses`
/// in either order.
fn intervals(pulses: &[Pulse]) -> Vec<i64> {
    pulses
        .iter()
        .filter(|p| absorbed(p))
        .map(|p| p.stamp.at)
        .collect::<Vec<_>>()
        .windows(2)
        .map(|w| (w[0] - w[1]).abs())
        .filter(|gap| *gap <= GAP)
        .collect()
}

fn median(sorted: &[i64]) -> i64 {
    sorted.get(sorted.len() / 2).copied().unwrap_or(0)
}

#[allow(clippy::cast_precision_loss)]
fn mean(values: &[i64]) -> f64 {
    if values.is_empty() {
        0.0
    } else {
        values.iter().sum::<i64>() as f64 / values.len() as f64
    }
}

/// How far apart the normal pulses came.
#[must_use]
pub fn timing(pulses: &[Pulse]) -> Vec<String> {
    if pulses.len() < 2 {
        return vec!["Not enough pulse data found for timing analysis.".to_owned()];
    }
    let mut gaps = intervals(pulses);
    if gaps.is_empty() {
        return vec!["Not enough consecutive pulses found for timing analysis.".to_owned()];
    }
    gaps.sort_unstable();
    vec![
        format!(
            "Pulse timing analysis (last {} normal pulses):",
            pulses.len()
        ),
        format!("  Min time between pulses: {} seconds", gaps[0]),
        format!(
            "  Max time between pulses: {} seconds",
            gaps[gaps.len() - 1]
        ),
        format!("  Average time: {:.1} seconds", mean(&gaps)),
        format!("  Median time: {} seconds", median(&gaps)),
        format!("  Pulses analyzed: {}", gaps.len()),
        format!("  (Excluded: bounty, brooch, instant, manual, gaps >{GAP}s)"),
    ]
}

/// Experience per hour over `pulses` (oldest first), on the time spent
/// absorbing: a gap counts as one pulse's worth, not its length. The rate
/// is in whichever moved more, ascension's once capped, and so named.
#[must_use]
pub fn rate(pulses: &[Pulse]) -> (i64, i64, &'static str) {
    let times: Vec<i64> = pulses
        .iter()
        .filter(|p| absorbed(p))
        .map(|p| p.stamp.at)
        .collect();
    let active: i64 = times
        .windows(2)
        .map(|w| {
            let gap = (w[1] - w[0]).abs();
            if gap <= GAP { gap } else { PULSE_STAND_IN }
        })
        .sum();
    let exp: i64 = pulses.iter().map(|p| p.exp_gained).sum();
    let axp: i64 = pulses.iter().map(|p| p.axp_gained).sum();
    let (gained, unit) = if axp > exp {
        (axp, "ascension")
    } else {
        (exp, "exp")
    };
    let per_hour = if active > 0 {
        gained * 3600 / active
    } else {
        0
    };
    (per_hour, active, unit)
}

/// The level reached, and how long to the next at today's pace.
#[must_use]
pub fn level(name: &str, latest: Option<&Pulse>, today: &[Pulse], now: i64) -> Vec<String> {
    let Some(latest) = latest else {
        return vec![format!("No pulses recorded yet for {name}.")];
    };
    let mut lines = vec![
        format!("{name}: {}", levels::label(latest.exp)),
        format!("  Total exp: {} (axp {})", latest.exp, latest.axp),
    ];
    if let Some(left) = latest.until_next {
        lines.push(format!("  To next level: {left}"));
        if left > 0
            && let (Some(first), Some(totals)) = (today.first(), Totals::of(today))
        {
            let elapsed = now - first.stamp.at;
            if elapsed > 60 && totals.exp_gained > 0 {
                let per_hour = totals.exp_gained * 3600 / elapsed;
                if per_hour > 0 {
                    #[allow(clippy::cast_precision_loss)]
                    let hours = f64::from(left) / per_hour as f64;
                    lines.push(format!(
                        "  ETA at today's rate: ~{hours:.1}h ({per_hour} exp/hour)"
                    ));
                }
            }
        }
    }
    lines.push(format!("  Last pulse: {}", clock(latest.stamp.at)));
    lines
}

/// The newest snapshot of a kind, each name, and today's movement.
#[must_use]
pub fn snapshots(kind: SnapshotKind, latest: &[Snapshot], today: &[Snapshot]) -> Vec<String> {
    let word = match kind {
        SnapshotKind::Favor => "favor",
        SnapshotKind::Resource => "resource",
        SnapshotKind::Suffused => "suffused",
    };
    let latest: Vec<&Snapshot> = latest.iter().filter(|s| s.kind == kind).collect();
    if latest.is_empty() {
        return vec![
            format!("No {word} data captured yet."),
            "It is captured passively: type EXPERIENCE (the game's command) once and it will be."
                .to_owned(),
        ];
    }
    let mut lines = Vec::new();
    for s in &latest {
        let when = stamp(s.stamp.at);
        lines.push(match kind {
            SnapshotKind::Favor => {
                format!("Voln Favor: {} (as of {when})", s.value.unwrap_or(0))
            }
            SnapshotKind::Resource => format!(
                "{}: {}/50,000 weekly, {}/200,000 total (as of {when})",
                s.name.as_deref().unwrap_or("Resource"),
                s.weekly.unwrap_or(0),
                s.total.unwrap_or(0)
            ),
            SnapshotKind::Suffused => format!(
                "Suffused {}: {} (as of {when})",
                s.name.as_deref().unwrap_or("resource"),
                s.value.unwrap_or(0)
            ),
        });
    }
    for s in &latest {
        let mut seen: Vec<i64> = today
            .iter()
            .filter(|t| t.kind == kind && t.name == s.name)
            .filter_map(|t| t.value.or(t.weekly))
            .collect();
        if seen.len() > 1 {
            seen.sort_unstable();
            let delta = seen[seen.len() - 1] - seen[0];
            let label = match kind {
                SnapshotKind::Favor => "Favor".to_owned(),
                _ => s.name.clone().unwrap_or_default(),
            };
            lines.push(format!("  {label} movement today: {delta:+}"));
        }
    }
    lines
}

/// The bonuses, as the bars recorded them: normal pulses grouped by what was on.
fn bonus_lines(pulses: &[Pulse]) -> Vec<String> {
    let mut lines = Vec::new();
    let mut groups: Vec<(String, usize, i64)> = Vec::new();
    for p in pulses.iter().filter(|p| absorbed(p)) {
        let label = bonuses(p);
        let gained = p.exp_gained + p.axp_gained;
        match groups.iter_mut().find(|(l, _, _)| *l == label) {
            Some(group) => {
                group.1 += 1;
                group.2 += gained;
            }
            None => groups.push((label, 1, gained)),
        }
    }
    if !groups.is_empty() {
        groups.sort_by_key(|group| std::cmp::Reverse(group.2));
        let all: usize = groups.iter().map(|g| g.1).sum();
        lines.push(String::new());
        lines.push("Bonus Breakdown (normal pulses, as the bar said them):".to_owned());
        for (label, count, gained) in &groups {
            #[allow(clippy::cast_precision_loss)]
            let share = *count as f64 * 100.0 / all as f64;
            lines.push(format!(
                "  {label:<24} {count:>6} pulses ({share:>5.1}%)  {gained:>9} gained"
            ));
        }
    }
    lines
}

/// How far apart the normal pulses came, gaps left out.
fn timing_lines(pulses: &[Pulse]) -> Vec<String> {
    let mut lines = Vec::new();
    let mut gaps = intervals(pulses);
    if !gaps.is_empty() {
        gaps.sort_unstable();
        lines.push(String::new());
        lines.push("Pulse Timing:".to_owned());
        lines.push(format!("  Min interval: {} seconds", gaps[0]));
        lines.push(format!("  Max interval: {} seconds", gaps[gaps.len() - 1]));
        lines.push(format!("  Avg interval: {:.1} seconds", mean(&gaps)));
    }
    lines
}

/// How full the mind and the field pool were over the pulses.
fn mind_lines(pulses: &[Pulse]) -> Vec<String> {
    let mut lines = Vec::new();
    let minds: Vec<i64> = pulses
        .iter()
        .filter_map(|p| p.mind_percent.map(i64::from))
        .collect();
    if !minds.is_empty() {
        let locked = minds.iter().filter(|m| **m >= 100).count();
        lines.push(String::new());
        lines.push("Mind & Pool:".to_owned());
        #[allow(clippy::cast_precision_loss)]
        let at_rest = locked as f64 * 100.0 / minds.len() as f64;
        lines.push(format!(
            "  Avg mind fullness: {:.1}%  ({at_rest:.1}% of pulses at must-rest)",
            mean(&minds)
        ));
        let pools: Vec<(u32, u32)> = pulses
            .iter()
            .filter_map(|p| Some((p.fxp?, p.fxp_max?)))
            .filter(|(_, max)| *max > 0)
            .collect();
        if !pools.is_empty() {
            let capped = pools.iter().filter(|(f, m)| f >= m).count();
            #[allow(clippy::cast_precision_loss)]
            let avg = pools
                .iter()
                .map(|(f, m)| f64::from(*f) * 100.0 / f64::from(*m))
                .sum::<f64>()
                / pools.len() as f64;
            #[allow(clippy::cast_precision_loss)]
            let capped_pct = capped as f64 * 100.0 / pools.len() as f64;
            lines.push(format!(
                "  Avg pool fullness: {avg:.1}%  ({capped_pct:.1}% of pulses pool-capped)"
            ));
        }
    }
    lines
}

/// The whole report over a span: `pulses` oldest first, within `from..=to`.
#[must_use]
pub fn range(name: &str, pulses: &[Pulse], from: i64, to: i64) -> Vec<String> {
    let period = format!("Period: {} to {}", stamp(from), stamp(to));
    let Some(totals) = Totals::of(pulses) else {
        return vec![
            "No experience data found for the specified time period.".to_owned(),
            period,
        ];
    };
    let first = &pulses[0];
    let (per_hour, active, unit) = rate(pulses);
    #[allow(clippy::cast_precision_loss)]
    let pct = |part: i64| {
        if totals.total() > 0 {
            part as f64 * 100.0 / totals.total() as f64
        } else {
            0.0
        }
    };
    let rule = "=".repeat(62);
    let mut lines = vec![
        rule.clone(),
        format!("Experience Report for {name}"),
        period,
        "-".repeat(62),
        format!("Starting Exp: {} (axp {})", first.exp, first.axp),
        format!(
            "Ending Exp:   {} (axp {}) - {}",
            totals.end_exp,
            totals.end_axp,
            levels::label(totals.end_exp)
        ),
    ];
    let (from_level, to_level) = (
        levels::level_for(first.exp),
        levels::level_for(totals.end_exp),
    );
    if to_level > from_level {
        lines.push(format!(
            "Levels Gained: {} ({from_level} -> {to_level})",
            to_level - from_level
        ));
    }
    lines.push(format!(
        "Total Gained: {} exp, {} ascension",
        totals.exp_gained, totals.axp_gained
    ));
    lines.push(String::new());
    lines.push("Of which:".to_owned());
    lines.push(format!(
        "  Bounty:   {} ({:.2}%)",
        totals.bounty,
        pct(totals.bounty)
    ));
    lines.push(format!(
        "  Brooch:   {} ({:.2}%)",
        totals.brooch,
        pct(totals.brooch)
    ));
    lines.push(format!(
        "  Instant:  {} ({:.2}%)",
        totals.instant,
        pct(totals.instant)
    ));

    lines.extend(bonus_lines(pulses));
    lines.extend(timing_lines(pulses));
    lines.extend(mind_lines(pulses));

    lines.push(String::new());
    lines.push("Statistics:".to_owned());
    lines.push(format!(
        "  Active Time:  {}h {}m (gaps >{GAP}s excluded)",
        active / 3600,
        active % 3600 / 60
    ));
    lines.push(format!("  Rate:         {per_hour} {unit}/hour (active)"));
    lines.push(format!("  Total Pulses: {}", totals.pulses));
    if let Some(left) = pulses.iter().rev().find_map(|p| p.until_next)
        && left > 0
        && per_hour > 0
    {
        #[allow(clippy::cast_precision_loss)]
        let hours = f64::from(left) / per_hour as f64;
        lines.push(format!(
            "  Next Level:   {left} exp to go (~{hours:.1}h at this rate)"
        ));
    }
    lines.push(rule);
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use hydra_ledger::{Stamp, Who};

    fn pulse(at: i64, exp: u64, gained: i64, source: Source) -> Pulse {
        Pulse {
            who: Who::new("prime", "Nisugi"),
            stamp: Stamp {
                at,
                game_time: None,
            },
            exp,
            axp: 0,
            exp_gained: gained,
            axp_gained: 0,
            instant: 0,
            fxp: Some(700),
            fxp_max: Some(1400),
            until_next: Some(1000),
            lumnis: None,
            rpa: None,
            fashlonae: None,
            mind_percent: Some(50),
            mind_text: None,
            source,
        }
    }

    #[test]
    fn totals_split_by_source() {
        let mut lump = pulse(90, 2560, 500, Source::Instant);
        lump.instant = 480;
        let mut rubbed = pulse(100, 3560, 1000, Source::Brooch);
        rubbed.instant = 1000;
        let rows = [
            pulse(0, 1000, 0, Source::Normal),
            pulse(30, 1060, 60, Source::Normal),
            pulse(60, 2060, 1000, Source::Bounty),
            lump,
            rubbed,
            pulse(120, 3570, 10, Source::Manual),
        ];
        let totals = Totals::of(&rows).unwrap();
        assert_eq!(totals.exp_gained, 2570);
        assert_eq!(totals.total(), 2570);
        assert_eq!(
            (totals.bounty, totals.brooch, totals.instant),
            (1000, 1000, 480)
        );
        assert_eq!(totals.end_exp, 3570);
        assert!(Totals::of(&[]).is_none());
    }

    #[test]
    fn the_rate_counts_a_gap_as_one_pulse() {
        let rows = [
            pulse(0, 1000, 60, Source::Normal),
            pulse(30, 1060, 60, Source::Normal),
            pulse(60, 1120, 60, Source::Normal),
            // An hour away: a gap, counted as thirty seconds.
            pulse(3660, 1180, 60, Source::Normal),
        ];
        let (per_hour, active, _) = rate(&rows);
        assert_eq!(active, 90);
        assert_eq!(per_hour, 240 * 3600 / 90);
    }

    #[test]
    fn timing_leaves_gaps_and_lumps_out() {
        let rows = [
            pulse(500, 3000, 60, Source::Normal),
            pulse(470, 2940, 1000, Source::Instant),
            pulse(440, 1940, 60, Source::Normal),
            pulse(400, 1880, 60, Source::Normal),
            pulse(0, 1820, 60, Source::Normal),
        ];
        let lines = timing(&rows);
        assert!(lines[1].ends_with("40 seconds"), "{lines:?}");
        assert!(lines[2].ends_with("60 seconds"), "{lines:?}");
        assert!(lines[5].ends_with("analyzed: 2"), "{lines:?}");
    }

    #[test]
    fn the_clock_is_eastern() {
        // 2026-07-04 12:00:00 UTC is 08:00:00 Eastern daylight time.
        let at = eastern::midnight((2026, 7, 4)) + 8 * 3600;
        assert_eq!(clock(at), "08:00:00");
        assert_eq!(stamp(at), "2026-07-04 08:00:00");
    }

    #[test]
    fn a_range_report_says_the_whole() {
        let rows = [
            pulse(0, 3000, 0, Source::Normal),
            pulse(30, 3060, 60, Source::Normal),
            pulse(60, 6060, 3000, Source::Bounty),
        ];
        let lines = range("Nisugi", &rows, 0, 60);
        assert!(lines.iter().any(|l| l == "Starting Exp: 3000 (axp 0)"));
        assert!(
            lines
                .iter()
                .any(|l| l.starts_with("Levels Gained: 1 (1 -> 2)"))
        );
        assert!(
            lines
                .iter()
                .any(|l| l == "Total Gained: 3060 exp, 0 ascension")
        );
        assert!(lines.iter().any(|l| l.contains("Avg pool fullness: 50.0%")));
        assert_eq!(
            range("Nisugi", &[], 0, 60)[0],
            "No experience data found for the specified time period."
        );
    }
}
