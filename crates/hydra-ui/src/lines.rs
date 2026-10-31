//! How the story and a stream show their lines, with no toolkit in it: a
//! time on each line, at its start or its end, with seconds or not, on a
//! 12- or 24-hour clock (`XX:XX`, `XX:XX:XX`, `XX:XX:XX AM/PM`); word wrap;
//! and the story's prompts and what the player typed, each shown or not.
//! What a widget of lines draws is decided here, line by line ([`Prompts`]);
//! how it is drawn is the frontend's.
//!
//! Hydra's own answers (`hydra_session::Notice`) are said in a token by
//! what they are about, and a linked table as runs whose links are Hydra's
//! commands, the game's, or a web page.

use std::borrow::Cow;

use hydra_session::NoticeKind;
use hydra_session::notice::{NoticeLink, Span};
use serde::{Deserialize, Serialize};

use crate::story::{Hours, Shown, Stamp, visible};
use crate::theme::Token;
use crate::{RunLink, StyledRun};

/// Where a line's time goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stamps {
    /// No time.
    #[default]
    None,
    /// Before the line: `[7:08 PM] You swing ...`.
    Start,
    /// After it: `You swing ... [7:08 PM]`.
    End,
}

/// How a widget of lines draws them: the story's, or a stream's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "a page of switches: each on or off on its own, as the player picks"
)]
pub struct Lines {
    /// Where each line's time goes, if anywhere.
    pub stamps: Stamps,
    /// A time says its seconds.
    pub seconds: bool,
    /// The clock a time is said on.
    pub hours: Hours,
    /// A long line wraps; unwrapped, the widget scrolls sideways.
    pub wrap: bool,
    /// The story shows the game's prompts.
    pub prompts: bool,
    /// The story shows what the player typed.
    pub echo: bool,
    /// The bounty stream's widget says the task in brief
    /// ([`crate::bounty::brief`]), not as the game words it.
    pub summary: bool,
}

impl Default for Lines {
    /// As the story has always drawn: no times, wrapped, prompts and what
    /// was typed shown.
    fn default() -> Self {
        Self {
            stamps: Stamps::None,
            seconds: false,
            hours: Hours::Twelve,
            wrap: true,
            prompts: true,
            echo: true,
            summary: false,
        }
    }
}

impl Lines {
    /// `text` with the time `at` where this puts it.
    #[must_use]
    pub fn stamped(self, at: Stamp, text: &str) -> String {
        let said = at.said(self.seconds, self.hours);
        match self.stamps {
            Stamps::None => text.to_owned(),
            Stamps::Start => format!("[{said}] {text}"),
            Stamps::End => format!("{text} [{said}]"),
        }
    }

    /// A line of the game's runs with the time `at` where this puts it: a
    /// plain run of its own before them or after them, or none.
    #[must_use]
    pub fn stamped_runs(self, at: Stamp, runs: &[StyledRun]) -> Cow<'_, [StyledRun]> {
        let run = |text: String| StyledRun {
            text,
            ..StyledRun::default()
        };
        let said = || at.said(self.seconds, self.hours);
        match self.stamps {
            Stamps::None => Cow::Borrowed(runs),
            Stamps::Start => {
                let mut all = vec![run(format!("[{}] ", said()))];
                all.extend_from_slice(runs);
                Cow::Owned(all)
            }
            Stamps::End => {
                let mut all = runs.to_vec();
                all.push(run(format!(" [{}]", said())));
                Cow::Owned(all)
            }
        }
    }
}

/// Which of the story's lines are drawn, walking it in order.
///
/// A prompt is drawn only when a line was drawn since the last one drawn, or
/// when it changed (`R>` to `>`). It is decided while walking, where what is
/// left out is known, because a thought whose Thoughts widget is open is not
/// drawn, and the prompt after it would be: a lone `>` in the story for
/// every line another widget showed.
#[derive(Debug, Default)]
pub struct Prompts<'a> {
    /// A line was drawn since the last prompt drawn.
    since: bool,
    /// The last prompt drawn; none yet.
    last: Option<&'a str>,
}

impl<'a> Prompts<'a> {
    /// Whether `shown`, the story's next line, is drawn, as `options` say,
    /// while the streams `open` are shown by widgets of their own and
    /// Hydra's messages by a Hydra widget when `hydra`. Each line is asked
    /// in turn, even one out of sight, so the prompts are counted right.
    pub fn shows(
        &mut self,
        shown: &'a Shown,
        (open, hydra): (&[String], bool),
        options: Lines,
    ) -> bool {
        match shown {
            Shown::Game(runs) => {
                self.line(runs);
                true
            }
            Shown::From(stream, runs) => {
                let draws = !open.contains(stream);
                if draws {
                    self.line(runs);
                }
                draws
            }
            Shown::Typed { .. } => options.echo,
            Shown::Prompt(prompt) => self.draws(prompt) && options.prompts,
            Shown::Gap => true,
            Shown::Hydra(_) => {
                if !hydra {
                    self.said();
                }
                !hydra
            }
            Shown::Said(_) => {
                self.said();
                true
            }
            // A picture a script placed takes no line of text; a line the
            // story leaves out, none at all.
            Shown::Picture(_) | Shown::Left(_) => false,
        }
    }

    /// A line was drawn: it earns the next prompt if it has something to
    /// read ([`visible`]).
    fn line(&mut self, runs: &[StyledRun]) {
        self.since |= visible(runs);
    }

    /// Hydra said something: that earns the next prompt as a line does.
    fn said(&mut self) {
        self.since = true;
    }

    /// Whether `prompt`, next, is drawn: after a line drawn, or changed.
    fn draws(&mut self, prompt: &'a str) -> bool {
        let changed = self.last.is_none_or(|last| last.trim() != prompt.trim());
        let draws = self.since || changed;
        if draws {
            self.last = Some(prompt);
        }
        self.since = false;
        draws
    }
}

/// The text of a line of the story that Find looks through: one drawn --
/// the game's, an echo, Hydra's own while the story shows them -- never a
/// prompt. The streams `open` and `hydra` are as [`Prompts::shows`] has
/// them.
#[must_use]
pub fn find_text<'a>(
    shown: &'a Shown,
    (open, hydra): (&[String], bool),
    options: Lines,
) -> Option<Cow<'a, str>> {
    match shown {
        Shown::Game(runs) => Some(plain(runs)),
        Shown::From(stream, runs) if !open.contains(stream) => Some(plain(runs)),
        Shown::Hydra(text) if !hydra => Some(Cow::Owned(format!("[Hydra] {text}"))),
        Shown::Said(notice) => Some(Cow::Owned(notice.lines().join("\n"))),
        Shown::Typed { prompt, line } if options.echo => {
            Some(Cow::Owned(format!("{prompt}{line}")))
        }
        _ => None,
    }
}

/// A line's runs as the text they say.
#[must_use]
pub fn plain(runs: &[StyledRun]) -> Cow<'_, str> {
    match runs {
        [one] => Cow::Borrowed(one.text.as_str()),
        _ => Cow::Owned(runs.iter().map(|run| run.text.as_str()).collect()),
    }
}

/// The token Hydra's answer is said in, by what it is about.
#[must_use]
pub fn notice_token(kind: NoticeKind) -> Token {
    match kind {
        NoticeKind::Error => Token::Wrong,
        NoticeKind::Warn => Token::Warning,
        NoticeKind::Info | NoticeKind::Debug => Token::Hydra,
    }
}

/// One line of a linked table of Hydra's, `spans`, as runs in fixed width
/// and in `color`, `#rrggbb`: Hydra's own command and the game's each a
/// command link, a page a page's.
#[must_use]
pub fn notice_runs(spans: &[Span], color: &str) -> Vec<StyledRun> {
    spans
        .iter()
        .map(|span| StyledRun {
            text: span.text.clone(),
            monospace: true,
            color: Some(color.to_owned()),
            link: span.link.as_ref().map(|link| match link {
                NoticeLink::Hydra(command) | NoticeLink::Game(command) => RunLink::Command {
                    command: command.clone(),
                },
                NoticeLink::Url(href) => RunLink::Url { href: href.clone() },
            }),
            ..StyledRun::default()
        })
        .collect()
}

/// Whether `command`, clicked in a line of a linked table, `spans`, is one
/// of Hydra's own, sent with its symbol before it, rather than the game's.
#[must_use]
pub fn hydras_command(spans: &[Span], command: &str) -> bool {
    spans
        .iter()
        .any(|span| matches!(&span.link, Some(NoticeLink::Hydra(own)) if own == command))
}
