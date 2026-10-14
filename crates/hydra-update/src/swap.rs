//! The new program taken out of its release file and put where the running
//! one is.
//!
//! Windows lets no one write over or take away a program while it runs, but
//! lets it be renamed: the running `hydra.exe` becomes `hydra.old.exe`, the
//! new program takes its name, and the old one goes as Hydra next starts
//! ([`clear_old`]). Where the system allows it, the new program replaces the
//! old at once: anywhere but Windows, and on Windows when the program being
//! replaced is not the one running.

use std::io::{Cursor, Read as _, Write as _};
use std::path::{Path, PathBuf};

/// The program `program`, read out of `zip`, the release file.
///
/// # Errors
///
/// `zip` is no zip, or has no `program`: why.
pub(crate) fn unpack(zip: &[u8], program: &str) -> Result<Vec<u8>, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(zip))
        .map_err(|why| format!("The release file cannot be opened: {why}"))?;
    let mut entry = archive
        .by_name(program)
        .map_err(|why| format!("The release file has no {program}: {why}"))?;
    let mut bytes = Vec::with_capacity(usize::try_from(entry.size()).unwrap_or(0));
    entry
        .read_to_end(&mut bytes)
        .map_err(|why| format!("{program} cannot be read out of the release file: {why}"))?;
    Ok(bytes)
}

/// Put `program` in place of `exe`: written beside it first, then given its
/// name. From its next start, `exe` is the new program.
///
/// # Errors
///
/// The new program could not be written, or `exe` could not be moved aside
/// for it: why. `exe` is as it was.
pub(crate) fn put_in_place(exe: &Path, program: &[u8]) -> Result<(), String> {
    let new = beside(exe, "new");
    std::fs::File::create(&new)
        .and_then(|mut file| {
            file.write_all(program)?;
            file.sync_all()
        })
        .map_err(|why| format!("{} cannot be written: {why}", new.display()))?;
    // Written: from here a failure takes it away again, so a failed update
    // leaves no second program beside Hydra's.
    let swapped = swap_in(exe, &new);
    if swapped.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    swapped
}

/// Give `new`, written beside `exe`, `exe`'s name.
fn swap_in(exe: &Path, new: &Path) -> Result<(), String> {
    // Executable where it is: the running program's permissions.
    if let Ok(running) = std::fs::metadata(exe) {
        std::fs::set_permissions(new, running.permissions())
            .map_err(|why| format!("{} cannot be made runnable: {why}", new.display()))?;
    }
    if std::fs::rename(new, exe).is_ok() {
        return Ok(());
    }
    let old = beside(exe, "old");
    match std::fs::remove_file(&old) {
        Err(why) if why.kind() != std::io::ErrorKind::NotFound => {
            return Err(format!("{} cannot be taken away: {why}", old.display()));
        }
        _ => {}
    }
    std::fs::rename(exe, &old)
        .map_err(|why| format!("{} cannot be moved aside: {why}", exe.display()))?;
    if let Err(why) = std::fs::rename(new, exe) {
        // Put back as it was, so Hydra starts as before.
        if std::fs::rename(&old, exe).is_err() {
            return Err(format!(
                "{} cannot be put in place ({why}), and {} could not be put back: \
                 rename it to {} by hand before Hydra's next start",
                exe.display(),
                old.display(),
                exe.display()
            ));
        }
        return Err(format!("{} cannot be put in place: {why}", exe.display()));
    }
    Ok(())
}

/// Take away the program an update set aside beside `exe`, now no longer
/// running: as Hydra starts. Left for the next start when it still runs.
pub fn clear_old(exe: &Path) {
    let _ = std::fs::remove_file(beside(exe, "old"));
}

/// `exe` with `mark` before its extension: `hydra.exe` and `new` make
/// `hydra.new.exe`; `hydra` makes `hydra.new`.
fn beside(exe: &Path, mark: &str) -> PathBuf {
    let stem = exe.file_stem().unwrap_or_default().to_string_lossy();
    let name = match exe.extension() {
        Some(extension) => format!("{stem}.{mark}.{}", extension.to_string_lossy()),
        None => format!("{stem}.{mark}"),
    };
    exe.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(test: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hydra-update-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A zip as the Windows release is made: `hydra.exe` in it, deflated.
    fn release_zip(program: &[u8]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("hydra.exe", options).unwrap();
        zip.write_all(program).unwrap();
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn the_new_and_old_names_sit_beside_the_program() {
        let dir = Path::new("hydra");
        assert_eq!(
            beside(&dir.join("hydra.exe"), "new"),
            dir.join("hydra.new.exe")
        );
        assert_eq!(
            beside(&dir.join("hydra.exe"), "old"),
            dir.join("hydra.old.exe")
        );
        assert_eq!(beside(&dir.join("hydra"), "new"), dir.join("hydra.new"));
    }

    #[test]
    fn the_program_is_read_out_of_the_release_file() {
        let zip = release_zip(b"the new hydra");
        assert_eq!(unpack(&zip, "hydra.exe").unwrap(), b"the new hydra");
        assert!(unpack(&zip, "hydra").is_err());
        assert!(unpack(b"not a zip", "hydra.exe").is_err());
    }

    /// A program not running is replaced at once, and nothing is left
    /// beside it.
    #[test]
    fn a_program_not_running_is_replaced_at_once() {
        let dir = scratch("idle");
        let exe = dir.join("hydra.exe");
        std::fs::write(&exe, b"old").unwrap();
        put_in_place(&exe, b"new").unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"new");
        assert!(!dir.join("hydra.new.exe").exists());
        assert!(!dir.join("hydra.old.exe").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A program running from its file is set aside as `hydra.old.exe`, the
    /// new one takes its name, and the old goes once it has stopped.
    #[cfg(windows)]
    #[test]
    fn a_running_program_is_set_aside_and_goes_once_stopped() {
        let dir = scratch("running");
        let exe = dir.join("hydra.exe");
        let mut running = run_from(&exe);
        put_in_place(&exe, b"new").unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"new");
        let old = dir.join("hydra.old.exe");
        assert!(old.exists());
        clear_old(&exe);
        assert!(old.exists(), "taken away while it still runs");
        running.kill().unwrap();
        running.wait().unwrap();
        // Windows may hold a program's file a moment after it ends.
        for _ in 0..100 {
            clear_old(&exe);
            if !old.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(!old.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Updated a second time before Hydra starts again, the program still
    /// running is `hydra.old.exe`: `hydra.exe` is replaced at once.
    #[cfg(windows)]
    #[test]
    fn a_second_update_before_a_start_replaces_the_first() {
        let dir = scratch("twice");
        let exe = dir.join("hydra.exe");
        let mut running = run_from(&dir.join("hydra.old.exe"));
        std::fs::write(&exe, b"first").unwrap();
        put_in_place(&exe, b"second").unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"second");
        running.kill().unwrap();
        running.wait().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A program running from `path`: Windows' own `ping`, copied there and
    /// left pinging long enough for the test.
    #[cfg(windows)]
    fn run_from(path: &Path) -> std::process::Child {
        let system = std::env::var_os("SystemRoot").unwrap();
        std::fs::copy(Path::new(&system).join("System32").join("PING.EXE"), path).unwrap();
        std::process::Command::new(path)
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap()
    }
}
