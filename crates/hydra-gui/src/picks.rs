//! Rows picked in an editor's list, to take several away at once. A click
//! picks the one row and opens it in the form; Ctrl and a click adds a row
//! or drops it; Shift and a click picks every row from the one last clicked
//! to it. The form stays on the row opened. *Remove* at the top of the list
//! takes the picked rows away, asked first when there are more than one,
//! and Delete does the same while no field is being typed in.

/// The rows picked, by key, in the order picked.
#[derive(Debug)]
pub(crate) struct Picks<K> {
    picked: Vec<K>,
    /// The row last clicked: where a Shift click's run starts.
    anchor: Option<K>,
    /// Several are to be taken away, and *Remove* has been asked to be sure.
    asking: bool,
}

impl<K> Default for Picks<K> {
    fn default() -> Self {
        Self {
            picked: Vec::new(),
            anchor: None,
            asking: false,
        }
    }
}

impl<K: Clone + PartialEq> Picks<K> {
    /// `key`, one of `order` as the list shows them, clicked: whether the
    /// click was a plain one, for the form to open the row.
    pub(crate) fn click(&mut self, ui: &egui::Ui, key: &K, order: &[K]) -> bool {
        let modifiers = ui.input(|input| input.modifiers);
        self.asking = false;
        if modifiers.shift {
            let from = self
                .anchor
                .as_ref()
                .and_then(|anchor| order.iter().position(|k| k == anchor));
            let to = order.iter().position(|k| k == key);
            if let (Some(from), Some(to)) = (from, to) {
                let (low, high) = (from.min(to), from.max(to));
                self.picked = order[low..=high].to_vec();
                return false;
            }
        }
        if modifiers.command {
            if let Some(at) = self.picked.iter().position(|k| k == key) {
                self.picked.remove(at);
            } else {
                self.picked.push(key.clone());
            }
            self.anchor = Some(key.clone());
            return false;
        }
        self.only(key);
        true
    }

    /// `key` alone picked: the row the form opened.
    pub(crate) fn only(&mut self, key: &K) {
        self.picked = vec![key.clone()];
        self.anchor = Some(key.clone());
        self.asking = false;
    }

    /// Nothing picked.
    pub(crate) fn clear(&mut self) {
        self.picked.clear();
        self.anchor = None;
        self.asking = false;
    }

    /// Whether `key` is picked.
    pub(crate) fn has(&self, key: &K) -> bool {
        self.picked.contains(key)
    }

    /// The picked rows that are still in the list `order`, the rest
    /// forgotten: a row taken away elsewhere is no longer picked.
    pub(crate) fn keep(&mut self, order: &[K]) {
        self.picked.retain(|key| order.contains(key));
        if self
            .anchor
            .as_ref()
            .is_some_and(|anchor| !order.contains(anchor))
        {
            self.anchor = None;
        }
    }

    /// *Remove* with the count picked, then, for several, the question
    /// whether to: the rows to take away now, `noun` naming them
    /// ("aliases"). Delete in the list asks the same.
    pub(crate) fn remove_bar(&mut self, ui: &mut egui::Ui, noun: &str) -> Vec<K> {
        let count = self.picked.len();
        let typing = ui.memory(|memory| memory.focused().is_some());
        let pressed = !typing && ui.input(|input| input.key_pressed(egui::Key::Delete));
        let mut go = false;
        ui.horizontal(|ui| {
            if self.asking && count > 1 {
                ui.label(format!("Remove {count} {noun}?"));
                go = ui.button("Yes").clicked();
                if ui.button("No").clicked() {
                    self.asking = false;
                }
                return;
            }
            let clicked = ui
                .add_enabled(count > 0, egui::Button::new(format!("Remove ({count})")))
                .on_hover_text("Take the picked rows away: Ctrl and a click picks another, Shift and a click a run")
                .clicked();
            if (clicked || pressed) && count > 0 {
                if count > 1 {
                    self.asking = true;
                } else {
                    go = true;
                }
            }
        });
        if !go {
            return Vec::new();
        }
        self.asking = false;
        self.anchor = None;
        std::mem::take(&mut self.picked)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keep_forgets_rows_no_longer_listed() {
        let mut picks = Picks::default();
        picks.only(&"a");
        picks.picked.push("b");
        picks.keep(&["b", "c"]);
        assert!(!picks.has(&"a"));
        assert!(picks.has(&"b"));
        assert_eq!(picks.anchor, None);
    }
}
