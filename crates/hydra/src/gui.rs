//! `hydra`, `hydra gui` and `hydra serve`: Hydra's own process, every
//! character on a supervised session in one host table, and its windows
//! whenever they are wanted.
//!
//! One Hydra runs on a data folder at a time (`instance`). Another launch on
//! it opens the windows of the one running, and leaves.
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

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use hydra_board::{Open, Opener, Sessions, Wake};
use hydra_ui::{HubControl, HubRequest};
use tokio::sync::mpsc;

use crate::connect::Target;
use crate::instance::{self, Claim};
use crate::table::Table;

/// Log every target in and run Hydra until it is shut down: its windows
/// open at once when `open`, and whenever another launch asks for them.
///
/// # Errors
///
/// What failed before a named character's session could start, or the data
/// folder could not be claimed.
pub fn run(
    runtime: &tokio::runtime::Runtime,
    targets: Vec<Target>,
    open: bool,
) -> Result<(), String> {
    let data = crate::account::data_dir();
    let (held, asks) = match instance::claim(&data)? {
        Claim::First(held, asks) => (held, asks),
        Claim::Running if open => {
            instance::ask_open(&data)?;
            if !targets.is_empty() {
                eprintln!("[hydra] Hydra is already running: start characters from its hub.");
            }
            return Ok(());
        }
        Claim::Running => {
            return Err(format!(
                "Hydra is already running on {}: `hydra` opens its windows.",
                data.display()
            ));
        }
    };
    // Every password the command line needs, asked before anything opens.
    let mut logins = Vec::new();
    for target in targets {
        let login = target.resolve()?;
        let password = crate::account::password(&login.account).map_err(|e| e.to_string())?;
        logins.push((login, password));
    }
    let sessions = Sessions::new(Wake::default());
    let table = Table::new(sessions.clone(), runtime.handle().clone());
    let answering = Arc::clone(&table);
    let control: HubControl = Arc::new(move |request| {
        let table = Arc::clone(&answering);
        Box::pin(async move { table.answer(request).await })
    });
    sessions.control(control);
    runtime.block_on(async {
        for (login, password) in logins {
            if let Err(e) = table.start(login, password, false, None).await {
                eprintln!("[hydra] {e}");
            }
        }
        table.offer().await;
    });

    // Served while no window is open too, by the settings the window keeps.
    sessions.want_web(hydra_board::web_page(&data));
    let page = hydra_web::serve(sessions.clone(), data.clone());
    runtime.spawn(hydra_mem::task(hydra_mem::Part::WebPage, page));
    let windows = Arc::new(AtomicBool::new(false));
    runtime.spawn(crate::rest::watch(sessions.clone(), Arc::clone(&windows)));
    // Another launch, the tray, or a team started with its play windows
    // asks for the windows: open ones show the hub in front, or leave it
    // be for play windows; or the main thread is told to open them. The
    // sender is held here as well, so the asking never ends while Hydra
    // runs.
    let (ask, mut opens) = mpsc::unbounded_channel();
    let opener: Opener = {
        let (wake, asking) = (sessions.wake(), ask.clone());
        Arc::new(move |open| {
            let open_already = match open {
                Open::Hub => wake.raise(),
                // Open already, each play window opens as it is seated.
                Open::PlayWindows => wake.is_open(),
            };
            if !open_already {
                let _ = asking.send(open);
            }
        })
    };
    sessions.opener(Arc::clone(&opener));
    let bring_up = move || opener(Open::Hub);
    runtime.spawn(instance::answer(asks, bring_up.clone()));
    #[cfg(windows)]
    let tray = crate::tray::Tray::start(sessions.clone(), runtime.handle().clone(), bring_up);
    runtime.spawn(stop_on_ctrl_c(Arc::clone(&table)));

    let mut closes = sessions.closes();
    let mut open_now = open.then_some(Open::Hub);
    loop {
        if let Some(how) = open_now {
            windows.store(true, Ordering::Relaxed);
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
            break;
        }
        eprintln!("[hydra] resting: `hydra` opens the windows, Ctrl-C shuts Hydra down");
        open_now = runtime.block_on(async {
            tokio::select! {
                asked = opens.recv() => asked,
                _ = closes.wait_for(|closing| *closing) => None,
            }
        });
        if open_now.is_none() {
            break;
        }
    }

    eprintln!("[hydra] shutting down; quitting every character");
    runtime.block_on(table.stop_everything());
    #[cfg(windows)]
    if let Some(tray) = tray {
        tray.close();
    }
    drop((ask, held));
    Ok(())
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
