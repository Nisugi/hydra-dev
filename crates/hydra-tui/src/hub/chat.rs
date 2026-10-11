//! The hub's chat, under the Live tab's cards: what every character hears
//! on the shared streams, merged so a line two characters both heard shows
//! once, tagged with who heard it -- by the nickname the roster gives it,
//! else its name. The newest at the foot; a line's links are done by the
//! first character seated that heard it.

use std::sync::PoisonError;

use hydra_board::{Glance, Merged};
use hydra_ui::MergedLine;
use hydra_ui::RosterCard;
use hydra_ui::theme::Token;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;

use super::roster_name;
use crate::hits::Hits;
use crate::overlay::say;
use crate::story::runs_line;
use crate::text::{Line, Piece, draw_row, wrap};
use crate::theme::Colors;

/// The streams the chat shows.
pub(super) const STREAMS: [&str; 5] = ["thoughts", "speech", "logons", "death", "announcements"];

/// Draw the chat in `area`: a rule naming it across the top, the lines
/// under it.
pub(super) fn draw(
    buf: &mut Buffer,
    area: Rect,
    glance: &Glance,
    merged: &Merged,
    (colors, hits): (&Colors, &mut Hits),
) {
    if area.height < 2 || area.width == 0 {
        return;
    }
    let title = format!("── Chat · {} ", STREAMS.join(", "));
    let rule = "─".repeat(usize::from(area.width));
    buf.set_stringn(
        area.x,
        area.y,
        &rule,
        usize::from(area.width),
        colors.border(false),
    );
    buf.set_stringn(
        area.x,
        area.y,
        &title,
        usize::from(area.width),
        colors.muted(),
    );
    let lines = Rect::new(area.x, area.y + 1, area.width, area.height - 1);
    let rows = rows(glance, merged, (lines.width, lines.height), colors);
    if rows.is_empty() {
        say(buf, lines, 0, "Nothing yet.", colors, Token::Muted);
        return;
    }
    let top = lines.y + lines.height - u16::try_from(rows.len()).unwrap_or(lines.height);
    for (at, (seat, row)) in rows.iter().rev().enumerate() {
        let y = top + u16::try_from(at).unwrap_or(0);
        draw_row(buf, (lines.x, y, lines.width), row, hits, *seat);
    }
}

/// The rows the chat shows, `width` wide and at most `height` of them,
/// newest first: each with the seat whose links its are.
fn rows(
    glance: &Glance,
    merged: &Merged,
    (width, height): (u16, u16),
    colors: &Colors,
) -> Vec<(Option<u32>, Line)> {
    let merged = merged.lock().unwrap_or_else(PoisonError::into_inner);
    let shown: Vec<&MergedLine> = merged
        .lines()
        .filter(|line| STREAMS.contains(&line.stream.as_str()))
        .collect();
    let mut rows = Vec::new();
    for line in shown.into_iter().rev() {
        let seat = line.from.iter().find_map(|key| {
            glance
                .seats
                .iter()
                .find(|seat| roster_name(&seat.game, &seat.name).eq_ignore_ascii_case(key))
                .map(|seat| seat.id)
        });
        for row in wrap(&tagged(line, &glance.roster, colors), width)
            .into_iter()
            .rev()
        {
            rows.push((seat, row));
            if rows.len() >= usize::from(height) {
                return rows;
            }
        }
    }
    rows
}

/// `line` as the chat shows it: who heard it, then what was heard.
fn tagged(line: &MergedLine, roster: &[RosterCard], colors: &Colors) -> Line {
    let who: Vec<String> = line.from.iter().map(|key| tag(roster, key)).collect();
    let mut pieces = vec![Piece::new(
        format!("[{}] ", who.join(", ")),
        colors.text(Token::Accent).add_modifier(Modifier::BOLD),
    )];
    pieces.extend(runs_line(&line.runs, colors));
    pieces
}

/// What `key`'s tag says: its roster nickname, else its name.
fn tag(roster: &[RosterCard], key: &str) -> String {
    let name = key.split_once(':').map_or(key, |(_, name)| name);
    roster
        .iter()
        .find(|card| roster_name(&card.game, &card.character).eq_ignore_ascii_case(key))
        .and_then(|card| card.nickname.clone())
        .filter(|nickname| !nickname.is_empty())
        .unwrap_or_else(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    use hydra_ui::{MergedHistory, StyledRun};

    use super::super::tests::{card, glance};
    use super::*;

    /// A tag is the roster's nickname when there is one, else the name.
    #[test]
    fn a_tag_is_the_nickname_or_the_name() {
        let mut nisugi = card("Nisugi", "one", true, false);
        nisugi.nickname = Some("Nisu".to_owned());
        let roster = [nisugi, card("Ashryn", "two", true, false)];
        assert_eq!(tag(&roster, "gs3:nisugi"), "Nisu");
        assert_eq!(tag(&roster, "GS3:Ashryn"), "Ashryn");
        assert_eq!(tag(&roster, "GS3:Dicate"), "Dicate", "not on the roster");
    }

    /// A line heard by two shows once, tagged with both, the newest at the
    /// foot; a stream the chat does not show is left out.
    #[test]
    fn a_line_heard_by_two_shows_once() {
        let mut history = MergedHistory::default();
        let at = Instant::now();
        let said = |text: &str| vec![StyledRun::plain(text)];
        let heard = |stream: &str, text: &str| vec![(stream.to_owned(), said(text))];
        history.offer(
            at,
            (1, "GS3:Nisugi", "Nisugi"),
            &heard("thoughts", "[General] Someone: hello"),
        );
        history.offer(
            at,
            (2, "GS3:Ashryn", "Ashryn"),
            &heard("thoughts", "[General] Someone: hello"),
        );
        history.offer(at, (1, "GS3:Nisugi", "Nisugi"), &heard("room", "Not chat"));
        history.offer(
            at,
            (1, "GS3:Nisugi", "Nisugi"),
            &heard("speech", "Dicate says, \"hi\""),
        );
        let merged: Merged = Arc::new(Mutex::new(history));
        let glance = glance(Vec::new(), Vec::new(), &[]);
        let area = Rect::new(0, 0, 50, 4);
        let mut buf = Buffer::empty(area);
        draw(
            &mut buf,
            area,
            &glance,
            &merged,
            (&Colors::default(), &mut Hits::default()),
        );
        let row = |y: u16| -> String {
            (0..50)
                .map(|x| buf[(x, y)].symbol().to_owned())
                .collect::<String>()
                .trim_end()
                .to_owned()
        };
        assert!(row(0).starts_with("── Chat"), "{}", row(0));
        assert_eq!(row(2), "[Nisugi, Ashryn] [General] Someone: hello");
        assert_eq!(row(3), "[Nisugi] Dicate says, \"hi\"");
    }
}
