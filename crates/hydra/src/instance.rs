//! Hydra runs once on a data folder at a time.
//!
//! The first process to start holds `hydra.lock` in the data folder, locked
//! for as long as it runs. The system lets the lock go when the process
//! ends, however it ends, so a crash leaves nothing to clear away.
//!
//! The first also listens on a loopback port for another launch asking it to
//! open its windows, and writes the port and a key to `hydra.port`. Not into
//! the lock file: on Windows another process cannot read a locked file.
//!
//! A second launch finds the lock held, says the key and `open` on that
//! port, and leaves: the windows open in the process already running, or
//! its hub comes to the front when they are open already, shown again if it
//! was closed.
//!
//! `hydra tui` says the key and `tui` instead, with the character to open
//! on, and the connection stays: Hydra answers in a line, then draws a
//! screen for that terminal over it (`hydra_tui::wire`).
//!
//! Hydra starting fresh starts the next process before it leaves, and that
//! one waits for the lock to be let go ([`claim_once_left`]), and for the
//! web page's port ([`until_free`]).

use std::fs::{File, OpenOptions, TryLockError};
use std::io::Write as _;
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::Path;
use std::time::{Duration, Instant};

use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _};

/// The file whose lock says Hydra runs on the data folder.
const LOCK: &str = "hydra.lock";
/// Where the running process says which port and key open its windows.
const PORT: &str = "hydra.port";
/// What a launch says after the key: open the windows.
const OPEN: &str = "open";
/// What a terminal says after the key: draw a screen for it here.
const TUI: &str = "tui";
/// How long a launch waits on the running process, which may be starting
/// up and not have said its port yet: twenty tries a quarter second apart.
const TRIES: u32 = 20;
const BETWEEN_TRIES: Duration = Duration::from_millis(250);
/// How long the running process waits for a launch to say its line.
const SAY_WAIT: Duration = Duration::from_secs(2);
/// The longest line a launch is heard to the end of.
const LONGEST_LINE: u64 = 128;
/// How long a process started fresh waits for the one before it to leave.
const LEAVING_WAIT: Duration = Duration::from_secs(30);
/// How long it waits for the web page's port once it has the lock.
const PORT_WAIT: Duration = Duration::from_secs(5);

/// What another launch asked for.
pub(crate) enum Asked {
    /// The windows, open or in front.
    Open,
    /// A screen for the terminal on this connection, opened on the
    /// character named (`GAME:Name`), if one is: told yes already.
    Tui(TcpStream, Option<String>),
}

/// What a launch found on its data folder.
pub(crate) enum Claim {
    /// It is the one process here: the lock, and the listener for others.
    First(Held, Asks),
    /// Hydra already runs here.
    Running,
}

/// The lock, held for as long as this lives: keep it until Hydra ends.
pub(crate) struct Held {
    _lock: File,
}

/// Where other launches ask this process for its windows, and the key they
/// must say.
pub(crate) struct Asks {
    listener: std::net::TcpListener,
    key: String,
}

/// Claim `data`, the data folder: the one process on it, or Hydra already
/// runs there.
///
/// # Errors
///
/// The data folder, its lock, or a loopback port could not be had: why.
pub(crate) fn claim(data: &Path) -> Result<Claim, String> {
    std::fs::create_dir_all(data)
        .map_err(|why| format!("The data folder {} cannot be made: {why}", data.display()))?;
    let path = data.join(LOCK);
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|why| format!("{} cannot be opened: {why}", path.display()))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Ok(Claim::Running),
        Err(TryLockError::Error(why)) => {
            return Err(format!("{} cannot be locked: {why}", path.display()));
        }
    }
    let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .map_err(|why| format!("No loopback port for other launches: {why}"))?;
    let port = listener
        .local_addr()
        .map_err(|why| format!("No loopback port for other launches: {why}"))?
        .port();
    let key = hydra_lich::new_token().map_err(|why| format!("No key for other launches: {why}"))?;
    let said = data.join(PORT);
    std::fs::write(&said, format!("{port} {key}\n"))
        .map_err(|why| format!("{} cannot be written: {why}", said.display()))?;
    Ok(Claim::First(Held { _lock: lock }, Asks { listener, key }))
}

/// Claim `data` as [`claim`] does, for a process the one before it started
/// fresh: while that one holds the lock, it is leaving, and is waited for,
/// up to [`LEAVING_WAIT`]. Still held after that, Hydra already runs here.
///
/// # Errors
///
/// As [`claim`].
pub(crate) fn claim_once_left(data: &Path) -> Result<Claim, String> {
    claim_within(data, LEAVING_WAIT)
}

fn claim_within(data: &Path, wait: Duration) -> Result<Claim, String> {
    let until = Instant::now() + wait;
    loop {
        match claim(data)? {
            Claim::Running if Instant::now() < until => std::thread::sleep(BETWEEN_TRIES),
            claimed => return Ok(claimed),
        }
    }
}

/// Wait, up to [`PORT_WAIT`], until `port` can be listened on: the Hydra
/// before this one served its web page there, and lets it go as it ends.
pub(crate) fn until_free(port: u16) {
    let until = Instant::now() + PORT_WAIT;
    while std::net::TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).is_err()
        && Instant::now() < until
    {
        std::thread::sleep(BETWEEN_TRIES);
    }
}

/// Ask the Hydra running on `data` to open its windows.
///
/// # Errors
///
/// It did not answer: its port never said, or nothing listening there.
pub(crate) fn ask_open(data: &Path) -> Result<(), String> {
    for _ in 0..TRIES {
        if let Some((port, key)) = said(data) {
            let at = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
            if let Ok(mut stream) = TcpStream::connect_timeout(&at, Duration::from_secs(1))
                && stream
                    .write_all(format!("{key} {OPEN}\n").as_bytes())
                    .is_ok()
            {
                return Ok(());
            }
        }
        std::thread::sleep(BETWEEN_TRIES);
    }
    Err(format!(
        "Hydra is already running on {}, but did not answer.",
        data.display()
    ))
}

/// Whether Hydra runs on `data` now: its lock is held.
pub(crate) fn running(data: &Path) -> bool {
    let Ok(lock) = OpenOptions::new().write(true).open(data.join(LOCK)) else {
        return false;
    };
    matches!(lock.try_lock(), Err(TryLockError::WouldBlock))
}

/// Ask the Hydra running on `data` for a screen in this terminal, opened on
/// `seat` (`GAME:Name`) when one is named: the connection it is drawn over.
///
/// # Errors
///
/// It did not answer, or refused: why.
pub(crate) fn ask_tui(data: &Path, seat: Option<&str>) -> Result<TcpStream, String> {
    let mut refused = None;
    for _ in 0..TRIES {
        if let Some((port, key)) = said(data) {
            let at = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
            if let Ok(mut stream) = TcpStream::connect_timeout(&at, Duration::from_secs(1))
                && stream
                    .write_all(hydra_tui::wire::ask_line(&key, seat).as_bytes())
                    .is_ok()
            {
                match answer_of(&mut stream) {
                    Ok(()) => return Ok(stream),
                    Err(why) => refused = Some(why),
                }
                break;
            }
        }
        std::thread::sleep(BETWEEN_TRIES);
    }
    Err(refused.unwrap_or_else(|| {
        format!(
            "Hydra on {} did not answer: is it starting?",
            data.display()
        )
    }))
}

/// Hydra's answer line, read a byte at a time so nothing after it is taken.
fn answer_of(stream: &mut TcpStream) -> Result<(), String> {
    use std::io::Read as _;
    let _ = stream.set_read_timeout(Some(SAY_WAIT * 5));
    let mut line = Vec::new();
    let mut byte = [0u8; 1];
    while u64::try_from(line.len()).unwrap_or(u64::MAX) < LONGEST_LINE {
        match stream.read(&mut byte) {
            Ok(1) if byte[0] == b'\n' => break,
            Ok(1) => line.push(byte[0]),
            Ok(_) => return Err("Hydra closed the connection.".to_owned()),
            Err(why) => return Err(format!("Hydra did not answer: {why}")),
        }
    }
    let _ = stream.set_read_timeout(None);
    hydra_tui::wire::answered(&String::from_utf8_lossy(&line))
}

/// The port and key the running Hydra wrote, when they read.
fn said(data: &Path) -> Option<(u16, String)> {
    let text = std::fs::read_to_string(data.join(PORT)).ok()?;
    let mut words = text.split_whitespace();
    let port = words.next()?.parse().ok()?;
    let key = words.next()?.to_owned();
    Some((port, key))
}

/// Answer every launch that asks for the windows, or a terminal's screen:
/// `asked` is called with each. Runs for as long as the runtime does.
pub(crate) async fn answer(asks: Asks, asked: impl Fn(Asked) + Send + 'static) {
    let Asks { listener, key } = asks;
    let listener = match listener
        .set_nonblocking(true)
        .and_then(|()| tokio::net::TcpListener::from_std(listener))
    {
        Ok(listener) => listener,
        Err(why) => {
            eprintln!("[hydra] another launch cannot open the windows: {why}");
            return;
        }
    };
    while let Ok((stream, _)) = listener.accept().await {
        let mut line = String::new();
        // A terminal says nothing more until it is answered, so the reader
        // holds nothing past the line.
        let mut heard = tokio::io::BufReader::new(stream.take(LONGEST_LINE));
        let read = tokio::time::timeout(SAY_WAIT, heard.read_line(&mut line)).await;
        if !matches!(read, Ok(Ok(_))) {
            continue;
        }
        let mut words = line.split_whitespace();
        if words.next() != Some(key.as_str()) {
            continue;
        }
        match words.next() {
            Some(OPEN) => asked(Asked::Open),
            Some(TUI) => {
                let seat = words.next().map(str::to_owned);
                let stream = heard.into_inner().into_inner();
                match terminal(stream) {
                    Ok(stream) => asked(Asked::Tui(stream, seat)),
                    Err(why) => eprintln!("[hydra] a terminal could not attach: {why}"),
                }
            }
            _ => {}
        }
    }
}

/// A terminal's connection, told yes, made blocking for the threads that
/// draw its screen.
fn terminal(stream: tokio::net::TcpStream) -> std::io::Result<TcpStream> {
    let mut stream = stream.into_std()?;
    stream.set_nonblocking(false)?;
    stream.set_nodelay(true)?;
    stream.write_all(hydra_tui::wire::answer_line(None).as_bytes())?;
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use tokio::io::AsyncWriteExt as _;
    use tokio::sync::mpsc;

    use super::*;

    fn scratch(test: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("hydra-instance-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn first(dir: &Path) -> (Held, Asks) {
        match claim(dir).unwrap() {
            Claim::First(held, asks) => (held, asks),
            Claim::Running => panic!("nothing else holds {}", dir.display()),
        }
    }

    #[test]
    fn a_second_claim_finds_the_first_running_until_it_ends() {
        let dir = scratch("second");
        let (held, _asks) = first(&dir);
        assert!(matches!(claim(&dir).unwrap(), Claim::Running));
        drop(held);
        let (held, _asks) = first(&dir);
        drop(held);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A process started fresh has the lock once the one before it lets go,
    /// and finds another running when none does.
    #[test]
    fn a_fresh_start_waits_for_the_one_before_it_to_leave() {
        let dir = scratch("fresh");
        let (held, _asks) = first(&dir);
        let leaving = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            drop(held);
        });
        assert!(matches!(
            claim_within(&dir, Duration::from_secs(10)).unwrap(),
            Claim::First(..)
        ));
        leaving.join().unwrap();

        let stays = scratch("stays");
        let (_held, _asks) = first(&stays);
        assert!(matches!(
            claim_within(&stays, Duration::from_millis(300)).unwrap(),
            Claim::Running
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&stays);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_second_launch_asks_the_first_for_its_windows() {
        let dir = scratch("ask");
        let (held, asks) = first(&dir);
        let (told, mut heard) = mpsc::unbounded_channel();
        tokio::spawn(answer(asks, move |asked| {
            if matches!(asked, Asked::Open) {
                let _ = told.send(());
            }
        }));
        let asking = dir.clone();
        tokio::task::spawn_blocking(move || ask_open(&asking))
            .await
            .unwrap()
            .unwrap();
        tokio::time::timeout(Duration::from_secs(5), heard.recv())
            .await
            .unwrap()
            .unwrap();
        drop(held);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A terminal asking for a screen is told yes and handed over with the
    /// character it named, the connection kept; and Hydra is seen running.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_terminal_is_told_yes_and_handed_over() {
        let dir = scratch("tui");
        assert!(!running(&dir), "nothing yet");
        let (held, asks) = first(&dir);
        assert!(running(&dir));
        let (told, mut heard) = mpsc::unbounded_channel();
        tokio::spawn(answer(asks, move |asked| {
            if let Asked::Tui(stream, seat) = asked {
                let _ = told.send((stream, seat));
            }
        }));
        let asking = dir.clone();
        let client = tokio::task::spawn_blocking(move || ask_tui(&asking, Some("GS3:Ashryn")))
            .await
            .unwrap()
            .unwrap();
        let (_server, seat) = tokio::time::timeout(Duration::from_secs(5), heard.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(seat.as_deref(), Some("GS3:Ashryn"));
        drop(client);
        drop(held);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_launch_without_the_key_is_not_heard() {
        let dir = scratch("key");
        let (held, asks) = first(&dir);
        let (port, _) = said(&dir).unwrap();
        let (told, mut heard) = mpsc::unbounded_channel();
        tokio::spawn(answer(asks, move |_| {
            let _ = told.send(());
        }));
        let mut stream = tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .await
            .unwrap();
        stream.write_all(b"not-the-key open\n").await.unwrap();
        drop(stream);
        let waited = tokio::time::timeout(Duration::from_millis(500), heard.recv()).await;
        assert!(waited.is_err(), "a wrong key opened the windows");
        drop(held);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
