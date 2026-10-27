//! The minimap: the area the character is in, laid out by hydra-mapper's
//! engine (`hydra_map`), drawn in the theme's map colours and following
//! you, with the maps next door drawn dimmed beside it. Its route is in
//! [`route`]: what `.route2` shows. Aboard a ship it is the ocean's chart
//! ([`ocean`]).
//!
//! A pure painter over a [`MapScene`] and a camera kept in egui's memory
//! for the widget. The camera follows you, moving only when you leave a dead
//! zone in the middle of the view, or, kept centred on its page, with every
//! step; the wheel zooms about the pointer, a drag pans and stops the
//! following, and a double-click comes back to you. In a building, the
//! building is drawn opened on its area's sheet where its door was, the rest
//! dimmed, and the camera zooms in: two zooms, outside and in, each back to
//! its default at a door, and a glide between. Resetting to the default at a
//! door keeps the view predictable. Walking into a map drawn next door, the
//! view moves by where that map was drawn, so nothing jumps.
//!
//! Under the pointer, a room's card: its title, number, building and ways
//! out. Shift+click says the room in the story, and Ctrl+click its number
//! and title. A click on a room shows the way there (`.route2`, in a line),
//! and a click on the goal it rings walks it (`.go2`); a click on nothing
//! takes the way off (right-click is the window's menu). A way-in dot stands
//! for the place behind it. The zooms and how many maps out are the widget's
//! own page's ([`look`]). On the ocean's chart a click on a port shows the
//! course there (`.sail route`), and a click on the port the course rings
//! sails it (`.sail`).

use hydra_map::{EdgeKind, MapScene, MinimapView, NextDoor, SceneEdge};

use super::Clicked;
use crate::theme::{self, T};
use egui::{FontId, Id, Pos2, Rect, Sense, Shape, Stroke, Vec2, vec2};

/// Pixels a cell outdoors at first, and in a place, whose rooms are drawn
/// at half the streets' scale: zoomed in so they are no more crowded than
/// the streets are; and the least and most either may be zoomed to.
const ZOOM: f32 = 7.0;
const ZOOM_INSIDE: f32 = 16.0;
const ZOOM_RANGE: (f32, f32) = (2.0, 40.0);
/// Seconds a glide takes.
const GLIDE: f64 = 0.25;
/// How much of its colour what is outside the place you are in keeps.
const FADED: f32 = 0.35;
/// How far from the middle you may go, as a share of the view each way,
/// before the camera moves (24 x 16 of an 80 x 56 view).
const DEAD_ZONE: f32 = 0.3;

/// The camera, kept per widget between frames.
#[derive(Clone, Copy, Debug)]
struct Camera {
    /// The cell in the middle of the view.
    centre: Vec2,
    /// Pixels a cell.
    zoom: f32,
    /// Whether it follows you; a drag stops it until a double-click.
    follow: bool,
    /// The area it was last on: another area recentres.
    area: u64,
    /// Whether you were in a place: a door crossed zooms to the other
    /// side's default.
    inside: bool,
    /// A glide under way to `centre` and `zoom`: where it started, and
    /// when.
    glide: Option<(Vec2, f32, f64)>,
}

impl Camera {
    /// Where the view is this frame: part way along a glide, or where it
    /// is going.
    fn drawn(&self, now: f64) -> (Vec2, f32) {
        let Some((from, zoom, start)) = self.glide else {
            return (self.centre, self.zoom);
        };
        #[allow(clippy::cast_possible_truncation)]
        let t = (((now - start) / GLIDE).clamp(0.0, 1.0)) as f32;
        let eased = t * t * 2.0f32.mul_add(-t, 3.0);
        (
            from + (self.centre - from) * eased,
            zoom + (self.zoom - zoom) * eased,
        )
    }

    /// Glide from where the view is now to where it is going.
    fn glide_from(&mut self, drawn: (Vec2, f32), now: f64) {
        self.glide = Some((drawn.0, drawn.1, now));
    }
}

/// Draw `view` into all the space `ui` gives, and what a click on it asked
/// for; `own` is false on another character's minimap, which only shows.
pub(super) fn minimap(
    ui: &mut egui::Ui,
    view: Option<&MinimapView>,
    id: Id,
    own: bool,
    look: MinimapLook,
) -> Option<Clicked> {
    let size = ui.available_size().max(vec2(80.0, 60.0));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    let ground = theme::color(ui.ctx(), T::MapBackground);
    painter.rect_filled(rect, theme::corner(ui.ctx()), ground);
    if let ocean::Chart::Drawn(asked) = ocean::shown(ui, &response, rect, (id, look), view) {
        return asked.filter(|_| own);
    }
    let Some(MinimapView::Here {
        scene,
        room: you,
        next_door,
        route,
    }) = view
    else {
        let why = match view {
            Some(MinimapView::Waiting(why)) => why.as_str(),
            _ => "No map.",
        };
        waiting(&painter, rect, why);
        return None;
    };
    let (scene, you) = (scene.as_ref(), *you);
    let Some((here_cell, inside)) = whereabouts(scene, you) else {
        waiting(&painter, rect, "You are not on this area's map.");
        return None;
    };
    // The maps next door as many out as its page says.
    let next_door: Vec<NextDoor> = next_door
        .iter()
        .filter(|n| n.ring <= look.maps_out)
        .cloned()
        .collect();
    let next_door = next_door.as_slice();
    let default = if inside.is_some() {
        look.inside
    } else {
        look.outside
    };
    let camera = aimed(
        ui,
        id,
        &response,
        rect,
        (scene, next_door),
        here_cell,
        (inside.is_some(), default, look.centred),
    );
    let now = ui.input(|i| i.time);
    let (centre, zoom) = camera.drawn(now);
    if camera.glide.is_some_and(|(.., start)| now - start < GLIDE) {
        ui.ctx().request_repaint();
    }

    let to_screen = |p: Vec2| rect.center() + (p - centre) * zoom;
    // The maps next door first, dimmed, under this one.
    let mut layers: Vec<(&MapScene, Vec2)> = vec![(scene, Vec2::ZERO)];
    layers.extend(
        next_door
            .iter()
            .map(|n| (n.scene.as_ref(), vec2(n.offset.0, n.offset.1))),
    );
    let square = (zoom * 0.7).clamp(3.0, 10.0);
    for &(next, offset) in &layers[1..] {
        let moved = |p: Vec2| to_screen(p + offset);
        draw_lines(&painter, rect, next, &moved, zoom, &|_| FADED);
        draw_rooms(&painter, rect, next, &moved, zoom, &|_| FADED);
        marks::draw_marks(&painter, rect, next, &moved, zoom, &|_| FADED);
    }
    // In a place, the rest of the sheet dimmed; outdoors, everything.
    let fade = |building: Option<usize>| {
        if inside.is_none() || building == inside {
            1.0
        } else {
            FADED
        }
    };
    draw_lines(&painter, rect, scene, &to_screen, zoom, &fade);
    draw_rooms(&painter, rect, scene, &to_screen, zoom, &fade);
    marks::draw_marks(&painter, rect, scene, &to_screen, zoom, &fade);
    marks::draw_labels(&painter, rect, scene, &to_screen, zoom, &fade);
    if let Some(route) = route {
        route::draw_route(
            &painter,
            rect,
            &layers,
            route,
            you,
            &to_screen,
            (zoom, look.flow),
        );
    }
    painter.circle_stroke(
        to_screen(here_cell),
        square * 0.9 + 3.0,
        Stroke::new(2.5, theme::color(ui.ctx(), T::MapYou)),
    );
    let from_screen = |p: Pos2| centre + (p - rect.center()) / zoom;
    let reach = (square * 0.9 + 3.0) / zoom;
    let pointed = |at: Pos2| hit(&layers, from_screen(at), reach);
    let goal = route::goal(route.as_deref(), you);
    pointer(ui, &response, &layers, &pointed, (own, goal))
}

/// The card for the room under the pointer, on anyone's minimap; and, on
/// the character's `own`, what a click asked, `goal` the room the way shown
/// rings.
fn pointer(
    ui: &egui::Ui,
    response: &egui::Response,
    layers: &[(&MapScene, Vec2)],
    pointed: &dyn Fn(Pos2) -> Option<u32>,
    (own, goal): (bool, Option<u32>),
) -> Option<Clicked> {
    marks::hover(ui, response, pointed, layers);
    if !own {
        return None;
    }
    let at = response.interact_pointer_pos().and_then(pointed);
    clicked(ui, response, at, goal)
}

/// One sheet's lines, each as dim as `fade` says for the building it is
/// in; those `rect` shows no part of are left undrawn.
pub(crate) fn draw_lines(
    painter: &egui::Painter,
    rect: Rect,
    scene: &MapScene,
    to_screen: &dyn Fn(Vec2) -> Pos2,
    zoom: f32,
    fade: &dyn Fn(Option<usize>) -> f32,
) {
    let colours = (
        theme::color(painter.ctx(), T::MapLine),
        theme::color(painter.ctx(), T::MapConnector),
    );
    let shown = rect.expand(zoom * 2.0 + 20.0);
    for edge in &scene.edges {
        let points: Vec<Pos2> = edge
            .path
            .iter()
            .map(|&(x, y)| to_screen(vec2(x, y)))
            .collect();
        if !shows_any(shown, &points) {
            continue;
        }
        draw_edge(painter, edge, points, colours, zoom, fade(edge.building));
    }
}

/// Whether `rect` shows any part of the line through `points`: a point in
/// it, or a stretch across it.
fn shows_any(rect: Rect, points: &[Pos2]) -> bool {
    points.iter().any(|p| rect.contains(*p))
        || points.windows(2).any(|pair| {
            let line = Rect::from_two_pos(pair[0], pair[1]);
            rect.intersects(line)
        })
}

/// One sheet's rooms and way-in dots, over its lines.
pub(crate) fn draw_rooms(
    painter: &egui::Painter,
    rect: Rect,
    scene: &MapScene,
    to_screen: &dyn Fn(Vec2) -> Pos2,
    zoom: f32,
    fade: &dyn Fn(Option<usize>) -> f32,
) {
    let square = (zoom * 0.7).clamp(3.0, 10.0);
    let (fill, edge) = (
        theme::color(painter.ctx(), T::MapRoom),
        theme::color(painter.ctx(), T::MapRoomEdge),
    );
    let shown = rect.expand(square);
    for room in &scene.rooms {
        let at = to_screen(cell(room.cell));
        if shown.contains(at) {
            let f = fade(room.building);
            painter.rect(
                Rect::from_center_size(at, Vec2::splat(square)),
                1.4,
                fill.gamma_multiply(f),
                Stroke::new(1.0, edge.gamma_multiply(f)),
                egui::StrokeKind::Inside,
            );
        }
    }
    draw_doors(painter, scene, to_screen, zoom, fade(None));
}

/// The camera for this frame, kept for the next: a new area recentres at
/// once; a door crossed, into a place or out, glides to that side's default
/// zoom; following you glides along, keeping you `centred` or within the
/// dead zone; the wheel and a drag steer it.
fn aimed(
    ui: &egui::Ui,
    id: Id,
    response: &egui::Response,
    rect: Rect,
    (scene, next_door): (&MapScene, &[NextDoor]),
    here: Vec2,
    (inside, default, centred): (bool, f32, bool),
) -> Camera {
    let now = ui.input(|i| i.time);
    // A place is opened on its area's sheet: its sheet is named for the
    // area and the place (`area@room`), and is the same area.
    let area_of =
        |scene: &MapScene| egui::util::hash(scene.area.split('@').next().unwrap_or(&scene.area));
    let area = area_of(scene);
    let fresh = Camera {
        centre: here,
        zoom: default,
        follow: true,
        area,
        inside,
        glide: None,
    };
    let mut camera = ui.data(|d| d.get_temp::<Camera>(id)).unwrap_or(fresh);
    // Into a map that was drawn next door: the view moves by where that
    // map was drawn, so nothing jumps.
    let crossed = next_door
        .iter()
        .find(|n| area_of(&n.scene) == camera.area)
        .map(|n| vec2(n.offset.0, n.offset.1));
    if camera.area != area {
        match crossed {
            Some(shift) => {
                camera.area = area;
                camera.centre += shift;
                camera.glide = camera
                    .glide
                    .map(|(from, zoom, start)| (from + shift, zoom, start));
            }
            None => camera = fresh,
        }
    }
    if camera.inside != inside {
        let was = camera.drawn(now);
        camera = Camera {
            glide: None,
            ..fresh
        };
        camera.glide_from(was, now);
    }
    let before = (camera.centre, camera.zoom);
    steer(ui, response, rect, &mut camera);
    if (camera.centre, camera.zoom) != before {
        // Steered by hand: no glide to fight it.
        camera.glide = None;
    } else if camera.follow {
        let was = camera.drawn(now);
        let dead_zone = if centred { 0.0 } else { DEAD_ZONE };
        keep_in_view(&mut camera, here, rect.size(), dead_zone);
        if camera.centre != before.0 {
            camera.glide_from(was, now);
        }
    }
    ui.data_mut(|d| d.insert_temp(id, camera));
    camera
}

/// How long a click waits for a second, which would make it the
/// double-click that comes back to you: in seconds.
const DOUBLE_CLICK: f64 = 0.3;

/// A click held until no second one came: what it asks, and when.
#[derive(Clone)]
struct Held {
    at: f64,
    asks: Option<Clicked>,
}

/// What a click on the room `pointed` at asks, once [`DOUBLE_CLICK`] has
/// passed with no second click: a double-click comes back to you, and
/// neither of its clicks is a click of its own -- or the first, on the
/// room the way shown rings, would walk there.
fn clicked(
    ui: &egui::Ui,
    response: &egui::Response,
    pointed: Option<u32>,
    goal: Option<u32>,
) -> Option<Clicked> {
    let id = response.id.with("held click");
    let now = ui.input(|i| i.time);
    if response.double_clicked() {
        ui.data_mut(|d| d.remove::<Held>(id));
        return None;
    }
    let wait = std::time::Duration::from_secs_f64(DOUBLE_CLICK);
    if response.clicked() {
        let asks = click_asks(ui, pointed, goal);
        ui.data_mut(|d| d.insert_temp(id, Held { at: now, asks }));
        ui.ctx().request_repaint_after(wait);
        return None;
    }
    let held = ui.data(|d| d.get_temp::<Held>(id))?;
    if now - held.at < DOUBLE_CLICK {
        ui.ctx().request_repaint_after(wait);
        return None;
    }
    ui.data_mut(|d| d.remove::<Held>(id));
    held.asks
}

/// What a click on the room `pointed` at asks, as the modifiers held say:
/// Shift, the room in the story; Ctrl, its number and title. A plain one
/// shows the way there, or walks it on the `goal` the way shown rings; on
/// nothing, it takes the way shown off.
fn click_asks(ui: &egui::Ui, pointed: Option<u32>, goal: Option<u32>) -> Option<Clicked> {
    let modifiers = ui.input(|i| i.modifiers);
    match pointed {
        Some(id) if modifiers.shift => Some(Clicked::Room { id, brief: false }),
        Some(id) if modifiers.command => Some(Clicked::Room { id, brief: true }),
        _ if modifiers.any() => None,
        Some(id) if goal == Some(id) => Some(Clicked::Command(format!("go2 {id}"))),
        Some(id) => Some(Clicked::Command(format!("route2 {id} --brief"))),
        None if goal.is_some() => Some(Clicked::Command("route2 clear".to_owned())),
        None => None,
    }
}

/// The room drawn nearest `at` within `reach` cells on any of `layers`
/// (each sheet and where it is drawn), or the room behind the way-in dot
/// there.
pub(crate) fn hit(layers: &[(&MapScene, Vec2)], at: Vec2, reach: f32) -> Option<u32> {
    layers
        .iter()
        .flat_map(|&(scene, offset)| {
            let rooms = scene
                .rooms
                .iter()
                .map(move |r| (r.id, cell(r.cell) + offset));
            let doors = scene
                .doors
                .iter()
                .map(move |d| (d.inside, vec2(d.at.0, d.at.1) + offset));
            rooms.chain(doors)
        })
        .map(|(id, p)| (id, (p - at).length()))
        .filter(|&(_, d)| d <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
}

/// Where you are drawn, and the building you are in: your room, or, for a
/// room the layout draws only as dots at the rooms it is entered from (the
/// Issenflow's current), the first of those dots.
fn whereabouts(scene: &MapScene, you: u32) -> Option<(Vec2, Option<usize>)> {
    if let Some(here) = scene.room(you) {
        return Some((cell(here.cell), here.building));
    }
    let door = scene.doors.iter().find(|d| d.inside == you)?;
    Some((vec2(door.at.0, door.at.1), None))
}

/// Wheel zoom about the pointer, drag to pan, double-click back to you.
fn steer(ui: &egui::Ui, response: &egui::Response, rect: Rect, camera: &mut Camera) {
    if response.dragged() {
        camera.centre -= response.drag_delta() / camera.zoom;
        camera.follow = false;
    }
    if response.double_clicked() {
        camera.follow = true;
    }
    if response.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            let pointer = ui.input(|i| i.pointer.hover_pos()).unwrap_or(rect.center());
            let before = camera.centre + (pointer - rect.center()) / camera.zoom;
            camera.zoom = (camera.zoom * (scroll / 200.0).exp()).clamp(ZOOM_RANGE.0, ZOOM_RANGE.1);
            camera.centre = before - (pointer - rect.center()) / camera.zoom;
        }
    }
}

/// Move the camera only as far as keeps `you` within the middle of a view
/// of `size`.
fn keep_in_view(camera: &mut Camera, you: Vec2, size: Vec2, dead_zone: f32) {
    let half = size / camera.zoom * dead_zone;
    let off = you - camera.centre;
    if off.x.abs() > half.x {
        camera.centre.x += off.x - half.x * off.x.signum();
    }
    if off.y.abs() > half.y {
        camera.centre.y += off.y - half.y * off.y.signum();
    }
}

/// `edge` drawn through `points`, its screen path, in the line and
/// connector `colours`, as dim as `fade`.
fn draw_edge(
    painter: &egui::Painter,
    edge: &SceneEdge,
    points: Vec<Pos2>,
    colours: (egui::Color32, egui::Color32),
    zoom: f32,
    fade: f32,
) {
    let (line, connector) = (
        colours.0.gamma_multiply(fade),
        colours.1.gamma_multiply(fade),
    );
    match edge.kind {
        EdgeKind::Directional => {
            painter.add(Shape::line(points, Stroke::new(1.35, line)));
        }
        EdgeKind::Connector => {
            painter.extend(Shape::dashed_line(
                &points,
                Stroke::new(1.0, line.gamma_multiply(0.7)),
                5.0,
                4.0,
            ));
        }
        EdgeKind::Stub => {
            // A short mark out of each end toward the other.
            let (Some(&a), Some(&b)) = (points.first(), points.last()) else {
                return;
            };
            let length = (a.distance(b) * 0.2).min(15.0).min(zoom * 2.0);
            let toward = (b - a).normalized() * length;
            let stroke = Stroke::new(1.0, connector.gamma_multiply(1.6));
            painter.extend(Shape::dashed_line(&[a, a + toward], stroke, 3.0, 2.0));
            painter.extend(Shape::dashed_line(&[b, b - toward], stroke, 3.0, 2.0));
        }
    }
}

fn draw_doors(
    painter: &egui::Painter,
    scene: &MapScene,
    to_screen: &dyn Fn(Vec2) -> Pos2,
    zoom: f32,
    fade: f32,
) {
    let colour = theme::color(painter.ctx(), T::MapDoor).gamma_multiply(fade);
    for door in &scene.doors {
        let at = to_screen(vec2(door.at.0, door.at.1));
        let r = if door.named { 3.5 } else { 2.2 } * (zoom / ZOOM).clamp(0.6, 1.6);
        painter.circle_filled(at, r, colour);
        if door.named {
            painter.text(
                at + vec2(r + 3.0, 0.0),
                egui::Align2::LEFT_CENTER,
                &door.place,
                FontId::proportional(11.0),
                colour,
            );
        }
    }
}

pub(crate) fn waiting(painter: &egui::Painter, rect: Rect, why: &str) {
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        why,
        FontId::proportional(12.0),
        theme::color(painter.ctx(), T::MapMuted),
    );
}

#[allow(clippy::cast_precision_loss)]
pub(crate) fn cell((x, y): (i32, i32)) -> Vec2 {
    vec2(x as f32, y as f32)
}

pub(crate) mod look;
mod marks;

pub(crate) use marks::{KINDS as MARK_KINDS, draw_labels, draw_marks, hover as draw_hover};
mod ocean;
mod route;
#[cfg(test)]
pub(crate) mod tests;

pub(crate) use look::MinimapLook;
