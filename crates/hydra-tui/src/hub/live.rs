//! The Live tab: a card for each character playing, as many to a row as
//! fit, the one chosen framed heavier; the chat under them, unless it is
//! hidden.

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use hydra_board::card::Custom;
use hydra_board::{Glance, Merged, Seat};
use hydra_session::State;
use hydra_ui::theme::Token;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::{Asked, enter, frame, letter, moved, nickname, quit, tiles};
use crate::card::{self, Kept};
use crate::hits::{Hits, Target};
use crate::overlay::say;
use crate::theme::Colors;
use crate::wire::Key;

/// The tab's keys, as the line under the tabs says them.
pub(super) const HINT: &str = "arrows or h j k l: choose · Enter: its screen · o: its own terminal · q: quit it · c: chat · Tab or 1-4: tabs";

/// The fewest rows the hub needs for the chat to show under the cards.
const CHAT_NEEDS: u16 = 12;

/// The characters the tab shows: those not closed, in the order seated.
pub(super) fn seats(glance: &Glance) -> Vec<&Arc<Seat>> {
    glance
        .seats
        .iter()
        .filter(|seat| seat.lifecycle() != State::Closed)
        .collect()
}

/// `key` pressed on the tab, the card chosen `chosen` of a grid `per_row`
/// to a row.
pub(super) fn key(
    key: &Key,
    (chosen, per_row): (&mut usize, usize),
    glance: &Glance,
    chat_hidden: &mut bool,
) -> Option<Asked> {
    if letter(key) == Some('c') {
        *chat_hidden = !*chat_hidden;
        return None;
    }
    let seats = seats(glance);
    if moved(key, chosen, (seats.len(), per_row)) {
        return None;
    }
    let seat = seats.get(*chosen)?;
    if enter(key) || letter(key) == Some('w') {
        return Some(Asked::Show(seat.id));
    }
    match letter(key) {
        Some('q') => Some(quit(&seat.name, seat.id)),
        Some('o') => Some(Asked::Terminal(seat.id)),
        _ => None,
    }
}

/// Draw the tab in `area`, the chat under the cards when `chat` is given:
/// how many cards went to a row.
pub(super) fn draw(
    buf: &mut Buffer,
    area: Rect,
    (glance, design, chat, data, perf): (&Glance, &Custom, Option<&Merged>, &Path, bool),
    chosen: &mut usize,
    (colors, hits, kept, now): (&Colors, &mut Hits, &mut Kept, Instant),
) -> usize {
    let mut cards = area;
    if let Some(merged) = chat
        && area.height >= CHAT_NEEDS
    {
        let tall = (area.height / 3).max(5);
        cards.height = area.height - tall;
        let below = Rect::new(area.x, area.y + cards.height, area.width, tall);
        super::chat::draw(buf, below, glance, merged, (colors, hits));
    }
    let seats = seats(glance);
    if seats.is_empty() {
        say(
            buf,
            Rect::new(cards.x + 1, cards.y, cards.width.saturating_sub(1), 1),
            0,
            "No character is playing. 2 shows the roster's to start; 4 a new login.",
            colors,
            Token::Muted,
        );
        return 1;
    }
    *chosen = (*chosen).min(seats.len() - 1);
    let (mut width, mut height) = card::size(design);
    // With Performance on, each card's stages under it.
    let card_height = height;
    if perf {
        width = width.max(card::STAGES_SIZE.0);
        height += card::STAGES_SIZE.1;
    }
    let tiles = tiles(cards, (width + 2, height + 2), seats.len(), *chosen);
    for (at, rect) in tiles.places {
        let Some(seat) = seats.get(at) else {
            continue;
        };
        hits.add(rect, Target::Button(format!("hub:card:{}", seat.id)));
        let inside = frame(buf, rect, at == *chosen, colors);
        card::draw(
            buf,
            inside,
            (seat, design, nickname(glance, seat), data),
            (colors, hits, kept, now),
        );
        if perf {
            let under = Rect::new(
                inside.x,
                inside.y + card_height,
                inside.width,
                inside.height.saturating_sub(card_height),
            );
            card::stages(buf, under, seat, colors);
        }
    }
    tiles.per_row
}

#[cfg(test)]
mod tests {
    use hydra_board::card::hydras;

    use super::super::tests::glance;
    use super::*;

    /// Each character playing has a card; a click on one shows its screen,
    /// q asks to quit it, and a closed one is not here.
    #[test]
    fn each_character_playing_has_a_card() {
        let (ashryn, _a) = Seat::idle(1, "Ashryn");
        let (dicate, _d) = Seat::idle(2, "Dicate");
        let (gone, _g) = Seat::idle(3, "Nerten");
        gone.end();
        let glance = glance(vec![ashryn, dicate, gone], Vec::new(), &[]);
        let area = Rect::new(0, 0, 100, 12);
        let mut buf = Buffer::empty(area);
        let mut hits = Hits::default();
        let mut chosen = 5;
        let per_row = draw(
            &mut buf,
            area,
            (&glance, &hydras(), None, &std::env::temp_dir(), false),
            &mut chosen,
            (
                &Colors::default(),
                &mut hits,
                &mut Kept::default(),
                Instant::now(),
            ),
        );
        assert_eq!(per_row, 2, "two cards of 44 across 100");
        assert_eq!(chosen, 1, "kept among the cards");
        let text: String = (0..12)
            .flat_map(|y| (0..100).map(move |x| (x, y)))
            .map(|at| buf[at].symbol().to_owned())
            .collect();
        assert!(text.contains("Ashryn") && text.contains("Dicate"));
        assert!(!text.contains("Nerten"), "closed: on the Offline tab");
        assert_eq!(
            hits.at(46, 0),
            Some(&Target::Button("hub:card:2".to_owned()))
        );
        let mut hidden = false;
        let asked = key(
            &Key::typing('q'),
            (&mut chosen, per_row),
            &glance,
            &mut hidden,
        );
        assert!(matches!(asked, Some(Asked::Open(_))));
        let asked = key(
            &Key::named("Enter"),
            (&mut chosen, per_row),
            &glance,
            &mut hidden,
        );
        assert!(matches!(asked, Some(Asked::Show(2))));
        key(
            &Key::typing('c'),
            (&mut chosen, per_row),
            &glance,
            &mut hidden,
        );
        assert!(hidden, "c hides the chat");
    }
}
