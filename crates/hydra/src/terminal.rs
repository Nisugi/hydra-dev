//! A terminal opened by Hydra itself: `hydra-tui` in a console window of its
//! own, on a character shown in a terminal as it starts, or on the hub from
//! the tray.
//!
//! It runs the `hydra-tui` beside this executable from Hydra's working
//! directory, where the data folder is, and attaches as any `hydra-tui`
//! does.
//!
//! On Windows `cmd`'s `start` opens the console: the program it starts has
//! the new console's own input and output, where one started directly
//! would write to wherever Hydra's own output goes, its log or its console.
//! Windows 11 hands a new console to the terminal its settings choose.
//! Elsewhere the system's terminal is asked: Terminal on macOS,
//! `x-terminal-emulator` on Linux and the like.

use std::path::Path;
use std::process::{Command, Stdio};

use hydra_board::Sessions;

/// Open a terminal on the seat numbered `id`, while it is seated: why not,
/// when it cannot be, said to the player.
pub(crate) fn open_on(sessions: &Sessions, id: u32) {
    let Some(seat) = sessions.seats().into_iter().find(|seat| seat.id == id) else {
        return;
    };
    if let Err(why) = open(Some(&format!("{}:{}", seat.game, seat.name))) {
        eprintln!("[hydra] {why}");
        sessions.tell(why);
    }
}

/// Open a terminal attached to Hydra, on `seat` (`GAME:Name`) when one is
/// named.
///
/// # Errors
///
/// Hydra cannot find itself or where it runs, or no terminal opens: why.
pub(crate) fn open(seat: Option<&str>) -> Result<(), String> {
    let exe = std::env::current_exe()
        .map_err(|why| format!("Hydra cannot find itself: {why}"))?
        .with_file_name(format!("hydra-tui{}", std::env::consts::EXE_SUFFIX));
    let dir =
        std::env::current_dir().map_err(|why| format!("Hydra cannot find where it runs: {why}"))?;
    let mut child = command(&exe, &dir, seat)
        .stdin(Stdio::null())
        .spawn()
        .map_err(|why| format!("No terminal could be opened: {why}"))?;
    // What opens the terminal leaves at once; waited for, it leaves nothing
    // behind.
    let _ = std::thread::Builder::new()
        .name("terminal".to_owned())
        .spawn(move || child.wait());
    Ok(())
}

/// What `hydra-tui` is told: to run in `dir`, on `seat` when one is named.
fn tui_args(dir: &Path, seat: Option<&str>) -> Vec<String> {
    let mut args = vec!["--in".to_owned(), dir.display().to_string()];
    args.extend(seat.map(str::to_owned));
    args
}

/// What opens the terminal: `cmd`, itself with no window, starting `exe` in
/// a console of its own.
#[cfg(windows)]
fn command(exe: &Path, dir: &Path, seat: Option<&str>) -> Command {
    use std::os::windows::process::CommandExt as _;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut command = Command::new("cmd.exe");
    command
        .raw_arg(start_line(exe, dir, seat))
        .creation_flags(CREATE_NO_WINDOW);
    command
}

/// `cmd`'s command line, starting `exe`, `hydra-tui`, in a console of its
/// own, its window titled Hydra. Each word quoted: `cmd` leaves what is
/// quoted as it is, and the program reads its words out of the quotes.
#[cfg(any(windows, test))]
fn start_line(exe: &Path, dir: &Path, seat: Option<&str>) -> String {
    let words: Vec<String> = std::iter::once(exe.display().to_string())
        .chain(tui_args(dir, seat))
        .map(crate::startup::quoted)
        .collect();
    format!("/d /c start \"Hydra\" {}", words.join(" "))
}

/// What opens the terminal: Terminal, told by `osascript` to run `exe`.
#[cfg(target_os = "macos")]
fn command(exe: &Path, dir: &Path, seat: Option<&str>) -> Command {
    let mut command = Command::new("osascript");
    command.args(apple_script(exe, dir, seat));
    command
}

/// `osascript`'s arguments: Terminal runs `exe` with its words, each in
/// single quotes for the shell, and comes to the front.
#[cfg(any(target_os = "macos", test))]
fn apple_script(exe: &Path, dir: &Path, seat: Option<&str>) -> Vec<String> {
    let shell = |word: &str| format!("'{}'", word.replace('\'', r"'\''"));
    let line = std::iter::once(exe.display().to_string())
        .chain(tui_args(dir, seat))
        .map(|word| shell(&word))
        .collect::<Vec<_>>()
        .join(" ");
    let line = line.replace('\\', r"\\").replace('"', "\\\"");
    vec![
        "-e".to_owned(),
        format!("tell application \"Terminal\" to do script \"{line}\""),
        "-e".to_owned(),
        "tell application \"Terminal\" to activate".to_owned(),
    ]
}

/// What opens the terminal: the system's own, running `exe`.
#[cfg(all(unix, not(target_os = "macos")))]
fn command(exe: &Path, dir: &Path, seat: Option<&str>) -> Command {
    let mut command = Command::new("x-terminal-emulator");
    command.arg("-e").arg(exe).args(tui_args(dir, seat));
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `cmd` starts Hydra in a console of its own, every word quoted, a
    /// root's backslash kept from escaping its quote.
    #[test]
    fn cmd_starts_hydra_in_a_console_of_its_own() {
        let exe = Path::new("C:\\Program Files\\Hydra\\hydra.exe");
        assert_eq!(
            start_line(exe, Path::new("G:\\dev\\hydra"), Some("GS3:Ashryn")),
            "/d /c start \"Hydra\" \"C:\\Program Files\\Hydra\\hydra.exe\" \"--in\" \
             \"G:\\dev\\hydra\" \"GS3:Ashryn\""
        );
        assert_eq!(
            start_line(exe, Path::new("G:\\"), None),
            "/d /c start \"Hydra\" \"C:\\Program Files\\Hydra\\hydra.exe\" \"--in\" \
             \"G:\\.\""
        );
    }

    /// `hydra-tui` is told where to run, and the character when there is
    /// one.
    #[test]
    fn the_terminal_runs_in_hydras_directory_on_its_character() {
        let dir = Path::new("data");
        assert_eq!(tui_args(dir, None), ["--in", "data"]);
        assert_eq!(
            tui_args(dir, Some("GS3:Ashryn")),
            ["--in", "data", "GS3:Ashryn"]
        );
    }

    /// Terminal is told the command line, each word quoted for the shell
    /// and the whole for `osascript`.
    #[test]
    fn terminal_is_told_the_command_line() {
        let script = apple_script(
            Path::new("/Applications/Hydra's/hydra-tui"),
            Path::new("/Users/me/hydra"),
            Some("GS3:Ashryn"),
        );
        assert_eq!(
            script[1],
            "tell application \"Terminal\" to do script \"'/Applications/Hydra'\\\\''s/hydra-tui' \
             '--in' '/Users/me/hydra' 'GS3:Ashryn'\""
        );
        assert_eq!(script[3], "tell application \"Terminal\" to activate");
    }

    /// On Windows the command is `cmd`, told the line as it is written.
    #[cfg(windows)]
    #[test]
    fn the_command_is_cmd_with_its_line() {
        let built = command(Path::new("C:\\hydra.exe"), Path::new("G:\\dev"), None);
        assert_eq!(built.get_program(), "cmd.exe");
        let args: Vec<_> = built.get_args().collect();
        assert_eq!(
            args,
            ["/d /c start \"Hydra\" \"C:\\hydra.exe\" \"--in\" \"G:\\dev\""]
        );
    }
}
