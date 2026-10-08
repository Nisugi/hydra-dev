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
//! does. A click chooses a room, for its details (`chosen`).
//!
//! The sheets are the atlas's, the same the minimaps draw, drawn with the
//! minimap's own painters (`crate::widget::minimap`).

use std::sync::Arc;

use egui::{Id, Pos2, Sense, Stroke, Vec2, vec2};
use hydra_map::{Atlas, Map, MapScene};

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
}

/// Where a character stands, for the marker: its name and its room.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Standing {
    pub(crate) name: String,
    pub(crate) room: u32,
}

impl Explorer {
    /// Draw the window's inside: the finder down the left, the sheet across
    /// the rest. `loaded` is the map and its atlas once they are;
    /// `standing` where each character is.
    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        loaded: Option<&(Arc<Map>, Arc<Atlas>)>,
        standing: &[Standing],
    ) {
        let Some((map, atlas)) = loaded else {
            ui.centered_and_justified(|ui| ui.weak("Loading the map."));
            return;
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
            .show(ui, |ui| self.finder(ui, map, atlas, standing));
        egui::CentralPanel::default().show(ui, |ui| self.sheet(ui, atlas, standing));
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
        minimap::draw_lines(&painter, scene, &to_screen, zoom, &all);
        minimap::draw_rooms(&painter, rect, scene, &to_screen, zoom, &all);
        minimap::draw_marks(&painter, scene, &to_screen, zoom, &all);
        minimap::draw_labels(&painter, scene, &to_screen, zoom, &all);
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
