//! The cards' editor's window (`crate::card`).

use std::sync::Arc;

use super::{App, TITLE};
use crate::seat::Seat;

/// The editor's key among the windows' places.
const CARDS: &str = "cards";

impl App {
    /// The cards' editor, in a window of its own, while it is open, its
    /// card drawn for one of `seats`.
    pub(super) fn card_window(&mut self, context: &egui::Context, seats: &[Arc<Seat>]) {
        if !self.cards.editor.open {
            return;
        }
        let cards = &mut self.cards;
        let closed = self.placements.show(
            context,
            CARDS,
            egui::ViewportId::from_hash_of(CARDS),
            ([900.0, 600.0], format!("Cards — {TITLE}")),
            |ui| cards.edit(ui, seats),
        );
        if closed {
            self.cards.editor.open = false;
        }
    }
}
