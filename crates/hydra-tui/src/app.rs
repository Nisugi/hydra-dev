//! One terminal's screen: the hub, or a character's; the bar at the foot
//! that names every character and goes between them; and a menu over either
//! when one is open.
//!
//! Alt+O on a character's screen opens it in a terminal of its own as
//! well, whatever the settings say.
//!
//! Keys everywhere: Ctrl+Q leaves, the characters playing on; F10 opens
//! the main menu (`overlay.rs`), as does the Menu at the foot; Alt+Home
//! shows the hub; Alt+Page Up and Alt+Page Down the screen before and
//! after, the hub first; a key bound to a character's screen (the keybinds'
//! `Character` action) shows that character's. On a character's screen
//! every other key does what the keybinds say (`keys.rs`), Hydra's own by
//! default, before the screen's own keys and the command line.
//!
//! Covered by work mode (`work.rs`), the screen draws the cover and nothing
//! else: the keys reach only the character's keybinds and command line,
//! the mouse nothing, and no menu or overlay opens until it is lifted.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use hydra_board::binding::{Action, Macro};
use hydra_board::{Glance, Seat};
use hydra_ui::theme::Token;
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::Context;
use crate::hits::{Hits, Target};
use crate::hub::HubScreen;
use crate::keys::Keys;
use crate::menu::{Done, Menu};
use crate::overlay::{MainMenu, Next, Overlay};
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

/// A menu showing, and whose.
#[derive(Debug)]
enum Showing {
    /// A game object's menu: what is chosen is sent on the character.
    Object { seat: u32, menu: Menu<String> },
    /// The catalog: what is chosen is added to the character's screen, a
    /// window of its own or a tab of the one in use (`tab`).
    Catalog {
        seat: u32,
        menu: Menu<crate::arrange::Pick>,
        tab: bool,
    },
    /// A window's menu: what is chosen is one of the screen's own commands,
    /// done on the character's screen as if typed.
    Screen { seat: u32, menu: Menu<String> },
}

impl Drop for App {
    /// A terminal gone while covered: the cover goes with it.
    fn drop(&mut self) {
        self.lift();
    }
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
    /// The character awaited was asked for from here, and the board told.
    asked: bool,
    hub: HubScreen,
    seats: BTreeMap<u32, SeatScreen>,
    keys: Keys,
    menu: Option<Showing>,
    /// What shows over the screen, the last on top, each with its place as
    /// last drawn.
    overlays: Vec<(Box<dyn Overlay>, Rect)>,
    hits: Hits,
    /// What to send the terminal besides the frame.
    out: Vec<Down>,
    /// Ctrl+Q was pressed: the terminal leaves.
    leaving: bool,
    /// The number of the last thing Hydra told that this screen has shown.
    told_seen: u64,
    /// What Hydra told last, and when, while it is shown.
    told: Option<(Instant, String)>,
    /// The terminal's title as last set; empty, never set.
    titled: String,
    /// Work mode: the cover and the scene it plays, while it is on.
    work: Option<crate::work::Work>,
    /// The title before the cover went up, to give back when it lifts.
    title_before: Option<String>,
    /// The last key pressed: a terminal left alone covers itself, when the
    /// settings say.
    last_key: Instant,
    /// The colours drawn in.
    colors: Colors,
    /// The character whose screen the last frame drew, and how long its
    /// drawing took: timed as the terminal's once the frame is sent.
    painted: Option<(Arc<Seat>, Duration)>,
}

impl App {
    /// A screen for a terminal over `context`, opened on the character
    /// named `seat` (`GAME:Name`) when one is; `remote` when the terminal
    /// is on another computer.
    #[must_use]
    pub fn new(context: Context, seat: Option<String>, remote: bool) -> Self {
        let keys = Keys::read(&context.data);
        let mut app = Self {
            context,
            remote,
            screen: Screen::Hub,
            awaited: seat,
            asked: false,
            hub: HubScreen::default(),
            seats: BTreeMap::new(),
            keys,
            menu: None,
            overlays: Vec::new(),
            hits: Hits::default(),
            out: Vec::new(),
            leaving: false,
            told_seen: 0,
            told: None,
            titled: String::new(),
            work: None,
            title_before: None,
            last_key: Instant::now(),
            colors: Colors::default(),
            painted: None,
        };
        // What was told before this terminal came is not news to it.
        app.told_seen = app.context.sessions.told_since(0).0;
        app.find_awaited(&app.context.sessions.seats());
        if let Some(why) = app.keys.problems.first() {
            app.told = Some((Instant::now(), why.clone()));
        }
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

    /// The frame begun at `began` is sent to the terminal: timed for each
    /// character's performance as the terminal's (`hydra_ui::perf`), the
    /// character shown's lines and paint with it.
    pub fn sent(&mut self, began: Instant) {
        let now = Instant::now();
        let took = now.saturating_duration_since(began);
        for seat in self.context.sessions.seats() {
            seat.story().terminal.frame.push(took);
        }
        if let Some((seat, paint)) = self.painted.take() {
            let mut story = seat.story();
            story.painted_in_terminal(began, now);
            story.terminal.paint.push(paint);
        }
    }

    /// Show the character awaited, once it is seated: one this terminal was
    /// opened on at once; one it asked for only while the board still says
    /// it waits for it -- shown elsewhere, in a terminal of its own or a
    /// window, the board has let this terminal go of it, and the screen
    /// stays where it is.
    fn find_awaited(&mut self, seats: &[Arc<Seat>]) {
        let Some(awaited) = &self.awaited else {
            return;
        };
        let found = seats.iter().find(|seat| {
            let name = crate::hub::roster_name(&seat.game, &seat.name);
            seat.lifecycle() != hydra_session::State::Closed
                && (name.eq_ignore_ascii_case(awaited) || seat.name.eq_ignore_ascii_case(awaited))
        });
        let Some(seat) = found else {
            return;
        };
        let sessions = &self.context.sessions;
        if !self.asked || sessions.awaited_in_terminal(&seat.game, &seat.name) {
            self.screen = Screen::Seat(seat.id);
        }
        sessions.found_in_terminal(&seat.game, &seat.name);
        self.awaited = None;
        self.asked = false;
    }

    /// This screen's state for seat `id`.
    fn seat_screen(&mut self, id: u32) -> &mut SeatScreen {
        self.seats.entry(id).or_insert_with(|| SeatScreen::new(id))
    }

    /// The seat of number `id`, while it is seated.
    fn seat(&self, id: u32) -> Option<Arc<Seat>> {
        crate::seat::find(&self.context.sessions.seats(), id).cloned()
    }

    /// What the terminal said, done.
    pub fn up(&mut self, up: Up) {
        match up {
            Up::Key(key) => {
                self.last_key = Instant::now();
                self.key(&key);
            }
            Up::Paste(text) => {
                if self.work.is_some() {
                    if let Screen::Seat(id) = self.screen {
                        self.seat_screen(id).paste(&text);
                    }
                } else if let Some((overlay, _)) = self.overlays.last_mut() {
                    let next = overlay.paste(&text, &self.context);
                    self.next(next);
                } else if let Screen::Seat(id) = self.screen {
                    self.seat_screen(id).paste(&text);
                } else {
                    let glance = self.context.sessions.glance(Instant::now());
                    self.hub.paste(&text, &glance);
                }
            }
            Up::Mouse(mouse) => {
                // Covered, the mouse does nothing.
                if self.work.is_none() {
                    self.mouse(mouse);
                }
            }
            Up::Bye => self.leaving = true,
            Up::Focus(false) if self.context.sessions.own().work_on_focus_lost() => {
                self.cover_of_itself();
            }
            Up::Hello { .. } | Up::Resize { .. } | Up::Focus(_) => {}
        }
    }

    /// Show the screen after (`forward`) or before the one shown, among the
    /// hub and the characters in the bar's order.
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

    /// A key pressed while a menu shows.
    fn menu_key(&mut self, key: &Key) {
        let data = self.context.data.clone();
        match self.menu.take() {
            Some(Showing::Object { seat, mut menu }) => match menu.key(key) {
                Done::Chose(command) => self.send_from_game(seat, &command),
                Done::Closed => {}
                Done::Open => self.menu = Some(Showing::Object { seat, menu }),
            },
            Some(Showing::Catalog {
                seat,
                mut menu,
                tab,
            }) => match menu.key(key) {
                Done::Chose(widget) => {
                    if let Some(found) = self.seat(seat) {
                        self.seat_screen(seat).add(widget, tab, &found, &data);
                    }
                }
                Done::Closed => {}
                Done::Open => self.menu = Some(Showing::Catalog { seat, menu, tab }),
            },
            Some(Showing::Screen { seat, mut menu }) => match menu.key(key) {
                Done::Chose(line) => self.screen_line(seat, &line),
                Done::Closed => {}
                Done::Open => self.menu = Some(Showing::Screen { seat, menu }),
            },
            None => {}
        }
    }

    /// `line`, one of the screen's own commands, done on seat `seat`'s
    /// screen as if typed, and what it asks for opened.
    fn screen_line(&mut self, seat: u32, line: &str) {
        let data = self.context.data.clone();
        if let Some(found) = self.seat(seat) {
            self.seat_screen(seat).command(line, &found, &data);
            self.catalog_asked(seat, &found, None);
        }
    }

    /// `does` done on seat `seat`'s screen.
    fn screen_does(&mut self, seat: u32, does: crate::overlay::ScreenDoes) {
        use crate::overlay::ScreenDoes;
        let data = self.context.data.clone();
        let Some(found) = self.seat(seat) else {
            return;
        };
        match does {
            ScreenDoes::Line(line) => self.screen_line(seat, &line),
            ScreenDoes::Type(text) => self.seat_screen(seat).input.set(&text),
            ScreenDoes::Add(pick) => self.seat_screen(seat).add(pick, false, &found, &data),
        }
    }

    /// What the overlay on top asked, done.
    fn next(&mut self, next: Next) {
        match next {
            Next::Stay => {}
            Next::Close => {
                self.overlays.pop();
            }
            Next::Open(overlay) => self.overlays.push((overlay, Rect::default())),
            Next::Instead(overlay) => {
                self.overlays.pop();
                self.overlays.push((overlay, Rect::default()));
            }
            Next::Tell(said) => self.told = Some((Instant::now(), said)),
            Next::CloseTelling(said) => {
                self.overlays.pop();
                self.told = Some((Instant::now(), said));
            }
            Next::Copy(text) => self.out.push(Down::Copy(text)),
            Next::Screen { seat, does } => {
                self.overlays.pop();
                self.screen_does(seat, does);
            }
            Next::Window { seat, was, def } => {
                let data = self.context.data.clone();
                if let Some(found) = self.seat(seat) {
                    self.seat_screen(seat)
                        .replace_window(&was, *def, &found, &data);
                }
            }
        }
    }

    /// Seat `id` opened in a terminal of its own, this one showing what it
    /// shows.
    fn own_terminal(&mut self, id: u32) {
        let Some(seat) = self.seat(id) else {
            return;
        };
        self.context
            .sessions
            .open_windows(hydra_board::Open::Terminal(id));
        self.told = Some((
            Instant::now(),
            format!("{} opens in a terminal of its own.", seat.name),
        ));
    }

    /// The main menu, over the screen shown.
    fn main_menu(&mut self) {
        let seat = match self.screen {
            Screen::Seat(id) => Some(id),
            Screen::Hub => None,
        };
        let screened = seat.and_then(|id| self.screened(id));
        self.overlays.push((
            Box::new(MainMenu::with_screen(seat, screened)),
            Rect::default(),
        ));
    }

    /// Vellum's folder, `given` or the home folder's, imported from seat
    /// `id`'s screen: the keys, every character's and each character's own;
    /// the highlights, asked of Hydra; and the files
    /// (`hydra_board::vellum_import`). What was done is told on the story.
    fn vellum_import(&mut self, id: u32, seat: &Seat, given: &str) {
        let data = self.context.data.clone();
        let Some(folder) =
            hydra_board::vellum_import::folder(Some(given).filter(|given| !given.is_empty()))
        else {
            SeatScreen::tell(
                seat,
                vec!["There is no home folder to find Vellum's in.".to_owned()],
            );
            return;
        };
        if !folder.is_dir() {
            SeatScreen::tell(
                seat,
                vec![format!(
                    "There is no Vellum folder at {}.",
                    folder.display()
                )],
            );
            return;
        }
        let seats = self.context.sessions.seats();
        let mut known: Vec<hydra_board::vellum_import::Known> = seats
            .iter()
            .map(|seated| (seated.game.clone(), seated.name.clone()))
            .collect();
        for card in self.context.sessions.glance(Instant::now()).roster {
            let card = (card.game, card.character);
            if !known.contains(&card) {
                known.push(card);
            }
        }
        let playing: Vec<hydra_board::vellum_import::Known> = seats
            .iter()
            .filter(|seated| seated.lifecycle() != hydra_session::State::Closed)
            .map(|seated| (seated.game.clone(), seated.name.clone()))
            .collect();
        let mut lines = vec![format!("Importing Vellum's folder, {}:", folder.display())];
        let global = folder.join("global").join("keybinds.toml");
        if global.is_file() {
            lines.extend(crate::keys::vellum_into(
                &data,
                (seat.instance.as_deref(), &seat.name),
                &global,
                true,
            ));
        }
        for (name, profile) in hydra_board::vellum_import::profiles(&folder) {
            let file = profile.join("keybinds.toml");
            if !file.is_file() {
                continue;
            }
            for (game, character) in hydra_board::vellum_import::theirs(&name, &known) {
                let instance = hydra_net::instance(game);
                lines.extend(crate::keys::vellum_into(
                    &data,
                    (instance, character),
                    &file,
                    false,
                ));
            }
        }
        let own = crate::layout::path(&data, seat.instance.as_deref(), &seat.name);
        let had = own.exists();
        lines.extend(hydra_board::vellum_import::import(
            &folder, &data, &known, &playing,
        ));
        if !had && own.exists() {
            self.seat_screen(id).reread_layout();
        }
        lines.push("Highlights: asked of Hydra; its answer follows.".to_owned());
        SeatScreen::tell(seat, lines);
        let symbol = seat.symbols(&data).0;
        seat.send(&format!("{symbol}trigger import {}", folder.display()));
    }

    /// What the main menu offers of seat `id`'s screen: its windows, the
    /// layouts kept, and the widget catalog.
    fn screened(&mut self, id: u32) -> Option<crate::overlay::Screened> {
        let seat = self.seat(id)?;
        let data = self.context.data.clone();
        let others: Vec<String> = self
            .context
            .sessions
            .seats()
            .iter()
            .filter(|other| other.id != id)
            .map(|other| crate::hub::roster_name(&other.game, &other.name))
            .collect();
        let screen = self.seat_screen(id);
        let windows = screen
            .layout_now()
            .map(|layout| {
                layout
                    .windows
                    .iter()
                    .map(|window| (window.def.name().to_owned(), !window.drawn()))
                    .collect()
            })
            .unwrap_or_default();
        let shown = screen.widgets_shown();
        Some(crate::overlay::Screened {
            symbol: seat.symbols(&data).0,
            windows,
            layouts: crate::layout::named(&data),
            catalog: crate::arrange::catalog(&SeatScreen::streams(&seat), &shown, &others),
        })
    }

    /// A key pressed.
    fn key(&mut self, key: &Key) {
        if key.name == "KeyQ" && key.mods == Mods(Mods::CTRL) {
            self.leaving = true;
            return;
        }
        if self.work.is_some() {
            // Only the character's keybinds and command line: whatever they
            // open stays shut.
            if let Screen::Seat(id) = self.screen {
                self.seat_key(key, id);
            }
            if self.work.is_some() {
                self.overlays.clear();
                self.menu = None;
            }
            return;
        }
        if let Some((overlay, _)) = self.overlays.last_mut() {
            let next = overlay.key(key, &self.context);
            self.next(next);
            return;
        }
        if self.menu.is_some() {
            self.menu_key(key);
            return;
        }
        if key.name == "F10" && key.mods == Mods::default() {
            self.main_menu();
            return;
        }
        let alt = key.mods == Mods(Mods::ALT);
        match key.name.as_str() {
            "Home" if alt => {
                self.screen = Screen::Hub;
                return;
            }
            "KeyO" if alt => {
                if let Screen::Seat(id) = self.screen {
                    self.own_terminal(id);
                    return;
                }
            }
            "PageUp" | "PageDown" if alt => {
                self.step_screen(key.name == "PageDown");
                return;
            }
            _ => {}
        }
        match self.screen {
            Screen::Hub => self.hub_key(key),
            Screen::Seat(id) => self.seat_key(key, id),
        }
    }

    /// A key pressed on the hub.
    fn hub_key(&mut self, key: &Key) {
        let glance = self.context.sessions.glance(Instant::now());
        let asked = self.hub.key(key, &glance);
        self.hub_asked(asked);
    }

    /// What the hub asked, done: a character started is awaited, its
    /// screen shown once it is seated.
    fn hub_asked(&mut self, asked: Option<crate::hub::Asked>) {
        match asked {
            Some(crate::hub::Asked::Show(id)) => self.screen = Screen::Seat(id),
            Some(crate::hub::Asked::Ask(request)) => {
                // A character started, logged in or reconnected here is shown
                // here: the board is told, so nothing else is opened for it.
                let awaited = crate::hub::awaits(&request).or_else(|| match &request {
                    hydra_ui::HubRequest::Reconnect(id) => self
                        .context
                        .sessions
                        .seats()
                        .iter()
                        .find(|seat| seat.id == *id)
                        .map(|seat| crate::hub::roster_name(&seat.game, &seat.name)),
                    _ => None,
                });
                if let Some(name) = awaited {
                    self.context.sessions.await_in_terminal(&name);
                    self.awaited = Some(name);
                    self.asked = true;
                }
                self.context.sessions.ask(request, &self.context.runtime);
            }
            Some(crate::hub::Asked::Tell(said)) => {
                self.told = Some((Instant::now(), said));
            }
            Some(crate::hub::Asked::Open(overlay)) => {
                self.overlays.push((overlay, Rect::default()));
            }
            Some(crate::hub::Asked::Terminal(id)) => self.own_terminal(id),
            Some(crate::hub::Asked::Log(id)) => {
                let next = crate::logs::open(id, &self.context);
                self.next(next);
            }
            None => {}
        }
    }

    /// A key pressed on seat `id`'s screen: its binding done, or the
    /// screen's own.
    fn seat_key(&mut self, key: &Key, id: u32) {
        let Some(seat) = self.seat(id) else {
            self.screen = Screen::Hub;
            return;
        };
        let data = self.context.data.clone();
        let arranging = self.seats.get(&id).is_some_and(|screen| screen.arranging);
        // The find line, while open, has the command line's keys.
        if !arranging
            && self
                .seats
                .get_mut(&id)
                .is_some_and(|screen| screen.find_key(key))
        {
            return;
        }
        if !arranging && let Some(made) = self.keys.does(key, &seat) {
            match made {
                Macro::Act(Action::Character(n)) => {
                    if let Some(seat) = self
                        .context
                        .sessions
                        .seats()
                        .get(usize::from(n).saturating_sub(1))
                    {
                        self.screen = Screen::Seat(seat.id);
                    }
                }
                made => self.seat_screen(id).macro_done(&made, &seat, &data),
            }
            self.catalog_asked(id, &seat, None);
            return;
        }
        let asked = self.seat_screen(id).key(key, &seat, &data);
        if let Some(asked) = &asked {
            self.out.extend(asked.down.iter().cloned());
        }
        self.catalog_asked(id, &seat, asked.and_then(|asked| asked.catalog));
    }

    /// Work mode as `.work` asked on `seat`'s screen: covered, every menu
    /// and overlay shut; the character told, for when the cover lifts.
    fn cover(&mut self, asked: crate::work::Asked, seat: &Seat) {
        use crate::work::{Asked, Work};
        let (on, scene) = match asked {
            Asked::On => (true, None),
            Asked::Off => (false, None),
            Asked::Toggle => (self.work.is_none(), None),
            Asked::Scene(name) => (true, Some(name)),
        };
        let same_scene = self
            .work
            .as_ref()
            .is_some_and(|work| work.chosen() == scene.as_deref());
        if on == self.work.is_some() && (!on || scene.is_none() || same_scene) {
            return;
        }
        let said = if on {
            let heard = seat
                .story()
                .streams
                .get(hydra_lookout::STREAM)
                .map_or(0, |kept| kept.heard);
            let (prompt, kept_scene) = {
                let own = self.context.sessions.own();
                (
                    own.work_prompt().map(str::to_owned),
                    own.work_scene().map(str::to_owned),
                )
            };
            let scene = scene.or(kept_scene);
            match Work::start(&self.context.data, scene.as_deref(), Instant::now(), heard) {
                Ok(work) => {
                    let work = work.with_prompt(prompt.as_deref());
                    if self.work.is_none() {
                        self.title_before = Some(self.titled.clone());
                        self.context.sessions.highlights().cover();
                    }
                    self.work = Some(work);
                    let data = self.context.data.clone();
                    self.seat_screen(seat.id).settle(seat, &data);
                    self.overlays.clear();
                    self.menu = None;
                    "Work mode is on: the screen shows a shell and nothing of the game until \
                     .work off."
                        .to_owned()
                }
                Err(why) => why,
            }
        } else {
            self.lift();
            "Work mode is off.".to_owned()
        };
        SeatScreen::tell(seat, vec![said]);
    }

    /// The screen covered of itself, as the settings asked: on a
    /// character's screen, when it is not already.
    fn cover_of_itself(&mut self) {
        if self.work.is_some() {
            return;
        }
        if let Screen::Seat(id) = self.screen
            && let Some(seat) = self.seat(id)
        {
            self.cover(crate::work::Asked::On, &seat);
        }
    }

    /// How long until the screen covers itself for idling; `None`, never.
    fn idle_due(&self) -> Option<Duration> {
        if self.work.is_some() || !matches!(self.screen, Screen::Seat(_)) {
            return None;
        }
        let after = self.context.sessions.own().work_after_idle();
        if after == 0 {
            return None;
        }
        let after = Duration::from_secs(u64::from(after));
        Some(after.saturating_sub(self.last_key.elapsed()))
    }

    /// The cover lifted, if it was up: the highlights' desk and the tray
    /// told.
    fn lift(&mut self) {
        if self.work.take().is_some() {
            self.context.sessions.highlights().uncover();
        }
    }

    /// The catalog opened when a key asked for it (`asked`) or a command
    /// did: to add a window, or a tab (`true`).
    fn catalog_asked(&mut self, id: u32, seat: &Seat, asked: Option<bool>) {
        if let Some(wanted) = self.seat_screen(id).wants_work.take() {
            self.cover(wanted, seat);
        }
        if let Some(folder) = self.seat_screen(id).wants_vellum.take() {
            self.vellum_import(id, seat, &folder);
        }
        if std::mem::take(&mut self.seat_screen(id).wants_menu) {
            self.main_menu();
        }
        if let Some(def) = self.seat_screen(id).wants_editor.take()
            && let Some(editor) = crate::editors::window::WindowEditor::new(id, &def)
        {
            self.overlays.push((Box::new(editor), Rect::default()));
        }
        if let Some(tab) = asked.or_else(|| self.seat_screen(id).wants_catalog.take()) {
            let shown = self.seat_screen(id).widgets_shown();
            let others: Vec<String> = if tab {
                Vec::new()
            } else {
                self.context
                    .sessions
                    .seats()
                    .iter()
                    .filter(|other| other.id != id)
                    .map(|other| crate::hub::roster_name(&other.game, &other.name))
                    .collect()
            };
            let entries = crate::arrange::catalog(&SeatScreen::streams(seat), &shown, &others);
            let title = if tab { "Add a tab" } else { "Add a widget" };
            self.menu = Some(Showing::Catalog {
                seat: id,
                menu: Menu::new(title, entries, None).finding(),
                tab,
            });
        }
    }

    /// The mouse.
    fn mouse(&mut self, mouse: Mouse) {
        let (col, row) = (mouse.col, mouse.row);
        if let Some((overlay, place)) = self.overlays.last_mut() {
            let inside = (col >= place.x
                && col < place.x + place.width
                && row >= place.y
                && row < place.y + place.height)
                || overlay.holds(col, row);
            match mouse.kind {
                MouseKind::Down(Button::Left) if crate::overlay::closes_at(*place, col, row) => {
                    self.next(Next::Close);
                }
                MouseKind::Down(Button::Left) if inside => {
                    let next = overlay.click(col, row, &self.context);
                    self.next(next);
                }
                MouseKind::Down(Button::Left) => {
                    self.overlays.pop();
                }
                MouseKind::ScrollUp | MouseKind::ScrollDown if inside => {
                    overlay.wheel(mouse.kind == MouseKind::ScrollUp);
                }
                MouseKind::Moved => overlay.hover(col, row),
                _ => {}
            }
            return;
        }
        if self.menu.is_some() {
            self.menu_mouse(mouse);
            return;
        }
        let data = self.context.data.clone();
        match mouse.kind {
            MouseKind::ScrollUp | MouseKind::ScrollDown => {
                if let Screen::Seat(id) = self.screen
                    && let Some(at) = self.hits.window_at(col, row)
                    && let Some(seat) = self.seat(id)
                {
                    self.seat_screen(id)
                        .wheel(at, mouse.kind == MouseKind::ScrollUp, &seat);
                }
            }
            MouseKind::Drag(Button::Left) => {
                if let Screen::Seat(id) = self.screen {
                    let screen = self.seat_screen(id);
                    screen.dragged((col, row));
                    screen.select_to((col, row));
                }
            }
            MouseKind::Up(Button::Left) => {
                if let Screen::Seat(id) = self.screen
                    && self.seats.get(&id).is_some_and(SeatScreen::dragging)
                    && let Some(seat) = self.seat(id)
                {
                    self.seat_screen(id).released(&seat, &data);
                }
                if let Screen::Seat(id) = self.screen
                    && let Some(text) = self.seat_screen(id).select_end((col, row))
                {
                    self.out.push(Down::Copy(text));
                    self.told = Some((Instant::now(), "Copied.".to_owned()));
                }
            }
            MouseKind::Down(Button::Right) => self.window_menu(col, row),
            MouseKind::Down(Button::Left) => {
                if let Screen::Seat(id) = self.screen
                    && self.seats.get(&id).is_some_and(|screen| screen.arranging)
                {
                    if let Some(at) = self.hits.window_at(col, row) {
                        self.seat_screen(id).press(at, (col, row));
                    }
                    let _ = &data;
                    return;
                }
                // A window's edge grabbed, unless the press is on something
                // of its own.
                if let Screen::Seat(id) = self.screen
                    && !matches!(
                        self.hits.at(col, row),
                        Some(
                            Target::Link { .. }
                                | Target::Hydra { .. }
                                | Target::Tab(..)
                                | Target::Button(_)
                        )
                    )
                    && let Some(seat) = self.seat(id)
                    && self.seat_screen(id).grab((col, row), &seat, &data)
                {
                    return;
                }
                // Text begun being chosen, unless the press is a link's.
                if let Screen::Seat(id) = self.screen
                    && !matches!(
                        self.hits.at(col, row),
                        Some(Target::Link { .. } | Target::Hydra { .. })
                    )
                {
                    self.seat_screen(id).select_from((col, row));
                }
                self.click(col, row);
            }
            _ => {}
        }
    }

    /// The terminal's title set, when what the template says has changed:
    /// the shown character's name, room, vitals and windows unread filled
    /// in, or the hub's.
    fn retitle(&mut self) {
        let template = self.context.sessions.own().terminal_title().to_owned();
        let title = if let Some(work) = &self.work {
            work.title().to_owned()
        } else if template.is_empty() {
            // The title is the terminal's own: given back as it was before
            // the cover, or this program's when it was never set.
            match self.title_before.take() {
                Some(before) if before.is_empty() => "hydra-tui".to_owned(),
                Some(before) => before,
                None => return,
            }
        } else {
            self.title_before = None;
            let (character, values) = match self.screen {
                Screen::Hub => ("Hub".to_owned(), Vec::new()),
                Screen::Seat(id) => {
                    let Some(seat) = self.seat(id) else {
                        return;
                    };
                    let unread = self.seat_screen(id).unread(&seat);
                    (seat.name.clone(), title_values(&seat, unread))
                }
            };
            let mut title = template.replace("{character}", &character);
            for key in ["room", "health", "mana", "stamina", "unread"] {
                let value = values
                    .iter()
                    .find(|(named, _)| *named == key)
                    .map_or("", |(_, value)| value.as_str());
                title = title.replace(&format!("{{{key}}}"), value);
            }
            title.chars().filter(|c| !c.is_control()).collect()
        };
        if title != self.titled {
            self.out
                .push(Down::Draw(format!("\u{1b}]0;{title}\u{7}").into_bytes()));
            self.titled = title;
        }
    }

    /// The right button pressed at `col`, `row`: on a window's top row, its
    /// menu shown.
    fn window_menu(&mut self, col: u16, row: u16) {
        let data = self.context.data.clone();
        if let Screen::Seat(id) = self.screen
            && let Some(at) = self.hits.window_at(col, row)
            && let Some(seat) = self.seat(id)
            && let Some(entries) = self.seat_screen(id).window_menu(at, row, &seat, &data)
        {
            self.menu = Some(Showing::Screen {
                seat: id,
                menu: Menu::new("Window", entries, Some((col, row + 1))),
            });
        }
    }

    /// The mouse while a menu shows: a click chooses or closes, a move
    /// marks the entry under it and opens the menu it holds.
    fn menu_mouse(&mut self, mouse: Mouse) {
        let (col, row) = (mouse.col, mouse.row);
        match mouse.kind {
            MouseKind::Down(Button::Left) => self.menu_click(col, row),
            MouseKind::Moved => match &mut self.menu {
                Some(Showing::Object { menu, .. } | Showing::Screen { menu, .. }) => {
                    menu.hover(col, row);
                }
                Some(Showing::Catalog { menu, .. }) => menu.hover(col, row),
                None => {}
            },
            _ => {}
        }
    }

    /// A click on a menu showing: an entry chosen, or the menu closed.
    fn menu_click(&mut self, col: u16, row: u16) {
        let data = self.context.data.clone();
        match self.menu.take() {
            Some(Showing::Object { seat, mut menu }) => match menu.click(col, row) {
                Done::Chose(command) => self.send_from_game(seat, &command),
                Done::Closed => {}
                Done::Open => self.menu = Some(Showing::Object { seat, menu }),
            },
            Some(Showing::Catalog {
                seat,
                mut menu,
                tab,
            }) => match menu.click(col, row) {
                Done::Chose(widget) => {
                    if let Some(found) = self.seat(seat) {
                        self.seat_screen(seat).add(widget, tab, &found, &data);
                    }
                }
                Done::Closed => {}
                Done::Open => self.menu = Some(Showing::Catalog { seat, menu, tab }),
            },
            Some(Showing::Screen { seat, mut menu }) => match menu.click(col, row) {
                Done::Chose(line) => self.screen_line(seat, &line),
                Done::Closed => {}
                Done::Open => self.menu = Some(Showing::Screen { seat, menu }),
            },
            None => {}
        }
    }

    /// A click on the screen: what is under it done.
    fn click(&mut self, col: u16, row: u16) {
        match self.hits.at(col, row).cloned() {
            Some(Target::Link { seat, link }) => {
                let Some(found) = self.seat(seat) else {
                    return;
                };
                let (context, remote) = (self.context.clone(), self.remote);
                let window = self.hits.window_at(col, row);
                let screen = self.seat_screen(seat);
                if let Some(at) = window {
                    screen.focus_on(at);
                }
                let asked = screen.clicked(link, Some((col, row + 1)), &found, &context, remote);
                self.out.extend(asked.down);
            }
            Some(Target::Hydra { seat, command }) => {
                if let Some(found) = self.seat(seat) {
                    let symbol = found.symbols(&self.context.data).0;
                    found.send(&format!("{symbol}{command}"));
                }
            }
            Some(Target::Window(at)) => {
                if let Screen::Seat(id) = self.screen {
                    self.seat_screen(id).focus_on(at);
                }
            }
            Some(Target::Tab(at, tab)) => {
                if let Screen::Seat(id) = self.screen {
                    self.seat_screen(id).show_tab(at, tab);
                }
            }
            Some(Target::Seat(id)) => self.screen = Screen::Seat(id),
            Some(Target::Hub) => self.screen = Screen::Hub,
            Some(Target::Button(button)) if button == "main-menu" => self.main_menu(),
            Some(Target::Button(button))
                if self.screen == Screen::Hub && button.starts_with("hub:") =>
            {
                let glance = self.context.sessions.glance(Instant::now());
                let asked = self.hub.click(&button, &glance);
                self.hub_asked(asked);
            }
            // A button of a widget's own, on the character shown.
            Some(Target::Button(button)) if button.starts_with(crate::widgets::PRESS) => {
                if let Screen::Seat(id) = self.screen
                    && let Some(found) = self.seat(id)
                {
                    let (context, window) = (self.context.clone(), self.hits.window_at(col, row));
                    let next = self
                        .seat_screen(id)
                        .pressed(window, &button, &found, &context);
                    if let Some(next) = next {
                        self.next(next);
                    }
                }
            }
            Some(Target::Button(_)) | None => {}
        }
    }

    /// `line`, chosen from a game's menu or link, sent on seat `id` as one
    /// from the game is.
    fn send_from_game(&self, id: u32, line: &str) {
        let Some(seat) = self.seat(id) else {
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
    /// seated, an object's menu answered, a macro's lines due.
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
        let data = self.context.data.clone();
        for seat in &glance.seats {
            if let Some(screen) = self.seats.get_mut(&seat.id) {
                screen.send_due(seat, &data, now);
            }
        }
        if self.menu.is_none()
            && let Screen::Seat(id) = self.screen
            && let Some(seat) = crate::seat::find(&glance.seats, id).cloned()
            && let Some(menu) = self.seat_screen(id).answered(&seat, now)
        {
            self.menu = Some(Showing::Object { seat: id, menu });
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
        if self.idle_due() == Some(Duration::ZERO) {
            self.cover_of_itself();
        }
        let area = frame.area();
        let colors = self.colors.clone();
        let buf = frame.buffer_mut();
        buf.set_style(area, colors.canvas());
        if area.height < 2 {
            return;
        }
        if self.work.is_some() {
            self.draw_covered(frame, area, now);
            return;
        }
        let body = Rect::new(area.x, area.y, area.width, area.height - 1);
        let foot = Rect::new(area.x, area.y + area.height - 1, area.width, 1);
        let mut cursor = None;
        match self.screen {
            Screen::Hub => {
                cursor = self.hub.draw(
                    buf,
                    body,
                    (&glance, &self.context),
                    (&colors, &mut self.hits),
                );
            }
            Screen::Seat(id) => {
                if let Some(seat) = crate::seat::find(&glance.seats, id).cloned() {
                    let screen = self.seats.entry(id).or_insert_with(|| SeatScreen::new(id));
                    let drawing = Instant::now();
                    cursor = screen.draw(
                        buf,
                        body,
                        (&seat, &glance.seats, &self.context.data),
                        (&colors, &mut self.hits),
                    );
                    self.painted = Some((Arc::clone(&seat), drawing.elapsed()));
                    if let Some(why) = screen.layout_problem.take() {
                        self.told = Some((now, why));
                    }
                }
            }
        }
        self.seat_bar(buf, foot, &glance, now);
        self.retitle();
        match &mut self.menu {
            Some(Showing::Object { menu, .. } | Showing::Screen { menu, .. }) => {
                menu.draw(buf, area, &colors, &mut self.hits);
                cursor = None;
            }
            Some(Showing::Catalog { menu, .. }) => {
                menu.draw(buf, area, &colors, &mut self.hits);
                cursor = None;
            }
            None => {}
        }
        for (overlay, place) in &mut self.overlays {
            let (inside, drawn) = crate::overlay::draw(
                overlay.as_mut(),
                buf,
                area,
                (&self.context, &colors, &mut self.hits),
            );
            *place = drawn;
            cursor = inside;
        }
        if let Some((x, y)) = cursor {
            frame.set_cursor_position((x, y));
        }
    }

    /// The cover drawn in place of the screen: the scene played up to
    /// `now`, the lookout's lines let through, the title the scene's. The
    /// cover lifts of itself once the character it covered is gone:
    /// nothing is left to hide, and no command line to lift it from.
    fn draw_covered(&mut self, frame: &mut Frame<'_>, area: Rect, now: Instant) {
        let seat = match self.screen {
            Screen::Seat(id) => self.seat(id),
            Screen::Hub => None,
        };
        let (Screen::Seat(id), Some(seat)) = (self.screen, seat) else {
            self.lift();
            return;
        };
        let screen = self.seats.entry(id).or_insert_with(|| SeatScreen::new(id));
        let buf = frame.buffer_mut();
        let cursor = self.work.as_mut().and_then(|work| {
            work.tick(now);
            work.hear_lookout(&seat.story().streams);
            work.draw(buf, area, &screen.input)
        });
        self.retitle();
        if let Some((x, y)) = cursor {
            frame.set_cursor_position((x, y));
        }
    }

    /// The bar at the foot: the hub, then each character with how it is,
    /// the one shown marked; what Hydra told last at its end.
    fn seat_bar(&mut self, buf: &mut Buffer, area: Rect, glance: &Glance, now: Instant) {
        let colors = self.colors.clone();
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
            " Hub ".to_owned(),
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
                if let Some(left) = state.roundtime_remaining().filter(|left| *left > 0) {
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
        // The main menu, at the bar's end.
        let menu = " ≡ Menu (F10) ";
        let width = u16::try_from(menu.chars().count()).unwrap_or(0);
        let menu_x = area.x + area.width.saturating_sub(width);
        if menu_x > x {
            buf.set_string(menu_x, area.y, menu, bar(Token::Accent));
            self.hits.add(
                Rect::new(menu_x, area.y, width, 1),
                Target::Button("main-menu".to_owned()),
            );
        }
        let area = Rect::new(area.x, area.y, menu_x.saturating_sub(area.x), 1);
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
        if let Some(work) = &self.work {
            return work.due(Instant::now()).min(Duration::from_secs(1));
        }
        if let Some(idle) = self.idle_due() {
            return idle.min(Duration::from_secs(1));
        }
        let soonest = match self.screen {
            Screen::Hub => Duration::from_secs(1),
            Screen::Seat(id) => self
                .seat(id)
                .and_then(|seat| self.seats.get(&id).map(|screen| screen.due(&seat)))
                .unwrap_or(Duration::from_secs(1)),
        };
        let soonest = self
            .overlays
            .iter()
            .filter_map(|(overlay, _)| overlay.due())
            .fold(soonest, Duration::min);
        if self.told.is_some() {
            soonest.min(Duration::from_secs(1))
        } else {
            soonest
        }
    }
}

/// What `seat` fills a terminal title's words with: its room, its vitals as
/// `now/most` (or a percent), and its windows with lines unseen, `unread`.
fn title_values(seat: &Seat, unread: usize) -> Vec<(&'static str, String)> {
    let mut values = vec![("unread", unread.to_string())];
    let Some(snapshot) = seat.snapshot() else {
        return values;
    };
    let state = &snapshot.state;
    if let Some(room) = state.room.title.clone() {
        values.push(("room", room));
    }
    let vital = |vital: Option<hydra_model::state::vitals::Vital>| {
        vital.map(|vital| match (vital.current, vital.max) {
            (Some(now), Some(most)) => format!("{now}/{most}"),
            _ => format!("{}%", vital.percent),
        })
    };
    for (key, value) in [
        ("health", vital(state.health())),
        ("mana", vital(state.mana())),
        ("stamina", vital(state.stamina())),
    ] {
        if let Some(value) = value {
            values.push((key, value));
        }
    }
    values
}

#[cfg(test)]
mod tests {
    use hydra_board::Sessions;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;

    /// Work mode coming on over a screen held in Find and in arranging --
    /// as the idle timer brings it, with no key pressed -- lets go of both,
    /// so `.work off` typed reaches the command line and lifts it.
    #[test]
    fn work_mode_lets_go_of_find_and_arranging_so_work_off_is_heard() {
        let runtime = tokio::runtime::Runtime::new().expect("a runtime");
        let sessions = Sessions::default();
        let (seat, _typed) = Seat::idle(1, "Ashryn");
        sessions.attach(Arc::clone(&seat));
        let data = std::env::temp_dir().join("hydra-tui-work-input");
        let context = Context {
            sessions,
            runtime: runtime.handle().clone(),
            data: data.clone(),
        };
        let mut app = App::new(context, Some("GS3:Ashryn".to_owned()), false);
        let mut terminal = Terminal::new(TestBackend::new(100, 40)).expect("a terminal");
        terminal.draw(|frame| app.draw(frame)).expect("drawn");
        app.seat_screen(1).act(Action::Find, &seat, &data);
        app.seat_screen(1).arranging = true;
        assert!(app.seat_screen(1).finding().is_some(), "find is open");
        app.cover(crate::work::Asked::On, &seat);
        assert!(app.work.is_some(), "covered");
        assert!(app.seat_screen(1).finding().is_none(), "find let go");
        assert!(!app.seat_screen(1).arranging, "arranging let go");
        for c in ".work off".chars() {
            app.up(Up::Key(Key::typing(c)));
        }
        app.up(Up::Key(Key::named("Enter")));
        assert!(app.work.is_none(), ".work off was heard");
        let _ = std::fs::remove_dir_all(&data);
    }
}
