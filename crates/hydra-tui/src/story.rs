//! A character's story as a terminal shows it: each line the game sent, a
//! line typed after its prompt, Hydra's answers, in the colours the windows
//! give them; a prompt again with nothing between left out.

use hydra_session::{Notice, NoticeKind};
use hydra_ui::theme::Token;
use hydra_ui::{Shown, Story, StyledRun};

use crate::text::{Line, Piece};
use crate::theme::Colors;

/// The token a notice of `kind` is said in.
#[must_use]
pub const fn notice_token(kind: NoticeKind) -> Token {
    match kind {
        NoticeKind::Error => Token::Wrong,
        NoticeKind::Warn => Token::Warning,
        NoticeKind::Info => Token::Hydra,
        NoticeKind::Debug => Token::Muted,
    }
}

/// `runs` as a line of pieces.
#[must_use]
pub fn runs_line(runs: &[StyledRun], colors: &Colors) -> Line {
    runs.iter()
        .map(|run| Piece {
            text: run.text.clone(),
            style: colors.run(run),
            link: run.link.clone(),
        })
        .collect()
}

/// `notice` as lines, each in its kind's colour.
#[must_use]
pub fn notice_lines(notice: &Notice, colors: &Colors) -> Vec<Line> {
    let style = colors.text(notice_token(notice.kind));
    notice
        .lines()
        .iter()
        .map(|line| vec![Piece::new(line.clone(), style)])
        .collect()
}

/// The story's lines, each numbered as the story numbers it, oldest first.
/// A prompt that only repeats the one before, nothing between, is left out.
#[must_use]
pub fn lines(story: &Story, colors: &Colors) -> Vec<(u64, Line)> {
    let mut drawn: Vec<(u64, Line)> = Vec::with_capacity(story.lines.len());
    let mut last_prompt = false;
    for (at, (_, shown)) in story.lines.iter().enumerate() {
        let number = story.dropped + at as u64;
        let mut push = |line: Line| drawn.push((number, line));
        match shown {
            Shown::Game(runs) | Shown::From(_, runs) => {
                push(runs_line(runs, colors));
                last_prompt = false;
            }
            Shown::Typed { prompt, line } => {
                push(vec![
                    Piece::new(prompt.clone(), colors.muted()),
                    Piece::new(line.clone(), colors.text(Token::Command)),
                ]);
                last_prompt = false;
            }
            Shown::Prompt(prompt) => {
                if !last_prompt {
                    push(vec![Piece::new(prompt.clone(), colors.muted())]);
                }
                last_prompt = true;
            }
            Shown::Gap => {
                push(vec![Piece::new(
                    "… lines were lost here …",
                    colors.text(Token::Warning),
                )]);
                last_prompt = false;
            }
            Shown::Hydra(text) => {
                push(vec![Piece::new(text.clone(), colors.text(Token::Hydra))]);
                last_prompt = false;
            }
            Shown::Said(notice) => {
                for line in notice_lines(notice, colors) {
                    drawn.push((number, line));
                }
                last_prompt = false;
            }
        }
    }
    drawn
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::plain;

    /// A prompt again with nothing between is shown once; a typed line
    /// follows its prompt.
    #[test]
    fn a_prompt_again_is_shown_once() {
        let mut story = Story::default();
        story.push(Shown::Game(vec![StyledRun::plain("[Town Square]")]));
        story.push(Shown::Prompt(">".to_owned()));
        story.push(Shown::Prompt(">".to_owned()));
        story.push(Shown::Typed {
            prompt: ">".to_owned(),
            line: "look".to_owned(),
        });
        let lines = lines(&story, &Colors::default());
        let texts: Vec<String> = lines.iter().map(|(_, line)| plain(line)).collect();
        assert_eq!(texts, ["[Town Square]", ">", ">look"]);
    }
}
