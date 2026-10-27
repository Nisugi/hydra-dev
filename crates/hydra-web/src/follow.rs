//! A page following a character's story, and its streams: which of their
//! lines the page has, and what to send it next.
//!
//! The story numbers its lines from its first ever, dropping the oldest
//! past its limit ([`Story::dropped`]). Its last line can change after it
//! was sent: a prompt becomes the line typed on it, and the live prompt
//! loses its `R` when roundtime ends. So the last line sent is kept, and
//! sent again when it is no longer what the story holds there.
//!
//! A stream's lines never change once kept: each is numbered by the lines
//! the stream has heard, ever ([`Kept::heard`]).

use hydra_ui::story::Kept;
use hydra_ui::{Shown, Story};

use crate::wire::{self, Line};

/// The most lines a page is given when it first shows a character.
pub const FIRST: u64 = 300;
/// The most lines a page is given when it first shows a stream.
pub const FIRST_OF_STREAM: u64 = 100;

/// What a page has of one story.
#[derive(Debug, Default)]
pub struct Follow {
    /// The number of the next line to send.
    next: u64,
    /// The last line sent, as it was.
    last: Option<Shown>,
}

impl Follow {
    /// Following `story` from its last [`FIRST`] lines.
    #[must_use]
    pub fn from_end(story: &Story) -> Self {
        let total = story.dropped + story.lines.len() as u64;
        Self {
            next: total.saturating_sub(FIRST).max(story.dropped),
            last: None,
        }
    }

    /// What to send the page now, if anything: the number of the first line
    /// and the lines from it on, their pictures as `pictures` says.
    pub fn take(&mut self, story: &Story, pictures: &wire::Pictures) -> Option<(u64, Vec<Line>)> {
        let dropped = story.dropped;
        let total = dropped + story.lines.len() as u64;
        let mut from = self.next.min(total);
        if let Some(last) = &self.last
            && let Some(at) = self.next.checked_sub(1)
            && at >= dropped
            && at < total
            && story.lines.get(index(at - dropped)).map(|(_, shown)| shown) != Some(last)
        {
            from = at;
        }
        let from = from.max(dropped);
        if from == total && from == self.next {
            return None;
        }
        let lines = story
            .lines
            .iter()
            .skip(index(from - dropped))
            .map(|(_, shown)| wire::story_line(shown, pictures))
            .collect();
        self.next = total;
        self.last = story.lines.back().map(|(_, shown)| shown.clone());
        Some((from, lines))
    }
}

/// What a page has of one stream.
#[derive(Debug, Default)]
pub struct StreamFollow {
    /// The number of the next line to send; `None` before the first.
    next: Option<u64>,
}

impl StreamFollow {
    /// What to send the page now, if anything: the number of the first line
    /// and the lines from it on; the first time, the last
    /// [`FIRST_OF_STREAM`] the stream keeps.
    pub fn take(&mut self, kept: &Kept) -> Option<(u64, Vec<Line>)> {
        let total = kept.heard;
        let first = total.saturating_sub(kept.lines.len() as u64);
        let from = self
            .next
            .unwrap_or_else(|| total.saturating_sub(FIRST_OF_STREAM))
            .max(first);
        self.next = Some(total);
        if from >= total {
            return None;
        }
        let lines = kept
            .lines
            .iter()
            .skip(index(from - first))
            .map(|(_, runs)| wire::line(&Shown::Game(runs.clone())))
            .collect();
        Some((from, lines))
    }
}

/// A count of the story's lines as an index into it: it holds at most
/// `MAX_STORY`.
fn index(count: u64) -> usize {
    usize::try_from(count).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use hydra_ui::StyledRun;

    use super::*;

    fn game(text: &str) -> Shown {
        Shown::Game(vec![StyledRun::plain(text)])
    }

    fn texts(lines: &[Line]) -> Vec<String> {
        lines
            .iter()
            .map(|line| line.runs.iter().map(|run| run.text.as_str()).collect())
            .collect()
    }

    /// New lines are sent once each; nothing new, nothing sent.
    #[test]
    fn each_line_is_sent_once() {
        let mut story = Story::default();
        story.push(game("one"));
        let mut follow = Follow::from_end(&story);
        let (from, lines) = follow
            .take(&story, &wire::Pictures::default())
            .expect("the first");
        assert_eq!((from, texts(&lines)), (0, vec!["one".to_owned()]));
        assert_eq!(follow.take(&story, &wire::Pictures::default()), None);
        story.push(game("two"));
        let (from, lines) = follow
            .take(&story, &wire::Pictures::default())
            .expect("the next");
        assert_eq!((from, texts(&lines)), (1, vec!["two".to_owned()]));
    }

    /// The prompt sent becomes the line typed on it: it is sent again, in
    /// its place.
    #[test]
    fn a_last_line_changed_is_sent_again() {
        let mut story = Story::default();
        story.push(game("[Town Square]"));
        story.push(Shown::Prompt(">".to_owned()));
        let mut follow = Follow::from_end(&story);
        follow.take(&story, &wire::Pictures::default());
        story.lines.pop_back();
        story.push(Shown::Typed {
            prompt: ">".to_owned(),
            line: "look".to_owned(),
        });
        let (from, lines) = follow
            .take(&story, &wire::Pictures::default())
            .expect("again");
        assert_eq!((from, texts(&lines)), (1, vec![">look".to_owned()]));
    }

    /// A page shown a long story is given its end; lines dropped before the
    /// page took them are skipped, the page told where it goes on from.
    #[test]
    fn a_long_story_is_given_from_its_end() {
        let mut story = Story::default();
        for at in 0..hydra_ui::story::MAX_STORY + 10 {
            story.push(game(&at.to_string()));
        }
        let mut follow = Follow::from_end(&story);
        let (from, lines) = follow
            .take(&story, &wire::Pictures::default())
            .expect("the end");
        assert_eq!(lines.len() as u64, FIRST);
        assert_eq!(from, story.dropped + story.lines.len() as u64 - FIRST);
        let mut behind = Follow::default();
        let (from, _) = behind
            .take(&story, &wire::Pictures::default())
            .expect("what is kept");
        assert_eq!(from, story.dropped, "the dropped are skipped");
    }

    /// A stream is given from the end of what it keeps, then what comes.
    #[test]
    fn a_stream_is_followed_from_its_end() {
        let mut streams = hydra_ui::story::Streams::default();
        streams.hear(
            "thoughts",
            (0..150).map(|at| vec![StyledRun::plain(&at.to_string())]),
        );
        let mut follow = StreamFollow::default();
        let kept = streams.get("thoughts").expect("heard");
        let (from, lines) = follow.take(kept).expect("the end");
        assert_eq!((from, lines.len()), (50, 100));
        assert_eq!(follow.take(kept), None);
        streams.hear("thoughts", [vec![StyledRun::plain("new")]]);
        let (from, lines) = follow
            .take(streams.get("thoughts").expect("heard"))
            .expect("the new");
        assert_eq!((from, texts(&lines)), (150, vec!["new".to_owned()]));
    }
}
