//! The Bestiary: the creature codex browsed in a window, the same answers
//! `.bestiary` gives (`hydra_session::bestiary`).
//!
//! *Ask* opens a question over the screen that takes what `.bestiary`
//! takes -- a name, `here`, `level 29`, `area graveyard`, `family Bear`,
//! `undead`, `search manti` -- and the answer is drawn under it as a linked
//! table, as the story draws one. A link that asks the bestiary again -- a
//! level, a family, a name -- is answered here, in the widget; a `[go2]` or
//! `[map]` goes to the character's command line as a click in the story
//! would. *Here* and *Undead* are a press each.

use hydra_session::bestiary;
use hydra_ui::RunLink;
use hydra_ui::theme::Token;

use super::{Bit, Row, Seen, State, bit, button, note, word};

/// Draw the widget: its presses, and the answer to what was last asked;
/// what was asked since it was drawn answered first.
pub(super) fn bestiary(seen: &Seen<'_>, state: &mut State) -> Vec<Row> {
    let colors = seen.colors;
    if let Some(words) = state.take_typed() {
        let game = seen.state();
        let answer = match bestiary::asked(&words) {
            Ok(asked) => {
                let uid = game.and_then(bestiary::room_uid);
                let profession =
                    game.and_then(|game| game.character.identity.profession.as_deref());
                bestiary::answered(asked, uid, profession)
            }
            Err(why) => hydra_session::Notice::line(hydra_session::NoticeKind::Warn, why),
        };
        state.answer = Some((words, answer));
        state.scroll = 0;
    }
    let accent = colors.text(Token::Accent);
    let mut rows = vec![vec![
        button("[Ask…]", accent, "ask:Ask the bestiary"),
        word(" ", colors.canvas()),
        button("[Here]", accent, "say:here"),
        word(" ", colors.canvas()),
        button("[Undead]", accent, "say:undead"),
    ]];
    let Some((asked, notice)) = &state.answer else {
        rows.push(note(
            "Ask the bestiary: a creature's name, here, level 29, undead.",
            colors,
        ));
        return rows;
    };
    rows.push(note(format!("bestiary {asked}"), colors));
    for line in crate::story::notice_lines(notice, colors) {
        rows.push(line.into_iter().map(answered).collect());
    }
    rows
}

/// A piece of the answer: a link that asks the bestiary again, a press of
/// the widget's own; any other as it is.
fn answered(piece: crate::text::Piece) -> Bit {
    let again = match (&piece.link, piece.own) {
        (Some(RunLink::Command { command }), true) => command
            .strip_prefix("bestiary")
            .map(|rest| rest.trim().to_owned()),
        _ => None,
    };
    match again {
        Some(rest) => Bit {
            piece: crate::text::Piece {
                link: None,
                own: false,
                ..piece
            },
            press: Some(format!("say:{rest}")),
        },
        None => bit(piece),
    }
}

#[cfg(test)]
mod tests {
    use hydra_ui::Story;
    use hydra_ui::widget::Widget;

    use crate::hits::Target;
    use crate::theme::Colors;
    use crate::widgets::tests::{seen_of, text_of};
    use crate::widgets::{PRESS, Scroll, States, draw};

    /// Asked for undead, the widget answers with the codex's list, its
    /// presses along the top.
    #[test]
    fn the_bestiary_answers_what_is_asked() {
        let story = Story::default();
        let colors = Colors::default();
        let snapshot = hydra_ui::fixture::snapshot();
        let seen = seen_of(&story, Some(&snapshot), &colors);
        let mut states = States::default();
        let area = ratatui::layout::Rect::new(0, 0, 60, 8);
        let mut buf = ratatui::buffer::Buffer::empty(area);
        let mut hits = crate::hits::Hits::default();
        draw(
            &Widget::Bestiary,
            &mut buf,
            area,
            (&seen, &mut hits),
            (Scroll::default(), states.of((0, 0))),
        );
        let text = text_of(&buf);
        assert_eq!(text[0], "[Ask…] [Here] [Undead]");
        assert!(text[1].starts_with("Ask the bestiary"), "{text:?}");
        assert_eq!(
            hits.at(9, 0),
            Some(&Target::Button(format!("{PRESS}say:here")))
        );
        *states.state((0, 0)).typed.lock().expect("held") = Some("undead".to_owned());
        let mut buf = ratatui::buffer::Buffer::empty(area);
        draw(
            &Widget::Bestiary,
            &mut buf,
            area,
            (&seen, &mut crate::hits::Hits::default()),
            (Scroll::default(), states.of((0, 0))),
        );
        let text = text_of(&buf);
        assert_eq!(text[1], "bestiary undead");
        assert!(text.len() > 2 && !text[2].is_empty(), "{text:?}");
        assert!(states.state((0, 0)).answer.is_some());
    }
}
