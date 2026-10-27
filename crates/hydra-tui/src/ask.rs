//! A terminal asking the Hydra running on a data folder for its screen.
//!
//! The running Hydra holds [`LOCK`] in the data folder for as long as it
//! runs, and writes the loopback port and key it listens on to [`PORT`]. A
//! terminal says the key and `tui` there, with the character to open on,
//! and the connection stays: Hydra answers in a line, then draws a screen
//! over it ([`crate::wire`]).

use std::fs::{OpenOptions, TryLockError};
use std::io::Write as _;
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The file whose lock says Hydra runs on the data folder.
pub const LOCK: &str = "hydra.lock";
/// Where the running process says which port and key it listens on.
pub const PORT: &str = "hydra.port";
/// How long a launch waits on the running process, which may be starting
/// up and not have said its port yet: twenty tries a quarter second apart.
pub const TRIES: u32 = 20;
/// The wait between two tries.
pub const BETWEEN_TRIES: Duration = Duration::from_millis(250);
/// How long the running process waits for a launch to say its line.
pub const SAY_WAIT: Duration = Duration::from_secs(2);
/// The longest line a launch is heard to the end of.
pub const LONGEST_LINE: u64 = 128;

/// Where Hydra keeps its own files: `HYDRA_DATA_DIR`, or `data` beside the
/// working directory.
#[must_use]
pub fn data_dir() -> PathBuf {
    std::env::var_os("HYDRA_DATA_DIR").map_or_else(|| PathBuf::from("data"), PathBuf::from)
}

/// Whether Hydra runs on `data` now: its lock is held.
#[must_use]
pub fn running(data: &Path) -> bool {
    let Ok(lock) = OpenOptions::new().write(true).open(data.join(LOCK)) else {
        return false;
    };
    matches!(lock.try_lock(), Err(TryLockError::WouldBlock))
}

/// The port and key the running Hydra wrote, when they read.
#[must_use]
pub fn said(data: &Path) -> Option<(u16, String)> {
    let text = std::fs::read_to_string(data.join(PORT)).ok()?;
    let mut words = text.split_whitespace();
    let port = words.next()?.parse().ok()?;
    let key = words.next()?.to_owned();
    Some((port, key))
}

/// Ask the Hydra running on `data` for a screen in this terminal, opened on
/// `seat` (`GAME:Name`) when one is named: the connection it is drawn over.
///
/// # Errors
///
/// It did not answer, or refused: why.
pub fn ask(data: &Path, seat: Option<&str>) -> Result<TcpStream, String> {
    let mut refused = None;
    for _ in 0..TRIES {
        if let Some((port, key)) = said(data) {
            let at = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
            if let Ok(mut stream) = TcpStream::connect_timeout(&at, Duration::from_secs(1))
                && stream
                    .write_all(crate::wire::ask_line(&key, seat).as_bytes())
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
    crate::wire::answered(&String::from_utf8_lossy(&line))
}
