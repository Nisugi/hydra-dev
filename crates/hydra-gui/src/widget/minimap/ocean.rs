//! The minimap aboard a ship: the ocean's chart, the ship on it, and the
//! deck plan small in a corner.
//!
//! The chart is the whole ocean, a room a cell, drawn from
//! [`hydra_map::ocean`]: each room a dot, a line to each room a heading
//! leads to when that room is the next cell that way, each port ringed and
//! named, each sea named over its middle. The ship is ringed where it is
//! ([`Sailing`]), with a tick the way it last moved; in port the ring is on
//! the port. A ring drawn broken is a place reckoned from the ship's moves,
//! not one the game stated. A course travel shows (`.sail`) is drawn from
//! the ship on, and said at the top: where the wheel is turned, the rooms
//! left, and the heading to
//! hold next.
//!
//! The camera is the minimap's own kind, kept apart from the land map's:
//! it follows the ship, the wheel zooms, a drag pans, a double-click comes
//! back. A click on a port asks for its course to be shown, and a click on
//! the port the course shown rings asks for it to be sailed.

use std::sync::{Arc, OnceLock};

use egui::{FontId, Id, Pos2, Rect, Shape, Stroke, Vec2, vec2};
use hydra_map::{Heading, MapScene, MinimapView, Ocean, OceanRoom, Sailing, ShownCourse};

use super::super::Clicked;
use super::{Camera, DEAD_ZONE, GLIDE, cell, draw_lines, draw_rooms, keep_in_view, steer, waiting};
use crate::theme::{self, T};

/// Pixels an ocean cell at first.
const ZOOM: f32 = 16.0;
/// The deck plan's corner: its share of the view's width, and the most
/// pixels it takes each way.
const DECK_SHARE: f32 = 0.4;
const DECK_MOST: Vec2 = vec2(150.0, 110.0);
/// Below this many pixels a cell, the seas are named and the ports are not.
const NAMES_PORTS_FROM: f32 = 6.0;

/// What the minimap draws aboard.
struct Aboard<'a> {
    /// Where the ship is.
    sailing: Sailing,
    /// The way it last moved.
    heading: Option<Heading>,
    /// Where the wheel is turned, as the game put it.
    wheel: Option<&'a str>,
    /// The deck plan, and the room of it the character is in.
    deck: Option<(&'a Arc<MapScene>, u32)>,
    /// The course shown.
    course: Option<&'a ShownCourse>,
    /// Whether marks run along it.
    flow: bool,
}

/// Each sea's name and the middle of its rooms, worked out once.
fn seas(ocean: &Ocean) -> &'static [(String, Vec2)] {
    static SEAS: OnceLock<Vec<(String, Vec2)>> = OnceLock::new();
    SEAS.get_or_init(|| {
        let mut sums: std::collections::BTreeMap<&str, (Vec2, f32)> =
            std::collections::BTreeMap::new();
        for room in ocean.rooms() {
            let (sum, count) = sums.entry(room.sea.as_str()).or_default();
            *sum += cell(room.cell);
            *count += 1.0;
        }
        sums.into_iter()
            .map(|(sea, (sum, count))| (sea.to_owned(), sum / count.max(1.0)))
            .collect()
    })
}

/// Whether the chart was drawn.
pub(super) enum Chart {
    /// The view is not the one aboard a ship: nothing was drawn.
    NotAboard,
    /// It was, and this is what a click on it asked for.
    Drawn(Option<Clicked>),
}

/// Draw `view` when it is the view aboard a ship.
pub(super) fn shown(
    ui: &egui::Ui,
    response: &egui::Response,
    rect: Rect,
    (id, look): (Id, super::MinimapLook),
    view: Option<&MinimapView>,
) -> Chart {
    let Some(MinimapView::Ocean {
        sailing,
        heading,
        wheel,
        deck,
        course,
    }) = view
    else {
        return Chart::NotAboard;
    };
    let aboard = Aboard {
        sailing: *sailing,
        heading: *heading,
        wheel: wheel.as_deref(),
        deck: deck.as_ref().map(|(scene, room)| (scene, *room)),
        course: course.as_deref(),
        flow: look.flow,
    };
    Chart::Drawn(draw(ui, response, rect, id, &aboard))
}

/// Draw the chart into `rect`, already filled with the map's ground.
fn draw(
    ui: &egui::Ui,
    response: &egui::Response,
    rect: Rect,
    id: Id,
    aboard: &Aboard<'_>,
) -> Option<Clicked> {
    let painter = ui.painter_at(rect);
    let ocean = match hydra_map::ocean() {
        Ok(ocean) => ocean,
        Err(why) => {
            waiting(&painter, rect, &format!("No ocean chart: {why}."));
            return None;
        }
    };
    let (ship, stated) = match aboard.sailing {
        Sailing::At { room, stated } => (ocean.room(room), stated),
        Sailing::Docked { port } => (port.and_then(|port| ocean.room(port)), true),
        Sailing::Ashore | Sailing::Lost => (None, false),
    };
    // Until the ship is found, the first port's waters.
    let home = ocean
        .ports()
        .first()
        .and_then(|port| ocean.room(port.uid))
        .map_or(Vec2::ZERO, |room| cell(room.cell));
    let camera = aimed(
        ui,
        id.with("ocean"),
        response,
        rect,
        ship.map(|at| cell(at.cell)),
        home,
    );
    let now = ui.input(|i| i.time);
    let (centre, zoom) = camera.drawn(now);
    if camera.glide.is_some_and(|(.., start)| now - start < GLIDE) {
        ui.ctx().request_repaint();
    }
    let to_screen = |p: Vec2| rect.center() + (p - centre) * zoom;
    draw_water(&painter, rect, ocean, &to_screen, zoom);
    draw_names(&painter, rect, ocean, &to_screen, zoom);
    let ahead = aboard.course.map(|course| {
        let how = (zoom, aboard.flow);
        draw_course(&painter, (rect, ocean), course, ship, &to_screen, how)
    });
    if let Some(at) = ship {
        draw_ship(&painter, to_screen(cell(at.cell)), zoom, stated, aboard);
    }
    let note = match aboard.sailing {
        Sailing::Lost => Some("The ship's place is not known.".to_owned()),
        Sailing::Docked { port } => Some(port.and_then(|port| ocean.port_at(port)).map_or_else(
            || "In port.".to_owned(),
            |port| format!("In port: {}.", port.name),
        )),
        Sailing::At { .. } | Sailing::Ashore => ahead.flatten(),
    };
    // The wheel first: it is what the player turns.
    let wheel = aboard
        .wheel
        .filter(|_| !matches!(aboard.sailing, Sailing::Docked { .. }))
        .map(|wheel| format!("Wheel {wheel}."));
    let note = match (wheel, note) {
        (Some(wheel), Some(note)) => Some(format!("{wheel} {note}")),
        (wheel, note) => wheel.or(note),
    };
    if let Some(note) = note {
        // On the map's ground, so the water under it does not show through.
        let muted = theme::color(ui.ctx(), T::MapMuted);
        let words = painter.layout_no_wrap(note, FontId::proportional(11.0), muted);
        let at = rect.left_top() + vec2(4.0, 4.0);
        let backing = Rect::from_min_size(at, words.size() + vec2(8.0, 4.0));
        let ground = theme::color(ui.ctx(), T::MapBackground);
        painter.rect_filled(backing, theme::corner(ui.ctx()), ground);
        painter.galley(at + vec2(4.0, 2.0), words, muted);
    }
    let from_screen = |p: Pos2| centre + (p - rect.center()) / zoom;
    let pointed = hover(ui, response, ocean, &from_screen);
    if let Some((scene, room)) = aboard.deck {
        draw_deck(ui, rect, scene, room);
    }
    // A click on a room: its course shown, or sailed when it is shown. A
    // port by its name; any other room by its number, where the anchor
    // is dropped.
    let room = pointed?;
    let plain = response.clicked() && !response.double_clicked();
    if !plain || ui.input(|i| i.modifiers.any()) {
        return None;
    }
    let name = ocean
        .port_at(room)
        .map_or_else(|| room.to_string(), |port| port.name.clone());
    let shown = aboard.course.is_some_and(|course| course.port == name);
    Some(Clicked::Command(if shown {
        format!("sail {name}")
    } else {
        format!("sail route {name}")
    }))
}

/// The camera for this frame, kept for the next: on the ship, following it.
fn aimed(
    ui: &egui::Ui,
    id: Id,
    response: &egui::Response,
    rect: Rect,
    ship: Option<Vec2>,
    home: Vec2,
) -> Camera {
    let now = ui.input(|i| i.time);
    let kept = ui.data(|d| d.get_temp::<Camera>(id));
    let mut camera = kept.unwrap_or(Camera {
        centre: ship.unwrap_or(home),
        zoom: ZOOM,
        follow: true,
        area: 0,
        inside: false,
        glide: None,
    });
    let before = (camera.centre, camera.zoom);
    steer(ui, response, rect, &mut camera);
    if (camera.centre, camera.zoom) != before {
        camera.glide = None;
    } else if camera.follow
        && let Some(ship) = ship
    {
        let was = camera.drawn(now);
        keep_in_view(&mut camera, ship, rect.size(), DEAD_ZONE);
        if camera.centre != before.0 {
            camera.glide_from(was, now);
        }
    }
    ui.data_mut(|d| d.insert_temp(id, camera));
    camera
}

/// The rooms and the open water between them.
fn draw_water(
    painter: &egui::Painter,
    rect: Rect,
    ocean: &Ocean,
    to_screen: &dyn Fn(Vec2) -> Pos2,
    zoom: f32,
) {
    let line = Stroke::new(
        1.0,
        theme::color(painter.ctx(), T::MapLine).gamma_multiply(0.6),
    );
    let room_colour = theme::color(painter.ctx(), T::MapRoom);
    let edge = theme::color(painter.ctx(), T::MapRoomEdge);
    let dot = (zoom * 0.22).clamp(1.2, 4.5);
    let seen = rect.expand(zoom);
    for room in ocean.rooms() {
        let at = to_screen(cell(room.cell));
        if !seen.contains(at) {
            continue;
        }
        // Each link once: the four headings that lead east or south.
        for heading in [
            Heading::East,
            Heading::Southeast,
            Heading::South,
            Heading::Southwest,
        ] {
            if let Some(there) = neighbour(ocean, room, heading) {
                painter.line_segment([at, to_screen(cell(there.cell))], line);
            }
        }
    }
    for room in ocean.rooms() {
        let at = to_screen(cell(room.cell));
        if seen.contains(at) {
            painter.circle(at, dot, room_colour, Stroke::new(0.8, edge));
        }
    }
}

/// The room `heading` leads to from `room`, when it is the next cell that
/// way: a heading that leads anywhere else is not a line on the chart.
fn neighbour<'a>(ocean: &'a Ocean, room: &OceanRoom, heading: Heading) -> Option<&'a OceanRoom> {
    let (dx, dy) = heading.step();
    let next = (room.cell.0 + dx, room.cell.1 + dy);
    let there = room
        .toward(heading)
        .and_then(|uid| ocean.room(uid))
        .filter(|there| there.cell == next);
    // A link told from the far side only is one too.
    there.or_else(|| {
        ocean
            .at(next)
            .filter(|there| there.toward(heading.back()) == Some(room.uid))
    })
}

/// The seas' names, and the ports ringed and named.
fn draw_names(
    painter: &egui::Painter,
    rect: Rect,
    ocean: &Ocean,
    to_screen: &dyn Fn(Vec2) -> Pos2,
    zoom: f32,
) {
    // Each name on a patch of the map's ground, so the water does not
    // run through its letters; and none over another: a name that would
    // land on one placed before it moves down until it is clear.
    let muted = theme::color(painter.ctx(), T::MapMuted);
    let ground = theme::color(painter.ctx(), T::MapBackground);
    let font = FontId::proportional((zoom * 0.9).clamp(10.0, 15.0));
    let mut placed: Vec<Rect> = Vec::new();
    for (sea, middle) in seas(ocean) {
        let at = to_screen(*middle);
        if !rect.expand(60.0).contains(at) {
            continue;
        }
        let words = painter.layout_no_wrap(sea.clone(), font.clone(), muted);
        let size = words.size() + vec2(8.0, 2.0);
        let mut backing = Rect::from_center_size(at, size);
        for _ in 0..8 {
            match placed.iter().find(|taken| taken.intersects(backing)) {
                Some(taken) => {
                    backing = backing.translate(vec2(0.0, taken.max.y - backing.min.y + 2.0));
                }
                None => break,
            }
        }
        placed.push(backing);
        painter.rect_filled(
            backing,
            theme::corner(painter.ctx()),
            ground.gamma_multiply(0.85),
        );
        painter.galley(backing.min + vec2(4.0, 1.0), words, muted);
    }
    let door = theme::color(painter.ctx(), T::MapDoor);
    for port in ocean.ports() {
        let Some(room) = ocean.room(port.uid) else {
            continue;
        };
        let at = to_screen(cell(room.cell));
        if !rect.expand(zoom).contains(at) {
            continue;
        }
        let r = (zoom * 0.4).clamp(3.0, 7.0);
        painter.circle_filled(at, r, door);
        if zoom >= NAMES_PORTS_FROM {
            painter.text(
                at + vec2(r + 3.0, 0.0),
                egui::Align2::LEFT_CENTER,
                &port.name,
                FontId::proportional(11.0),
                door,
            );
        }
    }
}

/// The course from the ship on, in the route's colour: a line room to
/// room and a ring on the port. What it says of it: the rooms left, and
/// the heading to hold next and for how many rooms.
fn draw_course(
    painter: &egui::Painter,
    (rect, ocean): (Rect, &Ocean),
    course: &ShownCourse,
    ship: Option<&OceanRoom>,
    to_screen: &dyn Fn(Vec2) -> Pos2,
    (zoom, flow): (f32, bool),
) -> Option<String> {
    let rooms = ship.map_or(course.rooms.as_slice(), |ship| course.from(ship.uid));
    let cells: Vec<(i32, i32)> = rooms
        .iter()
        .filter_map(|uid| ocean.room(*uid))
        .map(|room| room.cell)
        .collect();
    if cells.len() < 2 {
        return None;
    }
    let colour = theme::color(painter.ctx(), T::MapRoute);
    let width = (zoom * 0.2).clamp(2.0, 4.0);
    let points: Vec<Pos2> = cells.iter().map(|at| to_screen(cell(*at))).collect();
    painter.add(Shape::line(points.clone(), Stroke::new(width, colour)));
    if flow {
        super::route::draw_flow(painter, rect, &points, colour, width);
    }
    if let Some(port) = points.last() {
        painter.circle_stroke(
            *port,
            (zoom * 0.4).clamp(3.0, 7.0) + 4.0,
            Stroke::new(2.5, colour),
        );
    }
    // The first run: the heading out of the first room, held while it lasts.
    let step = |pair: &[(i32, i32)]| (pair[1].0 - pair[0].0, pair[1].1 - pair[0].1);
    let first = cells.windows(2).next().map(step)?;
    let run = cells
        .windows(2)
        .take_while(|pair| step(pair) == first)
        .count();
    let left = cells.len() - 1;
    let rooms_word = |count: usize| if count == 1 { "room" } else { "rooms" };
    let hold = Heading::ALL
        .into_iter()
        .find(|heading| heading.step() == first)
        .map_or_else(String::new, |heading| {
            format!(" Hold {} for {run}.", heading.word())
        });
    Some(format!(
        "To {}: {left} {}.{hold}",
        course.port,
        rooms_word(left)
    ))
}

/// The ship: a ring, broken when its place is reckoned, and a tick the way
/// it last moved.
fn draw_ship(painter: &egui::Painter, at: Pos2, zoom: f32, stated: bool, aboard: &Aboard<'_>) {
    let you = theme::color(painter.ctx(), T::MapYou);
    let r = (zoom * 0.45).clamp(5.0, 11.0);
    let stroke = Stroke::new(2.5, you);
    if stated {
        painter.circle_stroke(at, r, stroke);
    } else {
        let around: Vec<Pos2> = (0..=24u8)
            .map(|step| {
                let angle = f32::from(step) / 24.0 * std::f32::consts::TAU;
                at + vec2(angle.cos(), angle.sin()) * r
            })
            .collect();
        painter.extend(Shape::dashed_line(&around, stroke, 4.0, 3.0));
    }
    let at_sea = matches!(aboard.sailing, Sailing::At { .. });
    if let Some(heading) = aboard.heading.filter(|_| at_sea) {
        let (dx, dy) = heading.step();
        #[allow(clippy::cast_precision_loss)]
        let way = vec2(dx as f32, dy as f32).normalized();
        painter.line_segment([at + way * r, at + way * (r + r * 0.9)], stroke);
    }
}

/// The card for the ocean room under the pointer: its sea, its number, and
/// its port; not while a button is down or let go, or the click would land
/// on it. The room pointed at, card or none.
fn hover(
    ui: &egui::Ui,
    response: &egui::Response,
    ocean: &Ocean,
    from_screen: &dyn Fn(Pos2) -> Vec2,
) -> Option<i64> {
    let pressing = ui.input(|i| i.pointer.any_down() || i.pointer.any_released());
    let room = response
        .hover_pos()
        .or_else(|| response.interact_pointer_pos())
        .map(from_screen)
        .and_then(|at| {
            #[allow(clippy::cast_possible_truncation)]
            let nearest = (at.x.round() as i32, at.y.round() as i32);
            ocean
                .at(nearest)
                .filter(|room| (cell(room.cell) - at).length() <= 0.45)
        })?;
    if pressing {
        return Some(room.uid);
    }
    let mut lines = vec![
        format!("{}, {}", room.sea, room.ocean),
        room.uid.to_string(),
    ];
    if let Some(port) = ocean.port_at(room.uid) {
        lines.insert(0, format!("Port: {}", port.name));
    }
    response.clone().on_hover_ui_at_pointer(|ui| {
        for line in lines {
            ui.add(egui::Label::new(line).selectable(false));
        }
    });
    Some(room.uid)
}

/// The deck plan, fitted into the view's lower right corner, the room the
/// character is in ringed.
fn draw_deck(ui: &egui::Ui, rect: Rect, scene: &MapScene, you: u32) {
    let Some(first) = scene.rooms.first() else {
        return;
    };
    let size = vec2(rect.width() * DECK_SHARE, rect.height() * DECK_SHARE).min(DECK_MOST);
    let corner = Rect::from_min_size(rect.right_bottom() - size - vec2(4.0, 4.0), size);
    let painter = ui.painter_at(corner);
    let ground = theme::color(ui.ctx(), T::MapBackground);
    let edge = theme::color(ui.ctx(), T::MapRoomEdge);
    painter.rect(
        corner,
        theme::corner(ui.ctx()),
        ground,
        Stroke::new(1.0, edge.gamma_multiply(0.6)),
        egui::StrokeKind::Inside,
    );
    let (mut least, mut most) = (cell(first.cell), cell(first.cell));
    for room in &scene.rooms {
        least = least.min(cell(room.cell));
        most = most.max(cell(room.cell));
    }
    let span = (most - least).max(vec2(1.0, 1.0));
    let room_for = (corner.size() - vec2(28.0, 28.0)).max(vec2(8.0, 8.0));
    let zoom = (room_for.x / span.x).min(room_for.y / span.y).min(12.0);
    let middle = (least + most) / 2.0;
    let to_screen = |p: Vec2| corner.center() + (p - middle) * zoom;
    draw_lines(&painter, corner, scene, &to_screen, zoom, &|_| 1.0);
    draw_rooms(&painter, corner, scene, &to_screen, zoom, &|_| 1.0);
    if let Some(here) = scene.room(you) {
        let square = (zoom * 0.7).clamp(3.0, 10.0);
        painter.circle_stroke(
            to_screen(cell(here.cell)),
            square * 0.9 + 2.0,
            Stroke::new(2.0, theme::color(ui.ctx(), T::MapYou)),
        );
    }
}
