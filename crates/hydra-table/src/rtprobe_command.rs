//! `.rtprobe`: how near a roundtime's end Hydra sends the next command,
//! and whether the game takes it. A tool for working on Hydra, left out of
//! `.help`.
//!
//! Each round sends a command with a roundtime (`search`) or a cast time
//! (`incant 601`), reads the second that ends, and then sends it again:
//!
//! - `wait`: through the wait a line [`Listener::ask`] makes, roundtime then
//!   quiet spell, so the round measures how late that wait sends after the
//!   tick the clock places for the end, and whether the game refused it.
//! - `spam`: from a little before that tick, again and again until the game
//!   takes it, so the round shows where the game's own gate opened against
//!   the tick: a send taken before it means the clock places the tick late.
//! - `burst`: from the moment the first command is answered, sent every so
//!   many ms without waiting for answers, which come back one a send and in
//!   order; counting them says which send each answer was. No pause, so
//!   where the sending starts owes nothing to the tick the clock places, and
//!   since the first command lands anywhere in its second, the rounds' sends
//!   land at every offset from the tick, not on the same few: every send is
//!   kept, and the gate is placed as finely as the rounds allow.
//!
//! The first command of a round goes out at a random point in its second:
//! sent at once after the last roundtime, every round would land at the
//! same point and look the same however the game counts.
//!
//! Every round is said in the story and written as a row of
//! `rtprobe/<name>_<stamp>_<mode>.csv` in the log folder; the summary is
//! said at the end.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use hydra_session::claimant::Claimed;
use hydra_session::{Listener, Lost, Notice, NoticeKind, Origin, Reply, SessionHandle};
use tokio_util::sync::CancellationToken;

use crate::commands::Handler;

/// Rounds when none are given.
const ROUNDS: u32 = 40;

/// The most rounds one run takes.
const MOST_ROUNDS: u32 = 500;

/// How long an answer is waited for.
const ANSWER: Duration = Duration::from_secs(3);

/// How far before the tick `spam` starts sending.
const SPAM_LEAD: Duration = Duration::from_millis(300);

/// The pause between one `spam` send's answer and the next send.
const SPAM_GAP: Duration = Duration::from_millis(50);

/// The most sends `spam` makes for one round.
const SPAM_MOST: u32 = 40;

/// The spacing between `burst` sends when none is given, in ms.
const BURST_GAP_MS: u64 = 50;

/// The most sends `burst` makes for one round: a whole roundtime of them.
const BURST_MOST: usize = 600;

/// How long a send's roundtime or cast time is waited for after its
/// first prompt.
const STATED_WAIT: Duration = Duration::from_millis(1500);

/// The most refusals one round of `wait` takes before it gives up.
const WAIT_MOST: u32 = 5;

/// `.rtprobe help`.
const HELP: &[&str] = &[
    "rtprobe wait <command> [rounds]   send it again through the wait a script's line makes",
    "rtprobe spam <command> [rounds]   send it again and again from just before the tick",
    "rtprobe burst <command> [rounds] [ms]   send it every ms (50) from just before the tick, unanswered",
    "rtprobe stop                      stop after the round under way",
    "                                  (search for roundtime, a cast such as incant 601 for cast time)",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Wait,
    Spam,
    /// Sends this many ms apart.
    Burst(u64),
}

impl Said {
    const fn word(self) -> &'static str {
        match self {
            Self::Wait => "wait",
            Self::TypeAhead => "typeahead",
            Self::Taken => "taken",
        }
    }
}

impl Mode {
    const fn word(self) -> &'static str {
        match self {
            Self::Wait => "wait",
            Self::Spam => "spam",
            Self::Burst(_) => "burst",
        }
    }
}

/// What one answer to a `burst` send was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Said {
    /// `...wait N seconds.`: refused for roundtime.
    Wait,
    /// `Sorry, you may only type ahead…`: refused for typeahead.
    TypeAhead,
    /// `Roundtime:` or `Cast Roundtime`: taken.
    Taken,
}

/// What `text` answers a send with, if it is an answer.
fn said(text: &str) -> Option<Said> {
    let text = text.trim_start();
    if text.starts_with("...wait ") || text.starts_with("Wait ") {
        Some(Said::Wait)
    } else if text.starts_with("Sorry, you may only type ahead") {
        Some(Said::TypeAhead)
    } else if text.starts_with("Roundtime: ") || text.starts_with("Cast Roundtime ") {
        Some(Said::Taken)
    } else {
        None
    }
}

/// One round, its times in seconds from the run's start.
#[derive(Clone, Debug, Default)]
struct Round {
    /// The server second the first command's roundtime ended.
    end: u32,
    /// The tick the clock placed for `end`, when the round's send went.
    edge: f64,
    /// `wait`: when the roundtime wait was over, before the quiet spell.
    rt_over: Option<f64>,
    /// When the send the game answered went.
    sent: f64,
    /// The last refused send before it.
    last_refused: Option<f64>,
    /// Sends made, the answered one counted.
    sends: u32,
    /// Refusals among them.
    refused: u32,
    /// `burst`: refusals for typeahead among them.
    typeahead: u32,
    /// `burst`: every send answered, when it went and what it was told.
    tries: Vec<(f64, Said)>,
    /// The game took the send: it stated a roundtime or a cast time.
    taken: bool,
    /// The seconds from the first end to the end the taken send stated.
    stated: Option<u32>,
}

impl Round {
    fn late(&self) -> f64 {
        self.sent - self.edge
    }
}

type Running = Mutex<HashMap<String, CancellationToken>>;

fn running() -> &'static Running {
    static RUNNING: OnceLock<Running> = OnceLock::new();
    RUNNING.get_or_init(Running::default)
}

/// Stop `roster_name`'s probe, if one runs: whether one did.
pub(crate) fn stop_probe(roster_name: &str) -> bool {
    running()
        .lock()
        .ok()
        .and_then(|mut running| running.remove(&roster_name.to_lowercase()))
        .map(|stop| stop.cancel())
        .is_some()
}

/// The `.rtprobe` family for the character the roster calls `roster_name`.
pub(crate) fn family(handle: SessionHandle, roster_name: String) -> Handler {
    Arc::new(move |line: &str, _| {
        let line = line.trim();
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        if !word.eq_ignore_ascii_case("rtprobe") {
            return None;
        }
        let words: Vec<&str> = rest.split_whitespace().collect();
        let notice = match words.first().map(|w| w.to_lowercase()).as_deref() {
            None | Some("help") => Notice::help_table(NoticeKind::Info, HELP),
            Some("stop") => Notice::line(
                NoticeKind::Info,
                if stop_probe(&roster_name) {
                    "Rtprobe: stopping after the round under way."
                } else {
                    "Rtprobe: nothing is running."
                },
            ),
            Some("wait") => start(&handle, &roster_name, Mode::Wait, &words[1..]),
            Some("spam") => start(&handle, &roster_name, Mode::Spam, &words[1..]),
            Some("burst") => {
                // The spacing is the second number at the end, after the
                // rounds.
                let mut args = words[1..].to_vec();
                let gap = match args.as_slice() {
                    [.., rounds, gap] if rounds.parse::<u32>().is_ok() => gap.parse::<u64>().ok(),
                    _ => None,
                };
                if gap.is_some() {
                    args.pop();
                }
                let gap = gap.unwrap_or(BURST_GAP_MS).clamp(10, 1000);
                start(&handle, &roster_name, Mode::Burst(gap), &args)
            }
            Some(other) => Notice::line(
                NoticeKind::Error,
                format!(
                    "Rtprobe: I do not know rtprobe {other}. rtprobe help lists what it takes."
                ),
            ),
        };
        handle.say(notice.answering());
        Some(Claimed::Done)
    })
}

/// Start a run of `mode` with `args`: the command, then the rounds.
fn start(handle: &SessionHandle, roster_name: &str, mode: Mode, args: &[&str]) -> Notice {
    let (rounds, command) = match args.split_last() {
        Some((last, rest)) if !rest.is_empty() && last.parse::<u32>().is_ok() => {
            (last.parse::<u32>().unwrap_or(ROUNDS), rest.join(" "))
        }
        _ => (ROUNDS, args.join(" ")),
    };
    if command.is_empty() {
        return Notice::line(
            NoticeKind::Error,
            "Rtprobe: which command? rtprobe wait search 40, say.",
        );
    }
    let rounds = rounds.clamp(1, MOST_ROUNDS);
    let name = match crate::pages::who(roster_name) {
        Ok((_, name)) => name.to_owned(),
        Err(why) => return Notice::line(NoticeKind::Error, format!("Rtprobe: {why}")),
    };
    let key = roster_name.to_lowercase();
    let stop = CancellationToken::new();
    {
        let Ok(mut running) = running().lock() else {
            return Notice::line(NoticeKind::Error, "Rtprobe: its record is poisoned.");
        };
        if running.contains_key(&key) {
            return Notice::line(
                NoticeKind::Warn,
                "Rtprobe: one is running on this character; rtprobe stop ends it.",
            );
        }
        running.insert(key.clone(), stop.clone());
    }
    let path = hydra_net::log_dir().join("rtprobe").join(format!(
        "{name}_{}_{}.csv",
        hydra_net::file_stamp(),
        mode.word()
    ));
    let started = match mode {
        Mode::Burst(gap) => format!("Rtprobe: burst {command}, {rounds} rounds, {gap} ms apart."),
        _ => format!("Rtprobe: {} {command}, {rounds} rounds.", mode.word()),
    };
    let handle = handle.clone();
    crate::commands::spawn(async move {
        let ended = run(&handle, mode, &command, rounds, &path, stop).await;
        if let Ok(mut running) = running().lock() {
            running.remove(&key);
        }
        let notice = match ended {
            Ok(lines) => Notice::prose(NoticeKind::Info, lines),
            Err(why) => Notice::line(NoticeKind::Error, format!("Rtprobe: {why}")),
        };
        handle.say(notice.answering());
    });
    Notice::line(NoticeKind::Info, started)
}

/// The run: its rounds, said and written; the summary's lines.
async fn run(
    handle: &SessionHandle,
    mode: Mode,
    command: &str,
    rounds: u32,
    path: &PathBuf,
    stop: CancellationToken,
) -> Result<Vec<String>, String> {
    let mut listener = Listener::join(handle, stop.clone())
        .await
        .ok_or("the session has ended")?;
    let start = Instant::now();
    let mut done = Vec::new();
    let mut misses = 0;
    while done.len() < rounds as usize && !stop.is_cancelled() {
        let round = match one_round(&mut listener, mode, command, start).await {
            Ok(Some(round)) => round,
            Ok(None) => {
                misses += 1;
                if misses >= 5 {
                    return Err(format!(
                        "{command} stated no roundtime or cast time five times; stopped."
                    ));
                }
                continue;
            }
            Err(Lost::Stopped) => break,
            Err(Lost::Connection) => return Err("the connection went.".to_owned()),
        };
        handle.say(Notice::line(NoticeKind::Info, round_said(done.len() + 1, &round)).answering());
        done.push(round);
        // A random point in the second for the next round's first command.
        let roll = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |t| t.subsec_millis());
        if listener.out_of_roundtime().await.is_err()
            || listener
                .hold(Duration::from_millis(u64::from(200 + roll)))
                .await
                .is_err()
        {
            break;
        }
    }
    let written = write_csv(path, mode, &done);
    if matches!(mode, Mode::Burst(_)) {
        let _ = write_sends(path, &done);
    }
    let mut lines = summary(mode, command, &done);
    lines.push(match written {
        Ok(()) => format!("Rounds written to {}.", path.display()),
        Err(why) => format!(
            "The rounds could not be written to {}: {why}.",
            path.display()
        ),
    });
    Ok(lines)
}

/// The roundtime's end and the cast time's, as the state holds them.
fn ends(listener: &Listener) -> (Option<u32>, Option<u32>) {
    let state = listener.state();
    (state.roundtime_ends, state.cast_time_ends)
}

/// The end a command stated: the roundtime's or the cast time's that
/// changed from `before`, waited for up to [`STATED_WAIT`] since a cast
/// states its cast time in a second burst. `None` when neither changed.
async fn stated_end(
    listener: &mut Listener,
    before: (Option<u32>, Option<u32>),
) -> Result<Option<u32>, Lost> {
    let until = Instant::now() + STATED_WAIT;
    loop {
        let (hard, cast) = ends(listener);
        if hard != before.0 {
            return Ok(hard);
        }
        if cast != before.1 {
            return Ok(cast);
        }
        if Instant::now() >= until {
            return Ok(None);
        }
        listener.hold(Duration::from_millis(50)).await?;
    }
}

/// One round: the first command sent and the end it stated read, then the
/// second as `mode` sends it. `None` when the first stated no end.
async fn one_round(
    listener: &mut Listener,
    mode: Mode,
    command: &str,
    start: Instant,
) -> Result<Option<Round>, Lost> {
    let before = ends(listener);
    if listener
        .first_answer(command, Origin::Survey, ANSWER)
        .await?
        .is_none()
    {
        return Ok(None);
    }
    let Some(end) = stated_end(listener, before).await? else {
        return Ok(None);
    };
    let at = |instant: Instant| {
        instant.saturating_duration_since(start).as_secs_f64()
            - start.saturating_duration_since(instant).as_secs_f64()
    };
    let edge = |listener: &Listener| listener.state().instant_of(end).map_or(f64::NAN, at);
    let mut round = Round {
        end,
        ..Round::default()
    };
    match mode {
        Mode::Wait => loop {
            listener.out_of_roundtime().await?;
            round.rt_over = Some(at(Instant::now()));
            listener.quiet().await?;
            round.sent = at(Instant::now());
            round.edge = edge(listener);
            round.sends += 1;
            let before = ends(listener);
            let Some(reply) = listener
                .first_answer(command, Origin::Survey, ANSWER)
                .await?
            else {
                break;
            };
            if refused(&reply) && round.refused < WAIT_MOST {
                round.refused += 1;
                round.last_refused = Some(round.sent);
                continue;
            }
            round.stated = stated_end(listener, before)
                .await?
                .map(|e| e.saturating_sub(end));
            round.taken = round.stated.is_some();
            break;
        },
        Mode::Spam => {
            if let Some(tick) = listener.state().instant_of(end) {
                let from = tick.checked_sub(SPAM_LEAD).unwrap_or(tick);
                listener
                    .hold(from.saturating_duration_since(Instant::now()))
                    .await?;
            }
            while round.sends < SPAM_MOST {
                let sent = at(Instant::now());
                round.sends += 1;
                let before = ends(listener);
                let Some(reply) = listener
                    .first_answer(command, Origin::Survey, ANSWER)
                    .await?
                else {
                    break;
                };
                if refused(&reply) {
                    round.refused += 1;
                    round.last_refused = Some(sent);
                    listener.hold(SPAM_GAP).await?;
                    continue;
                }
                round.sent = sent;
                round.edge = edge(listener);
                round.stated = stated_end(listener, before)
                    .await?
                    .map(|e| e.saturating_sub(end));
                round.taken = round.stated.is_some();
                break;
            }
        }
        Mode::Burst(gap) => burst(listener, command, (end, gap), &mut round, at).await?,
    }
    Ok(Some(round))
}

/// A `burst` round: from now, `command` sent every `gap` ms until an
/// answer says one was taken, then every answer collected. Answers come one a send, in order, so the one taken
/// is the send its answer counts to. A round whose answers do not count
/// up to its sends is not taken.
async fn burst(
    listener: &mut Listener,
    command: &str,
    (end, gap): (u32, u64),
    round: &mut Round,
    at: impl Fn(Instant) -> f64,
) -> Result<(), Lost> {
    let mut sent: Vec<f64> = Vec::new();
    let mut answers: Vec<Said> = Vec::new();
    let heard = |lines: Vec<hydra_model::state::lines::ChunkLine>, answers: &mut Vec<Said>| {
        answers.extend(lines.iter().filter_map(|line| said(&line.text())));
    };
    while sent.len() < BURST_MOST && !answers.contains(&Said::Taken) {
        sent.push(at(Instant::now()));
        listener.send(command, Origin::Survey).await?;
        let lines = listener
            .lines_until(Instant::now() + Duration::from_millis(gap))
            .await?;
        heard(lines, &mut answers);
    }
    let until = Instant::now() + ANSWER;
    while answers.len() < sent.len() && Instant::now() < until {
        let lines = listener
            .lines_until((Instant::now() + Duration::from_millis(100)).min(until))
            .await?;
        heard(lines, &mut answers);
    }
    round.edge = listener.state().instant_of(end).map_or(f64::NAN, &at);
    round.sends = u32::try_from(sent.len()).unwrap_or(u32::MAX);
    let Some(taken) = answers.iter().position(|answer| *answer == Said::Taken) else {
        return Ok(());
    };
    if answers.len() != sent.len() {
        return Ok(());
    }
    round.tries = sent.iter().copied().zip(answers.iter().copied()).collect();
    let before = &answers[..taken];
    round.refused =
        u32::try_from(before.iter().filter(|a| **a == Said::Wait).count()).unwrap_or(u32::MAX);
    round.typeahead =
        u32::try_from(before.iter().filter(|a| **a == Said::TypeAhead).count()).unwrap_or(u32::MAX);
    round.last_refused = before
        .iter()
        .rposition(|answer| *answer == Said::Wait)
        .map(|index| sent[index]);
    round.sent = sent[taken];
    round.taken = true;
    Ok(())
}

/// The game refused the line for roundtime: `...wait 2 seconds.`,
/// `Wait 1 sec.`.
fn refused(reply: &Reply) -> bool {
    reply.texts().iter().any(|text| {
        let text = text.trim_start();
        text.starts_with("...wait ") || text.starts_with("Wait ")
    })
}

/// One round in a line.
fn round_said(number: usize, round: &Round) -> String {
    let mut said = format!(
        "Rtprobe round {number}: {}, sent {:+.3} s from the tick",
        if round.taken { "taken" } else { "not taken" },
        round.late()
    );
    if let Some(over) = round.rt_over {
        let _ = write!(
            said,
            " (roundtime wait over at {:+.3} s)",
            over - round.edge
        );
    }
    if round.refused > 0 {
        let _ = write!(said, "; {} refused of {} sent", round.refused, round.sends);
    }
    if round.typeahead > 0 {
        let _ = write!(said, ", {} for typeahead", round.typeahead);
    }
    if let Some(last) = round.last_refused {
        let _ = write!(said, ", the last at {:+.3} s", last - round.edge);
    }
    said.push('.');
    said
}

/// The least, middle, ninetieth and most of `values`, in a line.
fn spread(values: &mut [f64]) -> String {
    values.sort_by(f64::total_cmp);
    let Some((&least, &most)) = values.first().zip(values.last()) else {
        return "none".to_owned();
    };
    // The value `percent` of the way along, to the nearest.
    let at = |percent: usize| values[((values.len() - 1) * percent + 50) / 100];
    format!(
        "least {least:+.3}, median {:+.3}, 90th {:+.3}, most {most:+.3} s",
        at(50),
        at(90)
    )
}

/// The run's summary.
fn summary(mode: Mode, command: &str, rounds: &[Round]) -> Vec<String> {
    let taken = rounds.iter().filter(|r| r.taken).count();
    let sends: u32 = rounds.iter().map(|r| r.sends).sum();
    let refused: u32 = rounds.iter().map(|r| r.refused).sum();
    let mut lines = vec![format!(
        "Rtprobe {} {command}: {} rounds, {taken} taken; {sends} sends, {refused} refused.",
        mode.word(),
        rounds.len()
    )];
    let mut late: Vec<f64> = rounds.iter().filter(|r| r.taken).map(Round::late).collect();
    match mode {
        Mode::Wait => {
            lines.push(format!("Sent after the tick: {}.", spread(&mut late)));
            let mut over: Vec<f64> = rounds
                .iter()
                .filter_map(|r| r.rt_over.map(|over| over - r.edge))
                .collect();
            lines.push(format!(
                "Roundtime wait over after the tick: {}.",
                spread(&mut over)
            ));
            lines.push(format!(
                "Refused per thousand sends: {:.1}.",
                if sends == 0 {
                    0.0
                } else {
                    f64::from(refused) * 1000.0 / f64::from(sends)
                }
            ));
        }
        Mode::Spam | Mode::Burst(_) => {
            if let Mode::Burst(gap) = mode {
                let typeahead: u32 = rounds.iter().map(|r| r.typeahead).sum();
                lines.push(format!(
                    "Sent {gap} ms apart; {typeahead} refused for typeahead before a taken send."
                ));
                lines.push(gate_said(rounds));
            }
            let early = late.iter().filter(|late| **late < 0.0).count();
            lines.push(format!(
                "Taken sends against the tick: {}.",
                spread(&mut late)
            ));
            let mut last: Vec<f64> = rounds
                .iter()
                .filter_map(|r| r.last_refused.map(|last| last - r.edge))
                .collect();
            lines.push(format!(
                "Last refused send against the tick: {}.",
                spread(&mut last)
            ));
            lines.push(format!(
                "Taken before the tick: {early} of {taken} (none means the clock never places it late)."
            ));
        }
    }
    lines
}

/// Where the gate opened, from every `burst` send of every round against
/// its round's tick: the latest send refused for roundtime and the earliest
/// taken, and how many of each fell on the wrong side of the other.
fn gate_said(rounds: &[Round]) -> String {
    let offsets = |wanted: Said| -> Vec<f64> {
        rounds
            .iter()
            .flat_map(|r| {
                r.tries
                    .iter()
                    .filter(move |(_, said)| *said == wanted)
                    .map(move |(at, _)| at - r.edge)
            })
            .collect()
    };
    let (waits, taken) = (offsets(Said::Wait), offsets(Said::Taken));
    let latest_wait = waits.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let earliest_taken = taken.iter().copied().fold(f64::INFINITY, f64::min);
    if waits.is_empty() || taken.is_empty() {
        return "The gate: not enough sends either side to place it.".to_owned();
    }
    let crossed = waits.iter().filter(|at| **at > earliest_taken).count()
        + taken.iter().filter(|at| **at < latest_wait).count();
    format!(
        "The gate, from {} sends: latest refused {latest_wait:+.3} s, earliest taken \
         {earliest_taken:+.3} s against the tick; {crossed} on the wrong side of the other.",
        waits.len() + taken.len()
    )
}

/// Every `burst` send as CSV beside `path`, as `<name>.sends.csv`: its
/// round, its offset from the tick, and its answer.
fn write_sends(path: &std::path::Path, rounds: &[Round]) -> std::io::Result<()> {
    let mut csv = String::from("round,offset,answer\n");
    for (number, round) in rounds.iter().enumerate() {
        for (at, said) in &round.tries {
            let _ = writeln!(csv, "{},{:.3},{}", number + 1, at - round.edge, said.word());
        }
    }
    std::fs::write(path.with_extension("sends.csv"), csv)
}

/// The rounds as CSV at `path`.
fn write_csv(path: &PathBuf, mode: Mode, rounds: &[Round]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut csv = String::from(
        "mode,round,end,edge,rt_over,sent,late,last_refused,sends,refused,typeahead,taken,stated\n",
    );
    let opt = |value: Option<f64>| value.map(|v| format!("{v:.3}")).unwrap_or_default();
    for (number, round) in rounds.iter().enumerate() {
        let _ = writeln!(
            csv,
            "{},{},{},{:.3},{},{:.3},{:.3},{},{},{},{},{},{}",
            mode.word(),
            number + 1,
            round.end,
            round.edge,
            opt(round.rt_over),
            round.sent,
            round.late(),
            opt(round.last_refused),
            round.sends,
            round.refused,
            round.typeahead,
            round.taken,
            round.stated.map(|rt| rt.to_string()).unwrap_or_default()
        );
    }
    std::fs::write(path, csv)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_spread_reads_least_median_ninetieth_and_most() {
        let mut values = vec![0.4, 0.1, 0.3, 0.2, 0.5];
        assert_eq!(
            spread(&mut values),
            "least +0.100, median +0.300, 90th +0.500, most +0.500 s"
        );
        assert_eq!(spread(&mut []), "none");
    }

    #[test]
    fn a_burst_answer_is_a_refusal_a_typeahead_or_taken() {
        assert_eq!(said("...wait 1 seconds."), Some(Said::Wait));
        assert_eq!(said("Wait 1 sec."), Some(Said::Wait));
        assert_eq!(
            said("Sorry, you may only type ahead 2 commands."),
            Some(Said::TypeAhead)
        );
        assert_eq!(said("Roundtime: 3 sec."), Some(Said::Taken));
        assert_eq!(said("Cast Roundtime 1 Second."), Some(Said::Taken));
        assert_eq!(said("Roundtime changed to 1 second."), None);
        assert_eq!(said("You don't find anything of interest here."), None);
    }

    /// The gate is placed from every send of every round, each against its
    /// own round's tick.
    #[test]
    fn the_gate_is_placed_from_every_send_of_every_round() {
        let round = |edge: f64, tries: &[(f64, Said)]| Round {
            edge,
            tries: tries.to_vec(),
            ..Round::default()
        };
        let rounds = [
            round(
                10.0,
                &[(9.80, Said::Wait), (9.85, Said::Wait), (9.90, Said::Taken)],
            ),
            round(
                20.0,
                &[
                    (19.83, Said::Wait),
                    (19.87, Said::TypeAhead),
                    (19.88, Said::Taken),
                ],
            ),
        ];
        assert_eq!(
            gate_said(&rounds),
            "The gate, from 5 sends: latest refused -0.150 s, earliest taken -0.120 s \
             against the tick; 0 on the wrong side of the other."
        );
    }

    #[test]
    fn a_wait_line_is_a_refusal() {
        let reply = |text: &str| Reply {
            lines: vec![hydra_model::state::lines::ChunkLine::plain(text)],
            ..Reply::default()
        };
        assert!(refused(&reply("...wait 1 seconds.")));
        assert!(refused(&reply("Wait 2 sec.")));
        assert!(!refused(&reply("You search around.")));
    }
}
