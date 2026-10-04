//! Carrying an object from a link. Holding the drag key and dragging a link
//! that is an object carries it: dropped on a blank area of the story it is
//! dropped on the ground, onto a hand widget it goes into that hand, onto a
//! container widget or container link it goes into that container. Each
//! move is the game's `_drag` command.
//!
//! egui's drag and drop holds the object from the press, once the pointer
//! has moved; each place that takes one asks for it as the pointer lets go,
//! and says `_drag #<item> <onto>` (`_drag #item #bag`). Let go anywhere
//! else, nothing happens: only the story's blank area is the floor.
//!
//! An object is carried from a link in the story or a stream, from a hand,
//! or from a container's contents, so items can be moved around; never
//! from a widget showing another character's, whose ids are not this
//! character's to send.

use egui::{Id, Modifiers, Order, Sense};

/// An object being carried: its id, and what the line called it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Carried {
    /// Its exist id.
    pub(crate) exist: String,
    /// The link's words: `a grey rat`.
    pub(crate) name: String,
}

/// Where the drag key is kept in the context, for every window to read.
fn key_id() -> Id {
    Id::new("hydra-drag-key")
}

/// The key held to carry an object: Hydra's own setting, Alt unless the
/// player chose (`own.rs`).
pub(crate) fn key(context: &egui::Context) -> Modifiers {
    context
        .data(|data| data.get_temp::<Modifiers>(key_id()))
        .unwrap_or(Modifiers::ALT)
}

/// Whether the drag key is held, and nothing else with it
/// (`matches_exact`), so Ctrl and Shift together, or `AltGr`, is not it.
pub(crate) fn held(ui: &egui::Ui) -> bool {
    let key = key(ui.ctx());
    ui.input(|input| input.modifiers.matches_exact(key))
}

/// `object` carried from `response` once it is dragged, with the drag key
/// held: a source's widget senses a drag only then (`sense`).
pub(crate) fn source(response: &egui::Response, object: Carried) {
    response.dnd_set_drag_payload(object);
}

/// How a widget that carries an object senses: a drag, while the drag key
/// is held; otherwise nothing, and a drag moves its window as ever.
pub(crate) fn sense(ui: &egui::Ui) -> Sense {
    if held(ui) {
        Sense::drag()
    } else {
        Sense::hover()
    }
}

/// What is let go on `ui`'s whole space this frame, put `onto` there:
/// `_drag #<item> <onto>`; the object `holding` there already, let go on
/// its own place, nothing.
pub(crate) fn target(
    ui: &mut egui::Ui,
    id: Id,
    onto: &str,
    holding: Option<&str>,
) -> Option<String> {
    let space = ui.interact(ui.max_rect(), id.with("drop"), Sense::hover());
    dropped(&space, onto, holding)
}

/// What is let go on `response` this frame, put `onto` it; `itself`, the
/// object the place is or holds, let go there, nothing.
pub(crate) fn dropped(
    response: &egui::Response,
    onto: &str,
    itself: Option<&str>,
) -> Option<String> {
    let carried = response.dnd_release_payload::<Carried>()?;
    (itself != Some(carried.exist.as_str())).then(|| format!("_drag #{} {onto}", carried.exist))
}

/// While an object is carried, what it is, beside the pointer, with the
/// grabbing hand: `Dragging: ...`.
pub(crate) fn show(context: &egui::Context, session: u32) {
    let Some(carried) = egui::DragAndDrop::payload::<Carried>(context) else {
        return;
    };
    let Some(at) = context.pointer_latest_pos() else {
        return;
    };
    context.set_cursor_icon(egui::CursorIcon::Grabbing);
    egui::Area::new(Id::new(("carrying", session)))
        .order(Order::Tooltip)
        .fixed_pos(at + egui::vec2(14.0, 14.0))
        .interactable(false)
        .show(context, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.label(format!("Dragging: {}", carried.name));
            });
        });
}
