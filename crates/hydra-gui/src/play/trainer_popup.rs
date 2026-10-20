//! The Skill trainer as a window of its own over the play window: opened
//! when `goals` is typed, so the trainer is where the skill manager was
//! asked for; closed when the goals are applied, or by its Close. The
//! Skill trainer widget in a layout draws the same, and stays.

use egui::{Id, Order, Rect};

use super::{Asked, Play};
use crate::trainer::{Ask, Status, TrainerView};
use crate::widget::Clicked;

/// The trainer's window: whether it shows, and where the trainer was last
/// frame, so an edge is seen.
#[derive(Debug, Default)]
pub(super) struct TrainerPopup {
    /// Whether it shows.
    pub(super) open: bool,
    /// The trainer's status last frame.
    was: Status,
}

impl Play {
    /// The trainer's window, over the play `area`, as `view` is this frame:
    /// opened as `goals` is typed (the trainer starts loading), closed as
    /// the goals are applied.
    pub(super) fn trainer_popup(
        &mut self,
        context: &egui::Context,
        area: Rect,
        view: Option<&TrainerView>,
    ) {
        let Some(view) = view else {
            return;
        };
        let was = std::mem::replace(&mut self.trainer_popup.was, view.status.clone());
        if view.status == Status::Loading && was != Status::Loading {
            self.trainer_popup.open = true;
        }
        if was == Status::Applying && view.saved && matches!(view.status, Status::Said(_)) {
            self.trainer_popup.open = false;
        }
        if !self.trainer_popup.open {
            return;
        }
        let mut open = true;
        let mut clicked = None;
        let names = self.profiles.names();
        egui::Window::new("Skill trainer")
            .id(Id::new(("play-trainer-popup", self.session)))
            .open(&mut open)
            .order(Order::Foreground)
            .collapsible(false)
            .default_size([460.0, 420.0])
            .default_pos(area.center() - egui::vec2(230.0, 210.0))
            .show(context, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        clicked =
                            crate::widget::trainer::trainer(ui, Some(view), Some(&names), true);
                    });
            });
        match clicked {
            Some(Clicked::Close) => open = false,
            Some(Clicked::Trainer(Ask::Profile(profiled))) => {
                self.out = self.profiled(profiled).map(Asked::Trainer);
            }
            Some(Clicked::Trainer(ask)) => self.out = Some(Asked::Trainer(ask)),
            _ => {}
        }
        self.trainer_popup.open = open;
    }
}
