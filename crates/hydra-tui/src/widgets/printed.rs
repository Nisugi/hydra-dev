//! Everything the model holds for a character, as it prints itself: the
//! Game state widget, for troubleshooting, and the Field widget, one value
//! of it on a line of its own.
//!
//! The print is `GameState`'s `Debug`, read as a tree
//! (`hydra_ui::printed`), so no field is left off and a field added to the
//! model shows with no change here. The Game state widget shows it closed
//! below its top, each branch opened and shut by its `▸`; *Find* narrows
//! it to the lines holding some words, each with where it is; *Copy* takes
//! the whole print for a report.
//!
//! A print is taken at most twice a second for each character, and every
//! widget drawing that character's shares it.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use hydra_ui::printed::{Line, found, step, top, tree, value};
use hydra_ui::theme::Token;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::{Row, Seen, State, button, line, note, word};
use crate::text::Piece;

/// How often a print is taken again: often enough to watch, rarely enough
/// to cost nothing.
const EVERY: Duration = Duration::from_millis(500);

/// The most lines *Find* lists.
const FOUND: usize = 500;

/// The prints kept, by character.
pub(super) type Prints = HashMap<String, (Instant, Arc<Vec<Line>>)>;

/// The print of the character `seen` draws, kept in `prints` and taken
/// again once it is [`EVERY`] old; `None` before the game has said
/// anything.
pub(super) fn print(seen: &Seen<'_>, prints: &mut Prints) -> Option<Arc<Vec<Line>>> {
    let state = seen.state()?;
    let key = seen.key().unwrap_or_default();
    let now = Instant::now();
    if let Some((at, kept)) = prints.get(&key)
        && now.saturating_duration_since(*at) < EVERY
    {
        return Some(Arc::clone(kept));
    }
    let printed = Arc::new(tree(&format!("{state:#?}")));
    prints.insert(key, (now, Arc::clone(&printed)));
    Some(printed)
}

/// The Game state widget's rows: Find, Copy, and the tree or what was
/// found.
pub(super) fn game_state(
    seen: &Seen<'_>,
    state: &mut State,
    print: Option<Arc<Vec<Line>>>,
) -> Vec<Row> {
    let colors = seen.colors;
    if let Some(words) = state.take_typed() {
        state.filter = words;
        state.scroll = 0;
    }
    let mut rows: Vec<Row> = seen.who.map(|who| note(who, colors)).into_iter().collect();
    let Some(print) = print else {
        rows.push(note("Nothing seen yet.", colors));
        return rows;
    };
    let accent = colors.text(Token::Accent);
    let mut head = vec![button("[Find…]", accent, "ask:Find in the game state")];
    if !state.filter.is_empty() {
        head.push(word(" ", colors.canvas()));
        head.push(button("[All]", accent, "say:"));
    }
    if let Some((seat, _)) = seen.seated {
        head.push(word(" ", colors.canvas()));
        head.push(button("[Copy]", accent, format!("copy:{}", seat.id)));
    }
    if !state.filter.is_empty() {
        head.push(word(format!("  {}", state.filter), colors.muted()));
    }
    rows.push(head);
    let lines = top(&print);
    let needle = state.filter.trim().to_lowercase();
    if needle.is_empty() {
        branches(lines, (&mut Vec::new(), &state.open), (seen, &mut rows));
        return rows;
    }
    let found = found(lines, &needle, FOUND);
    if found.is_empty() {
        rows.push(note("Nothing matches.", colors));
    }
    for (path, said) in found {
        rows.push(vec![
            word(path.join(" › "), colors.muted()),
            word(format!(" = {said}"), colors.canvas()),
        ]);
    }
    rows
}

/// `lines` as rows, each branch shut until opened: `path` the steps down to
/// them, `open` the branches opened, by their paths.
fn branches(
    lines: &[Line],
    (path, open): (&mut Vec<String>, &std::collections::BTreeSet<String>),
    (seen, rows): (&Seen<'_>, &mut Vec<Row>),
) {
    let colors = seen.colors;
    let indent = "  ".repeat(path.len());
    for (at, line) in lines.iter().enumerate() {
        match line {
            Line::Leaf(text) => rows.push(vec![word(format!("{indent}  {text}"), colors.canvas())]),
            Line::Branch(label, inside) => {
                path.push(step(label, at));
                let key = path.join("\u{1f}");
                let opened = open.contains(&key);
                rows.push(vec![
                    word(indent.clone(), colors.canvas()),
                    button(
                        format!("{} {label}", if opened { "▾" } else { "▸" }),
                        colors.text(Token::Accent),
                        format!("toggle:{key}"),
                    ),
                ]);
                if opened {
                    branches(inside, (path, open), (seen, rows));
                }
                path.pop();
            }
        }
    }
}

/// The Field widget: the value at `path` alone, as plainly as the print
/// allows.
pub(super) fn field(
    buf: &mut Buffer,
    area: Rect,
    seen: &Seen<'_>,
    (path, print): (&[String], Option<Arc<Vec<Line>>>),
) {
    let said = match print {
        Some(print) => value(top(&print), path).unwrap_or_else(|| "not found".to_owned()),
        None => "—".to_owned(),
    };
    line(
        buf,
        area,
        &[Piece::new(seen.named(&said), seen.colors.canvas())],
    );
}

#[cfg(test)]
mod tests {
    use hydra_ui::Story;
    use hydra_ui::widget::Widget;

    use super::*;
    use crate::theme::Colors;
    use crate::widgets::tests::{drawn, seen_of};

    /// The game state's top is drawn shut, a branch a button; a field is
    /// found by its path.
    #[test]
    fn the_game_state_prints_shut_and_a_field_is_found() {
        let story = Story::default();
        let colors = Colors::default();
        let snapshot = hydra_ui::fixture::snapshot();
        let seen = seen_of(&story, Some(&snapshot), &colors);
        let (text, _) = drawn(&Widget::GameState, &seen, (60, 6));
        assert_eq!(text[0], "[Find…]");
        assert!(
            text[1..].iter().all(|row| !row.starts_with("    ")),
            "shut: {text:?}"
        );
        let mut prints = Prints::new();
        let print = print(&seen, &mut prints).expect("printed");
        let path: Vec<String> = ["room", "title"].map(str::to_owned).to_vec();
        assert_eq!(
            value(top(&print), &path).as_deref(),
            Some("Rawknuckle's, Watering Hole")
        );
        let (text, _) = drawn(&Widget::Field(path), &seen, (40, 1));
        assert_eq!(text[0], "Rawknuckle's, Watering Hole");
        assert_eq!(prints.len(), 1, "one print a character");
    }

    /// Narrowed, the lines holding the words are listed with where they
    /// are.
    #[test]
    fn find_narrows_to_where_the_words_are() {
        let story = Story::default();
        let colors = Colors::default();
        let snapshot = hydra_ui::fixture::snapshot();
        let seen = seen_of(&story, Some(&snapshot), &colors);
        let mut state = State::default();
        *state.typed.lock().expect("held") = Some("watering".to_owned());
        let mut prints = Prints::new();
        let print = print(&seen, &mut prints);
        let rows = game_state(&seen, &mut state, print);
        let text: Vec<String> = rows
            .iter()
            .map(|row| row.iter().map(|bit| bit.piece.text.as_str()).collect())
            .collect();
        assert!(text[0].ends_with("watering"), "{text:?}");
        assert!(
            text.iter().any(|row| row.contains("room › title")),
            "{text:?}"
        );
    }
}
