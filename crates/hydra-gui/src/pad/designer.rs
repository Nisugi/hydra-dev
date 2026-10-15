//! The Wheels tab's designer: one level of the wheel drawn as it opens,
//! changed by hand.
//!
//! **On the ring.** A click picks a slice; a double click goes into a
//! folder, or up out of one on Back. A divider dragged trades width between
//! the two slices beside it, every slice then keeping the width it shows,
//! in steps of 45° unless Shift is held, and never under [`MIN_SPAN`]. A
//! slice's floor dragged in or out is how far the stick must be pushed to
//! aim it. A slice dragged onto another takes its place. A right click on a
//! slice cuts it in two where the click was; on a divider, joins the two
//! beside it.
//!
//! **The tools.** *Even out* lets every width go, *Mirror* turns the ring
//! over (the first slice where it is), *Back* adds a Back to a folder or
//! takes it out, the turns move the ring shown round -- at the top the
//! wheel's first slice, in a folder that folder's ring alone -- and *Undo* (Ctrl+Z)
//! puts back the last change made here or in the tree. The stick, while a
//! pad is connected, is drawn where it points.

use egui::{Color32, Pos2, Sense, Stroke, Vec2, vec2};

use super::wheel::{MIN_SPAN, Slice, View, seat_at_angle};

/// How near, in degrees, a press is to a divider to take it.
const NEAR_DIVIDER: f32 = 6.0;
/// How near, in points, a press is to a floor to take it.
const NEAR_FLOOR: f32 = 7.0;
/// How many changes *Undo* keeps.
const UNDOS: usize = 50;

/// The ring of the folder at `path` in `whole`; `whole` itself for none.
pub(crate) fn level_mut<'a>(
    whole: &'a mut Vec<Slice>,
    path: &[usize],
) -> Option<&'a mut Vec<Slice>> {
    let mut ring = whole;
    for at in path {
        ring = &mut ring.get_mut(*at)?.slices;
    }
    Some(ring)
}

/// The folder at `path` of `whole`; none at the top.
fn folder_mut<'a>(whole: &'a mut Vec<Slice>, path: &[usize]) -> Option<&'a mut Slice> {
    let (at, above) = path.split_last()?;
    level_mut(whole, above)?.get_mut(*at)
}

/// The folder at `path` of `whole` turned `by` degrees further, its turn
/// kept from 0 to 360, none at 0. Whether there was such a folder.
fn turn_folder(whole: &mut Vec<Slice>, path: &[usize], by: f32) -> bool {
    let Some(folder) = folder_mut(whole, path) else {
        return false;
    };
    let turned = (folder.start.unwrap_or(0.0) + by).rem_euclid(360.0);
    folder.start = (turned > 0.0).then_some(turned);
    true
}

/// The widths `ring` shows now, laid out as `view` has it: each slice's
/// own, made explicit.
fn widths(view: &View) -> Vec<(Option<usize>, f32)> {
    (0..view.slices.len())
        .map(|shown| {
            let real = match view.real(shown) {
                Some(super::wheel::Place::Real(at)) => Some(at),
                _ => None,
            };
            (real, view.seats[shown].span)
        })
        .collect()
}

/// Every real slice of `ring` given the width `view` shows it at.
fn freeze(ring: &mut [Slice], view: &View) {
    for (real, width) in widths(view) {
        if let Some(slice) = real.and_then(|at| ring.get_mut(at)) {
            slice.span = Some(width);
        }
    }
}

/// The divider before the seat shown at `shown` dragged to `angle`: the
/// two slices beside it trade width, every other keeping what it shows.
/// Nothing when either is the added Back, or would go under the least.
pub(crate) fn drag_divider(ring: &mut [Slice], view: &View, shown: usize, angle: f32) -> bool {
    let count = view.slices.len();
    if count < 2 || shown == 0 {
        return false;
    }
    let (before, after) = (shown - 1, shown);
    let (Some(super::wheel::Place::Real(first)), Some(super::wheel::Place::Real(second))) =
        (view.real(before), view.real(after))
    else {
        return false;
    };
    let from = view.seats[before].start;
    let to = view.seats[after].start + view.seats[after].span;
    let at = from + (angle - from).rem_euclid(360.0);
    if at - from < MIN_SPAN || to - at < MIN_SPAN {
        return false;
    }
    freeze(ring, view);
    ring[first].span = Some(at - from);
    ring[second].span = Some(to - at);
    true
}

/// The slice shown at `shown` cut in two at `angle`: it keeps the part
/// before, a new leaf takes the part after. Nothing when either part would
/// be under the least, or it is the added Back.
pub(crate) fn split(ring: &mut Vec<Slice>, view: &View, shown: usize, angle: f32) -> Option<usize> {
    let Some(super::wheel::Place::Real(real)) = view.real(shown) else {
        return None;
    };
    let seat = view.seats[shown];
    let cut = (angle - seat.start).rem_euclid(360.0);
    if cut < MIN_SPAN || seat.span - cut < MIN_SPAN {
        return None;
    }
    freeze(ring, view);
    ring[real].span = Some(cut);
    ring.insert(
        real + 1,
        Slice {
            label: "new".to_owned(),
            span: Some(seat.span - cut),
            ..Slice::default()
        },
    );
    Some(real + 1)
}

/// The two slices beside the divider before the seat shown at `shown`
/// joined: the first keeps both widths, the second goes. Nothing when the
/// second is a folder, or either is the added Back.
pub(crate) fn merge(ring: &mut Vec<Slice>, view: &View, shown: usize) -> bool {
    let count = view.slices.len();
    if count < 2 {
        return false;
    }
    let before = (shown + count - 1) % count;
    let (Some(super::wheel::Place::Real(first)), Some(super::wheel::Place::Real(second))) =
        (view.real(before), view.real(shown))
    else {
        return false;
    };
    if ring[second].is_folder() {
        return false;
    }
    freeze(ring, view);
    let width = view.seats[before].span + view.seats[shown].span;
    ring[first].span = Some(width);
    ring.remove(second);
    true
}

/// The slice at `from` put at `to`, the rest moved along.
pub(crate) fn reorder(ring: &mut Vec<Slice>, from: usize, to: usize) -> bool {
    if from == to || from >= ring.len() || to >= ring.len() {
        return false;
    }
    let slice = ring.remove(from);
    ring.insert(to, slice);
    true
}

/// Every width let go: the ring shared out evenly.
pub(crate) fn even(ring: &mut [Slice]) {
    for slice in ring {
        slice.span = None;
    }
}

/// The ring turned over: the first slice where it is, the rest the other
/// way round.
pub(crate) fn mirror(ring: &mut [Slice]) {
    if let Some((_, rest)) = ring.split_first_mut() {
        rest.reverse();
    }
}

/// A Back of the folder's own added, or the one there taken out.
pub(crate) fn toggle_back(ring: &mut Vec<Slice>) {
    if let Some(at) = ring.iter().position(|slice| slice.back) {
        ring.remove(at);
    } else {
        ring.push(Slice {
            label: "< Back".to_owned(),
            back: true,
            ..Slice::default()
        });
    }
}

/// The angle, from straight up and clockwise, of `at` round `centre`.
fn angle_of(centre: Pos2, at: Pos2) -> f32 {
    let off = at - centre;
    off.x.atan2(-off.y).to_degrees().rem_euclid(360.0)
}

/// The smallest gap between two angles.
fn gap(a: f32, b: f32) -> f32 {
    let between = (a - b).rem_euclid(360.0);
    between.min(360.0 - between)
}

/// What a press on the ring took hold of.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Held {
    /// The divider before the seat shown.
    Divider(usize),
    /// The floor of the seat shown.
    Floor(usize),
    /// The slice shown, to be put elsewhere.
    Slice(usize),
}

/// The designer's state, which outlives a frame.
#[derive(Debug, Default)]
pub(crate) struct Designer {
    held: Option<Held>,
    /// The rings as they were before each change, the last first to come
    /// back.
    undos: Vec<Vec<Slice>>,
}

/// What the designer did to the editor's state.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Designed {
    /// The slice picked, by its place in the level.
    pub(crate) picked: Option<usize>,
    /// Gone into this folder of the level.
    pub(crate) into: Option<usize>,
    /// Gone up out of the level.
    pub(crate) up: bool,
}

/// The ring's look on the canvas: its centre, the rim, the hub, and where
/// labels sit.
#[derive(Clone, Copy, Debug)]
struct Canvas {
    centre: Pos2,
    outer: f32,
    hub: f32,
}

impl Canvas {
    /// How far out, 0 to 1, the point `at` is between the hub and the rim.
    fn reach(self, at: Pos2) -> f32 {
        ((at - self.centre).length() - self.hub) / (self.outer - self.hub)
    }

    /// The point at `angle` and `reach` out.
    fn point(self, angle: f32, reach: f32) -> Pos2 {
        let radius = self.hub + (self.outer - self.hub) * reach;
        let radians = angle.to_radians();
        self.centre + vec2(radians.sin(), -radians.cos()) * radius
    }
}

impl Designer {
    /// Keep `ring` as it is before a change, for *Undo*.
    pub(crate) fn keep(&mut self, ring: &[Slice]) {
        if self.undos.last().map(Vec::as_slice) != Some(ring) {
            self.undos.push(ring.to_vec());
            if self.undos.len() > UNDOS {
                self.undos.remove(0);
            }
        }
    }

    /// The last change put back into `ring`.
    pub(crate) fn undo(&mut self, ring: &mut Vec<Slice>) -> bool {
        match self.undos.pop() {
            Some(before) => {
                *ring = before;
                true
            }
            None => false,
        }
    }

    /// The tools, over the folder at `path` of `whole` (the wheel's top for
    /// none): how far the wheel's first slice is to be turned, when asked
    /// at the top. In a folder the turns turn that folder's ring alone,
    /// made here, as the other tools' changes are.
    pub(crate) fn tools(
        &mut self,
        ui: &mut egui::Ui,
        whole: &mut Vec<Slice>,
        path: &[usize],
    ) -> Option<f32> {
        let mut turned = None;
        let in_folder = !path.is_empty();
        ui.horizontal(|ui| {
            let snapshot = whole.clone();
            let has_back =
                level_mut(whole, path).is_some_and(|level| level.iter().any(|slice| slice.back));
            if ui
                .button("Even out")
                .on_hover_text("Every width let go")
                .clicked()
                && let Some(level) = level_mut(whole, path)
            {
                self.keep(&snapshot);
                even(level);
            }
            if ui
                .button("Mirror")
                .on_hover_text("Turned over, the first slice where it is")
                .clicked()
                && let Some(level) = level_mut(whole, path)
            {
                self.keep(&snapshot);
                mirror(level);
            }
            if in_folder {
                let label = if has_back {
                    "Take Back out"
                } else {
                    "Add a Back"
                };
                if ui
                    .button(label)
                    .on_hover_text("A Back of the folder's own, placed by hand")
                    .clicked()
                    && let Some(level) = level_mut(whole, path)
                {
                    self.keep(&snapshot);
                    toggle_back(level);
                }
            }
            let turning = if in_folder {
                "This folder's ring alone"
            } else {
                "The whole wheel, its first slice"
            };
            for by in [-15.0_f32, 15.0] {
                let label = if by < 0.0 { "Turn -15°" } else { "Turn +15°" };
                if ui.button(label).on_hover_text(turning).clicked() {
                    if in_folder {
                        self.keep(&snapshot);
                        turn_folder(whole, path, by);
                    } else {
                        turned = Some(by);
                    }
                }
            }
            let undo =
                ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::Z));
            if ui
                .add_enabled(!self.undos.is_empty(), egui::Button::new("Undo"))
                .on_hover_text("Ctrl+Z")
                .clicked()
                || undo
            {
                self.undo(whole);
            }
        });
        turned
    }

    /// The ring `view` of the folder at `path` of `whole` drawn on a canvas
    /// `size` across, `picked` strong; a change by hand made to it, kept
    /// for *Undo*. `stick` is the pad's, drawn where it points.
    pub(crate) fn canvas(
        &mut self,
        ui: &mut egui::Ui,
        (whole, path): (&mut Vec<Slice>, &[usize]),
        (view, picked): (&View, Option<usize>),
        (deadzone, stick, size): (f32, Option<(f32, f32)>, f32),
    ) -> Designed {
        let mut designed = Designed::default();
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click_and_drag());
        let canvas = Canvas {
            centre: rect.center(),
            outer: size / 2.0 - 6.0,
            hub: (size * 0.12).max(24.0),
        };
        let shown_picked = picked.and_then(|real| {
            (0..view.slices.len()).find(|shown| {
                matches!(view.real(*shown), Some(super::wheel::Place::Real(at)) if at == real)
            })
        });
        self.paint(ui, canvas, view, shown_picked, deadzone, stick);
        let pointer = response.interact_pointer_pos().or(response.hover_pos());
        let Some(at) = pointer else {
            return designed;
        };
        let angle = angle_of(canvas.centre, at);
        let reach = canvas.reach(at);
        let on_ring = (-0.05..=1.05).contains(&reach);
        let seat = seat_at_angle(
            angle.to_radians().sin(),
            angle.to_radians().cos(),
            &view.seats,
        );
        let divider = (0..view.seats.len())
            .find(|shown| gap(view.seats[*shown].start, angle) < NEAR_DIVIDER)
            .filter(|_| on_ring && view.seats.len() > 1);
        let real = |shown: usize| match view.real(shown) {
            Some(super::wheel::Place::Real(at)) => Some(at),
            _ => None,
        };
        if response.drag_started() && on_ring {
            self.keep(whole);
            let floor_near = seat.filter(|shown| {
                let floor = view.slices[*shown]
                    .inner
                    .map_or(deadzone, |inner| f32::from(inner) / 100.0);
                ((reach - floor) * (canvas.outer - canvas.hub)).abs() < NEAR_FLOOR
            });
            self.held = match (divider, floor_near, seat) {
                (Some(divider), ..) => Some(Held::Divider(divider)),
                (None, Some(shown), _) => Some(Held::Floor(shown)),
                (None, None, Some(shown)) => Some(Held::Slice(shown)),
                _ => None,
            };
        }
        let Some(ring) = level_mut(whole, path) else {
            return designed;
        };
        let before = ring.clone();
        if response.dragged() {
            let shift = ui.input(|input| input.modifiers.shift);
            self.dragging(ring, view, (angle, reach), shift);
        }
        if response.drag_stopped() {
            if let (Some(Held::Slice(from)), Some(to)) = (self.held, seat)
                && let (Some(from), Some(to)) = (real(from), real(to))
                && reorder(ring, from, to)
            {
                designed.picked = Some(to);
            }
            self.held = None;
        }
        let mut cut = false;
        if response.secondary_clicked() && on_ring {
            if let Some(shown) = divider {
                cut = merge(ring, view, shown);
            } else if let Some(shown) = seat {
                designed.picked = split(ring, view, shown, angle);
                cut = designed.picked.is_some();
            }
        }
        if cut {
            let mut kept = whole.clone();
            if let Some(level) = level_mut(&mut kept, path) {
                *level = before;
            }
            self.keep(&kept);
        }
        if on_ring {
            clicked(&response, view, seat, &mut designed);
        }
        designed
    }

    /// The thing held dragged to `angle` and `reach` out: a divider moved,
    /// in steps of 45° unless `shift`; a floor set.
    fn dragging(&self, ring: &mut [Slice], view: &View, (angle, reach): (f32, f32), shift: bool) {
        match self.held {
            Some(Held::Divider(shown)) => {
                let snapped = if shift {
                    angle
                } else {
                    (angle / 45.0).round() * 45.0
                };
                drag_divider(ring, view, shown, snapped);
            }
            Some(Held::Floor(shown)) => {
                let Some(super::wheel::Place::Real(real)) = view.real(shown) else {
                    return;
                };
                if let Some(slice) = ring.get_mut(real) {
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "a percent, 5 to 95"
                    )]
                    let inner = (reach.clamp(0.05, 0.95) * 100.0).round() as u8;
                    slice.inner = Some(inner);
                }
            }
            _ => {}
        }
    }

    /// The ring painted, with the dead zone, the dividers, each slice's
    /// width and floor, and the stick.
    fn paint(
        &self,
        ui: &egui::Ui,
        canvas: Canvas,
        view: &View,
        picked: Option<usize>,
        deadzone: f32,
        stick: Option<(f32, f32)>,
    ) {
        let painter = ui.painter();
        let visuals = ui.visuals();
        painter.circle_filled(canvas.centre, canvas.outer, visuals.extreme_bg_color);
        super::wheeling::ring(
            painter,
            visuals,
            (
                canvas.centre,
                canvas.outer,
                canvas.hub,
                f32::midpoint(canvas.outer, canvas.hub),
            ),
            view,
            picked,
            deadzone,
        );
        painter.circle_filled(canvas.centre, canvas.hub, visuals.panel_fill);
        // The dead zone, dashed.
        let dead = canvas.hub + (canvas.outer - canvas.hub) * deadzone;
        let points: Vec<Pos2> = (0..=72)
            .map(|step| {
                #[expect(clippy::cast_precision_loss, reason = "72 steps")]
                let angle = step as f32 * 5.0;
                canvas.centre + vec2(angle.to_radians().sin(), -angle.to_radians().cos()) * dead
            })
            .collect();
        painter.extend(egui::Shape::dashed_line(
            &points,
            Stroke::new(1.0, visuals.weak_text_color()),
            4.0,
            4.0,
        ));
        let mark = visuals.selection.stroke.color;
        for (shown, seat) in view.seats.iter().enumerate() {
            if view.seats.len() > 1 {
                let held = self.held == Some(Held::Divider(shown));
                painter.circle_filled(
                    canvas.point(seat.start, 1.0),
                    if held { 5.0 } else { 3.5 },
                    mark,
                );
            }
            let slice = &view.slices[shown];
            let floor = slice
                .inner
                .map_or(deadzone, |inner| f32::from(inner) / 100.0);
            painter.circle_filled(canvas.point(seat.centre(), floor), 2.5, mark);
            let said = match slice.inner {
                Some(inner) => format!("{:.0}° · in {inner}%", seat.span),
                None => format!("{:.0}°", seat.span),
            };
            painter.text(
                canvas.point(seat.centre(), 1.0)
                    + (canvas.point(seat.centre(), 1.0) - canvas.centre).normalized() * 12.0,
                egui::Align2::CENTER_CENTER,
                said,
                egui::FontId::proportional(10.0),
                visuals.weak_text_color(),
            );
        }
        if let Some((x, y)) = stick {
            let tip = canvas.centre + vec2(x, -y) * canvas.outer;
            painter.line_segment(
                [canvas.centre, tip],
                Stroke::new(1.5, Color32::from_rgb(0xe0, 0x9a, 0x30)),
            );
            painter.circle_filled(tip, 4.0, Color32::from_rgb(0xe0, 0x9a, 0x30));
        }
    }
}

/// A click on the seat shown at `seat`: picked; a double click, into a
/// folder, or up by Back.
fn clicked(response: &egui::Response, view: &View, seat: Option<usize>, designed: &mut Designed) {
    let Some(shown) = seat else {
        return;
    };
    let place = view.real(shown);
    if response.double_clicked() {
        match place {
            Some(super::wheel::Place::Back) => designed.up = true,
            Some(super::wheel::Place::Real(_)) if view.slices[shown].back => designed.up = true,
            Some(super::wheel::Place::Real(at)) if view.slices[shown].is_folder() => {
                designed.into = Some(at);
            }
            _ => {}
        }
    } else if response.clicked()
        && let Some(super::wheel::Place::Real(at)) = place
    {
        designed.picked = Some(at);
    }
}

/// The ring of `ring` at the top or in a folder, as the wheel lays it out.
#[must_use]
pub(crate) fn view_of(ring: &[Slice], in_folder: bool, back_side: &str, start: f32) -> View {
    View::build(ring, in_folder, back_side, start)
}

#[cfg(test)]
mod tests {
    use super::super::wheel::lay_out;
    use super::*;

    fn leaf(label: &str) -> Slice {
        Slice {
            label: label.into(),
            command: label.into(),
            ..Slice::default()
        }
    }

    fn spans(ring: &[Slice]) -> Vec<f32> {
        ring.iter()
            .map(|slice| slice.span.unwrap_or(-1.0).round())
            .collect()
    }

    /// A divider dragged trades width between its two slices, every other
    /// keeping what it showed; never under the least.
    #[test]
    fn a_divider_trades_width() {
        let mut ring = vec![leaf("a"), leaf("b"), leaf("c"), leaf("d")];
        let view = view_of(&ring, false, "down", 0.0);
        // b runs 45 to 135; its divider with c, at 135, dragged to 180.
        assert!(drag_divider(&mut ring, &view, 2, 180.0));
        assert_eq!(spans(&ring), [90.0, 135.0, 45.0, 90.0]);
        let view = view_of(&ring, false, "down", 0.0);
        assert!(!drag_divider(&mut ring, &view, 2, 210.0), "c under 30");
        let lay: f32 = lay_out(
            &ring.iter().map(|slice| slice.span).collect::<Vec<_>>(),
            0.0,
        )
        .iter()
        .map(|seat| seat.span)
        .sum();
        assert!((lay - 360.0).abs() < 1e-3);
    }

    /// A slice cut where the click was, two joined back, one moved.
    #[test]
    fn slices_are_cut_joined_and_moved() {
        let mut ring = vec![leaf("a"), leaf("b")];
        let view = view_of(&ring, false, "down", 0.0);
        // b runs 90 to 270; cut at 180.
        assert_eq!(split(&mut ring, &view, 1, 180.0), Some(2));
        assert_eq!(spans(&ring), [180.0, 90.0, 90.0]);
        assert_eq!(ring[2].label, "new");
        let view = view_of(&ring, false, "down", 0.0);
        assert_eq!(split(&mut ring, &view, 1, 100.0), None, "too narrow a part");
        assert!(merge(&mut ring, &view, 2));
        assert_eq!(spans(&ring), [180.0, 180.0]);
        assert!(reorder(&mut ring, 0, 1));
        assert_eq!(ring[0].label, "b");
        let mut folders = vec![
            leaf("a"),
            Slice {
                slices: vec![leaf("x")],
                ..leaf("f")
            },
        ];
        let view = view_of(&folders, false, "down", 0.0);
        assert!(
            !merge(&mut folders, &view, 1),
            "a folder is not joined away"
        );
    }

    /// Even out, mirror and a folder's own Back.
    #[test]
    fn the_tools_change_the_ring() {
        let mut ring = vec![
            Slice {
                span: Some(90.0),
                ..leaf("a")
            },
            leaf("b"),
            leaf("c"),
        ];
        mirror(&mut ring);
        let labels: Vec<&str> = ring.iter().map(|slice| slice.label.as_str()).collect();
        assert_eq!(labels, ["a", "c", "b"]);
        even(&mut ring);
        assert!(ring.iter().all(|slice| slice.span.is_none()));
        toggle_back(&mut ring);
        assert!(ring.last().is_some_and(|slice| slice.back));
        toggle_back(&mut ring);
        assert!(ring.iter().all(|slice| !slice.back));
    }

    /// A folder turned turns its own ring alone: its turn kept from 0 to
    /// 360, none at 0, and the ring above it, and every other folder, as
    /// they were.
    #[test]
    fn a_folder_turns_alone() {
        let folder = |label: &str| Slice {
            slices: vec![leaf("x"), leaf("y")],
            ..leaf(label)
        };
        let mut whole = vec![folder("one"), folder("two"), leaf("c")];
        assert!(turn_folder(&mut whole, &[0], -15.0));
        assert_eq!(whole[0].start, Some(345.0));
        assert_eq!(whole[1].start, None, "the other folder");
        assert!(turn_folder(&mut whole, &[0], 15.0));
        assert_eq!(whole[0].start, None, "back at 0");
        assert!(
            !turn_folder(&mut whole, &[], 15.0),
            "the top is the wheel's"
        );
        assert!(!turn_folder(&mut whole, &[2, 0], 15.0), "no such folder");
    }

    /// Undo puts back the changes in turn, the last first.
    #[test]
    fn undo_puts_back_the_last_change() {
        let mut designer = Designer::default();
        let mut ring = vec![leaf("a")];
        designer.keep(&ring);
        ring.push(leaf("b"));
        designer.keep(&ring);
        designer.keep(&ring);
        ring.push(leaf("c"));
        assert!(designer.undo(&mut ring));
        assert_eq!(ring.len(), 2);
        assert!(designer.undo(&mut ring));
        assert_eq!(ring.len(), 1);
        assert!(!designer.undo(&mut ring));
    }
}
