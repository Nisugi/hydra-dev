//! The play window through `egui_kittest`, as a screen reader finds it; the
//! last test renders it and compares it with `tests/snapshots/play.png`.

use super::*;
use crate::fixture::{snapshot, story};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

/// A play window over Ashryn, and what it asked for.
pub(crate) struct Scene {
    play: Play,
    snapshot: Snapshot,
    story: Story,
    /// The other characters running, which a widget may follow.
    others: Vec<crate::widget::Character>,
    /// The presets a player saved.
    presets: crate::layout::Library,
    /// The character's trainer, when the scene has one.
    trainer: Option<crate::trainer::TrainerView>,
    /// The streams the stream rules make.
    pub(crate) streams: Vec<String>,
    asked: Vec<Asked>,
}

impl Scene {
    fn new() -> Self {
        let mut play = Play::new(0, "Ashryn", None, None);
        play.room_parts = true;
        Self {
            play,
            snapshot: snapshot(),
            story: story(),
            others: Vec::new(),
            presets: crate::layout::Library::default(),
            trainer: None,
            streams: Vec::new(),
            asked: Vec::new(),
        }
    }

    fn draw(&mut self, ui: &mut egui::Ui) {
        crate::fixture::steady_cursor(ui.ctx());
        let view = PlayView {
            name: "Ashryn",
            lifecycle: State::Ready,
            snapshot: Some(&self.snapshot),
            story: &self.story,
            others: &self.others,
            presets: &self.presets,
            numlock: None,
            keys: &[],
            set: 0,
            minimap: None,
            travel: None,
            notes: None,
            trainer: self.trainer.as_ref(),
            tags: None,
            symbol: Some('.'),
            commands: &[],
            streams: &self.streams,
            combat_kept: Some(true),
        };
        if let Some(asked) = self.play.show(ui, &view) {
            self.asked.push(asked);
        }
    }
}

/// Where the window titled `title` sits, as the layout keeps it.
fn kept(harness: &Harness<'_, Scene>, title: &str) -> Option<egui::Rect> {
    harness
        .state()
        .play
        .layout
        .as_ref()
        .and_then(|layout| layout.titled(title))
        .map(crate::layout::Holder::rect)
}

/// The Menu's *Layout* list opened: Menu, then Layout.
pub(super) fn open_layout(harness: &mut Harness<'_, Scene>) {
    harness.get_by_label("Menu").click();
    harness.run();
    // (a list's entry is named with its arrow after it)
    harness.get_by_label_contains("Layout").click();
    harness.run();
}

/// The bar's right side with `items` put back on it before the Menu and
/// the zoom, as a player adds them on the *Window* page.
pub(super) fn bar_with(harness: &mut Harness<'_, Scene>, items: &[titlebar::Item]) {
    if let Some(layout) = harness.state_mut().play.layout.as_mut() {
        let mut right = items.to_vec();
        right.extend([titlebar::Item::Menu, titlebar::Item::Zoom]);
        layout.title.right = right;
    }
    harness.run();
}

fn harness<'a>() -> Harness<'a, Scene> {
    Harness::builder()
        .with_size((1000.0, 700.0))
        .build_ui_state(|ui, scene: &mut Scene| scene.draw(ui), Scene::new())
}

#[test]
fn the_window_shows_what_a_player_glances_at() {
    let harness = harness();
    for label in [
        "Ashryn",
        "Connected",
        "Left: a steel broadsword",
        "Right: empty",
        "HP 348/400 87%",
        "MP 48/120 40%",
        "SP ?",
        "Rawknuckle's, Watering Hole",
        "a kobold",
        "Maravel",
        "Obvious exits: north, out",
        "You swing a steel broadsword at a kobold!",
        ">look",
    ] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    // "RT 30s" or near it, counted on the wall clock: never "RT —".
    assert!(
        harness
            .query_all_by_label_contains("RT ")
            .filter_map(|node| node.value())
            .any(|label| label.ends_with('s')),
        "the roundtime counts"
    );
}

/// A bar's right-click opens its own page, to edit that bar, in the
/// settings menu, where every way in opens it; a widget with no settings of
/// its own
/// offers none.
#[test]
fn a_widget_opens_its_own_settings() {
    let mut harness = harness();
    harness
        .get_by_label("You swing a steel broadsword at a kobold!")
        .click_secondary();
    harness.run();
    harness.key_press(egui::Key::Escape);
    harness.run();
    harness.get_by_label_contains("HP ").click_secondary();
    harness.run();
    harness.get_by_label("Settings...").click();
    harness.run();
    let asked: Vec<String> = harness
        .state()
        .asked
        .iter()
        .filter_map(|asked| match asked {
            Asked::Settings(Some(page)) => Some(page.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(asked.len(), 1, "the settings menu, asked for once");
    let pages = harness.state().play.widget_pages(&Pictures::default());
    let page = pages.iter().find(|page| page.id == asked[0]);
    assert_eq!(
        page.map(|page| page.title.as_str()),
        Some("Health (Vitals)"),
        "at the bar's own page"
    );
}

/// A click that nothing else took puts the keyboard back in the command
/// input.
#[test]
fn a_click_nothing_took_returns_the_keyboard_to_the_input() {
    let mut harness = harness();
    harness.run();
    assert!(harness.get_by_role(Role::TextInput).is_focused(), "at once");
    harness.get_by_label("Menu").focus();
    harness.run();
    harness
        .get_by_label("You swing a steel broadsword at a kobold!")
        .click();
    harness.run();
    harness.run();
    assert!(harness.get_by_role(Role::TextInput).is_focused());
}

/// A pane dragged by its title to within a few points of the window's left
/// edge lands on it, and the layout is kept under the character's name: a
/// new window for Ashryn opens with Room where it was left.
#[test]
fn a_dragged_pane_snaps_and_is_kept_by_name() {
    let dir = std::env::temp_dir().join(format!("hydra-play-layout-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut scene = Scene::new();
    scene.play = Play::new(0, "Ashryn", None, Some(dir.clone()));
    let mut harness = Harness::builder()
        .with_size((1000.0, 700.0))
        .build_ui_state(|ui, scene: &mut Scene| scene.draw(ui), scene);
    harness.run();
    // No grid: a pane is rarely a whole number of cells wide, so one edge or
    // the other is always on a grid line, and here the edge is the target.
    if let Some(layout) = harness.state_mut().play.layout.as_mut() {
        layout.grid = 0.0;
    }
    let before = kept(&harness, "Room").expect("fitted");
    // By its title bar, as a player moves a pane.
    let window = harness.get_by_label("Room").rect();
    let grip = egui::pos2(window.center().x, window.min.y + 12.0);
    // Five points short of the left edge: near enough to snap to it.
    let to = grip + egui::vec2(5.0 - before.min.x, 0.0);
    // Frame by frame: a window being dragged asks for the next frame.
    harness.hover_at(grip);
    harness.step();
    harness.drag_at(grip);
    harness.step();
    for step in 1..=4u8 {
        harness.hover_at(grip + (to - grip) * (f32::from(step) / 4.0));
        harness.step();
    }
    harness.drop_at(to);
    harness.step();
    harness.step();
    let after = kept(&harness, "Room").expect("still laid out");
    assert!(after.min.x.abs() < 0.01, "snapped to the edge: {after:?}");
    assert_eq!(after.size(), before.size(), "a move keeps the size");
    assert!(harness.state().play.engaged.is_empty(), "the gesture ended");

    let reopened = Play::new(0, "Ashryn", None, Some(dir.clone()));
    assert_eq!(
        reopened
            .layout
            .as_ref()
            .and_then(|layout| layout.titled("Room"))
            .map(crate::layout::Holder::rect),
        Some(after)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A change made while a pointer button is held -- a slider dragged -- is
/// not written at every step: once, when the button is let go.
#[test]
fn the_layout_is_written_once_the_button_is_let_go() {
    let dir = std::env::temp_dir().join(format!("hydra-play-held-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut scene = Scene::new();
    scene.play = Play::new(0, "Ashryn", None, Some(dir.clone()));
    let mut harness = Harness::builder()
        .with_size((1000.0, 700.0))
        .build_ui_state(|ui, scene: &mut Scene| scene.draw(ui), scene);
    harness.run();
    let file = crate::layout::character_file(&dir, None, "Ashryn");
    let _ = std::fs::remove_file(&file);
    let at = egui::pos2(500.0, 350.0);
    harness.drag_at(at);
    harness.step();
    harness.state_mut().play.save();
    harness.step();
    assert!(!file.exists(), "not while the button is held");
    harness.drop_at(at);
    harness.step();
    harness.step();
    assert!(file.exists(), "written once it is let go");

    // Closed mid-drag: the change waiting is kept as it closes.
    let _ = std::fs::remove_file(&file);
    harness.drag_at(at);
    harness.step();
    harness.state_mut().play.save();
    harness.step();
    assert!(!file.exists());
    harness.state_mut().play.keep_waiting_layout();
    assert!(file.exists(), "kept as it closed");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A small move in open space stays where it was put: a window's own
/// edges, where it started, are no target for it, or every nudge would
/// snap back.
#[test]
fn a_small_move_is_not_undone_by_the_windows_own_edges() {
    let mut harness = harness();
    harness.run();
    let room = harness
        .state()
        .play
        .layout
        .as_ref()
        .and_then(|layout| layout.titled("Room"))
        .map(|holder| holder.id)
        .expect("a room");
    let open = egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(240.0, 160.0));
    if let Some(layout) = harness.state_mut().play.layout.as_mut() {
        layout.grid = 0.0;
        layout.set(room, open);
    }
    harness.run();
    let window = harness.get_by_label("Room").rect();
    let grip = egui::pos2(window.center().x, window.min.y + 12.0);
    let to = grip + egui::vec2(4.0, 3.0);
    harness.hover_at(grip);
    harness.step();
    harness.drag_at(grip);
    harness.step();
    for step in 1..=4u8 {
        harness.hover_at(grip + (to - grip) * (f32::from(step) / 4.0));
        harness.step();
    }
    harness.drop_at(to);
    harness.step();
    harness.step();
    let after = kept(&harness, "Room").expect("still laid out");
    assert!(
        (after.min.x - 104.0).abs() < 0.01 && (after.min.y - 103.0).abs() < 0.01,
        "moved by the nudge: {after:?}"
    );
}

/// A pane resized by its edge moves only that edge, which lands on the
/// grid: a held pane's size is let go for the gesture, or no handle could
/// resize it. The story's bottom edge, which borders no other pane: where
/// panes tile, two windows' handles meet on one edge.
#[test]
fn a_resized_pane_lands_on_the_grid() {
    let mut harness = harness();
    harness.run();
    let before = kept(&harness, "Story").expect("fitted");
    let window = harness.get_by_label("Story").rect();
    let edge = egui::pos2(window.center().x, window.max.y - 2.0);
    let to = edge - egui::vec2(0.0, 37.0);
    harness.hover_at(edge);
    harness.step();
    harness.drag_at(edge);
    harness.step();
    for step in 1..=4u8 {
        harness.hover_at(edge + (to - edge) * (f32::from(step) / 4.0));
        harness.step();
    }
    harness.drop_at(to);
    harness.step();
    harness.step();
    let after = kept(&harness, "Story").expect("still laid out");
    assert!(
        after.height() < before.height() - 20.0,
        "{before:?} -> {after:?}"
    );
    assert!((after.max.y % 10.0).abs() < 0.01, "on the grid: {after:?}");
    assert!((after.min.y - before.min.y).abs() < 0.01, "the top stayed");
    assert!(
        (after.width() - before.width()).abs() < 0.01,
        "and the width"
    );
}

/// On an edge two panes share, a drag resizes one of them -- whichever
/// egui gives the handle to -- rather than neither.
#[test]
fn a_shared_edge_resizes() {
    let mut harness = harness();
    harness.run();
    let rects = |harness: &Harness<'_, Scene>| (kept(harness, "Room"), kept(harness, "Hydra"));
    let (room, hydra) = rects(&harness);
    // Two points inside Room, where Room's window is on top but Hydra's
    // handle, drawn later, also reaches: egui resizes Hydra.
    let window = harness.get_by_label("Room").rect();
    let edge = egui::pos2(window.center().x, window.max.y - 2.0);
    let to = edge + egui::vec2(0.0, 33.0);
    harness.hover_at(edge);
    harness.step();
    harness.drag_at(edge);
    harness.step();
    for step in 1..=4u8 {
        harness.hover_at(edge + (to - edge) * (f32::from(step) / 4.0));
        harness.step();
    }
    harness.drop_at(to);
    harness.step();
    harness.step();
    let (room_after, hydra_after) = rects(&harness);
    assert!(
        room_after != room || hydra_after != hydra,
        "one of them moved its edge"
    );
}

/// A window's title hidden takes its strip off the window's top, so what
/// it holds stays where it was, and shown again gives it back. Untitled,
/// its bottom edge drags it down to a line, and its right edge as narrow,
/// past where a titled window stops.
#[test]
fn a_hidden_title_takes_its_strip_off_the_top() {
    let mut harness = harness();
    harness.run();
    let placed = harness
        .state_mut()
        .play
        .layout
        .as_mut()
        .expect("laid out")
        .add_widget(Widget::RightHand, None);
    harness.run();
    let before = kept(&harness, "Right hand").expect("added");
    let page = options::page_id(placed);
    let titled = |harness: &mut Harness<'_, Scene>, on: &str| {
        harness
            .state_mut()
            .play
            .widget_change(&page, "titled", Some(on))
            .expect("changed");
        harness.run();
        kept(harness, "Right hand").expect("still there")
    };
    let hidden = titled(&mut harness, "off");
    assert!(
        hidden.min.y > before.min.y + 10.0,
        "{before:?} -> {hidden:?}"
    );
    assert!(
        (hidden.max.y - before.max.y).abs() < 0.5,
        "the bottom stayed"
    );
    let shown = titled(&mut harness, "on");
    assert!(
        (shown.min.y - before.min.y).abs() < 0.5,
        "{before:?} -> {shown:?}"
    );
    assert!((shown.max.y - before.max.y).abs() < 0.5, "and the bottom");

    // Untitled and made taller, its bottom edge dragged far up: down to a
    // line, below where a titled window stops.
    titled(&mut harness, "off");
    let holder = layout(&harness)
        .titled("Right hand")
        .map(|holder| holder.id)
        .expect("its window");
    let tall = egui::Rect::from_min_size(before.min, egui::vec2(before.width(), 120.0));
    if let Some(layout) = harness.state_mut().play.layout.as_mut() {
        layout.set(holder, tall);
    }
    harness.run();
    harness.step();
    harness.step();
    let window = harness
        .get_by_role_and_label(Role::Window, "Right hand")
        .rect();
    let edge = egui::pos2(window.center().x, window.max.y - 2.0);
    let to = edge - egui::vec2(0.0, 100.0);
    harness.hover_at(edge);
    harness.step();
    harness.drag_at(edge);
    harness.step();
    for step in 1..=4u8 {
        harness.hover_at(edge + (to - edge) * (f32::from(step) / 4.0));
        harness.step();
    }
    harness.drop_at(to);
    harness.step();
    harness.step();
    let shrunk = kept(&harness, "Right hand").expect("still there");
    assert!(
        shrunk.height() < crate::layout::SMALLEST.y - 10.0,
        "below a titled window's smallest: {shrunk:?}"
    );
    assert!(shrunk.height() >= crate::widget::LINE, "a line: {shrunk:?}");

    // And its right edge dragged far left: as narrow as it is short, below
    // where a titled window stops, so an orb's window can be square.
    let window = harness
        .get_by_role_and_label(Role::Window, "Right hand")
        .rect();
    let edge = egui::pos2(window.max.x - 2.0, window.center().y);
    let to = edge - egui::vec2(300.0, 0.0);
    harness.hover_at(edge);
    harness.step();
    harness.drag_at(edge);
    harness.step();
    for step in 1..=4u8 {
        harness.hover_at(edge + (to - edge) * (f32::from(step) / 4.0));
        harness.step();
    }
    harness.drop_at(to);
    harness.step();
    harness.step();
    let narrow = kept(&harness, "Right hand").expect("still there");
    assert!(
        narrow.width() < crate::layout::SMALLEST.x - 10.0,
        "below a titled window's smallest: {narrow:?}"
    );
    assert!(
        (narrow.width() - narrow.height()).abs() < 1.0,
        "square at its smallest: {narrow:?}"
    );
}

/// A press at `from` dragged to `to` in four steps and let go there.
fn drag(harness: &mut Harness<'_, Scene>, from: egui::Pos2, to: egui::Pos2) {
    harness.hover_at(from);
    harness.step();
    harness.drag_at(from);
    harness.step();
    for step in 1..=4u8 {
        harness.hover_at(from + (to - from) * (f32::from(step) / 4.0));
        harness.step();
    }
    harness.drop_at(to);
    harness.step();
    harness.step();
}

/// An untitled window shrinks to a line inside its edge, the theme's room
/// inside a window's edge its own: with none, nothing but the edge round
/// the line. The theme's room round a widget gives way, so the line its
/// widget says is whole inside the window, not cut by the padding.
#[test]
fn an_untitled_window_shrinks_to_a_line_inside_its_edge() {
    let mut harness = harness();
    let plain = hydra_ui::theme::Outfit::default();
    let outfit = hydra_ui::theme::Outfit {
        shape: hydra_ui::theme::Shape {
            window_margin: 0,
            pane_padding: 4.0,
            ..plain.shape
        },
        ..plain
    };
    crate::theme::wear(&harness.ctx, &outfit);
    harness.run();
    let placed = harness
        .state_mut()
        .play
        .layout
        .as_mut()
        .expect("laid out")
        .add_widget(Widget::RightHand, None);
    harness.run();
    harness
        .state_mut()
        .play
        .widget_change(&options::page_id(placed), "titled", Some("off"))
        .expect("changed");
    // Its title strip taken off, and the window drawn without it.
    harness.run();
    harness.step();
    harness.step();
    let window = |harness: &Harness<'_, Scene>| {
        harness
            .get_by_role_and_label(Role::Window, "Right hand")
            .rect()
    };
    let at = window(&harness);
    // Shift held, so nothing snaps it to the grid or another window's edge.
    harness.input_mut().modifiers = egui::Modifiers::SHIFT;
    let bottom = egui::pos2(at.center().x, at.max.y - 2.0);
    drag(&mut harness, bottom, bottom - egui::vec2(0.0, 300.0));
    let at = window(&harness);
    let right = egui::pos2(at.max.x - 2.0, at.center().y);
    drag(&mut harness, right, right - egui::vec2(400.0, 0.0));
    harness.input_mut().modifiers = egui::Modifiers::NONE;
    let shrunk = kept(&harness, "Right hand").expect("still there");
    // Its edge alone, no margin inside it: egui's frame round the window.
    let edges = egui::Frame::window(&harness.ctx.global_style()).total_margin();
    assert!(
        edges.sum().y <= 2.0 * outfit.shape.stroke + 2.0,
        "no margin: {edges:?}"
    );
    let least = crate::widget::LINE + edges.sum().y;
    assert!(
        (shrunk.height() - least).abs() < 0.5 && (shrunk.width() - least).abs() < 0.5,
        "a line and its edges each way: {shrunk:?}"
    );
    let window = window(&harness);
    let line = harness
        .query_all_by_label_contains("Right:")
        .map(|node| node.rect())
        .find(|rect| window.contains(rect.center()))
        .expect("its line");
    assert!(
        line.max.y <= window.max.y - edges.bottom + 0.5,
        "whole inside its edge: {line:?} in {window:?}"
    );
}

/// The theme's room round a widget is all taken where the pane has room,
/// and only what leaves a line where it has not.
#[test]
fn the_room_round_a_widget_gives_way_to_its_line() {
    use crate::widget::LINE;
    let roomy = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, 60.0));
    assert_eq!(draw::padded(roomy, 4.0), roomy.shrink(4.0), "all of it");
    let line = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, LINE + 2.0));
    let inside = draw::padded(line, 4.0);
    assert!(
        (inside.height() - LINE).abs() < 0.01,
        "a line left: {inside:?}"
    );
    assert!((inside.width() - 192.0).abs() < 0.01, "across, all of it");
    let short = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, LINE - 6.0));
    let inside = draw::padded(short, 4.0);
    assert!(
        (inside.height() - short.height()).abs() < 0.01,
        "none down, less than a line: {inside:?}"
    );
    assert_eq!(draw::padded(roomy, 0.0), roomy);
}

/// The Layout menu lays the windows out afresh, however they were moved.
#[test]
fn the_layout_can_be_fitted_afresh() {
    let mut harness = harness();
    harness.run();
    let fitted = [kept(&harness, "Vitals"), kept(&harness, "Room")];
    let room = harness
        .state()
        .play
        .layout
        .as_ref()
        .and_then(|layout| layout.titled("Room"))
        .map(|holder| holder.id)
        .expect("a room");
    if let Some(layout) = harness.state_mut().play.layout.as_mut() {
        layout.set(
            room,
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(200.0, 100.0)),
        );
    }
    harness.run();
    open_layout(&mut harness);
    harness.get_by_label("Lay out afresh").click();
    harness.run();
    // The play area can settle by a point between frames, which moves the
    // bottom edges; the windows the menu sat over are exactly as fitted.
    assert_eq!([kept(&harness, "Vitals"), kept(&harness, "Room")], fitted);
    // And on the screen, not only in the layout: shrunk back from the size
    // it had, a frame after it was asked.
    let shown = harness.get_by_label("Room").rect().size();
    let wanted = fitted[1].expect("fitted").size();
    assert!((shown - wanted).length() < 0.5, "{shown:?} for {wanted:?}");
}

/// Drawn with no roundtime: its seconds come from the wall clock, and an
/// image must not depend on how fast the machine rendering it is.
#[test]
fn the_window_as_drawn() {
    let mut harness = pictured();
    crate::fixture::picture(&mut harness, "play");
}

/// The window drawn for a picture: its roundtime cleared, since its
/// seconds come from the wall clock, and an image must not depend on how
/// fast the machine drawing it is.
pub(crate) fn pictured() -> Harness<'static, Scene> {
    let mut scene = Scene::new();
    scene.snapshot.state.roundtime_ends = None;
    let mut harness = Harness::builder()
        .with_size((1000.0, 700.0))
        .renderer(crate::test_gpu::renderer())
        .build_ui_state(|ui, scene: &mut Scene| scene.draw(ui), scene);
    harness.run();
    harness
}

/// The window's layout, once it has one.
fn layout<'a>(harness: &'a Harness<'_, Scene>) -> &'a crate::layout::Layout {
    harness.state().play.layout.as_ref().expect("laid out")
}

mod arrange;
mod drag;
mod drawers;
mod in_use;
mod input;
mod links;
mod menus;
mod pages;
mod tabs;
mod trainer_popup;

/// A frame kit made here at 8 pixels thick, in `frames`' kits as
/// `test_pack/plain`: runs 24 long and 12 deep, a dark rail on the outer 8
/// and a light tooth every repeat reaching 4 further in; the top corners an
/// L, the bottom corners a solid block, as a pack's cut badly may be.
fn made_kit(frames: &std::path::Path) {
    let folder = frames.join("kits").join("test_pack").join("plain");
    std::fs::create_dir_all(&folder).expect("made");
    let rail = image::Rgba([0x60, 0x40, 0x20, 0xff]);
    let tooth = image::Rgba([0xe0, 0xd0, 0xa0, 0xff]);
    let gold = image::Rgba([0xd4, 0xaf, 0x37, 0xff]);
    // A run, along it `long` and `deep` across, its outer side as `outer`
    // says: across, top or bottom; down, left or right.
    let run = |name: &str, across: bool, outer_first: bool| {
        let (long, deep) = (24u32, 12u32);
        let (width, height) = if across { (long, deep) } else { (deep, long) };
        let picture = image::RgbaImage::from_fn(width, height, |x, y| {
            let (along, depth) = if across { (x, y) } else { (y, x) };
            let inward = if outer_first { depth } else { deep - 1 - depth };
            if inward < 8 {
                rail
            } else if along < 4 {
                tooth
            } else {
                image::Rgba([0, 0, 0, 0])
            }
        });
        picture.save(folder.join(name)).expect("saved");
    };
    run("top.png", true, true);
    run("bottom.png", true, false);
    run("left.png", false, true);
    run("right.png", false, false);
    let corner = |name: &str, l_at: Option<(bool, bool)>| {
        let picture = image::RgbaImage::from_fn(16, 16, |x, y| match l_at {
            // An L 8 thick along the sides the corner's outer edges are on.
            Some((left, top)) => {
                let side = if left { x < 8 } else { x >= 8 };
                let end = if top { y < 8 } else { y >= 8 };
                if side || end {
                    gold
                } else {
                    image::Rgba([0, 0, 0, 0])
                }
            }
            None => gold,
        });
        picture.save(folder.join(name)).expect("saved");
    };
    corner("tl.png", Some((true, true)));
    corner("tr.png", Some((false, true)));
    corner("bl.png", None);
    corner("br.png", None);
    std::fs::write(
        folder.join("kit.toml"),
        "bar = 8\noverhang = 4\ncorner = 16\nrun = 24\n",
    )
    .expect("written");
}

/// A theme wearing a frame kit: each window's border is the kit, round its
/// title and what it holds, flush with its edge, egui's own edge gone; the
/// teeth reach in only in each window's top half, and the solid bottom
/// corners are cut to an L the frame's thickness.
#[test]
fn a_framed_window_wears_the_kit_as_its_border() {
    let dir = std::env::temp_dir().join(format!("hydra-play-framed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    made_kit(&crate::frames::frames_in(&dir));
    let mut harness = Harness::builder()
        .with_size((1000.0, 700.0))
        .renderer(crate::test_gpu::renderer())
        .build_ui_state(|ui, scene: &mut Scene| scene.draw(ui), Scene::new());
    let plain = hydra_ui::theme::Outfit::default();
    let outfit = hydra_ui::theme::Outfit {
        frame: Some("test_pack/plain".to_owned()),
        shape: hydra_ui::theme::Shape {
            frame_thickness: 16.0,
            ..plain.shape
        },
        ..plain
    };
    crate::frames::keep_frames(&harness.ctx, &dir);
    crate::theme::wear(&harness.ctx, &outfit);
    harness.run();
    assert!(
        crate::frames::worn(&harness.ctx).is_some(),
        "the kit read and worn"
    );
    harness.run();
    crate::fixture::picture(&mut harness, "framed_play");
    drop(harness);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Windows on layers stack by them, whatever is clicked: Vitals on 2 over
/// Loadout and Injuries on 1, over Room on 0. A click on Room leaves it
/// under them; a click on the lower of the two on layer 1 puts it over the
/// other in the same frame, still under Vitals.
#[test]
fn windows_stack_by_their_layers() {
    let mut harness = harness();
    harness.run();
    let ids: Vec<(&str, u32)> = ["Vitals", "Loadout", "Injuries", "Room"]
        .into_iter()
        .map(|title| {
            let layout = harness.state().play.layout.as_ref().expect("fitted");
            (title, layout.titled(title).expect("a window").id)
        })
        .collect();
    let session = harness.state().play.session;
    if let Some(layout) = harness.state_mut().play.layout.as_mut() {
        for (title, layer) in [("Vitals", 2), ("Loadout", 1), ("Injuries", 1)] {
            let id = ids.iter().find(|(one, _)| *one == title).expect("found").1;
            if let Some(holder) = layout.holders.iter_mut().find(|holder| holder.id == id) {
                holder.set_layer(layer);
            }
        }
    }
    harness.run();
    // Each window's place in egui's order, back to front: where it is
    // drawn now, egui keeping a window's old place on a level it has left.
    let place = |harness: &Harness<'_, Scene>, title: &str| -> usize {
        let id = ids.iter().find(|(one, _)| *one == title).expect("found").1;
        let window = super::holders::id(session, id);
        harness
            .ctx
            .memory(|memory| {
                memory
                    .layer_ids()
                    .position(|layer| layer.id == window && memory.areas().is_visible(&layer))
            })
            .expect("in egui's order")
    };
    let stacked = |harness: &Harness<'_, Scene>| {
        let (vitals, room) = (place(harness, "Vitals"), place(harness, "Room"));
        for title in ["Loadout", "Injuries"] {
            let at = place(harness, title);
            assert!(room < at && at < vitals, "{title} between Room and Vitals");
        }
    };
    stacked(&harness);
    let press = |harness: &mut Harness<'_, Scene>, title: &str| {
        let at = harness.get_by_label(title).rect().center();
        harness.hover_at(at);
        harness.step();
        harness.drag_at(at);
        harness.step();
        harness.drop_at(at);
        harness.step();
    };
    press(&mut harness, "Room");
    stacked(&harness);
    let lower = if place(&harness, "Loadout") < place(&harness, "Injuries") {
        "Loadout"
    } else {
        "Injuries"
    };
    let other = if lower == "Loadout" {
        "Injuries"
    } else {
        "Loadout"
    };
    // Checked the frame it is pressed in: no frame shows it over Vitals.
    let at = harness.get_by_label(lower).rect().center();
    harness.hover_at(at);
    harness.step();
    harness.drag_at(at);
    harness.step();
    assert!(
        place(&harness, lower) > place(&harness, other),
        "{lower} over {other} the frame it is pressed"
    );
    stacked(&harness);
    harness.drop_at(at);
    harness.step();
    stacked(&harness);
}

/// A character's zoom is its layout's: none until stepped, so Hydra's;
/// a step goes from the zoom its window is drawn at, held in Hydra's
/// bounds, and is kept with the layout.
#[test]
fn a_characters_zoom_is_its_layouts() {
    let mut harness = harness();
    harness.run();
    let play = &mut harness.state_mut().play;
    assert_eq!(play.zoom(), None, "Hydra's until stepped");
    assert_eq!(play.zoom_by(1, 1.0), Some(1.1));
    assert_eq!(play.zoom(), Some(1.1));
    assert_eq!(
        play.zoom_by(-30, 1.1),
        Some(hydra_board::own::ZOOM_LEAST),
        "no smaller than Hydra lets"
    );
    let written = serde_json::to_string(play.layout.as_ref().expect("fitted")).expect("written");
    assert!(written.contains("\"zoom\":0.5"), "kept with the layout");
}

/// The title bar's centre sits on the bar's middle, whatever the sides
/// hold; where that would run into the right side's items it slides left
/// just enough to clear them, never onto the left side's.
#[test]
fn the_title_bars_centre_is_on_its_middle() {
    use crate::play::titlebar::Item;
    let centred = |width: f32| {
        let mut harness = Harness::builder()
            .with_size((width, 300.0))
            .build_ui_state(|ui, scene: &mut Scene| scene.draw(ui), Scene::new());
        harness.run();
        if let Some(layout) = harness.state_mut().play.layout.as_mut() {
            layout.title.left = vec![Item::Room];
            layout.title.center = vec![Item::Character, Item::Connection];
            // A wide right side, every menu and switch on it, for the
            // centre to clear.
            layout.title.right = vec![
                Item::Lock,
                Item::Arrange,
                Item::Drawers,
                Item::Layout,
                Item::Keys,
                Item::Log,
                Item::Menu,
                Item::Settings,
                Item::Zoom,
            ];
        }
        // A frame to learn the centre's width, and one to draw it there.
        harness.run();
        harness.run();
        let name = harness.get_by_label("Ashryn").rect();
        let state = harness.get_by_label("Connected").rect();
        let lock = harness.get_by_label("Lock").rect();
        // The room's name in the bar, above the Room widget's.
        let room = harness
            .query_all_by_label_contains("Rawknuckle")
            .map(|node| node.rect())
            .min_by(|a, b| a.min.y.total_cmp(&b.min.y))
            .expect("the room in the bar");
        (name.union(state), lock, room)
    };
    let (group, lock, room) = centred(1400.0);
    assert!(
        (group.center().x - 700.0).abs() < 4.0,
        "on the middle: {group:?}"
    );
    assert!(group.min.x > room.max.x && group.max.x < lock.min.x);
    let (group, lock, room) = centred(1000.0);
    assert!(
        group.max.x <= lock.min.x,
        "clear of the right: {group:?} {lock:?}"
    );
    assert!(
        group.min.x >= room.max.x,
        "clear of the left: {group:?} {room:?}"
    );
    assert!(
        group.center().x < 500.0,
        "slid left of the middle: {group:?}"
    );
}

/// An effect list's page keeps how its rows are drawn with the layout, the
/// list's own, and put back to the default, keeps nothing.
#[test]
fn an_effect_lists_rows_are_its_own_and_kept() {
    let mut harness = harness();
    harness.run();
    let placed = harness
        .state_mut()
        .play
        .layout
        .as_mut()
        .expect("laid out")
        .add_widget(
            Widget::Effects(crate::widget::status::Category::Buffs),
            None,
        );
    let page = options::page_id(placed);
    let mut change = |key: &str, to: Option<&str>| {
        harness
            .state_mut()
            .play
            .widget_change(&page, key, to)
            .expect("changed");
    };
    change("spell_numbers", Some("on"));
    change("bar_gap", Some("2"));
    let rows = layout(&harness)
        .effects
        .get(&placed)
        .cloned()
        .expect("kept");
    assert_eq!(rows.numbers, Some(crate::widget::effects::Said::Number));
    assert_eq!(rows.gap, Some(2));
    let mut change = |key: &str, to: Option<&str>| {
        harness
            .state_mut()
            .play
            .widget_change(&page, key, to)
            .expect("changed");
    };
    change("spell_numbers", None);
    change("bar_gap", None);
    assert!(
        !layout(&harness).effects.contains_key(&placed),
        "nothing kept"
    );
}

/// A drawer's icon put on the bar opens its drawer and shuts it again, and
/// says which it is to a screen reader. A new bar has none.
#[test]
fn a_drawers_icon_opens_and_shuts_it() {
    let mut harness = harness();
    harness.run();
    assert!(
        harness.query_by_label("Left drawer").is_none(),
        "a new bar's"
    );
    bar_with(&mut harness, &[titlebar::Item::LeftDrawer]);
    harness.get_by_label("Left drawer").click();
    harness.run();
    assert!(layout(&harness).drawers.left.open, "open");
    harness.get_by_label("Left drawer").click();
    harness.run();
    assert!(!layout(&harness).drawers.left.open, "shut again");
    assert_eq!(
        titlebar::Item::of_key("left_drawer"),
        Some(titlebar::Item::LeftDrawer)
    );
}
