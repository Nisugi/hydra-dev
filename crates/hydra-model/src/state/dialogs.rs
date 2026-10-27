//! The game's own dialogs that nothing else in the model reads: what they
//! hold, kept so a viewer can draw them.
//!
//! The parser already types every dialog frame, and the model reads a few
//! by name: the vitals, experience, stance,
//! encumbrance, the injuries and the effects, each into its own place. The
//! rest reach the catch-all in [`GameState::apply`](super::GameState::apply):
//! the Betrayer panel's blood points and items, the combat
//! panel's buttons, and any panel an event adds. Here each is kept by its
//! id, its title, and its parts in the order they came, as the wire said
//! them: a label's text, a bar's percent and words, and any other widget as
//! its attributes (`cmdButton`, `link`, `dropDownBox`, `image`, ...).
//!
//! **Only dialogs no one else claims**: a reader claims exact ids only, and
//! anything else falls through to a generic renderer. A claimed dialog has a
//! better home already, and keeping it twice would keep the busiest frames
//! on the wire twice.
//!
//! The aim timer is the one dialog read as a fact rather than kept: its
//! `<timer>` is an absolute server end time, `0` once it is over, as the
//! cast time is.
//!
//! Bounded: [`MAX_DIALOGS`] dialogs, the one changed longest ago let go
//! first, and [`MAX_PARTS`] parts in each.

use hydra_protocol::frame::{Attrs, Frame};

/// Dialogs kept at most.
pub const MAX_DIALOGS: usize = 32;

/// Parts kept in one dialog at most.
pub const MAX_PARTS: usize = 128;

/// The dialog the aim timer comes in.
const AIM: &str = "AimTimerDialog";

/// Whether the model reads `id` elsewhere, so it is not kept here.
fn claimed(id: &str) -> bool {
    matches!(
        id,
        "minivitals" | "expr" | "encum" | "stance" | "injuries" | "mapViewMain" | AIM
    ) || crate::state::effects::is_effect_dialog(id)
        // Another character's injuries, one dialog each: the doll of
        // whoever was appraised, left out of the model on purpose
        // (`state/vitals.rs`).
        || id.starts_with("injuries-")
}

/// One part of a dialog, as the game sent it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    /// `<label>`: its text, and every attribute as sent: where it sits
    /// (`top`, `left`, `align`, its anchors) and how it is aligned
    /// (`justify`).
    Label {
        /// `value=`.
        text: String,
        /// Its attributes, in wire order.
        attrs: Attrs,
    },
    /// `<progressBar>`: its percent, its words, and every attribute as sent.
    Bar {
        /// `value=`.
        percent: u32,
        /// `text=`.
        text: String,
        /// Its attributes, in wire order.
        attrs: Attrs,
    },
    /// Any other widget: its tag, and every attribute as sent.
    Widget {
        /// `cmdButton`, `link`, `dropDownBox`, `editBox`, ...
        kind: String,
        /// Its attributes, in wire order.
        attrs: Attrs,
    },
}

/// One dialog: its title, whether it is open, and its parts by id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dialog {
    /// `title=` from its `<openDialog>`, once one came.
    pub title: Option<String>,
    /// Open: the game opened or filled it and has not closed it.
    pub open: bool,
    /// Every attribute of its last `<openDialog>`, in wire order: where it
    /// goes (`location=`), its kind, its size.
    pub attrs: Vec<(String, String)>,
    /// Opened by a script of the player's Lich, not by the game
    /// ([`Dialogs::scripted`]): its links are the player's own, as typed.
    pub scripted: bool,
    /// Its parts, by their `id=`, in the order each first came.
    pub parts: Vec<(String, Part)>,
    /// When it last changed, in dialogs changed: which one goes first.
    changed: u64,
}

/// The dialogs no one else reads, and the aim timer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dialogs {
    by_id: std::collections::BTreeMap<String, Dialog>,
    changes: u64,
    /// When an aimed shot's aim is done, by the server's clock.
    pub aim_ends: Option<u32>,
    /// The quick bar the game last asked to show (`<switchQuickBar id=>`):
    /// `quick`, `quick-combat` or `quick-simu`. `None` until it has said.
    pub quick_bar: Option<String>,
}

impl Dialog {
    /// Where the game put it, `location=`: `quickBar` for a quick bar.
    #[must_use]
    pub fn location(&self) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(name, _)| name == "location")
            .map(|(_, value)| value.as_str())
    }
}

impl Dialogs {
    /// The dialog `id`, if the game has sent it.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Dialog> {
        self.by_id.get(id)
    }

    /// Every dialog kept, by id.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Dialog)> {
        self.by_id.iter().map(|(id, dialog)| (id.as_str(), dialog))
    }

    /// `frame`, folded in already, came from a script of the player's Lich
    /// and not the game: a dialog it opens is the script's.
    pub fn scripted(&mut self, frame: &Frame) {
        if let Frame::DialogOpen { id, .. } | Frame::DialogPanelOpen { id, .. } = frame
            && let Some(dialog) = self.by_id.get_mut(id)
        {
            dialog.scripted = true;
        }
    }

    /// Fold `frame` in, when it is one of a dialog kept here.
    pub fn read(&mut self, frame: &Frame) {
        match frame {
            Frame::DialogOpen { id, title, attrs }
            | Frame::DialogPanelOpen { id, title, attrs } => {
                if let Some(dialog) = self.touch(id) {
                    dialog.open = true;
                    dialog.scripted = false;
                    if title.is_some() {
                        dialog.title.clone_from(title);
                    }
                    // `<dialogData>` opens one too, with attributes of its
                    // own: each kept by its name, the rest left as they were.
                    for (name, value) in attrs {
                        match dialog.attrs.iter_mut().find(|(each, _)| each == name) {
                            Some((_, was)) => was.clone_from(value),
                            None => dialog.attrs.push((name.clone(), value.clone())),
                        }
                    }
                }
            }
            Frame::ClearDialogData { id } => {
                if let Some(dialog) = self.touch(id) {
                    dialog.parts.clear();
                }
            }
            Frame::CloseDialog { id } => {
                if let Some(dialog) = self.by_id.get_mut(id) {
                    dialog.open = false;
                }
            }
            Frame::Label {
                id,
                value,
                dialog: Some(dialog),
                attrs,
            } => self.put(
                dialog,
                id,
                Part::Label {
                    text: value.clone(),
                    attrs: attrs.clone(),
                },
            ),
            Frame::ProgressBar(bar) => {
                if let Some(dialog) = &bar.dialog {
                    let part = Part::Bar {
                        percent: bar.percent,
                        text: bar.text.clone(),
                        attrs: bar.attrs.clone(),
                    };
                    self.put(dialog, &bar.id, part);
                }
            }
            Frame::DialogWidgets(widgets) => {
                let Some(dialog) = &widgets.dialog else {
                    return;
                };
                for attrs in &widgets.widgets {
                    let id = attrs
                        .iter()
                        .find(|(name, _)| name == "id")
                        .map_or("", |(_, value)| value.as_str());
                    let part = Part::Widget {
                        kind: widgets.kind.clone(),
                        attrs: attrs.clone(),
                    };
                    self.put(dialog, id, part);
                }
            }
            // An image is a button when it carries `cmd=`: the combat
            // panel's sheathe and shield buttons are.
            Frame::InjuryImage {
                id,
                dialog: Some(dialog),
                attrs,
                ..
            } => {
                let part = Part::Widget {
                    kind: "image".to_owned(),
                    attrs: attrs.clone(),
                };
                self.put(dialog, id, part);
            }
            Frame::AimTime { value } => self.aim_ends = (*value != 0).then_some(*value),
            Frame::QuickbarSwitch { id } if !id.is_empty() => self.quick_bar = Some(id.clone()),
            _ => {}
        }
    }

    /// `part` as `id` in the dialog `dialog`, replacing the one of that id,
    /// or after the rest.
    fn put(&mut self, dialog: &str, id: &str, part: Part) {
        let Some(dialog) = self.touch(dialog) else {
            return;
        };
        dialog.open = true;
        // A part with no id is one of its own, a script's separator: after
        // the rest, never in another's place.
        if let Some((_, was)) = dialog
            .parts
            .iter_mut()
            .find(|(each, _)| !id.is_empty() && each == id)
        {
            *was = part;
        } else if dialog.parts.len() < MAX_PARTS {
            dialog.parts.push((id.to_owned(), part));
        }
    }

    /// The dialog `id`, made if new and marked changed; `None` when it is
    /// claimed or has no id. Making one past [`MAX_DIALOGS`] lets go of the
    /// one changed longest ago.
    fn touch(&mut self, id: &str) -> Option<&mut Dialog> {
        if id.is_empty() || claimed(id) {
            return None;
        }
        if !self.by_id.contains_key(id) && self.by_id.len() >= MAX_DIALOGS {
            let oldest = self
                .by_id
                .iter()
                .min_by_key(|(_, dialog)| dialog.changed)
                .map(|(id, _)| id.clone());
            if let Some(oldest) = oldest {
                self.by_id.remove(&oldest);
            }
        }
        self.changes += 1;
        let changed = self.changes;
        let dialog = self.by_id.entry(id.to_owned()).or_default();
        dialog.changed = changed;
        Some(dialog)
    }
}

impl super::GameState {
    /// Seconds until an aimed shot's aim is done: `Some(0)` with none
    /// running, `None` before the game has said what time it is. As
    /// [`Self::roundtime_remaining`] reads the roundtime.
    #[must_use]
    pub fn aim_remaining(&self) -> Option<u32> {
        let now = self.game_time_now()?;
        Some(
            self.dialogs
                .aim_ends
                .map_or(0, |ends| ends.saturating_sub(now)),
        )
    }
}
