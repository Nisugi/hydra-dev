//! `hydra`, `hydra gui` and `hydra serve`: Hydra's own process, every
//! character on a supervised session in one host table, and its windows
//! whenever they are wanted.
//!
//! Hydra runs once on a data folder at a time (`instance`). Another launch
//! on it opens the windows of the process running, and leaves.
//!
//! Hydra rests between its windows: its characters play on, the web page is
//! served while its setting is on (`hydra_web::serve`), and the computer is
//! kept awake while a character plays (`rest`). On Windows its icon is in
//! the tray throughout (`tray`). `hydra serve` starts it resting; `hydra`
//! and `hydra gui` open the windows at once. The windows take the main
//! thread while they are open, so the sessions and their feeds run on the
//! runtime's workers.
//!
//! Characters named on the command line start at once, their passwords asked
//! at the terminal when none is kept; the hub and the web page start the
//! roster's. Closing the hub hides it while another window is open, and
//! once none is the windows close and Hydra rests. Its Shut down, or Ctrl-C,
//! stops every character in order: `quit` to each, a wait for the game to
//! close each connection, then the sessions end. A second Ctrl-C leaves at
//! once.
//!
//! Rested long enough with nothing playing, Hydra starts fresh
//! (`rest::until_fresh`): it starts the next process in the background,
//! resting, and leaves, the lock held to its end; the next waits for it to
//! go. A web page a team started for the web had is served by the next as
//! well. A page open on a phone loses its connection for a moment and finds
//! the next by itself. An update fetched (`update`) is the program the next
//! process starts as.
//!
//! Each character's session runs on a runtime of its own, two threads
//! (`game_runtime`), apart from the windows', the page's and the rest of
//! Hydra's.
//!
//! The hub's *Restart now*, once an update is fetched, shuts Hydra down in
//! order as Shut down does and starts the next process the same way, but
//! with the hub open, and, if the player kept the box ticked, the
//! characters that were playing started again, each with its team
//! (`Table::resume`).

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use hydra_board::{Open, Opener, Sessions, Wake};
use hydra_ui::{HubControl, HubRequest};
use tokio::sync::mpsc;

use crate::connect::Target;
use crate::instance::{self, Asked, Asks, Claim, Held};
use crate::startup::Serve;
use crate::table::{Resume, Table};

/// What a start was told besides its characters and whether its windows
/// open at once.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Told {
    /// The process before started it fresh, and is leaving (`--again`).
    pub(crate) again: bool,
    /// The web page is served on this port for the run, whatever its
    /// setting, as a team started for the web has it (`--web`).
    pub(crate) web: Option<u16>,
}

/// How many threads the characters' sessions run on, at most.
const GAME_THREADS: usize = 2;

/// How long the characters' runtime is given to finish, once every
/// character has stopped, before Hydra goes on without it.
const GAME_STOPS: std::time::Duration = std::time::Duration::from_secs(5);

/// How long Hydra waits, as it stops, for the logs and recordings still
/// being written: a stalled disk may hold them a while.
const FILES_SETTLE: std::time::Duration = std::time::Duration::from_secs(30);

/// Every character quit, through its Lich where one runs, and every log and
/// recording still being written written, before Hydra goes: their threads
/// hold what a stalled disk has yet to take.
fn stop_everything(runtime: &tokio::runtime::Runtime, table: &Table) {
    runtime.block_on(table.stop_everything());
    // The settings changed and not yet written, whatever changed them: the
    // windows flush theirs as they close, but the page and the table save
    // through the same batch, which a Hydra without windows would lose.
    hydra_board::store::flush();
    // What the lookout and the chunk kinds have learned since they were
    // last written.
    hydra_lookout::save_all();
    hydra_session::chunk_kinds::save_all();
    if !hydra_net::behind::settle_all(FILES_SETTLE) {
        eprintln!("[hydra] some logs were still being written as Hydra stopped");
    }
}

/// The runtime the characters' sessions run on, apart from the windows',
/// the page's and the rest of Hydra's: their game text is read on its
/// threads alone, two (one on a machine of one core), however many
/// characters play. Each pattern the model matches keeps a copy of its
/// caches for every thread that ever runs it, so this bounds the copies.
///
/// # Errors
///
/// The runtime could not start: why.
fn game_runtime() -> Result<tokio::runtime::Runtime, String> {
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(GAME_THREADS.min(cores))
        .thread_name("game")
        .enable_all()
        .on_thread_start(|| hydra_mem::thread(hydra_mem::Part::Background))
        .build()
        .map_err(|why| format!("the characters' runtime cannot start: {why}"))
}

/// How a rest between the windows ended.
enum Rested {
    /// The windows were asked for.
    Open(Open),
    /// Hydra is shut down.
    Closed,
    /// Nothing has played for long enough: Hydra starts fresh.
    Fresh,
}

/// Log every target in, start again each character of `resume`, which a
/// restart named, and run Hydra until it is shut down: its windows open at
/// once when `open`, and whenever another launch asks for them.
///
/// # Errors
///
/// What failed before a named character's session could start, or the data
/// folder could not be claimed.
pub(crate) fn run(
    runtime: &tokio::runtime::Runtime,
    targets: Vec<Target>,
    open: bool,
    told: Told,
    resume: Vec<Resume>,
) -> Result<(), String> {
    let data = crate::account::data_dir();
    let Some((held, asks)) = claim(&data, open, told, !targets.is_empty())? else {
        return Ok(());
    };
    crate::started::log_in(&data);
    for said in hydra_board::hotbars::adopt_files(&data) {
        eprintln!("[hotbars] {said}");
    }
    // Every password the command line needs, asked before anything opens.
    let mut logins = Vec::new();
    for target in targets {
        let login = target.resolve()?;
        let password = crate::account::password(&login.account).map_err(|e| e.to_string())?;
        logins.push((login, password));
    }
    let game = game_runtime()?;
    let sessions = board(runtime, &data);
    let table = table(runtime, game.handle(), &sessions);
    // Said before the command line's characters start, so one shown in a
    // terminal has its terminal, and another launch, a terminal among them,
    // is answered. The sender is held here as well, so the asking never
    // ends while Hydra runs.
    let (ask, mut opens) = mpsc::unbounded_channel();
    let opener = windows_opener(&sessions, ask.clone());
    sessions.opener(Arc::clone(&opener));
    let bring_up = move || opener(Open::Hub);
    answer(runtime, asks, (&sessions, &data), bring_up.clone());
    start_logins(runtime, &table, logins, resume);
    crate::started::stage("the roster is read and its passwords looked for");

    serve_page(runtime, &sessions, &data, told);
    crate::started::stage("the web page is served");
    let windows = Arc::new(AtomicBool::new(false));
    runtime.spawn(crate::rest::watch(sessions.clone(), Arc::clone(&windows)));
    claim_rewards(runtime, &sessions, &data);
    crate::update::start(runtime, &sessions, &data);
    #[cfg(windows)]
    let tray = {
        let hub = sessions.clone();
        crate::tray::Tray::start(sessions.clone(), runtime.handle().clone(), move || {
            open_hub(&hub, &bring_up);
        })
    };
    crate::started::stage("the tray is up");
    runtime.spawn(stop_on_ctrl_c(Arc::clone(&table)));

    let mut closes = sessions.closes();
    let mut open_now = open.then_some(Open::Hub);
    // The windows have been open in this run: theirs to give back.
    let mut used = false;
    let fresh = loop {
        if let Some(how) = open_now {
            used = true;
            windows.store(true, Ordering::Relaxed);
            crate::started::stage("the windows are opening");
            hydra_gui::opening(crate::started::stage);
            let shown = hydra_mem::part(hydra_mem::Part::Windows, || {
                hydra_gui::run(sessions.clone(), runtime.handle().clone(), &data, how)
            });
            windows.store(false, Ordering::Relaxed);
            if let Err(e) = shown {
                eprintln!("[hydra] the windows cannot open: {e}");
            }
            // An ask that came as they closed is not a reason to open them
            // again at once.
            while opens.try_recv().is_ok() {}
        }
        if *closes.borrow() {
            break false;
        }
        eprintln!("[hydra] resting: `hydra` opens the windows, Ctrl-C shuts Hydra down");
        let rested = runtime.block_on(async {
            tokio::select! {
                // An ask for the windows as the time comes is answered.
                biased;
                asked = opens.recv() => asked.map_or(Rested::Closed, Rested::Open),
                _ = closes.wait_for(|closing| *closing) => Rested::Closed,
                () = crate::rest::until_fresh(&sessions, &data, used) => Rested::Fresh,
            }
        });
        match rested {
            Rested::Open(how) => open_now = Some(how),
            Rested::Closed => break false,
            Rested::Fresh => break true,
        }
    };

    if fresh {
        eprintln!(
            "[hydra] nothing has played for a while: starting fresh, giving back what play held"
        );
    } else {
        eprintln!("[hydra] shutting down; quitting every character");
    }
    stop_everything(runtime, &table);
    game.shutdown_timeout(GAME_STOPS);
    #[cfg(windows)]
    if let Some(tray) = tray {
        tray.close();
    }
    if fresh {
        start_next(&sessions, None);
    } else if let Some(resume) = table.restarting() {
        start_next(&sessions, Some(resume));
    }
    drop((ask, held));
    Ok(())
}

/// Claim `data`, the data folder, for this process: its lock, and where
/// other launches ask it for its windows. `None` when Hydra already runs
/// there and this process leaves: having asked for the windows when `open`,
/// or because it was started fresh (`told.again`) and another took its
/// place.
///
/// # Errors
///
/// Claim the login reward and the store's Simucoins as `rewards.toml` says:
/// two loops that look at it every few minutes and do nothing without it.
fn claim_rewards(runtime: &tokio::runtime::Runtime, sessions: &Sessions, data: &Path) {
    runtime.spawn(hydra_table::reward_claim::run(
        sessions.clone(),
        data.to_path_buf(),
    ));
    runtime.spawn(hydra_table::store_claim::run(data.to_path_buf()));
}

/// The data folder could not be claimed, or Hydra already runs there and
/// this process was started to rest.
fn claim(
    data: &Path,
    open: bool,
    told: Told,
    characters: bool,
) -> Result<Option<(Held, Asks)>, String> {
    let claimed = if told.again {
        instance::claim_once_left(data)?
    } else {
        instance::claim(data)?
    };
    match claimed {
        Claim::First(held, asks) => {
            if told.again {
                eprintln!("[hydra] started fresh by the process before this one");
            }
            Ok(Some((held, asks)))
        }
        Claim::Running if told.again => {
            eprintln!(
                "[hydra] Hydra already runs on {}: this process leaves",
                data.display()
            );
            Ok(None)
        }
        Claim::Running if open => {
            instance::ask_open(data)?;
            if characters {
                eprintln!("[hydra] Hydra is already running: start characters from its hub.");
            }
            Ok(None)
        }
        Claim::Running => Err(format!(
            "Hydra is already running on {}: `hydra` opens its windows.",
            data.display()
        )),
    }
}

/// The session table over `sessions`, its characters' sessions run on
/// `game`, answering the hubs' requests.
fn table(
    runtime: &tokio::runtime::Runtime,
    game: &tokio::runtime::Handle,
    sessions: &Sessions,
) -> Arc<Table> {
    let table = Table::with_game_runtime(sessions.clone(), runtime.handle().clone(), game.clone());
    let answering = Arc::clone(&table);
    let control: HubControl = Arc::new(move |request| {
        let table = Arc::clone(&answering);
        Box::pin(async move { table.answer(request).await })
    });
    sessions.control(control);
    table
}

/// Each character of `logins` started on `table`, each of `resume` started
/// again, and the roster offered.
fn start_logins(
    runtime: &tokio::runtime::Runtime,
    table: &Arc<Table>,
    logins: Vec<(crate::account::Login, String)>,
    resume: Vec<Resume>,
) {
    runtime.block_on(async {
        for (login, password) in logins {
            if let Err(e) = table.start(login, password, false, None).await {
                eprintln!("[hydra] {e}");
            }
        }
        table.resume(resume).await;
        table.offer().await;
    });
}

/// What opens the windows over `sessions`. Another launch, the tray, a
/// character started or shown again, or a team started with its play
/// windows asks for them: open ones show the hub in front, or a seat's
/// play window, or leave the hub be for play windows; or the main thread
/// is told through `asking` to open them. A character shown in a terminal
/// has one opened on it, the windows left as they are.
fn windows_opener(sessions: &Sessions, asking: mpsc::UnboundedSender<Open>) -> Opener {
    let (wake, seated) = (sessions.wake(), sessions.clone());
    Arc::new(move |open| {
        let open_already = match open {
            Open::Hub => wake.raise(),
            // Open already, each play window opens as it is seated.
            Open::PlayWindows => wake.is_open(),
            Open::Seat(id) => wake.raise_seat(id),
            Open::Terminal(id) => {
                crate::terminal::open_on(&seated, id);
                true
            }
        };
        if !open_already {
            let _ = asking.send(open);
        }
    })
}

/// The hub opened where Hydra's own settings say: a terminal on it, when
/// Hydra's hub is a terminal's; else the windows' hub, as `windows` brings
/// it up.
#[cfg(windows)]
fn open_hub(sessions: &Sessions, windows: &impl Fn()) {
    if sessions.own().hub_in_terminal() {
        if let Err(why) = crate::terminal::open(None) {
            eprintln!("[hydra] {why}");
            sessions.tell(why);
        }
    } else {
        windows();
    }
}

/// Answer every other launch on `runtime`: one asking for the windows
/// brings them up as `bring_up` does; a terminal attaching gets a screen
/// of its own, drawn here over `sessions`, kept in `data`.
fn answer(
    runtime: &tokio::runtime::Runtime,
    asks: Asks,
    (sessions, data): (&Sessions, &Path),
    bring_up: impl Fn() + Send + 'static,
) {
    let context = hydra_tui::Context {
        sessions: sessions.clone(),
        runtime: runtime.handle().clone(),
        data: data.to_path_buf(),
    };
    runtime.spawn(instance::answer(asks, move |asked| match asked {
        Asked::Open => bring_up(),
        Asked::Tui(stream, seat) => hydra_tui::relay::serve(stream, seat, context.clone()),
    }));
}

/// The board over the data folder `data`: Hydra's own settings read, the
/// desk that plays the highlights' sounds and shows their notifications
/// started, and what is kept up for every character, whether a window is
/// open or not, running on `runtime`.
fn board(runtime: &tokio::runtime::Runtime, data: &Path) -> Sessions {
    let sessions = Sessions::new(Wake::default());
    sessions.load_own(data);
    let (quiet_highlights, quiet_wake) = (sessions.highlights(), sessions.wake());
    sessions.highlights().start_desk(|| {
        let desk = crate::attention::start(data);
        Arc::new(move |called| {
            // A terminal covered by work mode, and no window open: a sound
            // or a notification would give the game away at a desk.
            if quiet_highlights.covered() > 0 && !quiet_wake.is_open() {
                return;
            }
            let _ = desk.send(called);
        })
    });
    runtime.spawn(hydra_mem::task(
        hydra_mem::Part::Highlights,
        hydra_board::upkeep::run(sessions.clone(), data.to_path_buf()),
    ));
    sessions
}

/// Serve the web page on `runtime` while it is wanted: by the settings the
/// window keeps, kept in `data`, so with no window open too, and on the
/// port `told.web` says for the run.
fn serve_page(runtime: &tokio::runtime::Runtime, sessions: &Sessions, data: &Path, told: Told) {
    let web = sessions.own().web();
    sessions.want_web(web);
    if let Some(port) = told.web {
        sessions.serve_web(port);
    }
    // The process before lets the page's port go as it ends.
    let wanted = *sessions.web_wanted().borrow();
    if told.again
        && let Some(port) = wanted
    {
        instance::until_free(port);
    }
    let page = hydra_web::serve(sessions.clone(), data.to_path_buf());
    runtime.spawn(hydra_mem::task(hydra_mem::Part::WebPage, page));
}

/// Start the next process and leave: fresh and resting, or, restarting,
/// with the hub open and each character of `restart` started again. The
/// web page a team started for the web had served goes on being served.
/// Said, when it cannot be started, and this one ends all the same.
fn start_next(sessions: &Sessions, restart: Option<Vec<Resume>>) {
    if restart.is_some() {
        eprintln!("[hydra] starting again");
    }
    let next = Serve {
        again: true,
        web: sessions.web_team(),
        open: restart.is_some(),
        resume: restart.unwrap_or_default(),
        ..Serve::default()
    };
    match crate::startup::detach(&next.args()) {
        // The lock held to the end, so the next has it only once this one,
        // and the web page's port, are gone.
        Ok(()) => std::process::exit(0),
        Err(why) => eprintln!("[hydra] {why}: Hydra has shut down"),
    }
}

/// Ctrl-C shuts Hydra down in order, as the hub's Shut down does; a second
/// leaves at once.
async fn stop_on_ctrl_c(table: Arc<Table>) {
    if tokio::signal::ctrl_c().await.is_err() {
        return;
    }
    eprintln!("[hydra] Ctrl-C: shutting down (Ctrl-C again leaves at once)");
    table.answer(HubRequest::Shutdown).await;
    if tokio::signal::ctrl_c().await.is_ok() {
        eprintln!("[hydra] leaving now");
        std::process::exit(1);
    }
}
