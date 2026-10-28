//! The new programs taken out of their release file and put where the
//! running ones are: Hydra's, and those that come with it.
//!
//! Windows lets no one write over or take away a program while it runs, but
//! lets it be renamed. So each new program is written beside its old one
//! first; then each old one is set aside under a name of its own --
//! `hydra.old.exe`, or `hydra.old-1.exe` while a terminal still runs the
//! one an update set aside before -- and each new one takes its name. A step
//! that fails puts every program back as it was, so the programs are never
//! of two releases. What was set aside goes as Hydra next starts, once
//! nothing runs it ([`clear_old`]).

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

/// The program `program`, read out of `zip`, when it is there: none when
/// the release has no such program.
///
/// # Errors
///
/// `zip` is no zip, or `program` cannot be read out of it: why.
pub(crate) fn unpack_if(zip: &[u8], program: &str) -> Result<Option<Vec<u8>>, String> {
    let archive = zip::ZipArchive::new(Cursor::new(zip))
        .map_err(|why| format!("The release file cannot be opened: {why}"))?;
    if archive.index_for_name(program).is_none() {
        return Ok(None);
    }
    unpack(zip, program).map(Some)
}

/// Put each program in place of its path, all or none: from their next
/// start, the paths are the new programs. A path with no program yet is
/// given one.
///
/// # Errors
///
/// A program could not be written, or a path could not be moved aside or
/// given its new program: why. Every path is then as it was, unless even
/// putting one back failed, which the error says, naming what to rename.
pub(crate) fn put_in_place(programs: &[(PathBuf, Vec<u8>)]) -> Result<(), String> {
    // Each written beside its path first.
    let mut staged: Vec<PathBuf> = Vec::new();
    for (exe, bytes) in programs {
        let new = beside(exe, "new");
        let written = write(&new, bytes).and_then(|()| runnable(exe, &new));
        staged.push(new);
        if let Err(why) = written {
            remove_all(&staged);
            return Err(why);
        }
    }
    // Each old one set aside, then each new one given its name.
    let mut done = Done::default();
    let swapped = programs
        .iter()
        .zip(&staged)
        .try_for_each(|((exe, _), new)| done.swap(exe, new));
    remove_all(&staged);
    match swapped {
        // What no program runs goes at once; one still running is left for
        // the next start.
        Ok(()) => {
            for (_, old) in &done.aside {
                let _ = std::fs::remove_file(old);
            }
            Ok(())
        }
        Err(why) => match done.undo() {
            Ok(()) => Err(why),
            Err(stuck) => Err(format!("{why}; and {stuck}")),
        },
    }
}

/// What a swap has done, to undo.
#[derive(Default)]
struct Done {
    /// Each path set aside, and where.
    aside: Vec<(PathBuf, PathBuf)>,
    /// Each path given its new program.
    placed: Vec<PathBuf>,
}

impl Done {
    /// `exe` set aside, when it is there, and `new`, written beside it,
    /// given its name.
    fn swap(&mut self, exe: &Path, new: &Path) -> Result<(), String> {
        if exe.exists() {
            let old = free_old(exe);
            aside(exe, &old)
                .map_err(|why| format!("{} cannot be moved aside: {why}", exe.display()))?;
            self.aside.push((exe.to_path_buf(), old));
        }
        std::fs::rename(new, exe)
            .map_err(|why| format!("{} cannot be put in place: {why}", exe.display()))?;
        self.placed.push(exe.to_path_buf());
        Ok(())
    }

    /// Every path as it was: each new program taken away, each old one
    /// given its name back.
    fn undo(self) -> Result<(), String> {
        remove_all(&self.placed);
        let mut stuck = Vec::new();
        for (exe, old) in self.aside.iter().rev() {
            if std::fs::rename(old, exe).is_err() {
                stuck.push(format!(
                    "{} could not be put back: rename it to {} by hand before Hydra's next start",
                    old.display(),
                    exe.display()
                ));
            }
        }
        if stuck.is_empty() {
            Ok(())
        } else {
            Err(stuck.join("; "))
        }
    }
}

/// `bytes` written to `path`, all of it on the disk.
fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    std::fs::File::create(path)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            file.sync_all()
        })
        .map_err(|why| format!("{} cannot be written: {why}", path.display()))
}

/// `new` made runnable where it goes: `exe`'s permissions when there is an
/// `exe`, a program's otherwise.
fn runnable(exe: &Path, new: &Path) -> Result<(), String> {
    let made = match std::fs::metadata(exe) {
        Ok(running) => std::fs::set_permissions(new, running.permissions()),
        #[cfg(unix)]
        Err(_) => {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(new, std::fs::Permissions::from_mode(0o755))
        }
        #[cfg(not(unix))]
        Err(_) => Ok(()),
    };
    made.map_err(|why| format!("{} cannot be made runnable: {why}", new.display()))
}

/// Each of `paths` taken away, where it is.
fn remove_all(paths: &[PathBuf]) {
    for path in paths {
        let _ = std::fs::remove_file(path);
    }
}

/// The name `exe` is set aside under: `old`, or the first of `old-1`,
/// `old-2` and on that is free, one a program still runs being kept.
fn free_old(exe: &Path) -> PathBuf {
    (0_u32..1000)
        .map(|at| {
            if at == 0 {
                beside(exe, "old")
            } else {
                beside(exe, &format!("old-{at}"))
            }
        })
        .find(|old| match std::fs::remove_file(old) {
            Ok(()) => true,
            Err(why) => why.kind() == std::io::ErrorKind::NotFound,
        })
        .unwrap_or_else(|| beside(exe, "old"))
}

/// `exe` renamed `old`. Windows holds a program's file a moment as it starts,
/// and a virus scanner as it reads a file new to it: one held so is tried
/// again for up to a second.
fn aside(exe: &Path, old: &Path) -> std::io::Result<()> {
    /// Windows' "being used by another process".
    const SHARING_VIOLATION: i32 = 32;
    let mut tries = 0;
    loop {
        match std::fs::rename(exe, old) {
            Err(why) if why.raw_os_error() == Some(SHARING_VIOLATION) && tries < 20 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            done => return done,
        }
    }
}

/// Take away every program an update set aside beside `exe` --
/// `hydra.old.exe`, `hydra.old-1.exe` and on -- now no longer running: as
/// Hydra starts. One still running is left for the next start.
pub(crate) fn clear_old(exe: &Path) {
    let (Some(folder), Some(stem)) = (exe.parent(), exe.file_stem()) else {
        return;
    };
    let Ok(found) = std::fs::read_dir(folder) else {
        return;
    };
    let lead = format!("{}.old", stem.to_string_lossy());
    let tail = exe.extension().map_or_else(String::new, |extension| {
        format!(".{}", extension.to_string_lossy())
    });
    for entry in found.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let Some(between) = name
            .strip_prefix(lead.as_str())
            .and_then(|rest| rest.strip_suffix(tail.as_str()))
        else {
            continue;
        };
        let numbered = between
            .strip_prefix('-')
            .is_some_and(|at| !at.is_empty() && at.bytes().all(|b| b.is_ascii_digit()));
        if between.is_empty() || numbered {
            let _ = std::fs::remove_file(entry.path());
        }
    }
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

    /// A program that comes with Hydra is read out when the release has
    /// it, and none when it does not; Hydra's own release file still reads.
    #[test]
    fn a_program_that_comes_with_hydra_is_read_when_there() {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("hydra.exe", options).unwrap();
        zip.write_all(b"the new hydra").unwrap();
        zip.start_file("hydra-tui.exe", options).unwrap();
        zip.write_all(b"the new terminal").unwrap();
        let both = zip.finish().unwrap().into_inner();
        assert_eq!(
            unpack_if(&both, "hydra-tui.exe").unwrap().as_deref(),
            Some(&b"the new terminal"[..])
        );
        let alone = release_zip(b"the new hydra");
        assert_eq!(unpack_if(&alone, "hydra-tui.exe").unwrap(), None);
        assert!(unpack_if(b"not a zip", "hydra-tui.exe").is_err());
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
        put_in_place(&[(exe.clone(), b"new".to_vec())]).unwrap();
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
        put_in_place(&[(exe.clone(), b"new".to_vec())]).unwrap();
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
        put_in_place(&[(exe.clone(), b"second".to_vec())]).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"second");
        running.kill().unwrap();
        running.wait().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Hydra and its terminal's program are put in place together; one
    /// with no program yet is given its own.
    #[test]
    fn programs_are_put_in_place_together() {
        let dir = scratch("together");
        let (hydra, tui) = (dir.join("hydra.exe"), dir.join("hydra-tui.exe"));
        std::fs::write(&hydra, b"old hydra").unwrap();
        put_in_place(&[
            (tui.clone(), b"new terminal".to_vec()),
            (hydra.clone(), b"new hydra".to_vec()),
        ])
        .unwrap();
        assert_eq!(std::fs::read(&hydra).unwrap(), b"new hydra");
        assert_eq!(std::fs::read(&tui).unwrap(), b"new terminal");
        assert!(!dir.join("hydra-tui.new.exe").exists());
        assert!(!dir.join("hydra.new.exe").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A program that cannot be written leaves every program as it was,
    /// and nothing beside them.
    #[test]
    fn a_program_not_written_changes_nothing() {
        let dir = scratch("unwritten");
        let hydra = dir.join("hydra.exe");
        std::fs::write(&hydra, b"old hydra").unwrap();
        let nowhere = dir.join("no folder").join("hydra-tui.exe");
        assert!(
            put_in_place(&[
                (hydra.clone(), b"new hydra".to_vec()),
                (nowhere, b"new terminal".to_vec()),
            ])
            .is_err()
        );
        assert_eq!(std::fs::read(&hydra).unwrap(), b"old hydra");
        assert!(!dir.join("hydra.new.exe").exists());
        assert!(!dir.join("hydra.old.exe").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The second program failing to be set aside, after the first was put
    /// in place, puts the first back: the two are never of two releases.
    #[cfg(windows)]
    #[test]
    fn a_failure_after_the_first_puts_it_back() {
        let dir = scratch("undo");
        let tui = dir.join("hydra-tui.exe");
        std::fs::write(&tui, b"old terminal").unwrap();
        // A folder a program runs in cannot be renamed: Hydra's place, here.
        let hydra = dir.join("held");
        std::fs::create_dir_all(&hydra).unwrap();
        let mut running = run_from(&dir.join("pinger.exe"));
        running.kill().unwrap();
        running.wait().unwrap();
        let mut holding = std::process::Command::new(dir.join("pinger.exe"))
            .args(["-n", "30", "127.0.0.1"])
            .current_dir(&hydra)
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let failed = put_in_place(&[
            (tui.clone(), b"new terminal".to_vec()),
            (hydra.clone(), b"new hydra".to_vec()),
        ]);
        holding.kill().unwrap();
        holding.wait().unwrap();
        assert!(failed.is_err());
        assert_eq!(std::fs::read(&tui).unwrap(), b"old terminal", "put back");
        assert!(hydra.is_dir(), "left as it was");
        assert!(!dir.join("hydra-tui.old.exe").exists());
        assert!(!dir.join("hydra-tui.new.exe").exists());
        assert!(!dir.join("held.new").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Updated again while a terminal still runs the program set aside
    /// before: the program is set aside under the next name, no terminal
    /// closed, and every one set aside goes once nothing runs it.
    #[cfg(windows)]
    #[test]
    fn an_update_while_the_one_set_aside_runs_takes_the_next_name() {
        let dir = scratch("retry");
        let tui = dir.join("hydra-tui.exe");
        let mut running = run_from(&dir.join("hydra-tui.old.exe"));
        std::fs::write(&tui, b"idle terminal").unwrap();
        put_in_place(&[(tui.clone(), b"new terminal".to_vec())]).unwrap();
        assert_eq!(std::fs::read(&tui).unwrap(), b"new terminal");
        // Set aside as `old-1`, which no program runs: gone at once.
        assert!(!dir.join("hydra-tui.old-1.exe").exists(), "not running");
        clear_old(&tui);
        assert!(dir.join("hydra-tui.old.exe").exists(), "still running");
        running.kill().unwrap();
        running.wait().unwrap();
        for _ in 0..100 {
            clear_old(&tui);
            if !dir.join("hydra-tui.old.exe").exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(!dir.join("hydra-tui.old.exe").exists());
        assert!(tui.exists(), "the program itself kept");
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
