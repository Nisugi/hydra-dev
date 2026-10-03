//! What the player's Lich shows: its standard output, parsed as a frontend
//! would parse it, each frame marked with whose line it came from.
//!
//! Blueprint: Cena's `cena-session/src/script/lich/text.rs`, less its
//! matching of a quiet command's report, which Hydra has no quiet commands
//! for.
//!
//! Lich prefixes each line it forwards from the game with `\x1f` for a
//! frontend that asks (lich-5 `lib/games.rb`, `prefix_origin_sentinel`):
//! for Hydra, `--sentinel`, the author's pull request of 2026-10-03. Its own
//! lines -- a script's `respond`, its `[script]>command` echoes -- are left
//! unmarked. A Lich without that flag marks nothing, and which line is whose
//! is [`Mark::Unsure`]: the story then guesses, by the game's own lines.

use hydra_protocol::{Frame, Parser};

/// The mark Lich puts before each line it forwards from the game.
const SENTINEL: u8 = 0x1f;

/// Whose line a frame of Lich's output came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// The game's, as Lich passed it on: after its hooks, so perhaps
    /// changed.
    Game,
    /// Lich's own: a script's words, Lich's messages.
    Lich,
    /// Lich marks nothing, so it could be either.
    Unsure,
}

/// Lich's output, read as it comes.
#[derive(Debug)]
pub(crate) struct LichText {
    parser: Parser,
    /// The next byte starts a line.
    at_start: bool,
    /// The line under way's mark.
    mark: Mark,
    /// Lich has marked a line: an unmarked one is its own.
    marks: bool,
}

impl Default for LichText {
    fn default() -> Self {
        Self {
            parser: Parser::new(),
            at_start: true,
            mark: Mark::Unsure,
            marks: false,
        }
    }
}

impl LichText {
    /// The frames in `chunk`, the next of what Lich wrote, each with its
    /// line's mark.
    pub(crate) fn read(&mut self, chunk: &[u8]) -> Vec<(Frame, Mark)> {
        let mut frames = Vec::new();
        let mut from = 0;
        for (at, &byte) in chunk.iter().enumerate() {
            if self.at_start {
                self.at_start = false;
                if byte == SENTINEL {
                    self.marks = true;
                    self.mark = Mark::Game;
                    from = at + 1;
                } else {
                    self.mark = if self.marks { Mark::Lich } else { Mark::Unsure };
                }
            }
            if byte == b'\n' {
                self.feed(&chunk[from..=at], &mut frames);
                from = at + 1;
                self.at_start = true;
            }
        }
        if from < chunk.len() {
            self.feed(&chunk[from..], &mut frames);
        }
        frames
    }

    fn feed(&mut self, bytes: &[u8], frames: &mut Vec<(Frame, Mark)>) {
        let mark = self.mark;
        frames.extend(
            self.parser
                .push_bytes(bytes)
                .into_iter()
                .map(|frame| (frame, mark)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &mut LichText, chunk: &[u8]) -> Vec<(String, Mark)> {
        text.read(chunk)
            .into_iter()
            .filter_map(|(frame, mark)| match frame {
                Frame::Text(text) => Some((text.content.clone(), mark)),
                Frame::Prompt { text, .. } => Some((format!("prompt {text}"), mark)),
                _ => None,
            })
            .filter(|(text, _)| !text.trim().is_empty())
            .collect()
    }

    /// Before Lich has marked a line, nothing is sure; once it has, an
    /// unmarked line is its own. The mark itself is never read as text.
    #[test]
    fn a_marked_line_is_the_games_and_an_unmarked_one_lichs() {
        let mut text = LichText::default();
        assert_eq!(
            read(&mut text, b"--- Lich: started\r\n"),
            [("--- Lich: started".to_owned(), Mark::Unsure)]
        );
        assert_eq!(
            read(
                &mut text,
                b"\x1fThe room.\r\n[go2]>north\r\n\x1f<prompt time=\"1\">&gt;</prompt>\r\n"
            ),
            [
                ("The room.".to_owned(), Mark::Game),
                ("[go2]>north".to_owned(), Mark::Lich),
                ("prompt >".to_owned(), Mark::Game),
            ]
        );
    }

    /// A line split across two writes keeps the mark it began with.
    #[test]
    fn a_line_across_two_chunks_keeps_its_mark() {
        let mut text = LichText::default();
        let mut seen = read(&mut text, b"\x1fA kobold ");
        seen.extend(read(&mut text, b"growls.\r\nHello from Lich.\r\n"));
        assert_eq!(
            seen.iter().map(|(_, mark)| *mark).collect::<Vec<_>>(),
            [Mark::Game, Mark::Lich],
            "{seen:?}"
        );
        assert!(seen[0].0.contains("growls"), "{seen:?}");
    }
}
