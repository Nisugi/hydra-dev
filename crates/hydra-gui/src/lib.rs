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

mod alias_editor;
mod app;
pub mod badge;
pub mod bar;
mod calibration;
mod card;
mod carry;
mod chat;
mod compass_art;
mod doll_art;
mod doll_import;
mod editors_menu;
mod explorer;
#[cfg(test)]
mod fixture;
mod fonts;
mod form;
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
mod lookout_editor;
mod macro_editor;
mod main_menu;
mod menu;
mod pad;
mod picks;
mod pictures;
mod placement;
mod play;
mod reports;

/// The Reports pane drawn alone over a report, for a preview outside the
/// window: what the pane draws for the blocks a report crate said.
pub mod preview {
    /// Draw `report` as the Reports pane does; `sort` keeps how its tables
    /// are sorted between frames. A link clicked is the command returned.
    pub fn report_pane(
        ui: &mut egui::Ui,
        report: &hydra_report::Report,
        sort: &mut Option<(usize, usize, bool)>,
    ) -> Option<String> {
        crate::reports::draw::report(ui, report, sort)
    }
}
mod settings_menu;
mod snap;
mod story_picture;
mod stream_editor;
mod surveyor;
mod teams;
#[cfg(test)]
mod test_gpu;
mod text;
mod theme;
mod theme_editor;
mod titlebar_page;
mod widget;

// The board's modules, where the window's own once were: what the window
// shares with the web page and the binary.
use hydra_board::{disk, own, seat, sessions, store, tracked, trainer};

pub use app::{TITLE, run};

/// What is told of the windows' opening, stage by stage, for a start's log:
/// the window and its graphics ready, the app built, the first frame drawn.
type Told = Box<dyn Fn(&str) + Send>;

static OPENING: std::sync::Mutex<Option<Told>> = std::sync::Mutex::new(None);

/// Call `told` with each stage of the windows' opening, up to the first
/// frame drawn, the next time they open.
pub fn opening(told: impl Fn(&str) + Send + 'static) {
    if let Ok(mut telling) = OPENING.lock() {
        *telling = Some(Box::new(told));
    }
}

/// A stage of the opening is done: whoever asked is told; the last stage
/// is the first frame, and nothing is told after it.
pub(crate) fn opened(stage: &str) {
    let last = stage == FIRST_FRAME;
    if let Ok(mut telling) = OPENING.lock()
        && let Some(told) = telling.as_ref()
    {
        told(stage);
        if last {
            *telling = None;
        }
    }
}

/// The opening's last stage.
pub(crate) const FIRST_FRAME: &str = "the first frame is drawn";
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
