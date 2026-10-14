//! The characters' log windows: opened from a play
//! window's *Log* or a hub card's, each its own native window, their reads
//! run on the runtime's blocking tasks, never on this thread -- each after
//! the writer has put what it buffered on disk, so a read is never short.

use std::sync::Arc;

use hydra_session::player_log::writer;

use super::{App, TITLE};
use crate::PlayWindow as _;
use crate::logs::Logs;
use crate::seat::Seat;

impl App {
    /// Open `seat`'s log window, making it the first time.
    pub(super) fn open_log(&mut self, seat: &Seat) {
        self.logs
            .entry(seat.id)
            .or_insert_with(|| {
                let mut logs = Logs::new(&format!("{}:{}", seat.game, seat.name));
                logs.place = crate::placement::seat_key("log", seat);
                logs
            })
            .reopen();
    }

    /// Draw each open log window, and run what each asked to read. A window
    /// whose character left the table goes with it.
    pub(super) fn log_windows(&mut self, context: &egui::Context, seats: &[Arc<Seat>]) {
        let placements = &mut self.placements;
        self.logs.retain(|session, logs| {
            let stays = seats.iter().any(|seat| seat.id == *session);
            // Closed with its character, so it opens where it was left.
            if !stays && !logs.place.is_empty() {
                placements.closed(&logs.place);
            }
            stays
        });
        let mut clicked = Vec::new();
        for seat in seats {
            let Some(logs) = self.logs.get_mut(&seat.id).filter(|logs| logs.open) else {
                continue;
            };
            logs.dropped = seat.log().map_or(0, hydra_session::PlayerLog::dropped);
            let viewport = egui::ViewportId::from_hash_of(("log", seat.id));
            let place = logs.place.clone();
            let closed = self.placements.show(
                context,
                &place,
                viewport,
                ([1000.0, 640.0], format!("Log — {} — {TITLE}", seat.name)),
                |ui| {
                    egui::CentralPanel::default().show(ui, |ui| logs.show(ui));
                },
            );
            if closed {
                logs.close();
            }
            clicked.extend(
                logs.take_clicks()
                    .into_iter()
                    .map(|link| (Arc::clone(seat), link)),
            );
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
                        hydra_mem::part(hydra_mem::Part::WindowThreads, || {
                            crate::logs::run(&writer::root(), &character, ask)
                        })
                    });
                    if let Ok(reply) = read.await {
                        crate::logs::lock(&inbox).push(reply);
                    }
                    context.request_repaint_of(viewport);
                });
            }
        }
        for (seat, link) in clicked {
            self.log_clicked(context, &seat, link);
        }
    }

    /// A link clicked in `seat`'s log, done by its play window as a click
    /// in its story is: a command sent, a page opened, an object's menu
    /// asked for and shown there, in the middle of the window, opened if it
    /// was closed.
    fn log_clicked(&mut self, context: &egui::Context, seat: &Seat, link: hydra_ui::RunLink) {
        let Some(character) = self.characters.get_mut(&seat.id) else {
            return;
        };
        character.open = true;
        let at = context.input_for(seat.viewport(), |input| input.content_rect().center());
        let snapshot = seat.snapshot();
        let story = seat.story();
        character
            .play
            .log_clicked(context, (link, at), (snapshot.as_deref(), &story));
    }
}
