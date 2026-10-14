//! What was typed, for up and down.
//!
//! The file it is kept in is the window's (`hydra-gui`'s
//! `play/history.rs`). Walking back keeps
//! the line being typed, and walking forward past the newest line gives it
//! back.

/// Lines kept unless chosen.
pub const MAX_HISTORY: usize = 100;

/// A character's settings file's `history` section (the General page):
/// how short and how long a line may be and still be kept, and how many
/// lines are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Kept {
    /// The fewest characters a line has to have to be kept; a shorter one
    /// is sent and forgotten, so `n` and `l` do not fill the history.
    /// [`Kept::MIN_LENGTH`] when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_length: Option<u16>,
    /// The most characters a line may have to be kept; a longer one is
    /// sent and forgotten. Unset or 0, a line of any length is kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_length: Option<u16>,
    /// How many lines are kept, the newest; [`MAX_HISTORY`] when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines: Option<u16>,
}

impl Kept {
    /// The section's name in the settings file.
    pub const SECTION: &str = "history";

    /// The fewest characters kept unless chosen.
    pub const MIN_LENGTH: u16 = 3;

    /// The most a line's longest kept can be chosen as.
    pub const LONGEST: u16 = 2000;

    /// The fewest lines a history can be chosen to keep.
    pub const FEWEST_LINES: u16 = 10;

    /// The most lines a history can be chosen to keep, and the most read
    /// from its file.
    pub const MOST_LINES: u16 = 1000;

    /// The fewest characters a line has to have to be kept.
    #[must_use]
    pub fn min_length(&self) -> usize {
        usize::from(self.min_length.unwrap_or(Self::MIN_LENGTH))
    }

    /// The most characters a line may have to be kept; `None`, any length.
    #[must_use]
    pub fn max_length(&self) -> Option<usize> {
        self.max_length.filter(|most| *most > 0).map(usize::from)
    }

    /// How many lines are kept.
    #[must_use]
    pub fn lines(&self) -> usize {
        self.lines.map_or(MAX_HISTORY, usize::from)
    }
}

/// What was typed, oldest first, and where up and down have reached.
#[derive(Clone, Debug, Default)]
pub struct History {
    lines: Vec<String>,
    /// The fewest characters a line has to have to be kept; 0 keeps all.
    min_length: usize,
    /// The most characters a line may have to be kept; `None`, any.
    max_length: Option<usize>,
    /// How many lines are kept; `None`, [`MAX_HISTORY`].
    most: Option<usize>,
    /// Where up and down have reached: `None` at the line being typed.
    back: Option<usize>,
    /// The line being typed when up was first pressed, given back by down.
    draft: String,
}

impl History {
    /// A history of `lines`, oldest first, as kept: the newest
    /// [`Kept::MOST_LINES`] of them, blank ones left out, so as many as a
    /// character chooses to keep are there; [`History::set_kept`] keeps
    /// the newest it chose.
    #[must_use]
    pub fn of(lines: impl IntoIterator<Item = String>) -> Self {
        let mut lines: Vec<String> = lines
            .into_iter()
            .filter(|line| !line.trim().is_empty())
            .collect();
        lines.drain(..lines.len().saturating_sub(usize::from(Kept::MOST_LINES)));
        Self {
            lines,
            ..Self::default()
        }
    }

    /// What was sent, oldest first.
    #[must_use]
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    /// Keep lines as `kept` says, from now: only those of its fewest
    /// characters or more and its most or fewer, and no more lines than it
    /// keeps, the oldest let go at once.
    pub fn set_kept(&mut self, kept: &Kept) {
        self.min_length = kept.min_length();
        self.max_length = kept.max_length();
        self.most = Some(kept.lines());
        self.trim();
    }

    /// The oldest lines past how many are kept, let go; up and down keep
    /// to the line they had reached, while it is kept.
    fn trim(&mut self) {
        let over = self
            .lines
            .len()
            .saturating_sub(self.most.unwrap_or(MAX_HISTORY));
        if over > 0 {
            self.lines.drain(..over);
            self.back = self.back.and_then(|at| at.checked_sub(over));
        }
    }

    /// What is typed in `input`, sent: taken from it and kept, unless it is
    /// the newest line again, or shorter or longer than the history keeps.
    /// `None` for an empty line.
    pub fn enter(&mut self, input: &mut String) -> Option<String> {
        let line = std::mem::take(input);
        self.back = None;
        self.draft.clear();
        if line.trim().is_empty() {
            return None;
        }
        let length = line.trim().chars().count();
        if length < self.min_length || self.max_length.is_some_and(|most| length > most) {
            return Some(line);
        }
        if self.lines.last() != Some(&line) {
            self.lines.push(line.clone());
            self.trim();
        }
        Some(line)
    }

    /// The line sent `back` lines ago, 1 being the newest: what the
    /// repeating keys send.
    #[must_use]
    pub fn ago(&self, back: usize) -> Option<String> {
        self.lines
            .len()
            .checked_sub(back)
            .and_then(|at| self.lines.get(at).cloned())
    }

    /// Up and down start again from the line typed, which is kept as it is.
    pub fn reset(&mut self) {
        self.back = None;
        self.draft.clear();
    }

    /// One step back (`up`) or forward from `input`, which becomes the line
    /// reached. The first step back keeps what was typed, and the step
    /// forward past the newest line gives it back.
    pub fn walk(&mut self, up: bool, input: &mut String) {
        let last = self.lines.len().checked_sub(1);
        let reached = match (self.back, up) {
            (None, true) => last,
            (Some(at), true) => Some(at.saturating_sub(1)),
            (Some(at), false) if Some(at) < last => Some(at + 1),
            (_, false) => None,
        };
        if self.back.is_none() && reached.is_some() {
            self.draft = std::mem::take(input);
        }
        *input = match reached {
            Some(at) => self.lines.get(at).cloned().unwrap_or_default(),
            None if self.back.is_some() => std::mem::take(&mut self.draft),
            None => std::mem::take(input),
        };
        self.back = reached;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent(history: &mut History, line: &str) {
        let mut input = line.to_owned();
        history.enter(&mut input);
    }

    #[test]
    fn the_repeating_keys_reach_back_by_count() {
        let mut history = History::default();
        sent(&mut history, "look");
        sent(&mut history, "north");
        assert_eq!(history.ago(1).as_deref(), Some("north"));
        assert_eq!(history.ago(2).as_deref(), Some("look"));
        assert_eq!(history.ago(3), None);
        assert_eq!(history.ago(0), None, "nothing is sent zero lines ago");
    }

    #[test]
    fn up_walks_back_and_down_gives_the_draft_back() {
        let mut history = History::default();
        sent(&mut history, "look");
        sent(&mut history, "north");
        let mut input = "half typ".to_owned();
        history.walk(true, &mut input);
        assert_eq!(input, "north");
        history.walk(true, &mut input);
        assert_eq!(input, "look");
        history.walk(true, &mut input);
        assert_eq!(input, "look", "the oldest stays");
        history.walk(false, &mut input);
        assert_eq!(input, "north");
        history.walk(false, &mut input);
        assert_eq!(input, "half typ", "past the newest, the draft");
        history.walk(false, &mut input);
        assert_eq!(input, "half typ");
    }

    #[test]
    fn an_empty_line_is_not_sent_and_a_repeat_is_kept_once() {
        let mut history = History::default();
        let mut input = "   ".to_owned();
        assert_eq!(history.enter(&mut input), None);
        sent(&mut history, "look");
        sent(&mut history, "look");
        let mut input = String::new();
        history.walk(true, &mut input);
        history.walk(true, &mut input);
        assert_eq!(input, "look");
        history.walk(false, &mut input);
        assert_eq!(input, "", "one look, then the empty draft");
    }

    /// A line shorter than the fewest characters kept is sent but not kept.
    #[test]
    fn a_short_line_is_sent_and_forgotten() {
        let mut history = History::default();
        history.set_kept(&Kept::default());
        let mut input = "n".to_owned();
        assert_eq!(history.enter(&mut input).as_deref(), Some("n"));
        assert!(input.is_empty());
        assert!(history.lines().is_empty());
        sent(&mut history, "look");
        assert_eq!(history.lines(), ["look"]);
    }

    #[test]
    fn it_keeps_the_newest_lines() {
        let mut history = History::default();
        for n in 0..=MAX_HISTORY {
            sent(&mut history, &n.to_string());
        }
        let mut input = String::new();
        for _ in 0..=MAX_HISTORY {
            history.walk(true, &mut input);
        }
        assert_eq!(input, "1", "the first was dropped");
    }

    /// A line longer than the most characters kept is sent but not kept;
    /// 0 keeps a line of any length.
    #[test]
    fn a_long_line_is_sent_and_forgotten() {
        let mut history = History::default();
        let long = "say ".to_owned() + &"a".repeat(40);
        history.set_kept(&Kept {
            max_length: Some(20),
            ..Kept::default()
        });
        let mut input = long.clone();
        assert_eq!(history.enter(&mut input), Some(long.clone()));
        assert!(history.lines().is_empty());
        sent(&mut history, "look");
        assert_eq!(history.lines(), ["look"]);
        history.set_kept(&Kept {
            max_length: Some(0),
            ..Kept::default()
        });
        sent(&mut history, &long);
        assert_eq!(history.lines(), ["look".to_owned(), long]);
    }

    /// As many lines are kept as chosen, the newest; fewer chosen lets the
    /// oldest go at once. Read from a file, as many as could be chosen are
    /// there to keep.
    #[test]
    fn as_many_lines_are_kept_as_chosen() {
        let fifteen = |history: &mut History| {
            for n in 100..115 {
                sent(history, &n.to_string());
            }
        };
        let mut history = History::default();
        history.set_kept(&Kept {
            lines: Some(10),
            ..Kept::default()
        });
        fifteen(&mut history);
        assert_eq!(history.lines().len(), 10);
        assert_eq!(history.lines()[0], "105");
        let mut history = History::default();
        fifteen(&mut history);
        history.set_kept(&Kept {
            lines: Some(12),
            ..Kept::default()
        });
        assert_eq!(history.lines().len(), 12, "the oldest let go");
        let read = History::of((0..1500).map(|n| format!("line {n}")));
        assert_eq!(read.lines().len(), usize::from(Kept::MOST_LINES));
    }

    #[test]
    fn down_with_nothing_walked_leaves_the_input() {
        let mut history = History::default();
        sent(&mut history, "look");
        let mut input = "typing".to_owned();
        history.walk(false, &mut input);
        assert_eq!(input, "typing");
    }
}
