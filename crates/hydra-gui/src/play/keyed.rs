//! What the keys' actions do in a play window: the command input's, and
//! the window in use's.

use super::{Play, draw};
use crate::layout::Zone;

impl Play {
    /// The window in use, by its placed id: the widget last clicked in,
    /// while it is here; the story until one is.
    pub(crate) fn in_use(&self) -> Option<u32> {
        let placed = self.layout.as_ref()?.placed();
        self.in_use
            .filter(|id| placed.iter().any(|placed| placed.id == *id))
            .or_else(|| {
                placed
                    .iter()
                    .find(|placed| placed.widget.is_story())
                    .map(|placed| placed.id)
            })
    }

    /// Whether the command input has the keyboard, or nothing does, with
    /// nothing open that a key would close or move in first: the object's
    /// menu once it shows, a widget's, a drop-down or a menu of the bar.
    /// The Add-a-widget list stays open beside the play, and holds the keys
    /// only while its search has the keyboard. What an action on the input
    /// waits for ([`Action::on_input`](crate::keys::Action::on_input)).
    pub(crate) fn typing(&self, context: &egui::Context) -> bool {
        let focused = context.memory(egui::Memory::focused);
        focused.is_none_or(|id| id == self.input_id())
            && self.asking.as_ref().is_none_or(|asking| !asking.shown)
            && self.menu.is_none()
            && !egui::Popup::is_any_open(context)
    }

    /// Whether a menu is open that a controller moves in: the object's
    /// menu showing, a widget's, a drop-down or a menu of the bar.
    pub(crate) fn menu_open(&self, context: &egui::Context) -> bool {
        self.object_menu_shown() || self.menu.is_some() || egui::Popup::is_any_open(context)
    }

    /// Scroll the window in use as `scroll` asks.
    pub(crate) fn scroll_in_use(&self, context: &egui::Context, scroll: crate::widget::Scroll) {
        if let Some(placed) = self.in_use() {
            crate::widget::ask_scroll(context, draw::widget_id(self.session, placed), scroll);
        }
    }

    /// Do `action`, one of those on the command input or sending from it,
    /// or on the window in use; the line to send, if it sends one.
    pub(crate) fn act(
        &mut self,
        context: &egui::Context,
        action: crate::keys::Action,
    ) -> Option<String> {
        use crate::keys::Action;
        use crate::widget::Scroll;
        let scroll = |scroll| {
            if let Some(placed) = self.in_use() {
                crate::widget::ask_scroll(context, draw::widget_id(self.session, placed), scroll);
            }
            None
        };
        let typed = |back: usize| self.history.ago(back);
        match action {
            Action::SendOrRepeat if self.input.trim().is_empty() => typed(1),
            Action::SendOrRepeat => self.enter(),
            Action::RepeatLast => typed(1),
            Action::RepeatSecondLast => typed(2),
            Action::HistoryBack => {
                self.history.walk(true, &mut self.input);
                self.walked = true;
                None
            }
            Action::HistoryForward => {
                self.history.walk(false, &mut self.input);
                self.walked = true;
                None
            }
            Action::ClearInput => {
                self.input.clear();
                self.history.reset();
                None
            }
            Action::ScrollPageUp => scroll(Scroll::PageUp),
            Action::ScrollPageDown => scroll(Scroll::PageDown),
            Action::ScrollLineUp => scroll(Scroll::LineUp),
            Action::ScrollLineDown => scroll(Scroll::LineDown),
            Action::ScrollTop => scroll(Scroll::Top),
            Action::ScrollBottom => scroll(Scroll::Bottom),
            Action::NextWindow => self.next_window(true),
            Action::PreviousWindow => self.next_window(false),
            Action::NextTab => self.turn_tab(true),
            Action::PreviousTab => self.turn_tab(false),
            Action::NextUnreadTab => self.unread_tab(),
            Action::Find => {
                self.open_find();
                None
            }
            Action::FindNext => {
                self.step_find(context, true);
                None
            }
            Action::FindPrevious => {
                self.step_find(context, false);
                None
            }
            Action::TargetNext | Action::TargetPrevious => {
                // Tab keeps the keyboard on the input: with nothing holding
                // it, egui gives it to the next widget.
                context.memory_mut(|memory| memory.request_focus(self.input_id()));
                // Tab finishes what is typed first (`complete.rs`); with
                // nothing to finish, it targets.
                if action == Action::TargetNext
                    && self.completing.tab(&mut self.input, &self.history)
                {
                    self.walked = true;
                    return None;
                }
                let (ids, current) = &self.targets;
                target(ids, *current, action == Action::TargetNext)
            }
            Action::TargetClear => Some("target clear".to_owned()),
            Action::DrawerTop => self.drawer(Zone::Top),
            Action::DrawerBottom => self.drawer(Zone::Bottom),
            Action::DrawerLeft => self.drawer(Zone::Left),
            Action::DrawerRight => self.drawer(Zone::Right),
            Action::Lock => {
                let layout = self.layout.as_mut()?;
                layout.locked = !layout.locked;
                self.arranging &= !layout.locked;
                self.save();
                None
            }
            Action::Arrange => {
                let locked = self.layout.as_ref().is_some_and(|layout| layout.locked);
                self.arranging = !self.arranging && !locked;
                None
            }
            Action::Set(_) | Action::Character(_) => None,
        }
    }

    /// The window after the one in use made the one in use, or the one
    /// before (`forward` or not), round the windows showing.
    fn next_window(&mut self, forward: bool) -> Option<String> {
        let showing = self.layout.as_ref()?.showing();
        if showing.is_empty() {
            return None;
        }
        let at = self
            .in_use()
            .and_then(|id| showing.iter().position(|shown| *shown == id))
            .unwrap_or(0);
        let count = showing.len();
        let next = if forward {
            (at + 1) % count
        } else {
            (at + count - 1) % count
        };
        self.in_use = showing.get(next).copied();
        None
    }

    /// The next tab of the window in use's stack shown, or the one before;
    /// it is the window in use now.
    fn turn_tab(&mut self, forward: bool) -> Option<String> {
        let in_use = self.in_use()?;
        let shown = self.layout.as_mut()?.turn_tab(in_use, forward)?;
        self.in_use = Some(shown);
        self.save();
        None
    }

    /// The first tab with lines unread shown, and in use.
    fn unread_tab(&mut self) -> Option<String> {
        let tab = *self.unread_tabs.first()?;
        if self.layout.as_mut()?.show_tab(tab) {
            self.in_use = Some(tab);
            self.save();
        }
        None
    }

    /// The drawer at `zone` opened, or shut.
    fn drawer(&mut self, zone: Zone) -> Option<String> {
        let drawer = self.layout.as_mut()?.drawers.get_mut(zone)?;
        drawer.open = !drawer.open;
        self.save();
        None
    }
}

/// The line that targets the creature after `current` in `ids`, the
/// game's list of ones to attack, or before it (`forward` or not), round
/// from the last to the first: the first, or the last, when none of them is
/// targeted. None while the game lists nothing.
pub(super) fn target(ids: &[i64], current: Option<i64>, forward: bool) -> Option<String> {
    let last = ids.len().checked_sub(1)?;
    let at = current.and_then(|current| ids.iter().position(|id| *id == current));
    let next = match (at, forward) {
        (Some(at), true) if at < last => at + 1,
        (_, true) => 0,
        (Some(at), false) if at > 0 => at - 1,
        (_, false) => last,
    };
    Some(format!("target #{}", ids[next]))
}

#[cfg(test)]
mod tests {
    /// The next creature after the one targeted, round; the one before;
    /// the first or the last with none targeted; nothing with none listed.
    #[test]
    fn targets_go_round_the_games_list() {
        let ids = [11, 22, 33];
        let target = |current, forward| super::target(&ids, current, forward);
        assert_eq!(target(Some(11), true).as_deref(), Some("target #22"));
        assert_eq!(
            target(Some(33), true).as_deref(),
            Some("target #11"),
            "round"
        );
        assert_eq!(target(Some(22), false).as_deref(), Some("target #11"));
        assert_eq!(
            target(Some(11), false).as_deref(),
            Some("target #33"),
            "round back"
        );
        assert_eq!(target(None, true).as_deref(), Some("target #11"));
        assert_eq!(
            target(Some(99), false).as_deref(),
            Some("target #33"),
            "gone: the last"
        );
        assert_eq!(super::target(&[], Some(11), true), None);
        assert_eq!(
            super::target(&[-5], None, true).as_deref(),
            Some("target #-5"),
            "a player's id is negative"
        );
    }
}
