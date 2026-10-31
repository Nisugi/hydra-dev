//! A character's story as a terminal shows it: each line the game sent, a
//! line typed after its prompt, Hydra's answers, in the colours the windows
//! give them; which lines are drawn decided as the windows decide
//! (`hydra_ui::lines`): a prompt again with nothing between left out, a
//! stream's line left to its own window when one is open.

use hydra_session::Notice;
use hydra_session::notice::Body;
use hydra_ui::lines::{Lines, Prompts, hydras_command, notice_runs, notice_token};
use hydra_ui::theme::{Token, hex};
use hydra_ui::{RunLink, Shown, Story, StyledRun};

use crate::text::{Line, Piece};
use crate::theme::Colors;

/// `runs` as a line of pieces.
#[must_use]
pub fn runs_line(runs: &[StyledRun], colors: &Colors) -> Line {
    runs.iter()
        .map(|run| Piece::linked(run.text.clone(), colors.run(run), run.link.clone()))
        .collect()
}

/// `notice` as lines, each in its kind's colour; a linked table's links
/// kept, Hydra's own commands marked as such.
#[must_use]
pub fn notice_lines(notice: &Notice, colors: &Colors) -> Vec<Line> {
    let token = notice_token(notice.kind);
    let style = colors.text(token);
    match &notice.body {
        Body::Lines(lines) | Body::Mono(lines) | Body::Help { lines, .. } => lines
            .iter()
            .map(|line| vec![Piece::new(line.clone(), style)])
            .collect(),
        Body::Linked { spans, .. } => {
            let color = hex(colors.palette().get(token));
            spans
                .iter()
                .map(|line| {
                    notice_runs(line, &color)
                        .iter()
                        .map(|run| {
                            let mut piece =
                                Piece::linked(run.text.clone(), colors.run(run), run.link.clone());
                            piece.own = matches!(
                                &run.link,
                                Some(RunLink::Command { command }) if hydras_command(line, command)
                            );
                            piece
                        })
                        .collect()
                })
                .collect()
        }
    }
}

/// The story's lines drawn as `options` say, each numbered as the story
/// numbers it, oldest first: the streams `open` shown by windows of their
/// own, and Hydra's messages by one of its own when `hydra`.
#[must_use]
pub fn lines(
    story: &Story,
    colors: &Colors,
    (open, hydra): (&[String], bool),
    options: Lines,
) -> Vec<(u64, Line)> {
    let mut drawn: Vec<(u64, Line)> = Vec::with_capacity(story.lines.len());
    let mut prompts = Prompts::default();
    for (at, (stamp, shown)) in story.lines.iter().enumerate() {
        if !prompts.shows(shown, (open, hydra), options) {
            continue;
        }
        let number = story.dropped + at as u64;
        match shown {
            Shown::Game(runs) | Shown::From(_, runs) => {
                drawn.push((
                    number,
                    runs_line(&options.stamped_runs(*stamp, runs), colors),
                ));
            }
            Shown::Typed { prompt, line } => {
                let typed = options.stamped(*stamp, line);
                drawn.push((
                    number,
                    vec![
                        Piece::new(prompt.clone(), colors.muted()),
                        Piece::new(typed, colors.text(Token::Command)),
                    ],
                ));
            }
            Shown::Prompt(prompt) => {
                drawn.push((number, vec![Piece::new(prompt.clone(), colors.muted())]));
            }
            Shown::Gap => drawn.push((
                number,
                vec![Piece::new(
                    "… lines were lost here …",
                    colors.text(Token::Warning),
                )],
            )),
            Shown::Hydra(text) => drawn.push((
                number,
                vec![Piece::new(
                    options.stamped(*stamp, text),
                    colors.text(Token::Hydra),
                )],
            )),
            // A picture a script placed: the terminal draws none; a line
            // the story leaves out is drawn nowhere.
            Shown::Picture(_) | Shown::Left(_) => {}
            Shown::Said(notice) => {
                for line in notice_lines(notice, colors) {
                    drawn.push((number, line));
                }
            }
        }
    }
    drawn
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::plain;

    fn texts(story: &Story, open: &[String]) -> Vec<String> {
        lines(story, &Colors::default(), (open, false), Lines::default())
            .iter()
            .map(|(_, line)| plain(line))
            .collect()
    }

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
        assert_eq!(texts(&story, &[]), ["[Town Square]", ">", ">look"]);
    }

    /// A stream's line is left to its own window when one is open.
    #[test]
    fn a_streams_line_goes_to_its_open_window() {
        let mut story = Story::default();
        story.push(Shown::From(
            "thoughts".to_owned(),
            vec![StyledRun::plain("You hear the faint thoughts")],
        ));
        assert_eq!(texts(&story, &[]).len(), 1);
        assert!(texts(&story, &["thoughts".to_owned()]).is_empty());
    }
}
