//! Lines the player types **for Hydra, not for the game**: a command symbol
//! marks a line as a command, and such a line is never sent to the game.
//!
//! # The symbol decides, not the word
//!
//! A line that begins with the symbol is Hydra's, **whether or not anything
//! knows the word**. `.go22 bank` is a mistyped `.go2`, and sending it to the
//! game says `.go22 bank` in the room. So an unrecognised command is answered
//! with "I do not know that", and the game never hears it.
//!
//! The symbol is **`.`** by default: `;` is Lich's, and stays Lich's.
//! It is the character's to change, on the settings menu's *General* page
//! ([`Settings`]), and a running character takes a new one at once.
//!
//! Lich's own symbol sits beside it, a setting of its own that defaults to
//! `;`: a line it marks is the player's Lich's, and neither Hydra's nor the
//! game's (`crate::lich`). It must be the one the player's Lich itself
//! answers to.
//!
//! # This crate knows nothing about commands
//!
//! It holds the symbol, splits the line, and asks whoever registered, with
//! who sent the line. What `.history` *means* is the binary's.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::Origin;

/// Hydra's command symbol until a character's settings say otherwise.
pub const DEFAULT_SYMBOL: char = '.';

/// The player's Lich's command symbol until a character's settings say
/// otherwise: Lich's own default `$lich_char`.
pub const DEFAULT_LICH_SYMBOL: char = ';';

/// The command line's section of a character's settings
/// ([`crate::settings_store`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Settings {
    /// The symbol as the file spells it: one mark, or `None` for
    /// [`DEFAULT_SYMBOL`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
    /// The player's Lich's symbol as the file spells it, or `None` for
    /// [`DEFAULT_LICH_SYMBOL`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lich_symbol: Option<String>,
}

/// The name of [`Settings`]' section.
pub const SECTION: &str = "commands";

impl Settings {
    /// The symbol chosen: [`DEFAULT_SYMBOL`] unless the file names one mark
    /// that [`usable`] allows.
    #[must_use]
    pub fn symbol(&self) -> char {
        one_mark(self.symbol.as_deref()).unwrap_or(DEFAULT_SYMBOL)
    }

    /// The Lich symbol chosen: [`DEFAULT_LICH_SYMBOL`] unless the file names
    /// one mark that [`usable`] allows, and that is not Hydra's.
    #[must_use]
    pub fn lich_symbol(&self) -> char {
        one_mark(self.lich_symbol.as_deref())
            .filter(|mark| *mark != self.symbol())
            .unwrap_or(DEFAULT_LICH_SYMBOL)
    }
}

/// `said`, when it is one mark [`usable`] allows.
fn one_mark(said: Option<&str>) -> Option<char> {
    let mut marks = said?.chars();
    marks
        .next()
        .filter(|_| marks.next().is_none())
        .filter(|mark| usable(*mark))
}

/// Whether `mark` can be the command symbol: a mark, not a letter, a digit or
/// a space, which begin lines the game is meant to hear.
#[must_use]
pub fn usable(mark: char) -> bool {
    mark.is_ascii_punctuation()
}

/// What a runner did with a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Claimed {
    /// It was run, or answered. The game never sees it.
    Done,
    /// Nothing knows this one. **Still not the game's**: the session says so.
    Unknown,
}

/// Whoever runs the player's commands, registered by the binary: called with
/// the line **less its symbol**, and who sent it.
pub type Runner = Arc<dyn Fn(&str, Origin) -> Claimed + Send + Sync>;

/// The symbol and who runs what it marks, shared by a handle and all its
/// clones, filled once the binary has registered and let go when the
/// session ends.
pub(crate) type Slot = Arc<crate::command::Installed<Desk>>;

/// What a session does with typed lines.
#[derive(Clone)]
pub struct Desk {
    /// A `char` as its `u32`, so it can change after the desk is installed:
    /// the character's own symbol is known only once the login says who it is.
    symbol: Arc<AtomicU32>,
    /// The player's Lich's symbol, kept as [`Self::symbol`] is.
    lich: Arc<AtomicU32>,
    runner: Runner,
    /// The words the runner knows, each a command's first word, for a
    /// front end to complete what is typed after the symbol.
    words: Arc<Vec<String>>,
}

impl std::fmt::Debug for Desk {
    /// By hand: a [`Runner`] is a closure and has no `Debug`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Desk")
            .field("symbol", &self.symbol())
            .field("lich", &self.lich_symbol())
            .finish_non_exhaustive()
    }
}

impl Desk {
    /// `symbol` is what marks a command; `None` is [`DEFAULT_SYMBOL`].
    #[must_use]
    pub fn new(symbol: Option<char>, runner: Runner) -> Desk {
        Desk {
            symbol: Arc::new(AtomicU32::new(u32::from(symbol.unwrap_or(DEFAULT_SYMBOL)))),
            lich: Arc::new(AtomicU32::new(u32::from(DEFAULT_LICH_SYMBOL))),
            runner,
            words: Arc::new(Vec::new()),
        }
    }

    /// This desk, knowing `words` as the commands' first words, which a
    /// front end completes.
    #[must_use]
    pub fn with_words(mut self, words: Vec<String>) -> Desk {
        self.words = Arc::new(words);
        self
    }

    /// The commands' first words, for completing what is typed after the
    /// symbol; empty until the binary gives them.
    #[must_use]
    pub fn words(&self) -> &[String] {
        &self.words
    }

    /// The symbol that marks a line as the player's Lich's.
    #[must_use]
    pub fn lich_symbol(&self) -> char {
        char::from_u32(self.lich.load(Ordering::Relaxed)).unwrap_or(DEFAULT_LICH_SYMBOL)
    }

    /// Mark the player's Lich's lines with `symbol` from now on.
    pub fn set_lich_symbol(&self, symbol: char) {
        self.lich.store(u32::from(symbol), Ordering::Relaxed);
    }

    /// The symbol this session marks commands with.
    #[must_use]
    pub fn symbol(&self) -> char {
        char::from_u32(self.symbol.load(Ordering::Relaxed)).unwrap_or(DEFAULT_SYMBOL)
    }

    /// Mark commands with `symbol` from now on.
    pub fn set_symbol(&self, symbol: char) {
        self.symbol.store(u32::from(symbol), Ordering::Relaxed);
    }

    /// Whether `line` is marked as Hydra's: its symbol after any leading
    /// whitespace.
    #[must_use]
    pub fn marks(&self, line: &str) -> bool {
        line.trim_start().starts_with(self.symbol())
    }

    /// What to do with a line `origin` sent as if typed. `None`: it is the
    /// game's. **Leading whitespace is allowed before the symbol** and
    /// nothing else is: `  .history` is a command, `say .history` is speech.
    #[must_use]
    pub fn claim(&self, line: &str, origin: Origin) -> Option<Claimed> {
        let rest = line.trim_start().strip_prefix(self.symbol())?;
        // The symbol alone is not a command, and is not the game's either.
        if rest.trim().is_empty() {
            return Some(Claimed::Unknown);
        }
        Some((self.runner)(rest, origin))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// A desk that remembers what it was given and knows only `history`.
    fn desk(symbol: Option<char>) -> (Desk, Arc<Mutex<Vec<String>>>) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&seen);
        let runner: Runner = Arc::new(move |line: &str, _: Origin| {
            kept.lock().map(|mut seen| seen.push(line.to_owned())).ok();
            if line.split_whitespace().next() == Some("history") {
                Claimed::Done
            } else {
                Claimed::Unknown
            }
        });
        (Desk::new(symbol, runner), seen)
    }

    fn seen(seen: &Arc<Mutex<Vec<String>>>) -> Vec<String> {
        seen.lock().map(|seen| seen.clone()).unwrap_or_default()
    }

    /// A mistyped command, `.historyy tail`, must never reach the game.
    #[test]
    fn a_line_with_the_symbol_is_hydras_known_or_not() {
        let (desk, lines) = desk(None);
        assert_eq!(
            desk.claim(".history tail", Origin::Player),
            Some(Claimed::Done)
        );
        assert_eq!(
            desk.claim(".historyy tail", Origin::Player),
            Some(Claimed::Unknown)
        );
        assert_eq!(desk.claim(".", Origin::Player), Some(Claimed::Unknown));
        assert_eq!(desk.claim(".   ", Origin::Player), Some(Claimed::Unknown));
        assert_eq!(seen(&lines), ["history tail", "historyy tail"]);
    }

    #[test]
    fn a_line_without_it_is_the_games_and_is_not_even_looked_at() {
        let (desk, lines) = desk(None);
        for line in ["north", "say .history", "", "  ", "history", ";go2 bank"] {
            assert_eq!(desk.claim(line, Origin::Player), None, "{line:?}");
        }
        assert!(seen(&lines).is_empty());
    }

    /// Leading space is a typo, not speech.
    #[test]
    fn the_symbol_may_be_led_up_to_by_whitespace() {
        let (desk, _) = desk(None);
        assert_eq!(
            desk.claim("  .history", Origin::Player),
            Some(Claimed::Done)
        );
        assert_eq!(
            desk.claim("\t.history", Origin::Player),
            Some(Claimed::Done)
        );
    }

    #[test]
    fn a_settings_symbol_is_one_mark_or_the_default() {
        let said = |symbol: &str| {
            Settings {
                symbol: Some(symbol.to_owned()),
                ..Settings::default()
            }
            .symbol()
        };
        assert_eq!(Settings::default().symbol(), DEFAULT_SYMBOL);
        assert_eq!(said("/"), '/');
        for refused in ["", "//", "a", "7", " "] {
            assert_eq!(said(refused), DEFAULT_SYMBOL, "{refused:?}");
        }
    }

    /// Lich's is `;` unless chosen, and never Hydra's: a file that gives
    /// both one mark keeps Hydra's, and Lich's falls back.
    #[test]
    fn the_lich_symbol_is_one_mark_and_not_hydras() {
        let said = |hydra: Option<&str>, lich: &str| {
            Settings {
                symbol: hydra.map(str::to_owned),
                lich_symbol: Some(lich.to_owned()),
            }
            .lich_symbol()
        };
        assert_eq!(Settings::default().lich_symbol(), DEFAULT_LICH_SYMBOL);
        assert_eq!(said(None, ","), ',');
        assert_eq!(said(None, "."), DEFAULT_LICH_SYMBOL, "Hydra's");
        assert_eq!(said(Some("/"), "."), '.');
        assert_eq!(said(None, "a"), DEFAULT_LICH_SYMBOL);
    }

    #[test]
    fn the_symbol_is_the_players_to_choose() {
        let (desk, _) = desk(Some('/'));
        assert_eq!(desk.claim("/history", Origin::Player), Some(Claimed::Done));
        assert_eq!(desk.claim(".history", Origin::Player), None);
        desk.set_symbol('.');
        assert_eq!(desk.claim(".history", Origin::Player), Some(Claimed::Done));
    }
}
