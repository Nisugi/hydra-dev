//! The characters' log windows: opened from a play
//! window's *Log* or a hub card's, each its own native window, their reads
//! run on the runtime's blocking tasks, never on this thread -- each after
//! the writer has put what it buffered on disk, so a read is never short. A
//! line written before a stream rule that takes it was made is read back in
//! the rule's stream.

use std::sync::Arc;

use hydra_session::player_log::writer;

use super::{App, TITLE};
use crate::PlayWindow as _;
use crate::logs::Logs;
use crate::seat::Seat;

impl App {
    /// Open `seat`'s log window, making it the first time.
    pub(super) fn open_log(&mut self, seat: &Seat) {
        let view = self.log_view.view();
        self.logs
            .entry(seat.id)
            .or_insert_with(|| {
                let mut logs = Logs::new(&format!("{}:{}", seat.game, seat.name), view.clone());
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
        let mut brought = Vec::new();
        // The streams of the player's own, which a line can be sent to.
        let own = self.sessions.stream_rules().current().streams();
        for seat in seats {
            let Some(logs) = self.logs.get_mut(&seat.id).filter(|logs| logs.open) else {
                continue;
            };
            logs.dropped = seat.log().map_or(0, hydra_session::PlayerLog::dropped);
            if logs.own_streams != own {
                logs.own_streams.clone_from(&own);
            }
            // Painted by the character's highlights as they are now: built
            // again only when the file changed.
            let highlights = self.sessions.highlights();
            if logs.highlights_generation() != Some(highlights.generation()) {
                logs.highlight_with(highlights.for_character(&logs.character));
            }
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
            // What it shows, kept for the next window to open on.
            if let Some(view) = logs.take_changed_view() {
                self.log_view.keep(&view);
            }
            clicked.extend(
                logs.take_clicks()
                    .into_iter()
                    .map(|link| (Arc::clone(seat), link)),
            );
            brought.extend(logs.take_brought());
            // Taken after every pass has drawn: what any pass asked is kept
            // on the window until here.
            for ask in logs.take_asks() {
                let (inbox, character) = (logs.inbox(), logs.character.clone());
                let (context, log) = (context.clone(), seat.log().cloned());
                // A past line read back as the stream rules sort it now.
                let rules = self.sessions.stream_rules().current();
                self.runtime.spawn(async move {
                    if let Some(log) = log {
                        log.flush().await;
                    }
                    let read = tokio::task::spawn_blocking(move || {
                        hydra_mem::part(hydra_mem::Part::WindowThreads, || {
                            crate::logs::run(&writer::root(), (&character, &rules), ask)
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
        // A rule made from a line, to the Streams page.
        for rule in brought {
            self.bring_rule(rule);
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
