//! The windows: the hub, and each character's play window, on the main
//! thread.
//!
//! Blueprint: Cena's `cena-gui/src/app.rs`. eframe owns the main thread for
//! as long as the windows are open, so the binary runs the sessions and their
//! feeds on its runtime; this draws what the feeds left on the seats, sends
//! what the player typed, and hands the hub's requests to the binary, which
//! owns the session table ([`Sessions`]).
//!
//! The hub is eframe's own window. Each play window is another native window,
//! opened when its character is seated; closing it leaves the character
//! running, and its card brings it back. Closing the hub while characters
//! play asks first, as its Shut down does; the binary then stops every
//! character in order.
//!
//! A play window keeps its layout and the character's tracked effects in the
//! data folder's `layouts`, by game and name; the presets every character
//! adds from are kept there too.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use hydra_session::State;

use crate::hub::{Hub, HubAction, HubView};
use crate::layout::Library;
use crate::play::{Asked, Pictures, Play, PlayView};
use crate::seat::Seat;
use crate::sessions::Sessions;
use crate::widget::Character as Other;

/// The windows' title: the product's name.
pub const TITLE: &str = "Hydra";

/// How long a listing of the picture folders is good for: the doll and the
/// bars' settings ask each frame.
const PICTURES_KEPT: Duration = Duration::from_secs(2);

/// One character's play window, open or not.
struct Character {
    seat: Arc<Seat>,
    play: Play,
    open: bool,
}

struct App {
    sessions: Sessions,
    runtime: tokio::runtime::Handle,
    hub: Hub,
    /// Each seated character's play window, by session.
    characters: BTreeMap<u32, Character>,
    /// Where layouts are kept.
    layouts: PathBuf,
    /// The data folder, where the pictures are.
    data: PathBuf,
    /// The presets every play window adds from.
    presets: Library,
    /// The picture folders as last listed, and when.
    pictures: Option<(Instant, Pictures)>,
}

impl App {
    /// A play window for each seat new since the last frame, open; none for
    /// a seat gone.
    fn seat(&mut self, seats: &[Arc<Seat>]) {
        self.characters
            .retain(|id, _| seats.iter().any(|seat| seat.id == *id));
        for seat in seats {
            let layouts = self.layouts.clone();
            self.characters.entry(seat.id).or_insert_with(|| Character {
                play: Play::new(seat.id, &seat.name, seat.instance.clone(), Some(layouts)),
                seat: Arc::clone(seat),
                open: true,
            });
        }
    }

    fn act(&mut self, context: &egui::Context, action: HubAction) {
        match action {
            HubAction::Show(id) => {
                if let Some(character) = self.characters.get_mut(&id) {
                    character.open = true;
                    context.send_viewport_cmd_to(
                        character.seat.viewport(),
                        egui::ViewportCommand::Focus,
                    );
                }
            }
            HubAction::Ask(request) => self.sessions.ask(request, &self.runtime),
        }
    }

    /// The picture folders, listed again no oftener than [`PICTURES_KEPT`].
    fn pictures(&mut self) -> Pictures {
        let now = Instant::now();
        if let Some((at, found)) = &self.pictures
            && now.duration_since(*at) < PICTURES_KEPT
        {
            return found.clone();
        }
        let found = Pictures::listed(&self.data);
        self.pictures = Some((now, found.clone()));
        found
    }

    /// What a play window asked for, done.
    fn asked(&mut self, seat: &Seat, asked: Asked) {
        match asked {
            Asked::Send(line) | Asked::Quietly(line) => seat.send(&line),
            Asked::SavePreset(preset) => self.presets.keep(preset),
            Asked::ForgetPreset(name) => self.presets.forget(&name),
        }
    }

    /// The hub's window was asked to close: with a character playing it
    /// asks first, as Shut down does, and stays open.
    fn close_asked(&mut self, seats: &[Arc<Seat>]) -> bool {
        let playing = seats.iter().any(|seat| seat.lifecycle() != State::Closed);
        if playing && !self.sessions.closing() {
            self.hub.confirm_shutdown();
            return false;
        }
        true
    }

    /// Each open play window, drawn in its own native window.
    fn play_windows(&mut self, context: &egui::Context) {
        let pictures = self.pictures();
        let everyone: Vec<Other> = self
            .characters
            .values()
            .map(|character| Other {
                name: character.seat.name.clone(),
                snapshot: character.seat.snapshot(),
            })
            .collect();
        let mut asks = Vec::new();
        for character in self.characters.values_mut().filter(|c| c.open) {
            let seat = Arc::clone(&character.seat);
            let play = &mut character.play;
            let others: Vec<Other> = everyone
                .iter()
                .filter(|other| other.name != seat.name)
                .cloned()
                .collect();
            let presets = &self.presets;
            let builder = egui::ViewportBuilder::default()
                .with_title(format!("{} — {TITLE}", seat.name))
                .with_inner_size([980.0, 680.0]);
            let (closed, asked) =
                context.show_viewport_immediate(seat.viewport(), builder, |ui, _| {
                    let snapshot = seat.snapshot();
                    let story = seat.story();
                    let view = PlayView {
                        name: &seat.name,
                        lifecycle: seat.lifecycle(),
                        snapshot: snapshot.as_deref(),
                        story: &story,
                        others: &others,
                        presets,
                        pictures: &pictures,
                    };
                    let asked = egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ui, |ui| play.show(ui, &view))
                        .inner;
                    drop(story);
                    // Counted down between events: a clock widget's seconds.
                    if snapshot
                        .as_ref()
                        .is_some_and(|snapshot| snapshot.state.in_roundtime() == Some(true))
                    {
                        ui.ctx().request_repaint_after(Duration::from_millis(200));
                    }
                    let closed = ui.ctx().input(|input| input.viewport().close_requested());
                    (closed, asked)
                });
            // Closing a play window leaves its character running.
            if closed {
                character.open = false;
            }
            if let Some(asked) = asked {
                asks.push((seat, asked));
            }
        }
        for (seat, asked) in asks {
            self.asked(&seat, asked);
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let context = ui.ctx().clone();
        let glance = self.sessions.glance(Instant::now());
        self.seat(&glance.seats);
        if self.sessions.closing() {
            context.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if context.input(|input| input.viewport().close_requested())
            && !self.close_asked(&glance.seats)
        {
            context.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        if glance.said.is_some() {
            // A frame when the answer is due to go.
            context.request_repaint_after(Duration::from_secs(1));
        }
        let view = HubView {
            seats: &glance.seats,
            offered: &glance.offered,
            roster: &glance.roster,
            listing: glance.listing.as_ref(),
            said: glance.said.as_deref(),
        };
        let asked = egui::CentralPanel::default()
            .show(ui, |ui| self.hub.show(ui, &view))
            .inner;
        if let Some(action) = asked {
            self.act(&context, action);
        }
        self.play_windows(&context);
    }
}

/// Open the hub over `sessions` and run until the player closes it, or the
/// binary closes it once the run is over ([`Sessions::close`]). Each seated
/// character's play window opens as it is seated. The hub's requests run on
/// `runtime`; layouts, presets and pictures are kept in `data`, the data
/// folder. Blocks the calling thread, which must be the main one.
///
/// # Errors
///
/// The window could not be opened: no display, or no graphics adapter.
pub fn run(sessions: Sessions, runtime: tokio::runtime::Handle, data: &Path) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_inner_size([660.0, 520.0]),
        ..Default::default()
    };
    let layouts = data.join("layouts");
    let data = data.to_path_buf();
    eframe::run_native(
        TITLE,
        options,
        Box::new(move |creation| {
            sessions.wake().opened(&creation.egui_ctx);
            crate::theme::wear(&creation.egui_ctx);
            #[cfg(feature = "doll-infinite")]
            crate::widget::infinite::open(creation, &data);
            Ok(Box::new(App {
                sessions,
                runtime,
                hub: Hub::default(),
                characters: BTreeMap::new(),
                presets: Library::load(Some(layouts.clone())),
                layouts,
                data,
                pictures: None,
            }))
        }),
    )
}
