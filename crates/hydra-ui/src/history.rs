//! What was typed, for up and down.
//!
//! The file it is kept in is the window's (`hydra-gui`'s
//! `play/history.rs`). Walking back keeps
//! the line being typed, and walking forward past the newest line gives it
//! back.

/// Lines kept.
pub const MAX_HISTORY: usize = 100;

/// A character's settings file's `history` section (the General page):
/// how short a line may be and still be kept.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Kept {
    /// The fewest characters a line has to have to be kept; a shorter one
    /// is sent and forgotten, so `n` and `l` do not fill the history.
    /// [`Kept::MIN_LENGTH`] when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_length: Option<u16>,
}

impl Kept {
    /// The section's name in the settings file.
    pub const SECTION: &str = "history";

    /// The fewest characters kept unless chosen.
    pub const MIN_LENGTH: u16 = 3;

    /// The fewest characters a line has to have to be kept.
    #[must_use]
    pub fn min_length(&self) -> usize {
        usize::from(self.min_length.unwrap_or(Self::MIN_LENGTH))
    }
}

/// What was typed, oldest first, and where up and down have reached.
#[derive(Clone, Debug, Default)]
pub struct History {
    lines: Vec<String>,
    /// The fewest characters a line has to have to be kept; 0 keeps all.
    min_length: usize,
    /// Where up and down have reached: `None` at the line being typed.
    back: Option<usize>,
    /// The line being typed when up was first pressed, given back by down.
    draft: String,
}

impl History {
    /// A history of `lines`, oldest first, as kept: the newest
    /// [`MAX_HISTORY`] of them, blank ones left out.
    #[must_use]
    pub fn of(lines: impl IntoIterator<Item = String>) -> Self {
        let mut lines: Vec<String> = lines
            .into_iter()
            .filter(|line| !line.trim().is_empty())
            .collect();
        lines.drain(..lines.len().saturating_sub(MAX_HISTORY));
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

    /// Keep only lines of `min_length` characters or more, from now.
    pub fn set_min_length(&mut self, min_length: usize) {
        self.min_length = min_length;
    }

    /// What is typed in `input`, sent: taken from it and kept, unless it is
    /// the newest line again or shorter than the fewest characters kept.
    /// `None` for an empty line.
    pub fn enter(&mut self, input: &mut String) -> Option<String> {
        let line = std::mem::take(input);
        self.back = None;
        self.draft.clear();
        if line.trim().is_empty() {
            return None;
        }
        if line.trim().chars().count() < self.min_length {
            return Some(line);
        }
        if self.lines.last() != Some(&line) {
            self.lines.push(line.clone());
            if self.lines.len() > MAX_HISTORY {
                self.lines.remove(0);
            }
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
        history.set_min_length(Kept::default().min_length());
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

    #[test]
    fn down_with_nothing_walked_leaves_the_input() {
        let mut history = History::default();
        sent(&mut history, "look");
        let mut input = "typing".to_owned();
        history.walk(false, &mut input);
        assert_eq!(input, "typing");
    }
}
