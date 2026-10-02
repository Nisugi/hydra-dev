//! Where each line of a pane starts, which keeps the top pane on its lines
//! as old ones are dropped. Moved out of `split.rs` at its cap.

/// Where each line of a pane starts, from the top of its content: what
/// keeps the top pane on its lines as old ones are dropped.
#[derive(Debug, Default)]
pub(crate) struct Tops {
    /// The content's top on screen, when the pane began.
    origin: f32,
    /// Where each line kept starts, in order.
    pub(super) ys: Vec<f32>,
}

impl Tops {
    /// Marks from the top of `ui`'s content.
    pub(super) fn at(ui: &egui::Ui) -> Self {
        Self {
            origin: ui.cursor().top(),
            ys: Vec::new(),
        }
    }

    /// The next line kept starts here, drawn or not.
    pub(crate) fn mark(&mut self, ui: &egui::Ui) {
        self.ys.push(ui.cursor().top() - self.origin);
    }
}
