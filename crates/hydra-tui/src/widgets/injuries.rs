//! The injuries: a small figure drawn in cells, each part of the body in
//! the colour of what it shows -- a wound over a scar, by its rank, a foot
//! as its leg -- and beside it, where there is room, each part that shows
//! anything named with what it shows (`left arm: wound`). Too small for the
//! figure, the names alone; with nothing to show, a line saying so.

use std::collections::BTreeMap;

use hydra_model::Injury;
use hydra_ui::injuries::{PARTS, Part, level_token, said, shown};
use hydra_ui::theme::Token;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

use super::{Drawn, Row, Seen, State, note, word};
use crate::hits::Hits;
use crate::theme::Colors;

/// The figure, a row of cells a line: each cell its glyph and the part it
/// is, by the part's id; a space is nothing.
const FIGURE: [&[(&str, &str)]; 9] = [
    &[("   ", ""), ("▄█▄", "head")],
    &[
        ("   ", ""),
        ("●", "leftEye"),
        ("█", "head"),
        ("●", "rightEye"),
    ],
    &[("    ", ""), ("▀", "neck")],
    &[
        ("  ", ""),
        ("▗", "leftArm"),
        ("███", "chest"),
        ("▖", "rightArm"),
    ],
    &[
        (" ", ""),
        ("▐", "leftArm"),
        (" ", ""),
        ("███", "chest"),
        (" ", ""),
        ("▌", "rightArm"),
    ],
    &[
        (" ", ""),
        ("●", "leftHand"),
        (" ", ""),
        ("▓▓▓", "abdomen"),
        (" ", ""),
        ("●", "rightHand"),
    ],
    &[("   ", ""), ("▌", "leftLeg"), (" ", ""), ("▐", "rightLeg")],
    &[("   ", ""), ("▌", "leftLeg"), (" ", ""), ("▐", "rightLeg")],
    &[
        ("B", "back"),
        ("  ", ""),
        ("▀", "leftLeg"),
        (" ", ""),
        ("▀", "rightLeg"),
        ("  ", ""),
        ("N", "nsys"),
    ],
];

/// The figure's width and height in cells.
const SIZE: (u16, u16) = (9, 9);

/// The part whose id is `id`, among the doll's.
fn part(id: &str) -> Option<&'static Part> {
    PARTS.iter().find(|part| part.id == id)
}

/// The colour of a part of `injuries`: its wound's or its scar's, by rank,
/// or the whole body's.
fn colour_of(injuries: &BTreeMap<String, Injury>, id: &str) -> Token {
    part(id)
        .and_then(|part| shown(injuries, part))
        .map_or(Token::Unhurt, |shows| level_token(shows.level()))
}

/// The parts that show anything, each named with what it shows, in its
/// colour.
fn named(injuries: &BTreeMap<String, Injury>, colors: &Colors) -> Vec<Row> {
    PARTS
        .iter()
        .filter_map(|part| {
            let shows = shown(injuries, part)?;
            Some(vec![word(
                format!("{}: {}", part.name, said(Some(shows))),
                colors.text(level_token(shows.level())),
            )])
        })
        .collect()
}

/// Draw the injuries of the character `seen` draws.
pub(super) fn draw(
    buf: &mut Buffer,
    area: Rect,
    (seen, hits): (&Seen<'_>, &mut Hits),
    state: &mut State,
) -> Drawn {
    let colors = seen.colors;
    let Some(injuries) = seen.state().map(|state| &state.character.injuries) else {
        return super::rows(
            buf,
            area,
            &[note("Injuries unknown", colors)],
            (seen, hits),
            state,
        );
    };
    let mut listed: Vec<Row> = seen.who.map(|who| note(who, colors)).into_iter().collect();
    let parts = named(injuries, colors);
    if parts.is_empty() {
        listed.push(vec![word("No injuries", colors.canvas())]);
    }
    listed.extend(parts);
    if area.width < SIZE.0 || area.height < SIZE.1 {
        return super::rows(buf, area, &listed, (seen, hits), state);
    }
    figure(
        buf,
        Rect::new(area.x, area.y, SIZE.0, SIZE.1),
        injuries,
        colors,
    );
    let beside = Rect::new(
        area.x + SIZE.0 + 1,
        area.y,
        area.width.saturating_sub(SIZE.0 + 1),
        area.height,
    );
    if beside.width < 8 {
        return Drawn::default();
    }
    super::rows(buf, beside, &listed, (seen, hits), state)
}

/// The figure in `area`, each part in its colour.
fn figure(buf: &mut Buffer, area: Rect, injuries: &BTreeMap<String, Injury>, colors: &Colors) {
    let ground = colors.color(Token::Canvas);
    for (row, cells) in FIGURE.iter().enumerate() {
        let y = area.y + u16::try_from(row).unwrap_or(0);
        let mut x = area.x;
        for (glyph, id) in *cells {
            let width = u16::try_from(glyph.chars().count()).unwrap_or(0);
            if !id.is_empty() {
                let style = Style::new()
                    .fg(colors.color(colour_of(injuries, id)))
                    .bg(ground);
                buf.set_stringn(x, y, glyph, usize::from(area.width), style);
            }
            x += width;
        }
    }
}

#[cfg(test)]
mod tests {
    use hydra_ui::Story;
    use hydra_ui::widget::Widget;

    use super::*;
    use crate::widgets::tests::{drawn, seen_of};

    /// Ashryn hurt: a wound to the left arm, a minor one to the right foot,
    /// counted as its leg, and a scar on the chest.
    fn hurt() -> hydra_session::Snapshot {
        let mut snapshot = hydra_ui::fixture::snapshot();
        snapshot.state.character.injuries = [
            ("leftArm", 2, 1),
            ("rightFoot", 1, 0),
            ("chest", 0, 3),
            ("head", 0, 0),
        ]
        .into_iter()
        .map(|(part, wound, scar)| (part.to_owned(), Injury { wound, scar }))
        .collect();
        snapshot
    }

    /// Each part is coloured by what it shows: the wound's rank over the
    /// scar, a foot as its leg, a whole part the body's colour.
    #[test]
    fn each_part_is_coloured_by_its_rank() {
        let snapshot = hurt();
        let injuries = &snapshot.state.character.injuries;
        assert_eq!(colour_of(injuries, "leftArm"), Token::Wound2);
        assert_eq!(colour_of(injuries, "rightLeg"), Token::Wound1);
        assert_eq!(colour_of(injuries, "chest"), Token::Scar3);
        assert_eq!(colour_of(injuries, "head"), Token::Unhurt);
    }

    /// The figure drawn with each hurt part named beside it; with nothing to
    /// show, a line saying so.
    #[test]
    fn the_figure_and_its_names_are_drawn() {
        let snapshot = hurt();
        let story = Story::default();
        let colors = Colors::default();
        let seen = seen_of(&story, Some(&snapshot), &colors);
        let area = Rect::new(0, 0, 40, 9);
        let mut buf = Buffer::empty(area);
        let mut states = super::super::States::default();
        super::super::draw(
            &Widget::Injuries,
            &mut buf,
            area,
            (&seen, &mut Hits::default()),
            (crate::text::Scroll::default(), states.of((0, 0))),
        );
        let text = crate::widgets::tests::text_of(&buf);
        assert!(text[0].starts_with("   ▄█▄"), "{text:?}");
        assert!(text[0].ends_with("chest: severe scar"), "{text:?}");
        assert!(
            text.iter().any(|row| row.ends_with("left arm: wound")),
            "{text:?}"
        );
        assert!(
            text.iter()
                .any(|row| row.ends_with("right leg: minor wound")),
            "{text:?}"
        );
        // The chest's cells, a severe scar.
        assert_eq!(buf[(4, 3)].fg, colors.color(Token::Scar3));
        assert_eq!(buf[(1, 4)].fg, colors.color(Token::Wound2), "the left arm");
        let whole = hydra_ui::fixture::snapshot();
        let seen = seen_of(&story, Some(&whole), &colors);
        let (text, _) = drawn(&Widget::Injuries, &seen, (12, 2));
        assert_eq!(text[0], "No injuries");
    }
}
