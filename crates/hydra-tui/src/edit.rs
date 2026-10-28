//! A line of text being typed: the command line, and every field of a form.
//!
//! The cursor moves by what a reader sees as one character (a grapheme), so
//! an accented letter or an emoji is stepped over whole; the line is drawn
//! scrolled so the cursor is always in sight.
//!
//! Ctrl+A chooses the whole line: what is typed or pasted then takes its
//! place, Backspace or Delete clears it, and a key that moves the cursor
//! lets it go. Home goes to the line's start.

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::wire::{Key, Mods};

/// A line of text, and where the cursor is in it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LineEdit {
    text: String,
    /// The cursor's byte offset: always at a grapheme's boundary.
    cursor: usize,
    /// The whole line is chosen (Ctrl+A).
    whole: bool,
}

/// What a key did to a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edited {
    /// It changed the text.
    Changed,
    /// It moved the cursor only.
    Moved,
    /// It is not an editing key.
    Not,
}

impl LineEdit {
    /// A line holding `text`, the cursor at its end.
    #[must_use]
    pub fn of(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            cursor: text.len(),
            whole: false,
        }
    }

    /// The text.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Whether nothing is typed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// The cursor's byte offset.
    #[must_use]
    pub const fn cursor(&self) -> usize {
        self.cursor
    }

    /// Whether the cursor is at the end.
    #[must_use]
    pub fn at_end(&self) -> bool {
        self.cursor == self.text.len()
    }

    /// The text made `text`, the cursor at its end.
    pub fn set(&mut self, text: &str) {
        text.clone_into(&mut self.text);
        self.cursor = self.text.len();
        self.whole = false;
    }

    /// The line, when the whole of it is chosen.
    #[must_use]
    pub fn chosen(&self) -> Option<&str> {
        self.whole.then_some(self.text.as_str())
    }

    /// The text taken, leaving the line empty.
    pub fn take(&mut self) -> String {
        self.cursor = 0;
        self.whole = false;
        std::mem::take(&mut self.text)
    }

    /// The text as a `String` to change in place, the cursor put at the end
    /// once `change` is done.
    pub fn change(&mut self, change: impl FnOnce(&mut String)) {
        change(&mut self.text);
        self.cursor = self.text.len();
        self.whole = false;
    }

    /// `text` typed at the cursor, or in place of the line when the whole
    /// of it is chosen; a line break typed as a space.
    pub fn insert(&mut self, text: &str) {
        if std::mem::take(&mut self.whole) {
            self.text.clear();
            self.cursor = 0;
        }
        let text: String = text
            .chars()
            .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
            .filter(|c| !c.is_control() || *c == '\t')
            .collect();
        self.text.insert_str(self.cursor, &text);
        self.cursor += text.len();
    }

    /// The grapheme boundary before the cursor.
    fn before(&self) -> usize {
        self.text[..self.cursor]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(at, _)| at)
    }

    /// The grapheme boundary after the cursor.
    fn after(&self) -> usize {
        self.text[self.cursor..]
            .graphemes(true)
            .next()
            .map_or(self.cursor, |g| self.cursor + g.len())
    }

    /// The start of the word before the cursor.
    fn word_before(&self) -> usize {
        let head = &self.text[..self.cursor];
        let trimmed = head.trim_end();
        trimmed
            .char_indices()
            .rev()
            .find(|(_, c)| c.is_whitespace())
            .map_or(0, |(at, c)| at + c.len_utf8())
    }

    /// The end of the word after the cursor.
    fn word_after(&self) -> usize {
        let tail = &self.text[self.cursor..];
        let skipped = tail.len() - tail.trim_start().len();
        let rest = &tail[skipped..];
        let word = rest.find(char::is_whitespace).unwrap_or(rest.len());
        self.cursor + skipped + word
    }

    /// `key` done to the line, if it is an editing key: typing, deleting,
    /// moving by a character, a word, or to either end; Ctrl+U and Ctrl+K
    /// cut to the start and the end; Ctrl+A chooses the whole line.
    pub fn key(&mut self, key: &Key) -> Edited {
        if key.name == "KeyA" && key.mods == Mods(Mods::CTRL) {
            self.whole = !self.text.is_empty();
            self.cursor = self.text.len();
            return Edited::Moved;
        }
        if self.whole && matches!(key.name.as_str(), "Backspace" | "Delete") {
            self.whole = false;
            self.text.clear();
            self.cursor = 0;
            return Edited::Changed;
        }
        // Anything but typing lets the whole line go; typing replaces it.
        if key.text.is_none() || key.mods.commands() {
            self.whole = false;
        }
        let word = key.mods.has(Mods::CTRL) || key.mods.has(Mods::ALT);
        match key.name.as_str() {
            "Backspace" => {
                let from = if word {
                    self.word_before()
                } else {
                    self.before()
                };
                if from == self.cursor {
                    return Edited::Moved;
                }
                self.text.replace_range(from..self.cursor, "");
                self.cursor = from;
                Edited::Changed
            }
            "Delete" => {
                let to = if word {
                    self.word_after()
                } else {
                    self.after()
                };
                if to == self.cursor {
                    return Edited::Moved;
                }
                self.text.replace_range(self.cursor..to, "");
                Edited::Changed
            }
            "ArrowLeft" => {
                self.cursor = if word {
                    self.word_before()
                } else {
                    self.before()
                };
                Edited::Moved
            }
            "ArrowRight" => {
                self.cursor = if word {
                    self.word_after()
                } else {
                    self.after()
                };
                Edited::Moved
            }
            "Home" => {
                self.cursor = 0;
                Edited::Moved
            }
            "End" => {
                self.cursor = self.text.len();
                Edited::Moved
            }
            "KeyE" if key.mods == Mods(Mods::CTRL) => {
                self.cursor = self.text.len();
                Edited::Moved
            }
            "KeyU" if key.mods == Mods(Mods::CTRL) => {
                self.text.replace_range(..self.cursor, "");
                self.cursor = 0;
                Edited::Changed
            }
            "KeyK" if key.mods == Mods(Mods::CTRL) => {
                self.text.truncate(self.cursor);
                Edited::Changed
            }
            "KeyW" if key.mods == Mods(Mods::CTRL) => {
                let from = self.word_before();
                self.text.replace_range(from..self.cursor, "");
                self.cursor = from;
                Edited::Changed
            }
            _ => match key.text {
                Some(c) if !key.mods.commands() => {
                    let mut typed = [0u8; 4];
                    self.insert(c.encode_utf8(&mut typed));
                    Edited::Changed
                }
                _ => Edited::Not,
            },
        }
    }

    /// The line as drawn `width` columns wide: the part in sight, and the
    /// cursor's column within it. The line scrolls so the cursor shows, a
    /// column kept for it past the end.
    #[must_use]
    pub fn shown(&self, width: usize) -> (String, usize) {
        let width = width.max(1);
        let before = self.text[..self.cursor].width();
        // Start far enough in that the cursor's column fits.
        let start_col = before.saturating_sub(width - 1);
        let mut shown = String::new();
        let mut col = 0;
        let mut used = 0;
        for grapheme in self.text.graphemes(true) {
            let w = grapheme.width();
            if col >= start_col {
                if used + w > width {
                    break;
                }
                shown.push_str(grapheme);
                used += w;
            }
            col += w;
        }
        (shown, before - start_col)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctrl(name: &str) -> Key {
        Key {
            name: name.to_owned(),
            text: None,
            mods: Mods(Mods::CTRL),
        }
    }

    /// Typing, stepping back over a whole character, deleting a word.
    #[test]
    fn typing_and_deleting() {
        let mut line = LineEdit::default();
        for c in "look at é".chars() {
            line.key(&Key::typing(c));
        }
        assert_eq!(line.text(), "look at é");
        assert_eq!(line.key(&Key::named("Backspace")), Edited::Changed);
        assert_eq!(line.text(), "look at ");
        assert_eq!(line.key(&ctrl("Backspace")), Edited::Changed);
        assert_eq!(line.text(), "look ");
        line.key(&Key::named("Home"));
        line.key(&Key::typing('x'));
        assert_eq!(line.text(), "xlook ");
        line.key(&ctrl("KeyK"));
        assert_eq!(line.text(), "x");
        assert_eq!(line.key(&ctrl("KeyQ")), Edited::Not, "not an editing key");
    }

    /// Moving by words.
    #[test]
    fn moving_by_words() {
        let mut line = LineEdit::of("get gem from sack");
        line.key(&ctrl("ArrowLeft"));
        assert_eq!(&line.text()[line.cursor()..], "sack");
        line.key(&ctrl("ArrowLeft"));
        assert_eq!(&line.text()[line.cursor()..], "from sack");
        line.key(&ctrl("ArrowRight"));
        assert_eq!(&line.text()[line.cursor()..], " sack");
    }

    /// A long line scrolls so the cursor shows.
    #[test]
    fn a_long_line_scrolls_to_the_cursor() {
        let line = LineEdit::of("abcdefghij");
        let (shown, at) = line.shown(5);
        assert_eq!((shown.as_str(), at), ("ghij", 4));
        let mut home = line.clone();
        home.key(&Key::named("Home"));
        assert_eq!(home.shown(5), ("abcde".to_owned(), 0));
    }

    /// Ctrl+A chooses the whole line: typing takes its place, Backspace
    /// clears it, an arrow lets it go; Home goes to the start.
    #[test]
    fn the_whole_line_is_chosen_and_replaced() {
        let mut line = LineEdit::of("look at kobold");
        assert_eq!(line.key(&ctrl("KeyA")), Edited::Moved);
        assert_eq!(line.chosen(), Some("look at kobold"));
        let mut typed = Key::named("KeyS");
        typed.text = Some('s');
        assert_eq!(line.key(&typed), Edited::Changed);
        assert_eq!((line.text(), line.chosen()), ("s", None));
        line.key(&ctrl("KeyA"));
        assert_eq!(line.key(&Key::named("Backspace")), Edited::Changed);
        assert_eq!(line.text(), "");
        let mut line = LineEdit::of("attack");
        line.key(&ctrl("KeyA"));
        line.key(&Key::named("ArrowLeft"));
        assert_eq!(line.chosen(), None, "let go");
        assert_eq!(line.text(), "attack");
        line.key(&Key::named("Home"));
        line.insert("x");
        assert_eq!(line.text(), "xattack");
        line.key(&ctrl("KeyA"));
        line.insert("pasted");
        assert_eq!(line.text(), "pasted");
    }
}
