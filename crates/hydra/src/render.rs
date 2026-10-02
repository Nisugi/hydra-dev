//! Frames to plain terminal text: what the dumb client shows.
//!
//! The main window's text is printed as-is. A few story streams that a player
//! reads alongside it (thoughts, deaths, arrivals...) are printed with a
//! `[stream]` prefix. Everything else (inventory, spells, dialogs, panels) is
//! for windows the terminal doesn't have, and is skipped.

use hydra_protocol::Frame;

/// Streams shown in the terminal, prefixed with their name.
const STORY_STREAMS: &[&str] = &[
    "thoughts", "death", "logons", "ambients", "speech", "whispers", "talk", "familiar", "group",
];

/// Turns frames into terminal text, remembering where the cursor is.
#[derive(Default)]
pub struct Renderer {
    /// Something has been printed on the current line.
    mid_line: bool,
    /// The last thing printed was a prompt, still on its own line.
    after_prompt: bool,
}

impl Renderer {
    /// The text `frame` adds to the terminal; empty when it adds nothing.
    pub fn frame(&mut self, frame: &Frame) -> String {
        match frame {
            Frame::Text(t) => {
                let label = if t.stream.is_empty() {
                    None
                } else if STORY_STREAMS.contains(&t.stream.as_str()) {
                    Some(t.stream.as_str())
                } else {
                    return String::new();
                };
                let mut out = String::new();
                if self.after_prompt {
                    out.push('\n');
                    self.after_prompt = false;
                }
                if !self.mid_line
                    && let Some(label) = label
                {
                    out.push('[');
                    out.push_str(label);
                    out.push_str("] ");
                }
                out.push_str(&t.content);
                self.mid_line = !t.content.is_empty() || self.mid_line;
                if t.ends_line {
                    out.push('\n');
                    self.mid_line = false;
                }
                out
            }
            Frame::Prompt { text, .. } => {
                let mut out = String::new();
                if self.mid_line || self.after_prompt {
                    out.push('\n');
                }
                out.push_str(text);
                self.mid_line = false;
                self.after_prompt = true;
                out
            }
            _ => String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Renderer;
    use hydra_protocol::Parser;

    fn render(wire: &str) -> String {
        let mut parser = Parser::new();
        let mut renderer = Renderer::default();
        parser
            .push_bytes(wire.as_bytes())
            .iter()
            .map(|f| renderer.frame(f))
            .collect()
    }

    #[test]
    fn main_text_is_shown_and_tags_are_not() {
        let out = render(
            "You see a <a exist=\"1\" noun=\"dog\">dog</a>.\n<prompt time=\"1\">&gt;</prompt>\n",
        );
        assert_eq!(out, "You see a dog.\n>");
    }

    #[test]
    fn story_streams_are_labelled_and_panels_skipped() {
        let out = render(
            "<pushStream id=\"thoughts\"/>You hear the faint thoughts of Bob.\n<popStream/>\
             <pushStream id=\"inv\"/>a backpack\n<popStream/>\
             Back in the main window.\n",
        );
        assert_eq!(
            out,
            "[thoughts] You hear the faint thoughts of Bob.\nBack in the main window.\n"
        );
    }

    #[test]
    fn text_after_a_prompt_starts_a_new_line() {
        let out = render("<prompt time=\"1\">&gt;</prompt>\nA goblin arrives.\n");
        assert_eq!(out, ">\nA goblin arrives.\n");
    }
}
