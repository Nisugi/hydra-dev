//! One character as its windows see it: what its feed heard and the last
//! snapshot, and the way to send it a line.
//!
//! The window has the main thread; the feed runs on the binary's runtime,
//! beside the session. It hears each event into the story, asks for a fresh
//! snapshot at most every 100 ms while events come, and wakes the hub and the
//! character's play window: each is its own native window, and a repaint of
//! one does not repaint the other.
//! Lines typed in the window go to the session in order, each written at
//! once (`SessionHandle::send_typed`), as the terminal client sends them.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use hydra_model::GameState;
use hydra_protocol::Frame;
use hydra_session::{Event, SessionHandle, Snapshot, State};
use hydra_ui::Story;

use crate::highlights::Highlights;
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::{broadcast, mpsc};

/// How often, at most, the feed asks for a fresh snapshot.
const REFRESH: Duration = Duration::from_millis(100);

/// What draws the board while it is open, as a window toolkit fills it
/// in: asked to draw again when a feed has something new, and to open a
/// link.
pub trait Windows: Send + Sync {
    /// Draw the hub again: the board changed.
    fn repaint(&self);
    /// Draw the hub and the play window of the seat `id` again.
    fn repaint_seat(&self, id: u32);
    /// Open `url` in the browser.
    fn open_url(&self, url: &str);
}

/// The windows to wake when a feed has something new: what draws them
/// while they are open, nothing while Hydra rests. They open and close
/// again and again in one run, each time drawn anew.
///
/// The terminals attached (`hydra-tui`) are woken too, each its own screen,
/// as many as are attached; raising and the windows' being open are the
/// windows' alone.
#[derive(Clone, Default)]
pub struct Wake(Arc<Woken>);

#[derive(Default)]
struct Woken {
    /// What draws the windows, while they are open.
    windows: Mutex<Option<Arc<dyn Windows>>>,
    /// What draws each terminal attached, by the number it was given.
    terminals: Mutex<Vec<(u64, Arc<dyn Windows>)>>,
    /// The number the next terminal attached is given.
    next_terminal: std::sync::atomic::AtomicU64,
    /// The hub is wanted in front, shown again if it was closed: done by
    /// its own next frame, which alone can move it.
    raise: AtomicBool,
    /// The seats whose play windows are wanted in front, opened again if
    /// they were closed: done by the windows' next frame.
    raise_seats: Mutex<Vec<u32>>,
    /// Every window is wanted back on the screen, at its corner: done by
    /// the windows' next frame, the first after they open when they were
    /// closed, so a window left off every monitor is reached.
    gather: AtomicBool,
}

impl std::fmt::Debug for Wake {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Wake")
            .field("open", &self.is_open())
            .finish_non_exhaustive()
    }
}

impl Wake {
    /// The windows are open, drawn by `windows`.
    pub fn opened(&self, windows: Arc<dyn Windows>) {
        *self.lock() = Some(windows);
    }

    /// A terminal attached, drawn by `screen`: the number to say it left by.
    pub fn attached(&self, screen: Arc<dyn Windows>) -> u64 {
        let number = self.0.next_terminal.fetch_add(1, Ordering::Relaxed);
        self.screens().push((number, screen));
        number
    }

    /// The terminal numbered `number` has left.
    pub fn detached(&self, number: u64) {
        self.screens().retain(|(each, _)| *each != number);
    }

    /// How many terminals are attached.
    #[must_use]
    pub fn terminals(&self) -> usize {
        self.screens().len()
    }

    fn screens(&self) -> MutexGuard<'_, Vec<(u64, Arc<dyn Windows>)>> {
        self.0
            .terminals
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Every terminal's screen attached now.
    fn attached_now(&self) -> Vec<Arc<dyn Windows>> {
        self.screens()
            .iter()
            .map(|(_, screen)| Arc::clone(screen))
            .collect()
    }

    /// The windows have closed: nothing to wake until they open again. An
    /// ask to gather the windows holds, for the next opening.
    pub fn closed(&self) {
        *self.lock() = None;
        self.0.raise.store(false, Ordering::Relaxed);
        self.raising().clear();
    }

    /// Bring every window back on the screen, at its corner, one offset
    /// from the next: by the windows' next frame when they are open, else
    /// by their first once they open. Whether they are open now.
    #[must_use]
    pub fn gather(&self) -> bool {
        self.0.gather.store(true, Ordering::Relaxed);
        match self.windows() {
            Some(windows) => {
                windows.repaint();
                true
            }
            None => false,
        }
    }

    /// Whether the windows were asked to gather since last asked: once.
    #[must_use]
    pub fn gathering(&self) -> bool {
        self.0.gather.swap(false, Ordering::Relaxed)
    }

    /// Bring the hub to the front, shown again if it was closed, when the
    /// windows are open: whether they were. The system may only flash it,
    /// when another program has the focus.
    #[must_use]
    pub fn raise(&self) -> bool {
        let Some(windows) = self.windows() else {
            return false;
        };
        self.0.raise.store(true, Ordering::Relaxed);
        windows.repaint();
        true
    }

    /// Whether the hub was asked to the front since this was last asked.
    #[must_use]
    pub fn raised(&self) -> bool {
        self.0.raise.swap(false, Ordering::Relaxed)
    }

    /// Bring the play window of the seat `id` to the front, opened again if
    /// it was closed, when the windows are open: whether they were. The hub
    /// is left as it is.
    #[must_use]
    pub fn raise_seat(&self, id: u32) -> bool {
        let Some(windows) = self.windows() else {
            return false;
        };
        self.raising().push(id);
        windows.repaint();
        true
    }

    /// The seats whose play windows were asked to the front since this was
    /// last asked.
    #[must_use]
    pub fn raised_seats(&self) -> Vec<u32> {
        std::mem::take(&mut *self.raising())
    }

    fn raising(&self) -> MutexGuard<'_, Vec<u32>> {
        self.0
            .raise_seats
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether the windows are open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.lock().is_some()
    }

    fn lock(&self) -> MutexGuard<'_, Option<Arc<dyn Windows>>> {
        self.0
            .windows
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn windows(&self) -> Option<Arc<dyn Windows>> {
        self.lock().clone()
    }

    /// Repaint the hub, and every terminal: the board changed.
    pub fn hub(&self) {
        if let Some(windows) = self.windows() {
            windows.repaint();
        }
        for screen in self.attached_now() {
            screen.repaint();
        }
    }

    /// Open `url` in the browser: the windows', while they are open; else
    /// the terminal attached last, on its own computer.
    fn open(&self, url: &str) {
        if let Some(windows) = self.windows() {
            windows.open_url(url);
        } else if let Some(screen) = self.attached_now().pop() {
            screen.open_url(url);
        }
    }

    /// Repaint the hub and the play window of the seat `id`, and every
    /// terminal.
    pub(crate) fn wake(&self, id: u32) {
        if let Some(windows) = self.windows() {
            windows.repaint_seat(id);
        }
        for screen in self.attached_now() {
            screen.repaint_seat(id);
        }
    }
}

/// One character, for its windows.
#[derive(Debug)]
pub struct Seat {
    /// Its session's number in the host table.
    pub id: u32,
    /// The character's name.
    pub name: String,
    /// The game it plays on, by its code (`GS3`): with the name, which
    /// character it is, since one name can be on two games.
    pub game: String,
    /// The instance that game calls itself (`Prime`), which its layout is
    /// kept by; `None` for a game Hydra does not know.
    pub instance: Option<String>,
    story: Mutex<Story>,
    snapshot: Mutex<Option<Arc<Snapshot>>>,
    lifecycle: Mutex<State>,
    typed: mpsc::UnboundedSender<String>,
    /// Its session's player log, when it keeps one: the log window flushes
    /// it before it reads.
    log: std::sync::OnceLock<hydra_session::PlayerLog>,
    /// The team it was started with, when it was: its windows are kept where
    /// the team puts them.
    team: std::sync::OnceLock<String>,
    /// Its play window was open as the windows last closed, or it came
    /// since: the windows, opened again, open it.
    keeps_window: AtomicBool,
    /// The number the last object's menu was asked by, from any window,
    /// terminal or page: the game's answers are shared, so no two may share
    /// a number.
    menus_asked: Arc<AtomicU32>,
    /// Its session; `None` for a seat over none, in a test.
    handle: Option<SessionHandle>,
    /// The runtime the session runs on, where a chain is run: a window
    /// thread has none of its own.
    runtime: Option<tokio::runtime::Handle>,
    /// Its skill trainer (`trainer.rs`).
    trainer: Mutex<crate::trainer::Trainer>,
    /// The controller rumbles its highlights called for, by their patterns'
    /// names, until the window takes them.
    rumbles: Mutex<Vec<String>>,
    /// How many hunts the combat recorder has closed this run: a window
    /// showing a report runs it again when the count moves.
    hunts_closed: AtomicU64,
    /// The `.hotbar` lines its command line claimed, typed or put by a
    /// script, until the window presses them.
    hotbar_presses: Mutex<Vec<String>>,
}

/// The most presses or rumbles kept for the window: a script that puts more
/// before a frame takes them loses the oldest, rather than banking them.
const KEPT: usize = 32;

/// Keep `item` among `kept`, the oldest let go past [`KEPT`].
fn keep(kept: &Mutex<Vec<String>>, item: String) {
    let mut kept = lock(kept);
    kept.push(item);
    if kept.len() > KEPT {
        let over = kept.len() - KEPT;
        kept.drain(..over);
    }
}

/// Whether `line`, claimed by the command line, is `.hotbar`'s, whatever
/// the command symbol before it.
fn is_hotbar_press(line: &str) -> bool {
    let line = line.trim_start_matches(|c: char| !c.is_alphanumeric());
    line.split_whitespace().next().is_some_and(|word| {
        word.eq_ignore_ascii_case("hotbar") || word.eq_ignore_ascii_case("macro")
    })
}

impl Seat {
    /// Follow session `id`, the character `name` on the game `game` (its
    /// code), from `events` (taken from `handle` before the session ran, so
    /// none is missed), on `runtime`, waking `wake` when something changed;
    /// its story looks through `highlights`, and what it hears on the
    /// shared streams goes to `merged`.
    #[must_use]
    pub fn start(
        (id, name, game): (u32, &str, &str),
        handle: &SessionHandle,
        events: broadcast::Receiver<Event>,
        runtime: &tokio::runtime::Handle,
        (wake, highlights, merged): (Wake, Highlights, crate::sessions::Merged),
    ) -> Arc<Self> {
        let (typed, lines) = mpsc::unbounded_channel();
        let seat = Arc::new(Self {
            id,
            name: name.to_owned(),
            game: game.to_owned(),
            instance: hydra_net::instance(game).map(str::to_owned),
            story: Mutex::new(held_story()),
            snapshot: Mutex::new(None),
            lifecycle: Mutex::new(State::Connecting),
            typed,
            log: std::sync::OnceLock::new(),
            team: std::sync::OnceLock::new(),
            keeps_window: AtomicBool::new(true),
            menus_asked: Arc::default(),
            handle: Some(handle.clone()),
            runtime: Some(runtime.clone()),
            trainer: Mutex::default(),
            rumbles: Mutex::default(),
            hunts_closed: AtomicU64::new(0),
            hotbar_presses: Mutex::default(),
        });
        runtime.spawn(hydra_mem::task(
            hydra_mem::Part::Feeds,
            feed(
                Arc::clone(&seat),
                handle.clone(),
                events,
                (wake, highlights, merged),
            ),
        ));
        runtime.spawn(hydra_mem::task(
            hydra_mem::Part::Feeds,
            send(handle.clone(), lines),
        ));
        seat
    }

    /// A seat over no session, the character `name` on GS3 as session
    /// `id`, and what is sent on it, for a frontend's tests.
    #[doc(hidden)]
    #[must_use]
    pub fn idle(id: u32, name: &str) -> (Arc<Self>, mpsc::UnboundedReceiver<String>) {
        let (typed, lines) = mpsc::unbounded_channel();
        let seat = Arc::new(Self {
            id,
            name: name.to_owned(),
            game: "GS3".to_owned(),
            instance: hydra_net::instance("GS3").map(str::to_owned),
            story: Mutex::new(Story::default()),
            snapshot: Mutex::new(None),
            lifecycle: Mutex::new(State::Ready),
            typed,
            log: std::sync::OnceLock::new(),
            team: std::sync::OnceLock::new(),
            keeps_window: AtomicBool::new(true),
            menus_asked: Arc::default(),
            handle: None,
            runtime: None,
            trainer: Mutex::default(),
            rumbles: Mutex::default(),
            hunts_closed: AtomicU64::new(0),
            hotbar_presses: Mutex::default(),
        });
        (seat, lines)
    }

    /// Its session keeps `log`: the log window flushes it before it reads.
    /// Once; a second is ignored.
    pub fn keep_log(&self, log: hydra_session::PlayerLog) {
        let _ = self.log.set(log);
    }

    /// It was started with the team `team`: its windows are kept where the
    /// team puts them. Said before it is seated, so its windows open there;
    /// once, a second is ignored.
    pub fn in_team(&self, team: String) {
        let _ = self.team.set(team);
    }

    /// The team it was started with, when it was.
    #[must_use]
    pub fn team(&self) -> Option<&str> {
        self.team.get().map(String::as_str)
    }

    /// Whether the windows open its play window, as it is seated and as
    /// they open again: it was open as they last closed, or the character
    /// came since and was not started headless.
    pub fn window_kept(&self) -> bool {
        self.keeps_window.load(Ordering::Relaxed)
    }

    /// Its play window `open` or not, as the windows close; or none, said
    /// before it is seated, for a character started headless or for the
    /// web. Its card opens one all the same.
    pub fn keep_window(&self, open: bool) {
        self.keeps_window.store(open, Ordering::Relaxed);
    }

    /// It is seen as `snapshot` says: for a frontend's tests.
    #[doc(hidden)]
    pub fn seen_as(&self, snapshot: Snapshot) {
        *lock(&self.snapshot) = Some(Arc::new(snapshot));
    }

    /// It has ended, as its session's end says: for a frontend's tests.
    #[doc(hidden)]
    pub fn end(&self) {
        *lock(&self.lifecycle) = State::Closed;
    }

    /// Its command symbol as its session holds it now; `None` before the
    /// session has its command line, or with no session.
    #[must_use]
    pub fn symbol(&self) -> Option<char> {
        self.handle.as_ref()?.symbol()
    }

    /// Its commands' first words, for completing what is typed after its
    /// symbol; empty with no session, or before its command line.
    #[must_use]
    pub fn command_words(&self) -> Vec<String> {
        self.handle
            .as_ref()
            .map(hydra_session::SessionHandle::command_words)
            .unwrap_or_default()
    }

    /// The symbol its session takes as Lich's, once it has a session.
    #[must_use]
    pub fn lich_symbol(&self) -> Option<char> {
        self.handle
            .as_ref()
            .map(hydra_session::SessionHandle::lich_symbol)
    }

    /// Its command symbol and Lich's: as its session holds them, which the
    /// settings menu keeps up to date; else as its settings file in the
    /// data folder `data` says, or the defaults.
    #[must_use]
    pub fn symbols(&self, data: &std::path::Path) -> (char, char) {
        use hydra_session::claimant;
        if let (Some(symbol), Some(lich)) = (self.symbol(), self.lich_symbol()) {
            return (symbol, lich);
        }
        let settings = self
            .instance
            .as_deref()
            .and_then(|instance| {
                hydra_session::settings_store::load(data, instance, &self.name).ok()
            })
            .and_then(|file| file.section::<claimant::Settings>(claimant::SECTION).ok());
        (
            self.symbol().unwrap_or_else(|| {
                settings
                    .as_ref()
                    .map_or(claimant::DEFAULT_SYMBOL, claimant::Settings::symbol)
            }),
            self.lich_symbol().unwrap_or_else(|| {
                settings.as_ref().map_or(
                    claimant::DEFAULT_LICH_SYMBOL,
                    claimant::Settings::lich_symbol,
                )
            }),
        )
    }

    /// Its session's player log, when it keeps one.
    pub fn log(&self) -> Option<&hydra_session::PlayerLog> {
        self.log.get()
    }

    /// How many hunts the combat recorder has closed this run.
    #[must_use]
    pub fn hunts_closed(&self) -> u64 {
        self.hunts_closed.load(Ordering::Relaxed)
    }

    /// Send `line` on the character, after whatever was typed before it:
    /// timed from now to its writing (`hydra_ui::perf`).
    pub fn send(&self, line: &str) {
        self.story().typing(std::time::Instant::now());
        let _ = self.typed.send(line.to_owned());
    }

    /// A chain run on the session, each command through the aliases as a
    /// typed line is; an idle seat, with no session, sends each command.
    pub fn run_steps(&self, steps: Vec<hydra_session::steps::Step>) {
        use hydra_session::steps::Step;
        self.story().typing(std::time::Instant::now());
        if let (Some(handle), Some(runtime)) = (&self.handle, &self.runtime) {
            let handle = handle.clone();
            runtime.spawn(async move {
                let _ = handle.run_steps(steps, true).await;
            });
            return;
        }
        for step in steps {
            let line = match step {
                Step::Line(line) => line,
                Step::Behaviour { word, rest } if rest.is_empty() => word,
                Step::Behaviour { word, rest } => format!("{word} {rest}"),
                Step::Wait(_) | Step::Roundtime | Step::Casttime => continue,
            };
            let _ = self.typed.send(line);
        }
    }

    /// The session's handle, while the seat has one: an idle seat has none.
    #[must_use]
    pub fn handle(&self) -> Option<&SessionHandle> {
        self.handle.as_ref()
    }

    /// A number for an object's menu to be asked by: one no other window,
    /// terminal or page on this character holds. Never 0.
    pub fn next_menu(&self) -> u32 {
        next_menu(&self.menus_asked)
    }

    /// What [`Seat::next_menu`] counts by, for a window that keeps it
    /// rather than the seat.
    #[must_use]
    pub fn menus(&self) -> Arc<AtomicU32> {
        Arc::clone(&self.menus_asked)
    }

    /// The story, held while the window draws it.
    pub fn story(&self) -> MutexGuard<'_, Story> {
        lock(&self.story)
    }

    /// The last snapshot, once there is one.
    pub fn snapshot(&self) -> Option<Arc<Snapshot>> {
        lock(&self.snapshot).clone()
    }

    /// How the session is connected, as last heard.
    pub fn lifecycle(&self) -> State {
        *lock(&self.lifecycle)
    }

    /// A rumble its highlights called for, kept for the window to take
    /// while the windows are open; with none, let go, as nothing would take
    /// it.
    fn rumble(&self, rumble: &str, wake: &Wake) {
        if wake.is_open() {
            keep(&self.rumbles, rumble.to_owned());
        }
    }

    /// A `.hotbar` line claimed, kept to be pressed: by the window while
    /// the windows are open, else by the board's upkeep.
    fn press_hotbar(&self, line: &str, wake: &Wake) {
        self.claim_hotbar(line.to_owned());
        wake.wake(self.id);
    }

    /// The rumbles its highlights called for since last taken.
    pub fn rumbles(&self) -> Vec<String> {
        std::mem::take(&mut *lock(&self.rumbles))
    }

    /// `line`, a `.hotbar` line its command line claimed, to be pressed.
    pub fn claim_hotbar(&self, line: String) {
        keep(&self.hotbar_presses, line);
    }

    /// The `.hotbar` lines claimed since last taken, each with its command
    /// symbol.
    pub fn hotbar_presses(&self) -> Vec<String> {
        std::mem::take(&mut *lock(&self.hotbar_presses))
    }

    /// What its skill trainer shows.
    pub fn trainer(&self) -> crate::trainer::TrainerView {
        lock(&self.trainer).view.clone()
    }

    /// `goals` was typed, for `asked`: the link the game answers with goes
    /// there.
    pub fn ask_goals(&self, asked: crate::trainer::Asked) {
        lock(&self.trainer).ask(asked);
    }

    /// A line typed for the game, sent: `goals` asks for the trainer, and
    /// `goals web` for the browser -- on a web page (`page`), the page's.
    pub fn typed(&self, line: &str, page: bool) {
        use crate::trainer::Asked;
        let (line, asked) = crate::trainer::typed(line);
        if let Some(asked) = asked {
            self.ask_goals(match asked {
                Asked::Web if page => Asked::Page,
                asked => asked,
            });
        }
        self.send(&line);
    }

    /// The link a page's `goals web` brought, for the page showing this
    /// character to offer; none once taken.
    pub fn page_link(&self) -> Option<String> {
        lock(&self.trainer).page_link()
    }

    /// A change to its trainer's goals: `id` stepped up or down `times`
    /// ranks, every goal put back, or a profile's aimed at.
    pub fn change_goals(&self, change: crate::trainer::Change) {
        lock(&self.trainer).change(change);
    }

    /// Apply its trainer's goals on the website, on `runtime`, waking
    /// `wake` with what came of it.
    pub fn apply_goals(self: &Arc<Self>, runtime: &tokio::runtime::Handle, wake: Wake) {
        let (session, goals) = {
            let mut trainer = lock(&self.trainer);
            let (Some(session), Some(goals)) =
                (trainer.session.clone(), trainer.view.goals.clone())
            else {
                return;
            };
            trainer.view.status = crate::trainer::Status::Applying;
            trainer.view.saved = false;
            (session, goals)
        };
        let seat = Arc::clone(self);
        runtime.spawn(async move {
            let applied = session.apply(&goals).await;
            lock(&seat.trainer).applied(applied);
            wake.wake(seat.id);
        });
    }

    /// The game sent the link `url`: read as the trainer's, opened in the
    /// browser, or neither, as `goals` asked.
    fn launched(self: &Arc<Self>, url: &str, wake: &Wake) {
        let link = lock(&self.trainer).launched(url);
        match link {
            crate::trainer::Link::Open(url) => wake.open(&url),
            crate::trainer::Link::Page(url) => lock(&self.trainer).offer(url),
            crate::trainer::Link::Refused => {}
            crate::trainer::Link::Read(url) => {
                let seat = Arc::clone(self);
                let wake = wake.clone();
                tokio::spawn(async move {
                    let read = match hydra_net::trainer::Trainer::new() {
                        Ok(session) => session.fetch(&url).await.map(|goals| (session, goals)),
                        Err(why) => Err(why),
                    };
                    lock(&seat.trainer).read(read);
                    wake.wake(seat.id);
                });
            }
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A trigger's commands written to the game alone: never Hydra's command
/// line or Lich's.
async fn triggered(handle: &SessionHandle, commands: Vec<String>) {
    for command in commands {
        let _ = handle.write(&command, hydra_session::Origin::Trigger).await;
    }
}

/// A highlight's push to phone: `body`, sent to each phone paired in
/// `data`, from a task of its own, never waited on.
fn pushed(seat: &Seat, body: &str, data: &std::path::Path) {
    let alert = crate::push::Alert {
        title: seat.name.clone(),
        body: body.to_owned(),
        character: seat.name.clone(),
        game: seat.game.clone(),
        desktop: String::new(),
    };
    let data = data.to_owned();
    tokio::spawn(async move {
        for why in crate::push::send(&data, alert).await {
            eprintln!("[hydra] push: {why}");
        }
    });
}

/// What `seat`'s story has called for since last asked, handed on: its
/// commands to the game, its sounds and notices to the highlights' desk, its
/// rumbles to the pad, and its timers to the character. While the
/// highlights are hushed (`Highlights::hush_for`), the commands, sounds and
/// rumbles are let go of.
async fn delivered(seat: &Seat, handle: &SessionHandle, highlights: &Highlights, wake: &Wake) {
    let (calls, timers, sends) = {
        let mut story = seat.story();
        (story.calls(), story.timers(), story.sends())
    };
    let hushed = highlights.hushed();
    if !hushed {
        triggered(handle, sends).await;
    }
    for call in calls.into_iter().filter(|_| !hushed) {
        if let Some(rumble) = &call.rumble {
            seat.rumble(rumble, wake);
        }
        if let (Some(body), Some(data)) = (&call.push, highlights.data()) {
            pushed(seat, body, data);
        }
        highlights.call(&seat.name, call);
    }
    // A highlight's timer of the player's own, kept with the character as
    // `.timer`'s is.
    let snapshot = lock(&seat.snapshot).clone();
    let frames = timers
        .into_iter()
        .map(|timing| Frame::Timer {
            value: timing.seconds.map_or(0, |seconds| {
                snapshot.as_ref().map_or_else(
                    || GameState::default().timer_ends_in(seconds),
                    |snapshot| snapshot.state.timer_ends_in(seconds),
                )
            }),
            id: timing.name,
            category: Some(timing.list.name().to_owned()),
        })
        .collect();
    let _ = handle.fold_in(frames);
}

/// Hear the session's events into `seat` until it ends, refreshing its
/// snapshot while they come; its story looks through `highlights`, built
/// again when they change, and what they call for goes to their desk.
async fn feed(
    seat: Arc<Seat>,
    handle: SessionHandle,
    mut events: broadcast::Receiver<Event>,
    (wake, highlights, merged): (Wake, Highlights, crate::sessions::Merged),
) {
    let character = format!("{}:{}", seat.game, seat.name);
    let mut built = 0;
    let mut dirty = true;
    let mut ended = false;
    let mut tick = tokio::time::interval(REFRESH);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            event = events.recv(), if !ended => {
                match event {
                    Ok(event) => {
                        if let Event::StateChanged(state) = &event {
                            *lock(&seat.lifecycle) = *state;
                        }
                        if let Event::Claimed(line) = &event
                            && is_hotbar_press(line)
                        {
                            seat.press_hotbar(line, &wake);
                        }
                        if highlights.generation() != built {
                            let (generation, matcher) = highlights.for_character(&character);
                            built = generation;
                            seat.story().highlight_with(Some(matcher));
                        }
                        if let Event::Notice(notice) = &event
                            && notice.closes_a_hunt()
                        {
                            seat.hunts_closed.fetch_add(1, Ordering::Relaxed);
                        }
                        if let Event::Frame(frame) = &event {
                            match frame.as_ref() {
                                hydra_protocol::Frame::LaunchUrl { url } => {
                                    seat.launched(url, &wake);
                                }
                                hydra_protocol::Frame::EbonGateMerchant(said) => {
                                    crate::merchants::heard(&seat, said, &highlights);
                                }
                                _ => {}
                            }
                        }
                        hydra_mem::part(hydra_mem::Part::Story, || seat.story().hear(&event));
                        let heard = seat.story().take_merging();
                        if !heard.is_empty()
                            && lock(&merged).offer(
                                Instant::now(),
                                (seat.id, &character, &seat.name),
                                &heard,
                            )
                        {
                            wake.hub();
                        }
                        delivered(&seat, &handle, &highlights, &wake).await;
                    }
                    Err(RecvError::Lagged(_)) => seat.story().missed(),
                    Err(RecvError::Closed) => ended = true,
                }
                dirty = true;
                wake.wake(seat.id);
            }
            _ = tick.tick(), if dirty => {
                dirty = false;
                if let Some(snapshot) = handle.snapshot().await {
                    // The live prompt loses its `R` when roundtime ends,
                    // which no event says: so a roundtime keeps it asking.
                    let snapshot = Arc::new(snapshot);
                    // A chunk held past its time is shown, and one still
                    // held keeps the tick asking.
                    let holding = hydra_mem::part(hydra_mem::Part::Story, || {
                        let mut story = seat.story();
                        story.release_due(Instant::now());
                        story.settle(&snapshot.state);
                        story.see(Arc::clone(&snapshot));
                        story.holding()
                    });
                    dirty = snapshot.state.in_roundtime() == Some(true) || holding;
                    *lock(&seat.lifecycle) = snapshot.lifecycle;
                    *lock(&seat.snapshot) = Some(snapshot);
                    // A trigger on a condition alone fires as the story
                    // sees the character, and is handed on as one on a line.
                    delivered(&seat, &handle, &highlights, &wake).await;
                } else {
                    // The session has ended; its last snapshot stays.
                    *lock(&seat.lifecycle) = State::Closed;
                    ended = true;
                }
                wake.wake(seat.id);
            }
            else => return,
        }
    }
}

/// A live seat's story: each chunk held until it is whole, so a window
/// shows it once, sorted and marked.
fn held_story() -> Story {
    let mut story = Story::default();
    story.hold_chunks(true);
    story
}

/// Send each typed line in order, each written as it comes.
async fn send(handle: SessionHandle, mut lines: mpsc::UnboundedReceiver<String>) {
    while let Some(line) = lines.recv().await {
        let _ = handle.send_typed(&line).await;
    }
}

/// The next number `asked` gives an object's menu: one past the last, never
/// 0.
pub fn next_menu(asked: &AtomicU32) -> u32 {
    let mut was = asked.load(Ordering::Relaxed);
    loop {
        let next = was.wrapping_add(1).max(1);
        match asked.compare_exchange_weak(was, next, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return next,
            Err(now) => was = now,
        }
    }
}

#[cfg(test)]
mod tests {
    use hydra_net::AnsweringSource;
    use hydra_session::Session;
    use hydra_ui::Shown;

    use super::*;

    /// Two screens on one character -- a window keeping the seat's count,
    /// a terminal asking the seat -- never ask a menu by the same number,
    /// so neither takes the other's answer.
    #[test]
    fn every_screen_on_a_character_asks_its_menus_by_numbers_of_its_own() {
        let (seat, _typed) = Seat::idle(1, "Ashryn");
        let window = seat.menus();
        let asked = [
            next_menu(&window),
            seat.next_menu(),
            next_menu(&window),
            seat.next_menu(),
        ];
        assert_eq!(asked, [1, 2, 3, 4]);
        let (other, _typed) = Seat::idle(2, "Nisugi");
        assert_eq!(other.next_menu(), 1, "each character counts its own");
    }

    /// The count wraps past the last number to 1, never 0.
    #[test]
    fn a_menu_number_is_never_0() {
        let asked = AtomicU32::new(u32::MAX);
        assert_eq!(next_menu(&asked), 1);
    }

    const PROMPT: &[u8] = b"<prompt time=\"100\">&gt;</prompt>\n";

    fn said(seat: &Seat) -> Vec<String> {
        seat.story()
            .lines
            .iter()
            .map(|(_, shown)| match shown {
                Shown::Game(runs) | Shown::From(_, runs) => {
                    runs.iter().map(|run| run.text.as_str()).collect()
                }
                Shown::Typed { prompt, line } => format!("{prompt}{line}"),
                Shown::Prompt(prompt) => prompt.clone(),
                Shown::Gap => "[gap]".to_owned(),
                Shown::Hydra(text) => format!("[hydra] {text}"),
                Shown::Picture(picture) => format!("[picture] {}", picture.src),
                Shown::Said(notice) => notice.lines().join("\n"),
                Shown::Left(runs) => format!(
                    "[left] {}",
                    runs.iter().map(|run| run.text.as_str()).collect::<String>()
                ),
            })
            .collect()
    }

    /// Windows that draw nothing, for a test.
    struct Drawn;

    impl Windows for Drawn {
        fn repaint(&self) {}
        fn repaint_seat(&self, _id: u32) {}
        fn open_url(&self, _url: &str) {}
    }

    /// A screen that counts what woke it.
    #[derive(Default)]
    struct Counted(std::sync::atomic::AtomicUsize);

    impl Windows for Counted {
        fn repaint(&self) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
        fn repaint_seat(&self, _id: u32) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
        fn open_url(&self, _url: &str) {}
    }

    /// Every terminal attached is woken, with the windows closed or open,
    /// until it leaves; none of them opens the windows.
    #[test]
    fn every_terminal_attached_is_woken_until_it_leaves() {
        let wake = Wake::default();
        let (one, two) = (Arc::new(Counted::default()), Arc::new(Counted::default()));
        let first = wake.attached(Arc::clone(&one) as Arc<dyn Windows>);
        let second = wake.attached(Arc::clone(&two) as Arc<dyn Windows>);
        assert_ne!(first, second);
        assert_eq!(wake.terminals(), 2);
        assert!(!wake.is_open(), "a terminal is not the windows");
        wake.hub();
        wake.wake(3);
        assert_eq!(one.0.load(Ordering::Relaxed), 2);
        assert_eq!(two.0.load(Ordering::Relaxed), 2);
        wake.detached(first);
        wake.hub();
        assert_eq!(one.0.load(Ordering::Relaxed), 2, "gone");
        assert_eq!(two.0.load(Ordering::Relaxed), 3);
        assert_eq!(wake.terminals(), 1);
    }

    #[test]
    fn the_hub_is_asked_to_the_front_only_while_the_windows_are_open() {
        let wake = Wake::default();
        assert!(!wake.raise());
        assert!(!wake.raised());
        wake.opened(Arc::new(Drawn));
        assert!(wake.raise());
        assert!(wake.raised(), "the hub's next frame is asked");
        assert!(!wake.raised(), "and asked once");
        wake.closed();
        assert!(!wake.raise());
        // Opened again, with a context of their own.
        wake.opened(Arc::new(Drawn));
        assert!(wake.raise());
    }

    /// A seat's play window is asked to the front only while the windows
    /// are open, and each ask is answered once; closed, the asks go.
    #[test]
    fn a_seats_window_is_asked_to_the_front_only_while_the_windows_are_open() {
        let wake = Wake::default();
        assert!(!wake.raise_seat(3));
        assert!(wake.raised_seats().is_empty());
        wake.opened(Arc::new(Drawn));
        assert!(wake.raise_seat(3));
        assert!(wake.raise_seat(5));
        assert_eq!(
            wake.raised_seats(),
            [3, 5],
            "the windows' next frame is asked"
        );
        assert!(wake.raised_seats().is_empty(), "and asked once");
        assert!(!wake.raised(), "the hub is left as it is");
        assert!(wake.raise_seat(3));
        wake.closed();
        assert!(wake.raised_seats().is_empty(), "closed, the ask goes");
    }

    /// Gathering the windows is asked once, and holds through a close so
    /// the windows' first frame after they open does it.
    #[test]
    fn a_gather_holds_until_a_frame_takes_it() {
        let wake = Wake::default();
        assert!(!wake.gather(), "the windows are not open");
        assert!(wake.gathering());
        assert!(!wake.gathering(), "asked once");
        wake.opened(Arc::new(Drawn));
        assert!(wake.gather());
        wake.closed();
        assert!(wake.gathering(), "held through the close");
    }

    /// A `.hotbar` line is kept to be pressed, by the window or else the
    /// board's upkeep, and the oldest let go past what a frame could take.
    /// A rumble is kept the same way while the windows are open, and let go
    /// with none.
    #[test]
    fn a_press_is_kept_and_a_rumble_only_for_an_open_window_neither_banked() {
        let (seat, _lines) = Seat::idle(1, "Ashryn");
        let wake = Wake::default();
        seat.press_hotbar(".hotbar combat hide", &wake);
        seat.rumble("knock", &wake);
        assert_eq!(
            seat.hotbar_presses(),
            [".hotbar combat hide"],
            "for the upkeep"
        );
        assert!(seat.rumbles().is_empty(), "no window to rumble");

        wake.opened(Arc::new(Drawn));
        for n in 0..KEPT + 5 {
            seat.press_hotbar(&format!(".hotbar combat {n}"), &wake);
            seat.rumble(&format!("rumble {n}"), &wake);
        }
        let presses = seat.hotbar_presses();
        assert_eq!(presses.len(), KEPT, "the oldest let go");
        assert_eq!(presses[0], ".hotbar combat 5");
        assert_eq!(seat.rumbles().len(), KEPT);
        assert!(seat.hotbar_presses().is_empty(), "taken once");
    }

    #[tokio::test(start_paused = true)]
    async fn a_typed_line_is_sent_and_the_story_and_snapshot_follow() {
        let (source, game) = AnsweringSource::logged_in(PROMPT);
        game.answer(
            "look",
            b"<nav rm='7'/>[Town Square]\n<prompt time=\"101\">&gt;</prompt>\n",
        );
        let session = Session::new(source);
        let handle = session.handle();
        let seat = Seat::start(
            (0, "Tester", "GS3"),
            &handle,
            handle.subscribe(),
            &tokio::runtime::Handle::current(),
            (Wake::default(), Highlights::default(), Arc::default()),
        );
        let running = tokio::spawn(session.run());
        tokio::time::sleep(Duration::from_secs(1)).await;

        seat.send("look");
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(game.lines(), ["look"]);
        let story = said(&seat);
        assert!(
            story.ends_with(&[
                ">look".to_owned(),
                "[Town Square]".to_owned(),
                ">".to_owned()
            ]),
            "{story:?}"
        );
        assert_eq!(seat.lifecycle(), State::Ready);
        let room = seat.snapshot().and_then(|s| s.state.room.id.clone());
        assert_eq!(room.as_deref(), Some("7"));
        running.abort();
    }

    #[tokio::test(start_paused = true)]
    async fn a_session_that_ends_is_closed_and_keeps_its_last_snapshot() {
        let (source, game) = AnsweringSource::logged_in(PROMPT);
        let session = Session::new(source);
        let handle = session.handle();
        let seat = Seat::start(
            (0, "Tester", "GS3"),
            &handle,
            handle.subscribe(),
            &tokio::runtime::Handle::current(),
            (Wake::default(), Highlights::default(), Arc::default()),
        );
        let running = tokio::spawn(session.run());
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(seat.snapshot().is_some());
        game.hang_up();
        let _ = running.await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(seat.lifecycle(), State::Closed);
        assert!(seat.snapshot().is_some(), "the last one stays");
        assert_eq!(
            seat.story().said.back().map(String::as_str),
            Some("The session has ended."),
            "in Hydra's own pane"
        );
    }
}
