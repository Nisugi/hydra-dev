//! Hydra's side of an attached terminal: two threads of its own.
//!
//! One reads what the terminal sends. The other keeps the terminal's screen:
//! woken by what the terminal did and by the board (each character's feed
//! wakes it as it wakes the windows), it draws the screen into bytes and
//! sends them. What the terminal did is drawn at once; what the game did, no
//! oftener than [`PACE`]; the clocks at the next whole second, or oftener in
//! roundtime. A screen that cannot be written to for [`WRITE_WAIT`] is
//! given up, as is one whose terminal never says hello.
//!
//! Its characters play on when it leaves: a terminal is a window, not a
//! session.

use std::net::TcpStream;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use hydra_board::{Wake, Windows};
use ratatui::Terminal;
use ratatui::layout::Size;

use crate::Context;
use crate::app::App;
use crate::backend::Wire;
use crate::wire::{self, Down, Up};

/// The least time between two frames drawn for the game alone.
const PACE: Duration = Duration::from_millis(33);
/// How long a terminal has to say hello.
const HELLO_WAIT: Duration = Duration::from_secs(10);
/// How long a frame may take to be written before the terminal is given up.
const WRITE_WAIT: Duration = Duration::from_secs(10);

/// What wakes a screen.
enum Wakeup {
    /// The terminal said something.
    Up(Up),
    /// The terminal's connection ended.
    Gone,
    /// The board changed.
    Board,
    /// Open this link, the windows being closed.
    Url(String),
}

/// A screen as the board wakes it.
struct Screen(Sender<Wakeup>);

impl Windows for Screen {
    fn repaint(&self) {
        let _ = self.0.send(Wakeup::Board);
    }

    fn repaint_seat(&self, _id: u32) {
        let _ = self.0.send(Wakeup::Board);
    }

    fn open_url(&self, url: &str) {
        let _ = self.0.send(Wakeup::Url(url.to_owned()));
    }
}

/// A screen attached to the board until this is dropped, however its
/// thread ends.
struct Attached {
    wake: Wake,
    number: u64,
}

impl Drop for Attached {
    fn drop(&mut self) {
        self.wake.detached(self.number);
        hydra_board::store::flush();
    }
}

/// Keep a screen for the terminal on `stream`, opened on the character
/// named `seat` (`GAME:Name`) when one is, on threads of its own.
pub fn serve(stream: TcpStream, seat: Option<String>, context: Context) {
    let started = std::thread::Builder::new()
        .name("hydra-tui".to_owned())
        .spawn(move || {
            hydra_mem::part(hydra_mem::Part::Windows, || screen(stream, seat, context));
        });
    if let Err(why) = started {
        eprintln!("[hydra] a terminal's screen cannot start: {why}");
    }
}

/// Read what the terminal sends into `wakes` until its connection ends.
fn read(mut stream: TcpStream, wakes: &Sender<Wakeup>) {
    while let Ok(up) = wire::read_up(&mut stream) {
        let bye = up == Up::Bye;
        if wakes.send(Wakeup::Up(up)).is_err() || bye {
            return;
        }
    }
    let _ = wakes.send(Wakeup::Gone);
}

/// The terminal's first word: its size, where it is, its keys.
fn hello(wakes: &Receiver<Wakeup>) -> Option<(Size, bool)> {
    let until = Instant::now() + HELLO_WAIT;
    loop {
        let left = until.saturating_duration_since(Instant::now());
        match wakes.recv_timeout(left).ok()? {
            Wakeup::Up(Up::Hello {
                cols, rows, remote, ..
            }) => return Some((Size::new(cols, rows), remote)),
            Wakeup::Gone | Wakeup::Up(Up::Bye) => return None,
            _ => {}
        }
    }
}

/// The screen's thread: the connection shut down however it ends, so the
/// reading thread ends with it.
fn screen(mut stream: TcpStream, seat: Option<String>, context: Context) {
    keep(&mut stream, seat, context);
    let _ = stream.shutdown(std::net::Shutdown::Both);
}

/// Keep the screen for the terminal on `stream` until it ends.
fn keep(stream: &mut TcpStream, seat: Option<String>, context: Context) {
    let _ = stream.set_write_timeout(Some(WRITE_WAIT));
    let (wakes, woken) = mpsc::channel();
    let Ok(reading) = stream.try_clone() else {
        return;
    };
    {
        let wakes = wakes.clone();
        let started = std::thread::Builder::new()
            .name("hydra-tui-read".to_owned())
            .spawn(move || read(reading, &wakes));
        if started.is_err() {
            return;
        }
    }
    let Some((size, remote)) = hello(&woken) else {
        return;
    };
    let wake = context.sessions.wake();
    let number = wake.attached(Arc::new(Screen(wakes)));
    let _attached = Attached { wake, number };
    let Ok(mut terminal) = Terminal::new(Wire::new(size)) else {
        return;
    };
    let _ = terminal.clear();
    let mut closing = context.sessions.closes();
    let mut app = App::new(context, seat, remote);
    let mut last_drawn: Option<Instant> = None;
    let mut dirty = true;
    let mut input = true;
    loop {
        if *closing.borrow_and_update() {
            let _ = wire::send_down(stream, &Down::Bye("Hydra has shut down.".to_owned()));
            return;
        }
        if app.leaving() {
            let _ = wire::send_down(
                stream,
                &Down::Bye("Left; the characters play on.".to_owned()),
            );
            return;
        }
        let now = Instant::now();
        let paced = last_drawn.is_none_or(|at| now.saturating_duration_since(at) >= PACE);
        if dirty && (input || paced) {
            let began = Instant::now();
            if terminal.draw(|frame| app.draw(frame)).is_err() {
                return;
            }
            let bytes = terminal.backend_mut().take();
            if !bytes.is_empty() && wire::send_down(stream, &Down::Draw(bytes)).is_err() {
                return;
            }
            for down in app.take_out() {
                if wire::send_down(stream, &down).is_err() {
                    return;
                }
            }
            app.sent(began);
            last_drawn = Some(Instant::now());
            dirty = false;
            input = false;
        }
        let wait = if dirty {
            PACE.saturating_sub(last_drawn.map_or(PACE, |at| at.elapsed()))
        } else {
            app.due()
        };
        let first = match woken.recv_timeout(wait) {
            Ok(wakeup) => Some(wakeup),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        dirty = true;
        for wakeup in first.into_iter().chain(woken.try_iter()) {
            match wakeup {
                Wakeup::Up(Up::Resize { cols, rows }) => {
                    terminal.backend_mut().resize(Size::new(cols, rows));
                    let _ = terminal.autoresize();
                    let _ = terminal.clear();
                    input = true;
                }
                Wakeup::Up(up) => {
                    app.up(up);
                    input = true;
                }
                Wakeup::Gone => return,
                Wakeup::Board => {}
                Wakeup::Url(url) => {
                    if wire::send_down(stream, &Down::OpenUrl(url)).is_err() {
                        return;
                    }
                }
            }
        }
    }
}
