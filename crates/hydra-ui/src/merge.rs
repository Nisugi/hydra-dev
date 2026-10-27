//! Shared streams, merged across characters, for the hub's Chat card.
//!
//! - **The same line is a duplicate line.** A thought on a channel reaches
//!   every listening character verbatim, and so does another player's
//!   speech in a room two characters share. Identical text on the same
//!   stream from two characters is one line.
//! - **Within one second.** A repeat after that is a new line, as is a
//!   repeat heard by the same character.
//! - **Tagged by character**, each by its key, `GAME:Name`, so the line says
//!   whose it was and the hub can call them by their nicknames.
//! - **A line said to one of them reads as the others read it.** `Kiyna
//!   says to you, "hi"` to Nisugi is `Kiyna says to Nisugi, "hi"` to
//!   Dicate: one line, matched by putting each copy said to its receiver
//!   into that third-person form (`addressed`), which is also the form
//!   shown, since "you" on a shared card names nobody. Own speech (`You
//!   say`) stays its own line.
//!
//! Every stream read alongside the story ([`crate::story::STREAMS`]) merges,
//! and those of the player's own the stream rules make that a card shows
//! ([`MergedHistory::merge_also`]); which of them a card shows is the card's. Pure: the caller supplies the
//! clock, so the window is testable.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::StyledRun;
use crate::story::STREAMS;

/// How far apart two arrivals may be and still be one line.
pub const MATCH_WINDOW: Duration = Duration::from_secs(1);

/// Merged lines the history keeps: the newest.
pub const MAX_MERGED_HISTORY: usize = 500;

/// One merged line: its text once, and every character that received it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergedLine {
    /// Its number: a line offered again with the same number is the same
    /// line gaining a character, not a new one.
    pub id: u64,
    /// The game's stream id.
    pub stream: String,
    /// The text, styled as the first character received it.
    pub runs: Vec<StyledRun>,
    /// Who received it, in arrival order: each character's key, `GAME:Name`.
    pub from: Vec<String>,
}

/// A line seen recently enough that another character's copy may still
/// arrive.
#[derive(Debug)]
struct Recent {
    at: Instant,
    text: String,
    sessions: Vec<u32>,
    line: MergedLine,
}

/// Merges shared-stream lines across characters. See the module docs.
#[derive(Debug, Default)]
pub struct Merger {
    next: u64,
    recent: VecDeque<Recent>,
    /// Streams merged beside [`STREAMS`]: the player's own a card shows.
    also: Vec<String>,
}

impl Merger {
    /// Offer one line of `stream`, received at `now` by the session
    /// `session` -- the character keyed `key`, named `name` -- and get back
    /// what to show: a new line, or an earlier one gaining this character.
    /// `None` when the stream does not merge.
    pub fn offer(
        &mut self,
        now: Instant,
        (session, key, name): (u32, &str, &str),
        stream: &str,
        runs: &[StyledRun],
    ) -> Option<MergedLine> {
        if !STREAMS.iter().any(|(id, _)| *id == stream) && !self.also.iter().any(|id| id == stream)
        {
            return None;
        }
        while self
            .recent
            .front()
            .is_some_and(|recent| now.saturating_duration_since(recent.at) > MATCH_WINDOW)
        {
            self.recent.pop_front();
        }
        let runs = addressed(runs, name);
        let text: String = runs.iter().map(|run| run.text.as_str()).collect();
        let same = self.recent.iter_mut().find(|recent| {
            recent.line.stream == stream
                && recent.text == text
                && !recent.sessions.contains(&session)
        });
        if let Some(seen) = same {
            seen.sessions.push(session);
            seen.line.from.push(key.to_owned());
            return Some(seen.line.clone());
        }
        let merged = MergedLine {
            id: self.next,
            stream: stream.to_owned(),
            runs,
            from: vec![key.to_owned()],
        };
        self.next += 1;
        self.recent.push_back(Recent {
            at: now,
            text,
            sessions: vec![session],
            line: merged.clone(),
        });
        Some(merged)
    }
}

/// A line said to `name`, as anyone else there reads it: the `you` just
/// before the comma that opens the quote becomes the name (`says to you, "`,
/// `asks you, "`, `yells at you, "`). Anything else, and a `you` split
/// across two styled runs, is returned as it came.
fn addressed(runs: &[StyledRun], name: &str) -> Vec<StyledRun> {
    let text: String = runs.iter().map(|run| run.text.as_str()).collect();
    let Some(quote) = text.find('"') else {
        return runs.to_vec();
    };
    let Some(before) = text[..quote].trim_end().strip_suffix("you,") else {
        return runs.to_vec();
    };
    if name.is_empty() || !before.ends_with(' ') {
        return runs.to_vec();
    }
    let at = before.len();
    let mut offset = 0;
    runs.iter()
        .map(|run| {
            let start = offset;
            offset += run.text.len();
            let mut run = run.clone();
            if at >= start && at + 3 <= offset {
                run.text.replace_range(at - start..at - start + 3, name);
            }
            run
        })
        .collect()
}

/// What a hub shows of the merged streams: the [`Merger`], and the last
/// [`MAX_MERGED_HISTORY`] lines it made, each kept once however many
/// characters it gained.
#[derive(Debug, Default)]
pub struct MergedHistory {
    merger: Merger,
    lines: VecDeque<MergedLine>,
}

impl MergedHistory {
    /// Offer the lines the session `session` -- the character keyed `key`,
    /// named `name` -- received at `now`, each with its stream
    /// ([`Merger::offer`]). Whether any merged.
    pub fn offer(
        &mut self,
        now: Instant,
        who: (u32, &str, &str),
        lines: &[(String, Vec<StyledRun>)],
    ) -> bool {
        let mut any = false;
        for (stream, runs) in lines {
            let Some(line) = self.merger.offer(now, who, stream, runs) else {
                continue;
            };
            any = true;
            match self.lines.iter_mut().find(|kept| kept.id == line.id) {
                Some(kept) => kept.clone_from(&line),
                None => self.lines.push_back(line),
            }
        }
        while self.lines.len() > MAX_MERGED_HISTORY {
            self.lines.pop_front();
        }
        any
    }

    /// The lines kept, oldest first.
    pub fn lines(&self) -> impl Iterator<Item = &MergedLine> {
        self.lines.iter()
    }

    /// Merge `streams` too, from now: the player's own a card shows. A
    /// stream the stream rules make is merged only while one does, so one
    /// as busy as `combat` crowds out no one's words.
    pub fn merge_also(&mut self, streams: &[String]) {
        if self.merger.also != streams {
            self.merger.also = streams.to_vec();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(text: &str) -> Vec<StyledRun> {
        vec![StyledRun {
            text: text.to_owned(),
            ..StyledRun::default()
        }]
    }

    const NISUGI: (u32, &str, &str) = (0, "GS3:Nisugi", "Nisugi");

    /// A stream of the player's own merges only while a card shows it: one
    /// as busy as combat is not kept for no one.
    #[test]
    fn a_stream_of_the_players_own_merges_while_a_card_shows_it() {
        let mut history = MergedHistory::default();
        let now = Instant::now();
        let line = [("guild".to_owned(), said("[Guild] hi"))];
        assert!(!history.offer(now, NISUGI, &line), "no card shows it");
        history.merge_also(&["guild".to_owned()]);
        assert!(history.offer(now, NISUGI, &line));
        assert_eq!(history.lines().count(), 1);
    }
    const NERTEN: (u32, &str, &str) = (1, "GS3:Nerten", "Nerten");

    #[test]
    fn one_thought_heard_by_two_characters_is_one_line_tagged_twice() {
        let mut merger = Merger::new_for_test();
        let at = Instant::now();
        let thought = said("[General] Someone: hello");
        let first = merger.offer(at, NISUGI, "thoughts", &thought).unwrap();
        let second = merger
            .offer(
                at + Duration::from_millis(300),
                NERTEN,
                "thoughts",
                &thought,
            )
            .unwrap();
        assert_eq!(first.id, second.id, "the same line, gaining a character");
        assert_eq!(second.from, ["GS3:Nisugi", "GS3:Nerten"]);
    }

    #[test]
    fn after_the_window_or_from_the_same_character_it_is_a_new_line() {
        let mut merger = Merger::new_for_test();
        let at = Instant::now();
        let line = said("Someone says, \"hi\"");
        let first = merger.offer(at, NISUGI, "speech", &line).unwrap();
        // The same character hearing it again is a repeat, not a duplicate.
        let again = merger
            .offer(at + Duration::from_millis(100), NISUGI, "speech", &line)
            .unwrap();
        assert_ne!(first.id, again.id);
        // Another character, but past the window: a new occurrence.
        let late = merger
            .offer(at + Duration::from_millis(1_200), NERTEN, "speech", &line)
            .unwrap();
        assert_ne!(late.id, first.id);
        assert_eq!(late.from, ["GS3:Nerten"]);
    }

    #[test]
    fn only_the_shared_streams_merge_and_only_identical_text() {
        let mut merger = Merger::new_for_test();
        let at = Instant::now();
        assert!(
            merger
                .offer(at, NISUGI, "main", &said("You look around."))
                .is_none()
        );
        assert!(merger.offer(at, NISUGI, "inv", &said("a sword")).is_none());
        // Own speech reads differently to each character: kept as two lines.
        let own = merger
            .offer(at, NISUGI, "speech", &said("You say, \"hi\""))
            .unwrap();
        let heard = merger
            .offer(at, NERTEN, "speech", &said("Nisugi says, \"hi\""))
            .unwrap();
        assert_ne!(own.id, heard.id);
        // The same text on two different streams is two lines.
        let a = merger
            .offer(at, NISUGI, "logons", &said("X arrives."))
            .unwrap();
        let b = merger
            .offer(at, NERTEN, "death", &said("X arrives."))
            .unwrap();
        assert_ne!(a.id, b.id);
    }

    /// A line said to one character is the same occurrence as the others'
    /// copies, and reads as they read it.
    #[test]
    fn a_line_said_to_one_character_is_one_line() {
        let mut merger = Merger::new_for_test();
        let at = Instant::now();
        let dicate = (2, "GS3:Dicate", "Dicate");
        let first = merger
            .offer(at, NISUGI, "speech", &said("Kiyna says to you, \"hi\""))
            .unwrap();
        let second = merger
            .offer(at, dicate, "speech", &said("Kiyna says to Nisugi, \"hi\""))
            .unwrap();
        assert_eq!(first.id, second.id);
        assert_eq!(second.from, ["GS3:Nisugi", "GS3:Dicate"]);
        assert_eq!(
            first.runs[0].text, "Kiyna says to Nisugi, \"hi\"",
            "shown as others see it"
        );
        // `asks you,` alike; a `you` inside the quote is the speech.
        let asked = merger
            .offer(at, NISUGI, "speech", &said("Kiyna asks you, \"ready?\""))
            .unwrap();
        assert_eq!(asked.runs[0].text, "Kiyna asks Nisugi, \"ready?\"");
        let quoted = merger
            .offer(
                at,
                NISUGI,
                "speech",
                &said("Kiyna says, \"I see you, friend\""),
            )
            .unwrap();
        assert_eq!(quoted.runs[0].text, "Kiyna says, \"I see you, friend\"");
    }

    /// A line another character also heard replaces its copy in the
    /// history rather than appearing twice; the history keeps the newest.
    #[test]
    fn the_history_keeps_each_line_once_and_the_newest() {
        let mut history = MergedHistory::default();
        let now = Instant::now();
        let heard = [("thoughts".to_owned(), said("[General] hello"))];
        assert!(history.offer(now, NISUGI, &heard));
        assert!(history.offer(now, NERTEN, &heard));
        let kept: Vec<&MergedLine> = history.lines().collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].from, ["GS3:Nisugi", "GS3:Nerten"]);
        assert!(!history.offer(now, NISUGI, &[("main".to_owned(), said("x"))]));

        let later = now + MATCH_WINDOW * 2;
        let many: Vec<(String, Vec<StyledRun>)> = (0..=MAX_MERGED_HISTORY)
            .map(|n| ("thoughts".to_owned(), said(&format!("[General] {n}"))))
            .collect();
        history.offer(later, NISUGI, &many);
        let kept: Vec<&MergedLine> = history.lines().collect();
        assert_eq!(kept.len(), MAX_MERGED_HISTORY);
        assert_eq!(kept[0].runs[0].text, "[General] 1", "the oldest went");
    }

    impl Merger {
        fn new_for_test() -> Self {
            Self::default()
        }
    }
}
