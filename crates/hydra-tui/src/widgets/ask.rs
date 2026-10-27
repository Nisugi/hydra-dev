//! A widget's own question, asked over the screen: a line to type, Enter
//! to give it to the widget, Escape to leave it. What the bestiary is asked,
//! what the game state is narrowed to.

use hydra_ui::theme::Token;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::Typed;
use crate::Context;
use crate::edit::LineEdit;
use crate::hits::Hits;
use crate::overlay::{Next, Overlay, say};
use crate::theme::Colors;
use crate::wire::Key;

/// A question a widget asks, and where the answer goes.
#[derive(Debug)]
pub(super) struct Question {
    /// What it asks.
    asks: String,
    /// What is typed.
    typed: LineEdit,
    /// Where the answer goes.
    answer: Answer,
}

/// Where a question's answer goes.
enum Answer {
    /// Put for the widget to take as it is next drawn.
    Widget(Typed),
    /// Given to this, once, as the answer is given.
    Then(Option<Box<dyn FnOnce(String) + Send>>),
}

impl std::fmt::Debug for Answer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Widget(_) => "Widget",
            Self::Then(_) => "Then",
        })
    }
}

impl Question {
    /// `asks`, the answer put in `answer`.
    pub(super) fn new(asks: &str, answer: Typed) -> Self {
        Self {
            asks: asks.to_owned(),
            typed: LineEdit::default(),
            answer: Answer::Widget(answer),
        }
    }

    /// `asks`, the answer given to `then`.
    pub(super) fn then(asks: &str, then: impl FnOnce(String) + Send + 'static) -> Self {
        Self {
            asks: asks.to_owned(),
            typed: LineEdit::default(),
            answer: Answer::Then(Some(Box::new(then))),
        }
    }
}

impl Overlay for Question {
    fn title(&self) -> String {
        self.asks.clone()
    }

    fn key(&mut self, key: &Key, _context: &Context) -> Next {
        match key.name.as_str() {
            "Escape" => Next::Close,
            "Enter" => {
                let words = self.typed.text().trim().to_owned();
                match &mut self.answer {
                    Answer::Widget(answer) => {
                        *answer
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(words);
                    }
                    Answer::Then(then) => {
                        if let Some(then) = then.take() {
                            then(words);
                        }
                    }
                }
                Next::Close
            }
            _ => {
                self.typed.key(key);
                Next::Stay
            }
        }
    }

    fn paste(&mut self, text: &str, _context: &Context) -> Next {
        self.typed.insert(text);
        Next::Stay
    }

    fn size(&self) -> (u16, u16) {
        (60, 20)
    }

    fn draw(
        &mut self,
        buf: &mut Buffer,
        area: Rect,
        (_, colors, _): (&Context, &Colors, &mut Hits),
    ) -> Option<(u16, u16)> {
        say(
            buf,
            area,
            0,
            "Type, then Enter; Escape leaves it.",
            colors,
            Token::Muted,
        );
        if area.height < 3 {
            return None;
        }
        let row = area.y + 2;
        let ground = colors.color(Token::Inset);
        let field = Rect::new(area.x, row, area.width, 1);
        buf.set_style(field, colors.text(Token::Text).bg(ground));
        let (shown, at) = self.typed.shown(usize::from(area.width));
        buf.set_stringn(
            area.x,
            row,
            shown,
            usize::from(area.width),
            colors.text(Token::Text).bg(ground),
        );
        Some((area.x + u16::try_from(at).unwrap_or(0), row))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Enter gives what was typed to the widget; Escape gives nothing.
    #[test]
    fn enter_answers_and_escape_leaves_it() {
        let runtime = tokio::runtime::Runtime::new().expect("a runtime");
        let context = Context {
            sessions: hydra_board::Sessions::default(),
            runtime: runtime.handle().clone(),
            data: std::env::temp_dir(),
        };
        let answer = Typed::default();
        let mut question = Question::new("Ask the bestiary", std::sync::Arc::clone(&answer));
        for c in "here".chars() {
            question.key(&Key::typing(c), &context);
        }
        assert!(matches!(
            question.key(&Key::named("Enter"), &context),
            Next::Close
        ));
        assert_eq!(answer.lock().expect("held").as_deref(), Some("here"));
        let left = Typed::default();
        let mut question = Question::new("Find", std::sync::Arc::clone(&left));
        question.key(&Key::typing('x'), &context);
        assert!(matches!(
            question.key(&Key::named("Escape"), &context),
            Next::Close
        ));
        assert!(left.lock().expect("held").is_none());
    }
}
