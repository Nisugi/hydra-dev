//! The route travel shows (`.route2`), drawn over the map in the theme's
//! route colour: a line from room to room, from where you stand to the
//! goal, and a ring at the goal. A step Hydra does not walk yet is dashed.
//! Walking it, by hand or not, what is behind you is no longer drawn; at
//! the goal, nothing is.
//!
//! Blueprint: Cena's `cena-gui/src/widget/minimap.rs`, its `MapRoute`
//! drawing.

use egui::{Align2, FontId, Pos2, Rect, Shape, Stroke, Vec2, vec2};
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
    let (rooms, walked) = route.from(you);
    if rooms.len() < 2 {
        return;
    }
    let colour = theme::color(painter.ctx(), T::MapRoute);
    let width = (zoom * 0.35).clamp(2.0, 4.0);
    for (pair, walked) in rooms
        .windows(2)
        .zip(walked.iter().copied().chain(std::iter::repeat(false)))
    {
        let (Some(a), Some(b)) = (drawn_at(layers, pair[0]), drawn_at(layers, pair[1])) else {
            continue;
        };
        let points = [to_screen(a), to_screen(b)];
        if walked {
            painter.line_segment(points, Stroke::new(width, colour));
        } else {
            painter.extend(Shape::dashed_line(
                &points,
                Stroke::new(width, colour),
                6.0,
                3.0,
            ));
        }
    }
    let goal = rooms.last().copied();
    if let Some(at) = goal.and_then(|goal| drawn_at(layers, goal)) {
        let square = (zoom * 0.7).clamp(3.0, 10.0);
        painter.circle_stroke(to_screen(at), square * 0.9 + 4.0, Stroke::new(2.5, colour));
    }
    let steps = rooms.len() - 1;
    painter.text(
        rect.left_top() + vec2(6.0, 6.0),
        Align2::LEFT_TOP,
        format!(
            "To {}: {steps} step{}",
            goal.unwrap_or_default(),
            if steps == 1 { "" } else { "s" }
        ),
        FontId::proportional(11.0),
        colour,
    );
}
