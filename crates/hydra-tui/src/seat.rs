//! One character's screen: its story, a line of how it is, and its command
//! line. What was typed is sent as the windows send it; the arrows walk the
//! history; Page Up and Page Down, or the wheel, scroll the story back.
//!
//! A link clicked does what the windows do: a command link sends its
//! command; an object link whose `coord=` names a command sends that; any
//! other asks the game for the object's menu, `_menu #<id> <n>`, sent
//! without an echo, and the menu it answers with shows over the screen
//! (`hydra_ui::object_menu`); a web address is opened by the terminal.

use std::sync::Arc;
use std::time::{Duration, Instant};

use hydra_board::Seat;
use hydra_session::{Notice, NoticeKind, Snapshot};
use hydra_ui::RunLink;
use hydra_ui::history::History;
use hydra_ui::theme::Token;
use hydra_ui::{PlayView, Shown, link_command, object_menu};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::Context;
use crate::edit::{Edited, LineEdit};
use crate::hits::Hits;
use crate::menu::{Entry, Menu};
use crate::text::{Piece, Scroll, draw_lines, draw_row};
use crate::theme::Colors;
use crate::wire::{Down, Key, Mods};

/// How long an object's menu is waited for.
const MENU_WAIT: Duration = Duration::from_secs(10);

/// The eighths of a cell a bar fills, from one to all.
const EIGHTHS: [&str; 8] = ["▏", "▎", "▍", "▌", "▋", "▊", "▉", "█"];

/// An object's menu asked of the game, until it answers.
#[derive(Debug)]
struct Asking {
    /// The request's number, which the answer carries as its `id`.
    number: u32,
    /// The object's id and noun.
    exist: String,
    noun: String,
    /// Where the click was.
    at: Option<(u16, u16)>,
    /// The connection it was asked on.
    generation: Option<hydra_session::Generation>,
    /// The answers the story had heard when it was asked.
    after: Option<u64>,
    /// When it was asked.
    since: Instant,
}

/// What a character's screen asks of the app.
#[derive(Debug, Default)]
pub struct Asked {
    /// Lines for the terminal: a link to open, text to copy.
    pub down: Vec<Down>,
    /// An object's menu, answered, to show.
    pub menu: Option<Menu<String>>,
}

/// One character's screen, as one terminal keeps it.
#[derive(Debug)]
pub struct SeatScreen {
    /// The seat's number.
    pub id: u32,
    /// What is being typed.
    pub input: LineEdit,
    /// What was typed before.
    pub history: History,
    /// Where the story is scrolled.
    pub scroll: Scroll,
    /// The story's lines below what is shown, last drawn.
    below: usize,
    /// How tall the story was last drawn, for a page's scroll.
    page: u16,
    /// An object's menu asked for.
    asking: Option<Asking>,
    /// Menus asked on this screen, for each request's number.
    menus_asked: u32,
}

impl SeatScreen {
    /// The screen of seat `id`.
    #[must_use]
    pub fn new(id: u32) -> Self {
        Self {
            id,
            input: LineEdit::default(),
            history: History::default(),
            scroll: Scroll::default(),
            below: 0,
            page: 10,
            asking: None,
            menus_asked: 0,
        }
    }

    /// Send what is typed: Hydra's own, a script's or the game's, as the
    /// windows send it.
    fn enter(&mut self, seat: &Seat) {
        let mut typed = self.input.take();
        let Some(line) = self.history.enter(&mut typed) else {
            return;
        };
        self.scroll.bottom();
        // `goals` is the trainer's; `goals web`, the browser's.
        let (line, asked) = hydra_board::trainer::typed(&line);
        if let Some(asked) = asked {
            seat.ask_goals(asked);
        }
        seat.send(&line);
    }

    /// `key` pressed on this screen: whether it was taken.
    pub fn key(&mut self, key: &Key, seat: &Seat) -> bool {
        let plain = key.mods == Mods::default();
        match key.name.as_str() {
            "Enter" | "NumpadEnter" if !key.mods.commands() => {
                self.enter(seat);
                true
            }
            "ArrowUp" if plain => {
                self.input.change(|text| self.history.walk(true, text));
                true
            }
            "ArrowDown" if plain => {
                self.input.change(|text| self.history.walk(false, text));
                true
            }
            "PageUp" => {
                let story = seat.story();
                let span = (story.dropped, story.dropped + story.lines.len() as u64);
                drop(story);
                self.scroll
                    .back(u64::from(self.page.saturating_sub(1).max(1)), span);
                true
            }
            "PageDown" => {
                let last = {
                    let story = seat.story();
                    story.dropped + story.lines.len() as u64
                };
                self.scroll
                    .forward(u64::from(self.page.saturating_sub(1).max(1)), last);
                true
            }
            "End" if key.mods.has(Mods::CTRL) => {
                self.scroll.bottom();
                true
            }
            "Home" if key.mods.has(Mods::CTRL) => {
                let first = seat.story().dropped;
                self.scroll.top(first);
                true
            }
            "Escape" => {
                if self.scroll.following() {
                    self.input.take();
                    self.history.reset();
                } else {
                    self.scroll.bottom();
                }
                true
            }
            _ => match self.input.key(key) {
                Edited::Changed => {
                    self.history.reset();
                    true
                }
                Edited::Moved => true,
                Edited::Not => false,
            },
        }
    }

    /// The wheel turned on the story: back (`up`) or forward three lines.
    pub fn wheel(&mut self, up: bool, seat: &Seat) {
        let story = seat.story();
        let (first, last) = (story.dropped, story.dropped + story.lines.len() as u64);
        drop(story);
        if up {
            self.scroll.back(3, (first, last));
        } else {
            self.scroll.forward(3, last);
        }
    }

    /// Text pasted: typed into the command line, each line break a space.
    pub fn paste(&mut self, text: &str) {
        self.input.insert(text);
    }

    /// `link`, clicked at `at` in this character's text, done.
    pub fn clicked(
        &mut self,
        link: RunLink,
        at: Option<(u16, u16)>,
        seat: &Seat,
        context: &Context,
        remote: bool,
    ) -> Asked {
        let snapshot = seat.snapshot();
        let state = snapshot.as_ref().map(|snapshot| &snapshot.state);
        let mut asked = Asked::default();
        match link {
            RunLink::Command { command } => from_game(seat, &command, context),
            RunLink::Url { href } => {
                if remote {
                    let said = Notice::line(
                        NoticeKind::Info,
                        format!("A link, to open on your own computer: {href}"),
                    );
                    seat.story().push(Shown::Said(said.answering()));
                } else {
                    asked.down.push(Down::OpenUrl(href));
                }
            }
            RunLink::Object { exist, noun, coord } => {
                if let Some(command) = coord
                    .as_deref()
                    .and_then(|coord| link_command(coord, (&exist, &noun), state))
                {
                    from_game(seat, &command, context);
                    return asked;
                }
                self.menus_asked = self.menus_asked.wrapping_add(1);
                let number = self.menus_asked;
                seat.send(&format!("_menu #{exist} {number}"));
                self.asking = Some(Asking {
                    number,
                    exist,
                    noun,
                    at,
                    generation: snapshot.as_ref().map(|snapshot| snapshot.generation),
                    after: seat.story().menu.as_ref().map(|(count, _)| *count),
                    since: Instant::now(),
                });
            }
        }
        asked
    }

    /// An object's menu the game has answered since it was asked, to show;
    /// one never answered is given up.
    pub fn answered(&mut self, seat: &Seat, now: Instant) -> Option<Menu<String>> {
        let asking = self.asking.as_ref()?;
        let snapshot = seat.snapshot();
        if snapshot.as_ref().map(|snapshot| snapshot.generation) != asking.generation
            || now.saturating_duration_since(asking.since) > MENU_WAIT
        {
            self.asking = None;
            return None;
        }
        let number = asking.number.to_string();
        let story = seat.story();
        let (_, menu) = story
            .menu
            .as_ref()
            .filter(|(count, menu)| Some(*count) > asking.after && menu.id == number)?;
        let state = snapshot.as_ref().map(|snapshot| &snapshot.state);
        let groups = object_menu(menu, (&asking.exist, &asking.noun), state);
        let mut entries = Vec::new();
        for group in groups {
            if !group.under.is_empty() {
                entries.push(Entry::heading(group.under.join(" › ")));
            }
            for entry in group.entries {
                entries.push(match entry.command {
                    Some(command) => Entry::new(entry.label, command),
                    None => Entry::dim(entry.label),
                });
            }
        }
        let shown = Menu::new(asking.noun.clone(), entries, asking.at);
        drop(story);
        self.asking = None;
        Some(shown)
    }

    /// Whether an object's menu is waited for.
    #[must_use]
    pub const fn waiting(&self) -> bool {
        self.asking.is_some()
    }

    /// Draw the screen in `area`: the story, the status line and the
    /// command line. Where the cursor goes.
    pub fn draw(
        &mut self,
        buf: &mut Buffer,
        area: Rect,
        seat: &Seat,
        (colors, hits): (&Colors, &mut Hits),
    ) -> Option<(u16, u16)> {
        if area.height < 3 {
            return None;
        }
        let story_area = Rect::new(area.x, area.y, area.width, area.height - 2);
        let status_area = Rect::new(area.x, area.y + area.height - 2, area.width, 1);
        let input_area = Rect::new(area.x, area.y + area.height - 1, area.width, 1);
        let lines = crate::story::lines(&seat.story(), colors);
        self.page = story_area.height;
        self.below = draw_lines(buf, story_area, &lines, self.scroll, hits, Some(self.id));
        let snapshot = seat.snapshot();
        status(
            buf,
            status_area,
            seat,
            snapshot.as_deref(),
            colors,
            self.below,
        );
        Some(self.input_line(buf, input_area, seat, colors))
    }

    /// The command line: its prompt, and what is typed. Where the cursor
    /// goes.
    fn input_line(&self, buf: &mut Buffer, area: Rect, seat: &Seat, colors: &Colors) -> (u16, u16) {
        buf.set_style(
            area,
            colors.text(Token::Text).bg(colors.color(Token::Inset)),
        );
        let prompt = format!("{} › ", seat.name);
        let prompt_style = colors.text(Token::Accent).bg(colors.color(Token::Inset));
        let took = draw_row(
            buf,
            (area.x, area.y, area.width),
            &[Piece::new(prompt, prompt_style)],
            &mut Hits::default(),
            None,
        );
        let width = area.width.saturating_sub(took + 1);
        let (shown, at) = self.input.shown(usize::from(width));
        let style = colors.text(Token::Text).bg(colors.color(Token::Inset));
        draw_row(
            buf,
            (area.x + took, area.y, width),
            &[Piece::new(shown, style)],
            &mut Hits::default(),
            None,
        );
        let at = u16::try_from(at).unwrap_or(0);
        (area.x + took + at, area.y)
    }

    /// When the screen needs drawing again with nothing new from the game:
    /// soon in roundtime, whose bar runs; at the next whole second, for the
    /// clocks; or while a menu is waited for.
    #[must_use]
    pub fn due(&self, seat: &Seat) -> Duration {
        let snapshot = seat.snapshot();
        let state = snapshot.as_ref().map(|snapshot| &snapshot.state);
        if state.and_then(hydra_model::GameState::in_roundtime) == Some(true) || self.waiting() {
            return Duration::from_millis(200);
        }
        state
            .and_then(hydra_model::GameState::until_next_second)
            .unwrap_or(Duration::from_secs(1))
    }
}

/// A line from the game -- a link's command -- checked and sent: never one
/// marked as Hydra's or Lich's.
fn from_game(seat: &Seat, line: &str, context: &Context) {
    let symbols = seat.symbols(&context.data);
    match hydra_ui::game_line(line, symbols) {
        Ok(line) => seat.send(line),
        Err(why) => {
            let said = Notice::line(NoticeKind::Warn, format!("Not sent: {why}"));
            seat.story().push(Shown::Said(said.answering()));
        }
    }
}

/// A bar `width` cells wide, `percent` full, in `token`'s colour.
#[must_use]
pub fn bar(width: u16, percent: u32, token: Token, colors: &Colors) -> Vec<Piece> {
    let width = u32::from(width);
    let eighths = (percent.min(100) * width * 8 + 50) / 100;
    let (whole, part) = (eighths / 8, eighths % 8);
    let filled = colors.text(token).bg(colors.color(Token::Inset));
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

/// The status line: the character and how it is connected, its vitals as
/// short bars, its roundtime and cast time, and the room; and how many lines
/// are below while the story is scrolled back.
fn status(
    buf: &mut Buffer,
    area: Rect,
    seat: &Seat,
    snapshot: Option<&Snapshot>,
    colors: &Colors,
    below: usize,
) {
    buf.set_style(
        area,
        colors.text(Token::Text).bg(colors.color(Token::Surface)),
    );
    let on = |token: Token| colors.text(token).bg(colors.color(Token::Surface));
    let (said, token) = hydra_board::connection(seat.lifecycle());
    let mut pieces = vec![
        Piece::new(format!(" {} ", seat.name), on(Token::Accent)),
        Piece::new(format!("{said} "), on(token)),
    ];
    if let Some(snapshot) = snapshot {
        let state = &snapshot.state;
        let view = PlayView::project(state, seat.lifecycle(), state.game_time_now());
        for (vital, token) in
            view.vitals
                .iter()
                .zip([Token::Health, Token::Mana, Token::Stamina, Token::Spirit])
        {
            let Some(amount) = &vital.vital else {
                continue;
            };
            let label: String = vital.label.chars().take(2).collect();
            pieces.push(Piece::new(format!("│ {label} "), on(Token::Muted)));
            pieces.extend(bar(6, amount.percent, token, colors));
            let number = amount.current.map_or_else(
                || format!(" {}%", amount.percent),
                |current| format!(" {current}"),
            );
            pieces.push(Piece::new(format!("{number} "), on(Token::Text)));
        }
        if let Some(rt) = view.roundtime.filter(|left| *left > 0) {
            pieces.push(Piece::new(format!("│ RT {rt} "), on(Token::Warning)));
        }
        if let Some(ct) = view.casttime.filter(|left| *left > 0) {
            pieces.push(Piece::new(format!("│ CT {ct} "), on(Token::Mana)));
        }
        if let Some(title) = &view.room.title {
            pieces.push(Piece::new(format!("│ {title} "), on(Token::RoomName)));
        }
    }
    if below > 0 {
        pieces.push(Piece::new(
            format!("│ ↓ {below} more (Esc) "),
            on(Token::Warning),
        ));
    }
    draw_row(
        buf,
        (area.x, area.y, area.width),
        &pieces,
        &mut Hits::default(),
        None,
    );
}

/// The seat of number `id` among `seats`.
#[must_use]
pub fn find(seats: &[Arc<Seat>], id: u32) -> Option<&Arc<Seat>> {
    seats.iter().find(|seat| seat.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::plain;

    /// A bar fills its width as its percent says, by eighths of a cell.
    #[test]
    fn a_bar_fills_by_eighths() {
        let colors = Colors::default();
        let half = plain(&bar(4, 50, Token::Health, &colors));
        assert_eq!(half, "██  ");
        let some = plain(&bar(4, 30, Token::Health, &colors));
        assert_eq!(some.chars().count(), 4);
        assert!(some.starts_with('█'));
        assert_eq!(plain(&bar(4, 100, Token::Health, &colors)), "████");
        assert_eq!(plain(&bar(4, 0, Token::Health, &colors)), "    ");
    }

    /// What is typed is sent and kept in the history; the arrows walk it.
    #[test]
    fn what_is_typed_is_sent_and_walked() {
        let (seat, mut typed) = Seat::idle(1, "Ashryn");
        let mut screen = SeatScreen::new(1);
        for c in "look".chars() {
            screen.key(&Key::typing(c), &seat);
        }
        screen.key(&Key::named("Enter"), &seat);
        assert_eq!(typed.try_recv().ok().as_deref(), Some("look"));
        assert!(screen.input.is_empty());
        screen.key(&Key::named("ArrowUp"), &seat);
        assert_eq!(screen.input.text(), "look");
    }
}
