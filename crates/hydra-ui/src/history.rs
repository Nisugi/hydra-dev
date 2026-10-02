//! What was typed, for up and down.
//!
//! Blueprint: Cena's `cena-gui/src/play/history.rs`, less the file it kept
//! per character. Walking back keeps the line being typed, and walking
//! forward past the newest line gives it back.

/// Lines kept.
pub const MAX_HISTORY: usize = 100;

/// What was typed, oldest first, and where up and down have reached.
#[derive(Clone, Debug, Default)]
pub struct History {
    lines: Vec<String>,
    /// Where up and down have reached: `None` at the line being typed.
    back: Option<usize>,
    /// The line being typed when up was first pressed, given back by down.
    draft: String,
}

impl History {
    /// What is typed in `input`, sent: taken from it and kept, unless it is
    /// the newest line again. `None` for an empty line.
    pub fn enter(&mut self, input: &mut String) -> Option<String> {
        let line = std::mem::take(input);
        self.back = None;
        self.draft.clear();
        if line.trim().is_empty() {
            return None;
        }
        if self.lines.last() != Some(&line) {
            self.lines.push(line.clone());
            if self.lines.len() > MAX_HISTORY {
                self.lines.remove(0);
            }
        }
        Some(line)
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
