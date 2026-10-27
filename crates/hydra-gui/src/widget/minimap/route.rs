//! The route travel shows (`.route2`), drawn over the map in the theme's
//! route colour: a line from room to room, from where you stand to the
//! goal, and a ring at the goal. Walking it, by hand or not, what is behind
//! you is no longer drawn; at the goal, nothing is. Marks run along it the
//! way it goes, when the minimap's page has them on.

use egui::{FontId, Pos2, Rect, Stroke, Vec2, vec2};
use hydra_map::{MapScene, ShownRoute};

use crate::theme::{self, T};

/// Where room `id` is drawn on any of `layers`: its square, or the way-in
/// dot that stands for it.
pub(super) fn drawn_at(layers: &[(&MapScene, Vec2)], id: u32) -> Option<Vec2> {
    layers.iter().find_map(|&(scene, offset)| {
        if let Some(room) = scene.room(id) {
            return Some(super::cell(room.cell) + offset);
        }
        let door = scene.doors.iter().find(|door| door.inside == id)?;
        Some(vec2(door.at.0, door.at.1) + offset)
    })
}

/// The room `route` rings from `you`: none once you are there.
pub(super) fn goal(route: Option<&ShownRoute>, you: u32) -> Option<u32> {
    match route?.from(you) {
        [_, .., goal] => Some(*goal),
        _ => None,
    }
}

/// Pixels between one mark and the next along a route, and pixels a second
/// they run.
const FLOW_GAP: f32 = 26.0;
const FLOW_SPEED: f32 = 34.0;

/// How often the marks are drawn again as they run: thirty times a second,
/// a pixel or so of movement each, rather than every frame the window can
/// draw.
const FLOW_FRAME: std::time::Duration = std::time::Duration::from_millis(33);

/// Marks running along the line through `along`, the way it goes: a small
/// arrowhead every [`FLOW_GAP`] pixels, each moving toward the end. Drawn
/// only where `rect` shows it, and the map asked to draw again, so they
/// keep moving.
pub(super) fn draw_flow(
    painter: &egui::Painter,
    rect: Rect,
    along: &[Pos2],
    colour: egui::Color32,
    width: f32,
) {
    if along.len() < 2 {
        return;
    }
    #[allow(clippy::cast_possible_truncation)]
    let now = painter.ctx().input(|i| i.time) as f32;
    let size = width + 3.5;
    let stroke = Stroke::new((width * 0.6).max(1.5), colour);
    for (tip, way) in flow_marks(along, (now * FLOW_SPEED) % FLOW_GAP) {
        if rect.contains(tip) {
            let back = tip - way * size;
            let across = vec2(-way.y, way.x);
            painter.line_segment([back + across * size, tip], stroke);
            painter.line_segment([back - across * size, tip], stroke);
        }
    }
    painter.ctx().request_repaint_after(FLOW_FRAME);
}

/// Where each mark is on the line through `along`, and the way the line
/// runs there: one every [`FLOW_GAP`] pixels, the first `lead` pixels from
/// the start, measured along the whole line and not each stretch of it.
fn flow_marks(along: &[Pos2], lead: f32) -> Vec<(Pos2, Vec2)> {
    let mut marks = Vec::new();
    let mut due = lead;
    for pair in along.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let length = from.distance(to);
        if length <= f32::EPSILON {
            continue;
        }
        let way = (to - from) / length;
        while due <= length {
            marks.push((from + way * due, way));
            due += FLOW_GAP;
        }
        due -= length;
    }
    marks
}

/// `route` from `you` on, over `layers`, and how many steps are left in a
/// corner of `rect`.
pub(super) fn draw_route(
    painter: &egui::Painter,
    rect: Rect,
    layers: &[(&MapScene, Vec2)],
    route: &ShownRoute,
    you: u32,
    to_screen: &dyn Fn(Vec2) -> Pos2,
    (zoom, flow): (f32, bool),
) {
    let rooms = route.from(you);
    if rooms.len() < 2 {
        return;
    }
    let colour = theme::color(painter.ctx(), T::MapRoute);
    let width = (zoom * 0.35).clamp(2.0, 4.0);
    for pair in rooms.windows(2) {
        let (Some(a), Some(b)) = (drawn_at(layers, pair[0]), drawn_at(layers, pair[1])) else {
            continue;
        };
        painter.line_segment([to_screen(a), to_screen(b)], Stroke::new(width, colour));
    }
    if flow {
        // Only along the line: where a room of the route is not drawn the
        // line stops, and the marks stop with it rather than cut across.
        let mut along: Vec<Pos2> = Vec::new();
        for room in rooms {
            if let Some(at) = drawn_at(layers, *room) {
                along.push(to_screen(at));
            } else {
                draw_flow(painter, rect, &along, colour, width);
                along.clear();
            }
        }
        draw_flow(painter, rect, &along, colour, width);
    }
    let goal = rooms.last().copied();
    if let Some(at) = goal.and_then(|goal| drawn_at(layers, goal)) {
        let square = (zoom * 0.7).clamp(3.0, 10.0);
        painter.circle_stroke(to_screen(at), square * 0.9 + 4.0, Stroke::new(2.5, colour));
    }
    let steps = rooms.len() - 1;
    let said = format!(
        "To {}: {steps} step{}",
        goal.unwrap_or_default(),
        if steps == 1 { "" } else { "s" }
    );
    // On the map's ground, so the rooms under it do not show through.
    let words = painter.layout_no_wrap(said, FontId::proportional(11.0), colour);
    let at = rect.left_top() + vec2(4.0, 4.0);
    let backing = Rect::from_min_size(at, words.size() + vec2(8.0, 4.0));
    let ground = theme::color(painter.ctx(), T::MapBackground);
    painter.rect_filled(backing, theme::corner(painter.ctx()), ground);
    painter.galley(at + vec2(4.0, 2.0), words, colour);
}

#[cfg(test)]
mod tests {
    use egui::pos2;

    use super::*;

    /// Along a line that turns a corner, the marks keep their spacing round
    /// it and each points the way its stretch runs.
    #[test]
    fn marks_keep_their_spacing_round_a_corner() {
        let along = [pos2(0.0, 0.0), pos2(40.0, 0.0), pos2(40.0, 40.0)];
        let marks = flow_marks(&along, 10.0);
        let tips: Vec<Pos2> = marks.iter().map(|(tip, _)| *tip).collect();
        // 10 and 36 along the first stretch; 62 is 22 down the second.
        assert_eq!(tips, [pos2(10.0, 0.0), pos2(36.0, 0.0), pos2(40.0, 22.0)]);
        assert_eq!(marks[0].1, vec2(1.0, 0.0));
        assert_eq!(marks[2].1, vec2(0.0, 1.0));
        // A moment later every mark is further on, and none is lost.
        let later = flow_marks(&along, 15.0);
        assert_eq!(later.len(), 3);
        assert_eq!(later[0].0, pos2(15.0, 0.0));
        assert!(flow_marks(&along[..1], 0.0).is_empty());
    }
}
