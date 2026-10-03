//! The windows: the hub, and each character's play window, on the main
//! thread.
//!
//! Blueprint: Cena's `cena-gui/src/app.rs`. eframe owns the main thread for
//! as long as the windows are open, so the binary runs the sessions and their
//! feeds on its runtime; this draws what the feeds left on the seats, sends
//! what the player typed, and hands the hub's requests to the binary, which
//! owns the session table ([`Sessions`]).
//!
//! The hub is eframe's own window. Each play window is another native window,
//! opened when its character is seated; closing it leaves the character
//! running, and its card brings it back. Closing the hub while characters
//! play asks first, as its Shut down does; the binary then stops every
//! character in order.
//!
//! A play window keeps its layout and the character's tracked effects in the
//! data folder's `layouts`, by game and name; the presets every character
//! adds from are kept there too, and so are the character's own keys. Every
//! character's keys are the data folder's `keybinds.toml` (`keyed.rs`).
//!
//! Every window opens where it was last left: the data folder's
//! `windows.json` ([`crate::placement`]).

mod keyed;
mod logs;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use hydra_session::State;

use crate::hub::{Hub, HubAction, HubView};
use crate::keys::page::{KeyChange, KeysView};
use crate::keys::{self, KeyFile, Keybinds, Macro};
use crate::layout::Library;
use crate::placement::{self, Placements};
use crate::play::{Asked, Pictures, Play, PlayView};
use crate::seat::Seat;
use crate::sessions::Sessions;
use crate::widget::Character as Other;
use keyed::{KeysWindow, Later};

/// The windows' title: the product's name.
pub const TITLE: &str = "Hydra";

/// The hub's key among the windows' places.
const HUB: &str = "hub";

/// How long a listing of the picture folders is good for: the doll and the
/// bars' settings ask each frame.
const PICTURES_KEPT: Duration = Duration::from_secs(2);

/// One character's play window, open or not.
struct Character {
    seat: Arc<Seat>,
    play: Play,
    open: bool,
}

struct App {
    sessions: Sessions,
    runtime: tokio::runtime::Handle,
    hub: Hub,
    /// Each seated character's play window, by session.
    characters: BTreeMap<u32, Character>,
    /// Where layouts are kept, and each character's own keys.
    layouts: PathBuf,
    /// The data folder, where the pictures are.
    data: PathBuf,
    /// The presets every play window adds from.
    presets: Library,
    /// The picture folders as last listed, and when.
    pictures: Option<(Instant, Pictures)>,
    /// Every character's keys file: the data folder's `keybinds.toml`.
    keys_file: PathBuf,
    /// Hydra's keys, and every character's file over them.
    keys: Keybinds,
    /// What the keybinds file says: how many it binds, and what is wrong.
    keys_said: Vec<String>,
    /// Each character's own keys file, read, by its path, with what is
    /// wrong in it.
    mine: HashMap<PathBuf, (KeyFile, Vec<String>)>,
    /// Commands a send macro sends once its wait is over.
    later: Vec<Later>,
    /// The bound keys the fork caught this frame, for the play window with
    /// the keyboard.
    caught: Vec<keys::Chord>,
    /// A key the fork caught while the Keys page waits for one, written.
    caught_for_page: Option<String>,
    /// The play window that last had the keyboard, and its character's
    /// keys file: whose keys the fork catches.
    focused: Option<(u32, PathBuf)>,
    /// The play window with the keyboard this frame.
    keyboard_now: Option<u32>,
    /// The fork is to be told again which keys to catch.
    catch_again: bool,
    /// On a Mac, the Clear key last switched the numpad to send its keys.
    clear_sends: bool,
    /// `NumLock` as the numpad's last press showed it.
    numlock: Option<bool>,
    /// Hydra's own settings: the window's file.
    own: crate::own::Own,
    /// Each character's log window, by session, once opened.
    logs: BTreeMap<u32, crate::logs::Logs>,
    /// The *Keys* page, while open.
    keys_page: Option<KeysWindow>,
    /// The Keys page waited for a key last frame.
    page_waits: bool,
    /// Where each window was left, kept.
    placements: Placements,
}

impl App {
    /// The windows over `sessions`, asking on `runtime`, keeping what they
    /// keep in `data`.
    fn new(sessions: Sessions, runtime: tokio::runtime::Handle, data: &Path) -> Self {
        let layouts = data.join("layouts");
        let mut app = Self {
            sessions,
            runtime,
            hub: Hub::default(),
            characters: BTreeMap::new(),
            presets: Library::load(Some(layouts.clone())),
            layouts,
            data: data.to_path_buf(),
            pictures: None,
            keys_file: keys::path(data),
            keys: Keybinds::default(),
            keys_said: Vec::new(),
            mine: HashMap::new(),
            later: Vec::new(),
            caught: Vec::new(),
            caught_for_page: None,
            focused: None,
            keyboard_now: None,
            catch_again: true,
            clear_sends: false,
            numlock: None,
            own: crate::own::Own::load(data),
            logs: BTreeMap::new(),
            keys_page: None,
            page_waits: false,
            placements: Placements::load(data),
        };
        app.read_keys();
        if let Some(why) = app.own.problem() {
            app.hub
                .tell(format!("{} is not used: {why}", crate::own::FILE));
        }
        app
    }

    /// A play window for each seat new since the last frame, open; none for
    /// a seat gone.
    fn seat(&mut self, seats: &[Arc<Seat>]) {
        self.characters
            .retain(|id, _| seats.iter().any(|seat| seat.id == *id));
        for seat in seats {
            let layouts = self.layouts.clone();
            self.characters.entry(seat.id).or_insert_with(|| Character {
                play: Play::new(seat.id, &seat.name, seat.instance.clone(), Some(layouts)),
                seat: Arc::clone(seat),
                open: true,
            });
        }
    }

    fn act(&mut self, context: &egui::Context, action: HubAction) {
        match action {
            HubAction::Show(id) => {
                if let Some(character) = self.characters.get_mut(&id) {
                    character.open = true;
                    context.send_viewport_cmd_to(
                        character.seat.viewport(),
                        egui::ViewportCommand::Focus,
                    );
                }
            }
            HubAction::Ask(request) => self.sessions.ask(request, &self.runtime),
            HubAction::Log(id) => {
                if let Some(seat) = self.characters.get(&id).map(|c| Arc::clone(&c.seat)) {
                    self.open_log(&seat);
                }
            }
            HubAction::PlayerLog(on) => {
                if let Err(why) = self.own.set_player_log(on) {
                    self.hub.tell(why);
                }
            }
            HubAction::Record(on) => {
                if let Err(why) = self.own.set_record_sessions(on) {
                    self.hub.tell(why);
                }
            }
        }
    }

    /// The picture folders, listed again no oftener than [`PICTURES_KEPT`].
    fn pictures(&mut self) -> Pictures {
        let now = Instant::now();
        if let Some((at, found)) = &self.pictures
            && now.duration_since(*at) < PICTURES_KEPT
        {
            return found.clone();
        }
        let found = Pictures::listed(&self.data);
        self.pictures = Some((now, found.clone()));
        found
    }

    /// What a play window asked for, done.
    fn asked(&mut self, context: &egui::Context, seats: &[Arc<Seat>], seat: &Seat, asked: Asked) {
        match asked {
            Asked::Send(line) | Asked::Quietly(line) => seat.send(&line),
            Asked::SavePreset(preset) => self.presets.keep(preset),
            Asked::ForgetPreset(name) => self.presets.forget(&name),
            Asked::UseSet(chosen) => {
                let done = self.key_change(seat, &KeyChange::Choose(chosen));
                if let Some(open) = self
                    .keys_page
                    .as_mut()
                    .filter(|open| open.session == seat.id)
                {
                    open.note = Some(done.unwrap_or_else(|why| why));
                }
            }
            Asked::Character(n) => self.bring(context, seats, n),
            Asked::Keys => self.keys_page = Some(KeysWindow::over(seat.id)),
            Asked::ReloadKeys => self.read_keys(),
            Asked::Log => self.open_log(seat),
        }
    }

    /// The hub's window was asked to close: with a character playing it
    /// asks first, as Shut down does, and stays open.
    fn close_asked(&mut self, seats: &[Arc<Seat>]) -> bool {
        let playing = seats.iter().any(|seat| seat.lifecycle() != State::Closed);
        if playing && !self.sessions.closing() {
            self.hub.confirm_shutdown();
            return false;
        }
        self.placements.save();
        true
    }

    /// Each open play window, drawn in its own native window, with the
    /// keys pressed in it done; then what each asked, done.
    #[expect(
        clippy::too_many_lines,
        reason = "one window's frame in order: its keys, its view, the Keys page, what it asked"
    )]
    fn play_windows(&mut self, context: &egui::Context, seats: &[Arc<Seat>]) {
        let pictures = self.pictures();
        let everyone: Vec<Other> = self
            .characters
            .values()
            .map(|character| Other {
                name: character.seat.name.clone(),
                snapshot: character.seat.snapshot(),
            })
            .collect();
        // Each character's own keys, read before the windows borrow the app.
        let files: BTreeMap<u32, PathBuf> = self
            .characters
            .values()
            .map(|character| (character.seat.id, self.mine_path(&character.seat)))
            .collect();
        for file in files.values() {
            self.load_mine(Some(file));
        }
        let said: BTreeMap<u32, (Vec<String>, u8)> = self
            .characters
            .values()
            .map(|character| {
                let mine = files
                    .get(&character.seat.id)
                    .and_then(|file| self.mine.get(file));
                let chosen = mine.map_or(0, |(mine, _)| mine.chosen);
                let said = self.keys_said(mine, &character.seat.name);
                (character.seat.id, (said, chosen))
            })
            .collect();
        let (mut asks, mut sends, mut changes, mut focused) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let (keybinds, mine, every_said) = (&self.keys, &self.mine, &self.keys_said);
        let (caught, numlock, presets) = (&mut self.caught, self.numlock, &self.presets);
        let (page, caught_for_page) = (&mut self.keys_page, self.caught_for_page.as_deref());
        for character in self.characters.values_mut().filter(|c| c.open) {
            let seat = Arc::clone(&character.seat);
            let file = files.get(&seat.id);
            let own = file.and_then(|file| mine.get(file)).map(|(mine, _)| mine);
            let keys = keybinds.of(own);
            let (keys_said, chosen) = said
                .get(&seat.id)
                .map_or((&[][..], 0), |(said, chosen)| (said.as_slice(), *chosen));
            let play = &mut character.play;
            let others: Vec<Other> = everyone
                .iter()
                .filter(|other| other.name != seat.name)
                .cloned()
                .collect();
            let place = placement::key("play", &seat.game, &seat.name);
            let builder = self
                .placements
                .builder(&place, [980.0, 680.0])
                .with_title(format!("{} — {TITLE}", seat.name));
            // What every pass asks, kept: a key is in the first pass alone.
            let (mut asked, mut pressed_sends, mut has) = (Vec::new(), Vec::new(), false);
            let (mut change, mut seen) = (None, None);
            let closed = context.show_viewport_immediate(seat.viewport(), builder, |ui, _| {
                seen = Some(ui.input(|input| input.viewport().clone()));
                let (pressed, focus) = keyed::pressed(ui, keys, play, caught);
                has |= focus;
                for made in pressed {
                    match made {
                        Macro::Fill(text) => play.fill(&text),
                        Macro::Act(action) => asked.extend(keyed::asked(ui.ctx(), play, action)),
                        send @ Macro::Send(_) => pressed_sends.push(send),
                    }
                }
                let snapshot = seat.snapshot();
                let story = seat.story();
                let view = PlayView {
                    name: &seat.name,
                    lifecycle: seat.lifecycle(),
                    snapshot: snapshot.as_deref(),
                    story: &story,
                    others: &others,
                    presets,
                    pictures: &pictures,
                    numlock,
                    keys: keys_said,
                    set: chosen,
                };
                asked.extend(
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ui, |ui| play.show(ui, &view))
                        .inner,
                );
                drop(story);
                if let Some(open) = page.as_mut().filter(|open| open.session == seat.id) {
                    let rows = keybinds.rows(open.page.set(), own.filter(|_| !open.every));
                    let view = KeysView {
                        bound: &rows,
                        numpad_always: keybinds.numpad_always(),
                        said: if open.every { every_said } else { keys_said },
                        caught: caught_for_page,
                        character: !open.every,
                        chosen,
                    };
                    let (asked_change, shut) = keys_window(ui.ctx(), &seat.name, open, &view);
                    change = change.take().or(asked_change);
                    if shut {
                        *page = None;
                    }
                }
                // Counted down between events: a clock widget's seconds.
                if snapshot
                    .as_ref()
                    .is_some_and(|snapshot| snapshot.state.in_roundtime() == Some(true))
                {
                    ui.ctx().request_repaint_after(Duration::from_millis(200));
                }
                ui.ctx().input(|input| input.viewport().close_requested())
            });
            if let Some(seen) = &seen {
                self.placements.note(&place, seen, Instant::now());
            }
            // Closing a play window leaves its character running.
            if closed {
                character.open = false;
                self.placements.closed(&place);
            }
            if has && let Some(file) = file {
                focused.push((seat.id, file.clone()));
            }
            asks.extend(asked.into_iter().map(|asked| (Arc::clone(&seat), asked)));
            sends.extend(
                pressed_sends
                    .into_iter()
                    .map(|made| (Arc::clone(&seat), made)),
            );
            changes.extend(change.map(|change| (Arc::clone(&seat), change)));
        }
        for (session, file) in focused {
            self.took_keyboard(session, file);
        }
        let now = Instant::now();
        for (seat, made) in sends {
            self.send_macro(&seat, &made, now);
        }
        if !self.later.is_empty() {
            context.request_repaint();
        }
        for (seat, change) in changes {
            let done = self.key_change(&seat, &change);
            if let Some(open) = &mut self.keys_page {
                open.note = Some(done.unwrap_or_else(|why| why));
            }
        }
        for (seat, asked) in asks {
            self.asked(context, seats, &seat, asked);
        }
    }
}

/// The *Keys* page over `name`'s play window, as a window inside it: whose
/// keys it shows, the page, and what it last said. The change asked, if
/// one was, and whether it was closed.
fn keys_window(
    context: &egui::Context,
    name: &str,
    open: &mut KeysWindow,
    view: &KeysView<'_>,
) -> (Option<KeyChange>, bool) {
    let mut shown = true;
    let mut change = None;
    egui::Window::new("Keys")
        .id(egui::Id::new(("keys-page", open.session)))
        .open(&mut shown)
        .default_size([640.0, 480.0])
        .show(context, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut open.every, false, format!("{name}'s keys"));
                ui.selectable_value(&mut open.every, true, "Every character's keys");
            });
            if let Some(note) = &open.note {
                ui.label(note);
            }
            change = open.page.show(ui, view, &mut open.note);
        });
    (change, !shown)
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.catch(frame);
        self.caught_pressed(
            frame.numpad_keys(),
            frame.captured_keys(),
            cfg!(target_os = "macos"),
        );
        self.draw(ui);
    }
}

impl App {
    /// The hub, and each play window over it, with the keys pressed in them
    /// done: all of a frame but the fork's keys, which come through eframe.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let context = ui.ctx().clone();
        let glance = self.sessions.glance(Instant::now());
        self.seat(&glance.seats);
        if self.sessions.closing() {
            self.placements.save();
            context.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if context.input(|input| input.viewport().close_requested())
            && !self.close_asked(&glance.seats)
        {
            context.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        if glance.said.is_some() {
            // A frame when the answer is due to go.
            context.request_repaint_after(Duration::from_secs(1));
        }
        let view = HubView {
            seats: &glance.seats,
            offered: &glance.offered,
            roster: &glance.roster,
            listing: glance.listing.as_ref(),
            said: glance.said.as_deref(),
            recording: self.own.record_sessions(),
            logging: self.own.player_log(),
        };
        let asked = egui::CentralPanel::default()
            .show(ui, |ui| self.hub.show(ui, &view))
            .inner;
        if let Some(action) = asked {
            self.act(&context, action);
        }
        if let Some(next) = self.send_due(&glance.seats, Instant::now()) {
            context.request_repaint_after(next);
        }
        self.keyboard_now = None;
        self.play_windows(&context, &glance.seats);
        self.log_windows(&context, &glance.seats);
        self.left_keyboard();
        let seen = context.input(|input| input.viewport().clone());
        self.placements.note(HUB, &seen, Instant::now());
        if let Some(after) = self.placements.save_due(Instant::now()) {
            context.request_repaint_after(after);
        }
    }
}

#[cfg(test)]
mod tests;

/// Open the hub over `sessions` and run until the player closes it, or the
/// binary closes it once the run is over ([`Sessions::close`]). Each seated
/// character's play window opens as it is seated. The hub's requests run on
/// `runtime`; layouts, presets, keys and pictures are kept in `data`, the
/// data folder. Blocks the calling thread, which must be the main one.
///
/// # Errors
///
/// The window could not be opened: no display, or no graphics adapter.
pub fn run(sessions: Sessions, runtime: tokio::runtime::Handle, data: &Path) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: Placements::load(data)
            .builder(HUB, [660.0, 520.0])
            .with_title(TITLE),
        ..Default::default()
    };
    let data = data.to_path_buf();
    eframe::run_native(
        TITLE,
        options,
        Box::new(move |creation| {
            sessions.wake().opened(&creation.egui_ctx);
            crate::theme::wear(&creation.egui_ctx);
            #[cfg(feature = "doll-infinite")]
            crate::widget::infinite::open(creation, &data);
            Ok(Box::new(App::new(sessions, runtime, &data)))
        }),
    )
}
