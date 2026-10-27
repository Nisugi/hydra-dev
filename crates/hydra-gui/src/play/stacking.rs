//! Which window of a play window is drawn above which: each window's layer,
//! 0 to [`crate::layout::LAYERS`]. Layer 0 is a window's own: egui raises
//! one when it is clicked, among the others at 0. A window on a higher
//! layer is always above one on a lower, whatever is clicked, and above the
//! drawers' windows too; within one layer the last clicked is on top.
//!
//! egui keeps its windows' order itself and can only raise a set of them
//! to the top, keeping their order among themselves. So each frame the
//! raised windows' order is read back from egui, the order their layers
//! want is worked out from it -- a window pressed this frame, which egui
//! raises itself, counted as raised -- and the fewest windows are raised
//! that make egui's order that one by the frame's end ([`to_raise`]). When
//! all is in order nothing is raised.

use egui::LayerId;

/// Stack `raised`, the windows above layer 0 drawn this frame, each with
/// its layer, as their layers say: over `under`, the drawers' backdrops
/// (their windows drawn just above each), and in order of layer, each
/// layer's windows in the order egui has them.
pub(super) fn restack(context: &egui::Context, raised: &[(LayerId, u8)], under: &[LayerId]) {
    if raised.is_empty() {
        return;
    }
    let key = |layer: &LayerId| -> Option<u8> {
        if under.contains(layer) {
            return Some(0);
        }
        raised.iter().find(|(id, _)| id == layer).map(|(_, at)| *at)
    };
    let mut now: Vec<LayerId> = context.memory(|memory| {
        memory
            .layer_ids()
            .filter(|layer| key(layer).is_some())
            .collect()
    });
    // A window shown for the first time is not in egui's order yet: egui
    // puts it on top.
    for (layer, _) in raised {
        if !now.contains(layer) {
            now.push(*layer);
        }
    }
    let pressed = context
        .input(|input| {
            input
                .pointer
                .any_pressed()
                .then(|| input.pointer.interact_pos())
                .flatten()
        })
        .and_then(|at| context.layer_id_at(at))
        .filter(|layer| key(layer).is_some());
    let mut seen = now.clone();
    if let Some(pressed) = pressed
        && let Some(at) = seen.iter().position(|layer| *layer == pressed)
    {
        let layer = seen.remove(at);
        seen.push(layer);
    }
    let mut wanted = seen;
    wanted.sort_by_key(|layer| key(layer).unwrap_or(0));
    for layer in to_raise(&now, &wanted, pressed) {
        context.move_to_top(layer);
    }
}

/// The layers to raise so that `now`, egui's order back to front, becomes
/// `wanted` by the frame's end, `pressed` raised by egui besides: egui puts
/// the raised after the rest, each keeping the order it had. That is the
/// tail of `wanted` from the latest place at which both what is before and
/// what is from it keep their order in `now`, and the tail holds what was
/// pressed. When no place does -- a window moved by egui in a way not seen
/// -- the tail after the first layer out of place, which brings the order a
/// step nearer each frame.
pub(super) fn to_raise<T: PartialEq + Copy>(now: &[T], wanted: &[T], pressed: Option<T>) -> Vec<T> {
    let in_order = |part: &[T]| {
        let mut last = None;
        part.iter().all(|layer| {
            let Some(at) = now.iter().position(|one| one == layer) else {
                return false;
            };
            let after = last.is_none_or(|last| at > last);
            last = Some(at);
            after
        })
    };
    for split in (0..=wanted.len()).rev() {
        let (head, tail) = wanted.split_at(split);
        if pressed.is_none_or(|pressed| tail.contains(&pressed)) && in_order(head) && in_order(tail)
        {
            return tail.to_vec();
        }
    }
    let first = now
        .iter()
        .zip(wanted)
        .position(|(one, other)| one != other)
        .unwrap_or(0);
    wanted.get(first + 1..).unwrap_or_default().to_vec()
}

#[cfg(test)]
mod tests {
    use super::to_raise;

    /// What egui makes of `now` with `raised` raised: the rest in their
    /// order, then the raised in theirs.
    fn after(now: &[char], raised: &[char]) -> Vec<char> {
        let rest = now.iter().filter(|one| !raised.contains(one));
        let up = now.iter().filter(|one| raised.contains(one));
        rest.chain(up).copied().collect()
    }

    #[test]
    fn in_order_nothing_is_raised() {
        assert!(to_raise(&['a', 'b', 'c'], &['a', 'b', 'c'], None).is_empty());
    }

    /// A press on a window of a low layer, which egui raises itself, takes
    /// the windows of the layers above it up with it, the same frame.
    #[test]
    fn a_window_pressed_goes_up_its_layer_and_no_further() {
        // a and b on one layer, c above: b pressed.
        let now = ['a', 'b', 'c'];
        let wanted = ['a', 'b', 'c'];
        let raised = to_raise(&now, &wanted, Some('b'));
        assert_eq!(raised, ['b', 'c']);
        let mut pressed_too = raised.clone();
        pressed_too.push('b');
        assert_eq!(after(&now, &pressed_too), wanted);
        // a pressed: above b, still under c.
        let wanted = ['b', 'a', 'c'];
        let raised = to_raise(&now, &wanted, Some('a'));
        assert_eq!(after(&now, &raised), wanted, "{raised:?}");
    }

    /// Any order at all comes right within a frame or a few.
    #[test]
    fn any_order_comes_right() {
        let wanted = ['a', 'b', 'c', 'd'];
        let mut now = vec!['d', 'c', 'b', 'a'];
        for _ in 0..4 {
            let raised = to_raise(&now, &wanted, None);
            now = after(&now, &raised);
        }
        assert_eq!(now, wanted);
        let now = ['c', 'a', 'b'];
        let raised = to_raise(&now, &['a', 'b', 'c'], None);
        assert_eq!(raised, ['c'], "the one out of place, alone");
    }
}
