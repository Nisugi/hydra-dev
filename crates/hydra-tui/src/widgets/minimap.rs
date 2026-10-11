//! The minimap: the area the character is in, laid out (`hydra_map`), drawn
//! in braille dots -- each cell of the terminal two dots across and four
//! down -- and centred on the character's room, following it.
//!
//! The rooms are dots, the lines between them the ways out (a way with no
//! direction dashed), the character's room a block in its own colour, and
//! the way travel shows (`.route2`) drawn over them in the route's colour.
//! The maps next door are drawn faint beside it. `+` and `-` along the top
//! zoom in and out; a building's rooms are drawn at twice the streets'
//! scale, as they are laid out at half it. Aboard a ship it says where the
//! ship is, its heading and its wheel.
//!
//! The map is loaded once for every terminal, on a thread of its own the
//! first time a minimap is drawn, and every area then laid out on the
//! spare cores; until then the widget says it is loading.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Once, OnceLock};

use hydra_map::{Atlas, EdgeKind, Follower, Map, MapScene, MinimapView, Sailing};
use hydra_ui::theme::Token;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use super::{PRESS, Seen, State, line};
use crate::hits::{Hits, Target};
use crate::text::Piece;
use crate::theme::Colors;

/// The map and its areas, or why there is none.
type Ready = Result<(Arc<Map>, Arc<Atlas>), String>;

/// Dots a cell of the map's sheet outdoors, at the zoom of its own.
const SCALE: f32 = 1.5;

/// How much each step of zoom multiplies the scale by.
const STEP: f32 = 1.5;

/// The least and the most steps of zoom from its own.
const ZOOMS: (i8, i8) = (-3, 4);

/// What a dot is, by what is drawn over what: the faintest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    /// A map next door's.
    NextDoor,
    /// A way out.
    Line,
    /// A way out with no direction.
    Connector,
    /// A room.
    Room,
    /// The way travel shows.
    Route,
    /// The character's room.
    You,
}

impl Rank {
    /// The palette's token it is drawn in.
    const fn token(self) -> Token {
        match self {
            Self::NextDoor => Token::MapMuted,
            Self::Line => Token::MapLine,
            Self::Connector => Token::MapConnector,
            Self::Room => Token::MapRoom,
            Self::Route => Token::MapRoute,
            Self::You => Token::MapYou,
        }
    }
}

/// The map, loaded the first time it is asked for, its areas' layouts kept
/// in the data folder `data`: `None` while it loads.
fn loaded(data: &Path) -> Option<&'static Ready> {
    static READY: OnceLock<Ready> = OnceLock::new();
    static ASKED: Once = Once::new();
    if let Some(ready) = READY.get() {
        return Some(ready);
    }
    ASKED.call_once(|| {
        let data = data.to_owned();
        let started = std::thread::Builder::new()
            .name("tui-map".to_owned())
            .spawn(move || {
                let loaded = hydra_mem::part(hydra_mem::Part::Map, || {
                    hydra_map::shared().clone().map(|loaded| {
                        // The player's corrections laid over the map before
                        // it is laid out.
                        let overrides = hydra_map::Overrides::load(&data);
                        let map = Arc::new(overrides.applied(&loaded.map));
                        let atlas = Atlas::start(&map, &loaded.hash, &data);
                        (map, atlas)
                    })
                });
                let _ = READY.set(loaded);
            });
        if let Err(why) = started {
            let _ = READY.set(Err(format!("the map could not be loaded: {why}")));
        }
    });
    READY.get()
}

/// The step of zoom after `zoom`, in or out, within its bounds.
pub(super) fn zoomed(zoom: i8, inward: bool) -> i8 {
    let next = if inward { zoom + 1 } else { zoom - 1 };
    next.clamp(ZOOMS.0, ZOOMS.1)
}

/// Draw the minimap of the character `seen` draws, followed by its
/// follower in `followers`, zoomed as `state` keeps it.
pub(super) fn draw(
    buf: &mut Buffer,
    area: Rect,
    (seen, hits): (&Seen<'_>, &mut Hits),
    (state, followers): (&mut State, &mut HashMap<String, Follower>),
) {
    let colors = seen.colors;
    let Some((_, data)) = seen.seated else {
        return line(buf, area, &[Piece::new("No map here.", colors.muted())]);
    };
    let key = seen.key().unwrap_or_default();
    let view = match (loaded(data), seen.snapshot) {
        (None, _) => MinimapView::Waiting("The map is loading…".to_owned()),
        (Some(Err(why)), _) => MinimapView::Waiting(format!("No map: {why}.")),
        (Some(Ok(_)), None) => MinimapView::Waiting("Where you are is not known yet.".to_owned()),
        (Some(Ok((map, atlas))), Some(snapshot)) => {
            followers
                .entry(key.clone())
                .or_default()
                .view(map, atlas, &snapshot.state)
        }
    };
    drawn(
        buf,
        area,
        (&with_route(view, &key), state.zoom),
        (seen, hits),
    );
}

/// `view` with the way travel shows on it, or the course.
fn with_route(view: MinimapView, key: &str) -> MinimapView {
    match view {
        MinimapView::Here {
            scene,
            room,
            next_door,
            ..
        } => MinimapView::Here {
            scene,
            room,
            next_door,
            route: hydra_map::shown_route(key),
        },
        MinimapView::Ocean {
            sailing,
            heading,
            wheel,
            deck,
            ..
        } => MinimapView::Ocean {
            sailing,
            heading,
            wheel,
            deck,
            course: hydra_map::shown_course(key),
        },
        waiting @ MinimapView::Waiting(_) => waiting,
    }
}

/// Draw `view` in `area`, zoomed `zoom` steps from its own; the zoom's
/// buttons along the top.
fn drawn(
    buf: &mut Buffer,
    area: Rect,
    (view, zoom): (&MinimapView, i8),
    (seen, hits): (&Seen<'_>, &mut Hits),
) {
    let colors = seen.colors;
    match view {
        MinimapView::Waiting(why) => {
            let mut state = State::default();
            super::rows(
                buf,
                area,
                &[super::note(why.clone(), colors)],
                (seen, hits),
                &mut state,
            );
        }
        MinimapView::Ocean {
            sailing,
            heading,
            wheel,
            course,
            ..
        } => {
            let said = at_sea(*sailing, *heading, wheel.as_deref(), course.as_deref());
            let rows: Vec<super::Row> = said
                .into_iter()
                .map(|text| vec![super::word(text, colors.canvas())])
                .collect();
            let mut state = State::default();
            super::rows(buf, area, &rows, (seen, hits), &mut state);
        }
        MinimapView::Here {
            scene,
            room,
            next_door,
            route,
        } => {
            let inside = scene
                .room(*room)
                .is_some_and(|here| here.building.is_some());
            let mut scale = SCALE * STEP.powi(i32::from(zoom));
            if inside {
                scale *= 2.0;
            }
            let mut dots = Dots::new(area.width, area.height);
            let centre = scene.room(*room).map_or((0.0, 0.0), |here| cell(here.cell));
            let middle = (f32::from(area.width), f32::from(area.height) * 2.0);
            let place = |(x, y): (f32, f32)| {
                (
                    (x - centre.0).mul_add(scale, middle.0),
                    (y - centre.1).mul_add(scale, middle.1),
                )
            };
            for door in next_door.iter().filter(|door| door.ring == 1) {
                let moved = |(x, y): (f32, f32)| place((x + door.offset.0, y + door.offset.1));
                sheet(&mut dots, &door.scene, &moved, (scale, true));
            }
            sheet(&mut dots, scene, &place, (scale, false));
            if let Some(route) = route {
                let rooms: Vec<(f32, f32)> = route
                    .from(*room)
                    .iter()
                    .filter_map(|id| scene.room(*id))
                    .map(|on| place(cell(on.cell)))
                    .collect();
                for pair in rooms.windows(2) {
                    dots.line(pair[0], pair[1], (Rank::Route, false));
                }
            }
            let you = place(centre);
            dots.block(you, 1, Rank::You);
            dots.draw(buf, area, colors);
            title_and_zoom(
                buf,
                area,
                (scene.room(*room).map(|here| here.title.as_str()), colors),
                hits,
            );
        }
    }
}

/// The room's title along the top, and the zoom's buttons at its right.
fn title_and_zoom(
    buf: &mut Buffer,
    area: Rect,
    (title, colors): (Option<&str>, &Colors),
    hits: &mut Hits,
) {
    if area.height < 3 || area.width < 8 {
        return;
    }
    let style = colors.muted();
    let zoom = " - + ";
    let right = area.x + area.width - 5;
    if let Some(title) = title {
        buf.set_stringn(area.x, area.y, title, usize::from(area.width - 6), style);
    }
    buf.set_string(right, area.y, zoom, colors.text(Token::Accent));
    hits.add(
        Rect::new(right, area.y, 2, 1),
        Target::Button(format!("{PRESS}zoom:out")),
    );
    hits.add(
        Rect::new(right + 2, area.y, 3, 1),
        Target::Button(format!("{PRESS}zoom:in")),
    );
}

/// `scene`'s lines and rooms as dots, each point placed by `place`, `faint`
/// for a map next door.
fn sheet(
    dots: &mut Dots,
    scene: &MapScene,
    place: &dyn Fn((f32, f32)) -> (f32, f32),
    (scale, faint): (f32, bool),
) {
    for edge in &scene.edges {
        let (rank, dashed) = match (faint, edge.kind) {
            (false, EdgeKind::Directional) => (Rank::Line, false),
            (false, EdgeKind::Connector) => (Rank::Connector, true),
            (true, _) | (false, EdgeKind::Stub) => (Rank::NextDoor, false),
        };
        for pair in edge.path.windows(2) {
            dots.line(place(pair[0]), place(pair[1]), (rank, dashed));
        }
    }
    let rank = if faint { Rank::NextDoor } else { Rank::Room };
    let size = u8::from(scale >= 2.5);
    for room in &scene.rooms {
        dots.block(place(cell(room.cell)), size, rank);
    }
}

/// What the minimap says aboard a ship: where it is, its heading, its
/// wheel, and the course shown.
fn at_sea(
    sailing: Sailing,
    heading: Option<hydra_map::Heading>,
    wheel: Option<&str>,
    course: Option<&hydra_map::ShownCourse>,
) -> Vec<String> {
    let port_named = |uid: i64| {
        hydra_map::ocean()
            .as_ref()
            .ok()
            .and_then(|ocean| ocean.port_at(uid))
            .map(|port| port.name.clone())
    };
    let mut said = vec![match sailing {
        Sailing::Ashore => "Ashore.".to_owned(),
        Sailing::Docked { port } => match port.and_then(port_named) {
            Some(name) => format!("Docked at {name}."),
            None => "Docked.".to_owned(),
        },
        Sailing::At { room, stated } => {
            let near = port_named(room).map_or_else(String::new, |name| format!(", off {name}"));
            let how = if stated { "" } else { ", reckoned" };
            format!("At sea: room {room}{near}{how}.")
        }
        Sailing::Lost => "At sea, and nothing says where.".to_owned(),
    }];
    if let Some(heading) = heading {
        said.push(format!(
            "Heading {}.",
            format!("{heading:?}").to_lowercase()
        ));
    }
    if let Some(wheel) = wheel {
        said.push(format!("The wheel is turned {wheel}."));
    }
    if let Some(course) = course {
        let left = match sailing {
            Sailing::At { room, .. } => course.from(room).len(),
            _ => course.rooms.len(),
        };
        said.push(format!(
            "Course for {}: {} room{} to go.",
            course.port,
            left.saturating_sub(1),
            if left == 2 { "" } else { "s" }
        ));
    }
    said
}

/// A picture in braille dots: each cell two dots across and four down,
/// each dot what is drawn there, the cell in the colour of its highest.
#[derive(Debug)]
pub(crate) struct Dots {
    /// Dots across and down.
    width: usize,
    height: usize,
    /// Each dot, by row: what is drawn there, if anything.
    drawn: Vec<Option<Rank>>,
}

/// Each dot's bit in its cell's braille character, by its column and row.
const BITS: [[u8; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];

impl Dots {
    /// A picture filling `columns` by `rows` cells.
    fn new(columns: u16, rows: u16) -> Self {
        let (width, height) = (usize::from(columns) * 2, usize::from(rows) * 4);
        Self {
            width,
            height,
            drawn: vec![None; width * height],
        }
    }

    /// The dot at `x`, `y` drawn as `rank`, unless something above it is
    /// drawn there already; off the picture, nothing.
    fn put(&mut self, x: i64, y: i64, rank: Rank) {
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
            return;
        };
        if x >= self.width || y >= self.height {
            return;
        }
        let dot = &mut self.drawn[y * self.width + x];
        if dot.is_none_or(|was| was < rank) {
            *dot = Some(rank);
        }
    }

    /// A line from `from` to `to`, a dot at each step along it; every other
    /// dot left out when `dashed`.
    fn line(&mut self, from: (f32, f32), to: (f32, f32), (rank, dashed): (Rank, bool)) {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let steps = dx.abs().max(dy.abs()).ceil().clamp(1.0, 4096.0);
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped to 1-4096 above"
        )]
        let count = steps as u32;
        for at in 0..=count {
            if dashed && at % 2 == 1 {
                continue;
            }
            #[allow(clippy::cast_precision_loss, reason = "a step of at most 4096")]
            let along = at as f32 / steps;
            self.put(
                round(dx.mul_add(along, from.0)),
                round(dy.mul_add(along, from.1)),
                rank,
            );
        }
    }

    /// A square of dots about `at`, `size` dots out each way: a dot alone
    /// at size 0.
    fn block(&mut self, at: (f32, f32), size: u8, rank: Rank) {
        let (x, y) = (round(at.0), round(at.1));
        let size = i64::from(size);
        for row in y - size..=y + size {
            for col in x - size..=x + size {
                self.put(col, row, rank);
            }
        }
    }

    /// The picture drawn into `area`: each cell's braille character in the
    /// colour of the highest drawn in it; a cell with nothing drawn left as
    /// it is.
    fn draw(&self, buf: &mut Buffer, area: Rect, colors: &Colors) {
        let ground = colors.color(Token::Canvas);
        for row in 0..usize::from(area.height) {
            for col in 0..usize::from(area.width) {
                let mut bits = 0u8;
                let mut top: Option<Rank> = None;
                for (dx, column) in BITS.iter().enumerate() {
                    for (dy, bit) in column.iter().enumerate() {
                        let (x, y) = (col * 2 + dx, row * 4 + dy);
                        if let Some(rank) = self.drawn.get(y * self.width + x).copied().flatten() {
                            bits |= bit;
                            top = top.max(Some(rank));
                        }
                    }
                }
                let Some(top) = top else {
                    continue;
                };
                let glyph = char::from_u32(0x2800 + u32::from(bits)).unwrap_or(' ');
                let (x, y) = (
                    area.x + u16::try_from(col).unwrap_or(0),
                    area.y + u16::try_from(row).unwrap_or(0),
                );
                let colour: Color = colors.color(top.token());
                buf[(x, y)]
                    .set_char(glyph)
                    .set_style(Style::new().fg(colour).bg(ground));
            }
        }
    }
}

/// A cell of the map's sheet as a point.
#[allow(
    clippy::cast_precision_loss,
    reason = "a sheet's cells are a few thousand at most"
)]
fn cell((x, y): (i32, i32)) -> (f32, f32) {
    (x as f32, y as f32)
}

/// `value` to the nearest whole dot.
fn round(value: f32) -> i64 {
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a dot's place, far inside an i64 once clamped"
    )]
    let whole = value.round().clamp(-1.0e9, 1.0e9) as i64;
    whole
}

/// The braille characters a line drawn from `from` to `to`, in dots, makes
/// in a picture `columns` by `rows` cells: each row of cells as text.
#[cfg(test)]
fn braille_line(from: (f32, f32), to: (f32, f32), (columns, rows): (u16, u16)) -> Vec<String> {
    let mut dots = Dots::new(columns, rows);
    dots.line(from, to, (Rank::Line, false));
    let area = Rect::new(0, 0, columns, rows);
    let mut buf = Buffer::empty(area);
    dots.draw(&mut buf, area, &Colors::default());
    (0..rows)
        .map(|y| {
            (0..columns)
                .map(|x| buf[(x, y)].symbol().to_owned())
                .collect::<String>()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use hydra_map::{SceneEdge, SceneRoom};
    use hydra_ui::Story;

    use super::*;
    use crate::widgets::tests::seen_of;

    /// A line across fills the dots it passes, two to a cell across; one
    /// down, four to a cell.
    #[test]
    fn a_line_is_drawn_in_braille_dots() {
        assert_eq!(braille_line((0.0, 0.0), (3.0, 0.0), (2, 1)), ["⠉⠉"]);
        assert_eq!(braille_line((0.0, 0.0), (0.0, 3.0), (1, 1)), ["⡇"]);
        assert_eq!(braille_line((0.0, 0.0), (3.0, 3.0), (2, 1)), ["⠑⢄"]);
        let dashed = {
            let mut dots = Dots::new(2, 1);
            dots.line((0.0, 0.0), (3.0, 0.0), (Rank::Line, true));
            dots.drawn.iter().filter(|dot| dot.is_some()).count()
        };
        assert_eq!(dashed, 2, "every other dot");
    }

    /// What is drawn above takes its cell's colour: the character's room
    /// over a line through it.
    #[test]
    fn the_highest_drawn_colours_its_cell() {
        let mut dots = Dots::new(1, 1);
        dots.line((0.0, 0.0), (1.0, 3.0), (Rank::Line, false));
        dots.put(1, 3, Rank::You);
        let area = Rect::new(0, 0, 1, 1);
        let mut buf = Buffer::empty(area);
        let colors = Colors::default();
        dots.draw(&mut buf, area, &colors);
        assert_eq!(buf[(0, 0)].fg, colors.color(Token::MapYou));
    }

    /// Two rooms joined, the character in one: drawn centred on it, its
    /// room in its own colour, the zoom's buttons along the top.
    #[test]
    fn a_scene_is_drawn_about_the_character() {
        let room = |id: u32, cell: (i32, i32)| SceneRoom {
            id,
            cell,
            title: format!("[Room {id}]"),
            building: None,
            paths: String::new(),
            marks: Vec::new(),
        };
        let scene = MapScene {
            area: "town".to_owned(),
            rooms: vec![room(1, (0, 0)), room(2, (4, 0))],
            edges: vec![SceneEdge {
                a: 1,
                b: 2,
                kind: EdgeKind::Directional,
                path: vec![(0.0, 0.0), (4.0, 0.0)],
                label: None,
                building: None,
            }],
            ..MapScene::default()
        };
        let view = MinimapView::Here {
            scene: Arc::new(scene),
            room: 1,
            next_door: Vec::new(),
            route: None,
        };
        let story = Story::default();
        let colors = Colors::default();
        let seen = seen_of(&story, None, &colors);
        let area = Rect::new(0, 0, 20, 6);
        let mut buf = Buffer::empty(area);
        let mut hits = Hits::default();
        drawn(&mut buf, area, (&view, 0), (&seen, &mut hits));
        let middle = (area.width / 2, area.height / 2);
        assert_eq!(buf[middle].fg, colors.color(Token::MapYou));
        assert!(
            (middle.0 + 1..area.width)
                .any(|x| buf[(x, middle.1)].fg == colors.color(Token::MapLine)),
            "the way east"
        );
        assert!(crate::widgets::tests::row_text(&buf, 0).starts_with("[Room 1]"));
        assert_eq!(
            hits.at(area.width - 2, 0),
            Some(&Target::Button(format!("{PRESS}zoom:in")))
        );
        assert_eq!(zoomed(0, true), 1);
        assert_eq!(zoomed(ZOOMS.1, true), ZOOMS.1, "no further");
    }

    /// Waiting, it says why; at sea, where the ship is.
    #[test]
    fn waiting_and_at_sea_are_said() {
        let story = Story::default();
        let colors = Colors::default();
        let seen = seen_of(&story, None, &colors);
        let area = Rect::new(0, 0, 30, 2);
        let mut buf = Buffer::empty(area);
        let waiting = MinimapView::Waiting("The map is loading…".to_owned());
        drawn(&mut buf, area, (&waiting, 0), (&seen, &mut Hits::default()));
        assert_eq!(
            crate::widgets::tests::row_text(&buf, 0),
            "The map is loading…"
        );
        let said = at_sea(
            Sailing::Lost,
            Some(hydra_map::Heading::North),
            Some("to the south"),
            None,
        );
        assert_eq!(
            said,
            [
                "At sea, and nothing says where.",
                "Heading north.",
                "The wheel is turned to the south."
            ]
        );
    }
}
