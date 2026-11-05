//! The windows: the hub, and each character's play window, on the main
//! thread.
//!
//! eframe owns the main thread for as long as the windows are open, so the
//! binary runs the sessions and their feeds on its runtime; this draws what the feeds left on the seats, sends
//! what the player typed, and hands the hub's requests to the binary, which
//! owns the session table ([`Sessions`]).
//!
//! The hub is eframe's own window. Each play window is another native window,
//! opened when its character is seated; closing it leaves the character
//! running, and its card brings it back. Closing the hub while other
//! windows are open hides it, and they play on; once none is left Hydra
//! rests, its characters playing, until the windows are asked for again
//! (`App::close_or_hide`). Its Shut down asks first while characters
//! play, and the binary then stops every character in order.
//!
//! A play window keeps its layout and the character's tracked effects in the
//! data folder's `layouts`, by game and name; the presets every character
//! adds from are kept there too, and so are the character's own keys. Every
//! character's keys are the data folder's `keybinds.toml` (`keyed.rs`).
//!
//! Every window opens where it was last left: the data folder's
//! `windows.json` ([`crate::placement`]).

mod editors;
mod highlights;
mod hotbars;
mod import;
mod keyed;
mod logs;
mod macro_editor;
mod map;
mod notes;
mod pair;
mod reports;
mod settings;
mod theme;
mod travel;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use hydra_session::State;
use hydra_ui::theme::Outfit;

use crate::PlayWindow as _;
use crate::hub::{Hub, HubAction, HubView};
use crate::keys::page::KeyChange;
use crate::keys::{self, KeyFile, Keybinds, Macro};
use crate::layout::Library;
use crate::placement::{self, Placements};
use crate::play::{Asked, Pictures, Play, PlayView};
use crate::seat::Seat;
use crate::sessions::{Open, Sessions};
use crate::widget::Character as Other;
use keyed::Later;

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

#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a fact of its own about the windows, none a state of another"
)]
pub(crate) struct App {
    sessions: Sessions,
    runtime: tokio::runtime::Handle,
    hub: Hub,
    /// The performance log, while the hub's Performance is on.
    /// *Performance* as the hub last had it: a change there is Hydra's.
    perf_was: bool,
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
    /// The read of each character's keys file `mine` holds, by the disk
    /// cache's generation: a newer read replaces it.
    mine_read: HashMap<PathBuf, u64>,
    /// Each keys file's text as Hydra holds it -- as read, with the
    /// player's changes made -- by path; `None` for no file.
    key_texts: HashMap<PathBuf, Option<String>>,
    /// Commands a send macro sends once its wait is over.
    later: Vec<Later>,
    /// The game controller, and its files (`pad.rs`).
    pad: crate::pad::Pad,
    /// The bound keys the fork caught this frame, for the play window with
    /// the keyboard.
    caught: Vec<keys::Chord>,
    /// A key the fork caught while the Keys page waits for one, written.
    caught_for_page: Option<String>,
    /// A button pressed on the pad while the Controller page waits for one.
    pad_for_page: Option<&'static str>,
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
    /// Each character's log window, by session, once opened.
    logs: BTreeMap<u32, crate::logs::Logs>,
    /// What the log windows show, kept: each opens on it.
    log_view: crate::logs::Remembered,
    /// The settings menu: Hydra's own pages, and each character's.
    settings: crate::settings_menu::SettingsMenu,
    /// The Editors window: every editor, the keys and the controller among
    /// them.
    editors: crate::editors_menu::EditorsMenu,
    /// The Pair window: the web page's address and its code.
    pairing: pair::Pairing,
    /// The Keys page waited for a key last frame.
    page_waits: bool,
    /// Where each window was left, kept.
    placements: Placements,
    /// The themes there are: the built-ins and the `themes` folder's.
    themes: hydra_ui::theme::Themes,
    /// The name of the theme worn; `None` until one is, or when it is to be
    /// worn again.
    worn: Option<String>,
    /// Why the theme chosen is not worn, when it is not.
    theme_problem: Option<String>,
    /// The theme editor.
    themer: crate::theme_editor::Editor,
    /// The editor's draft, worn on every window while it is being edited.
    preview: Option<hydra_ui::theme::Outfit>,
    /// The fonts a theme names, loaded into egui.
    fonts: crate::fonts::Fonts,
    /// The fonts egui had when the theme was last worn: worn again when
    /// they change, the frame after fonts are given.
    worn_fonts: std::collections::BTreeSet<String>,
    /// The fonts a theme may name, for the editor: looked for when it
    /// first opens.
    font_names: Option<crate::theme_editor::Names>,
    /// The icons folder an icon's row on the settings menu offers, and when
    /// it was read: read again at most once a second.
    icon_folder: Option<(
        std::time::Instant,
        Option<u32>,
        crate::hotbar_editor::icon::Folder,
    )>,
    /// The type of the theme Hydra wears: its fonts are given to egui with
    /// each character's own.
    hub_kind: hydra_ui::theme::Type,
    /// Each character's own theme and accent, as its file says.
    looks: hydra_board::looks::Looks,
    /// The themes folder's files and their modified times, as last looked
    /// at: read again when they change.
    theme_files: Vec<(PathBuf, Option<std::time::SystemTime>)>,
    /// The number of the last thing Hydra told that the hub has shown.
    told_seen: u64,
    /// The highlights editor.
    highlighter: crate::highlight_editor::Editor,
    /// The stream rules' editor, on the Streams page.
    stream_editor: crate::stream_editor::Editor,
    /// The Editors window's Lookout page.
    lookout_editor: crate::lookout_editor::LookoutEditor,
    /// The Editors window's Aliases page.
    alias_editor: crate::alias_editor::AliasEditor,
    /// The hotbar editor (`.hotbars`).
    hotbar_editor: crate::hotbar_editor::Editor,
    /// The macro editor, on the Macros page.
    macro_editor: crate::macro_editor::Editor,
    /// The hotbars of a character the editors work through while it is not
    /// playing, by its game and name: a cache over its files, as its
    /// window would keep.
    offline_hotbars: Option<((String, String), crate::hotbars::Hotbars)>,
    /// The Map Explorer, in a window of its own.
    explorer: crate::explorer::Explorer,
    /// The Survey window.
    surveyor: crate::surveyor::Surveyor,
    /// The Reports window.
    reports: crate::reports::Reports,
    /// The design every character's card on the hub is drawn from, and
    /// its editor.
    cards: crate::card::Cards,
    /// The map, for the minimaps, and each character followed on it.
    mapped: map::Mapped,
    /// Whether the hub shows, or was closed while other windows were open.
    hub_shown: HubShown,
    /// A frame panicked: every window is closing, and nothing more is
    /// drawn.
    faulted: bool,
}

/// Whether the hub shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum HubShown {
    #[default]
    Showing,
    /// Opened for the play windows alone: hidden on its first frame, since
    /// a window made hidden can still be shown as its first child window
    /// is made.
    Hiding,
    /// Closed while other windows were open: hidden, and they play on until
    /// the last of them closes.
    Hidden,
}

impl App {
    /// The windows over `sessions`, asking on `runtime`, keeping what they
    /// keep in `data`.
    fn new(sessions: Sessions, runtime: tokio::runtime::Handle, data: &Path) -> Self {
        sessions.load_own(data);
        let layouts = data.join("layouts");
        let mut app = Self {
            sessions,
            runtime,
            hub: Hub::default(),
            perf_was: false,
            characters: BTreeMap::new(),
            presets: Library::load(Some(layouts.clone())),
            layouts,
            data: data.to_path_buf(),
            pictures: None,
            keys_file: keys::path(data),
            keys: Keybinds::default(),
            keys_said: Vec::new(),
            mine: HashMap::new(),
            mine_read: HashMap::new(),
            key_texts: HashMap::new(),
            later: Vec::new(),
            pad: crate::pad::Pad::new(data),
            caught: Vec::new(),
            caught_for_page: None,
            pad_for_page: None,
            focused: None,
            keyboard_now: None,
            catch_again: true,
            clear_sends: false,
            numlock: None,
            logs: BTreeMap::new(),
            log_view: crate::logs::Remembered::load(data),
            settings: crate::settings_menu::SettingsMenu::default(),
            editors: crate::editors_menu::EditorsMenu::default(),
            pairing: pair::Pairing::default(),
            page_waits: false,
            placements: Placements::load(data),
            themes: hydra_ui::theme::Themes::load(&data.join("themes")),
            worn: None,
            theme_problem: None,
            themer: crate::theme_editor::Editor::default(),
            preview: None,
            fonts: crate::fonts::Fonts::new(data),
            worn_fonts: std::collections::BTreeSet::new(),
            font_names: None,
            icon_folder: None,
            hub_kind: hydra_ui::theme::Type::default(),
            looks: hydra_board::looks::Looks::default(),
            theme_files: Vec::new(),
            told_seen: 0,
            highlighter: crate::highlight_editor::Editor::default(),
            stream_editor: crate::stream_editor::Editor::default(),
            lookout_editor: crate::lookout_editor::LookoutEditor::default(),
            alias_editor: crate::alias_editor::AliasEditor::default(),
            explorer: crate::explorer::Explorer::default(),
            reports: crate::reports::Reports::default(),
            surveyor: crate::surveyor::Surveyor::default(),
            cards: crate::card::Cards::load(data),
            hotbar_editor: crate::hotbar_editor::Editor::default(),
            macro_editor: crate::macro_editor::Editor::default(),
            offline_hotbars: None,
            mapped: map::Mapped::default(),
            hub_shown: HubShown::Showing,
            faulted: false,
        };
        app.hub.chat = crate::chat::Chat::load(data);
        app.read_keys();
        // What is wrong in the controller file, or why no pad is read.
        if !app.pad.said.is_empty() {
            app.hub.tell(app.pad.said.join(" "));
        }
        let (web, problem) = {
            let own = app.sessions.own();
            (own.web(), own.problem().map(str::to_owned))
        };
        app.sessions.want_web(web);
        if let Some(why) = problem {
            app.hub
                .tell(format!("{} is not used: {why}", crate::own::FILE));
        }
        for why in app.themes.problems.clone() {
            app.hub.tell(format!("A theme was not read: {why}"));
        }
        app
    }

    /// A play window for each seat new since the last frame, open; none for
    /// a seat gone. A seat gone has closed its window: the next of its name
    /// -- the same character, connected again -- opens where that one was
    /// left, not where it had opened.
    ///
    /// A play window opens where the character still plays and its window
    /// is kept (`Seat::window_kept`): a character new to the board, unless
    /// it was started headless or for the web; and, as the windows open
    /// again, one whose window was open as they last closed. None for a
    /// character that has quit, none the player closed: its card opens it.
    fn seat(&mut self, seats: &[Arc<Seat>]) {
        let placements = &mut self.placements;
        // The windows of the characters gone, by game and name: a character
        // reconnected is a new seat, and takes its window over as it was.
        let gone: Vec<u32> = self
            .characters
            .keys()
            .copied()
            .filter(|id| !seats.iter().any(|seat| seat.id == *id))
            .collect();
        let mut left: Vec<(String, String, Play)> = Vec::new();
        for id in gone {
            if let Some(character) = self.characters.remove(&id) {
                placements.closed(&placement::seat_key("play", &character.seat));
                left.push((
                    character.seat.game.clone(),
                    character.seat.name.clone(),
                    character.play,
                ));
            }
        }
        for seat in seats {
            if self.characters.contains_key(&seat.id) {
                continue;
            }
            let carried = left
                .iter()
                .position(|(game, name, _)| *game == seat.game && *name == seat.name)
                .map(|at| left.swap_remove(at).2);
            let mut play = match carried {
                Some(mut play) => {
                    play.reseat(seat.id);
                    play
                }
                None => Play::new(
                    seat.id,
                    &seat.name,
                    seat.instance.clone(),
                    Some(self.layouts.clone()),
                ),
            };
            play.share_menus(seat.menus());
            self.characters.insert(
                seat.id,
                Character {
                    play,
                    seat: Arc::clone(seat),
                    open: seat.window_kept() && seat.lifecycle() != State::Closed,
                },
            );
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
            HubAction::ShowEach(ids) => {
                for id in ids {
                    self.act(context, HubAction::Show(id));
                }
            }
            HubAction::Ask(request) => self.sessions.ask(request, &self.runtime),
            HubAction::Log(id) => {
                if let Some(seat) = self.characters.get(&id).map(|c| Arc::clone(&c.seat)) {
                    self.open_log(&seat);
                }
            }
            HubAction::Menu(choice) => self.menu_chosen(choice, None),
            HubAction::Update => self.sessions.fetch_update(),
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

    /// What the Skill trainer widget on `seat` asked, done.
    fn trainer_asked(&self, seats: &[Arc<Seat>], seat: &Seat, ask: crate::trainer::Ask) {
        use crate::trainer::{Ask, Asked as For};
        match ask {
            Ask::Load | Ask::Web => {
                seat.ask_goals(if ask == Ask::Load {
                    For::Trainer
                } else {
                    For::Web
                });
                seat.send("goals");
            }
            Ask::Change(change) => seat.change_goals(change),
            // Kept by the play window, which never passes one on.
            Ask::Profile(_) => {}
            Ask::Apply => {
                if let Some(seat) = seats.iter().find(|each| each.id == seat.id) {
                    seat.apply_goals(&self.runtime, self.sessions.wake());
                }
            }
        }
    }

    /// `text`, a chain, run on `seat`'s session; one that reads wrong is
    /// said in the story and nothing is sent.
    fn run_chain(seat: &Seat, text: &str) {
        match hydra_session::steps::steps(text) {
            Ok(steps) => seat.run_steps(steps),
            Err(why) => {
                let said = hydra_session::Notice::line(
                    hydra_session::NoticeKind::Warn,
                    format!("Not run: {why}."),
                )
                .answering();
                seat.story().push(hydra_ui::Shown::Said(said));
            }
        }
    }

    /// What a play window asked for, done.
    fn asked(&mut self, context: &egui::Context, seats: &[Arc<Seat>], seat: &Seat, asked: Asked) {
        match asked {
            Asked::Send(line) => {
                if !self.window_command(seat, &line) {
                    seat.typed(&line, false);
                }
            }
            Asked::Chain(text) => Self::run_chain(seat, &text),
            Asked::Press { bar, id } => {
                let pressed = {
                    let story = seat.story();
                    match (self.characters.get_mut(&seat.id), story.world()) {
                        (Some(character), Some(world)) => {
                            character.play.hotbar_press((&bar, &id), &world)
                        }
                        _ => Err("Not yet: the character is not known yet.".to_owned()),
                    }
                };
                match pressed {
                    Ok(chain) => Self::run_chain(seat, &chain),
                    Err(why) => {
                        let said =
                            hydra_session::Notice::line(hydra_session::NoticeKind::Warn, why)
                                .answering();
                        seat.story().push(hydra_ui::Shown::Said(said));
                    }
                }
            }
            Asked::Quietly(line) => seat.send(&line),
            Asked::FromGame(line) => {
                let symbols = (self.symbol_of(seat), self.lich_symbol_of(seat));
                match crate::play::game_line(&line, symbols) {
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
            Asked::Command(line) => seat.send(&format!("{}{line}", self.symbol_of(seat))),
            Asked::Trainer(ask) => self.trainer_asked(seats, seat, ask),
            Asked::SavePreset(preset) => self.presets.keep(preset),
            Asked::ForgetPreset(name) => self.presets.forget(&name),
            Asked::UseSet(chosen) => {
                let done = self.key_change(seat, &KeyChange::Choose(chosen));
                if self.editors.open {
                    self.editors.tell(done.unwrap_or_else(|why| why));
                }
            }
            Asked::Character(n) => self.bring(context, seats, n),
            Asked::StreamRule(brought) => self.bring_rule(*brought),
            Asked::KeepCombat(keep) => {
                let done = hydra_board::stream_rules::change(
                    &self.data,
                    &self.sessions.stream_rules(),
                    move |rules| rules.keep_combat(keep),
                );
                let (kind, said) = match done {
                    Ok(said) => (hydra_session::NoticeKind::Info, said),
                    Err(why) => (hydra_session::NoticeKind::Warn, why),
                };
                let said = hydra_session::Notice::line(kind, said).answering();
                seat.story().push(hydra_ui::Shown::Said(said));
            }
            Asked::FightPart(fight, runs) => {
                let whose = format!("{}:{}", seat.game, seat.name);
                let (kind, said) =
                    match hydra_board::stream_rules::mark_fight(&self.data, &whose, &runs, fight) {
                        Ok(said) => (hydra_session::NoticeKind::Info, said),
                        Err(why) => (hydra_session::NoticeKind::Warn, why),
                    };
                let said = hydra_session::Notice::line(kind, said).answering();
                seat.story().push(hydra_ui::Shown::Said(said));
            }
            Asked::Settings(page) => {
                let whose = format!("{}:{}", seat.game, seat.name);
                self.settings.open_at(Some(whose), page.as_deref());
                context.send_viewport_cmd_to(settings::viewport(), egui::ViewportCommand::Focus);
            }
            Asked::ReloadKeys => self.read_keys(),
            Asked::Log => self.open_log(seat),
            Asked::Menu(choice) => self.menu_chosen(choice, Some(seat)),
            // This character's window alone, kept with its layout.
            Asked::Zoom(by) => {
                let from = context.viewport_zoom_factor(seat.viewport());
                if let Some(character) = self.characters.get_mut(&seat.id) {
                    character.play.zoom_by(by, from);
                }
            }
            Asked::Room { id, brief } => {
                let lines = self
                    .mapped
                    .described(id, brief)
                    .unwrap_or_else(|| vec![format!("The map has no room {id}.")]);
                let said = hydra_session::Notice::prose(hydra_session::NoticeKind::Info, lines);
                seat.story().push(hydra_ui::Shown::Said(said.answering()));
            }
        }
    }

    /// The hub hidden, shown again, or every window closed.
    ///
    /// Closing the hub while another window is open -- a play window, a
    /// log, the settings, an editor -- hides it, and the others play on;
    /// once the last of them closes, or the hub is closed with none open,
    /// every window closes and Hydra rests. Shutting down closes them all.
    /// `hydra` launched again shows the hub (`Wake::raise`).
    ///
    /// A window is hidden before eframe lets it go: on Windows a window let
    /// go is destroyed only when its event loop runs again, which it does
    /// not while Hydra rests, so one left showing would stay on the screen,
    /// frozen.
    fn close_or_hide(&mut self, context: &egui::Context) {
        if self.sessions.wake().raised() {
            self.hub_shown = HubShown::Showing;
            context.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            context.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            context.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        // A play window asked to the front, the hub left as it is.
        for id in self.sessions.wake().raised_seats() {
            self.act(context, HubAction::Show(id));
        }
        if self.sessions.wake().gathering() {
            self.placements.gather(context, Instant::now());
        }
        if self.hub_shown == HubShown::Hiding {
            context.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            self.hub_shown = HubShown::Hidden;
        }
        let hidden = self.hub_shown == HubShown::Hidden;
        // Every window eframe has open, the hub's own among them; and a play
        // window wanted open, which on the windows' first frame is not yet.
        let others = context.input(|input| input.raw.viewports.len() > 1)
            || self.characters.values().any(|character| character.open);
        let asked = context.input(|input| input.viewport().close_requested());
        if self.sessions.closing() || (!others && (asked || hidden)) {
            self.write_waiting();
            context.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            // A close the player asked for goes ahead on its own.
            if !asked {
                context.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        } else if asked {
            self.write_waiting();
            context.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            context.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            self.hub_shown = HubShown::Hidden;
        }
        if self.hub_shown == HubShown::Hidden {
            // A frame now and then, hidden, to see the last window close.
            context.request_repaint_after(Duration::from_secs(1));
        }
    }

    /// The windows are closing: a layout change still waiting on a held
    /// button, every window's place, and whatever else waits to be written,
    /// written first; and which play windows are open, for the windows
    /// opened again.
    fn write_waiting(&mut self) {
        for character in self.characters.values() {
            character.seat.keep_window(character.open);
        }
        for character in self
            .characters
            .values_mut()
            .filter(|character| character.open)
        {
            character.play.keep_waiting_layout();
        }
        self.placements.save();
        crate::store::flush();
    }

    /// Each open play window, drawn in its own native window, with the
    /// keys pressed in it done; then what each asked, done.
    #[expect(
        clippy::too_many_lines,
        reason = "one window's frame in order: its keys, its view, what it asked"
    )]
    fn play_windows(&mut self, context: &egui::Context, seats: &[Arc<Seat>], began: Instant) {
        // Where each is on the map, once a window has a minimap.
        let wanted = self
            .characters
            .values()
            .any(|character| character.play.maps());
        let seen: Vec<(u32, Option<Arc<hydra_session::Snapshot>>)> = self
            .characters
            .values()
            .map(|character| (character.seat.id, character.seat.snapshot()))
            .collect();
        let mut maps = self.mapped.views(&self.data, wanted, &seen);
        // The route travel shows each, by the roster's name for it.
        for character in self.characters.values() {
            let seat = &character.seat;
            let name = format!("{}:{}", seat.game, seat.name);
            match maps.get_mut(&seat.id) {
                Some(hydra_map::MinimapView::Here { route, .. }) => {
                    *route = hydra_map::shown_route(&name);
                }
                // A course is sailed out: in port again, it comes off.
                Some(hydra_map::MinimapView::Ocean {
                    sailing: hydra_map::Sailing::Docked { .. },
                    ..
                }) => hydra_map::show_course(&name, None),
                Some(hydra_map::MinimapView::Ocean { course, .. }) => {
                    *course = hydra_map::shown_course(&name);
                }
                _ => {}
            }
        }
        if maps
            .values()
            .any(|view| matches!(view, hydra_map::MinimapView::Waiting(_)))
            && self.mapped.busy()
        {
            // The map loads and its areas are laid out with no event to
            // say so; laid out, a map still waiting -- a room not on it, a
            // character not placed yet -- waits for the next event.
            context.request_repaint_after(Duration::from_millis(500));
        }
        let now = Instant::now();
        let travels: BTreeMap<u32, crate::widget::travel::TravelView> = self
            .characters
            .values()
            .filter(|character| character.play.travels())
            .filter_map(|character| {
                let seat = &character.seat;
                Some((seat.id, travel::Saved::view(&self.data, seat, now)?))
            })
            .collect();
        let notes: BTreeMap<u32, crate::widget::notes::NotesView> = self
            .characters
            .values()
            .filter(|character| character.play.notes())
            .filter_map(|character| {
                let seat = &character.seat;
                Some((seat.id, notes::Saved::view(&self.data, seat, now)?))
            })
            .collect();
        let trainers: BTreeMap<u32, crate::trainer::TrainerView> = self
            .characters
            .values()
            .map(|character| (character.seat.id, character.seat.trainer()))
            .collect();
        let everyone: Vec<(u32, Other)> = self
            .characters
            .values()
            .map(|character| {
                let seat = &character.seat;
                let other = Other {
                    name: seat.name.clone(),
                    game: seat.game.clone(),
                    snapshot: seat.snapshot(),
                    minimap: maps.get(&seat.id).cloned(),
                };
                (seat.id, other)
            })
            .collect();
        // The pad, read: its presses are the play window's with the
        // keyboard, by that character's binds.
        let (pad_said, pad_connected) = self.pad.poll();
        // The Controller page waiting for a button has the first pressed.
        if self.editors.waiting_for_button()
            && let Some(button) = self.pad.take_press()
        {
            self.pad_for_page = Some(button);
        }
        if pad_connected {
            context.request_repaint_after(Duration::from_millis(50));
        }
        let pad_session = self.focused.as_ref().map(|(session, _)| *session);
        let pad_binds = pad_session
            .and_then(|session| self.characters.get(&session))
            .map(|character| character.seat.clone())
            .map(|seat| {
                let own =
                    crate::pad::character_path(&self.layouts, seat.instance.as_deref(), &seat.name);
                (seat, self.pad.binds(&own))
            });
        for said in pad_said {
            match &pad_binds {
                Some((seat, _)) => {
                    let said = hydra_session::Notice::line(hydra_session::NoticeKind::Info, said);
                    seat.story().push(hydra_ui::Shown::Said(said));
                }
                None => self.hub.tell(said),
            }
        }
        let pad_held = self.pad.held().clone();
        // The rumbles every character's highlights called for, and the
        // moments of the character the pad drives.
        let highlight_rumbles: Vec<String> = self
            .characters
            .values()
            .flat_map(|character| character.seat.rumbles())
            .collect();
        if let Some((seat, binds)) = &pad_binds {
            let snapshot = seat.snapshot();
            let state = snapshot.as_deref().map(|snapshot| &snapshot.state);
            self.pad.rumble(binds, (seat.id, state), highlight_rumbles);
        }
        let pad_portals = pad_session.map_or_else(Vec::new, |session| self.mapped.portals(session));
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
        // Each character's own look, and the fonts it names given.
        let hydras = self.hydras_theme();
        let outfits: BTreeMap<u32, Option<Outfit>> = self
            .characters
            .values()
            .map(|character| {
                let seat = &character.seat;
                let outfit = seat.instance.as_deref().and_then(|instance| {
                    self.looks
                        .outfit(&self.data, (instance, &seat.name), &self.themes, &hydras)
                });
                (seat.id, outfit)
            })
            .collect();
        // The streams the stream rules make and the lookout's, offered for a
        // window beside the game's.
        let streams = self.sessions.own_streams();
        let combat_kept = self.sessions.stream_rules().current().rules().combat_kept();
        let tags: BTreeMap<u32, hydra_model::targetid::Style> = self
            .characters
            .values()
            .filter_map(|character| {
                let seat = &character.seat;
                let instance = seat.instance.as_deref()?;
                let style = self.looks.tags(&self.data, (instance, &seat.name))?;
                Some((seat.id, style))
            })
            .collect();
        // Each character's history keeps lines as its General page says.
        let (looks, data) = (&self.looks, &self.data);
        for character in self.characters.values_mut() {
            let seat = &character.seat;
            // The history keeps lines as the character's General page says;
            // the story's sorting and length are the board's upkeep's.
            let kept = seat
                .instance
                .as_deref()
                .map_or_else(hydra_ui::history::Kept::default, |instance| {
                    looks.history(data, (instance, &seat.name))
                });
            character.play.history_kept(&kept);
        }
        self.give_fonts(context);
        let (mut asks, mut sends, mut focused) = (Vec::new(), Vec::new(), Vec::new());
        asks.extend(self.hotbar_pressed());
        let (keybinds, mine) = (&self.keys, &self.mine);
        let (caught, numlock, presets) = (&mut self.caught, self.numlock, &self.presets);
        let pad = &mut self.pad;
        for character in self.characters.values_mut().filter(|c| c.open) {
            let seat = Arc::clone(&character.seat);
            let file = files.get(&seat.id);
            let own = file.and_then(|file| mine.get(file)).map(|(mine, _)| mine);
            let keys = keybinds.of(own);
            let (keys_said, chosen) = said
                .get(&seat.id)
                .map_or((&[][..], 0), |(said, chosen)| (said.as_slice(), *chosen));
            let play = &mut character.play;
            // Everyone but this window's own: by its seat, not its name,
            // which another game may share.
            let others: Vec<Other> = everyone
                .iter()
                .filter(|(id, _)| *id != seat.id)
                .map(|(_, other)| other.clone())
                .collect();
            let place = placement::seat_key("play", &seat);
            // With Hydra's own title bar the window has no system frame;
            // egui sends the change when the setting flips. On macOS the
            // frame stays, its title bar hidden and its buttons kept over
            // Hydra's bar.
            let own = play.own_title_bar();
            let builder = self
                .placements
                .builder(&place, [980.0, 680.0])
                .with_title(format!("{} — {TITLE}", seat.name));
            let builder = if cfg!(target_os = "macos") {
                builder
                    .with_fullsize_content_view(own)
                    .with_titlebar_shown(!own)
                    .with_title_shown(!own)
            } else {
                builder.with_decorations(!own)
            };
            self.placements.opened_as(&place, seat.viewport());
            // What every pass asks, kept: a key is in the first pass alone.
            let (mut asked, mut pressed_sends, mut has) = (Vec::new(), Vec::new(), false);
            let mut seen = None;
            let outfit = outfits.get(&seat.id).and_then(Option::as_ref);
            // Drawn at its layout's zoom, else Hydra's: its window keeps its
            // size, what is in it grows or shrinks.
            context.set_viewport_zoom_factor(seat.viewport(), play.zoom());
            let closed = context.show_viewport_immediate(seat.viewport(), builder, |ui, _| {
                let drawing = Instant::now();
                let worn = crate::theme::wearing(ui.ctx(), outfit);
                seen = Some(ui.input(|input| input.viewport().clone()));
                let (mut pressed, focus) = keyed::pressed(ui, keys, play, caught);
                has |= focus;
                let snapshot = seat.snapshot();
                let story = seat.story();
                // The pad drives the window with the keyboard.
                let pad_here = pad_binds
                    .as_ref()
                    .filter(|(pad_seat, _)| pad_seat.id == seat.id)
                    .map(|(_, binds)| binds);
                let mut pad_notes = Vec::new();
                if let Some(binds) = pad_here {
                    let window = crate::pad::Window {
                        session: seat.id,
                        snapshot: snapshot.as_deref(),
                        story: &story,
                        portals: &pad_portals,
                    };
                    let driven = pad.drive(ui.ctx(), binds, play, &window);
                    pressed.extend(driven.made);
                    asked.extend(driven.hydra.into_iter().map(Asked::Command));
                    pad_notes = driven.said;
                }
                for made in pressed {
                    match made {
                        Macro::Fill(text) => play.fill(&text),
                        Macro::Act(action) => asked.extend(keyed::asked(ui.ctx(), play, action)),
                        send @ Macro::Send(_) => pressed_sends.push(send),
                        // Sent as a click on it would be: what its state
                        // chooses now.
                        Macro::Hotbar { bar, button } => {
                            let pressed = story
                                .world()
                                .map(|world| play.hotbar_press((&bar, &button), &world));
                            match pressed {
                                Some(Ok(command)) => asked.push(Asked::Chain(command)),
                                Some(Err(why)) => pad_notes.push(why),
                                None => {}
                            }
                        }
                        Macro::Run(name) => {
                            let run = story.world().map(|world| play.macro_run(&name, &world));
                            match run {
                                Some(Ok(chain)) => asked.push(Asked::Chain(chain)),
                                Some(Err(why)) => pad_notes.push(why),
                                None => {}
                            }
                        }
                    }
                }
                let commands = seat.command_words();
                let view = PlayView {
                    name: &seat.name,
                    lifecycle: seat.lifecycle(),
                    snapshot: snapshot.as_deref(),
                    story: &story,
                    others: &others,
                    presets,
                    numlock,
                    keys: keys_said,
                    set: chosen,
                    minimap: maps.get(&seat.id),
                    travel: travels.get(&seat.id),
                    notes: notes.get(&seat.id),
                    trainer: trainers.get(&seat.id),
                    tags: tags.get(&seat.id).copied(),
                    symbol: seat.symbol(),
                    commands: &commands,
                    streams: &streams,
                    combat_kept,
                };
                // The theme's frame, when it names one: the content keeps
                // inside it, and it is painted over the panel after.
                let framed = crate::frames::worn(ui.ctx());
                let margin = framed.as_ref().map_or(0.0, crate::frames::Worn::margin);
                asked.extend(
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE.inner_margin(margin))
                        .show(ui, |ui| play.show(ui, &view))
                        .inner,
                );
                if let Some(framed) = &framed {
                    framed.paint(ui.painter(), ui.max_rect());
                }
                if let Some(binds) = pad_here {
                    if pad.legend {
                        crate::pad::legend(ui.ctx(), binds, &pad_held);
                    }
                    let state = snapshot.as_deref().map(|snapshot| &snapshot.state);
                    pad.interact_line(ui.ctx(), seat.id, state);
                    let window = crate::pad::Window {
                        session: seat.id,
                        snapshot: snapshot.as_deref(),
                        story: &story,
                        portals: &pad_portals,
                    };
                    pad.draw_wheel(ui.ctx(), binds, &window);
                }
                drop(story);
                // Its lines drawn: each shown since the last frame is timed,
                // and the frame itself (`hydra_ui::perf`).
                let done = Instant::now();
                let mut story = seat.story();
                for note in pad_notes {
                    let note = hydra_session::Notice::line(hydra_session::NoticeKind::Info, note);
                    story.push(hydra_ui::Shown::Said(note));
                }
                story.painted(began, done);
                story.perf.paint.push(done - drawing);
                drop(story);
                // Counted between events: a clock widget's seconds, drawn
                // again as each whole second turns, and oftener in
                // roundtime, whose bar runs.
                if let Some(snapshot) = snapshot.as_ref() {
                    let state = &snapshot.state;
                    if state.in_roundtime() == Some(true) {
                        ui.ctx().request_repaint_after(Duration::from_millis(200));
                    } else if let Some(next) = state.until_next_second() {
                        ui.ctx().request_repaint_after(next);
                    }
                }
                drop(worn);
                ui.ctx().input(|input| input.viewport().close_requested())
            });
            if let Some(seen) = &seen {
                self.placements.note(&place, seen, Instant::now());
            }
            // Closing a play window leaves its character running.
            if closed {
                character.open = false;
                // A layout change waiting on a drag is kept as it closes.
                character.play.keep_waiting_layout();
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
        }
        for (session, file) in focused {
            self.took_keyboard(session, file);
        }
        for (seat, made) in sends {
            Self::send_macro(&seat, &made);
        }
        for (seat, asked) in asks {
            self.asked(context, seats, &seat, asked);
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let context = ui.ctx().clone();
        if self.faulted {
            close_all(&context);
            return;
        }
        let drawn = shielded(|| {
            self.catch(frame);
            self.caught_pressed(
                frame.numpad_keys(),
                frame.captured_keys(),
                cfg!(target_os = "macos"),
            );
            self.draw(ui);
        });
        if !drawn {
            // What the windows hold may be half changed: drawn no more, and
            // nothing of it written.
            self.faulted = true;
            eprintln!(
                "[hydra] the windows met a fault and close; every character plays on, \
                 and `hydra` opens them again"
            );
            close_all(&context);
            return;
        }
        crate::opened(crate::FIRST_FRAME);
    }
}

/// Run `frame`, a panic in it caught: `false` when one was. Every window is
/// drawn on the one thread, so a panic in any of them would otherwise end
/// Hydra and every character with it; caught, the windows close and the
/// characters play on.
fn shielded(frame: impl FnOnce()) -> bool {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(frame)).is_ok()
}

/// Close every window: each hidden first, as [`App::close_or_hide`] says
/// why, then the hub, whose closing lets them all go.
fn close_all(context: &egui::Context) {
    let open: Vec<egui::ViewportId> =
        context.input(|input| input.raw.viewports.keys().copied().collect());
    for id in open {
        context.send_viewport_cmd_to(id, egui::ViewportCommand::Visible(false));
    }
    context.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Close);
}

impl App {
    /// The hub, and each play window over it, with the keys pressed in them
    /// done: all of a frame but the fork's keys, which come through eframe.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let began = Instant::now();
        let context = ui.ctx().clone();
        // Where every window finds the frames its theme names.
        crate::frames::keep_frames(&context, &self.data);
        // What every window opening this frame is made at; the zoom set
        // below takes from the next.
        self.placements.drawn_at(context.zoom_factor());
        self.wear_theme(&context);
        let own = self.sessions.own();
        crate::play::set_banner(&context, own.banner());
        crate::story_picture::set_rules(
            &context,
            crate::story_picture::Rules {
                shown: own.story_pictures(),
                folder: own.pictures_folder(),
            },
        );
        // Every window drawn at the zoom kept, but a play window whose
        // layout has a zoom of its own.
        if (context.zoom_factor() - own.zoom()).abs() > 0.001 {
            context.set_zoom_factor(own.zoom());
        }
        drop(own);
        // What Hydra told since the hub last looked: highlights or stream
        // rules that cannot be used, a file that would not write.
        let (seen, told) = self.sessions.told_since(self.told_seen);
        self.told_seen = seen;
        for said in told {
            self.hub.tell(said);
        }
        let glance = self.sessions.glance(Instant::now());
        self.seat(&glance.seats);
        self.close_or_hide(&context);
        if glance.said.is_some() {
            // A frame when the answer is due to go.
            context.request_repaint_after(Duration::from_secs(1));
        }
        // The merged lines are held while the hub alone is drawn: each feed
        // takes the same lock to offer its lines, and would wait out every
        // other window's drawing were it held for the frame.
        // The streams of the player's own, offered on the Chat card and
        // merged while it shows them.
        self.hub.chat.offer_streams(&self.sessions.own_streams());
        let asked = {
            let merged = self.sessions.merged();
            let mut merged = merged
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            merged.merge_also(self.hub.chat.streams());
            let view = HubView {
                seats: &glance.seats,
                offered: &glance.offered,
                roster: &glance.roster,
                teams: &glance.teams,
                listing: glance.listing.as_ref(),
                said: glance.said.as_deref(),
                update: glance.update.as_ref(),
                card: &self.cards.design,
                merged: &merged,
            };
            egui::CentralPanel::default()
                .show(ui, |ui| self.hub.show(ui, &view))
                .inner
        };
        if let Some(action) = asked {
            self.act(&context, action);
        }
        if let Some(next) = self.send_due(&glance.seats, Instant::now()) {
            context.request_repaint_after(next);
        }
        self.keyboard_now = None;
        self.play_windows(&context, &glance.seats, began);
        self.log_windows(&context, &glance.seats);
        self.settings_window(&context, &glance);
        self.editors_window(&context, &glance);
        self.pair_window(&context, &glance);
        self.explorer_window(&context, &glance.seats);
        self.survey_window(&context);
        self.reports_window(&context, &glance.seats);
        self.left_keyboard();
        // What was copied in a story this frame, kept with its links for
        // `.note clip`: the copy goes to the clipboard as it always did.
        let copied = context.output(|output| {
            output.commands.iter().find_map(|command| match command {
                egui::OutputCommand::CopyText(text) => Some(text.clone()),
                _ => None,
            })
        });
        if let Some(copied) = copied {
            hydra_board::clip::keep_copied(&glance.seats, &copied);
        }
        let seen = context.input(|input| input.viewport().clone());
        self.placements.note(HUB, &seen, Instant::now());
        if let Some(after) = self.placements.save_due(Instant::now()) {
            context.request_repaint_after(after);
        }
        // The whole frame, every window of it, for each character's
        // performance (`hydra_ui::perf`).
        let took = began.elapsed();
        for seat in &glance.seats {
            seat.story().perf.frame.push(took);
        }
        // Performance is one switch for the windows and the terminals: the
        // hub's change is made Hydra's, a terminal's shown here.
        if self.hub.perf != self.perf_was {
            self.sessions.set_perf(self.hub.perf);
        }
        self.hub.perf = self.sessions.perf();
        self.perf_was = self.hub.perf;
    }
}

#[cfg(test)]
pub(crate) mod tests;

/// How the windows are drawn: on Windows by one graphics API alone, the
/// one `chosen` on Hydra's General page, or, with none chosen, Vulkan where the
/// computer's graphics card has it and DirectX 12 otherwise. wgpu otherwise
/// opens every API it knows to choose among them, and each loads its driver
/// for the life of the process, Vulkan's beside DirectX's, a hundred
/// megabytes and more of driver for nothing. Vulkan first: DirectX 12's
/// device can take half a minute to open on some computers, with overlays
/// and drivers in its way, where Vulkan's opens at once. DirectX 12 is
/// there to choose where Vulkan's driver crashes. `WGPU_BACKEND` still
/// chooses over both.
fn graphics(chosen: crate::own::Graphics) -> eframe::egui_wgpu::WgpuConfiguration {
    use crate::own::Graphics;
    let mut config = eframe::egui_wgpu::WgpuConfiguration::default();
    if cfg!(windows)
        && eframe::wgpu::Backends::from_env().is_none()
        && let eframe::egui_wgpu::WgpuSetup::CreateNew(create) = &mut config.wgpu_setup
    {
        create.instance_descriptor.backends = match chosen {
            Graphics::Auto => windows_backend(),
            Graphics::Vulkan => eframe::wgpu::Backends::VULKAN,
            Graphics::DirectX12 => eframe::wgpu::Backends::DX12,
        };
    }
    config
}

/// Vulkan, when a graphics card here answers to it; DirectX 12 otherwise.
/// Asked of a Vulkan instance of its own, before the windows' own is made:
/// the driver it loads is the one the windows then use.
fn windows_backend() -> eframe::wgpu::Backends {
    use eframe::wgpu::{Backends, DeviceType, Instance, InstanceDescriptor};
    let mut asked = InstanceDescriptor::new_without_display_handle();
    asked.backends = Backends::VULKAN;
    let probe = Instance::new(asked);
    let card = pollster::block_on(probe.enumerate_adapters(Backends::VULKAN))
        .iter()
        .any(|adapter| adapter.get_info().device_type != DeviceType::Cpu);
    if card {
        Backends::VULKAN
    } else {
        Backends::DX12
    }
}

/// Open the windows over `sessions` -- the hub shown or hidden as `open`
/// says, and each character's play window it keeps -- and run until the
/// last closes, or
/// the binary closes them once the run is over ([`Sessions::close`]). A
/// character seated after opens its play window unless it was started
/// headless or for the web. The hub's requests run on `runtime`; layouts,
/// presets, keys and pictures are kept in `data`, the data folder. Blocks
/// the calling thread, which must be the main one.
///
/// Closed, the windows can be opened again by another call, on the same
/// thread: eframe keeps its event loop between them. What drew them is let
/// go as they close.
///
/// # Errors
///
/// The window could not be opened: no display, or no graphics adapter.
pub fn run(
    sessions: Sessions,
    runtime: tokio::runtime::Handle,
    data: &Path,
    open: Open,
) -> eframe::Result {
    let hidden = open != Open::Hub;
    let options = eframe::NativeOptions {
        viewport: Placements::load(data)
            .builder(HUB, [660.0, 520.0])
            .with_title(TITLE)
            .with_visible(!hidden),
        wgpu_options: graphics(crate::own::graphics(data)),
        ..Default::default()
    };
    let wake = sessions.wake();
    let data = data.to_path_buf();
    let shown = eframe::run_native(
        TITLE,
        options,
        Box::new(move |creation| {
            crate::opened("the window and its graphics are ready");
            sessions
                .wake()
                .opened(std::sync::Arc::new(crate::EguiWindows(
                    creation.egui_ctx.clone(),
                )));
            #[cfg(feature = "doll-infinite")]
            hydra_mem::part(hydra_mem::Part::Doll, || {
                crate::widget::infinite::open(creation, &data);
            });
            let mut app = App::new(sessions, runtime, &data);
            crate::opened("the app is built");
            if hidden {
                app.hub_shown = HubShown::Hiding;
            }
            Ok(Box::new(app))
        }),
    );
    wake.closed();
    shown
}
