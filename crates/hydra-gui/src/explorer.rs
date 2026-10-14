//! The Map Explorer: the whole map in a window of its own, for looking
//! round between hunts.
//!
//! The minimap shows the area a character is in and follows it; the
//! Explorer shows any area, chosen from a list or found by a room: its
//! number, its game number (`u7120` or the digits alone), words of its
//! title, or a tag it carries. A find lists what fits; choosing one opens
//! its area and centres on it, ringed. Every character playing is marked
//! on the sheet it stands on, by name. The wheel zooms about the pointer,
//! a drag pans, and the pointer's room shows its card, as the minimap's
//! does. A click chooses a room, and its details show down the right:
//! its numbers, its area, where it is, what it looks like, its tags, and
//! its exits, each with how it is crossed and where it leads; an exit into
//! another area is coloured and names that area, and a click on where it
//! leads chooses that room. For the character picked among those playing,
//! *Walk here* sends its `go2`, *Show route* its `route2`, and *Say* puts
//! the room in its story.
//!
//! The bestiary is the other side of the book: the room's details list
//! what spawns there, and one chosen tints every room it is found in on
//! the sheet, so a hunting ground shows at a glance; `.map <creature>`
//! does the same from the command line, as the bestiary's `[map]` link
//! sends it, and `.map <room>` finds a room.
//!
//! The map's one edit is where a room belongs. The room's area can be
//! picked; an exit into another area offers *Bring here*, that one room
//! filed in this area, and *Bring its pocket*, every room reachable from
//! it that is filed in that other area; a room corrected offers *Reset*.
//! The corrections are the player's (`hydra_map::Overrides`), laid over
//! the map as it loads, and *Export for the mapper* writes them out.
//!
//! The marks are the minimap's: each kind of place in its colour, with a
//! legend, and switched off as one. The picked character's saved places
//! (`.go2 save`) are listed, each a jump to its room.
//!
//! The sheets are the atlas's, the same the minimaps draw, drawn with the
//! minimap's own painters (`crate::widget::minimap`).

use std::sync::Arc;

use egui::{Id, Pos2, Sense, Stroke, Vec2, vec2};
use hydra_map::{Atlas, Map, MapScene, Overrides, RoomId};

use hydra_model::state::creature as codex;

use crate::theme::{self, T};
use crate::widget::minimap;

/// Pixels a cell at first, and the least and most.
const ZOOM: f32 = 9.0;
const ZOOM_RANGE: (f32, f32) = (2.0, 40.0);

/// The Explorer's own state, kept while Hydra runs.
#[derive(Debug, Default)]
pub(crate) struct Explorer {
    /// Its window is open.
    pub(crate) open: bool,
    /// The sheet shown, by the atlas's name for it; none, the first
    /// character's, or the first area.
    area: Option<String>,
    /// What is typed to find a room.
    search: String,
    /// What the find found: each room, its title and its area.
    found: Vec<hydra_map::Found>,
    /// The room chosen, ringed.
    pub(crate) chosen: Option<u32>,
    /// Where the view is: the cell in the middle, and pixels a cell.
    camera: Option<(Vec2, f32)>,
    /// A room to centre on at the next frame, once its sheet is there.
    goto: Option<u32>,
    /// The character the buttons act for, by session; none, the first.
    who: Option<u32>,
    /// The creature whose grounds are tinted, by its template id.
    tinted: Option<String>,
    /// The rooms tinted: every room of the map that creature is found in.
    tinted_rooms: std::collections::HashSet<u32>,
    /// What the last edit or export said, shown in the finder.
    pub(crate) said: Option<String>,
    /// The marks drawn on the sheet, with their legend.
    marks: bool,
    /// The legend is open.
    legend: bool,
}

/// A correction the Explorer made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Edit {
    /// `rooms` filed in `area`, or back where the map files them.
    File {
        rooms: Vec<u32>,
        area: Option<String>,
    },
    /// The corrections written for the mapper.
    Export,
}

/// Where a character stands, for the marker: its session, its name and
/// its room; and the places it saved (`.go2 save`), each the rooms it
/// means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Standing {
    pub(crate) session: u32,
    pub(crate) name: String,
    pub(crate) room: u32,
    pub(crate) saved: Vec<(String, Vec<u32>)>,
}

/// What the Explorer asked of a character: the session, and the ask as
/// the play window makes it.
pub(crate) type Asked = (u32, crate::play::Asked);

impl Explorer {
    /// Draw the window's inside: the finder down the left, the sheet across
    /// the rest. `loaded` is the map and its atlas once they are;
    /// `standing` where each character is.
    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        loaded: Option<&(Arc<Map>, Arc<Atlas>)>,
        standing: &[Standing],
        overrides: &Overrides,
    ) -> (Vec<Asked>, Vec<Edit>) {
        let mut asked = Vec::new();
        let mut edits = Vec::new();
        let Some((map, atlas)) = loaded else {
            ui.centered_and_justified(|ui| ui.weak("Loading the map."));
            return (asked, edits);
        };
        if self.area.is_none() {
            self.area = standing
                .first()
                .and_then(|who| atlas.scene_of(who.room).ok())
                .map(|scene| scene.area.clone())
                .or_else(|| atlas.area_names().into_iter().next());
        }
        egui::Panel::left(egui::Id::new("explorer-finder"))
            .default_size(260.0)
            .show(ui, |ui| {
                self.finder(ui, map, atlas, standing);
                self.marks_and_places(ui, atlas, standing);
                edits.extend(self.corrections(ui, overrides));
            });
        if self.chosen.is_some() {
            egui::Panel::right(egui::Id::new("explorer-details"))
                .default_size(320.0)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("explorer-room")
                        .show(ui, |ui| {
                            let (asks, made) = self.details(ui, map, atlas, standing, overrides);
                            asked.extend(asks);
                            edits.extend(made);
                        });
                });
        }
        egui::CentralPanel::default().show(ui, |ui| self.sheet(ui, atlas, standing));
        (asked, edits)
    }

    /// The marks' switch and legend, and the picked character's saved
    /// places, under the finder.
    fn marks_and_places(&mut self, ui: &mut egui::Ui, atlas: &Atlas, standing: &[Standing]) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.marks, "Marks")
                .on_hover_text("Each kind of place in its colour");
            if ui
                .small_button(if self.legend {
                    "Legend \u{25be}"
                } else {
                    "Legend \u{25b8}"
                })
                .clicked()
            {
                self.legend = !self.legend;
            }
        });
        if self.legend {
            for (_, token, name) in minimap::MARK_KINDS {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                    ui.painter()
                        .circle_filled(rect.center(), 4.0, theme::color(ui.ctx(), token));
                    ui.label(name);
                });
            }
        }
        let Some(who) = self.who(standing) else {
            return;
        };
        if who.saved.is_empty() {
            return;
        }
        ui.add_space(6.0);
        ui.label(egui::RichText::new(format!("{}'s saved places", who.name)).strong());
        let mut go = None;
        for (name, rooms) in &who.saved {
            let said = match rooms.as_slice() {
                [one] => format!("{name}  #{one}"),
                many => format!("{name}  {} rooms", many.len()),
            };
            if ui.selectable_label(false, said).clicked() {
                go = rooms.first().copied();
            }
        }
        if let Some(room) = go {
            self.go_to(room, atlas);
        }
    }

    /// The corrections so far, and the export, at the foot of the finder.
    fn corrections(&mut self, ui: &mut egui::Ui, overrides: &Overrides) -> Vec<Edit> {
        let mut edits = Vec::new();
        ui.add_space(8.0);
        if overrides.is_empty() {
            ui.weak("No corrections to the map.");
        } else {
            ui.label(format!(
                "{} room{} corrected",
                overrides.areas.len(),
                if overrides.areas.len() == 1 { "" } else { "s" }
            ));
            if ui
                .button("Export for the mapper")
                .on_hover_text("The corrections, with each room's game numbers, as a file")
                .clicked()
            {
                edits.push(Edit::Export);
            }
        }
        if let Some(said) = &self.said {
            ui.weak(said);
        }
        edits
    }

    /// Tint every room `creature` is found in, and show the first of them.
    fn tint(&mut self, map: &Map, atlas: &Atlas, creature: &codex::Creature) {
        self.tinted = Some(creature.id.clone());
        self.tinted_rooms = map
            .rooms()
            .iter()
            .filter(|room| {
                room.uid
                    .iter()
                    .any(|uid| u32::try_from(uid.0).is_ok_and(|uid| creature.found_at(uid)))
            })
            .map(|room| room.id.0)
            .collect();
        if let Some(first) = self.tinted_rooms.iter().min().copied() {
            self.go_to(first, atlas);
        }
    }

    /// `.map <words>`: a room by its number found and shown, else the
    /// creature named, its grounds tinted and shown. What was done.
    pub(crate) fn asked(
        &mut self,
        map: &Map,
        atlas: &Atlas,
        words: &str,
    ) -> Result<String, String> {
        let words = words.trim();
        let digits = words.strip_prefix(['u', 'U']).unwrap_or(words);
        if digits.chars().all(|c| c.is_ascii_digit()) && !digits.is_empty() {
            let found = hydra_map::found(map, words, 2);
            let Some(room) = found.first() else {
                return Err(format!("The map has no room {words}."));
            };
            self.go_to(room.id, atlas);
            return Ok(format!("The map shows #{} {}.", room.id, room.title));
        }
        let exact = codex::by_name(words);
        let creatures = if exact.is_empty() {
            let nouns = codex::by_noun(words);
            if nouns.is_empty() {
                let wanted = words.to_lowercase();
                codex::creatures()
                    .filter(|c| c.name.to_lowercase().contains(&wanted))
                    .collect()
            } else {
                nouns
            }
        } else {
            exact
        };
        match creatures.as_slice() {
            [one] => {
                self.tint(map, atlas, one);
                Ok(format!(
                    "The map tints the {} rooms {} is found in.",
                    self.tinted_rooms.len(),
                    one.name
                ))
            }
            [] => Err(format!("The bestiary has no creature like {words}.")),
            many => Err(format!(
                "{words} names {} creatures: .bestiary {words} lists them.",
                many.len()
            )),
        }
    }

    /// The character the buttons act for: the one picked, else the first.
    fn who<'a>(&self, standing: &'a [Standing]) -> Option<&'a Standing> {
        self.who
            .and_then(|who| standing.iter().find(|s| s.session == who))
            .or_else(|| standing.first())
    }

    /// The room chosen, in full, and what to do about it.
    fn details(
        &mut self,
        ui: &mut egui::Ui,
        map: &Map,
        atlas: &Atlas,
        standing: &[Standing],
        overrides: &Overrides,
    ) -> (Vec<Asked>, Vec<Edit>) {
        let mut asked = Vec::new();
        let mut edits = Vec::new();
        let Some(id) = self.chosen else {
            return (asked, edits);
        };
        let Some(room) = map.room(RoomId(id)) else {
            ui.weak(format!("The map has no room {id}."));
            return (asked, edits);
        };
        let title = room
            .title
            .last()
            .map_or("", String::as_str)
            .trim_matches(['[', ']']);
        ui.heading(title);
        let uids: Vec<String> = room.uid.iter().map(|uid| format!("u{}", uid.0)).collect();
        ui.weak(format!("Room {id}  {}", uids.join(" ")));
        let area = atlas.area_of(id).map(str::to_owned);
        edits.extend(area_row(ui, atlas, id, area.as_deref(), overrides));
        for (name, value) in [
            ("Location", room.location.as_deref()),
            ("Terrain", room.terrain.as_deref()),
            ("Climate", room.climate.as_deref()),
        ] {
            if let Some(value) = value {
                ui.label(format!("{name}: {value}"));
            }
        }
        if !room.tags.is_empty() {
            ui.label(format!("Tags: {}", room.tags.join(", ")));
        }
        ui.add_space(4.0);
        asked.extend(self.spawns(ui, map, atlas, room, standing));
        if let Some(who) = self.who(standing) {
            if standing.len() > 1 {
                egui::ComboBox::from_id_salt("explorer-who")
                    .selected_text(&who.name)
                    .show_ui(ui, |ui| {
                        for each in standing {
                            if ui
                                .selectable_label(each.session == who.session, &each.name)
                                .clicked()
                            {
                                self.who = Some(each.session);
                            }
                        }
                    });
            }
            ui.horizontal(|ui| {
                let send = |line: String| (who.session, crate::play::Asked::Command(line));
                if ui
                    .button("Walk here")
                    .on_hover_text(format!("{}: .go2 {id}", who.name))
                    .clicked()
                {
                    asked.push(send(format!("go2 {id}")));
                }
                if ui
                    .button("Show route")
                    .on_hover_text(format!("{}: .route2 {id}, on the minimap", who.name))
                    .clicked()
                {
                    asked.push(send(format!("route2 {id}")));
                }
                if ui
                    .button("Say")
                    .on_hover_text(format!("The room, in {}'s story", who.name))
                    .clicked()
                {
                    asked.push((who.session, crate::play::Asked::Room { id, brief: false }));
                }
            });
        } else {
            ui.weak("No character is playing.");
        }
        edits.extend(self.look(ui, map, atlas, room, area.as_deref()));
        (asked, edits)
    }

    /// The area picker, the search box and what it found, and who stands
    /// where.
    fn finder(&mut self, ui: &mut egui::Ui, map: &Map, atlas: &Atlas, standing: &[Standing]) {
        ui.heading("Map");
        let areas = atlas.area_names();
        let shown = self.area.clone().unwrap_or_default();
        egui::ComboBox::from_id_salt("explorer-area")
            .selected_text(shown.replace('-', " "))
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                for area in &areas {
                    if ui
                        .selectable_label(
                            self.area.as_deref() == Some(area),
                            area.replace('-', " "),
                        )
                        .clicked()
                    {
                        self.area = Some(area.clone());
                        self.camera = None;
                    }
                }
            });
        ui.add_space(6.0);
        let typed = ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text("a room: 228, u7120, words of its title, a tag")
                .desired_width(f32::INFINITY),
        );
        if typed.changed() {
            self.found = hydra_map::found(map, &self.search, 40);
        }
        let mut go = None;
        egui::ScrollArea::vertical()
            .id_salt("explorer-found")
            .max_height(ui.available_height() * 0.6)
            .show(ui, |ui| {
                for found in &self.found {
                    let said = format!("#{} {}", found.id, found.title);
                    if ui
                        .selectable_label(self.chosen == Some(found.id), said)
                        .on_hover_text(found.area.replace('-', " "))
                        .clicked()
                    {
                        go = Some(found.id);
                    }
                }
                if self.found.is_empty() && !self.search.trim().is_empty() {
                    ui.weak("No room fits.");
                }
            });
        if let Some(room) = go {
            self.go_to(room, atlas);
        }
        if !standing.is_empty() {
            ui.add_space(6.0);
            ui.label(egui::RichText::new("Standing").strong());
            for who in standing {
                let title = atlas
                    .scene_of(who.room)
                    .ok()
                    .and_then(|scene| scene.room(who.room).map(|r| r.title.clone()))
                    .unwrap_or_else(|| format!("#{}", who.room));
                if ui
                    .selectable_label(false, format!("{}  {title}", who.name))
                    .clicked()
                {
                    self.go_to(who.room, atlas);
                }
            }
        }
    }

    /// What spawns in `room`, by the bestiary: each a creature, which
    /// chosen tints its grounds on the sheet, and an *entry* for the
    /// picked character's story.
    fn spawns(
        &mut self,
        ui: &mut egui::Ui,
        map: &Map,
        atlas: &Atlas,
        room: &hydra_map::Room,
        standing: &[Standing],
    ) -> Vec<Asked> {
        let mut asked = Vec::new();
        let mut creatures: Vec<&codex::Creature> = Vec::new();
        for uid in &room.uid {
            if let Ok(uid) = u32::try_from(uid.0) {
                for creature in codex::in_room(uid) {
                    if !creatures.iter().any(|c| c.id == creature.id) {
                        creatures.push(creature);
                    }
                }
            }
        }
        if creatures.is_empty() {
            return asked;
        }
        creatures.sort_by_key(|c| (c.level.unwrap_or(i32::MAX), c.name.clone()));
        ui.label(egui::RichText::new("Spawns here").strong());
        let who = self.who(standing).map(|who| who.session);
        let mut tint = None;
        for creature in creatures {
            ui.horizontal(|ui| {
                let level = creature
                    .level
                    .map_or_else(String::new, |level| format!("{level:>3} "));
                let chosen = self.tinted.as_deref() == Some(creature.id.as_str());
                if ui
                    .selectable_label(chosen, format!("{level}{}", creature.name))
                    .on_hover_text("Tint every room it is found in")
                    .clicked()
                {
                    tint = Some(if chosen { None } else { Some(creature) });
                }
                if let Some(who) = who
                    && ui
                        .small_button("entry")
                        .on_hover_text("Its bestiary entry")
                        .clicked()
                {
                    asked.push((
                        who,
                        crate::play::Asked::Command(format!("bestiary {}", creature.name)),
                    ));
                }
            });
        }
        match tint {
            Some(Some(creature)) => self.tint(map, atlas, creature),
            Some(None) => {
                self.tinted = None;
                self.tinted_rooms.clear();
            }
            None => {}
        }
        ui.add_space(4.0);
        asked
    }

    /// What the room looks like, its ways out, and its exits: each with
    /// how it is crossed and where it leads, one into another area coloured
    /// and naming that area; a click on where it leads chooses that room.
    fn look(
        &mut self,
        ui: &mut egui::Ui,
        map: &Map,
        atlas: &Atlas,
        room: &hydra_map::Room,
        area: Option<&str>,
    ) -> Vec<Edit> {
        let mut edits = Vec::new();
        ui.add_space(4.0);
        if let Some(description) = room.description.last() {
            ui.add(egui::Label::new(egui::RichText::new(description).weak()).wrap());
        }
        if let Some(paths) = room.paths.last() {
            ui.weak(paths);
        }
        ui.add_space(4.0);
        ui.label(egui::RichText::new(format!("Exits ({})", room.exits.len())).strong());
        let mut go = None;
        for exit in &room.exits {
            let to = exit.to.0;
            let led = map
                .room(exit.to)
                .and_then(|room| room.title.last())
                .map_or_else(
                    || format!("#{to}"),
                    |t| t.trim_matches(['[', ']']).to_owned(),
                );
            let elsewhere = atlas
                .area_of(to)
                .filter(|other| area != Some(other))
                .map(str::to_owned);
            ui.horizontal_wrapped(|ui| {
                ui.label(crossing(&exit.crossing));
                let shown = egui::RichText::new(format!("\u{2192} {led}"));
                let shown = match &elsewhere {
                    Some(_) => shown.color(theme::color(ui.ctx(), T::Accent)),
                    None => shown,
                };
                if ui
                    .add(egui::Label::new(shown).sense(Sense::click()))
                    .clicked()
                {
                    go = Some(to);
                }
                if let (Some(other), Some(here)) = (&elsewhere, area) {
                    ui.weak(format!("in {}", other.replace('-', " ")));
                    if ui
                        .small_button("Bring here")
                        .on_hover_text(format!("File that room in {}", here.replace('-', " ")))
                        .clicked()
                    {
                        edits.push(Edit::File {
                            rooms: vec![to],
                            area: Some(here.to_owned()),
                        });
                    }
                    if ui
                        .small_button("Bring its pocket")
                        .on_hover_text(format!(
                            "File every room reachable from it that is in {} in {}",
                            other.replace('-', " "),
                            here.replace('-', " ")
                        ))
                        .clicked()
                    {
                        let area_of = |id: u32| atlas.area_of(id).map(str::to_owned);
                        edits.push(Edit::File {
                            rooms: hydra_map::pocket(map, to, other, &area_of),
                            area: Some(here.to_owned()),
                        });
                    }
                }
            });
        }
        if let Some(to) = go {
            self.go_to(to, atlas);
        }
        edits
    }

    /// Show room `room`: its sheet, centred on it, chosen.
    fn go_to(&mut self, room: u32, atlas: &Atlas) {
        self.chosen = Some(room);
        if let Ok(scene) = atlas.scene_of(room) {
            self.area = Some(scene.area.clone());
        }
        self.goto = Some(room);
    }

    /// The sheet: its rooms, lines and marks, the characters on it, the
    /// room chosen ringed; steered by the wheel and a drag.
    fn sheet(&mut self, ui: &mut egui::Ui, atlas: &Atlas, standing: &[Standing]) {
        let size = ui.available_size().max(vec2(80.0, 60.0));
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        painter.rect_filled(
            rect,
            theme::corner(ui.ctx()),
            theme::color(ui.ctx(), T::MapBackground),
        );
        let Some(area) = self.area.clone() else {
            minimap::waiting(&painter, rect, "No area.");
            return;
        };
        let Some(scene) = atlas.sheet(&area) else {
            minimap::waiting(&painter, rect, "Laying out the area.");
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(300));
            return;
        };
        let scene = scene.as_ref();
        let (mut centre, mut zoom) = self.camera.unwrap_or_else(|| (middle(scene), ZOOM));
        if let Some(room) = self.goto.take()
            && let Some(at) = scene.room(room).map(|r| minimap::cell(r.cell))
        {
            centre = at;
        }
        // The wheel zooms about the pointer; a drag pans.
        if response.dragged() {
            centre -= response.drag_delta() / zoom;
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
        let all = |_: Option<usize>| 1.0;
        // The tinted creature's grounds, under everything.
        if !self.tinted_rooms.is_empty() {
            let wash = theme::color(ui.ctx(), T::Accent).gamma_multiply(0.35);
            let reach = (zoom * 0.7).clamp(3.0, 10.0) * 1.9;
            for room in &scene.rooms {
                if self.tinted_rooms.contains(&room.id) {
                    painter.rect_filled(
                        egui::Rect::from_center_size(
                            to_screen(minimap::cell(room.cell)),
                            Vec2::splat(reach),
                        ),
                        reach / 3.0,
                        wash,
                    );
                }
            }
        }
        minimap::draw_lines(&painter, rect, scene, &to_screen, zoom, &all);
        minimap::draw_rooms(&painter, rect, scene, &to_screen, zoom, &all);
        if self.marks {
            minimap::draw_marks(&painter, rect, scene, &to_screen, zoom, &all);
        }
        minimap::draw_labels(&painter, rect, scene, &to_screen, zoom, &all);
        let square = (zoom * 0.7).clamp(3.0, 10.0);
        if let Some(chosen) = self.chosen.and_then(|id| scene.room(id)) {
            painter.circle_stroke(
                to_screen(minimap::cell(chosen.cell)),
                square * 0.9 + 4.0,
                Stroke::new(2.0, theme::color(ui.ctx(), T::Accent)),
            );
        }
        for who in standing {
            let Some(room) = scene.room(who.room) else {
                continue;
            };
            let at = to_screen(minimap::cell(room.cell));
            let you = theme::color(ui.ctx(), T::MapYou);
            painter.circle_stroke(at, square * 0.9 + 3.0, Stroke::new(2.5, you));
            painter.text(
                at + vec2(square + 6.0, 0.0),
                egui::Align2::LEFT_CENTER,
                &who.name,
                egui::FontId::proportional(12.0),
                you,
            );
        }
        let layers = [(scene, Vec2::ZERO)];
        let from_screen = |p: Pos2| centre + (p - rect.center()) / zoom;
        let reach = (square * 0.9 + 3.0) / zoom;
        let pointed = |at: Pos2| minimap::hit(&layers, from_screen(at), reach);
        minimap::draw_hover(ui, &response, &pointed, &layers);
        if response.clicked()
            && let Some(room) = response.interact_pointer_pos().and_then(pointed)
        {
            self.chosen = Some(room);
        }
    }
}

/// The room's area, picked from the atlas's, with *Reset* when the player
/// corrected it.
fn area_row(
    ui: &mut egui::Ui,
    atlas: &Atlas,
    id: u32,
    area: Option<&str>,
    overrides: &Overrides,
) -> Vec<Edit> {
    let mut edits = Vec::new();
    ui.horizontal(|ui| {
        ui.label("Area:");
        egui::ComboBox::from_id_salt(("explorer-room-area", id))
            .selected_text(area.unwrap_or("none").replace('-', " "))
            .show_ui(ui, |ui| {
                for name in atlas.area_names() {
                    if ui
                        .selectable_label(area == Some(name.as_str()), name.replace('-', " "))
                        .clicked()
                        && area != Some(name.as_str())
                    {
                        edits.push(Edit::File {
                            rooms: vec![id],
                            area: Some(name),
                        });
                    }
                }
            });
        if overrides.areas.contains_key(&id)
            && ui
                .small_button("Reset")
                .on_hover_text("Back where the map files it")
                .clicked()
        {
            edits.push(Edit::File {
                rooms: vec![id],
                area: None,
            });
        }
    });
    edits
}

/// A crossing in words: the command, or what kind of crossing it is.
fn crossing(crossing: &hydra_map::Crossing) -> String {
    match crossing {
        hydra_map::Crossing::Command(command) => command.clone(),
        hydra_map::Crossing::Steps(steps) => format!("{} steps", steps.len()),
        hydra_map::Crossing::Routine(routine) => {
            let said = format!("{routine:?}");
            format!(
                "routine: {}",
                said.split(['(', ' ', '{']).next().unwrap_or(&said)
            )
        }
        hydra_map::Crossing::PassThrough(_) => "pass through".to_owned(),
        hydra_map::Crossing::Unported(_) => "not walked yet".to_owned(),
        hydra_map::Crossing::Unknown(name) => format!("unknown: {name}"),
    }
}

/// The middle of `scene`'s cells.
fn middle(scene: &MapScene) -> Vec2 {
    (minimap::cell(scene.min) + minimap::cell(scene.max)) / 2.0
}

/// The Explorer's egui id for its own state, if any is kept there.
#[allow(dead_code)]
fn id() -> Id {
    Id::new("map-explorer")
}

/// The room the Explorer would look up `text` for, as the finder does:
/// a test of the finder's words without a window.
#[cfg(test)]
pub(crate) fn finds(map: &Map, text: &str) -> Vec<hydra_map::RoomId> {
    hydra_map::found(map, text, 40)
        .into_iter()
        .map(|found| hydra_map::RoomId(found.id))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use hydra_map::RoomId;

    /// A room is found by its number, its game number, words of its title
    /// and a tag; choosing one opens its area and rings it.
    #[test]
    fn a_room_is_found_and_chosen() {
        let Ok(loaded) = hydra_map::shared().as_ref() else {
            return;
        };
        let map = &loaded.map;
        let town = finds(map, "228");
        assert_eq!(town, [RoomId(228)]);
        let title = map.room(RoomId(228)).expect("228").title.first().cloned();
        if let Some(title) = title {
            let word = title
                .trim_matches(['[', ']'])
                .split(',')
                .next()
                .unwrap_or("");
            assert!(finds(map, word).contains(&RoomId(228)), "{word}");
        }
        assert!(!finds(map, "bank").is_empty(), "a tag");
        assert!(finds(map, "zzqqxx").is_empty());
    }
}
