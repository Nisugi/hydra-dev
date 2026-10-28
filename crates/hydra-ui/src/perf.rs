//! How quick a character's window is, stage by stage: a line from the bytes
//! arriving to its display, and a command from Enter to the game's response
//! displayed, shown per character on the hub.
//!
//! Each stage keeps its last [`KEPT`] samples, and says their median and
//! their 95th percentile: one slow line is a hiccup, a slow median is the
//! problem.
//!
//! - **Line**: a chunk of the game's bytes arriving, to the first frame that
//!   painted a line of it. While Lich's text is shown, the line is Lich's copy
//!   of the game's, matched to it by its text. Split in three:
//!   - **Feed**: the bytes arriving, to the line in the story;
//!   - **Wait**: in the story, to the window's next frame starting;
//!   - and that frame, to its play window drawn.
//! - **Frame**: one whole frame of the windows: the hub, every play window,
//!   every other window open.
//! - **Lich**: the game's bytes arriving, to Lich's copy of the line coming
//!   back; Lich's text shown only.
//! - **Enter -> sent**: a typed line, to its being written to the game:
//!   through Lich, when one runs.
//! - **Sent -> reply**: written, to the next of the game's bytes arriving: the
//!   game and the network, which Hydra cannot make quicker.
//! - **Reply -> screen**: those bytes arriving, to the frame that painted the
//!   next line shown.
//! - **Paint**: how long the play window took to draw one frame.
//!
//! Times are this process's monotonic clock, which every stage shares; a
//! frame painted is the end of the window's drawing of it, so a sample is
//! early by at most what the display then takes to show it.

use std::collections::VecDeque;
use std::time::Duration;

/// How many samples each stage keeps.
pub const KEPT: usize = 100;

/// The most samples a stage holds between two rows of the log.
const FRESH: usize = 100_000;

/// One stage's last [`KEPT`] samples, and those since the log's last row,
/// kept only while the log collects them.
#[derive(Clone, Debug, Default)]
pub struct Samples(VecDeque<Duration>, Vec<Duration>, bool);

impl Samples {
    /// Keep `sample`, letting the oldest go past [`KEPT`]; kept for the
    /// log's next row too while the log is on ([`Perf::collect`]).
    pub fn push(&mut self, sample: Duration) {
        self.0.push_back(sample);
        while self.0.len() > KEPT {
            self.0.pop_front();
        }
        if self.2 && self.1.len() < FRESH {
            self.1.push(sample);
        }
    }

    /// Keep the samples for the log's rows from now, or stop, letting
    /// those kept go: with no log to take them they would only pile up.
    fn collect(&mut self, on: bool) {
        self.2 = on;
        if !on {
            self.1 = Vec::new();
        }
    }

    /// The samples since the last time this was asked, as a log row's three
    /// cells: how many, their median and their 95th percentile, in ms.
    fn take_fresh(&mut self) -> [String; 3] {
        let fresh = Samples(std::mem::take(&mut self.1).into(), Vec::new(), false);
        let ms = |time: Duration| format!("{:.1}", time.as_secs_f64() * 1000.0);
        match fresh.spread() {
            Some((median, slow)) => [fresh.len().to_string(), ms(median), ms(slow)],
            None => ["0".to_owned(), String::new(), String::new()],
        }
    }

    /// How many are kept.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether none is.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The median and the 95th percentile, once there is a sample.
    #[must_use]
    pub fn spread(&self) -> Option<(Duration, Duration)> {
        self.last_spread(KEPT)
    }

    /// [`Self::spread`] of the newest `n` samples alone.
    #[must_use]
    pub fn last_spread(&self, n: usize) -> Option<(Duration, Duration)> {
        let skip = self.0.len().saturating_sub(n);
        let mut sorted: Vec<Duration> = self.0.iter().skip(skip).copied().collect();
        sorted.sort_unstable();
        let at = |fraction: f64| {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                clippy::cast_precision_loss,
                reason = "an index into at most KEPT samples"
            )]
            let at = ((sorted.len() - 1) as f64 * fraction).round() as usize;
            sorted[at]
        };
        (!sorted.is_empty()).then(|| (at(0.5), at(0.95)))
    }
}

/// How a time reads, against its stage's marks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grade {
    /// Quick: nobody would notice.
    Quick,
    /// Noticeable.
    Noticeable,
    /// Slow: felt.
    Slow,
}

/// One stage: its name, what it measures, and where it turns noticeable and
/// slow.
#[derive(Clone, Copy, Debug)]
pub struct Stage {
    /// Its name, as the table says it.
    pub name: &'static str,
    /// Its name in the log's columns.
    pub key: &'static str,
    /// What it measures, in a sentence.
    pub help: &'static str,
    /// Below this, quick.
    pub quick: Duration,
    /// Below this, noticeable; at or past it, slow.
    pub slow: Duration,
}

impl Stage {
    /// How `time` reads for this stage.
    #[must_use]
    pub fn grade(&self, time: Duration) -> Grade {
        if time < self.quick {
            Grade::Quick
        } else if time < self.slow {
            Grade::Noticeable
        } else {
            Grade::Slow
        }
    }
}

const fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

/// Each stage, in the table's order. Its marks are what a person feels, and
/// what Hydra should do: a line on the screen within 30 ms of its bytes reads
/// as at once, and Hydra alone takes 10-20; past 100 ms it is a lag. A frame
/// is due every 16 ms at 60 a second. The game's answer is lag as players
/// mean it, the network's and the game's, coloured all the same.
pub const STAGES: [Stage; 9] = [
    Stage {
        name: "Line",
        key: "line",
        help: "The game's text arriving, to it on the screen.",
        quick: ms(30),
        slow: ms(100),
    },
    Stage {
        name: "  Feed",
        key: "feed",
        help: "Of that: the text arriving, to the window having it.",
        quick: ms(10),
        slow: ms(50),
    },
    Stage {
        name: "  Wait",
        key: "wait",
        help: "Of that: the window having it, to the window starting to draw.",
        quick: ms(20),
        slow: ms(100),
    },
    Stage {
        name: "Lich",
        key: "lich",
        help: "The game's text arriving, to Lich passing it back: Lich's own time.",
        quick: ms(50),
        slow: ms(150),
    },
    Stage {
        name: "Enter -> sent",
        key: "sent",
        help: "You press Enter, to the line written to the game (through Lich, when it runs).",
        quick: ms(5),
        slow: ms(20),
    },
    Stage {
        name: "Sent -> reply",
        key: "reply",
        help: "Lag: the line written, to the game's answer arriving. The network and the game, not Hydra.",
        quick: ms(200),
        slow: ms(400),
    },
    Stage {
        name: "Reply -> screen",
        key: "screen",
        help: "The game's answer arriving, to it on the screen.",
        quick: ms(30),
        slow: ms(100),
    },
    Stage {
        name: "Paint",
        key: "paint",
        help: "Drawing the play window, once.",
        quick: ms(8),
        slow: ms(16),
    },
    Stage {
        name: "Frame",
        key: "frame",
        help: "Drawing every window once: the hub, each play window, the rest.",
        quick: ms(16),
        slow: ms(33),
    },
];

/// A time as a person reads it: `0.4 ms`, `12 ms`, `1.25 s`.
#[must_use]
pub fn took(time: Duration) -> String {
    let ms = time.as_secs_f64() * 1000.0;
    if ms < 10.0 {
        format!("{ms:.1} ms")
    } else if ms < 1000.0 {
        format!("{ms:.0} ms")
    } else {
        format!("{:.2} s", ms / 1000.0)
    }
}

/// The stages a screen's drawing takes, which a terminal times apart from
/// the window: by their keys.
pub const SCREEN_KEYS: [&str; 6] = ["line", "feed", "wait", "screen", "paint", "frame"];

/// Lag as players mean it: [`STAGES`]' sent-to-reply stage, the network's
/// and the game's.
pub const LAG: Stage = STAGES[5];

/// One character's stages.
#[derive(Clone, Debug, Default)]
pub struct Perf {
    /// The game's bytes arriving, to a line of them painted.
    pub line: Samples,
    /// The game's bytes arriving, to Lich's copy of the line.
    pub lich: Samples,
    /// A typed line, to its being written.
    pub sent: Samples,
    /// Written, to the game's next bytes.
    pub reply: Samples,
    /// The reply's bytes arriving, to the next line shown painted.
    pub screen: Samples,
    /// One frame of the play window, drawn.
    pub paint: Samples,
    /// The game's bytes arriving, to the line in the story.
    pub feed: Samples,
    /// A line in the story, to the next frame starting.
    pub wait: Samples,
    /// One whole frame of the windows.
    pub frame: Samples,
    /// How often the window fell behind the session and lost events.
    pub gaps: u64,
    /// The game's lines heard, ever.
    pub game_lines: u64,
    /// Lich's lines heard, ever.
    pub lich_lines: u64,
    /// Lines typed, ever.
    pub typed: u64,
    /// The counts as of the log's last row.
    logged: [u64; 4],
}

impl Perf {
    /// Keep every stage's samples for the log's rows from now, or stop.
    pub fn collect(&mut self, on: bool) {
        for stage in [
            &mut self.line,
            &mut self.lich,
            &mut self.sent,
            &mut self.reply,
            &mut self.screen,
            &mut self.paint,
            &mut self.feed,
            &mut self.wait,
            &mut self.frame,
        ] {
            stage.collect(on);
        }
    }

    /// The log's columns after the time and the character's: what a row of
    /// [`Self::log_row`] says, in order.
    #[must_use]
    pub fn log_header() -> String {
        let mut columns = vec![
            "lich".to_owned(),
            "view".to_owned(),
            "game_lines".to_owned(),
            "lich_lines".to_owned(),
            "typed".to_owned(),
            "gaps".to_owned(),
        ];
        for stage in STAGES {
            for what in ["n", "median_ms", "p95_ms"] {
                columns.push(format!("{}_{what}", stage.key));
            }
        }
        for key in SCREEN_KEYS {
            for what in ["n", "median_ms", "p95_ms"] {
                columns.push(format!("terminal_{key}_{what}"));
            }
        }
        columns.join(",")
    }

    /// A row of the log, `lich` and `view` as the story has them: what
    /// happened since the last row, which this begins again.
    pub fn log_row(&mut self, lich: bool, view: &str, terminal: &mut Self) -> String {
        let now = [self.game_lines, self.lich_lines, self.typed, self.gaps];
        let since: Vec<String> = now
            .iter()
            .zip(self.logged)
            .map(|(now, then)| now.saturating_sub(then).to_string())
            .collect();
        self.logged = now;
        let mut cells = vec![if lich { "on" } else { "off" }.to_owned(), view.to_owned()];
        cells.extend(since);
        for samples in [
            &mut self.line,
            &mut self.feed,
            &mut self.wait,
            &mut self.lich,
            &mut self.sent,
            &mut self.reply,
            &mut self.screen,
            &mut self.paint,
            &mut self.frame,
        ] {
            cells.extend(samples.take_fresh());
        }
        for key in SCREEN_KEYS {
            if let Some(samples) = terminal.screen_stage(key) {
                cells.extend(samples.take_fresh());
            }
        }
        cells.join(",")
    }

    /// The samples of the stage keyed `key` among [`SCREEN_KEYS`].
    fn screen_stage(&mut self, key: &str) -> Option<&mut Samples> {
        Some(match key {
            "line" => &mut self.line,
            "feed" => &mut self.feed,
            "wait" => &mut self.wait,
            "screen" => &mut self.screen,
            "paint" => &mut self.paint,
            "frame" => &mut self.frame,
            _ => return None,
        })
    }

    /// Each stage, with its samples, for a terminal's table: the stages a
    /// screen's drawing takes from `terminal`, the rest -- Lich, the line
    /// sent, the game's reply -- from these, which are the session's.
    #[must_use]
    pub fn terminal_stages<'a>(
        &'a self,
        lichs_text: bool,
        terminal: &'a Self,
    ) -> [(Stage, &'a Samples); 9] {
        let mut stages = self.stages(lichs_text);
        let theirs = terminal.stages(lichs_text);
        for (at, (stage, samples)) in stages.iter_mut().enumerate() {
            if SCREEN_KEYS.contains(&stage.key) {
                *samples = theirs[at].1;
            }
        }
        stages
    }

    /// Each stage, with its samples, for a table: [`STAGES`]' order. While
    /// Lich's text is shown (`lichs_text`), a line's feed is Lich's hop, and
    /// is marked as Lich's is.
    #[must_use]
    pub fn stages(&self, lichs_text: bool) -> [(Stage, &Samples); 9] {
        let samples = [
            &self.line,
            &self.feed,
            &self.wait,
            &self.lich,
            &self.sent,
            &self.reply,
            &self.screen,
            &self.paint,
            &self.frame,
        ];
        let mut at = 0;
        samples.map(|samples| {
            let mut stage = STAGES[at];
            if lichs_text && stage.key == "feed" {
                (stage.quick, stage.slow) = (STAGES[3].quick, STAGES[3].slow);
            }
            at += 1;
            (stage, samples)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Samples are kept for the log only while it collects: off, the last
    /// hundred are kept for the widgets and nothing piles up for a log
    /// that is not written.
    #[test]
    fn samples_pile_up_for_the_log_only_while_it_collects() {
        let mut perf = Perf::default();
        for _ in 0..300 {
            perf.frame.push(ms(10));
        }
        assert_eq!(perf.frame.len(), KEPT, "the widgets' hundred");
        assert!(perf.frame.1.is_empty(), "none for a log that is off");
        perf.collect(true);
        perf.frame.push(ms(10));
        assert_eq!(perf.frame.1.len(), 1);
        perf.collect(false);
        assert!(perf.frame.1.is_empty(), "let go as the log goes off");
    }

    #[test]
    fn a_time_is_graded_by_its_stages_marks() {
        let line = STAGES[0];
        assert_eq!(line.grade(ms(24)), Grade::Quick);
        assert_eq!(line.grade(ms(80)), Grade::Noticeable);
        assert_eq!(line.grade(ms(100)), Grade::Slow);
        let perf = Perf::default();
        assert_eq!(perf.stages(false)[5].0.name, "Sent -> reply");
        assert_eq!(perf.stages(false)[5].0.grade(ms(152)), Grade::Quick);
        assert_eq!(perf.stages(false)[5].0.grade(ms(268)), Grade::Noticeable);
        let feed = |lichs_text| perf.stages(lichs_text)[1].0.grade(ms(14));
        assert_eq!(feed(false), Grade::Noticeable);
        assert_eq!(feed(true), Grade::Quick, "Lich's hop, marked as Lich's");
    }

    /// A row says what happened since the last, and its columns match the
    /// header's.
    #[test]
    fn a_log_row_is_what_happened_since_the_last() {
        let mut perf = Perf {
            game_lines: 30,
            ..Perf::default()
        };
        // The log on: its samples are kept for its rows.
        perf.collect(true);
        perf.line.push(ms(20));
        perf.line.push(ms(40));
        let first = perf.log_row(true, "lich", &mut Perf::default());
        assert_eq!(
            first.split(',').count(),
            Perf::log_header().split(',').count()
        );
        assert!(
            first.starts_with("on,lich,30,0,0,0,2,40.0,40.0,"),
            "{first}"
        );
        perf.game_lines = 35;
        let second = perf.log_row(false, "lich", &mut Perf::default());
        assert!(second.starts_with("off,lich,5,0,0,0,0,,,"), "{second}");
        assert_eq!(perf.line.len(), 2, "the table keeps its own");
    }

    #[test]
    fn a_time_is_read_as_a_person_reads_it() {
        assert_eq!(took(Duration::from_micros(400)), "0.4 ms");
        assert_eq!(took(ms(12)), "12 ms");
        assert_eq!(took(ms(1250)), "1.25 s");
        assert_eq!(LAG.key, "reply");
    }

    #[test]
    fn the_last_few_alone() {
        let mut samples = Samples::default();
        for ms_ in [500, 500, 500, 100, 120, 140] {
            samples.push(ms(ms_));
        }
        assert_eq!(samples.last_spread(3), Some((ms(120), ms(140))));
    }

    #[test]
    fn the_median_and_the_slow_end_of_the_last_hundred() {
        let mut samples = Samples::default();
        assert_eq!(samples.spread(), None);
        for ms in 1..=200 {
            samples.push(Duration::from_millis(ms));
        }
        assert_eq!(samples.len(), KEPT, "the newest kept");
        assert_eq!(
            samples.spread(),
            Some((Duration::from_millis(151), Duration::from_millis(195)))
        );
    }
}
