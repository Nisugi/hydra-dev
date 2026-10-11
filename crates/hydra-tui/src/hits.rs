//! What a click finds: each frame drawn says where its links, buttons and
//! tabs are, and a click is looked up among them, the last drawn on top.

use hydra_ui::RunLink;
use ratatui::layout::Rect;

/// What a click on a place does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// One of the game's links, in a character's text.
    Link {
        /// Whose text.
        seat: u32,
        /// The link.
        link: RunLink,
    },
    /// A character: its screen shown.
    Seat(u32),
    /// The hub shown.
    Hub,
    /// A button of the screen's own, by what it does.
    Button(String),
    /// A window of the screen's layout, by its place: the focus given it.
    Window(usize),
}

/// The places a click can find in the frame last drawn.
#[derive(Debug, Default)]
pub struct Hits(Vec<(Rect, Target)>);

impl Hits {
    /// Nothing to find: a frame is about to be drawn.
    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// A click in `rect` finds `target`.
    pub fn add(&mut self, rect: Rect, target: Target) {
        self.0.push((rect, target));
    }

    /// What a click at `col`, `row` finds: the place drawn last there.
    #[must_use]
    pub fn at(&self, col: u16, row: u16) -> Option<&Target> {
        self.0
            .iter()
            .rev()
            .find(|(rect, _)| {
                col >= rect.x
                    && col < rect.x.saturating_add(rect.width)
                    && row >= rect.y
                    && row < rect.y.saturating_add(rect.height)
            })
            .map(|(_, target)| target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The place drawn last is the one found.
    #[test]
    fn the_last_drawn_is_found() {
        let mut hits = Hits::default();
        hits.add(Rect::new(0, 0, 10, 10), Target::Hub);
        hits.add(Rect::new(2, 2, 2, 1), Target::Seat(3));
        assert_eq!(hits.at(2, 2), Some(&Target::Seat(3)));
        assert_eq!(hits.at(5, 5), Some(&Target::Hub));
        assert_eq!(hits.at(10, 0), None);
        hits.clear();
        assert_eq!(hits.at(5, 5), None);
    }
}
