//! The Survey window: the map a survey (`hydra-survey`) is making, drawn
//! from its run file as the file grows, so the rooms appear as they are
//! walked into.
//!
//! A run file is read back through the disk reader once a second and its
//! records made into a picture: each room where its grid position puts
//! it, a room reached by no direction set beside the room it came from
//! in the first free slot, every edge walked drawn once in the direction
//! it was walked, the exits still to try as stubs, a refused exit as a
//! stub with a cross, and the room the character last entered marked.
//! A hover on a room tells its title, its uid, what LOCATION guessed, and
//! what splash, the cast and forage sense found there.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use egui::{Pos2, Sense, Stroke, Vec2, vec2};
use hydra_survey::graph::{Graph, place, step};
use hydra_survey::log::{Body, EdgeResult, Happening, Record, read};
use hydra_survey::probes;

use crate::theme::{self, T};
use crate::widget::minimap;

/// Pixels per grid step at the start.
const ZOOM: f32 = 28.0;
const ZOOM_RANGE: (f32, f32) = (6.0, 90.0);

/// The window's own state.
#[derive(Debug, Default)]
pub(crate) struct Surveyor {
    /// Its window is open.
    pub(crate) open: bool,
    /// The run file shown; none, the newest.
    chosen: Option<PathBuf>,
    /// Where the view is and how close, kept between frames.
    camera: Option<(Vec2, f32)>,
    /// The character's room is kept in view as it moves.
    follow: bool,
}

impl Surveyor {
    /// Draw the window's content: the runs to pick from, and the picture
    /// of the one chosen.
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, data: &Path) {
        let runs = runs(&data.join("survey"));
        egui::Panel::left(egui::Id::new("surveyor-runs"))
            .default_size(240.0)
            .show(ui, |ui| self.runs(ui, &runs));
        let chosen = self.chosen.clone().or_else(|| runs.first().cloned());
        egui::CentralPanel::default().show(ui, |ui| {
            let Some(path) = chosen else {
                ui.centered_and_justified(|ui| {
                    ui.weak("No survey yet: .survey start on a character begins one.");
                });
                return;
            };
            let picture = crate::disk::Disk::hydras()
                .kept(
                    &format!("survey:{}", path.display()),
                    &path,
                    Some(&crate::repaint(ui.ctx())),
                    move |path| {
                        read(path)
                            .ok()
                            .map(|records| Picture::from_records(&records))
                    },
                )
                .map(|(_, picture)| picture);
            match picture {
                Some(picture) => self.sheet(ui, &picture),
                None => {
                    ui.centered_and_justified(|ui| ui.weak("Reading the run."));
                }
            }
        });
    }

    /// The runs there are, newest first, and what to keep in view.
    fn runs(&mut self, ui: &mut egui::Ui, runs: &[PathBuf]) {
        ui.heading("Survey");
        ui.add_space(4.0);
        ui.checkbox(&mut self.follow, "Follow the character");
        ui.add_space(8.0);
        ui.label("Runs");
        egui::ScrollArea::vertical()
            .id_salt("surveyor-run-list")
            .show(ui, |ui| {
                if runs.is_empty() {
                    ui.weak("None yet.");
                }
                for (i, path) in runs.iter().enumerate() {
                    let name = path
                        .file_stem()
                        .and_then(|name| name.to_str())
                        .unwrap_or_default()
                        .trim_start_matches("survey-");
                    let chosen = match &self.chosen {
                        Some(chosen) => chosen == path,
                        None => i == 0,
                    };
                    if ui.selectable_label(chosen, name).clicked() {
                        self.chosen = Some(path.clone());
                        self.camera = None;
                    }
                }
            });
    }

    /// The picture, panned by a drag and zoomed by the wheel.
    fn sheet(&mut self, ui: &mut egui::Ui, picture: &Picture) {
        let size = ui.available_size().max(vec2(80.0, 60.0));
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        painter.rect_filled(
            rect,
            theme::corner(ui.ctx()),
            theme::color(ui.ctx(), T::MapBackground),
        );
        if picture.rooms.is_empty() {
            minimap::waiting(&painter, rect, "No rooms yet.");
            return;
        }
        let (mut centre, mut zoom) = self.camera.unwrap_or_else(|| (picture.middle(), ZOOM));
        if self.follow
            && let Some(here) = &picture.here
            && let Some(room) = picture.rooms.get(here)
        {
            centre = room.at;
        }
        if response.dragged() {
            centre -= response.drag_delta() / zoom;
            self.follow = false;
        }
        if let Some(pointer) = response.hover_pos() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                let before = centre + (pointer - rect.center()) / zoom;
                zoom = (zoom * (scroll / 200.0).exp()).clamp(ZOOM_RANGE.0, ZOOM_RANGE.1);
                centre = before - (pointer - rect.center()) / zoom;
            }
        }
        self.camera = Some((centre, zoom));
        let to_screen = |p: Vec2| rect.center() + (p - centre) * zoom;
        let half = (zoom * 0.28).clamp(2.5, 14.0);

        draw_edges(ui.ctx(), &painter, picture, &to_screen, half);
        let hovered = draw_rooms(ui.ctx(), &painter, &response, picture, &to_screen, half);
        if let Some(room) = hovered {
            response.clone().on_hover_text(room.hover_text());
        }
        // The tally, in a corner.
        painter.text(
            rect.left_top() + vec2(8.0, 6.0),
            egui::Align2::LEFT_TOP,
            format!(
                "{} rooms, {} edges, {} exits left{}",
                picture.rooms.len(),
                picture.edges.len(),
                picture.untried,
                if picture.done { ", done" } else { "" }
            ),
            egui::FontId::proportional(12.0),
            theme::color(ui.ctx(), T::Muted),
        );
    }
}

/// A grid coordinate as drawn: small integers, exact in an f32.
#[expect(clippy::cast_precision_loss, reason = "grid coordinates are small")]
fn grid(n: i32) -> f32 {
    n as f32
}

/// The edges walked, each once, the way it was walked, and the exits
/// still to try and the refused as stubs.
fn draw_edges(
    ctx: &egui::Context,
    painter: &egui::Painter,
    picture: &Picture,
    to_screen: &dyn Fn(Vec2) -> Pos2,
    half: f32,
) {
    let line = theme::color(ctx, T::MapLine);
    let muted = theme::color(ctx, T::MapMuted);
    let accent = theme::color(ctx, T::Accent);
    // The edges walked.
    for (from, to) in &picture.edges {
        if let (Some(a), Some(b)) = (picture.rooms.get(from), picture.rooms.get(to)) {
            let (p, q) = (to_screen(a.at), to_screen(b.at));
            painter.line_segment([p, q], Stroke::new(1.2, line));
            if from != to {
                arrow_head(painter, p, q, half, line);
            }
        }
    }
    // The exits still to try, and the refused, as stubs.
    for room in picture.rooms.values() {
        let centre = to_screen(room.at);
        for (i, (cmd, refused)) in room.stubs.iter().enumerate() {
            let dir = step(cmd).map_or_else(
                || {
                    let angle = grid(i32::try_from(i).unwrap_or(0)).mul_add(0.9, 0.4);
                    vec2(angle.cos(), angle.sin())
                },
                |[x, y, _]| vec2(grid(x), grid(y)).normalized(),
            );
            let end = centre + dir * half * 2.4;
            let colour = if *refused { muted } else { accent };
            painter.line_segment([centre + dir * half, end], Stroke::new(1.5, colour));
            if *refused {
                let c = half * 0.35;
                painter.line_segment(
                    [end + vec2(-c, -c), end + vec2(c, c)],
                    Stroke::new(1.2, muted),
                );
                painter.line_segment(
                    [end + vec2(-c, c), end + vec2(c, -c)],
                    Stroke::new(1.2, muted),
                );
            }
        }
    }
}

/// The rooms; the one under the pointer.
fn draw_rooms<'a>(
    ctx: &egui::Context,
    painter: &egui::Painter,
    response: &egui::Response,
    picture: &'a Picture,
    to_screen: &dyn Fn(Vec2) -> Pos2,
    half: f32,
) -> Option<&'a Drawn> {
    let mut hovered: Option<&Drawn> = None;
    for room in picture.rooms.values() {
        let at = to_screen(room.at);
        let square = egui::Rect::from_center_size(at, Vec2::splat(half * 2.0));
        let fill = if picture.here.as_deref() == Some(room.sid.as_str()) {
            theme::color(ctx, T::MapYou)
        } else if room.guessed {
            theme::color(ctx, T::MapConnector)
        } else {
            theme::color(ctx, T::MapRoom)
        };
        painter.rect(
            square,
            half * 0.3,
            fill,
            Stroke::new(1.0, theme::color(ctx, T::MapRoomEdge)),
            egui::StrokeKind::Middle,
        );
        if room.z != 0 {
            painter.text(
                at,
                egui::Align2::CENTER_CENTER,
                if room.z > 0 { "▲" } else { "▼" },
                egui::FontId::proportional((half * 1.2).max(7.0)),
                theme::color(ctx, T::MapRoomEdge),
            );
        }
        if response
            .hover_pos()
            .is_some_and(|pointer| square.expand(2.0).contains(pointer))
        {
            hovered = Some(room);
        }
    }
    hovered
}

/// The run files in `dir`, newest first.
fn runs(dir: &Path) -> Vec<PathBuf> {
    let mut runs: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("survey-"))
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("jsonl"))
        })
        .collect();
    runs.sort();
    runs.reverse();
    runs
}

/// A room as drawn.
#[derive(Clone, Debug)]
struct Drawn {
    sid: String,
    /// Where on the grid, as drawn: `x + z * 0.35`, `y - z * 0.35`.
    at: Vec2,
    /// Its floor.
    z: i32,
    /// Placed beside its room of origin, not by a direction.
    guessed: bool,
    title: String,
    uid: Option<String>,
    location: Option<String>,
    /// The exits still to try (`false`) and the refused (`true`), by
    /// command.
    stubs: Vec<(String, bool)>,
    /// What the verbs found, in words.
    found: Vec<String>,
}

impl Drawn {
    fn hover_text(&self) -> String {
        let mut lines = vec![format!("{} ({})", self.title, self.sid)];
        if let Some(uid) = &self.uid {
            lines.push(format!("uid {uid}"));
        }
        if let Some(location) = &self.location {
            lines.push(format!("location: {location}"));
        }
        lines.extend(self.found.iter().cloned());
        let owed: Vec<&str> = self
            .stubs
            .iter()
            .filter(|(_, refused)| !refused)
            .map(|(cmd, _)| cmd.as_str())
            .collect();
        if !owed.is_empty() {
            lines.push(format!("to try: {}", owed.join(", ")));
        }
        let refused: Vec<&str> = self
            .stubs
            .iter()
            .filter(|(_, refused)| *refused)
            .map(|(cmd, _)| cmd.as_str())
            .collect();
        if !refused.is_empty() {
            lines.push(format!("refused: {}", refused.join(", ")));
        }
        lines.join("\n")
    }
}

/// A run as drawn.
#[derive(Clone, Debug, Default)]
struct Picture {
    rooms: BTreeMap<String, Drawn>,
    /// Each edge walked that arrived, from and to.
    edges: Vec<(String, String)>,
    /// The room the character was last in.
    here: Option<String>,
    untried: usize,
    done: bool,
}

impl Picture {
    /// The picture of a run's records.
    fn from_records(records: &[Record]) -> Self {
        let graph = Graph::from_records(records);
        let Gathered {
            mut placed,
            mut taken,
            order,
            refused,
            mut found,
            here,
            edges,
            stopped,
        } = gathered(records);
        let mut guessed: HashSet<String> = HashSet::new();
        // Rooms no direction placed: beside the room they came from, in the
        // first free slot around it, widening until one is free.
        for sid in &order {
            if placed.contains_key(sid) {
                continue;
            }
            let Some(room) = graph.room(sid) else {
                continue;
            };
            let (from, cmd) = room.via.as_ref().map_or(([0, 0, 0], ""), |via| {
                (
                    placed.get(&via.from).copied().unwrap_or([0, 0, 0]),
                    via.cmd.as_str(),
                )
            });
            let slot = place(from, cmd, &taken).unwrap_or_else(|| free_slot(from, &taken));
            placed.insert(sid.clone(), slot);
            taken.insert(slot);
            guessed.insert(sid.clone());
        }
        let mut rooms = BTreeMap::new();
        for sid in &order {
            let Some(room) = graph.room(sid) else {
                continue;
            };
            let pos = placed.get(sid).copied().unwrap_or_default();
            let mut stubs: Vec<(String, bool)> =
                room.untried().map(|cmd| (cmd.to_owned(), false)).collect();
            stubs.extend(
                refused
                    .get(sid)
                    .into_iter()
                    .flatten()
                    .map(|cmd| (cmd.clone(), true)),
            );
            let record = records.iter().find_map(|record| match &record.body {
                Body::Room(room) if &room.sid == sid => Some(room),
                _ => None,
            });
            rooms.insert(
                sid.clone(),
                Drawn {
                    sid: sid.clone(),
                    at: vec2(
                        grid(pos[2]).mul_add(0.35, grid(pos[0])),
                        grid(pos[2]).mul_add(-0.35, grid(pos[1])),
                    ),
                    z: pos[2],
                    guessed: guessed.contains(sid),
                    title: record.map(|r| r.title.clone()).unwrap_or_default(),
                    uid: record.and_then(|r| r.uid.clone()),
                    location: record.and_then(|r| r.location.clone()),
                    stubs,
                    found: found.remove(sid).unwrap_or_default(),
                },
            );
        }
        let untried = graph.untried();
        Self {
            rooms,
            edges,
            here,
            untried,
            done: stopped && untried == 0,
        }
    }

    /// The middle of the rooms drawn.
    fn middle(&self) -> Vec2 {
        let (mut min, mut max) = (vec2(f32::MAX, f32::MAX), vec2(f32::MIN, f32::MIN));
        for room in self.rooms.values() {
            min = min.min(room.at);
            max = max.max(room.at);
        }
        (min + max) / 2.0
    }
}

/// What one pass over the records gathers.
struct Gathered {
    placed: HashMap<String, [i32; 3]>,
    taken: HashSet<[i32; 3]>,
    order: Vec<String>,
    refused: HashMap<String, Vec<String>>,
    found: HashMap<String, Vec<String>>,
    here: Option<String>,
    edges: Vec<(String, String)>,
    stopped: bool,
}

/// One pass over the records: where each room is placed, the order they
/// came in, the refused exits, what the verbs found, the edges, and the
/// room the character was last in.
fn gathered(records: &[Record]) -> Gathered {
    let mut placed: HashMap<String, [i32; 3]> = HashMap::new();
    let mut taken: HashSet<[i32; 3]> = HashSet::new();
    let mut order: Vec<String> = Vec::new();
    let mut refused: HashMap<String, Vec<String>> = HashMap::new();
    let mut found: HashMap<String, Vec<String>> = HashMap::new();
    let mut here = None;
    let mut edges = Vec::new();
    let mut stopped = false;
    for record in records {
        match &record.body {
            Body::Room(room) => {
                order.push(room.sid.clone());
                if let Some(pos) = room.pos {
                    placed.insert(room.sid.clone(), pos);
                    taken.insert(pos);
                }
                here = Some(room.sid.clone());
                if let Some(location) = &room.location {
                    found
                        .entry(room.sid.clone())
                        .or_default()
                        .push(format!("location: {location}"));
                }
            }
            Body::Edge(edge) => {
                stopped = false;
                match edge.result {
                    EdgeResult::Arrived => {
                        if let Some(to) = &edge.to {
                            edges.push((edge.from.clone(), to.clone()));
                            here = Some(to.clone());
                        }
                    }
                    EdgeResult::Failed => refused
                        .entry(edge.from.clone())
                        .or_default()
                        .push(edge.cmd.clone()),
                    EdgeResult::Stayed => {}
                }
            }
            Body::Verb(verb) => {
                let said = match verb.verb.as_str() {
                    probes::SPLASH => probes::splash(&verb.lines).map(|splash| match splash {
                        probes::Splash::Water => "water: yes",
                        probes::Splash::None => "water: no",
                    }),
                    probes::FORAGE_SENSE => Some(forage_said(&verb.lines)),
                    v if v.starts_with("incant") => {
                        probes::magic(&verb.lines).map(|magic| match magic {
                            probes::Magic::Works => "magic: works",
                            probes::Magic::Blocked => "magic: blocked",
                        })
                    }
                    _ => None,
                };
                if let Some(said) = said {
                    found
                        .entry(verb.sid.clone())
                        .or_default()
                        .push(said.to_owned());
                }
            }
            Body::Event(event) => {
                stopped = event.what == Happening::Stopped;
                if event.what == Happening::Resumed {
                    here = Some(event.sid.clone());
                }
            }
        }
    }
    Gathered {
        placed,
        taken,
        order,
        refused,
        found,
        here,
        edges,
        stopped,
    }
}

/// What forage sense found, in a few words.
fn forage_said(lines: &[String]) -> &'static str {
    let text = lines.join(" ");
    if text.contains("should support specimens of") {
        "forage: herbs"
    } else if text.contains("doubt that anything interesting could be foraged") {
        "forage: not here"
    } else if text.contains("do not spot any forageables") {
        "forage: none"
    } else {
        "forage: ?"
    }
}

/// The first free slot around `from`, nearest first, on the same floor.
fn free_slot(from: [i32; 3], taken: &HashSet<[i32; 3]>) -> [i32; 3] {
    let mut queue = VecDeque::from([from]);
    let mut seen = HashSet::from([from]);
    while let Some(at) = queue.pop_front() {
        if !taken.contains(&at) {
            return at;
        }
        for (dx, dy) in [
            (1, 0),
            (0, 1),
            (-1, 0),
            (0, -1),
            (1, 1),
            (-1, 1),
            (1, -1),
            (-1, -1),
        ] {
            let next = [at[0] + dx, at[1] + dy, at[2]];
            if seen.insert(next) {
                queue.push_back(next);
            }
        }
    }
    from
}

/// An arrow head at `q`, pointing from `p`, drawn short of the room.
fn arrow_head(painter: &egui::Painter, p: Pos2, q: Pos2, half: f32, colour: egui::Color32) {
    let dir = (q - p).normalized();
    let tip = q - dir * half * 1.1;
    let side = vec2(-dir.y, dir.x) * half * 0.35;
    let back = tip - dir * half * 0.7;
    painter.line_segment([tip, back + side], Stroke::new(1.2, colour));
    painter.line_segment([tip, back - side], Stroke::new(1.2, colour));
}

#[cfg(test)]
mod tests {
    use super::*;
    use hydra_survey::log::{EdgeRecord, RoomRecord, VerbRecord};

    fn record(body: Body) -> Record {
        Record {
            run: "r".to_owned(),
            t: "t".to_owned(),
            server: "GST".to_owned(),
            character: "N".to_owned(),
            body,
        }
    }

    /// Rooms a direction placed sit on the grid, one a `go` reached sits
    /// beside its origin, the edges and stubs are told, and the last
    /// arrival is the character's room.
    #[test]
    fn the_picture_places_rooms_and_tells_the_edges() {
        let records = vec![
            record(Body::Room(Box::new(RoomRecord {
                sid: "s1".to_owned(),
                title: "A".to_owned(),
                exits: vec!["n".to_owned(), "go door".to_owned()],
                pos: Some([0, 0, 0]),
                ..Default::default()
            }))),
            record(Body::Verb(VerbRecord {
                sid: "s1".to_owned(),
                verb: "splash".to_owned(),
                lines: vec!["You just splashed yourself!".to_owned()],
                ..Default::default()
            })),
            record(Body::Edge(EdgeRecord {
                from: "s1".to_owned(),
                cmd: "n".to_owned(),
                to: Some("s2".to_owned()),
                ..Default::default()
            })),
            record(Body::Room(Box::new(RoomRecord {
                sid: "s2".to_owned(),
                title: "B".to_owned(),
                exits: vec!["s".to_owned()],
                pos: Some([0, -1, 0]),
                ..Default::default()
            }))),
            record(Body::Edge(EdgeRecord {
                from: "s2".to_owned(),
                cmd: "s".to_owned(),
                to: Some("s1".to_owned()),
                ..Default::default()
            })),
            record(Body::Edge(EdgeRecord {
                from: "s1".to_owned(),
                cmd: "go door".to_owned(),
                to: Some("s3".to_owned()),
                ..Default::default()
            })),
            record(Body::Room(Box::new(RoomRecord {
                sid: "s3".to_owned(),
                title: "C".to_owned(),
                exits: vec!["out".to_owned()],
                via: Some(hydra_survey::log::Via {
                    from: "s1".to_owned(),
                    cmd: "go door".to_owned(),
                }),
                ..Default::default()
            }))),
            record(Body::Edge(EdgeRecord {
                from: "s3".to_owned(),
                cmd: "out".to_owned(),
                result: EdgeResult::Failed,
                ..Default::default()
            })),
        ];
        let picture = Picture::from_records(&records);
        assert_eq!(picture.rooms.len(), 3);
        assert_eq!(picture.edges.len(), 3);
        assert_eq!(picture.here.as_deref(), Some("s3"));
        assert_eq!(picture.untried, 0);
        assert!(!picture.done);
        let a = &picture.rooms["s1"];
        assert_eq!(a.at, vec2(0.0, 0.0));
        assert_eq!(a.found, ["water: yes"]);
        assert!(a.stubs.is_empty());
        let b = &picture.rooms["s2"];
        assert_eq!(b.at, vec2(0.0, -1.0));
        let c = &picture.rooms["s3"];
        assert!(c.guessed);
        assert_eq!(c.at, vec2(1.0, 1.0), "the first diagonal slot beside A");
        assert_eq!(c.stubs, [("out".to_owned(), true)]);
        assert!(
            c.hover_text().contains("refused: out"),
            "{}",
            c.hover_text()
        );
    }
}
