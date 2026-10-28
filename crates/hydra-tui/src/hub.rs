//! The hub, in a terminal: every character Hydra runs, at a glance, in four
//! tabs -- *Live*, the characters playing, each a card drawn from the card
//! design (`card.rs`), the shared streams' chat below them; *Offline*,
//! those that ended this run, then the roster's characters not playing, to
//! start; *Teams*, roster characters started together; and *New login*, a
//! login by account.
//!
//! Tab and Shift+Tab, or 1 to 4, go between the tabs, as does a click on a
//! tab's name; the line under the tabs says the keys of the one shown. A
//! password typed here goes to the binary in a [`Password`], which never
//! prints, and leaves the hub once asked for; the hub is printed by its
//! `Debug`, and never shows one.

mod chat;
mod live;
mod login;
mod offline;
mod teams;

use std::fmt;
use std::time::{Duration, Instant};

use hydra_board::card::Custom;
use hydra_board::{Glance, WebAt};
use hydra_session::State;
use hydra_ui::theme::Token;
use hydra_ui::{HubRequest, Password};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::widgets::{Block, BorderType, Borders, Widget as _};
use unicode_segmentation::UnicodeSegmentation;

use crate::Context;
use crate::card::{Button, Kept};
use crate::edit::LineEdit;
use crate::hits::{Hits, Target};
use crate::overlay::{Next, Overlay, say};
use crate::text::{Piece, draw_row, wrap};
use crate::theme::Colors;
use crate::wire::{Key, Mods};

/// How long the card design is used before its file is read again: the
/// windows' cards editor may have changed it.
const DESIGN_KEPT: Duration = Duration::from_secs(3);

/// Which of the hub's tabs is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    /// The characters playing.
    #[default]
    Live,
    /// Those that ended this run, then the roster's not playing.
    Offline,
    /// The teams kept.
    Teams,
    /// A login by account.
    NewLogin,
}

impl Tab {
    /// Every tab, in the order shown.
    pub const ALL: [Self; 4] = [Self::Live, Self::Offline, Self::Teams, Self::NewLogin];

    /// Its place among the tabs, from 0.
    #[must_use]
    pub const fn at(self) -> usize {
        match self {
            Self::Live => 0,
            Self::Offline => 1,
            Self::Teams => 2,
            Self::NewLogin => 3,
        }
    }

    /// The tab after it (`forward`) or before it, round.
    #[must_use]
    pub const fn step(self, forward: bool) -> Self {
        let count = Self::ALL.len();
        let at = if forward {
            (self.at() + 1) % count
        } else {
            (self.at() + count - 1) % count
        };
        Self::ALL[at]
    }
}

/// What the hub asked of the app.
#[derive(Debug)]
pub enum Asked {
    /// Show this seat's screen.
    Show(u32),
    /// Ask the binary this.
    Ask(HubRequest),
    /// Tell the player this.
    Tell(String),
    /// Open this over the screen.
    Open(Box<dyn Overlay>),
    /// Open this seat's log.
    Log(u32),
    /// Open this seat in a terminal of its own.
    Terminal(u32),
}

/// The character a request starts, by the name the app awaits it by: its
/// screen is shown once it is seated.
#[must_use]
pub fn awaits(request: &HubRequest) -> Option<String> {
    match request {
        HubRequest::Add(name) => Some(name.clone()),
        HubRequest::Login(login) => Some(roster_name(&login.game, &login.character)),
        _ => None,
    }
}

/// The roster's name for a character: `GAME:Name`.
#[must_use]
pub fn roster_name(game: &str, name: &str) -> String {
    format!("{game}:{name}")
}

/// What a player calls the game `code` names: its name, or the code itself
/// when Hydra knows no name for it.
fn game_name(code: &str) -> &str {
    hydra_net::GAMES
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(code))
        .map_or(code, |(_, name)| name)
}

/// The nickname the roster gives `seat`'s character, when it gives one.
fn nickname<'g>(glance: &'g Glance, seat: &hydra_board::Seat) -> Option<&'g str> {
    glance
        .roster
        .iter()
        .find(|card| {
            card.game.eq_ignore_ascii_case(&seat.game)
                && card.character.eq_ignore_ascii_case(&seat.name)
        })
        .and_then(|card| card.nickname.as_deref())
}

/// A password being typed: never printed.
#[derive(Clone, Default)]
struct Secret(LineEdit);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(hidden)")
    }
}

impl Secret {
    /// The password, leaving the field empty.
    fn take(&mut self) -> Password {
        Password::new(self.0.take())
    }
}

/// The hub's own state, as one terminal keeps it.
#[derive(Debug, Default)]
pub struct HubScreen {
    /// The tab shown.
    pub tab: Tab,
    /// The card or row chosen on each tab.
    chosen: [usize; 4],
    /// How many cards the last drawn grid held to a row.
    per_row: usize,
    /// The Live tab's chat is hidden.
    chat_hidden: bool,
    /// The card design, and when it was read.
    design: Option<(Instant, Custom)>,
    /// What the cards keep between frames.
    kept: Kept,
    /// What the Offline tab is typing.
    offline: offline::Offline,
    /// The New login tab's form.
    form: login::Form,
}

impl HubScreen {
    /// Show `tab`.
    fn switch(&mut self, tab: Tab) {
        self.tab = tab;
        self.offline.stop();
    }

    /// `key` pressed on the hub, the board as `glance` has it.
    pub fn key(&mut self, key: &Key, glance: &Glance) -> Option<Asked> {
        if self.tab == Tab::Offline && self.offline.editing() {
            return self.offline.edit_key(key, glance);
        }
        if key.name == "Tab" && !key.mods.commands() {
            self.switch(self.tab.step(!key.mods.has(Mods::SHIFT)));
            return None;
        }
        let at = self.tab.at();
        if self.tab == Tab::NewLogin && self.form.typing(key, self.chosen[at], glance) {
            return None;
        }
        if key.name.starts_with("Digit")
            && let Some(digit) = letter(key).and_then(|c| c.to_digit(10))
            && let Some(tab) = usize::try_from(digit)
                .ok()
                .and_then(|digit| Tab::ALL.get(digit.wrapping_sub(1)))
        {
            self.switch(*tab);
            return None;
        }
        let chosen = &mut self.chosen[at];
        match self.tab {
            Tab::Live => live::key(key, (chosen, self.per_row), glance, &mut self.chat_hidden),
            Tab::Offline => self.offline.key(key, (chosen, self.per_row), glance),
            Tab::Teams => teams::key(key, chosen, glance),
            Tab::NewLogin => self.form.key(key, chosen, glance),
        }
    }

    /// Text pasted on the hub: into the field being typed in.
    pub fn paste(&mut self, text: &str, glance: &Glance) {
        match self.tab {
            Tab::Offline => self.offline.paste(text),
            Tab::NewLogin => self
                .form
                .paste(text, self.chosen[Tab::NewLogin.at()], glance),
            Tab::Live | Tab::Teams => {}
        }
    }

    /// A click on one of the hub's own places, `button` as drawn
    /// (`hub:<verb>:<what>`).
    pub fn click(&mut self, button: &str, glance: &Glance) -> Option<Asked> {
        let (verb, what) = button.strip_prefix("hub:")?.split_once(':')?;
        if verb == "tab" {
            let tab = what.parse::<usize>().ok().and_then(|at| Tab::ALL.get(at))?;
            self.switch(*tab);
            return None;
        }
        if let Some(button) = Button::of(verb) {
            let id = what.parse::<u32>().ok()?;
            let seat = glance.seats.iter().find(|seat| seat.id == id)?;
            return Some(match button {
                Button::Window => Asked::Show(id),
                Button::Terminal => Asked::Terminal(id),
                Button::Log => Asked::Log(id),
                Button::Quit => quit(&seat.name, id),
                Button::Reconnect => Asked::Ask(HubRequest::Reconnect(id)),
                Button::Remove => Asked::Ask(HubRequest::Remove(id)),
            });
        }
        if verb == "card" {
            let id = what.parse::<u32>().ok()?;
            return Some(Asked::Show(id));
        }
        let at = self.tab.at();
        match self.tab {
            Tab::Live | Tab::Offline => {
                self.offline
                    .click((verb, what), &mut self.chosen[Tab::Offline.at()], glance)
            }
            Tab::Teams => teams::click((verb, what), &mut self.chosen[at], glance),
            Tab::NewLogin => self.form.click((verb, what), &mut self.chosen[at], glance),
        }
    }

    /// The card design, read again once it is a few seconds old.
    fn design(&mut self, context: &Context, now: Instant) -> Custom {
        let stale = self
            .design
            .as_ref()
            .is_none_or(|(at, _)| now.saturating_duration_since(*at) >= DESIGN_KEPT);
        if stale {
            self.design = Some((now, hydra_board::card::load(&context.data)));
        }
        self.design
            .as_ref()
            .map_or_else(hydra_board::card::hydras, |(_, design)| design.clone())
    }

    /// Draw the hub in `area`; where the cursor goes, while a field is
    /// typed in.
    pub fn draw(
        &mut self,
        buf: &mut Buffer,
        area: Rect,
        (glance, context): (&Glance, &Context),
        (colors, hits): (&Colors, &mut Hits),
    ) -> Option<(u16, u16)> {
        if area.height < 3 || area.width < 4 {
            return None;
        }
        let now = Instant::now();
        self.kept.keep_only(&glance.seats);
        self.header(buf, area, glance, (colors, hits));
        let body = Rect::new(area.x, area.y + 2, area.width, area.height - 2);
        let at = self.tab.at();
        match self.tab {
            Tab::Live => {
                let design = self.design(context, now);
                let chat = (!self.chat_hidden).then(|| context.sessions.merged());
                self.per_row = live::draw(
                    buf,
                    body,
                    (
                        glance,
                        &design,
                        chat.as_ref(),
                        &context.data,
                        context.sessions.perf(),
                    ),
                    &mut self.chosen[at],
                    (colors, hits, &mut self.kept, now),
                );
                None
            }
            Tab::Offline => {
                let design = self.design(context, now);
                let (per_row, cursor) = self.offline.draw(
                    buf,
                    body,
                    (glance, &design, &context.data),
                    &mut self.chosen[at],
                    (colors, hits, &mut self.kept, now),
                );
                self.per_row = per_row;
                cursor
            }
            Tab::Teams => {
                teams::draw(buf, body, glance, &mut self.chosen[at], (colors, hits));
                None
            }
            Tab::NewLogin => {
                self.form
                    .draw(buf, body, glance, &mut self.chosen[at], (colors, hits))
            }
        }
    }

    /// The tabs, what the binary said and the web page's address; under
    /// them, the keys of the tab shown.
    fn header(
        &self,
        buf: &mut Buffer,
        area: Rect,
        glance: &Glance,
        (colors, hits): (&Colors, &mut Hits),
    ) {
        let surface = |token: Token| colors.text(token).bg(colors.color(Token::Surface));
        let top = Rect::new(area.x, area.y, area.width, 1);
        buf.set_style(top, surface(Token::Text));
        let live = glance
            .seats
            .iter()
            .filter(|seat| seat.lifecycle() != State::Closed)
            .count();
        let names = [
            format!("Live ({live})"),
            format!("Offline ({})", offline::count(glance)),
            format!("Teams ({})", glance.teams.len()),
            "New login".to_owned(),
        ];
        let mut x = area.x;
        let end = area.x + area.width;
        let mut put = |buf: &mut Buffer, hits: &mut Hits, piece: Piece, target: Option<Target>| {
            let took = draw_row(
                buf,
                (x, area.y, end.saturating_sub(x)),
                &[piece],
                &mut Hits::default(),
                None,
            );
            if let Some(target) = target {
                hits.add(Rect::new(x, area.y, took, 1), target);
            }
            x = x.saturating_add(took);
        };
        put(
            buf,
            hits,
            Piece::new(
                " Hydra ",
                surface(Token::Accent).add_modifier(Modifier::BOLD),
            ),
            None,
        );
        for (tab, name) in Tab::ALL.into_iter().zip(names) {
            let style = if tab == self.tab {
                colors.chosen().add_modifier(Modifier::BOLD)
            } else {
                surface(Token::Muted)
            };
            put(
                buf,
                hits,
                Piece::new(format!(" {name} "), style),
                Some(Target::Button(format!("hub:tab:{}", tab.at()))),
            );
        }
        let web = match &glance.web_at {
            Some(WebAt::Listening(address)) => format!(" Web page: {address} "),
            Some(WebAt::Failed(_)) | None => String::new(),
        };
        let web_width = u16::try_from(web.chars().count()).unwrap_or(u16::MAX);
        let web_x = end.saturating_sub(web_width);
        if let Some(said) = &glance.said {
            let room = web_x.saturating_sub(x + 1);
            if room > 2 {
                draw_row(
                    buf,
                    (x + 1, area.y, room),
                    &[Piece::new(format!("│ {said}"), surface(Token::Hydra))],
                    &mut Hits::default(),
                    None,
                );
            }
        }
        if !web.is_empty() && web_x > x {
            buf.set_string(web_x, area.y, web, surface(Token::Link));
        }
        say(
            buf,
            Rect::new(area.x + 1, area.y + 1, area.width.saturating_sub(1), 1),
            0,
            self.hint(),
            colors,
            Token::Muted,
        );
    }

    /// The keys of the tab shown, as the line under the tabs says them.
    const fn hint(&self) -> &'static str {
        match self.tab {
            Tab::Live => live::HINT,
            Tab::Offline if self.offline.editing() => offline::TYPING_HINT,
            Tab::Offline => offline::HINT,
            Tab::Teams => teams::HINT,
            Tab::NewLogin => login::HINT,
        }
    }
}

/// Quitting the character `name`, seat `id`, once the player says yes.
fn quit(name: &str, id: u32) -> Asked {
    Asked::Open(Box::new(Confirm::new(
        "Quit",
        format!("Quit {name}? It logs out and leaves the hub."),
        format!("Quit {name}"),
        HubRequest::Remove(id),
    )))
}

/// `key`'s letter, when it types one with no Ctrl, Alt or Cmd held.
fn letter(key: &Key) -> Option<char> {
    key.text.filter(|_| !key.mods.commands())
}

/// Whether `key` is Enter.
fn enter(key: &Key) -> bool {
    matches!(key.name.as_str(), "Enter" | "NumpadEnter")
}

/// Whether `key` is the space bar.
fn space(key: &Key) -> bool {
    key.name == "Space" || letter(key) == Some(' ')
}

/// A step a key takes through a grid or a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Left,
    Right,
    Up,
    Down,
}

/// The step `key` takes: the arrows, the numpad's, or h, j, k and l.
fn step(key: &Key) -> Option<Step> {
    match key.name.as_str() {
        "ArrowLeft" | "Numpad4" => return Some(Step::Left),
        "ArrowRight" | "Numpad6" => return Some(Step::Right),
        "ArrowUp" | "Numpad8" => return Some(Step::Up),
        "ArrowDown" | "Numpad2" => return Some(Step::Down),
        _ => {}
    }
    match letter(key) {
        Some('h') => Some(Step::Left),
        Some('l') => Some(Step::Right),
        Some('k') => Some(Step::Up),
        Some('j') => Some(Step::Down),
        _ => None,
    }
}

/// `key` moving the card chosen among `count`, `per_row` to a row:
/// whether it was a step.
fn moved(key: &Key, chosen: &mut usize, (count, per_row): (usize, usize)) -> bool {
    let Some(step) = step(key) else {
        return false;
    };
    let per_row = per_row.max(1);
    let last = count.saturating_sub(1);
    *chosen = match step {
        Step::Left => chosen.saturating_sub(1),
        Step::Right => (*chosen + 1).min(last),
        Step::Up => chosen.checked_sub(per_row).unwrap_or(*chosen),
        Step::Down => {
            if *chosen + per_row <= last {
                *chosen + per_row
            } else if *chosen / per_row < last / per_row {
                // Down from the row above the last, which is short: its
                // last card.
                last
            } else {
                *chosen
            }
        }
    };
    true
}

/// `key` moving the row chosen among `count` up or down: whether it was a
/// step.
fn moved_in_list(key: &Key, chosen: &mut usize, count: usize) -> bool {
    match step(key) {
        Some(Step::Up) => {
            *chosen = chosen.saturating_sub(1);
            true
        }
        Some(Step::Down) => {
            *chosen = (*chosen + 1).min(count.saturating_sub(1));
            true
        }
        _ => false,
    }
}

/// Where cards go: as many to a row as fit, a column between them,
/// scrolled down so the one chosen shows.
#[derive(Debug, PartialEq, Eq)]
struct Tiles {
    /// How many to a row.
    per_row: usize,
    /// Each card shown, by its place in the list, and where.
    places: Vec<(usize, Rect)>,
}

/// `count` cards of `size` (with their frames) laid in `area`, the one
/// `chosen` in sight.
fn tiles(area: Rect, (width, height): (u16, u16), count: usize, chosen: usize) -> Tiles {
    let (width, height) = (width.max(1), height.max(1));
    let per_row = usize::from(((area.width + 1) / (width + 1)).max(1));
    let rows_fit = usize::from((area.height / height).max(1));
    let first_row = (chosen / per_row).saturating_sub(rows_fit - 1);
    let mut places = Vec::new();
    for at in first_row * per_row..count {
        let row = at / per_row - first_row;
        if row >= rows_fit {
            break;
        }
        let col = u16::try_from(at % per_row).unwrap_or(0);
        let row = u16::try_from(row).unwrap_or(0);
        let x = area.x + col * (width + 1);
        let y = area.y + row * height;
        let rect = Rect::new(x, y, width, height).intersection(area);
        if !rect.is_empty() {
            places.push((at, rect));
        }
    }
    Tiles { per_row, places }
}

/// A card's frame at `rect`, the chosen one's heavier and in the accent:
/// its inside.
fn frame(buf: &mut Buffer, rect: Rect, chosen: bool, colors: &Colors) -> Rect {
    Block::new()
        .borders(Borders::ALL)
        .border_type(if chosen {
            BorderType::Thick
        } else {
            BorderType::Rounded
        })
        .border_style(colors.border(chosen))
        .style(colors.canvas())
        .render(rect, buf);
    Rect::new(
        rect.x + 1,
        rect.y + 1,
        rect.width.saturating_sub(2),
        rect.height.saturating_sub(2),
    )
}

/// Draw a field to type in at `x`, `y`, `width` wide: its text, or a dot
/// for each character of a password; where the cursor goes while it is
/// typed in.
fn field(
    buf: &mut Buffer,
    (x, y, width): (u16, u16, u16),
    (edit, masked): (&LineEdit, bool),
    (typing, colors): (bool, &Colors),
) -> Option<(u16, u16)> {
    if width == 0 {
        return None;
    }
    let ground = if typing {
        Token::Selection
    } else {
        Token::Inset
    };
    let style = colors.text(Token::Text).bg(colors.color(ground));
    buf.set_style(Rect::new(x, y, width, 1), style);
    let room = usize::from(width);
    let (shown, at) = if masked {
        let text = edit.text();
        let before = text[..edit.cursor()].graphemes(true).count();
        let total = text.graphemes(true).count();
        let start = before.saturating_sub(room - 1);
        ("•".repeat((total - start).min(room)), before - start)
    } else {
        edit.shown(room)
    };
    buf.set_stringn(x, y, &shown, room, style);
    typing.then(|| {
        let at = u16::try_from(at).unwrap_or(0).min(width - 1);
        (x + at, y)
    })
}

/// Draw `pieces` as a row at `x`, `y`, no wider than `width`, each with
/// what a click on it finds: the columns taken.
fn buttons(
    buf: &mut Buffer,
    (x, y, width): (u16, u16, u16),
    pieces: Vec<(Piece, Option<Target>)>,
    hits: &mut Hits,
) -> u16 {
    let mut col = 0;
    for (piece, target) in pieces {
        if col >= width {
            break;
        }
        let took = draw_row(
            buf,
            (x + col, y, width - col),
            &[piece],
            &mut Hits::default(),
            None,
        );
        if let Some(target) = target {
            hits.add(Rect::new(x + col, y, took, 1), target);
        }
        col += took;
    }
    col
}

/// A button's look: its words in brackets, in the link's colour.
fn button(label: &str, colors: &Colors) -> Piece {
    Piece::new(format!("[{label}]"), colors.text(Token::Link))
}

/// A question the player answers yes or no; yes asks the binary for what
/// it is about.
#[derive(Debug)]
struct Confirm {
    title: String,
    question: String,
    /// What yes says.
    yes: String,
    /// What yes asks.
    request: HubRequest,
    /// Where yes and no were drawn, for a click.
    answers: [Rect; 2],
}

impl Confirm {
    /// The question `question`, titled `title`, its yes saying `yes` and
    /// asking `request`.
    fn new(title: &str, question: String, yes: String, request: HubRequest) -> Self {
        Self {
            title: title.to_owned(),
            question,
            yes,
            request,
            answers: [Rect::default(); 2],
        }
    }

    /// Yes: the request asked.
    fn yes(&self, context: &Context) -> Next {
        context.sessions.ask(self.request.clone(), &context.runtime);
        Next::Close
    }
}

impl Overlay for Confirm {
    fn title(&self) -> String {
        self.title.clone()
    }

    fn key(&mut self, key: &Key, context: &Context) -> Next {
        if enter(key) || matches!(letter(key), Some('y' | 'Y')) {
            self.yes(context)
        } else if key.name == "Escape" || matches!(letter(key), Some('n' | 'N')) {
            Next::Close
        } else {
            Next::Stay
        }
    }

    fn click(&mut self, col: u16, row: u16, context: &Context) -> Next {
        let inside = |rect: Rect| rect.contains(ratatui::layout::Position::new(col, row));
        if inside(self.answers[0]) {
            self.yes(context)
        } else if inside(self.answers[1]) {
            Next::Close
        } else {
            Next::Stay
        }
    }

    fn size(&self) -> (u16, u16) {
        (50, 30)
    }

    fn draw(
        &mut self,
        buf: &mut Buffer,
        area: Rect,
        (_, colors, hits): (&Context, &Colors, &mut Hits),
    ) -> Option<(u16, u16)> {
        let rows = wrap(
            &[Piece::new(
                self.question.clone(),
                colors.text(Token::Warning),
            )],
            area.width,
        );
        let mut y = area.y;
        for row in rows.iter().take(usize::from(area.height.saturating_sub(2))) {
            draw_row(
                buf,
                (area.x, y, area.width),
                row,
                &mut Hits::default(),
                None,
            );
            y += 1;
        }
        let y = (y + 1).min(area.y + area.height.saturating_sub(1));
        let yes = button(&format!("y: {}", self.yes), colors);
        let yes_width = u16::try_from(yes.text.chars().count()).unwrap_or(0);
        let took = buttons(
            buf,
            (area.x, y, area.width),
            vec![
                (yes, None),
                (Piece::new("   ", colors.canvas()), None),
                (button("n: Not now", colors), None),
            ],
            hits,
        );
        self.answers = [
            Rect::new(area.x, y, yes_width.min(took), 1),
            Rect::new(
                area.x + yes_width + 3,
                y,
                took.saturating_sub(yes_width + 3),
                1,
            ),
        ];
        None
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use hydra_board::Seat;
    use hydra_ui::{Listing, RosterCard, TeamCard};

    use super::*;

    /// A roster card for a test.
    pub(super) fn card(character: &str, account: &str, kept: bool, favourite: bool) -> RosterCard {
        RosterCard {
            character: character.to_owned(),
            account: account.to_owned(),
            game: "GS3".to_owned(),
            kept,
            favourite,
            nickname: None,
        }
    }

    /// The board as a test has it.
    pub(super) fn glance(
        seats: Vec<Arc<Seat>>,
        roster: Vec<RosterCard>,
        offered: &[&str],
    ) -> Glance {
        Glance {
            seats,
            offered: offered.iter().map(|name| (*name).to_owned()).collect(),
            roster,
            teams: Vec::<TeamCard>::new(),
            listing: None::<Listing>,
            said: None,
            settings: None,
            web_at: None,
            update: None,
        }
    }

    /// Typing `text` on the hub.
    pub(super) fn typed(hub: &mut HubScreen, text: &str, glance: &Glance) {
        for c in text.chars() {
            assert!(hub.key(&Key::typing(c), glance).is_none(), "typed {c}");
        }
    }

    fn shift_tab() -> Key {
        Key {
            name: "Tab".to_owned(),
            text: None,
            mods: Mods(Mods::SHIFT),
        }
    }

    /// Tab and Shift+Tab go round the tabs, a digit straight to one, a
    /// click on one's name to it; a digit typed in a field is typed.
    #[test]
    fn the_tabs_switch_by_key_and_click() {
        let glance = glance(Vec::new(), Vec::new(), &[]);
        let mut hub = HubScreen::default();
        hub.key(&Key::named("Tab"), &glance);
        assert_eq!(hub.tab, Tab::Offline);
        hub.key(&shift_tab(), &glance);
        hub.key(&shift_tab(), &glance);
        assert_eq!(hub.tab, Tab::NewLogin, "round, backward");
        hub.key(&Key::typing('1'), &glance);
        assert_eq!(hub.tab, Tab::NewLogin, "typed in the account field");
        assert_eq!(hub.form.account(), "1");
        hub.key(&Key::named("Tab"), &glance);
        assert_eq!(hub.tab, Tab::Live);
        hub.key(&Key::typing('3'), &glance);
        assert_eq!(hub.tab, Tab::Teams);
        assert!(hub.click("hub:tab:1", &glance).is_none());
        assert_eq!(hub.tab, Tab::Offline);
    }

    /// The hub's header names each tab with its count; a click on one finds
    /// it.
    #[test]
    fn the_header_counts_each_tab() {
        let (live, _typed) = Seat::idle(1, "Ashryn");
        let (closed, _closed_typed) = Seat::idle(2, "Dicate");
        closed.end();
        let roster = vec![card("Nisugi", "one", true, false)];
        let glance = glance(vec![live, closed], roster, &[]);
        let hub = HubScreen::default();
        let area = Rect::new(0, 0, 80, 2);
        let mut buf = Buffer::empty(area);
        let mut hits = Hits::default();
        hub.header(&mut buf, area, &glance, (&Colors::default(), &mut hits));
        let top: String = (0..80).map(|x| buf[(x, 0)].symbol().to_owned()).collect();
        assert!(
            top.contains("Live (1)  Offline (2)  Teams (0)  New login"),
            "{top}"
        );
        let at = u16::try_from(top.find("Teams").unwrap_or(0)).unwrap_or(0);
        assert_eq!(
            hits.at(at, 0),
            Some(&Target::Button("hub:tab:2".to_owned()))
        );
    }

    /// Cards fill a row as wide as fits, then the next; scrolled so the one
    /// chosen shows.
    #[test]
    fn cards_tile_to_the_width() {
        let area = Rect::new(0, 0, 90, 12);
        let tiles = super::tiles(area, (41, 6), 5, 0);
        assert_eq!(tiles.per_row, 2);
        assert_eq!(tiles.places.len(), 4, "two rows of two fit");
        assert_eq!(tiles.places[1], (1, Rect::new(42, 0, 41, 6)));
        let scrolled = super::tiles(area, (41, 6), 5, 4);
        assert_eq!(scrolled.places.first().map(|(at, _)| *at), Some(2));
        assert_eq!(scrolled.places.last().map(|(at, _)| *at), Some(4));
    }

    /// The arrows and h, j, k, l step through a grid, never out of it.
    #[test]
    fn the_arrows_step_through_the_grid() {
        let mut chosen = 0;
        let grid = (5, 2);
        assert!(moved(&Key::named("ArrowRight"), &mut chosen, grid));
        assert_eq!(chosen, 1);
        moved(&Key::typing('j'), &mut chosen, grid);
        assert_eq!(chosen, 3);
        moved(&Key::typing('j'), &mut chosen, grid);
        assert_eq!(chosen, 4, "the short last row's card");
        moved(&Key::typing('l'), &mut chosen, grid);
        assert_eq!(chosen, 4, "no further");
        moved(&Key::named("ArrowUp"), &mut chosen, grid);
        assert_eq!(chosen, 2);
        assert!(!moved(&Key::typing('x'), &mut chosen, grid));
    }

    /// A character started, from the roster or by a login, is awaited by
    /// its name; nothing else is.
    #[test]
    fn a_start_is_awaited_by_its_name() {
        assert_eq!(
            awaits(&HubRequest::Add("Nisugi".to_owned())),
            Some("Nisugi".to_owned())
        );
        let login = HubRequest::Login(hydra_ui::Login {
            account: "one".to_owned(),
            password: Password::new("pw".to_owned()),
            game: "GS3".to_owned(),
            character: "Nerten".to_owned(),
            remember: false,
        });
        assert_eq!(awaits(&login), Some("GS3:Nerten".to_owned()));
        assert_eq!(awaits(&HubRequest::Remove(1)), None);
    }

    /// A card's buttons do what they say: Quit asks first; Log says where
    /// the log is.
    #[test]
    fn a_cards_buttons_do_what_they_say() {
        let (seat, _typed) = Seat::idle(4, "Ashryn");
        let glance = glance(vec![seat], Vec::new(), &[]);
        let mut hub = HubScreen::default();
        assert!(matches!(
            hub.click("hub:window:4", &glance),
            Some(Asked::Show(4))
        ));
        assert!(matches!(
            hub.click("hub:quit:4", &glance),
            Some(Asked::Open(_))
        ));
        assert!(matches!(
            hub.click("hub:log:4", &glance),
            Some(Asked::Log(4))
        ));
        assert!(matches!(
            hub.click("hub:reconnect:4", &glance),
            Some(Asked::Ask(HubRequest::Reconnect(4)))
        ));
        assert!(hub.click("hub:quit:9", &glance).is_none(), "no such seat");
    }

    /// A password typed never prints with the hub.
    #[test]
    fn a_password_never_prints() {
        let mut secret = Secret::default();
        secret.0.insert("hunter2");
        let printed = format!("{secret:?}");
        assert!(!printed.contains("hunter2"), "{printed}");
    }

    /// A password field shows a dot for each character, scrolled so the
    /// cursor shows.
    #[test]
    fn a_password_field_shows_dots() {
        let area = Rect::new(0, 0, 4, 1);
        let mut buf = Buffer::empty(area);
        let cursor = field(
            &mut buf,
            (0, 0, 4),
            (&LineEdit::of("hunter2"), true),
            (true, &Colors::default()),
        );
        let shown: String = (0..4).map(|x| buf[(x, 0)].symbol().to_owned()).collect();
        assert_eq!(shown, "••• ");
        assert_eq!(cursor, Some((3, 0)));
    }
}
