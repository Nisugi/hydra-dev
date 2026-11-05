//! A hub card, in a terminal: the design every character's card is drawn
//! from (`hydra_board::card`, the windows' cards editor's), its cells
//! scaled to the terminal's.
//!
//! The design is laid out in points; a terminal has cells. A column is
//! [`COL`] points wide and a row [`ROW`] points tall, a line of the
//! windows' text, so a card keeps its shape; no card is smaller than
//! [`NARROWEST`] by [`SHORTEST`]. A terminal's letters are wider than the
//! windows', so each part is given at least the columns its words take,
//! and parts beside one another keep their order and a cell between them,
//! those after pushed along and the card widened ([`layout`]). Each cell's widget draws as it does on a
//! character's screen, from the character's state and story; the card's
//! own parts are the hub's: the name and how it is connected, where it is
//! and who with, and its buttons. A Field says one value of the game state,
//! read from a print of it kept a short while for every field of the card.
//! The four vitals say their label and percent over their bar: a card is
//! small.

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use hydra_board::Seat;
use hydra_board::card::Custom;
use hydra_model::state::group::Leader;
use hydra_model::{GameState, Vital};
use hydra_session::State;
use hydra_ui::printed;
use hydra_ui::theme::Token;
use hydra_ui::widget::{CardPart, Widget};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use crate::hits::{Hits, Target};
use crate::text::{Piece, Scroll, draw_row};
use crate::theme::Colors;
use crate::widgets::{Seen, States};

/// The points of the design a column takes.
pub const COL: f32 = 8.0;

/// The points of the design a row takes: a line of the windows' text.
pub const ROW: f32 = hydra_ui::widget::LINE;

/// The fewest columns a card's inside has.
pub const NARROWEST: u16 = 24;

/// The fewest rows a card's inside has.
pub const SHORTEST: u16 = 4;

/// `points` of the design as cells, `per` points to a cell.
fn cells(points: f32, per: f32) -> u16 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a design's points, kept to what a terminal holds before the cast"
    )]
    let cells = (points.clamp(0.0, 60_000.0) / per).round() as u16;
    cells
}

/// The card's inside, in columns and rows, as [`layout`] has it.
#[must_use]
pub fn size(design: &Custom) -> (u16, u16) {
    layout(design).1
}

/// The columns a part showing `widget` takes at the least: what its words
/// take, its label and the most its numbers say; none for one that takes
/// what the design gives it.
fn needs(widget: &Widget) -> u16 {
    let width = |text: &str| u16::try_from(text.chars().count()).unwrap_or(u16::MAX);
    match widget {
        // A name, its nickname and how it is connected, said at most so.
        Widget::Card(CardPart::Name) => 30,
        Widget::Card(CardPart::Character) => 16,
        Widget::Card(CardPart::Connection) => width("Reconnecting"),
        Widget::Card(CardPart::Buttons) => [false, true]
            .into_iter()
            .map(|closed| {
                Button::shown(closed)
                    .iter()
                    .map(|button| width(button.label()) + 3)
                    .sum::<u16>()
                    .saturating_sub(1)
            })
            .max()
            .unwrap_or(0),
        Widget::Health => width("HP 100%"),
        Widget::Mana => width("MP 100%"),
        Widget::Stamina => width("SP 100%"),
        Widget::Spirit => width("Sp 100%"),
        Widget::FieldExperience => width("Field 100%"),
        Widget::BloodPoints => width("Blood 100%"),
        Widget::Indicator(which) => width(which.name()) + 2,
        _ => 0,
    }
}

/// Each of `design`'s cells' place, from the card's inside's top left --
/// none for a cell that shows nothing -- and the card's inside, in columns
/// and rows: each cell as scaled, at least as wide as its words
/// (`needs`), and pushed along past those before it on its rows, a cell
/// between them at the least; the inside the design's, as wide as its
/// cells reach, never smaller than [`NARROWEST`] by [`SHORTEST`].
#[must_use]
pub fn layout(design: &Custom) -> (Vec<Option<Rect>>, (u16, u16)) {
    let mut places: Vec<Option<Rect>> = design
        .cells
        .iter()
        .map(|cell| {
            let placed = cell.shown()?;
            let mut at = scaled(cell.rect);
            at.width = at.width.max(needs(&placed.widget));
            Some(at)
        })
        .collect();
    let arranged: Vec<Option<Rect>> = design
        .cells
        .iter()
        .map(|cell| cell.shown().map(|_| scaled(cell.rect)))
        .collect();
    let mut order: Vec<usize> = (0..places.len())
        .filter(|at| places[*at].is_some())
        .collect();
    order.sort_by_key(|at| arranged[*at].map_or(0, |rect| rect.x));
    let beside = |a: Rect, b: Rect| a.y < b.bottom() && b.y < a.bottom();
    for (done, at) in order.iter().enumerate() {
        let (Some(was), Some(mut now)) = (arranged[*at], places[*at]) else {
            continue;
        };
        let after = order[..done]
            .iter()
            .filter_map(|before| Some((arranged[*before]?, places[*before]?)))
            .filter(|(their_was, _)| their_was.right() <= was.x && beside(*their_was, was))
            .map(|(their_was, their_now)| their_now.right() + (was.x - their_was.right()).max(1))
            .max();
        if let Some(after) = after {
            now.x = now.x.max(after);
        }
        places[*at] = Some(now);
    }
    let [width, height] = design.inside;
    let reach = places
        .iter()
        .flatten()
        .map(|place| place.right())
        .max()
        .unwrap_or(0);
    let size = (
        cells(width, COL).max(reach).max(NARROWEST),
        cells(height, ROW).max(SHORTEST),
    );
    (places, size)
}

/// A cell's rect of the design -- x, y, width, height in points -- as
/// cells from the card's inside's top left: its edges each put on the
/// nearest cell, a column and a row at the least.
#[must_use]
pub fn scaled([x, y, width, height]: [f32; 4]) -> Rect {
    let (left, top) = (cells(x, COL), cells(y, ROW));
    let (right, bottom) = (cells(x + width, COL), cells(y + height, ROW));
    Rect::new(
        left,
        top,
        right.saturating_sub(left).max(1),
        bottom.saturating_sub(top).max(1),
    )
}

/// One of a card's buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// Show the character's screen.
    Window,
    /// Open the character in a terminal of its own.
    Terminal,
    /// The character's log.
    Log,
    /// Quit the character, once the player has said yes.
    Quit,
    /// Log a closed character back in.
    Reconnect,
    /// Take a closed character off the hub.
    Remove,
}

impl Button {
    /// Every button, in no order a card keeps.
    const ALL: [Self; 6] = [
        Self::Window,
        Self::Terminal,
        Self::Log,
        Self::Quit,
        Self::Reconnect,
        Self::Remove,
    ];

    /// The buttons a card shows: its character's own while it plays, those
    /// for one that has closed once it has.
    #[must_use]
    pub const fn shown(closed: bool) -> &'static [Self] {
        if closed {
            &[Self::Reconnect, Self::Remove, Self::Log]
        } else {
            &[Self::Window, Self::Log, Self::Quit]
        }
    }

    /// What a click on it is called, among the hub's.
    #[must_use]
    pub const fn verb(self) -> &'static str {
        match self {
            Self::Window => "window",
            Self::Terminal => "terminal",
            Self::Log => "log",
            Self::Quit => "quit",
            Self::Reconnect => "reconnect",
            Self::Remove => "remove",
        }
    }

    /// The button `verb` calls.
    #[must_use]
    pub fn of(verb: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|button| button.verb() == verb)
    }

    /// What it says.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Window => "Window",
            Self::Terminal => "Terminal",
            Self::Log => "Log",
            Self::Quit => "Quit",
            Self::Reconnect => "Reconnect",
            Self::Remove => "Remove",
        }
    }

    /// What a click on it finds, on seat `seat`'s card.
    #[must_use]
    pub fn target(self, seat: u32) -> Target {
        Target::Button(format!("hub:{}:{seat}", self.verb()))
    }
}

/// What the cards keep between frames: each character's game state as
/// printed, by its seat, for its card's fields -- one print for every
/// field of a card, taken again once it is old -- and what each card's
/// widgets keep of their own.
#[derive(Debug, Default)]
pub struct Kept {
    prints: printed::Prints<u32>,
    widgets: States,
}

impl Kept {
    /// Only the prints of `seats` kept: the others have left.
    pub fn keep_only(&mut self, seats: &[Arc<Seat>]) {
        self.prints
            .retain(|id| seats.iter().any(|seat| seat.id == *id));
    }
}

/// Draw `seat`'s card from `design` in `inside`, the card's inside -- its
/// nickname on the roster, when it has one, after its name; its files in
/// the data folder `data`: each cell's widget in its scaled place, cut to
/// the card; the buttons' and the links' places kept in `hits`.
pub fn draw(
    buf: &mut Buffer,
    inside: Rect,
    (seat, design, nickname, data): (&Seat, &Custom, Option<&str>, &Path),
    (colors, hits, kept, now): (&Colors, &mut Hits, &mut Kept, Instant),
) {
    let snapshot = seat.snapshot();
    let state = snapshot.as_deref().map(|snapshot| &snapshot.state);
    let (spots, _) = layout(design);
    for (cell, at) in design.cells.iter().zip(spots) {
        let (Some(placed), Some(at)) = (cell.shown(), at) else {
            continue;
        };
        let area = Rect::new(
            inside.x.saturating_add(at.x),
            inside.y.saturating_add(at.y),
            at.width,
            at.height,
        )
        .intersection(inside);
        if area.is_empty() {
            continue;
        }
        match &placed.widget {
            Widget::Card(part) => own(buf, area, *part, (seat, nickname), (colors, hits)),
            Widget::Field(path) => {
                let said = state.map_or_else(
                    || "—".to_owned(),
                    |state| {
                        let print = kept.prints.print(seat.id, state, now);
                        printed::value(printed::top(&print.tree), path)
                            .unwrap_or_else(|| "not found".to_owned())
                    },
                );
                line(buf, area, &[Piece::new(said, colors.canvas())]);
            }
            widget @ (Widget::Health
            | Widget::Mana
            | Widget::Stamina
            | Widget::Spirit
            | Widget::FieldExperience
            | Widget::BloodPoints) => {
                let (label, amount) = match widget {
                    Widget::Health => ("HP", state.and_then(GameState::health)),
                    Widget::Mana => ("MP", state.and_then(GameState::mana)),
                    Widget::Stamina => ("SP", state.and_then(GameState::stamina)),
                    Widget::FieldExperience => {
                        ("Field", state.and_then(hydra_ui::sheet::field_experience))
                    }
                    Widget::BloodPoints => ("Blood", state.and_then(hydra_ui::sheet::blood_points)),
                    _ => ("Sp", state.and_then(GameState::spirit)),
                };
                let token = widget.bar_token().unwrap_or(Token::Accent);
                vital(buf, area, (label, amount.as_ref(), token), colors);
            }
            widget => {
                let story = seat.story();
                let seen = Seen {
                    seat: seat.id,
                    own: true,
                    who: None,
                    story: &story,
                    snapshot: snapshot.as_deref(),
                    colors,
                    open: &[],
                    hydra: false,
                    seated: Some((seat, data)),
                    times: crate::layout::vellum_schema::TimeFormat::default(),
                };
                // Each card's widget keeps its own, by its seat and its id.
                let keyed = (
                    usize::try_from(seat.id).unwrap_or(usize::MAX),
                    usize::try_from(placed.id).unwrap_or(usize::MAX),
                );
                crate::widgets::draw(
                    widget,
                    buf,
                    area,
                    (&seen, hits),
                    (Scroll::default(), kept.widgets.of(keyed)),
                );
            }
        }
    }
}

/// One line of pieces at the top of `area`, cut to fit.
fn line(buf: &mut Buffer, area: Rect, pieces: &[Piece]) {
    draw_row(
        buf,
        (area.x, area.y, area.width),
        pieces,
        &mut Hits::default(),
        None,
    );
}

/// A vital on a card: its label and percent over a bar filled as far.
fn vital(
    buf: &mut Buffer,
    area: Rect,
    (label, amount, token): (&str, Option<&Vital>, Token),
    colors: &Colors,
) {
    let percent = amount.map(|vital| vital.percent.min(100));
    let said = percent.map_or_else(
        || format!("{label} ?"),
        |percent| format!("{label} {percent}%"),
    );
    let width = usize::from(area.width);
    let text: Vec<char> = format!("{said:^width$}").chars().collect();
    let filled = percent.map_or(0, |percent| (u32::from(area.width) * percent + 50) / 100);
    let full = Style::new()
        .fg(colors.color(Token::Canvas))
        .bg(colors.color(token));
    let empty = colors.text(token).bg(colors.color(Token::Inset));
    for col in 0..area.width {
        let style = if u32::from(col) < filled { full } else { empty };
        let c = text.get(usize::from(col)).copied().unwrap_or(' ');
        if let Some(cell) = buf.cell_mut((area.x + col, area.y)) {
            cell.set_char(c).set_style(style);
        }
    }
}

/// One of the card's own parts, drawn from `seat`.
fn own(
    buf: &mut Buffer,
    area: Rect,
    part: CardPart,
    (seat, nickname): (&Seat, Option<&str>),
    (colors, hits): (&Colors, &mut Hits),
) {
    let lifecycle = seat.lifecycle();
    match part {
        CardPart::Name => {
            let (said, token) = hydra_board::connection(lifecycle);
            let mut pieces = vec![Piece::new(
                seat.name.clone(),
                colors.text(Token::Accent).add_modifier(Modifier::BOLD),
            )];
            if let Some(nickname) = nickname.filter(|nickname| !nickname.is_empty()) {
                pieces.push(Piece::new(format!(" ({nickname})"), colors.muted()));
            }
            pieces.push(Piece::new(format!(" {said}"), colors.text(token)));
            line(buf, area, &pieces);
        }
        CardPart::Character => {
            let mut pieces = vec![Piece::new(
                seat.name.clone(),
                colors.text(Token::Accent).add_modifier(Modifier::BOLD),
            )];
            if let Some(nickname) = nickname.filter(|nickname| !nickname.is_empty()) {
                pieces.push(Piece::new(format!(" ({nickname})"), colors.muted()));
            }
            line(buf, area, &pieces);
        }
        CardPart::Connection => {
            let (said, token) = hydra_board::connection(lifecycle);
            line(
                buf,
                area,
                &[Piece::new(said.to_owned(), colors.text(token))],
            );
        }
        CardPart::Whereabouts => {
            let piece = if lifecycle == State::Closed {
                // Why it closed: Hydra's last word on it, a refused login, say.
                let why = seat.story().said.back().cloned().unwrap_or_default();
                Piece::new(why, colors.text(Token::Wrong))
            } else {
                let snapshot = seat.snapshot();
                let state = snapshot.as_deref().map(|snapshot| &snapshot.state);
                Piece::new(whereabouts(state), colors.canvas())
            };
            line(buf, area, &[piece]);
        }
        CardPart::Buttons => {
            let closed = lifecycle == State::Closed;
            let mut x = area.x;
            for button in Button::shown(closed) {
                let width = area.width.saturating_sub(x.saturating_sub(area.x));
                if width == 0 {
                    break;
                }
                let took = draw_row(
                    buf,
                    (x, area.y, width),
                    &[Piece::new(
                        format!("[{}]", button.label()),
                        colors.text(Token::Link),
                    )],
                    &mut Hits::default(),
                    None,
                );
                hits.add(Rect::new(x, area.y, took, 1), button.target(seat.id));
                x = x.saturating_add(took + 1);
            }
        }
    }
}

/// Where a character is and who with: its round time, the room, whom it
/// leads or follows.
fn whereabouts(state: Option<&GameState>) -> String {
    let mut facts = Vec::new();
    if let Some(seconds) = state
        .and_then(GameState::roundtime_remaining)
        .filter(|seconds| *seconds > 0)
    {
        facts.push(format!("RT {seconds}s"));
    }
    facts.push(
        state
            .and_then(|state| state.room.title.clone())
            .unwrap_or_else(|| "Room unknown".to_owned()),
    );
    if let Some(group) = state.and_then(group) {
        facts.push(group);
    }
    facts.join(" · ")
}

/// Whom a character leads or follows; nothing alone, or while nobody has
/// said.
fn group(state: &GameState) -> Option<String> {
    let group = &state.group;
    match group.leader() {
        Leader::Unknown => None,
        Leader::You if group.is_empty() => None,
        Leader::You => Some(format!(
            "leading {}",
            group
                .members()
                .iter()
                .map(|member| member.noun.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )),
        Leader::Other(leader) => Some(format!("following {}", leader.noun)),
    }
}

/// How wide and tall a card's stages are ([`stages`]).
pub const STAGES_SIZE: (u16, u16) = (42, 12);

/// How quick `seat`'s terminal and session are, drawn in `area` under its
/// card while *Performance* is on: each stage's median and slow end over its
/// last samples, coloured by how they read, how many there are, and how
/// often the screen fell behind. The stages a screen's drawing takes are a
/// terminal's, apart from the windows'.
pub fn stages(buf: &mut Buffer, area: Rect, seat: &Seat, colors: &Colors) {
    use hydra_ui::perf::{Grade, took};
    let (perf, terminal, lichs_text) = {
        let story = seat.story();
        let lichs_text = story.lich_running() && story.view() == hydra_session::lich::View::Lich;
        (story.perf.clone(), story.terminal.clone(), lichs_text)
    };
    let graded = |grade: Grade| {
        colors.text(match grade {
            Grade::Quick => Token::Stamina,
            Grade::Noticeable => Token::Warning,
            Grade::Slow => Token::Wrong,
        })
    };
    let mut lines: Vec<Vec<Piece>> = vec![vec![Piece::new(
        format!("{:<17}{:>9}{:>9}{:>6}", "Stage", "median", "95%", "of"),
        colors.muted(),
    )]];
    for (stage, samples) in perf.terminal_stages(lichs_text, &terminal) {
        let mut line = vec![Piece::new(format!("{:<17}", stage.name), colors.canvas())];
        match samples.spread() {
            Some((median, slow)) => {
                for time in [median, slow] {
                    line.push(Piece::new(
                        format!("{:>9}", took(time)),
                        graded(stage.grade(time)),
                    ));
                }
            }
            None => line.push(Piece::new(format!("{:>9}{:>9}", "—", "—"), colors.muted())),
        }
        line.push(Piece::new(format!("{:>6}", samples.len()), colors.muted()));
        lines.push(line);
    }
    lines.push(vec![
        Piece::new("quick", graded(Grade::Quick)),
        Piece::new(" · ", colors.muted()),
        Piece::new("noticeable", graded(Grade::Noticeable)),
        Piece::new(" · ", colors.muted()),
        Piece::new("slow", graded(Grade::Slow)),
    ]);
    if perf.gaps > 0 {
        lines.push(vec![Piece::new(
            format!("Fell behind {} times", perf.gaps),
            colors.text(Token::Wrong),
        )]);
    }
    for (row, line) in lines.iter().enumerate().take(usize::from(area.height)) {
        let y = area.y + u16::try_from(row).unwrap_or(0);
        draw_row(
            buf,
            (area.x, y, area.width),
            line,
            &mut Hits::default(),
            None,
        );
    }
}

#[cfg(test)]
mod tests {
    use hydra_board::card::{Bar, Cell, Placed, hydras};

    use super::*;

    /// The text of `buf`'s row `y`.
    fn row(buf: &Buffer, y: u16) -> String {
        (0..buf.area.width)
            .map(|x| buf[(x, y)].symbol().to_owned())
            .collect()
    }

    /// Hydra's own card, 312 by 84 points, is 39 columns by 4 rows as
    /// scaled; each of its rows of widgets a row of cells, the last as tall
    /// as what is left. Its vitals take their words, a cell between, so the
    /// card is 42 across.
    #[test]
    fn a_design_scales_to_cells() {
        let design = hydras();
        assert_eq!(size(&design), (42, 4));
        let rects: Vec<Rect> = design.cells.iter().map(|cell| scaled(cell.rect)).collect();
        assert_eq!(rects[0], Rect::new(0, 0, 39, 1), "the name, across");
        assert_eq!(rects[1].y, 1, "the vitals under it");
        assert_eq!(rects[1].width + rects[2].width, 20, "two of four");
        assert_eq!(rects.last().map(|rect| rect.y), Some(3), "the buttons last");
    }

    /// A design smaller than a card can be is drawn as big as one; a cell
    /// smaller than a cell is one.
    #[test]
    fn a_card_is_never_smaller_than_the_least() {
        let tiny = Custom {
            title: "Card".to_owned(),
            inside: [40.0, 10.0],
            cells: vec![Cell {
                rect: [0.0, 0.0, 2.0, 3.0],
                tabs: vec![Placed {
                    id: 1,
                    widget: Widget::Card(CardPart::Name),
                }],
                showing: 0,
                bar: Bar::Top,
                look: None,
                tab_height: None,
                text: None,
                fill: None,
            }],
        };
        assert_eq!(
            size(&tiny),
            (needs(&Widget::Card(CardPart::Name)), SHORTEST)
        );
        assert!(size(&tiny).0 >= NARROWEST);
        assert_eq!(scaled(tiny.cells[0].rect), Rect::new(0, 0, 1, 1));
    }

    /// No two parts of a card overlap, and each has what its words take.
    #[test]
    fn a_cards_parts_take_their_words_and_never_overlap() {
        let design = hydras();
        let (places, (width, _)) = layout(&design);
        let parts: Vec<(Rect, &Widget)> = places
            .iter()
            .zip(&design.cells)
            .filter_map(|(at, cell)| Some(((*at)?, &cell.shown()?.widget)))
            .collect();
        for (at, (one, widget)) in parts.iter().enumerate() {
            assert!(one.width >= needs(widget), "{widget:?} {one:?}");
            assert!(one.right() <= width);
            for (other, _) in &parts[at + 1..] {
                assert!(one.intersection(*other).is_empty(), "{one:?} {other:?}");
            }
        }
    }

    /// A button's verb names it back.
    #[test]
    fn a_buttons_verb_names_it() {
        for button in Button::ALL {
            assert_eq!(Button::of(button.verb()), Some(button));
        }
        assert_eq!(Button::of("dance"), None);
    }

    /// A character's card says who it is and how it is connected, its
    /// vitals and where it is; its buttons are found where they are drawn.
    #[test]
    fn a_card_draws_its_character() {
        let (seat, _typed) = Seat::idle(7, "Ashryn");
        *seat.story() = hydra_ui::fixture::story();
        seat.seen_as(hydra_ui::fixture::snapshot());
        let area = Rect::new(0, 0, 39, 4);
        let mut buf = Buffer::empty(area);
        let mut hits = Hits::default();
        draw(
            &mut buf,
            area,
            (&seat, &hydras(), Some("Ash"), &std::env::temp_dir()),
            (
                &Colors::default(),
                &mut hits,
                &mut Kept::default(),
                Instant::now(),
            ),
        );
        let name = row(&buf, 0);
        assert!(name.starts_with("Ashryn (Ash) Connected"), "{name}");
        assert!(row(&buf, 1).contains("HP "), "{}", row(&buf, 1));
        let room = seat
            .snapshot()
            .and_then(|snapshot| snapshot.state.room.title.clone())
            .unwrap_or_else(|| "Room unknown".to_owned());
        let shown: String = room.chars().take(20).collect();
        assert!(row(&buf, 2).contains(&shown), "{}", row(&buf, 2));
        let buttons = row(&buf, 3);
        assert!(buttons.starts_with("[Window] [Log] [Quit]"), "{buttons}");
        let quit = u16::try_from(buttons.find("[Quit]").unwrap_or(0)).unwrap_or(0);
        assert_eq!(hits.at(quit + 1, 3), Some(&Button::Quit.target(7)));
    }

    /// A closed character's card says why, and offers to reconnect.
    #[test]
    fn a_closed_card_offers_to_reconnect() {
        let (seat, _typed) = Seat::idle(2, "Dicate");
        seat.end();
        seat.story()
            .said
            .push_back("The login was refused.".to_owned());
        let area = Rect::new(0, 0, 39, 4);
        let mut buf = Buffer::empty(area);
        draw(
            &mut buf,
            area,
            (&seat, &hydras(), None, &std::env::temp_dir()),
            (
                &Colors::default(),
                &mut Hits::default(),
                &mut Kept::default(),
                Instant::now(),
            ),
        );
        assert!(row(&buf, 0).starts_with("Dicate Closed"));
        assert!(row(&buf, 2).starts_with("The login was refused."));
        assert!(row(&buf, 3).starts_with("[Reconnect] [Remove] [Log]"));
    }

    /// A Field says the value its path finds in the game state.
    #[test]
    fn a_field_says_its_value() {
        let (seat, _typed) = Seat::idle(3, "Ashryn");
        seat.seen_as(hydra_ui::fixture::snapshot());
        let design = Custom {
            title: "Card".to_owned(),
            inside: [312.0, 84.0],
            cells: vec![Cell {
                rect: [0.0, 0.0, 312.0, 20.0],
                tabs: vec![Placed {
                    id: 1,
                    widget: Widget::Field(vec!["room".to_owned(), "title".to_owned()]),
                }],
                showing: 0,
                bar: Bar::Top,
                look: None,
                tab_height: None,
                text: None,
                fill: None,
            }],
        };
        let area = Rect::new(0, 0, 39, 4);
        let mut buf = Buffer::empty(area);
        draw(
            &mut buf,
            area,
            (&seat, &design, None, &std::env::temp_dir()),
            (
                &Colors::default(),
                &mut Hits::default(),
                &mut Kept::default(),
                Instant::now(),
            ),
        );
        let said = row(&buf, 0);
        assert!(!said.trim().is_empty(), "something said");
        assert!(!said.starts_with("not found"), "{said}");
    }
}
