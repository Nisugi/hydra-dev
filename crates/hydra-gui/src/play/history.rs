//! What was sent from a play window, kept per character so a restart does
//! not lose it, in a file beside the character's layout
//! (`hydra_board::history`, which reads and writes it); the walking is
//! `hydra_ui::History`'s. It is written off the window's thread
//! ([`crate::store::Later`]), so sending a line never waits on the disk.

pub(super) use hydra_board::history::load;

use super::Play;

impl Play {
    /// Keep only lines of `min` characters or more in the history, from now.
    pub(crate) fn history_min(&mut self, min: usize) {
        self.history.set_min_length(min);
    }

    /// What is typed, sent: taken from the input, kept in the history
    /// unless it is the newest line again, and the history written to its
    /// file. Nothing for an empty line.
    pub(super) fn enter(&mut self) -> Option<String> {
        let kept = self.history.lines().len();
        let newest = self.history.lines().last().cloned();
        let line = self.history.enter(&mut self.input)?;
        let changed =
            self.history.lines().len() != kept || self.history.lines().last() != newest.as_ref();
        if changed && let Some(dir) = &self.layouts {
            hydra_board::history::save(
                &mut self.history_saves,
                dir,
                (self.instance.as_deref(), &self.name),
                &self.history,
            );
        }
        Some(line)
    }
}
