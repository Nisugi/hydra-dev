//! The tracked effects that are missing: each effect the player tracks that
//! is not up, found from the tracked list and shown here.

use ratatui::{buffer::Buffer, layout::Rect};

/// The tracked effects that are missing, the count of them in the title.
pub struct MissingSpells {
    widget: super::list_widget::ListWidget,
    base_title: String,
    /// Cache of the rendered list for change detection ("num:name" joined).
    cache: String,
}

impl MissingSpells {
    /// A list titled `title`, empty.
    #[must_use]
    pub fn new(title: &str) -> Self {
        Self {
            widget: super::list_widget::ListWidget::new(title),
            base_title: title.to_string(),
            cache: String::new(),
        }
    }

    /// Rebuild from the computed missing list. Returns true when the
    /// display changed.
    pub fn update_from_state(
        &mut self,
        missing: &[crate::vellum::data::MissingSpell],
        watched_count: usize,
    ) -> bool {
        let new_cache: String = missing
            .iter()
            .map(|spell| format!("{:?}:{}", spell.number, spell.name))
            .collect::<Vec<_>>()
            .join(",")
            + &format!("|{watched_count}");
        if self.cache == new_cache {
            return false;
        }
        self.cache = new_cache;
        self.widget.clear();

        if watched_count == 0 {
            self.widget.add_simple_line(
                "No effects tracked".to_string(),
                Some("#666666".to_string()),
                None,
            );
        } else if missing.is_empty() {
            self.widget.add_simple_line(
                "All spells up".to_string(),
                Some("#5f875f".to_string()),
                None,
            );
        } else {
            for spell in missing {
                let shown = match spell.number {
                    Some(number) => format!("{number} {}", spell.name),
                    None => spell.name.clone(),
                };
                self.widget
                    .add_simple_line(shown, Some("#d78700".to_string()), None);
            }
        }
        // Title carries the count so a glance tells the story even scrolled.
        let title = if missing.is_empty() {
            self.base_title.clone()
        } else {
            format!("{} ({})", self.base_title, missing.len())
        };
        self.widget.set_title(title);
        true
    }

    /// It drawn into `area`.
    pub fn render(&mut self, area: Rect, buf: &mut Buffer) {
        self.widget.render(area, buf);
    }
}
