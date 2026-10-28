//! Arranging custom windows as a player does it:
//! Arrange from the Layout menu, then drags, found as a screen reader finds
//! things.

use super::*;
use crate::layout::{CellRect, CustomGeometry, Holds};
use crate::widget::Widget;

/// Press at `from`, move to `to` frame by frame, and let go.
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

/// The widgets in the window titled `title`, in its cells' order.
fn widgets_in(harness: &Harness<'_, Scene>, title: &str) -> Vec<Widget> {
    match layout(harness).titled(title).map(|holder| &holder.holds) {
        Some(Holds::Custom(custom)) => custom
            .cells
            .iter()
            .flat_map(|cell| cell.tabs.iter().map(|placed| placed.widget.clone()))
            .collect(),
        Some(Holds::One(placed)) => vec![placed.widget.clone()],
        None => Vec::new(),
    }
}

/// A harness drawn once, with Arrange on.
fn arranging<'a>() -> Harness<'a, Scene> {
    let mut harness = harness();
    harness.run();
    harness.state_mut().play.arranging = true;
    harness.run();
    harness
}

/// Arrange put on the top bar is a switch there, lit while it is on: on,
/// each cell of a custom window shows its widget's name; off again, none
/// does. A new custom window turns it on, and the same switch turns it off.
#[test]
fn arrange_from_the_top_bar_shows_each_cell_by_name() {
    let mut harness = harness();
    harness.run();
    bar_with(
        &mut harness,
        &[titlebar::Item::Arrange, titlebar::Item::Layout],
    );
    assert!(
        harness.query_by_label("Right hand").is_none(),
        "off at first"
    );
    harness.get_by_label("Arrange").click();
    harness.run();
    assert!(harness.state().play.arranging);
    for name in ["Health", "Right hand", "Round time", "Exits"] {
        assert!(harness.query_by_label(name).is_some(), "{name}");
    }
    harness.get_by_label("Arrange").click();
    harness.run();
    assert!(!harness.state().play.arranging);
    assert!(harness.query_by_label("Right hand").is_none(), "off again");

    harness.get_by_label("Layout").click();
    harness.run();
    harness.get_by_label("Custom window").click();
    harness.run();
    assert!(harness.state().play.arranging, "a new window turns it on");
    harness.get_by_label("Arrange").click();
    harness.run();
    assert!(!harness.state().play.arranging, "and the switch off");
}

/// With Arrange off, dragging where a widget is takes no widget anywhere.
#[test]
fn with_arrange_off_no_widget_leaves_its_window() {
    let mut harness = harness();
    harness.run();
    let exits = harness
        .get_by_label("Obvious exits: north, out")
        .rect()
        .center();
    drag(&mut harness, exits, egui::pos2(200.0, 300.0));
    assert!(widgets_in(&harness, "Room").contains(&Widget::Exits));
    assert!(layout(&harness).titled("Exits").is_none());
}

/// A cell dragged inside its window lands snapped: taken to the bottom, it
/// sits on the inside's bottom edge.
#[test]
fn a_cell_moves_and_snaps_inside_its_window() {
    let mut harness = arranging();
    let right = harness.get_by_label("Right hand").rect();
    drag(
        &mut harness,
        right.center(),
        right.center() + egui::vec2(0.0, 44.0),
    );
    let Some(Holds::Custom(loadout)) = layout(&harness)
        .titled("Loadout")
        .map(|holder| &holder.holds)
    else {
        panic!("a custom window");
    };
    let cell = loadout
        .cells
        .iter()
        .find(|cell| {
            cell.shown()
                .is_some_and(|shown| shown.widget == Widget::RightHand)
        })
        .map(crate::layout::Cell::rect)
        .expect("still there");
    assert!(
        (cell.max.y - loadout.inside().y).abs() < 0.01,
        "on the bottom edge: {cell:?} in {:?}",
        loadout.inside()
    );
    assert!(
        (cell.height() - crate::widget::LINE).abs() < 0.01,
        "a move keeps its size"
    );
}

/// A cell moved partway past its window's edge, the pointer still inside,
/// is slid back in whole.
#[test]
fn a_cell_moved_partway_out_is_slid_back_in() {
    let mut harness = arranging();
    let right = harness.get_by_label("Right hand").rect();
    drag(
        &mut harness,
        right.center(),
        right.center() + egui::vec2(40.0, 0.0),
    );
    let Some(Holds::Custom(loadout)) = layout(&harness)
        .titled("Loadout")
        .map(|holder| &holder.holds)
    else {
        panic!("a custom window");
    };
    let cell = loadout
        .cells
        .iter()
        .find(|cell| {
            cell.shown()
                .is_some_and(|shown| shown.widget == Widget::RightHand)
        })
        .map(crate::layout::Cell::rect)
        .expect("still there");
    assert!(cell.max.x <= loadout.inside().x + 0.01, "{cell:?}");
    assert!(
        cell.min.x.abs() < 0.01,
        "as wide as the inside, so back at its left: {cell:?}"
    );
}

/// A cell's edge dragged moves that edge only.
#[test]
fn a_cells_edge_resizes_it() {
    let mut harness = arranging();
    let clock = harness.get_by_label("Round time").rect();
    let before = clock;
    drag(
        &mut harness,
        egui::pos2(clock.max.x - 2.0, clock.center().y),
        egui::pos2(clock.max.x - 42.0, clock.center().y),
    );
    let after = harness.get_by_label("Round time").rect();
    assert!(
        after.width() < before.width() - 20.0,
        "{before:?} -> {after:?}"
    );
    assert!(
        (after.min.x - before.min.x).abs() < 0.5,
        "the left edge stayed"
    );
}

/// A widget dragged out of its custom window into the open becomes a
/// standalone window there; the rest of its window stays.
#[test]
fn a_widget_dragged_out_gets_a_window_of_its_own() {
    let mut harness = arranging();
    let exits = harness.get_by_label("Exits").rect().center();
    drag(&mut harness, exits, egui::pos2(200.0, 300.0));
    assert_eq!(widgets_in(&harness, "Exits"), [Widget::Exits]);
    assert!(!widgets_in(&harness, "Room").contains(&Widget::Exits));
    assert!(widgets_in(&harness, "Room").contains(&Widget::Creatures));
}

/// With Arrange on, a standalone window dropped on a custom window joins
/// it; with it off, the same drop leaves it a window of its own.
#[test]
fn a_window_dropped_on_a_custom_window_joins_it_only_when_arranging() {
    for arrange in [false, true] {
        let mut harness = harness();
        harness.run();
        harness.state_mut().play.arranging = arrange;
        harness.run();
        let hunt = harness.get_by_label("Injuries").rect();
        let grip = egui::pos2(hunt.center().x, hunt.min.y + 12.0);
        let room = harness.get_by_label("a kobold").rect().center();
        drag(&mut harness, grip, room);
        let joined = widgets_in(&harness, "Room").contains(&Widget::Injuries);
        assert_eq!(joined, arrange, "arranging: {arrange}");
        assert_eq!(layout(&harness).titled("Injuries").is_some(), !arrange);
    }
}

/// A new custom window comes empty, saying how to fill it, with Arrange on.
#[test]
fn a_new_custom_window_comes_empty_and_arranging() {
    let mut harness = harness();
    harness.run();
    open_layout(&mut harness);
    harness.get_by_label("Custom window").click();
    harness.run();
    harness.run();
    assert!(harness.state().play.arranging);
    assert!(widgets_in(&harness, "Custom window").is_empty());
    assert!(layout(&harness).titled("Custom window").is_some());
    assert!(
        harness
            .query_by_label_contains("drop widgets here")
            .is_some()
    );
}

/// Resized over a custom window, a standalone window stays its own: only a
/// window carried there joins. Hunt is put in open space first, level with
/// the room, so its right edge is its own to drag.
#[test]
fn a_window_resized_over_a_custom_window_stays_its_own() {
    let mut harness = arranging();
    let room = harness.get_by_label("Targets").rect().center();
    let hunt = layout(&harness)
        .titled("Injuries")
        .map(|holder| holder.id)
        .expect("a hunt");
    let area_top = harness.get_by_label("Story").rect().min.y;
    if let Some(layout) = harness.state_mut().play.layout.as_mut() {
        let at = egui::pos2(100.0, room.y - area_top - 60.0);
        layout.set(
            hunt,
            egui::Rect::from_min_size(at, egui::vec2(260.0, 110.0)),
        );
    }
    // egui takes a new size a frame after it is given.
    harness.run();
    harness.step();
    harness.step();
    let window = harness.get_by_label("Injuries").rect();
    let before = kept(&harness, "Injuries").expect("laid out");
    let edge = egui::pos2(window.max.x - 2.0, room.y);
    drag(&mut harness, edge, egui::pos2(room.x, room.y));
    let after = kept(&harness, "Injuries").expect("still its own");
    assert!(
        after.width() > before.width() + 100.0,
        "{before:?} -> {after:?}"
    );
    assert_eq!(widgets_in(&harness, "Injuries"), [Widget::Injuries]);
    assert!(!widgets_in(&harness, "Room").contains(&Widget::Injuries));
}

/// A cell's edge dragged past its window stops at the window's edge, and
/// the cell stays in its window: only a moved widget leaves.
#[test]
fn a_cell_resized_past_its_window_stays_in_it() {
    let mut harness = arranging();
    let clock = harness.get_by_label("Round time").rect();
    drag(
        &mut harness,
        egui::pos2(clock.center().x, clock.max.y - 2.0),
        egui::pos2(clock.center().x, clock.max.y + 200.0),
    );
    assert!(widgets_in(&harness, "Loadout").contains(&Widget::Roundtime));
    let Some(Holds::Custom(loadout)) = layout(&harness)
        .titled("Loadout")
        .map(|holder| &holder.holds)
    else {
        panic!("a custom window");
    };
    for cell in &loadout.cells {
        assert!(
            cell.rect().max.y <= loadout.inside().y + 0.01,
            "{:?}",
            cell.rect()
        );
    }
}

/// What arranging did is kept under the character's game and name.
#[test]
fn an_arranged_layout_is_kept_by_name() {
    let dir = std::env::temp_dir().join(format!("hydra-arrange-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut scene = Scene::new();
    scene.play = Play::new(0, "Ashryn", Some("Prime".to_owned()), Some(dir.clone()));
    scene.play.room_parts = true;
    let mut harness = Harness::builder()
        .with_size((1000.0, 700.0))
        .build_ui_state(|ui, scene: &mut Scene| scene.draw(ui), scene);
    harness.run();
    harness.state_mut().play.arranging = true;
    harness.run();
    let exits = harness.get_by_label("Exits").rect().center();
    drag(&mut harness, exits, egui::pos2(200.0, 300.0));
    assert!(dir.join("prime_ashryn.json").exists(), "by game and name");
    let reopened = Play::new(0, "Ashryn", Some("Prime".to_owned()), Some(dir.clone()));
    let kept = reopened
        .layout
        .as_ref()
        .and_then(|layout| layout.titled("Exits"));
    assert!(matches!(
        kept.map(|holder| &holder.holds),
        Some(Holds::One(_))
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

/// While a widget is dragged out of its window, its name follows the
/// pointer, where it would land.
#[test]
fn a_widget_dragged_out_shows_where_it_goes() {
    let mut scene = Scene::new();
    scene.snapshot.state.roundtime_ends = None;
    let mut harness = Harness::builder()
        .with_size((1000.0, 700.0))
        .renderer(crate::test_gpu::renderer())
        .build_ui_state(|ui, scene: &mut Scene| scene.draw(ui), scene);
    harness.run();
    harness.state_mut().play.arranging = true;
    harness.run();
    let exits = harness.get_by_label("Exits").rect().center();
    let to = egui::pos2(300.0, 300.0);
    harness.hover_at(exits);
    harness.step();
    harness.drag_at(exits);
    harness.step();
    for step in 1..=4u8 {
        harness.hover_at(exits + (to - exits) * (f32::from(step) / 4.0));
        harness.step();
    }
    crate::fixture::picture(&mut harness, "arrange");
    harness.drop_at(to);
    harness.step();
}

/// The grid shows once a window moves, never for a click on one, and goes
/// when it is let go.
#[test]
fn the_grid_shows_only_once_a_window_moves() {
    let mut harness = harness();
    harness.run();
    let window = harness.get_by_label("Room").rect();
    let grip = egui::pos2(window.center().x, window.min.y + 12.0);
    harness.hover_at(grip);
    harness.step();
    harness.drag_at(grip);
    harness.step();
    harness.step();
    assert!(
        harness.state().play.moving == super::holders::Moving::Not,
        "a press alone shows no grid"
    );
    harness.hover_at(grip + egui::vec2(-40.0, 30.0));
    harness.step();
    harness.step();
    assert!(
        harness.state().play.moving != super::holders::Moving::Not,
        "moving, it shows"
    );
    harness.drop_at(grip + egui::vec2(-40.0, 30.0));
    harness.step();
    harness.step();
    assert!(
        harness.state().play.moving == super::holders::Moving::Not,
        "let go, it goes"
    );
}

/// A click on a window shows no grid even when egui draws it off where its
/// layout keeps it -- kept past the play area's edge, and drawn inside it:
/// a click is not a drag, though that difference reads as a move at the
/// press.
#[test]
fn a_click_on_a_window_drawn_off_its_place_shows_no_grid() {
    let mut harness = harness();
    harness.run();
    if let Some(layout) = harness.state_mut().play.layout.as_mut() {
        let ids: Vec<u32> = layout.holders.iter().map(|holder| holder.id).collect();
        for id in ids {
            if let Some(rect) = layout.rect(id) {
                layout.set(id, rect.translate(egui::vec2(0.0, 2000.0)));
            }
        }
    }
    harness.run();
    let window = harness.get_by_label("Room").rect();
    let grip = egui::pos2(window.center().x, window.min.y + 12.0);
    harness.hover_at(grip);
    harness.step();
    harness.drag_at(grip);
    harness.step();
    harness.step();
    assert!(
        harness.state().play.moving == super::holders::Moving::Not,
        "a press alone shows no grid"
    );
    harness.drop_at(grip);
    harness.step();
}

/// A switch flipped in the Menu's *Layout* list leaves the menu open:
/// Arrange on and off, Lock on and off, and the list still showing; an
/// entry that opens something, *Custom window*, closes it.
#[test]
fn a_switch_leaves_the_menu_open() {
    let mut harness = harness();
    harness.run();
    open_layout(&mut harness);
    harness.get_by_label("Arrange").click();
    harness.run();
    assert!(harness.state().play.arranging);
    assert!(harness.query_by_label("Lock").is_some(), "still open");
    harness.get_by_label("Arrange").click();
    harness.run();
    assert!(!harness.state().play.arranging);
    harness.get_by_label("Lock").click();
    harness.run();
    assert!(layout(&harness).locked);
    harness.get_by_label("Lock").click();
    harness.run();
    assert!(!layout(&harness).locked);
    assert!(
        harness.query_by_label("Custom window").is_some(),
        "still open"
    );
    harness.get_by_label("Custom window").click();
    harness.run();
    assert!(harness.query_by_label("Lock").is_none(), "closed");
}

/// The Menu's *Layout* list sets the arranging guides beside Arrange and
/// Lock: each on a slider, one moved off Hydra's own with a mark that puts
/// it back, the change kept with the layout and the list left open; the
/// title bar's page is offered after them.
#[test]
fn the_layout_list_sets_the_guides() {
    let mut harness = harness();
    harness.run();
    let plain = crate::layout::Guides::default();
    if let Some(layout) = harness.state_mut().play.layout.as_mut() {
        let mut guides = layout.guides();
        guides.grid = plain.grid + 11.0;
        layout.set_guides(guides);
    }
    open_layout(&mut harness);
    for name in ["Grid", "Grid lines", "Veil", "Title bar settings..."] {
        // (a slider's name labels its value too)
        assert!(harness.query_all_by_label(name).next().is_some(), "{name}");
    }
    harness.get_by_label("\u{21ba}").click();
    harness.run();
    assert!((layout(&harness).guides().grid - plain.grid).abs() < f32::EPSILON);
    assert!(
        harness.query_by_label("\u{21ba}").is_none(),
        "Hydra's own again"
    );
    assert!(harness.query_by_label("Lock").is_some(), "still open");
}

/// Locked, no window moves: a drag leaves each where it was, Arrange cannot
/// be turned on, and the lock is kept with the layout. (Lock and Arrange
/// put on the bar.)
#[test]
fn a_locked_window_stays_where_it_is() {
    let mut harness = harness();
    harness.run();
    bar_with(
        &mut harness,
        &[titlebar::Item::Lock, titlebar::Item::Arrange],
    );
    harness.get_by_label("Lock").click();
    harness.run();
    assert!(layout(&harness).locked);
    let before = layout(&harness)
        .titled("Room")
        .map(crate::layout::Holder::rect);
    let window = harness.get_by_label("Room").rect();
    let grip = egui::pos2(window.center().x, window.min.y + 12.0);
    drag(&mut harness, grip, grip + egui::vec2(-80.0, 60.0));
    assert_eq!(
        layout(&harness)
            .titled("Room")
            .map(crate::layout::Holder::rect),
        before,
        "it stayed"
    );
    harness.get_by_label("Arrange").click();
    harness.run();
    assert!(!harness.state().play.arranging, "no arranging while locked");
    harness.get_by_label("Lock").click();
    harness.run();
    assert!(!layout(&harness).locked, "unlocked");
}

/// The cells of the custom window titled `title`, from its inside's top
/// left.
fn cells_of(harness: &Harness<'_, Scene>, title: &str) -> Vec<egui::Rect> {
    match layout(harness).titled(title).map(|holder| &holder.holds) {
        Some(Holds::Custom(custom)) => custom.cells.iter().map(crate::layout::Cell::rect).collect(),
        _ => Vec::new(),
    }
}

/// A custom window's bottom edge dragged down leaves its cells as wide as
/// they were: egui lays a window out once at its narrowest as a resize
/// begins, and that pass is not the window's size, so its bars keep their
/// width. Vitals is put in open space first, so its bottom edge is its own
/// to drag.
#[test]
fn a_custom_window_grown_down_keeps_its_cells_widths() {
    let mut harness = harness();
    harness.run();
    let vitals = layout(&harness)
        .titled("Vitals")
        .map(|holder| holder.id)
        .expect("vitals");
    if let Some(layout) = harness.state_mut().play.layout.as_mut() {
        let at = egui::Rect::from_min_size(egui::pos2(100.0, 150.0), egui::vec2(334.0, 130.0));
        layout.set(vitals, at);
        // The bars made narrower than the window, each its own width.
        let holder = layout.holders.iter_mut().find(|holder| holder.id == vitals);
        if let Some(Holds::Custom(custom)) = holder.map(|holder| &mut holder.holds) {
            for (cell, wide) in custom.cells.iter_mut().zip([30.0, 50.0, 70.0, 90.0]) {
                let at = cell.rect();
                cell.set(egui::Rect::from_min_size(
                    at.min,
                    egui::vec2(wide, at.height()),
                ));
            }
        }
    }
    // egui takes a new size a frame after it is given.
    harness.run();
    harness.step();
    harness.step();
    let before = cells_of(&harness, "Vitals");
    let window = harness.get_by_label("Vitals").rect();
    let edge = egui::pos2(window.center().x, window.max.y - 2.0);
    drag(&mut harness, edge, edge + egui::vec2(0.0, 40.0));
    harness.run();
    let after = cells_of(&harness, "Vitals");
    assert!(
        before.iter().any(|cell| cell.width() < 150.0),
        "cells side by side: {before:?}"
    );
    let across = |cells: &[egui::Rect]| -> Vec<egui::Rangef> {
        cells.iter().map(egui::Rect::x_range).collect()
    };
    let (was, now) = (across(&before), across(&after));
    assert!(
        was.len() == now.len()
            && was
                .iter()
                .zip(&now)
                .all(|(a, b)| (a.min - b.min).abs() < 0.5 && (a.max - b.max).abs() < 0.5),
        "{was:?} -> {now:?}"
    );
    let grown = kept(&harness, "Vitals").expect("laid out").height();
    assert!(grown > 150.0, "it grew: {grown}");
}

/// Vitals in open space, its bars narrowed, its right edge dragged 100
/// points further, with Arrange `on` or off: its cells before and after.
fn widened(on: bool) -> (Vec<egui::Rect>, Vec<egui::Rect>) {
    let mut harness = harness();
    harness.run();
    harness.state_mut().play.arranging = on;
    let vitals = layout(&harness)
        .titled("Vitals")
        .map(|holder| holder.id)
        .expect("vitals");
    if let Some(layout) = harness.state_mut().play.layout.as_mut() {
        let at = egui::Rect::from_min_size(egui::pos2(100.0, 150.0), egui::vec2(334.0, 130.0));
        layout.set(vitals, at);
        let holder = layout.holders.iter_mut().find(|holder| holder.id == vitals);
        if let Some(Holds::Custom(custom)) = holder.map(|holder| &mut holder.holds) {
            for (cell, wide) in custom.cells.iter_mut().zip([60.0, 80.0, 100.0, 120.0]) {
                let at = cell.rect();
                cell.set(egui::Rect::from_min_size(
                    at.min,
                    egui::vec2(wide, at.height()),
                ));
            }
        }
    }
    harness.run();
    harness.step();
    harness.step();
    let before = cells_of(&harness, "Vitals");
    let was = kept(&harness, "Vitals").expect("laid out").width();
    let window = harness.get_by_label("Vitals").rect();
    let edge = egui::pos2(window.max.x - 2.0, window.center().y);
    drag(&mut harness, edge, edge + egui::vec2(100.0, 0.0));
    harness.run();
    let grown = kept(&harness, "Vitals").expect("laid out").width();
    assert!(grown > was + 50.0, "it grew: {was} -> {grown}");
    (before, cells_of(&harness, "Vitals"))
}

/// With Arrange on, a window resized leaves its widgets their size, room
/// made for arranging them; with it off, they grow with it.
#[test]
fn arranging_a_window_resized_leaves_its_widgets_their_size() {
    let (before, after) = widened(true);
    assert!(
        after.len() == before.len()
            && after
                .iter()
                .zip(&before)
                .all(|(now, was)| (now.width() - was.width()).abs() < 0.5),
        "arranging, their size: {before:?} -> {after:?}"
    );
    let (before, after) = widened(false);
    assert!(
        after
            .iter()
            .zip(&before)
            .all(|(now, was)| now.width() > was.width() + 10.0),
        "not arranging, they grow: {before:?} -> {after:?}"
    );
}
