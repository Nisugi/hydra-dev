//! Each stream's own lines, kept for a widget of that stream: thoughts,
//! speech, arrivals, and any other the game sends, painted by the
//! character's highlights as the story's are. Kept
//! whether the story shows them or not, since the game drops some streams
//! from the story when their window is closed -- speech is main's copy --
//! and a widget of one is that window, open.

use std::collections::{BTreeMap, VecDeque};

use crate::StyledRun;

use super::Stamp;

/// Lines a stream keeps, newest last, unless its character's scrollback
/// says ([`super::Scrollback`]).
pub const MAX_STREAM: usize = 500;

/// The streams read alongside the story, in the order a list shows them:
/// id, name. What a front end offers a window, a chip or a switch for.
pub const STREAMS: [(&str, &str); 8] = [
    ("speech", "Speech"),
    ("thoughts", "Thoughts"),
    ("voln", "Voln"),
    ("familiar", "Familiar"),
    ("announcements", "Announcements"),
    ("ambients", "Ambients"),
    ("logons", "Arrivals"),
    ("death", "Deaths"),
];

/// The player's own streams among `own`, those a rule made: each trimmed,
/// once, and not one of [`STREAMS`] nor `main`, the story, which is no
/// stream to send lines to. What every front end offers beside the game's.
pub fn own_streams<'a>(own: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut streams: Vec<String> = Vec::new();
    for id in own {
        let id = id.trim();
        if !id.is_empty()
            && id != "main"
            && !STREAMS.iter().any(|(known, _)| *known == id)
            && !streams.iter().any(|kept| kept == id)
        {
            streams.push(id.to_owned());
        }
    }
    streams
}

/// Every stream heard, by id.
#[derive(Debug, Default)]
pub struct Streams {
    by_id: BTreeMap<String, Kept>,
    /// The most lines each keeps; [`MAX_STREAM`] until set.
    most: Option<usize>,
}

/// One stream's lines.
#[derive(Debug, Default)]
pub struct Kept {
    /// Its lines, oldest first, each with when it arrived.
    pub lines: VecDeque<(Stamp, Vec<StyledRun>)>,
    /// Lines heard, ever: a tab not showing counts what came since.
    pub heard: u64,
}

impl Streams {
    /// Keep `lines`, heard on stream `id`.
    pub fn hear(&mut self, id: &str, lines: impl IntoIterator<Item = Vec<StyledRun>>) {
        let most = self.most.unwrap_or(MAX_STREAM);
        let kept = self.by_id.entry(id.to_owned()).or_default();
        for line in lines {
            kept.lines.push_back((Stamp::now(), line));
            kept.heard += 1;
            while kept.lines.len() > most {
                kept.lines.pop_front();
            }
        }
    }

    /// Keep `most` lines in each stream, from now: the oldest past it let
    /// go at once.
    pub fn keep(&mut self, most: usize) {
        self.most = Some(most);
        for kept in self.by_id.values_mut() {
            while kept.lines.len() > most {
                kept.lines.pop_front();
            }
        }
    }

    /// Stream `id`'s lines, once it has sent any.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Kept> {
        self.by_id.get(id)
    }

    /// Every line of stream `id` said to have arrived `at`, as a test sets
    /// the clock.
    pub fn stamp_all(&mut self, id: &str, at: Stamp) {
        let kept = self.by_id.entry(id.to_owned()).or_default();
        for (stamp, _) in &mut kept.lines {
            *stamp = at;
        }
    }

    /// The newest line of stream `id` that says `text`.
    #[must_use]
    pub fn last(&self, id: &str, text: &str) -> Option<&Vec<StyledRun>> {
        let text = text.trim();
        self.by_id
            .get(id)?
            .lines
            .iter()
            .rev()
            .map(|(_, line)| line)
            .find(|line| says(line, text))
    }

    /// The newest line of stream `id` that says `text`, taken out of it: a
    /// line the stream rules moved to another stream.
    pub fn take_last(&mut self, id: &str, text: &str) -> Option<Vec<StyledRun>> {
        let text = text.trim();
        let kept = self.by_id.get_mut(id)?;
        let at = kept.lines.iter().rposition(|(_, line)| says(line, text))?;
        kept.lines.remove(at).map(|(_, line)| line)
    }

    /// Every stream heard, by id.
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.by_id.keys().map(String::as_str)
    }
}

/// Whether `line` says `text`, trimmed: its runs' text, trimmed.
fn says(line: &[StyledRun], text: &str) -> bool {
    line.iter()
        .map(|run| run.text.as_str())
        .collect::<String>()
        .trim()
        == text
}
