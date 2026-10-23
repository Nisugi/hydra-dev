//! Hydra running inside the app: started once, on a thread of its own with
//! its runtime, its table and its page served to the phone alone; told
//! when the app leaves the screen and comes back to it.
//!
//! **Waking.** iOS freezes the app soon after it leaves the screen. The
//! game's connections often outlive a freeze (the system keeps them open
//! while nothing reads them), but the page's listener can be gone after a
//! long one: on waking Hydra dials its own page, and listens again on the
//! same port when nothing answers. The text the game sent meanwhile comes
//! at once: it is shown and read into each character's state, but what the
//! highlights call for is let go of for [`HUSH`], so no trigger sends late
//! and no sound plays for old text. A walk under way reads all of it before
//! its next step, and replans when the character is not where it expected.
//! Each waking is logged: how long the app was away, how each character is
//! connected, and how many lines each caught up on.

use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::Path;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use hydra_board::{Sessions, Wake, WebAt};
use hydra_session::State;
use hydra_table::table::Table;
use hydra_ui::HubControl;
use hydra_web::Reach;
use tokio::sync::watch;

/// How long a start waits for the page to be served.
const STARTING_FOR: Duration = Duration::from_secs(30);

/// How long the page's server has to say where it listens.
const SERVED_FOR: Duration = Duration::from_secs(10);

/// How long after waking what the highlights call for is let go of: the
/// text caught up on comes in the first moments.
const HUSH: Duration = Duration::from_secs(3);

/// How long after waking the lines caught up on are counted.
const CAUGHT_UP_AFTER: Duration = Duration::from_secs(2);

/// How long a dial of the page's own port waits for an answer.
const DIAL_FOR: Duration = Duration::from_secs(1);

/// Hydra, while it runs.
struct Running {
    /// The page's address, its pairing in it.
    url: String,
    /// The page's port on this device.
    port: u16,
    sessions: Sessions,
    runtime: tokio::runtime::Handle,
    /// Told to stop: every character quits in order.
    stop: watch::Sender<bool>,
    thread: Option<std::thread::JoinHandle<()>>,
    /// When the app last left the screen, until it comes back.
    asleep_at: Option<Instant>,
}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

fn running() -> MutexGuard<'static, Option<Running>> {
    RUNNING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What Hydra's thread says once it has started: the page's address, the
/// board, and its runtime; or why it could not.
type Started = Result<(String, Sessions, tokio::runtime::Handle), String>;

/// Start Hydra with what it keeps under `data` (its `data` and `logs`
/// folders), and answer the page's address once it is served: as the
/// running one does, when one runs.
pub(crate) fn start(data: &Path) -> Result<String, String> {
    start_on(data, None)
}

/// [`start`], the page on `port` when given, else on one no one listens on.
fn start_on(data: &Path, port: Option<u16>) -> Result<String, String> {
    let mut running = running();
    if let Some(now) = running.as_ref() {
        return Ok(now.url.clone());
    }
    std::fs::create_dir_all(data).map_err(|why| format!("{}: {why}", data.display()))?;
    std::env::set_current_dir(data)
        .map_err(|why| format!("Hydra cannot run in {}: {why}", data.display()))?;
    // Its messages kept in its folder from here on.
    crate::log::keep();
    let port = match port {
        Some(port) => port,
        None => free_port()?,
    };
    let (said, heard) = mpsc::channel();
    let (stop, stopping) = watch::channel(false);
    let thread = std::thread::Builder::new()
        .name("hydra".to_owned())
        .spawn(move || run(port, &said, stopping))
        .map_err(|why| format!("Hydra's thread cannot start: {why}"))?;
    match heard.recv_timeout(STARTING_FOR) {
        Ok(Ok((url, sessions, runtime))) => {
            eprintln!("[hydra] the page is served on this phone, port {port}");
            *running = Some(Running {
                url: url.clone(),
                port,
                sessions,
                runtime,
                stop,
                thread: Some(thread),
                asleep_at: None,
            });
            Ok(url)
        }
        Ok(Err(why)) => {
            let _ = stop.send(true);
            // Let go before the thread is waited for: as it ends it takes
            // this lock itself, and would wait for ever on it held here.
            drop(running);
            let _ = thread.join();
            Err(why)
        }
        Err(_) => {
            // Told to stop, and not waited for.
            let _ = stop.send(true);
            Err("Hydra did not start in time".to_owned())
        }
    }
}

/// A port no one listens on, on this device.
fn free_port() -> Result<u16, String> {
    std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .and_then(|listener| listener.local_addr())
        .map(|at| at.port())
        .map_err(|why| format!("no port is free on this phone: {why}"))
}

/// Hydra's thread: the table and the page served on `port`, said on
/// `said`, until it is stopped or shut down from its hub.
fn run(port: u16, said: &mpsc::Sender<Started>, mut stopping: watch::Receiver<bool>) {
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(why) => {
            let _ = said.send(Err(format!("Hydra's runtime cannot start: {why}")));
            return;
        }
    };
    runtime.block_on(async {
        let sessions = Sessions::new(Wake::default());
        let table = Table::new(sessions.clone(), tokio::runtime::Handle::current());
        let answering = Arc::clone(&table);
        let control: HubControl = Arc::new(move |request| {
            let table = Arc::clone(&answering);
            Box::pin(async move { table.answer(request).await })
        });
        sessions.control(control);
        table.offer().await;
        let data = hydra_table::account::data_dir();
        tokio::spawn(hydra_web::serve_to(
            sessions.clone(),
            data,
            Reach::ThisDevice,
        ));
        sessions.want_web(Some(port));
        match served(&sessions).await {
            Ok(url) => {
                let here = tokio::runtime::Handle::current();
                let _ = said.send(Ok((url, sessions.clone(), here)));
            }
            Err(why) => {
                let _ = said.send(Err(why));
                return;
            }
        }
        let mut closes = sessions.closes();
        tokio::select! {
            _ = stopping.wait_for(|stop| *stop) => {}
            _ = closes.wait_for(|closing| *closing) => {}
        }
        eprintln!("[hydra] stopping; quitting every character");
        table.stop_everything().await;
    });
    // The settings the page changed and the batch has not yet written.
    hydra_board::store::flush();
    // Shut down from its hub: no longer running. Stopped from the app,
    // the app has taken it already.
    let mut running = running();
    if running.as_ref().is_some_and(|now| now.port == port) {
        *running = None;
    }
}

/// The page's address once its server listens, or why it does not.
async fn served(sessions: &Sessions) -> Result<String, String> {
    let until = Instant::now() + SERVED_FOR;
    while Instant::now() < until {
        match sessions.glance(Instant::now()).web_at {
            Some(WebAt::Listening(url)) => return Ok(url),
            Some(WebAt::Failed(why)) => return Err(why),
            None => tokio::time::sleep(Duration::from_millis(50)).await,
        }
    }
    Err("the page was not served in time".to_owned())
}

/// Quit every character in order and stop, waiting until Hydra has.
pub(crate) fn stop() {
    let Some(mut now) = running().take() else {
        return;
    };
    let _ = now.stop.send(true);
    if let Some(thread) = now.thread.take() {
        let _ = thread.join();
    }
}

/// Whether Hydra runs, where its page is, and how many characters play.
pub(crate) fn status() -> serde_json::Value {
    match running().as_ref() {
        Some(now) => serde_json::json!({
            "running": true,
            "url": now.url,
            "characters": heard(&now.sessions)
                .iter()
                .filter(|(_, state, _)| *state != State::Closed)
                .count(),
        }),
        None => serde_json::json!({ "running": false }),
    }
}

/// The app is leaving the screen.
pub(crate) fn asleep() {
    if let Some(now) = running().as_mut() {
        now.asleep_at = Some(Instant::now());
        eprintln!("[hydra] asleep");
    }
}

/// The app is on the screen again: the page dialled and listened for again
/// if it does not answer, the highlights hushed while the text caught up on
/// comes, and how it went logged.
pub(crate) fn awake() {
    let (away, port, sessions, runtime) = {
        let mut running = running();
        let Some(now) = running.as_mut() else {
            return;
        };
        (
            now.asleep_at.take().map(|at| at.elapsed()),
            now.port,
            now.sessions.clone(),
            now.runtime.clone(),
        )
    };
    sessions.highlights().hush_for(HUSH);
    let page = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let answered = TcpStream::connect_timeout(&page, DIAL_FOR).is_ok();
    if !answered {
        // Listened for again whatever keeps it wanted, a team for the web
        // among them: setting it off and on again would change nothing
        // while a team holds the same port.
        sessions.listen_again();
    }
    let before = heard(&sessions);
    let connected: Vec<String> = before
        .iter()
        .map(|(name, state, _)| {
            format!(
                "{name} {}",
                hydra_board::connection(*state).0.to_lowercase()
            )
        })
        .collect();
    eprintln!(
        "[hydra] awake{}: {}; the page {}",
        away.map_or_else(String::new, |away| format!(" after {}", long(away))),
        if connected.is_empty() {
            "no character".to_owned()
        } else {
            connected.join(", ")
        },
        if answered {
            "answered"
        } else {
            "did not answer, and is listened for again"
        }
    );
    runtime.spawn(async move {
        tokio::time::sleep(CAUGHT_UP_AFTER).await;
        let after = heard(&sessions);
        let caught: Vec<String> = after
            .iter()
            .filter_map(|(name, _, lines)| {
                let was = before
                    .iter()
                    .find(|(other, _, _)| other == name)
                    .map_or(0, |(_, _, lines)| *lines);
                (*lines > was).then(|| format!("{name} {} lines", lines - was))
            })
            .collect();
        if !caught.is_empty() {
            eprintln!("[hydra] caught up on waking: {}", caught.join(", "));
        }
    });
}

/// Each character seated: its name, how it is connected, and how many
/// lines its story has heard.
fn heard(sessions: &Sessions) -> Vec<(String, State, u64)> {
    sessions
        .glance(Instant::now())
        .seats
        .iter()
        .map(|seat| {
            let lines = {
                let story = seat.story();
                story.dropped + u64::try_from(story.lines.len()).unwrap_or(u64::MAX)
            };
            (seat.name.clone(), seat.lifecycle(), lines)
        })
        .collect()
}

/// `away` in words: `4m 10s`, `52s`.
fn long(away: Duration) -> String {
    let seconds = away.as_secs();
    match seconds / 60 {
        0 => format!("{seconds}s"),
        minutes => format!("{minutes}m {}s", seconds % 60),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Hydra is started by one test at a time: it is one per process.
    pub(crate) fn one_at_a_time() -> MutexGuard<'static, ()> {
        static TURN: Mutex<()> = Mutex::new(());
        TURN.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A page that cannot be served -- its port taken -- is an error said in
    /// time, not a start that never returns; and Hydra is not left running.
    #[test]
    fn a_page_that_cannot_be_served_is_an_error_not_a_hang() {
        let _turn = one_at_a_time();
        let taken = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = taken.local_addr().unwrap().port();
        let dir = std::env::temp_dir().join(format!("hydra-ios-taken-{}", std::process::id()));
        let (said, heard) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = said.send(start_on(&dir, Some(port)));
        });
        let started = heard
            .recv_timeout(STARTING_FOR + SERVED_FOR)
            .expect("start returns");
        assert!(started.is_err(), "{started:?}");
        assert!(running().is_none(), "not left running");
    }
}
