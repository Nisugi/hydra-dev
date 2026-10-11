//! One terminal's screen: the hub, or a character's; the bar at the foot
//! that names every character and goes between them; and a menu over either
//! when one is open.
//!
//! Keys everywhere: Ctrl+Q leaves, the characters playing on; Alt+0 the
//! hub, Alt+1 to Alt+9 the characters in the bar's order; Ctrl+Page Up and
//! Ctrl+Page Down the one before and after.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use hydra_board::Glance;
use hydra_ui::theme::Token;
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::Context;
use crate::hits::{Hits, Target};
use crate::hub::HubScreen;
use crate::menu::{Done, Menu};
use crate::seat::SeatScreen;
use crate::text::{Piece, draw_row};
use crate::theme::Colors;
use crate::wire::{Button, Down, Key, Mods, Mouse, MouseKind, Up};

/// How long what Hydra told is shown at the foot.
const TOLD_FOR: Duration = Duration::from_secs(10);

/// Which screen is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    /// The hub.
    Hub,
    /// The character seated as this number.
    Seat(u32),
}

/// A menu showing, and whose: a character's object menu sends what is
/// chosen on that character.
#[derive(Debug)]
struct Showing {
    seat: u32,
    menu: Menu<String>,
}

/// One terminal's screen and everything it keeps.
#[derive(Debug)]
pub struct App {
    context: Context,
    /// The terminal is on another computer.
    remote: bool,
    /// The screen shown.
    pub screen: Screen,
    /// The character to show once it is seated: one this terminal was
    /// opened on, or started from it, by its roster name.
    awaited: Option<String>,
    hub: HubScreen,
    seats: BTreeMap<u32, SeatScreen>,
    menu: Option<Showing>,
    hits: Hits,
    /// What to send the terminal besides the frame.
    out: Vec<Down>,
    /// Ctrl+Q was pressed: the terminal leaves.
    leaving: bool,
    /// The number of the last thing Hydra told that this screen has shown.
    told_seen: u64,
    /// What Hydra told last, and when, while it is shown.
    told: Option<(Instant, String)>,
    /// The colours drawn in.
    colors: Colors,
}

impl App {
    /// A screen for a terminal over `context`, opened on the character
    /// named `seat` (`GAME:Name`) when one is; `remote` when the terminal
    /// is on another computer.
    #[must_use]
    pub fn new(context: Context, seat: Option<String>, remote: bool) -> Self {
        let mut app = Self {
            context,
            remote,
            screen: Screen::Hub,
            awaited: seat,
            hub: HubScreen::default(),
            seats: BTreeMap::new(),
            menu: None,
            hits: Hits::default(),
            out: Vec::new(),
            leaving: false,
            told_seen: 0,
            told: None,
            colors: Colors::default(),
        };
        // What was told before this terminal came is not news to it.
        app.told_seen = app.context.sessions.told_since(0).0;
        app.find_awaited(&app.context.sessions.seats());
        app
    }

    /// Whether the terminal is leaving.
    #[must_use]
    pub const fn leaving(&self) -> bool {
        self.leaving
    }

    /// What to send the terminal besides the frame, taken.
    pub fn take_out(&mut self) -> Vec<Down> {
        std::mem::take(&mut self.out)
    }

    /// Show the character awaited, once it is seated.
    fn find_awaited(&mut self, seats: &[std::sync::Arc<hydra_board::Seat>]) {
        let Some(awaited) = &self.awaited else {
            return;
        };
        let found = seats.iter().find(|seat| {
            let name = crate::hub::roster_name(&seat.game, &seat.name);
            name.eq_ignore_ascii_case(awaited) || seat.name.eq_ignore_ascii_case(awaited)
        });
        if let Some(seat) = found {
            self.screen = Screen::Seat(seat.id);
            self.awaited = None;
        }
    }

    /// This screen's state for seat `id`.
    fn seat_screen(&mut self, id: u32) -> &mut SeatScreen {
        self.seats.entry(id).or_insert_with(|| SeatScreen::new(id))
    }

    /// What the terminal said, done.
    pub fn up(&mut self, up: Up) {
        match up {
            Up::Key(key) => self.key(&key),
            Up::Paste(text) => {
                if let Screen::Seat(id) = self.screen {
                    self.seat_screen(id).paste(&text);
                }
            }
            Up::Mouse(mouse) => self.mouse(mouse),
            Up::Bye => self.leaving = true,
            Up::Hello { .. } | Up::Resize { .. } | Up::Focus(_) => {}
        }
    }

    /// Show the screen at `step` from the one shown, among the hub and the
    /// characters in the bar's order.
    fn step_screen(&mut self, forward: bool) {
        let mut screens = vec![Screen::Hub];
        screens.extend(
            self.context
                .sessions
                .seats()
                .iter()
                .map(|seat| Screen::Seat(seat.id)),
        );
        let at = screens
            .iter()
            .position(|screen| *screen == self.screen)
            .unwrap_or(0);
        let count = screens.len();
        let next = if forward {
            (at + 1) % count
        } else {
            (at + count - 1) % count
        };
        self.screen = screens[next];
    }

    /// A key pressed.
    fn key(&mut self, key: &Key) {
        if let Some(showing) = &mut self.menu {
            match showing.menu.key(key) {
                Done::Chose(command) => {
                    let seat = showing.seat;
                    self.menu = None;
                    self.send_from_game(seat, &command);
                }
                Done::Closed => self.menu = None,
                Done::Open => {}
            }
            return;
        }
        let ctrl = key.mods == Mods(Mods::CTRL);
        let alt = key.mods == Mods(Mods::ALT);
        match key.name.as_str() {
            "KeyQ" if ctrl => {
                self.leaving = true;
                return;
            }
            "PageUp" if ctrl => {
                self.step_screen(false);
                return;
            }
            "PageDown" if ctrl => {
                self.step_screen(true);
                return;
            }
            name if alt && name.starts_with("Digit") => {
                let n: usize = name["Digit".len()..].parse().unwrap_or(0);
                if n == 0 {
                    self.screen = Screen::Hub;
                } else if let Some(seat) = self.context.sessions.seats().get(n - 1) {
                    self.screen = Screen::Seat(seat.id);
                }
                return;
            }
            _ => {}
        }
        match self.screen {
            Screen::Hub => {
                let glance = self.context.sessions.glance(Instant::now());
                match self.hub.key(key, &glance) {
                    Some(crate::hub::Asked::Show(id)) => self.screen = Screen::Seat(id),
                    Some(crate::hub::Asked::Ask(request)) => {
                        if let hydra_ui::HubRequest::Add(name) = &request {
                            self.awaited = Some(name.clone());
                        }
                        self.context.sessions.ask(request, &self.context.runtime);
                    }
                    Some(crate::hub::Asked::Tell(said)) => {
                        self.told = Some((Instant::now(), said));
                    }
                    None => {}
                }
            }
            Screen::Seat(id) => {
                let Some(seat) = crate::seat::find(&self.context.sessions.seats(), id).cloned()
                else {
                    self.screen = Screen::Hub;
                    return;
                };
                self.seat_screen(id).key(key, &seat);
            }
        }
    }

    /// The mouse.
    fn mouse(&mut self, mouse: Mouse) {
        let (col, row) = (mouse.col, mouse.row);
        if let Some(showing) = &mut self.menu {
            if mouse.kind == MouseKind::Down(Button::Left) {
                match showing.menu.click(col, row) {
                    Done::Chose(command) => {
                        let seat = showing.seat;
                        self.menu = None;
                        self.send_from_game(seat, &command);
                    }
                    Done::Closed => self.menu = None,
                    Done::Open => {}
                }
            }
            return;
        }
        match mouse.kind {
            MouseKind::ScrollUp | MouseKind::ScrollDown => {
                if let Screen::Seat(id) = self.screen
                    && let Some(seat) =
                        crate::seat::find(&self.context.sessions.seats(), id).cloned()
                {
                    self.seat_screen(id)
                        .wheel(mouse.kind == MouseKind::ScrollUp, &seat);
                }
            }
            MouseKind::Down(Button::Left) => match self.hits.at(col, row).cloned() {
                Some(Target::Link { seat, link }) => {
                    let Some(found) =
                        crate::seat::find(&self.context.sessions.seats(), seat).cloned()
                    else {
                        return;
                    };
                    let (context, remote) = (self.context.clone(), self.remote);
                    let asked = self.seat_screen(seat).clicked(
                        link,
                        Some((col, row + 1)),
                        &found,
                        &context,
                        remote,
                    );
                    self.out.extend(asked.down);
                }
                Some(Target::Seat(id)) => {
                    if self.screen == Screen::Hub
                        && self.hub.tab == crate::hub::Tab::Live
                        && let Some(at) = self
                            .context
                            .sessions
                            .seats()
                            .iter()
                            .position(|seat| seat.id == id)
                        && self.hub.chosen != at
                    {
                        self.hub.chosen = at;
                    } else {
                        self.screen = Screen::Seat(id);
                    }
                }
                Some(Target::Hub) => self.screen = Screen::Hub,
                _ => {}
            },
            _ => {}
        }
    }

    /// `line`, chosen from a game's menu or link, sent on seat `id` as one
    /// from the game is.
    fn send_from_game(&self, id: u32, line: &str) {
        let Some(seat) = crate::seat::find(&self.context.sessions.seats(), id).cloned() else {
            return;
        };
        let symbols = seat.symbols(&self.context.data);
        match hydra_ui::game_line(line, symbols) {
            Ok(line) => seat.send(line),
            Err(why) => {
                let said = hydra_session::Notice::line(
                    hydra_session::NoticeKind::Warn,
                    format!("Not sent: {why}"),
                );
                seat.story().push(hydra_ui::Shown::Said(said.answering()));
            }
        }
    }

    /// What is new on the board: what Hydra told, a character awaited now
    /// seated, an object's menu answered.
    fn catch_up(&mut self, glance: &Glance, now: Instant) {
        let (seen, told) = self.context.sessions.told_since(self.told_seen);
        self.told_seen = seen;
        if let Some(said) = told.into_iter().last() {
            self.told = Some((now, said));
        }
        if let Some(said) = &glance.said
            && self.told.as_ref().is_none_or(|(_, told)| told != said)
        {
            self.told = Some((now, said.clone()));
        }
        self.find_awaited(&glance.seats);
        if self.menu.is_none()
            && let Screen::Seat(id) = self.screen
            && let Some(seat) = crate::seat::find(&glance.seats, id).cloned()
            && let Some(menu) = self.seat_screen(id).answered(&seat, now)
        {
            self.menu = Some(Showing { seat: id, menu });
        }
        if let Screen::Seat(id) = self.screen
            && crate::seat::find(&glance.seats, id).is_none()
        {
            self.screen = Screen::Hub;
        }
        self.seats
            .retain(|id, _| glance.seats.iter().any(|seat| seat.id == *id));
    }

    /// Draw the screen.
    pub fn draw(&mut self, frame: &mut Frame<'_>) {
        let now = Instant::now();
        let glance = self.context.sessions.glance(now);
        self.catch_up(&glance, now);
        if let Some(palette) = self.context.sessions.palette() {
            self.colors = Colors::of(palette);
        }
        self.hits.clear();
        let area = frame.area();
        let colors = self.colors;
        let buf = frame.buffer_mut();
        buf.set_style(area, colors.canvas());
        if area.height < 2 {
            return;
        }
        let body = Rect::new(area.x, area.y, area.width, area.height - 1);
        let foot = Rect::new(area.x, area.y + area.height - 1, area.width, 1);
        let mut cursor = None;
        match self.screen {
            Screen::Hub => self.hub.draw(buf, body, &glance, (&colors, &mut self.hits)),
            Screen::Seat(id) => {
                if let Some(seat) = crate::seat::find(&glance.seats, id).cloned() {
                    let screen = self.seats.entry(id).or_insert_with(|| SeatScreen::new(id));
                    cursor = screen.draw(buf, body, &seat, (&colors, &mut self.hits));
                }
            }
        }
        self.seat_bar(buf, foot, &glance, now);
        if let Some(showing) = &mut self.menu {
            showing.menu.draw(buf, area, &colors, &mut self.hits);
            cursor = None;
        }
        if let Some((x, y)) = cursor {
            frame.set_cursor_position((x, y));
        }
    }

    /// The bar at the foot: the hub, then each character with how it is,
    /// the one shown marked; what Hydra told last at its end.
    fn seat_bar(&mut self, buf: &mut Buffer, area: Rect, glance: &Glance, now: Instant) {
        let colors = self.colors;
        let bar = |token: Token| colors.text(token).bg(colors.color(Token::Raised));
        buf.set_style(area, bar(Token::Text));
        let mut x = area.x;
        let mut put = |buf: &mut Buffer, hits: &mut Hits, text: String, style, target: Target| {
            let width = area.width.saturating_sub(x - area.x);
            let took = draw_row(
                buf,
                (x, area.y, width),
                &[Piece::new(text, style)],
                hits,
                None,
            );
            hits.add(Rect::new(x, area.y, took, 1), target);
            x += took;
        };
        let shown = |screen: Screen| self.screen == screen;
        put(
            buf,
            &mut self.hits,
            " 0 Hub ".to_owned(),
            if shown(Screen::Hub) {
                colors.chosen()
            } else {
                bar(Token::Text)
            },
            Target::Hub,
        );
        for (at, seat) in glance.seats.iter().enumerate() {
            let (_, token) = hydra_board::connection(seat.lifecycle());
            let mut text = format!("│ {} {} ●", at + 1, seat.name);
            if let Some(snapshot) = seat.snapshot() {
                let state = &snapshot.state;
                if let Some(health) = state.vital("health") {
                    text = format!("{text} ♥{}", health.percent);
                }
                let left = state
                    .game_time_now()
                    .zip(state.roundtime_ends)
                    .map(|(now, ends)| ends.saturating_sub(now))
                    .filter(|left| *left > 0);
                if let Some(left) = left {
                    text = format!("{text} RT{left}");
                }
            }
            let style = if shown(Screen::Seat(seat.id)) {
                colors.chosen()
            } else {
                bar(token)
            };
            put(
                buf,
                &mut self.hits,
                format!("{text} "),
                style,
                Target::Seat(seat.id),
            );
        }
        if let Some((at, said)) = &self.told {
            if now.saturating_duration_since(*at) < TOLD_FOR {
                let width = area.width.saturating_sub(x - area.x + 1);
                draw_row(
                    buf,
                    (x + 1, area.y, width),
                    &[Piece::new(format!("│ {said}"), bar(Token::Hydra))],
                    &mut Hits::default(),
                    None,
                );
            } else {
                self.told = None;
            }
        }
    }

    /// How long until the screen needs drawing again with nothing new.
    #[must_use]
    pub fn due(&self) -> Duration {
        let soonest = match self.screen {
            Screen::Hub => Duration::from_secs(1),
            Screen::Seat(id) => crate::seat::find(&self.context.sessions.seats(), id)
                .and_then(|seat| self.seats.get(&id).map(|screen| screen.due(seat)))
                .unwrap_or(Duration::from_secs(1)),
        };
        if self.told.is_some() {
            soonest.min(Duration::from_secs(1))
        } else {
            soonest
        }
    }
}
