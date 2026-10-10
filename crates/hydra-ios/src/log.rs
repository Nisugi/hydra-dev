//! Hydra's messages handed to the app: what Hydra writes to its standard
//! error comes out of a pipe a line at a time, and each line goes to the
//! app's call, which writes it to the system log.

use std::ffi::c_char;
use std::sync::Once;

/// The handing over is set up once.
static HANDED: Once = Once::new();

/// From now, each line written to standard error goes to `log`.
pub(crate) fn hand_to(log: extern "C" fn(*const c_char)) {
    HANDED.call_once(|| {
        if let Err(why) = piped(log) {
            eprintln!("[hydra] its messages cannot be handed to the app: {why}");
        }
    });
}

/// Standard error made the writing end of a pipe, its reading end read on
/// a thread of its own, each line handed to `log`.
#[cfg(unix)]
fn piped(log: extern "C" fn(*const c_char)) -> std::io::Result<()> {
    use std::ffi::CString;
    use std::io::BufRead;
    use std::os::fd::FromRawFd;

    let mut ends = [0; 2];
    // SAFETY: `ends` has room for the two descriptors `pipe` makes.
    if unsafe { libc::pipe(ends.as_mut_ptr()) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    let [reading, writing] = ends;
    // SAFETY: both are open descriptors; standard error becomes the
    // writing end, which is then closed under its first name.
    unsafe {
        if libc::dup2(writing, libc::STDERR_FILENO) < 0 {
            return Err(std::io::Error::last_os_error());
        }
        libc::close(writing);
    }
    // SAFETY: the reading end is open and owned by nothing else.
    let read = unsafe { std::fs::File::from_raw_fd(reading) };
    std::thread::Builder::new()
        .name("hydra-log".to_owned())
        .spawn(move || {
            for line in std::io::BufReader::new(read).lines().map_while(Result::ok) {
                if let Ok(line) = CString::new(line) {
                    log(line.as_ptr());
                }
            }
        })?;
    Ok(())
}

/// No pipe where there is no Unix: the messages stay on standard error.
#[cfg(not(unix))]
#[expect(clippy::unnecessary_wraps, reason = "the Unix build's, which can fail")]
fn piped(_log: extern "C" fn(*const c_char)) -> std::io::Result<()> {
    Ok(())
}
