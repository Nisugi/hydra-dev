//! Hydra's windows: egui, drawing each character from its session.
//!
//! Each character has a play window: one command input,
//! and its widgets -- the story, the streams, the room, the vitals, the
//! clocks, the injuries, the effects and the rest -- held by windows inside
//! it that drag, resize, snap to a grid and sit in drawers, the layout kept
//! by the character's name, and keys bound to what they do (`keys`). The hub
//! lists every character, brings each one's window up, and launches the
//! roster's characters and new logins. What a window shows is `hydra-ui`'s,
//! projected without a toolkit; this draws it.

mod app;
mod attention;
pub mod bar;
mod calibration;
mod card;
mod carry;
mod chat;
mod doll_art;
mod doll_import;
mod explorer;
#[cfg(test)]
mod fixture;
mod fonts;
mod frames;
#[cfg(test)]
mod guide_pictures;
mod highlight_editor;
mod hotbar_editor;
mod hotbars;
mod hub;
mod keys;
mod launch;
mod layout;
mod logs;
mod menu;
mod pad;
mod perf_log;
mod pictures;
mod placement;
mod play;
mod settings_menu;
mod snap;
mod surveyor;
mod teams;
mod text;
mod theme;
mod theme_editor;
mod titlebar_page;
mod tracked;
mod widget;

// The board's modules, where the window's own once were: what the window
// shares with the web page and the binary.
use hydra_board::{disk, highlights, own, seat, sessions, store, trainer};

pub use app::{TITLE, run};

/// What is told once the windows have drawn their first frame, by the run
/// that opens them next: the end of a start, for its log.
static FIRST_FRAME: std::sync::Mutex<Option<Box<dyn FnOnce() + Send>>> =
    std::sync::Mutex::new(None);

/// Call `told` once, when the windows next draw their first frame.
pub fn first_frame(told: impl FnOnce() + Send + 'static) {
    if let Ok(mut first) = FIRST_FRAME.lock() {
        *first = Some(Box::new(told));
    }
}

/// A frame is drawn: whoever waited for the first is told.
pub(crate) fn frame_drawn() {
    if let Ok(mut first) = FIRST_FRAME.lock()
        && let Some(told) = first.take()
    {
        told();
    }
}
use hydra_board::{Seat, WebAt};

/// A seat's play window, as egui knows it: a native window of its own.
pub(crate) trait PlayWindow {
    /// Its play window's own native window.
    fn viewport(&self) -> egui::ViewportId;
}

impl PlayWindow for Seat {
    fn viewport(&self) -> egui::ViewportId {
        play_viewport(self.id)
    }
}

/// The play window of the seat `id`.
pub(crate) fn play_viewport(id: u32) -> egui::ViewportId {
    egui::ViewportId::from_hash_of(("play", id))
}

/// The windows as egui draws them, for the board to wake.
pub(crate) struct EguiWindows(pub(crate) egui::Context);

impl hydra_board::Windows for EguiWindows {
    fn repaint(&self) {
        self.0.request_repaint();
    }

    fn repaint_seat(&self, id: u32) {
        self.0.request_repaint();
        self.0.request_repaint_of(play_viewport(id));
    }

    fn open_url(&self, url: &str) {
        self.0.open_url(egui::OpenUrl::new_tab(url));
    }
}

/// What the board's disk calls to draw `context` again.
pub(crate) fn repaint(context: &egui::Context) -> disk::Repaint {
    let context = context.clone();
    std::sync::Arc::new(move || context.request_repaint())
}
