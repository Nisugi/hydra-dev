//! The characters' log windows (`plan/25` step 8): opened from a play
//! window's *Log* or a hub card's, each its own native window, their reads
//! run on the runtime's blocking tasks, never on this thread -- each after
//! the writer has put what it buffered on disk, so a read is never short.
//!
//! Blueprint: Cena's `cena-gui/src/app/logs.rs`.

use std::sync::Arc;

use hydra_session::player_log::writer;

use super::{App, TITLE};
use crate::logs::Logs;
use crate::seat::Seat;

impl App {
    /// Open `seat`'s log window, making it the first time.
    pub(super) fn open_log(&mut self, seat: &Seat) {
        self.logs
            .entry(seat.id)
            .or_insert_with(|| Logs::new(&seat.name))
            .open = true;
    }

    /// Draw each open log window, and run what each asked to read. A window
    /// whose character left the table goes with it.
    pub(super) fn log_windows(&mut self, context: &egui::Context, seats: &[Arc<Seat>]) {
        self.logs
            .retain(|session, _| seats.iter().any(|seat| seat.id == *session));
        for seat in seats {
            let Some(logs) = self.logs.get_mut(&seat.id).filter(|logs| logs.open) else {
                continue;
            };
            let viewport = egui::ViewportId::from_hash_of(("log", seat.id));
            let builder = egui::ViewportBuilder::default()
                .with_title(format!("Log — {} — {TITLE}", seat.name))
                .with_inner_size([1000.0, 640.0]);
            let closed = context.show_viewport_immediate(viewport, builder, |ui, _| {
                egui::CentralPanel::default().show(ui, |ui| logs.show(ui));
                ui.ctx().input(|input| input.viewport().close_requested())
            });
            if closed {
                logs.open = false;
            }
            // Taken after every pass has drawn: what any pass asked is kept
            // on the window until here.
            for ask in logs.take_asks() {
                let (inbox, character) = (logs.inbox(), logs.character.clone());
                let (context, log) = (context.clone(), seat.log().cloned());
                self.runtime.spawn(async move {
                    if let Some(log) = log {
                        log.flush().await;
                    }
                    let read = tokio::task::spawn_blocking(move || {
                        crate::logs::run(&writer::root(), &character, ask)
                    });
                    if let Ok(reply) = read.await {
                        crate::logs::lock(&inbox).push(reply);
                    }
                    context.request_repaint_of(viewport);
                });
            }
        }
    }
}
