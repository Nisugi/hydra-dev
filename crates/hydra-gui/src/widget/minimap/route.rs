//! The route travel shows (`.route2`), drawn over the map in the theme's
//! route colour: a line from room to room, from where you stand to the
//! goal, and a ring at the goal. Walking it, by hand or not, what is behind
//! you is no longer drawn; at the goal, nothing is.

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

/// `route` from `you` on, over `layers`, and how many steps are left in a
/// corner of `rect`.
pub(super) fn draw_route(
    painter: &egui::Painter,
    rect: Rect,
    layers: &[(&MapScene, Vec2)],
    route: &ShownRoute,
    you: u32,
    to_screen: &dyn Fn(Vec2) -> Pos2,
    zoom: f32,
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
