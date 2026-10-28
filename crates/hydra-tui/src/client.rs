//! The terminal's side of `hydra-tui`: the terminal made raw and given to
//! Hydra, which draws on it.
//!
//! Each key, paste, mouse event and resize goes to Hydra as it happens;
//! each frame Hydra draws is written as it comes. Text Hydra asks copied is
//! put on this computer's clipboard -- by the terminal itself (OSC 52) when
//! it is reached over SSH, where this computer's clipboard is not the
//! player's -- and a link Hydra asks opened is opened here. The terminal is
//! given back as it was however this ends.

use std::io::{self, Write as _};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use crossterm::event::{
    self, DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste,
    EnableFocusChange, EnableMouseCapture, Event, KeyboardEnhancementFlags, MouseButton,
    MouseEventKind, PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use crossterm::{cursor, execute, terminal};

use crate::wire::{self, Down, Mods, Mouse, MouseKind, Up};

/// How often the terminal is looked at for the end while nothing happens.
const POLL: Duration = Duration::from_millis(100);

/// The terminal made raw, alternate and listening to the mouse, until this
/// is dropped.
struct Raw {
    kitty: bool,
}

impl Raw {
    /// The terminal made ready; with the kitty keyboard protocol when
    /// `kitty`.
    fn new(kitty: bool) -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        // Made at once, so a step below that fails gives the terminal back.
        let mut raw = Self { kitty: false };
        let mut out = io::stdout();
        execute!(
            out,
            terminal::EnterAlternateScreen,
            EnableMouseCapture,
            EnableBracketedPaste,
            EnableFocusChange,
            cursor::Hide,
        )?;
        if kitty {
            raw.kitty = true;
            // Pushed on the alternate screen, so they go with it even on a
            // crash: the numpad's keys and every shifted key told exactly.
            let _ = execute!(
                out,
                PushKeyboardEnhancementFlags(
                    KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES
                        | KeyboardEnhancementFlags::REPORT_ALL_KEYS_AS_ESCAPE_CODES
                        | KeyboardEnhancementFlags::REPORT_ALTERNATE_KEYS
                )
            );
        }
        Ok(raw)
    }
}

impl Drop for Raw {
    fn drop(&mut self) {
        let mut out = io::stdout();
        if self.kitty {
            let _ = execute!(out, PopKeyboardEnhancementFlags);
        }
        let _ = execute!(
            out,
            crossterm::style::ResetColor,
            cursor::Show,
            DisableFocusChange,
            DisableBracketedPaste,
            DisableMouseCapture,
            terminal::LeaveAlternateScreen,
        );
        let _ = terminal::disable_raw_mode();
    }
}

/// Whether this terminal is reached from another computer, over SSH.
fn remote() -> bool {
    std::env::var_os("SSH_CONNECTION").is_some() || std::env::var_os("SSH_TTY").is_some()
}

/// Give this terminal to Hydra over `stream`, its keys exact by the kitty
/// keyboard protocol when the terminal speaks it or `kitty` says to, until
/// Hydra closes the screen or the connection ends: what Hydra said as it
/// closed it.
///
/// # Errors
///
/// The terminal could not be made ready, or the connection failed at once.
pub fn attach(stream: TcpStream, kitty: bool) -> Result<String, String> {
    let kitty = kitty || terminal::supports_keyboard_enhancement().unwrap_or(false);
    let (cols, rows) = terminal::size().map_err(|why| format!("The terminal's size: {why}"))?;
    let mut sending = stream
        .try_clone()
        .map_err(|why| format!("The connection: {why}"))?;
    let raw = Raw::new(kitty).map_err(|why| format!("The terminal cannot be made ready: {why}"))?;
    let remote = remote();
    wire::send_up(
        &mut sending,
        &Up::Hello {
            cols,
            rows,
            remote,
            kitty,
        },
    )
    .map_err(|why| format!("Hydra: {why}"))?;
    let over = Arc::new(AtomicBool::new(false));
    let said = Arc::new(Mutex::new(None::<String>));
    let drawing = {
        let (over, said) = (Arc::clone(&over), Arc::clone(&said));
        std::thread::spawn(move || draw(stream, remote, &over, &said))
    };
    while !over.load(Ordering::Relaxed) {
        let up = match event::poll(POLL) {
            Ok(true) => match event::read() {
                Ok(event) => up(event),
                Err(_) => break,
            },
            Ok(false) => None,
            Err(_) => break,
        };
        if let Some(up) = up
            && wire::send_up(&mut sending, &up).is_err()
        {
            break;
        }
    }
    let _ = wire::send_up(&mut sending, &Up::Bye);
    let _ = sending.shutdown(std::net::Shutdown::Both);
    let _ = drawing.join();
    drop(raw);
    let said = said.lock().unwrap_or_else(PoisonError::into_inner).take();
    Ok(said.unwrap_or_else(|| "Hydra closed the connection.".to_owned()))
}

/// Write what Hydra draws until it closes the screen or the connection
/// ends; then say it is over, and why.
fn draw(mut stream: TcpStream, remote: bool, over: &AtomicBool, said: &Mutex<Option<String>>) {
    let mut out = io::stdout();
    // Kept for the whole attachment: on Linux the text copied lives only as
    // long as the clipboard that set it.
    let mut clipboard = None;
    loop {
        match wire::read_down(&mut stream) {
            Ok(Down::Draw(bytes)) => {
                let mut locked = out.lock();
                if locked
                    .write_all(&bytes)
                    .and_then(|()| locked.flush())
                    .is_err()
                {
                    break;
                }
            }
            Ok(Down::Copy(text)) => copy(&mut out, &mut clipboard, &text, remote),
            Ok(Down::OpenUrl(url)) => open(&url),
            Ok(Down::Bye(why)) => {
                *said.lock().unwrap_or_else(PoisonError::into_inner) = Some(why);
                break;
            }
            Err(_) => break,
        }
    }
    over.store(true, Ordering::Relaxed);
}

/// `text` on the clipboard: this computer's, or, over SSH, the terminal's
/// own through OSC 52, which also serves when this computer has none.
/// `clipboard` is this computer's, opened the first time.
fn copy(
    out: &mut io::Stdout,
    clipboard: &mut Option<arboard::Clipboard>,
    text: &str,
    remote: bool,
) {
    if !remote && clipboard.is_none() {
        *clipboard = arboard::Clipboard::new().ok();
    }
    let here = !remote
        && clipboard
            .as_mut()
            .is_some_and(|clipboard| clipboard.set_text(text.to_owned()).is_ok());
    if !here {
        let _ = execute!(
            out,
            crossterm::clipboard::CopyToClipboard::to_clipboard_from(text)
        );
    }
}

/// `url` opened in this computer's browser: a web address alone.
fn open(url: &str) {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return;
    }
    #[cfg(windows)]
    let opened = std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn();
    #[cfg(target_os = "macos")]
    let opened = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let opened = std::process::Command::new("xdg-open").arg(url).spawn();
    drop(opened);
}

/// A terminal event as Hydra hears it; `None` for one it does not.
fn up(event: Event) -> Option<Up> {
    match event {
        Event::Key(key) => crate::client_keys::key(&key).map(Up::Key),
        Event::Paste(text) => Some(Up::Paste(text)),
        Event::Resize(cols, rows) => Some(Up::Resize { cols, rows }),
        Event::FocusGained => Some(Up::Focus(true)),
        Event::FocusLost => Some(Up::Focus(false)),
        Event::Mouse(mouse) => {
            let button = |button: MouseButton| match button {
                MouseButton::Left => wire::Button::Left,
                MouseButton::Right => wire::Button::Right,
                MouseButton::Middle => wire::Button::Middle,
            };
            let kind = match mouse.kind {
                MouseEventKind::Down(b) => MouseKind::Down(button(b)),
                MouseEventKind::Up(b) => MouseKind::Up(button(b)),
                MouseEventKind::Drag(b) => MouseKind::Drag(button(b)),
                MouseEventKind::Moved => MouseKind::Moved,
                MouseEventKind::ScrollUp => MouseKind::ScrollUp,
                MouseEventKind::ScrollDown => MouseKind::ScrollDown,
                _ => return None,
            };
            let mut held = 0;
            if mouse.modifiers.contains(event::KeyModifiers::CONTROL) {
                held |= Mods::CTRL;
            }
            if mouse.modifiers.contains(event::KeyModifiers::SHIFT) {
                held |= Mods::SHIFT;
            }
            if mouse.modifiers.contains(event::KeyModifiers::ALT) {
                held |= Mods::ALT;
            }
            Some(Up::Mouse(Mouse {
                kind,
                col: mouse.column,
                row: mouse.row,
                mods: Mods(held),
            }))
        }
    }
}
