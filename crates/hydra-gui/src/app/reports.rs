//! The Reports window, one for the process: opened from the Menu, or from
//! a play window at its character; its reads run on the runtime's blocking
//! tasks, never on this thread.

use hydra_ledger::Who;

use super::{App, TITLE};

/// The Reports window's placement key.
const REPORTS: &str = "reports";

impl App {
    /// Open the Reports window, at the character `seat` plays when one is
    /// given.
    pub(super) fn open_reports(&mut self, seat: Option<&crate::seat::Seat>) {
        let who = seat.and_then(|seat| {
            let instance = hydra_net::instance(&seat.game)?;
            Some(Who::new(instance, seat.name.clone()))
        });
        self.reports.open_for(who);
    }

    /// Draw the Reports window when open, and run what it asked to read.
    /// A hunt closed on any seat runs the report shown again.
    pub(super) fn reports_window(
        &mut self,
        context: &egui::Context,
        seats: &[std::sync::Arc<crate::seat::Seat>],
    ) {
        if !self.reports.open {
            return;
        }
        self.reports
            .hunts_closed(seats.iter().map(|seat| seat.hunts_closed()).sum());
        let reports = &mut self.reports;
        let viewport = egui::ViewportId::from_hash_of(REPORTS);
        let closed = self.placements.show(
            context,
            REPORTS,
            viewport,
            ([1100.0, 720.0], format!("Reports — {TITLE}")),
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| reports.show(ui));
            },
        );
        if closed {
            self.reports.open = false;
        }
        for ask in self.reports.take_asks() {
            let inbox = self.reports.inbox();
            let (context, data) = (context.clone(), self.data.clone());
            self.runtime.spawn(async move {
                let read = tokio::task::spawn_blocking(move || {
                    hydra_mem::part(hydra_mem::Part::WindowThreads, || {
                        crate::reports::run(&data, ask)
                    })
                });
                if let Ok(reply) = read.await {
                    crate::logs::lock(&inbox).push(reply);
                }
                context.request_repaint_of(viewport);
            });
        }
    }
}
