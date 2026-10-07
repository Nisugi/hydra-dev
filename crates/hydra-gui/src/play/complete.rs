//! Finishing what is typed: a **ghost** and **Tab**.
//!
//! The ghost is the rest of the newest line sent that begins with what is
//! typed, drawn after it in the weak colour: a suggestion, never sent
//! unless taken. Typing on redraws it from the new text; a letter that
//! matches shortens it, one that does not takes it away. Enter sends only
//! what was typed.
//!
//! Tab takes the ghost. Before that, with Hydra's symbol and one word
//! typed, Tab completes the word to a command's: the first that begins
//! so, and each Tab after the next, round again at the end. With neither
//! to do, Tab is the next-target key as it was.

use hydra_ui::History;

/// The rest of the newest line of `history` that begins with `typed` and
/// says more: the ghost. None for nothing typed, or no such line.
pub(crate) fn ghost(typed: &str, history: &History) -> Option<String> {
    if typed.is_empty() {
        return None;
    }
    history
        .lines()
        .iter()
        .rev()
        .find_map(|line| line.strip_prefix(typed))
        .filter(|rest| !rest.is_empty())
        .map(str::to_owned)
}

/// A round of Tabs through the commands that begin with a word typed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Round {
    /// The commands that begin with what was typed, as the symbol and
    /// each word.
    candidates: Vec<String>,
    /// The one the input holds now.
    at: usize,
    /// The input as the last Tab left it: typing since starts afresh.
    made: String,
}

/// What finishes the input: the character's symbol, its commands' first
/// words, and the round of Tabs under way.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Completing {
    /// The command symbol, once the session has one.
    pub(crate) symbol: Option<char>,
    /// The commands' first words.
    pub(crate) words: Vec<String>,
    round: Option<Round>,
}

impl Completing {
    /// Tab pressed with `input` typed: the input finished, when there is a
    /// way to: a command's word, or the ghost from `history`. Whether it
    /// was, so the key does nothing else.
    pub(crate) fn tab(&mut self, input: &mut String, history: &History) -> bool {
        if self.command(input) {
            return true;
        }
        self.round = None;
        if let Some(rest) = ghost(input, history) {
            input.push_str(&rest);
            return true;
        }
        false
    }

    /// `input` as the symbol and one word, completed to a command, each
    /// Tab the next: whether it was.
    fn command(&mut self, input: &mut String) -> bool {
        let Some(symbol) = self.symbol else {
            return false;
        };
        if let Some(round) = &mut self.round
            && round.made == *input
        {
            let next = (round.at + 1) % round.candidates.len();
            // The one command there is: Tab has nothing more to do here.
            if round.candidates[next] == *input {
                return false;
            }
            round.at = next;
            input.clone_from(&round.candidates[round.at]);
            round.made.clone_from(input);
            return true;
        }
        let Some(word) = input.trim_start().strip_prefix(symbol) else {
            return false;
        };
        if word.is_empty() || word.contains(char::is_whitespace) {
            return false;
        }
        let lower = word.to_ascii_lowercase();
        let candidates: Vec<String> = self
            .words
            .iter()
            .filter(|known| known.to_ascii_lowercase().starts_with(&lower))
            .map(|known| format!("{symbol}{known}"))
            .collect();
        if candidates.is_empty() {
            return false;
        }
        input.clone_from(&candidates[0]);
        self.round = Some(Round {
            candidates,
            at: 0,
            made: input.clone(),
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn history(lines: &[&str]) -> History {
        History::of(lines.iter().map(|line| (*line).to_owned()))
    }

    /// The ghost is the newest line's rest: the same line says nothing
    /// more, and nothing typed suggests nothing.
    #[test]
    fn the_ghost_is_the_rest_of_the_newest_line_that_begins_so() {
        let sent = history(&["attack kobold", "stance defensive", "attack rat"]);
        assert_eq!(ghost("att", &sent).as_deref(), Some("ack rat"));
        assert_eq!(ghost("attack k", &sent).as_deref(), Some("obold"));
        assert_eq!(ghost("attack rat", &sent), None, "nothing more to say");
        assert_eq!(ghost("", &sent), None);
        assert_eq!(ghost("x", &sent), None);
    }

    /// Tab finishes a command's word, the next Tab the next command, and
    /// round again; a word with no command takes the ghost instead; and
    /// with neither, Tab is left to its key.
    #[test]
    fn tab_rounds_the_commands_then_takes_the_ghost() {
        let mut completing = Completing {
            symbol: Some('.'),
            words: ["help", "highlight", "history", "theme"]
                .map(str::to_owned)
                .to_vec(),
            round: None,
        };
        let sent = history(&[".history tail 5", "look"]);
        let mut input = ".h".to_owned();
        assert!(completing.tab(&mut input, &sent));
        assert_eq!(input, ".help");
        assert!(completing.tab(&mut input, &sent));
        assert_eq!(input, ".highlight");
        assert!(completing.tab(&mut input, &sent));
        assert_eq!(input, ".history");
        assert!(completing.tab(&mut input, &sent));
        assert_eq!(input, ".help", "round again");
        // Typing on starts afresh: the one command so, then its ghost.
        input = ".hist".to_owned();
        assert!(completing.tab(&mut input, &sent));
        assert_eq!(input, ".history");
        assert!(completing.tab(&mut input, &sent));
        assert_eq!(input, ".history tail 5", "the ghost, as .history stays");
        input = "lo".to_owned();
        assert!(completing.tab(&mut input, &sent));
        assert_eq!(input, "look");
        assert!(!completing.tab(&mut input, &sent), "nothing to finish");
        input = String::new();
        assert!(!completing.tab(&mut input, &sent), "nothing typed");
        input = ".zz".to_owned();
        assert!(!completing.tab(&mut input, &sent), "no such command");
    }
}
