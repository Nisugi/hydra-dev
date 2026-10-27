//! A dialog's controls placed as the game lays them out: each control's own
//! `top` and `left` taken from where its `align` says (`nw` from the left,
//! `n` from the middle, `ne` from the right), then its anchors followed
//! against the controls they name: `anchor_top` hangs it below one,
//! `anchor_left` puts it right of one, and with `anchor_right` too it
//! stretches between two. A control that names a column with `anchor_left`
//! and no `anchor_top` flows down that column, below the column's controls
//! that are placed by their own top.
//!
//! The places are in the game's pixels, on a canvas the width of the
//! game's side panels; the windows scale them to their width, the terminal
//! turns them into rows and their order.
//!
//! ```text
//! <label id='ublog' value='Today:' anchor_left='ubinjury' align='n' top='4' left='5'/>
//! <label id='ublogv' value='1,234' anchor_left='ublog' top='4' left='0'/>
//! <label id='ubhour' value='AVG/Hr:' anchor_left='ubinjury' anchor_top='ublog' top='2'/>
//! ```

use hydra_model::state::dialogs::{Dialog, Part};

/// The width of the game's side panels, in pixels: what `n` and `ne` are
/// measured across, unless the controls reach past it.
pub const CANVAS_WIDTH: f32 = 190.0;

/// A place as left, top, width and height, in pixels.
pub type Place = (f32, f32, f32, f32);

/// Each control placed, as its kind and its place, and the width and height
/// they reach to.
pub type Placed<K> = (Vec<(K, Place)>, (f32, f32));

/// Where a control's tag says it goes: its offsets, size and alignment, and
/// the controls it hangs from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hints {
    /// Its offset down, in pixels; up when negative.
    pub top: Option<i32>,
    /// Its offset across, in pixels; left when negative.
    pub left: Option<i32>,
    /// Its width, in pixels.
    pub width: Option<u16>,
    /// Its height, in pixels.
    pub height: Option<u16>,
    /// Which point of the dialog it is placed from: `n`, `nw`, `ne`, `e`,
    /// `w`, `c`, `s`, `sw` or `se`.
    pub align: Option<String>,
    /// The control it is placed below, by id.
    pub anchor_top: Option<String>,
    /// The control it is placed right of, by id.
    pub anchor_left: Option<String>,
    /// The control it is placed left of, by id.
    pub anchor_right: Option<String>,
}

impl Hints {
    /// The hints a tag's attributes give; none when they give none.
    #[must_use]
    pub fn from_attrs(attrs: &[(String, String)]) -> Option<Self> {
        let named = |name: &str| {
            attrs
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
                .filter(|value| !value.is_empty())
        };
        let hints = Self {
            top: named("top").and_then(|value| value.parse().ok()),
            left: named("left").and_then(|value| value.parse().ok()),
            width: named("width").and_then(|value| value.parse().ok()),
            height: named("height").and_then(|value| value.parse().ok()),
            align: named("align").map(str::to_owned),
            anchor_top: named("anchor_top").map(str::to_owned),
            anchor_left: named("anchor_left").map(str::to_owned),
            anchor_right: named("anchor_right").map(str::to_owned),
        };
        (!hints.is_empty()).then_some(hints)
    }

    /// Whether it gives no hint at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Whether it says where the control goes, not only its size.
    #[must_use]
    pub fn places(&self) -> bool {
        self.top.is_some()
            || self.left.is_some()
            || self.anchor_top.is_some()
            || self.anchor_left.is_some()
            || self.anchor_right.is_some()
    }
}

/// One control to be placed: its id, its hints, what it is to its owner,
/// and its place before it is placed, its size the one its kind takes.
#[derive(Clone, Debug)]
pub struct Control<K> {
    /// Its id, which other controls' anchors name.
    pub id: String,
    /// Where its tag says it goes.
    pub hints: Option<Hints>,
    /// What it is, to whoever draws it.
    pub kind: K,
    /// Its place so far.
    pub place: Place,
}

/// The size a control of the tag `tag` takes when its tag gives none:
/// a picture behind others takes 100 by 100, a picture that is only a
/// point to hang others from takes nothing.
#[must_use]
pub fn default_size(tag: &str) -> (f32, f32) {
    match tag {
        "skin" => (100.0, 100.0),
        "cmdButton" | "closeButton" | "radio" => (55.0, 20.0),
        "dropDownBox" => (80.0, 20.0),
        "progressBar" => (130.0, 16.0),
        "label" => (60.0, 15.0),
        "link" => (90.0, 20.0),
        "upDownEditBox" => (100.0, 25.0),
        _ => (0.0, 0.0),
    }
}

/// A whole number of pixels as a float.
#[expect(
    clippy::cast_precision_loss,
    reason = "a dialog's pixels are far below 2^24"
)]
fn pixels(value: i32) -> f32 {
    value as f32
}

/// Each control placed, in the order given, with the extent they reach to;
/// none when no control's hints say where it goes, so it is laid out in
/// rows instead. `declared_height` is the dialog's own height when its tag
/// gives one: `e`, `w` and `c` are measured from its middle, `s` from its
/// foot.
#[must_use]
pub fn place<K>(mut controls: Vec<Control<K>>, declared_height: Option<f32>) -> Option<Placed<K>> {
    if !controls
        .iter()
        .any(|control| control.hints.as_ref().is_some_and(Hints::places))
    {
        return None;
    }
    place_alone(
        &mut controls,
        declared_height.filter(|height| *height > 1.0),
    );
    let flows = flows_of(&controls);
    settle(&mut controls, &flows);
    let (mut right, mut foot) = (CANVAS_WIDTH, 0.0_f32);
    for control in &controls {
        right = right.max(control.place.0 + control.place.2);
        foot = foot.max(control.place.1 + control.place.3);
    }
    let placed = controls
        .into_iter()
        .map(|control| (control.kind, control.place))
        .collect();
    Some((placed, (right + 4.0, foot + 4.0)))
}

/// Each control placed by its own alignment and offsets, before any anchor
/// is followed.
fn place_alone<K>(controls: &mut [Control<K>], declared_height: Option<f32>) {
    for control in controls {
        let Some(hints) = &control.hints else {
            continue;
        };
        let width = hints.width.map_or(control.place.2, f32::from);
        let height = hints.height.map_or(control.place.3, f32::from);
        let left = pixels(hints.left.unwrap_or(0));
        let top = pixels(hints.top.unwrap_or(0));
        let align = hints.align.as_deref().unwrap_or("nw");
        let x = match align {
            "n" | "s" | "c" | "" => CANVAS_WIDTH / 2.0 - width / 2.0 + left,
            "ne" | "e" | "se" => CANVAS_WIDTH - width - left,
            _ => left,
        };
        let y = match (align, declared_height) {
            ("e" | "w" | "c", Some(whole)) => whole / 2.0 - height / 2.0 + top,
            ("s" | "se" | "sw", Some(whole)) => whole - height + top,
            _ => top,
        };
        control.place = (x, y, width, height);
    }
}

/// For each control, the control whose column it flows down: one that names
/// a column with `anchor_left` and has no `anchor_top`, and that no other
/// control hangs below, which would chase what hangs from it. None for the
/// rest.
fn flows_of<K>(controls: &[Control<K>]) -> Vec<Option<String>> {
    let hung_from: std::collections::HashSet<&str> = controls
        .iter()
        .filter_map(|control| control.hints.as_ref()?.anchor_top.as_deref())
        .collect();
    controls
        .iter()
        .map(|control| {
            let hints = control.hints.as_ref()?;
            if hints.anchor_top.is_some()
                || (!control.id.is_empty() && hung_from.contains(control.id.as_str()))
            {
                return None;
            }
            hints.anchor_left.clone()
        })
        .collect()
}

/// The anchors followed against the places of the controls they name, a few
/// rounds, so a chain of anchors settles. A control that flows goes below
/// the lowest of its column's controls that do not flow.
fn settle<K>(controls: &mut [Control<K>], flows: &[Option<String>]) {
    for _ in 0..4 {
        for at in 0..controls.len() {
            let Some(hints) = controls[at].hints.clone() else {
                continue;
            };
            let find = |id: &str| {
                controls
                    .iter()
                    .find(|control| !control.id.is_empty() && control.id == id)
                    .map(|control| control.place)
            };
            let mut place = controls[at].place;
            if let Some(above) = hints.anchor_top.as_deref().and_then(find) {
                place.1 = above.1 + above.3 + pixels(hints.top.unwrap_or(2));
            } else if let Some(column) = flows[at].as_deref() {
                let floor = controls
                    .iter()
                    .enumerate()
                    .filter(|(other, control)| {
                        *other != at
                            && flows[*other].is_none()
                            && control
                                .hints
                                .as_ref()
                                .and_then(|hints| hints.anchor_left.as_deref())
                                == Some(column)
                    })
                    .map(|(_, control)| control.place.1 + control.place.3)
                    .fold(f32::MIN, f32::max);
                if floor > f32::MIN {
                    place.1 = floor + pixels(hints.top.unwrap_or(2));
                }
            }
            let gap = pixels(hints.left.unwrap_or(2));
            match (
                hints.anchor_left.as_deref().and_then(find),
                hints.anchor_right.as_deref().and_then(find),
            ) {
                (Some(left_of), Some(right_of)) => {
                    place.0 = left_of.0 + left_of.2 + gap;
                    place.2 = (right_of.0 - place.0 - 2.0).max(10.0);
                }
                (Some(left_of), None) => place.0 = left_of.0 + left_of.2 + gap,
                (None, Some(right_of)) => place.0 = right_of.0 - place.2 - gap,
                (None, None) => {}
            }
            controls[at].place = place;
        }
    }
}

/// A model dialog's parts as controls, each by its place in `parts`: every
/// part, its size its tag's when its tag gives none, a bar with no hints
/// stacked below the bars before it.
#[must_use]
pub fn controls_of(dialog: &Dialog) -> Vec<Control<usize>> {
    let mut bars = 0.0;
    dialog
        .parts
        .iter()
        .enumerate()
        .map(|(at, (id, part))| {
            let (tag, attrs) = match part {
                Part::Label { attrs, .. } => ("label", attrs),
                Part::Bar { attrs, .. } => ("progressBar", attrs),
                Part::Widget { kind, attrs } => (kind.as_str(), attrs),
            };
            let (width, height) = default_size(tag);
            let top = if tag == "progressBar" {
                let top = bars * 20.0;
                bars += 1.0;
                top
            } else {
                0.0
            };
            Control {
                id: id.clone(),
                hints: Hints::from_attrs(attrs),
                kind: at,
                place: (0.0, top, width, height),
            }
        })
        .collect()
}

/// The dialog's own height, when its tag gives one.
#[must_use]
pub fn declared_height(dialog: &Dialog) -> Option<f32> {
    dialog
        .attrs
        .iter()
        .find(|(name, _)| name == "height")
        .and_then(|(_, value)| value.parse::<u16>().ok())
        .map(f32::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A control by its id, with the hints its attributes give.
    fn control(id: &str, size: (f32, f32), pairs: &[(&str, &str)]) -> Control<String> {
        let attrs: Vec<(String, String)> = pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        Control {
            id: id.to_owned(),
            hints: Hints::from_attrs(&attrs),
            kind: id.to_owned(),
            place: (0.0, 0.0, size.0, size.1),
        }
    }

    /// A table built of anchors: names in a column right of a picture, each
    /// value right of its name, each row below the last; and a column of
    /// bars that flows below the names.
    #[test]
    fn a_table_of_anchors_is_placed_as_rows_beside_a_picture() {
        let controls = vec![
            control(
                "doll",
                (0.0, 0.0),
                &[
                    ("top", "5"),
                    ("left", "5"),
                    ("width", "100"),
                    ("height", "150"),
                ],
            ),
            control(
                "name1",
                (60.0, 15.0),
                &[("anchor_left", "doll"), ("top", "4"), ("left", "5")],
            ),
            control(
                "value1",
                (60.0, 15.0),
                &[("anchor_left", "name1"), ("top", "4"), ("left", "0")],
            ),
            control(
                "name2",
                (60.0, 15.0),
                &[
                    ("anchor_left", "doll"),
                    ("anchor_top", "name1"),
                    ("top", "2"),
                    ("left", "5"),
                ],
            ),
            control(
                "value2",
                (60.0, 15.0),
                &[
                    ("anchor_left", "name2"),
                    ("anchor_top", "value1"),
                    ("top", "2"),
                    ("left", "0"),
                ],
            ),
        ];
        let (placed, _) = place(controls, None).unwrap();
        let at = |id: &str| placed.iter().find(|(kind, _)| kind == id).unwrap().1;
        let (doll, name1, value1, name2, value2) = (
            at("doll"),
            at("name1"),
            at("value1"),
            at("name2"),
            at("value2"),
        );
        assert!(
            (name1.0 - (doll.0 + doll.2 + 5.0)).abs() < 0.5,
            "right of the doll"
        );
        assert!(
            (value1.0 - (name1.0 + name1.2)).abs() < 0.5,
            "right of its name"
        );
        assert!((value1.1 - name1.1).abs() < 0.5, "on its name's row");
        assert!(
            (name2.1 - (name1.1 + name1.3 + 2.0)).abs() < 0.5,
            "below the first"
        );
        assert!((value2.1 - name2.1).abs() < 0.5, "on its name's row");
    }

    /// With no hint of where anything goes, nothing is placed.
    #[test]
    fn a_dialog_with_no_places_is_left_to_rows() {
        let controls = vec![control("a", (60.0, 15.0), &[("width", "60")])];
        assert!(place(controls, None).is_none());
    }
}
