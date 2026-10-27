//! Hydra's messages, kept where they can be read: what Hydra writes to its
//! standard error comes out of a pipe a line at a time, and each line goes
//! to the standard error the app had (Xcode's console, while it runs the
//! app) and to `hydra.log` in Hydra's folder, the one before it kept as
//! `hydra.log.1`.
//!
//! Nothing here hands a line to the system's log: under a debugger the
//! system's log copies what it is given to standard error, which is this
//! pipe, so every line would come round again until the pipe filled and
//! Hydra stopped at its next message.

use std::sync::Once;

/// How large `hydra.log` grows before it is kept as `hydra.log.1` and a
/// new one begun.
#[cfg(unix)]
const LOG_SIZE: u64 = 2 * 1024 * 1024;

/// The pipe is set up once.
static KEPT: Once = Once::new();

/// From now, each line written to standard error is kept: called with
/// Hydra's folder the current directory.
pub(crate) fn keep() {
    KEPT.call_once(|| {
        if let Err(why) = piped() {
            eprintln!("[hydra] its messages are not kept: {why}");
        }
    });
}

/// Standard error made the writing end of a pipe, its reading end read on
/// a thread of its own.
#[cfg(unix)]
fn piped() -> std::io::Result<()> {
    use std::io::BufRead;
    use std::os::fd::FromRawFd;

    let mut ends = [0; 2];
    // SAFETY: `ends` has room for the two descriptors `pipe` makes.
    if unsafe { libc::pipe(ends.as_mut_ptr()) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    let [reading, writing] = ends;
    // SAFETY: standard error is open; its copy is the app's own, kept for
    // the lines to go on to.
    let before = unsafe { libc::dup(libc::STDERR_FILENO) };
    if before < 0 {
        let why = std::io::Error::last_os_error();
        // SAFETY: both ends are open and owned by nothing else.
        unsafe {
            libc::close(reading);
            libc::close(writing);
        }
        return Err(why);
    }
    // SAFETY: both are open descriptors; standard error becomes the
    // writing end, which is then closed under its first name. On a
    // failure every descriptor made here is closed again.
    unsafe {
        if libc::dup2(writing, libc::STDERR_FILENO) < 0 {
            let why = std::io::Error::last_os_error();
            libc::close(reading);
            libc::close(writing);
            libc::close(before);
            return Err(why);
        }
        libc::close(writing);
    }
    // A copy of the app's standard error, to put back should the thread
    // not start: left on the pipe with no reader, the next message would
    // end the app.
    // SAFETY: `before` is open.
    let restore = unsafe { libc::dup(before) };
    // SAFETY: each is open and owned by nothing else.
    let (read, mut app) = unsafe {
        (
            std::fs::File::from_raw_fd(reading),
            std::fs::File::from_raw_fd(before),
        )
    };
    let started = std::thread::Builder::new()
        .name("hydra-log".to_owned())
        .spawn(move || {
            let mut file = Kept::open();
            for line in std::io::BufReader::new(read).lines().map_while(Result::ok) {
                let line = format!("{} {line}\n", clock());
                let _ = std::io::Write::write_all(&mut app, line.as_bytes());
                file.write(&line);
            }
        });
    let started = started.map(|_| ());
    // SAFETY: `restore` is open when it is not -1; standard error is put
    // back on it when the thread did not start, and it is closed either way.
    unsafe {
        if started.is_err() && restore >= 0 {
            libc::dup2(restore, libc::STDERR_FILENO);
        }
        if restore >= 0 {
            libc::close(restore);
        }
    }
    started?;
    Ok(())
}

/// Nothing to pipe where there is no Unix: the messages stay on standard
/// error.
#[cfg(not(unix))]
#[expect(clippy::unnecessary_wraps, reason = "the Unix build's, which can fail")]
fn piped() -> std::io::Result<()> {
    Ok(())
}

/// `hydra.log`, as it is written.
#[cfg(unix)]
struct Kept {
    file: Option<std::fs::File>,
    written: u64,
}

#[cfg(unix)]
impl Kept {
    const NAME: &'static str = "hydra.log";
    const BEFORE: &'static str = "hydra.log.1";

    fn open() -> Self {
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(Self::NAME)
            .ok();
        let written = file
            .as_ref()
            .and_then(|file| file.metadata().ok())
            .map_or(0, |meta| meta.len());
        Self { file, written }
    }

    /// `line` kept, the file begun again once it has grown to [`LOG_SIZE`].
    fn write(&mut self, line: &str) {
        if self.written >= LOG_SIZE {
            self.file = None;
            let _ = std::fs::rename(Self::NAME, Self::BEFORE);
            *self = Self::open();
        }
        if let Some(file) = self.file.as_mut()
            && std::io::Write::write_all(file, line.as_bytes()).is_ok()
        {
            self.written += u64::try_from(line.len()).unwrap_or(u64::MAX);
        }
    }
}

/// The time of day now, UTC, `HH:MM:SS`.
#[cfg(unix)]
fn clock() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
        % 86_400;
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}
