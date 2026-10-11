//! The hub, in a terminal: every character playing, each with how it is and
//! where; and the roster's others, to start. The arrows choose, Enter opens
//! a character's screen or starts it; Tab goes between the two lists.

use std::sync::Arc;
use std::time::Instant;

use hydra_board::{Glance, Seat};
use hydra_session::State;
use hydra_ui::theme::Token;
use hydra_ui::{HubRequest, RosterCard};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::hits::{Hits, Target};
use crate::text::{Piece, draw_row};
use crate::theme::Colors;
use crate::wire::Key;

/// Which of the hub's lists is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    /// The characters seated.
    #[default]
    Live,
    /// The roster's characters not playing.
    Offline,
}

/// What the hub asked of the app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// Show this seat's screen.
    Show(u32),
    /// Ask the binary this.
    Ask(HubRequest),
    /// Tell the player this.
    Tell(String),
}

/// The hub's own state, as one terminal keeps it.
#[derive(Debug, Default)]
pub struct HubScreen {
    /// The list shown.
    pub tab: Tab,
    /// The row chosen in it.
    pub chosen: usize,
}

/// The roster's name for a character: `GAME:Name`.
#[must_use]
pub fn roster_name(game: &str, name: &str) -> String {
    format!("{game}:{name}")
}

/// The roster's characters not seated, starred first.
fn offline(glance: &Glance) -> Vec<&RosterCard> {
    let mut cards: Vec<&RosterCard> = glance
        .roster
        .iter()
        .filter(|card| {
            !glance.seats.iter().any(|seat| {
                seat.lifecycle() != State::Closed
                    && seat.game.eq_ignore_ascii_case(&card.game)
                    && seat.name.eq_ignore_ascii_case(&card.character)
            })
        })
        .collect();
    cards.sort_by_key(|card| !card.favourite);
    cards
}

/// The name the binary offers `card` by, when it can start it without a
/// password typed.
fn offered<'a>(glance: &'a Glance, card: &RosterCard) -> Option<&'a String> {
    let name = roster_name(&card.game, &card.character);
    glance.offered.iter().find(|offered| {
        offered.eq_ignore_ascii_case(&card.character) || offered.eq_ignore_ascii_case(&name)
    })
}

impl HubScreen {
    /// How many rows the list shown has.
    fn rows(&self, glance: &Glance) -> usize {
        match self.tab {
            Tab::Live => glance.seats.len(),
            Tab::Offline => offline(glance).len(),
        }
    }

    /// `key` pressed on the hub, the board as `glance` has it.
    pub fn key(&mut self, key: &Key, glance: &Glance) -> Option<Asked> {
        let rows = self.rows(glance);
        match key.name.as_str() {
            "Tab" => {
                self.tab = match self.tab {
                    Tab::Live => Tab::Offline,
                    Tab::Offline => Tab::Live,
                };
                self.chosen = 0;
                None
            }
            "ArrowUp" | "Numpad8" => {
                self.chosen = self.chosen.saturating_sub(1);
                None
            }
            "ArrowDown" | "Numpad2" => {
                if self.chosen + 1 < rows {
                    self.chosen += 1;
                }
                None
            }
            "Enter" | "NumpadEnter" => self.choose(glance),
            _ => None,
        }
    }

    /// The row chosen, done: a character's screen shown, or it started.
    fn choose(&self, glance: &Glance) -> Option<Asked> {
        match self.tab {
            Tab::Live => glance
                .seats
                .get(self.chosen)
                .map(|seat| Asked::Show(seat.id)),
            Tab::Offline => {
                let cards = offline(glance);
                let card = cards.get(self.chosen)?;
                Some(match offered(glance, card) {
                    Some(name) => Asked::Ask(HubRequest::Add(name.clone())),
                    None => Asked::Tell(format!(
                        "{}'s password is not kept: log it in from the hub's window or the web page once, with Keep.",
                        card.character
                    )),
                })
            }
        }
    }

    /// Draw the hub in `area`.
    pub fn draw(
        &mut self,
        buf: &mut Buffer,
        area: Rect,
        glance: &Glance,
        (colors, hits): (&Colors, &mut Hits),
    ) {
        if area.height < 3 {
            return;
        }
        let rows = self.rows(glance);
        if self.chosen >= rows {
            self.chosen = rows.saturating_sub(1);
        }
        let surface = |token: Token| colors.text(token).bg(colors.color(Token::Surface));
        buf.set_style(
            Rect::new(area.x, area.y, area.width, 1),
            surface(Token::Text),
        );
        let tab = |name: String, on: bool| {
            Piece::new(
                format!(" {name} "),
                if on {
                    colors.chosen()
                } else {
                    surface(Token::Muted)
                },
            )
        };
        let live = glance
            .seats
            .iter()
            .filter(|seat| seat.lifecycle() != State::Closed)
            .count();
        let title = vec![
            Piece::new(" Hydra ", surface(Token::Accent)),
            tab(format!("Live {live}"), self.tab == Tab::Live),
            tab(
                format!("Offline {}", offline(glance).len()),
                self.tab == Tab::Offline,
            ),
            Piece::new(
                "  Tab switches · Enter opens or starts",
                surface(Token::Muted),
            ),
        ];
        draw_row(buf, (area.x, area.y, area.width), &title, hits, None);
        let list = Rect::new(area.x, area.y + 2, area.width, area.height - 2);
        match self.tab {
            Tab::Live => self.live(buf, list, &glance.seats, (colors, hits)),
            Tab::Offline => self.offline(buf, list, glance, colors),
        }
    }

    /// The characters seated, a row each.
    fn live(
        &self,
        buf: &mut Buffer,
        area: Rect,
        seats: &[Arc<Seat>],
        (colors, hits): (&Colors, &mut Hits),
    ) {
        if seats.is_empty() {
            let hint = "No character is playing. Tab for the roster.";
            draw_row(
                buf,
                (area.x + 2, area.y, area.width.saturating_sub(2)),
                &[Piece::new(hint, colors.muted())],
                hits,
                None,
            );
            return;
        }
        for (row, seat) in seats.iter().enumerate().take(usize::from(area.height)) {
            let y = area.y + u16::try_from(row).unwrap_or(0);
            let chosen = row == self.chosen;
            let base = if chosen {
                colors.chosen()
            } else {
                colors.canvas()
            };
            buf.set_style(Rect::new(area.x, y, area.width, 1), base);
            let (said, token) = hydra_board::connection(seat.lifecycle());
            let mut pieces = vec![
                Piece::new(
                    format!(" {:>2} ", row + 1),
                    base.fg(colors.color(Token::Muted)),
                ),
                Piece::new(
                    format!("{:<14}", seat.name),
                    base.fg(colors.color(Token::Accent)),
                ),
                Piece::new(format!("{said:<13}"), base.fg(colors.color(token))),
            ];
            if let Some(snapshot) = seat.snapshot() {
                let state = &snapshot.state;
                for (id, token) in [("health", Token::Health), ("mana", Token::Mana)] {
                    if let Some(vital) = state.vital(id) {
                        pieces.push(Piece::new(
                            format!("{:>4}% ", vital.percent),
                            base.fg(colors.color(token)),
                        ));
                    }
                }
                if let Some(title) = &state.room.title {
                    pieces.push(Piece::new(
                        format!(" {title}"),
                        base.fg(colors.color(Token::RoomName)),
                    ));
                }
            }
            draw_row(buf, (area.x, y, area.width), &pieces, hits, None);
            hits.add(Rect::new(area.x, y, area.width, 1), Target::Seat(seat.id));
        }
    }

    /// The roster's characters not playing, a row each.
    fn offline(&self, buf: &mut Buffer, area: Rect, glance: &Glance, colors: &Colors) {
        let cards = offline(glance);
        if cards.is_empty() {
            draw_row(
                buf,
                (area.x + 2, area.y, area.width.saturating_sub(2)),
                &[Piece::new(
                    "Every character on the roster is playing.",
                    colors.muted(),
                )],
                &mut Hits::default(),
                None,
            );
            return;
        }
        for (row, card) in cards.iter().enumerate().take(usize::from(area.height)) {
            let y = area.y + u16::try_from(row).unwrap_or(0);
            let chosen = row == self.chosen;
            let base = if chosen {
                colors.chosen()
            } else {
                colors.canvas()
            };
            buf.set_style(Rect::new(area.x, y, area.width, 1), base);
            let star = if card.favourite { "★" } else { " " };
            let start = if offered(glance, card).is_some() {
                "Enter starts"
            } else {
                "password not kept"
            };
            let pieces = vec![
                Piece::new(format!(" {star} "), base.fg(colors.color(Token::Accent))),
                Piece::new(format!("{:<14}", card.character), base),
                Piece::new(
                    format!("{:<6} {:<16}", card.game, card.account),
                    base.fg(colors.color(Token::Muted)),
                ),
                Piece::new(start, base.fg(colors.color(Token::Muted))),
            ];
            draw_row(
                buf,
                (area.x, y, area.width),
                &pieces,
                &mut Hits::default(),
                None,
            );
        }
    }
}

/// When the hub needs drawing again with nothing new: once a second, for
/// what the binary said, which goes after a while.
#[must_use]
pub fn due(_now: Instant) -> std::time::Duration {
    std::time::Duration::from_secs(1)
}
