//! Each widget of the catalog, drawn in a terminal's cells: the story and
//! the streams as text that scrolls; the vitals and the game's other gauges
//! as bars by eighths of a cell; the clocks counting down; the hands, the
//! room and its lists as text whose links do what the windows' do; the
//! compass as a grid of arrows; an indicator lit in its colour; the
//! minimap in braille dots; the injuries as a figure coloured part by part.
//!
//! A widget taller than its window scrolls with the wheel, its rows below
//! counted at the window's foot. What a widget keeps between frames -- a
//! container opened, the page of its own it shows, the minimap's zoom -- is
//! kept by its window's tab ([`States`]). Its buttons are pressed by a
//! click ([`press`]): a line sent as typed, a page turned, a question asked
//! over the screen.
//!
//! A widget following another character draws that character's state, its
//! name before what it says, and its links only show: what they would send
//! is not this character's to send.

mod ask;
mod bars;
mod bestiary;
mod character;
mod containers;
mod dialog;
mod effects;
pub(crate) use effects::gone;
mod injuries;
mod inventory;
mod lists;
mod minimap;
mod printed;
mod room;
mod trainer;
mod travel;

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use hydra_board::Seat;
use hydra_model::GameState;
use hydra_session::{Notice, Snapshot};
use hydra_ui::RunLink;
use hydra_ui::Story;
use hydra_ui::theme::Token;
use hydra_ui::widget::Widget;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use crate::Context;
use crate::hits::{Hits, Target};
use crate::overlay::Overlay;
use crate::story::runs_line;
use crate::text::{Line, Piece, Scroll, draw_lines, draw_row};
use crate::theme::Colors;

/// What a button of a widget's own is found by among a click's targets:
/// `widget:` and then what it does ([`press`]).
pub const PRESS: &str = "widget:";

/// The eighths of a cell a bar fills, from one to all.
const EIGHTHS: [&str; 8] = ["▏", "▎", "▍", "▌", "▋", "▊", "▉", "█"];

/// What a widget is drawn from.
#[derive(Clone, Copy)]
pub struct Seen<'a> {
    /// The seat whose links these are: clicked, they are done there.
    pub seat: u32,
    /// The window's own character, not one it follows: links send.
    pub own: bool,
    /// The character followed, by name, when it is another.
    pub who: Option<&'a str>,
    /// The window's own character's story.
    pub story: &'a Story,
    /// The character drawn, as last seen.
    pub snapshot: Option<&'a Snapshot>,
    /// The colours.
    pub colors: &'a Colors,
    /// The streams the layout shows in windows of their own, which the
    /// story leaves to them.
    pub open: &'a [String],
    /// The layout shows Hydra's messages in a window of their own.
    pub hydra: bool,
    /// The character drawn as it is seated -- the window's own, or the one
    /// it follows -- and the data folder its files are kept in: what the
    /// widgets that read its files, its trainer and its place on the map
    /// draw from. `None` where only the text widgets' lines are asked for.
    pub seated: Option<(&'a Seat, &'a Path)>,
    /// How an effect's time left is written, as the window sets it.
    pub times: crate::layout::vellum_schema::TimeFormat,
}

impl Seen<'_> {
    /// The state drawn, once the game has said anything.
    pub(crate) fn state(&self) -> Option<&GameState> {
        self.snapshot.map(|snapshot| &snapshot.state)
    }

    /// `label`, after the name of the character followed.
    fn named(&self, label: &str) -> String {
        self.who
            .map_or_else(|| label.to_owned(), |who| format!("{who} {label}"))
    }

    /// The seat whose links a click does, when they may be done.
    const fn linked(&self) -> Option<u32> {
        if self.own { Some(self.seat) } else { None }
    }

    /// The character drawn, as `GAME:Name`: what its route and its print
    /// are kept by.
    fn key(&self) -> Option<String> {
        self.seated
            .map(|(seat, _)| format!("{}:{}", seat.game, seat.name))
    }
}

/// How a widget was drawn: how many of its lines or rows are below what is
/// shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drawn {
    /// Lines below what is shown.
    pub below: usize,
}

/// Words typed into a widget's own question, waiting for the widget to
/// take them as it is next drawn.
pub type Typed = Arc<Mutex<Option<String>>>;

/// What one window's tab's widget keeps between frames.
#[derive(Debug, Default)]
pub struct State {
    /// Rows scrolled past at its top, for a widget taller than its window.
    pub scroll: usize,
    /// What it has opened, by key: a container, a branch of the game state.
    pub open: BTreeSet<String>,
    /// The page of its own it shows: the inventory's tab, the hotbar.
    pub page: usize,
    /// The inventory's item whose acts show beneath it.
    pub picked: Option<String>,
    /// The container the inventory shows alone.
    pub focus: Option<String>,
    /// The item the inventory's Item tab shows.
    pub item: Option<String>,
    /// The minimap's zoom, in steps from its own.
    pub zoom: i8,
    /// How many ranks the trainer's − and + move; none chosen is one.
    pub step: u32,
    /// What the bestiary last answered, and what was asked.
    pub answer: Option<(String, Notice)>,
    /// What the game state is narrowed to.
    pub filter: String,
    /// Words typed into the widget's own question.
    pub typed: Typed,
}

impl State {
    /// The wheel turned over it: three rows back (`up`) or on.
    pub fn wheel(&mut self, up: bool) {
        self.scroll = if up {
            self.scroll.saturating_sub(3)
        } else {
            self.scroll.saturating_add(3)
        };
    }

    /// Words typed into its question since it was last drawn, taken.
    fn take_typed(&self) -> Option<String> {
        self.typed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}

/// What a screen's widgets share: each character's print of its game state,
/// whether its creatures' tags show, and where it is on the map.
#[derive(Default)]
pub struct Shared {
    /// Each character's game state as it prints, by `GAME:Name`.
    prints: printed::Prints,
    /// Each character's settings, for its creatures' tags.
    looks: hydra_board::looks::Looks,
    /// Each character followed across the map, by `GAME:Name`.
    followers: HashMap<String, hydra_map::Follower>,
    /// The map laid out, held while the screen draws a minimap.
    map: Option<Arc<hydra_map::Laid>>,
}

impl std::fmt::Debug for Shared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shared")
            .field("prints", &self.prints.len())
            .field("followers", &self.followers.len())
            .finish_non_exhaustive()
    }
}

/// What a screen's widgets keep between frames: each window's tab's own,
/// and what they share.
#[derive(Debug, Default)]
pub struct States {
    each: HashMap<(usize, usize), State>,
    shared: Shared,
}

/// What one widget is given to keep: its own, and what is shared.
#[derive(Debug)]
pub struct Kept<'a> {
    /// Its own.
    pub state: &'a mut State,
    /// What every widget of the screen shares.
    pub shared: &'a mut Shared,
}

impl States {
    /// What the widget of window `at`'s tab `tab` keeps, with what is
    /// shared.
    pub fn of(&mut self, (at, tab): (usize, usize)) -> Kept<'_> {
        Kept {
            state: self.each.entry((at, tab)).or_default(),
            shared: &mut self.shared,
        }
    }

    /// What the widget of window `at`'s tab `tab` keeps.
    pub fn state(&mut self, (at, tab): (usize, usize)) -> &mut State {
        self.each.entry((at, tab)).or_default()
    }
}

/// A piece of a widget's row: words, a link, or a button of the widget's
/// own, pressed by a click.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Bit {
    /// What is drawn, and its link.
    pub(crate) piece: Piece,
    /// What a click on it does, when it is a button ([`press`]).
    pub(crate) press: Option<String>,
}

/// A row of a widget, wrapped to its width when drawn.
pub(crate) type Row = Vec<Bit>;

/// `text` drawn as `style`.
pub(crate) fn word(text: impl Into<String>, style: Style) -> Bit {
    Bit {
        piece: Piece::new(text, style),
        press: None,
    }
}

/// `text` drawn as `style`, a link doing `link`.
pub(crate) fn link(text: impl Into<String>, style: Style, link: Option<RunLink>) -> Bit {
    Bit {
        piece: Piece::linked(text, style, link),
        press: None,
    }
}

/// `text` drawn as `style`, a button doing `press`.
pub(crate) fn button(text: impl Into<String>, style: Style, press: impl Into<String>) -> Bit {
    Bit {
        piece: Piece::new(text, style),
        press: Some(press.into()),
    }
}

/// `piece` as a bit of a row.
pub(crate) fn bit(piece: Piece) -> Bit {
    Bit { piece, press: None }
}

/// A row of muted words alone: a hint, what is not known.
pub(crate) fn note(text: impl Into<String>, colors: &Colors) -> Row {
    vec![word(text, colors.muted())]
}

/// `line`'s pieces as a row.
pub(crate) fn of_line(line: Line) -> Row {
    line.into_iter().map(bit).collect()
}

/// What marks a button's piece while its row is wrapped, so it is never
/// joined to a neighbour drawn alike.
const MARK: &str = "\u{0}press:";

/// `row` wrapped to `width` columns, each button kept whole to itself.
pub(crate) fn wrapped(row: &[Bit], width: u16) -> Vec<Row> {
    let marked: Vec<Piece> = row
        .iter()
        .enumerate()
        .map(|(at, bit)| match &bit.press {
            Some(_) => Piece {
                link: Some(RunLink::Url {
                    href: format!("{MARK}{at}"),
                }),
                own: false,
                ..bit.piece.clone()
            },
            None => bit.piece.clone(),
        })
        .collect();
    crate::text::wrap(&marked, width)
        .into_iter()
        .map(|line| {
            line.into_iter()
                .map(|piece| {
                    let at = match &piece.link {
                        Some(RunLink::Url { href }) => href
                            .strip_prefix(MARK)
                            .and_then(|at| at.parse::<usize>().ok()),
                        _ => None,
                    };
                    match at.and_then(|at| row.get(at)) {
                        Some(pressed) => Bit {
                            piece: Piece {
                                link: pressed.piece.link.clone(),
                                own: pressed.piece.own,
                                ..piece
                            },
                            press: pressed.press.clone(),
                        },
                        None => bit(piece),
                    }
                })
                .collect()
        })
        .collect()
}

/// Draw `row` at `x`, `y`, no wider than `width`: its links kept in `hits`
/// as `seat`'s, its buttons as the widget's own. The columns it took.
pub(crate) fn draw_bits(
    buf: &mut Buffer,
    (x, y, width): (u16, u16, u16),
    row: &[Bit],
    hits: &mut Hits,
    seat: Option<u32>,
) -> u16 {
    let mut col = 0u16;
    for each in row {
        if col >= width {
            break;
        }
        let took = draw_row(
            buf,
            (x + col, y, width - col),
            std::slice::from_ref(&each.piece),
            hits,
            seat,
        );
        if let Some(press) = &each.press
            && took > 0
        {
            hits.add(
                Rect::new(x + col, y, took, 1),
                Target::Button(format!("{PRESS}{press}")),
            );
        }
        col += took;
    }
    col
}

/// `rows` drawn from the top of `area`, each wrapped to its width, scrolled
/// as `state` holds it: how many rows are below what is shown.
pub(crate) fn rows(
    buf: &mut Buffer,
    area: Rect,
    rows: &[Row],
    (seen, hits): (&Seen<'_>, &mut Hits),
    state: &mut State,
) -> Drawn {
    let all: Vec<Row> = rows
        .iter()
        .flat_map(|row| wrapped(row, area.width))
        .collect();
    let height = usize::from(area.height);
    state.scroll = state.scroll.min(all.len().saturating_sub(height));
    for (at, row) in all.iter().skip(state.scroll).take(height).enumerate() {
        let y = area.y + u16::try_from(at).unwrap_or(0);
        draw_bits(buf, (area.x, y, area.width), row, hits, seen.linked());
    }
    Drawn {
        below: all.len().saturating_sub(state.scroll + height),
    }
}

/// Words in `color` on the canvas.
pub(crate) fn tinted(color: Color, colors: &Colors) -> Style {
    Style::new().fg(color).bg(colors.color(Token::Canvas))
}

/// A bar `width` cells wide, `percent` full, in `token`'s colour.
#[must_use]
pub fn bar(width: u16, percent: u32, token: Token, colors: &Colors) -> Vec<Piece> {
    bar_in(width, percent, colors.color(token), colors)
}

/// A bar `width` cells wide, `percent` full, in `fill`.
pub(crate) fn bar_in(width: u16, percent: u32, fill: Color, colors: &Colors) -> Vec<Piece> {
    let width = u32::from(width);
    let eighths = (percent.min(100) * width * 8 + 50) / 100;
    let (whole, part) = (eighths / 8, eighths % 8);
    let filled = Style::new().fg(fill).bg(colors.color(Token::Inset));
    let empty = colors.text(Token::Muted).bg(colors.color(Token::Inset));
    let mut pieces = vec![Piece::new("█".repeat(whole as usize), filled)];
    let mut used = whole;
    if part > 0 && used < width {
        pieces.push(Piece::new(EIGHTHS[part as usize - 1], filled));
        used += 1;
    }
    pieces.push(Piece::new(
        " ".repeat((width - used.min(width)) as usize),
        empty,
    ));
    pieces
}

/// A gauge as a row `width` wide: its label, a bar filling what is left,
/// and what it says after it -- the numbers, the game's words, the clock.
pub(crate) fn gauge_row(
    width: u16,
    (label, said): (&str, &str),
    percent: Option<u32>,
    (fill, colors): (Color, &Colors),
) -> Row {
    let label = format!("{label} ");
    let said = format!(" {said}");
    let fixed = unicode_width::UnicodeWidthStr::width(label.as_str())
        + unicode_width::UnicodeWidthStr::width(said.as_str());
    let room = width.saturating_sub(u16::try_from(fixed).unwrap_or(u16::MAX));
    let mut row = vec![word(label, tinted(fill, colors))];
    match percent {
        Some(percent) => row.extend(
            bar_in(room.max(3), percent, fill, colors)
                .into_iter()
                .map(bit),
        ),
        None => row.push(word("·".repeat(usize::from(room.max(3))), colors.muted())),
    }
    row.push(word(said, colors.canvas()));
    row
}

/// An effect's row `width` wide, as a bar behind its words: `text` from the
/// left, cut short to leave room, and `suffix` pinned to the right edge; the
/// row's background filled from the left by `percent` in `fill`, the rest the
/// canvas. The words are drawn in the text colour, or black or white where
/// that would not read against what is behind them.
pub(crate) fn effect_bar(
    width: u16,
    (text, suffix): (&str, &str),
    percent: u32,
    (fill, colors): (Color, &Colors),
) -> Row {
    let width = usize::from(width);
    let suffix_len = suffix.chars().count();
    let shown: String = match width.cmp(&(suffix_len + 1)) {
        std::cmp::Ordering::Less => suffix.chars().take(width).collect(),
        std::cmp::Ordering::Equal => suffix.to_owned(),
        std::cmp::Ordering::Greater => {
            let room = width - suffix_len - 1;
            let cut: String = text.chars().take(room).collect();
            let padding = width - cut.chars().count() - suffix_len;
            format!("{cut}{}{suffix}", " ".repeat(padding))
        }
    };
    let split = usize::try_from(u64::from(percent.min(100)) * width as u64 / 100).unwrap_or(0);
    let canvas = colors.color(Token::Canvas);
    let base = colors.color(Token::Text);
    let behind = if split > 0 { fill } else { canvas };
    let filled = Style::new().fg(readable(base, behind)).bg(fill);
    let empty = Style::new().fg(readable(base, canvas)).bg(canvas);
    let cells: Vec<char> = shown.chars().collect();
    let split = split.min(cells.len());
    let mut row = Vec::new();
    if split > 0 {
        row.push(word(cells[..split].iter().collect::<String>(), filled));
    }
    if split < cells.len() {
        row.push(word(cells[split..].iter().collect::<String>(), empty));
    }
    row
}

/// `text` where it reads against `behind`, by its contrast with it; else
/// black on a light one, white on a dark.
fn readable(text: Color, behind: Color) -> Color {
    let (lit, dark) = {
        let (one, two) = (luminance(text), luminance(behind));
        if one > two { (one, two) } else { (two, one) }
    };
    if (lit + 0.05) / (dark + 0.05) >= 3.0 {
        text
    } else if luminance(behind) > 0.5 {
        Color::Black
    } else {
        Color::White
    }
}

/// How light `color` is to the eye, 0 to 1; a colour not given as red,
/// green and blue counts as mid-grey.
fn luminance(color: Color) -> f64 {
    let Color::Rgb(red, green, blue) = color else {
        return 0.5;
    };
    let channel = |value: u8| {
        let value = f64::from(value) / 255.0;
        if value <= 0.039_28 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(red) + 0.7152 * channel(green) + 0.0722 * channel(blue)
}

/// A gauge on one row of `area`, in `token`'s colour.
fn gauge(
    buf: &mut Buffer,
    area: Rect,
    (label, said): (&str, &str),
    percent: Option<u32>,
    (token, colors): (Token, &Colors),
) {
    let row = gauge_row(
        area.width,
        (label, said),
        percent,
        (colors.color(token), colors),
    );
    draw_bits(
        buf,
        (area.x, area.y, area.width),
        &row,
        &mut Hits::default(),
        None,
    );
}

/// One line, cut to fit.
fn line(buf: &mut Buffer, area: Rect, pieces: &[Piece]) {
    draw_row(
        buf,
        (area.x, area.y, area.width),
        pieces,
        &mut Hits::default(),
        None,
    );
}

/// The lines of a text widget -- the story, a stream, Hydra's messages --
/// each numbered, oldest first; `None` for a widget that is not text.
#[must_use]
pub fn text_lines(widget: &Widget, seen: &Seen<'_>) -> Option<Vec<(u64, Line)>> {
    let colors = seen.colors;
    match widget {
        Widget::Story => Some(crate::story::lines(
            seen.story,
            colors,
            (seen.open, seen.hydra),
            hydra_ui::lines::Lines::default(),
        )),
        Widget::Stream(id) => {
            let kept = seen.story.streams.get(id);
            Some(kept.map_or_else(Vec::new, |kept| {
                let first = kept.heard.saturating_sub(kept.lines.len() as u64);
                kept.lines
                    .iter()
                    .enumerate()
                    .map(|(at, (_, runs))| (first + at as u64, runs_line(runs, colors)))
                    .collect()
            }))
        }
        Widget::Hydra => {
            let first = seen.story.told.saturating_sub(seen.story.said.len() as u64);
            Some(
                seen.story
                    .said
                    .iter()
                    .enumerate()
                    .map(|(at, said)| {
                        (
                            first + at as u64,
                            vec![Piece::new(said.clone(), colors.text(Token::Hydra))],
                        )
                    })
                    .collect(),
            )
        }
        _ => None,
    }
}

/// Draw `widget` in `area`, scrolled as `scroll` says when it is text; the
/// links and buttons it draws kept in `hits`; what it keeps between frames
/// in `kept`.
#[allow(
    clippy::too_many_lines,
    reason = "the catalog's table: one arm per kind; split, it would hide which kind draws how"
)]
pub fn draw(
    widget: &Widget,
    buf: &mut Buffer,
    area: Rect,
    (seen, hits): (&Seen<'_>, &mut Hits),
    (scroll, kept): (Scroll, Kept<'_>),
) -> Drawn {
    if area.width == 0 || area.height == 0 {
        return Drawn::default();
    }
    let colors = seen.colors;
    if let Some(lines) = text_lines(widget, seen) {
        // A followed character's story is never shown: no window mixes two
        // characters' text.
        let below = draw_lines(buf, area, &lines, scroll, hits, seen.linked());
        return Drawn { below };
    }
    let Kept { state, shared } = kept;
    let listed = |rows_of: Vec<Row>, buf: &mut Buffer, hits: &mut Hits, state: &mut State| {
        rows(buf, area, &rows_of, (seen, hits), state)
    };
    match widget {
        Widget::Health
        | Widget::Mana
        | Widget::Stamina
        | Widget::Spirit
        | Widget::FieldExperience
        | Widget::BloodPoints
        | Widget::Stance
        | Widget::Encumbrance
        | Widget::Mind
        | Widget::NextLevel
        | Widget::Pulse => character::gauges(widget, buf, area, seen),
        Widget::Roundtime | Widget::CastTime | Widget::Stun => {
            character::clocks(widget, buf, area, seen);
        }
        Widget::RightHand | Widget::LeftHand | Widget::Prepared => {
            character::hands(widget, buf, area, (seen, hits));
        }
        Widget::Aim => character::aim(buf, area, seen),
        Widget::Indicator(which) => character::indicator(buf, area, *which, seen),
        Widget::Statuses => character::statuses(buf, area, seen),
        Widget::Level
        | Widget::TrainingPoints
        | Widget::ConvertedTrainingPoints
        | Widget::Society
        | Widget::EncumbranceDetail
        | Widget::Lag => character::said(widget, buf, area, seen),
        Widget::ExperienceTotals | Widget::Resources | Widget::Objectives | Widget::WorldEvents => {
            return listed(
                character::listed(widget, seen, area.width),
                buf,
                hits,
                state,
            );
        }
        Widget::Compass => room::compass(buf, area, (seen, hits)),
        Widget::RoomTitle => room::title(buf, area, seen),
        Widget::Room => {
            let tags = room::tags(seen, &mut shared.looks);
            return listed(room::room(seen, tags), buf, hits, state);
        }
        Widget::RoomDescription => return listed(room::description(seen), buf, hits, state),
        Widget::Exits => room::exits(buf, area, (seen, hits)),
        Widget::Creatures => {
            let tags = room::tags(seen, &mut shared.looks);
            return listed(room::targets(seen, tags), buf, hits, state);
        }
        Widget::Npcs | Widget::Objects => {
            let tags = room::tags(seen, &mut shared.looks);
            return listed(room::listed(widget, seen, tags), buf, hits, state);
        }
        Widget::Players => return listed(room::players(seen), buf, hits, state),
        Widget::Combat => return listed(room::combat(seen), buf, hits, state),
        Widget::Effects(category) => {
            return listed(effects::list(*category, seen, area.width), buf, hits, state);
        }
        Widget::Missing => return listed(effects::missing(seen), buf, hits, state),
        Widget::Timers => return listed(effects::timers(seen, area.width), buf, hits, state),
        Widget::Quick => return listed(bars::quick(seen), buf, hits, state),
        Widget::Hotbar => return listed(bars::hotbar(seen, state, area.width), buf, hits, state),
        Widget::Containers => {
            let rows = containers::containers(seen, state)
                .unwrap_or_else(|| lists::containers(seen, state));
            return listed(rows, buf, hits, state);
        }
        Widget::Reserve => return listed(lists::reserve(seen), buf, hits, state),
        Widget::Spellbook => return listed(lists::spellbook(seen), buf, hits, state),
        Widget::Inventory => {
            return listed(
                inventory::inventory(seen, state, area.width),
                buf,
                hits,
                state,
            );
        }
        Widget::Trainer => {
            return listed(trainer::trainer(seen, state, area.width), buf, hits, state);
        }
        Widget::Bestiary => return listed(bestiary::bestiary(seen, state), buf, hits, state),
        Widget::Dialog(id) => {
            return listed(dialog::dialog(seen, id, area.width), buf, hits, state);
        }
        Widget::GameState => {
            let print = printed::print(seen, &mut shared.prints);
            return listed(printed::game_state(seen, state, print), buf, hits, state);
        }
        Widget::Field(path) => {
            let print = printed::print(seen, &mut shared.prints);
            printed::field(buf, area, seen, (path, print));
        }
        Widget::Travel => return listed(travel::travel(seen), buf, hits, state),
        Widget::Minimap => minimap::draw(
            buf,
            area,
            (seen, hits),
            (state, &mut shared.followers, &mut shared.map),
        ),
        Widget::Injuries => return injuries::draw(buf, area, (seen, hits), state),
        // The doll beside the day's numbers, and the enhancive timers, are
        // the window's for now.
        Widget::Uberbar | Widget::EnhanciveTimers => line(
            buf,
            area,
            &[Piece::new("Not in the terminal yet.", colors.muted())],
        ),
        Widget::Hunt => line(
            buf,
            area,
            &[Piece::new("Not in Hydra yet.", colors.muted())],
        ),
        Widget::Card(_) => line(
            buf,
            area,
            &[Piece::new("Drawn on the hub's cards", colors.muted())],
        ),
        // The stack's orb and rings as the four bars, one under another.
        Widget::Vitals => {
            let vitals = [
                Widget::Health,
                Widget::Mana,
                Widget::Stamina,
                Widget::Spirit,
            ];
            for (at, vital) in (0..area.height).zip(vitals.iter()) {
                let row = Rect::new(area.x, area.y + at, area.width, 1);
                character::gauges(vital, buf, row, seen);
            }
        }
        Widget::EbonGateMerchants | Widget::Notes | Widget::Chip | Widget::CustomIndicator => {
            line(
                buf,
                area,
                &[Piece::new("Shown in the windows", colors.muted())],
            );
        }
        Widget::Input | Widget::Story | Widget::Stream(_) | Widget::Hydra => {}
    }
    Drawn::default()
}

/// What a button pressed asks of the screen.
#[derive(Debug)]
pub enum Pressed {
    /// Nothing more: the widget changed what it shows.
    Done,
    /// A line sent as if typed in the command line: Hydra's and Lich's
    /// commands as well as the game's.
    Typed(String),
    /// One of Hydra's own commands, its command symbol put before it.
    Hydra(String),
    /// A hotbar's button, by its bar's name and its id: the chain it runs.
    Hotbar(String, String),
    /// A line sent to the game without its echo: a quick bar switched, an
    /// item dragged.
    Quietly(String),
    /// Text for the terminal to copy.
    Copy(String),
    /// Something to show over the screen.
    Open(Box<dyn Overlay>),
}

/// The button `press` (after [`PRESS`]) of the widget keeping `state`
/// pressed, on `seat`'s screen: what it changed, and what it asks.
pub fn press(press: &str, state: &mut State, (seat, context): (&Seat, &Context)) -> Pressed {
    let (verb, rest) = press.split_once(':').unwrap_or((press, ""));
    match verb {
        "typed" => return Pressed::Typed(rest.to_owned()),
        "hotbar" => {
            if let Some((bar, button)) = rest.split_once(bars::HOTBAR_APART) {
                return Pressed::Hotbar(bar.to_owned(), button.to_owned());
            }
        }
        "hydra" => return Pressed::Hydra(rest.to_owned()),
        "quiet" => return Pressed::Quietly(rest.to_owned()),
        "toggle" => {
            if !state.open.remove(rest) {
                state.open.insert(rest.to_owned());
            }
        }
        "page" => {
            state.page = rest.parse().unwrap_or(0);
            state.scroll = 0;
        }
        "zoom" => state.zoom = minimap::zoomed(state.zoom, rest == "in"),
        "ask" => {
            return Pressed::Open(Box::new(ask::Question::new(rest, Arc::clone(&state.typed))));
        }
        "say" => {
            *state.typed.lock().unwrap_or_else(PoisonError::into_inner) = Some(rest.to_owned());
        }
        "copy" => {
            let found = rest
                .parse::<u32>()
                .ok()
                .and_then(|id| crate::seat::find(&context.sessions.seats(), id).cloned());
            if let Some(snapshot) = found.and_then(|seat| seat.snapshot()) {
                return Pressed::Copy(format!("{:#?}", snapshot.state));
            }
        }
        containers::VERB => return containers::press(rest, state, (seat, &context.data)),
        verb if inventory::VERBS.contains(&verb) => return inventory::press(verb, rest, state),
        verb if trainer::VERBS.contains(&verb) => {
            trainer::press(verb, rest, state, (seat, context));
        }
        _ => {}
    }
    Pressed::Done
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::text::plain;

    /// A bar fills its width as its percent says, by eighths of a cell.
    #[test]
    fn a_bar_fills_by_eighths() {
        let colors = Colors::default();
        assert_eq!(plain(&bar(4, 50, Token::Health, &colors)), "██  ");
        let some = plain(&bar(4, 30, Token::Health, &colors));
        assert_eq!(some.chars().count(), 4);
        assert!(some.starts_with('█'));
        assert_eq!(plain(&bar(4, 100, Token::Health, &colors)), "████");
        assert_eq!(plain(&bar(4, 0, Token::Health, &colors)), "    ");
    }

    /// A button stays itself across a wrap, its press with it, never joined
    /// to the words beside it drawn alike.
    #[test]
    fn a_button_keeps_its_press_across_a_wrap() {
        let colors = Colors::default();
        let row = vec![
            word("Load the trainer ", colors.canvas()),
            button("Here", colors.canvas(), "say:here"),
            button("Undead", colors.canvas(), "say:undead"),
        ];
        let rows = wrapped(&row, 12);
        let presses: Vec<(String, Option<String>)> = rows
            .iter()
            .flatten()
            .map(|bit| (bit.piece.text.clone(), bit.press.clone()))
            .filter(|(text, _)| !text.trim().is_empty())
            .collect();
        assert!(presses.contains(&("Here".to_owned(), Some("say:here".to_owned()))));
        assert!(presses.contains(&("Undead".to_owned(), Some("say:undead".to_owned()))));
        assert!(rows.iter().flatten().all(|bit| bit.piece.link.is_none()));
    }

    /// Rows taller than their window scroll; a button drawn is found by a
    /// click as the widget's own.
    #[test]
    fn rows_scroll_and_their_buttons_are_found() {
        let colors = Colors::default();
        let story = Story::default();
        let seen = seen_of(&story, None, &colors);
        let all: Vec<Row> = (0..10)
            .map(|n| {
                vec![button(
                    format!("row {n}"),
                    colors.canvas(),
                    format!("page:{n}"),
                )]
            })
            .collect();
        let area = Rect::new(0, 0, 10, 3);
        let mut buf = Buffer::empty(area);
        let mut hits = Hits::default();
        let mut state = State {
            scroll: 4,
            ..State::default()
        };
        let drawn = rows(&mut buf, area, &all, (&seen, &mut hits), &mut state);
        assert_eq!(drawn.below, 3);
        assert_eq!(row_text(&buf, 0), "row 4");
        assert_eq!(
            hits.at(1, 0),
            Some(&Target::Button(format!("{PRESS}page:4")))
        );
        state.scroll = 99;
        let drawn = rows(
            &mut buf,
            area,
            &all,
            (&seen, &mut Hits::default()),
            &mut state,
        );
        assert_eq!(
            (state.scroll, drawn.below),
            (7, 0),
            "no further than the last"
        );
    }

    /// A page pressed is shown from its top; a branch toggled opens and
    /// shuts; a question opens over the screen.
    #[test]
    fn a_press_changes_what_the_widget_keeps() {
        let (seat, _typed) = Seat::idle(1, "Ashryn");
        let runtime = tokio::runtime::Runtime::new().expect("a runtime");
        let context = Context {
            sessions: hydra_board::Sessions::default(),
            runtime: runtime.handle().clone(),
            data: std::env::temp_dir(),
        };
        let mut state = State {
            scroll: 5,
            ..State::default()
        };
        assert!(matches!(
            press("page:2", &mut state, (&seat, &context)),
            Pressed::Done
        ));
        assert_eq!((state.page, state.scroll), (2, 0));
        press("toggle:706", &mut state, (&seat, &context));
        assert!(state.open.contains("706"));
        press("toggle:706", &mut state, (&seat, &context));
        assert!(state.open.is_empty());
        assert!(matches!(
            press("typed:goals", &mut state, (&seat, &context)),
            Pressed::Typed(line) if line == "goals"
        ));
        assert!(matches!(
            press("ask:Ask the bestiary", &mut state, (&seat, &context)),
            Pressed::Open(_)
        ));
        press("say:here", &mut state, (&seat, &context));
        assert_eq!(state.take_typed().as_deref(), Some("here"));
    }

    /// What a test draws from: `story`, `snapshot`, the window's own.
    pub(crate) fn seen_of<'a>(
        story: &'a Story,
        snapshot: Option<&'a Snapshot>,
        colors: &'a Colors,
    ) -> Seen<'a> {
        Seen {
            seat: 1,
            own: true,
            who: None,
            story,
            snapshot,
            colors,
            open: &[],
            hydra: false,
            seated: None,
            times: crate::layout::vellum_schema::TimeFormat::default(),
        }
    }

    /// Row `y` of `buf`'s text, trailing spaces off.
    pub(crate) fn row_text(buf: &Buffer, y: u16) -> String {
        let area = buf.area;
        (area.x..area.x + area.width)
            .map(|x| buf[(x, y)].symbol().to_owned())
            .collect::<String>()
            .trim_end()
            .to_owned()
    }

    /// Every row of `buf`'s text, trailing spaces off.
    pub(crate) fn text_of(buf: &Buffer) -> Vec<String> {
        let area = buf.area;
        (area.y..area.y + area.height)
            .map(|y| row_text(buf, y))
            .collect()
    }

    /// `widget` drawn for `seen` in an area `width` by `height`: its text,
    /// and its clicks.
    pub(crate) fn drawn(
        widget: &Widget,
        seen: &Seen<'_>,
        (width, height): (u16, u16),
    ) -> (Vec<String>, Hits) {
        let area = Rect::new(0, 0, width, height);
        let mut buf = Buffer::empty(area);
        let mut hits = Hits::default();
        let mut states = States::default();
        draw(
            widget,
            &mut buf,
            area,
            (seen, &mut hits),
            (Scroll::default(), states.of((0, 0))),
        );
        (text_of(&buf), hits)
    }
}
