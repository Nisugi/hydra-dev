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
//! so, and each Tab after the next, round again at the end. A word after a
//! command that takes one of a known few (a window's name, say) is
//! completed so too, and with no line sent before to suggest, the ghost is
//! the first such word. With neither to do, Tab is the next-target key as
//! it was.

use crate::History;

/// The rest of the newest line of `history` that begins with `typed` and
/// says more: the ghost. None for nothing typed, or no such line.
#[must_use]
pub fn ghost(typed: &str, history: &History) -> Option<String> {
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
/// words, the words that may follow some of them, and the round of Tabs
/// under way.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Completing {
    /// The command symbol, once the session has one.
    pub symbol: Option<char>,
    /// The commands' first words.
    pub words: Vec<String>,
    /// The words that may follow a command: each the command's first word,
    /// which word after it (from 0), and the words it may be.
    pub arguments: Vec<(String, usize, Vec<String>)>,
    round: Option<Round>,
}

impl Completing {
    /// Tab pressed with `input` typed: the input finished, when there is a
    /// way to: a command's word, or the ghost from `history`. Whether it
    /// was, so the key does nothing else.
    pub fn tab(&mut self, input: &mut String, history: &History) -> bool {
        match self.again(input) {
            Some(true) => return true,
            Some(false) => {}
            None => {
                if let Some(candidates) = self.candidates(input) {
                    input.clone_from(&candidates[0]);
                    self.round = Some(Round {
                        candidates,
                        at: 0,
                        made: input.clone(),
                    });
                    return true;
                }
            }
        }
        self.round = None;
        if let Some(rest) = ghost(input, history) {
            input.push_str(&rest);
            return true;
        }
        false
    }

    /// The rest of `typed` to suggest: the newest line of `history` that
    /// begins so, else the first command or word after one that does.
    #[must_use]
    pub fn ghost(&self, typed: &str, history: &History) -> Option<String> {
        ghost(typed, history).or_else(|| {
            if typed.ends_with(char::is_whitespace) {
                return None;
            }
            let first = self.candidates(typed)?.into_iter().next()?;
            first
                .get(typed.len()..)
                .filter(|rest| !rest.is_empty())
                .map(str::to_owned)
        })
    }

    /// The next of the round of Tabs `input` was left by: whether there is
    /// another; none when typing since started afresh.
    fn again(&mut self, input: &mut String) -> Option<bool> {
        let round = self.round.as_mut().filter(|round| round.made == *input)?;
        let next = (round.at + 1) % round.candidates.len();
        // The one there is: Tab has nothing more to do here.
        if round.candidates[next] == *input {
            return Some(false);
        }
        round.at = next;
        input.clone_from(&round.candidates[round.at]);
        round.made.clone_from(input);
        Some(true)
    }

    /// What `input` may be finished to, whole: the symbol and one word, a
    /// command's; or a command and the words after it, the last a word
    /// that may follow it there. None when there is none.
    fn candidates(&self, input: &str) -> Option<Vec<String>> {
        let symbol = self.symbol?;
        let word = input.trim_start().strip_prefix(symbol)?;
        let starts = |known: &str, part: &str| {
            known
                .to_ascii_lowercase()
                .starts_with(&part.to_ascii_lowercase())
        };
        let candidates: Vec<String> = match word.split_once(char::is_whitespace) {
            None if word.is_empty() => return None,
            None => self
                .words
                .iter()
                .filter(|known| starts(known, word))
                .map(|known| format!("{symbol}{known}"))
                .collect(),
            Some((command, after)) => {
                let typed: Vec<&str> = after.split_whitespace().collect();
                let open = after.is_empty() || after.ends_with(char::is_whitespace);
                let (at, part) = if open {
                    (typed.len(), "")
                } else {
                    (typed.len() - 1, typed[typed.len() - 1])
                };
                let (_, _, choices) = self.arguments.iter().find(|(known, place, _)| {
                    known.eq_ignore_ascii_case(command) && *place == at
                })?;
                let head = &input[..input.len() - part.len()];
                choices
                    .iter()
                    .filter(|choice| starts(choice, part))
                    .map(|choice| format!("{head}{choice}"))
                    .collect()
            }
        };
        (!candidates.is_empty()).then_some(candidates)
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
            arguments: Vec::new(),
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

    /// A word after a command is finished from those it may be, each Tab
    /// the next; the ghost suggests the first when no line sent does.
    #[test]
    fn a_word_after_a_command_is_finished_and_suggested() {
        let mut completing = Completing {
            symbol: Some('.'),
            words: vec!["editwindow".to_owned(), "border".to_owned()],
            arguments: vec![
                (
                    "editwindow".to_owned(),
                    0,
                    vec![
                        "room".to_owned(),
                        "roundtime".to_owned(),
                        "story".to_owned(),
                    ],
                ),
                (
                    "border".to_owned(),
                    1,
                    vec!["rounded".to_owned(), "double".to_owned()],
                ),
            ],
            round: None,
        };
        let sent = history(&["look"]);
        assert_eq!(completing.ghost(".edit", &sent).as_deref(), Some("window"));
        assert_eq!(
            completing.ghost(".editwindow ro", &sent).as_deref(),
            Some("om")
        );
        assert_eq!(completing.ghost(".editwindow ", &sent), None);
        let mut input = ".editwindow Ro".to_owned();
        assert!(completing.tab(&mut input, &sent));
        assert_eq!(input, ".editwindow room");
        assert!(completing.tab(&mut input, &sent));
        assert_eq!(input, ".editwindow roundtime");
        input = ".border room d".to_owned();
        assert!(completing.tab(&mut input, &sent));
        assert_eq!(input, ".border room double");
        input = ".border ro".to_owned();
        assert!(!completing.tab(&mut input, &sent), "no words known there");
    }
}
