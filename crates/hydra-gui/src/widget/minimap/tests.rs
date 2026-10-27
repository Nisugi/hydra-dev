//! The minimap's tests: its pictures, its clicks, its camera.

use std::sync::Arc;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use hydra_map::{SceneDoor, SceneLabel, SceneRoom};

use super::*;

/// A town of four street rooms, a shop off the middle one, a dock by
/// a line with no direction, a far link drawn as marks, and a named
/// place's way in.
///
/// ```text
/// 1 --- 2 --- 3        (you at 2)
///       |\
///       4  5 shop      6 dock, by `go dock` from 3; 7 far, marks from 1
/// ```
fn town() -> MapScene {
    let room = |id: u32, cell: (i32, i32), building: Option<usize>| SceneRoom {
        id,
        cell,
        title: format!("[Room {id}]"),
        building,
        paths: "Obvious paths: east, west".to_owned(),
        marks: if id == 3 {
            vec!["healer".to_owned()]
        } else {
            Vec::new()
        },
    };
    let line = |a: u32, b: u32, kind: EdgeKind, path: &[(f32, f32)], building| SceneEdge {
        a,
        b,
        kind,
        path: path.to_vec(),
        label: None,
        building,
    };
    MapScene {
        area: "test-town".to_owned(),
        rooms: vec![
            room(1, (0, 0), None),
            room(2, (4, 0), None),
            room(3, (8, 0), None),
            room(4, (4, 4), None),
            room(5, (5, 1), Some(0)),
            room(6, (8, 4), None),
            room(7, (30, 0), None),
        ],
        edges: vec![
            line(1, 2, EdgeKind::Directional, &[(0.0, 0.0), (4.0, 0.0)], None),
            line(2, 3, EdgeKind::Directional, &[(4.0, 0.0), (8.0, 0.0)], None),
            line(2, 4, EdgeKind::Directional, &[(4.0, 0.0), (4.0, 4.0)], None),
            line(2, 5, EdgeKind::Connector, &[(4.0, 0.0), (5.0, 1.0)], None),
            line(
                3,
                6,
                EdgeKind::Connector,
                &[(8.0, 0.0), (9.0, 2.0), (8.0, 4.0)],
                None,
            ),
            line(1, 7, EdgeKind::Stub, &[(0.0, 0.0), (30.0, 0.0)], None),
        ],
        doors: vec![SceneDoor {
            street: 4,
            inside: 40,
            at: (4.0, 4.45),
            place: "Angargreft".to_owned(),
            named: true,
            marks: Vec::new(),
        }],
        buildings: vec!["Shop".to_owned()],
        labels: vec![SceneLabel {
            text: "Shop".to_owned(),
            at: (5.0, 1.0),
            building: Some(0),
        }],
        min: (0, 0),
        max: (30, 4),
        by_id: hydra_map::ById::default(),
    }
}

pub(crate) fn drawn(view: MinimapView) -> Harness<'static, ()> {
    drawn_at(view, 1.0)
}

/// [`drawn`], each point `pixels_per_point` pixels.
pub(crate) fn drawn_at(view: MinimapView, pixels_per_point: f32) -> Harness<'static, ()> {
    Harness::builder()
        .with_size((260.0, 200.0))
        .with_pixels_per_point(pixels_per_point)
        .build_ui(move |ui| {
            minimap(ui, Some(&view), Id::new("minimap"), true, still());
        })
}

/// The default look with nothing moving on it: a picture is of a still map,
/// and marks that run along a route never come to rest.
fn still() -> MinimapLook {
    MinimapLook {
        flow: false,
        ..MinimapLook::default()
    }
}

/// You in the town at `room`.
pub(crate) fn here(room: u32) -> MinimapView {
    MinimapView::Here {
        scene: Arc::new(town()),
        room,
        next_door: Vec::new(),
        route: None,
    }
}

/// A farm next door, two rooms, joined east of room 3 at (8, 0): drawn
/// from (12, 0).
fn farm() -> NextDoor {
    NextDoor {
        scene: Arc::new(MapScene {
            area: "test-farm".to_owned(),
            rooms: vec![
                SceneRoom {
                    id: 90,
                    cell: (0, 0),
                    title: "[Farm, Gate]".to_owned(),
                    building: None,
                    paths: String::new(),
                    marks: Vec::new(),
                },
                SceneRoom {
                    id: 91,
                    cell: (4, 0),
                    title: "[Farm, Barn]".to_owned(),
                    building: None,
                    paths: String::new(),
                    marks: Vec::new(),
                },
            ],
            edges: vec![SceneEdge {
                a: 90,
                b: 91,
                kind: EdgeKind::Directional,
                path: vec![(0.0, 0.0), (4.0, 0.0)],
                label: None,
                building: None,
            }],
            ..MapScene::default()
        }),
        offset: (12.0, 0.0),
        ring: 1,
    }
}

/// The town with the farm next door, you at `room` of `scene`.
fn with_farm(room: u32) -> MinimapView {
    MinimapView::Here {
        scene: Arc::new(town()),
        room,
        next_door: vec![farm()],
        route: None,
    }
}

/// The farm next door is drawn dimmed beside the town, and a room of it
/// is clicked like one of the town's.
#[test]
fn a_map_next_door_is_drawn_dimmed_and_clicked() {
    let mut harness = drawn(with_farm(3));
    harness.run();
    crate::fixture::picture(&mut harness, "minimap_next_door");
    let (town, farm) = (town(), farm());
    let layers = [(&town, Vec2::ZERO), (farm.scene.as_ref(), vec2(12.0, 0.0))];
    assert_eq!(hit(&layers, vec2(16.1, 0.0), 0.5), Some(91));
}

/// Walking from the town into the farm: the farm is now the sheet, the
/// town next door to it, and the view moves by where the farm was drawn,
/// so it does not jump.
#[test]
fn crossing_into_a_map_next_door_does_not_jump() {
    let view = Arc::new(std::sync::Mutex::new(with_farm(3)));
    let shown = Arc::clone(&view);
    let mut harness = Harness::builder()
        .with_size((260.0, 200.0))
        .build_ui(move |ui| {
            let view = shown.lock().expect("unpoisoned").clone();
            minimap(ui, Some(&view), Id::new("minimap"), true, still());
        });
    harness.run();
    let camera = |harness: &Harness<'_, ()>| {
        harness
            .ctx
            .data(|d| d.get_temp::<Camera>(Id::new("minimap")))
            .expect("kept")
    };
    let before = camera(&harness).centre;
    // On the farm's own sheet the town is drawn at (-12, 0).
    let town = NextDoor {
        scene: Arc::new(town()),
        offset: (-12.0, 0.0),
        ring: 1,
    };
    *view.lock().expect("unpoisoned") = MinimapView::Here {
        scene: Arc::clone(&farm().scene),
        room: 90,
        next_door: vec![town],
        route: None,
    };
    harness.run();
    assert_eq!(
        camera(&harness).centre,
        before + vec2(-12.0, 0.0),
        "the view moved with the sheet"
    );
}

/// The town, you at its middle room.
#[test]
fn the_minimap_draws_the_area_and_you() {
    let mut harness = drawn(here(2));
    harness.run();
    crate::fixture::picture(&mut harness, "minimap");
}

/// In the shop, the shop, and the rest of the town dimmed round it,
/// zoomed in.
#[test]
fn in_a_place_the_rest_is_dimmed() {
    let mut harness = drawn(here(5));
    harness.run();
    crate::fixture::picture(&mut harness, "minimap_inside");
}

/// Into the shop, the camera glides to the inside zoom; back out, to
/// the outside one, whatever the wheel did in between.
#[test]
fn a_door_crossed_zooms_to_that_sides_default() {
    let view = Arc::new(std::sync::Mutex::new(here(2)));
    let shown = Arc::clone(&view);
    let mut harness = Harness::builder()
        .with_size((260.0, 200.0))
        .build_ui(move |ui| {
            let view = shown.lock().expect("unpoisoned").clone();
            minimap(ui, Some(&view), Id::new("minimap"), true, still());
        });
    let camera = |harness: &Harness<'_, ()>| {
        harness
            .ctx
            .data(|d| d.get_temp::<Camera>(Id::new("minimap")))
            .expect("kept")
    };
    harness.run();
    assert!((camera(&harness).zoom - ZOOM).abs() < 1e-3);
    *view.lock().expect("unpoisoned") = here(5);
    harness.run();
    let inside = camera(&harness);
    assert!((inside.zoom - ZOOM_INSIDE).abs() < 1e-3);
    assert!(inside.glide.is_some(), "it glides in");
    *view.lock().expect("unpoisoned") = here(2);
    harness.run();
    assert!((camera(&harness).zoom - ZOOM).abs() < 1e-3);
}

/// A glide eases from where it was to where it goes over `GLIDE`.
#[test]
fn a_glide_eases_there() {
    let camera = Camera {
        centre: vec2(10.0, 0.0),
        zoom: 20.0,
        follow: true,
        area: 0,
        inside: true,
        glide: Some((vec2(0.0, 0.0), 10.0, 1.0)),
    };
    assert_eq!(camera.drawn(1.0), (vec2(0.0, 0.0), 10.0));
    assert_eq!(camera.drawn(1.0 + GLIDE / 2.0), (vec2(5.0, 0.0), 15.0));
    assert_eq!(camera.drawn(2.0), (vec2(10.0, 0.0), 20.0));
}

/// What one click at `at` with `modifiers`, by `button`, asks of the
/// minimap showing `view`; `own` false for another character's.
fn click(
    view: MinimapView,
    own: bool,
    at: Pos2,
    button: egui::PointerButton,
    modifiers: egui::Modifiers,
) -> Option<Clicked> {
    let asked = Arc::new(std::sync::Mutex::new(None));
    let out = Arc::clone(&asked);
    let mut harness = Harness::builder()
        .with_size((260.0, 200.0))
        .build_ui(move |ui| {
            if let Some(clicked) = minimap(ui, Some(&view), Id::new("minimap"), own, still()) {
                *out.lock().expect("unpoisoned") = Some(clicked);
            }
        });
    harness.run();
    for pressed in [true, false] {
        harness
            .input_mut()
            .events
            .push(egui::Event::PointerMoved(at));
        harness.input_mut().events.push(egui::Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers,
        });
        harness.input_mut().modifiers = modifiers;
        harness.run();
    }
    // A click is held until no second one can come.
    for _ in 0..60 {
        harness.step();
    }
    asked.lock().expect("unpoisoned").clone()
}

/// What a double-click at `at` asks of the minimap showing `view`.
fn double_click(view: MinimapView, at: Pos2) -> Option<Clicked> {
    let asked = Arc::new(std::sync::Mutex::new(None));
    let out = Arc::clone(&asked);
    let mut harness = Harness::builder()
        .with_size((260.0, 200.0))
        .with_step_dt(1.0 / 60.0)
        .build_ui(move |ui| {
            if let Some(clicked) = minimap(ui, Some(&view), Id::new("minimap"), true, still()) {
                *out.lock().expect("unpoisoned") = Some(clicked);
            }
        });
    harness.run();
    for pressed in [true, false, true, false] {
        harness
            .input_mut()
            .events
            .push(egui::Event::PointerMoved(at));
        harness.input_mut().events.push(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.step();
    }
    for _ in 0..60 {
        harness.step();
    }
    asked.lock().expect("unpoisoned").clone()
}

/// A double-click comes back to you and asks nothing else: not the walk
/// a single click on the way's goal would start.
#[test]
fn a_double_click_on_the_goal_does_not_walk() {
    let MinimapView::Here {
        scene, next_door, ..
    } = here(2)
    else {
        unreachable!("here is here");
    };
    let routed = MinimapView::Here {
        scene,
        room: 2,
        next_door,
        route: Some(Arc::new(hydra_map::ShownRoute {
            rooms: vec![1, 2, 3],
        })),
    };
    let goal = Pos2::new(4.0f32.mul_add(ZOOM, 130.0), 100.0);
    assert_eq!(double_click(routed, goal), None);
}

/// The clicks: Shift says the room in the story, Ctrl its number and
/// title; a plain click shows the way there; one on another character's
/// minimap does nothing. You are at room 2, the view's middle (130, 100); room 3 is
/// four cells east, `ZOOM` pixels a cell.
#[test]
fn shift_and_ctrl_say_the_room() {
    use egui::{Modifiers, PointerButton::Primary};
    let three = Pos2::new(4.0f32.mul_add(ZOOM, 130.0), 100.0);
    assert_eq!(
        click(here(2), true, three, Primary, Modifiers::SHIFT),
        Some(Clicked::Room {
            id: 3,
            brief: false
        })
    );
    assert_eq!(
        click(here(2), true, three, Primary, Modifiers::COMMAND),
        Some(Clicked::Room { id: 3, brief: true })
    );
    assert_eq!(
        click(here(2), true, three, Primary, Modifiers::NONE),
        Some(Clicked::Command("route2 3 --brief".to_owned()))
    );
    assert_eq!(click(here(2), true, three, Primary, Modifiers::ALT), None);
    assert_eq!(
        click(here(2), false, three, Primary, Modifiers::SHIFT),
        None
    );
}

/// A click finds the room drawn nearest it within reach, or the place
/// behind a way-in dot; nothing out of reach.
#[test]
fn a_click_finds_the_room_or_the_dot() {
    let town = town();
    let layers = [(&town, Vec2::ZERO)];
    assert_eq!(hit(&layers, vec2(8.2, 0.1), 0.5), Some(3));
    assert_eq!(hit(&layers, vec2(4.0, 4.4), 0.2), Some(40));
    assert_eq!(hit(&layers, vec2(20.0, 2.0), 0.5), None);
}

/// A drawn room is where you are, with its building; a room drawn only
/// as a dot is at the dot; a room drawn neither way is nowhere.
#[test]
fn you_are_at_your_room_or_its_dot() {
    let town = town();
    assert_eq!(whereabouts(&town, 5), Some((vec2(5.0, 1.0), Some(0))));
    assert_eq!(whereabouts(&town, 40), Some((vec2(4.0, 4.45), None)));
    assert_eq!(whereabouts(&town, 99), None);
}

/// Nothing to draw says why, where the map would be.
#[test]
fn waiting_says_why() {
    let mut harness = drawn(MinimapView::Waiting(
        "Laying out the map: 3 of 207 areas.".to_owned(),
    ));
    harness.run();
    crate::fixture::picture(&mut harness, "minimap_waiting");
}

/// The camera stays put while you are in the middle of the view, and
/// moves only as far as brings you back to its edge.
#[test]
fn the_camera_moves_only_past_the_dead_zone() {
    let mut camera = Camera {
        centre: vec2(0.0, 0.0),
        zoom: 9.0,
        follow: true,
        area: 0,
        inside: false,
        glide: None,
    };
    // A view 180 by 180 pixels at 9 a cell is 20 cells; the dead zone
    // 6 either way.
    let size = vec2(180.0, 180.0);
    keep_in_view(&mut camera, vec2(5.0, -5.0), size, DEAD_ZONE);
    assert_eq!(camera.centre, vec2(0.0, 0.0), "moved inside the dead zone");
    keep_in_view(&mut camera, vec2(10.0, 0.0), size, DEAD_ZONE);
    assert_eq!(
        camera.centre,
        vec2(4.0, 0.0),
        "moved past what brings you back"
    );
}

/// Kept centred, the camera puts you in the middle with every step.
#[test]
fn kept_centred_the_camera_moves_with_every_step() {
    let mut camera = Camera {
        centre: vec2(0.0, 0.0),
        zoom: 9.0,
        follow: true,
        area: 0,
        inside: false,
        glide: None,
    };
    let size = vec2(180.0, 180.0);
    keep_in_view(&mut camera, vec2(1.0, -2.0), size, 0.0);
    assert_eq!(camera.centre, vec2(1.0, -2.0));
    let mut look = MinimapLook::default();
    assert!(!look.centred, "off until chosen");
    look::set(&mut look, "centred", Some("on")).unwrap();
    assert!(look.centred);
    assert!(look::set(&mut look, "centred", Some("maybe")).is_err());
    look::set(&mut look, "centred", None).unwrap();
    assert!(!look.centred, "back to its default");
    let kept: MinimapLook =
        serde_json::from_str(r#"{"outside":7.0,"inside":16.0,"maps_out":1}"#).unwrap();
    assert!(!kept.centred, "a layout kept before it was a setting");
}

/// The page's settings take: with no maps next door the farm is not there
/// to click, and a door goes to the page's inside zoom.
#[test]
fn the_page_sets_the_zooms_and_the_maps_next_door() {
    let run = |view: MinimapView, look: MinimapLook, at: Option<Pos2>| {
        let asked = Arc::new(std::sync::Mutex::new(None));
        let out = Arc::clone(&asked);
        let mut harness = Harness::builder()
            .with_size((260.0, 200.0))
            .build_ui(move |ui| {
                if let Some(clicked) = minimap(ui, Some(&view), Id::new("minimap"), true, look) {
                    *out.lock().expect("unpoisoned") = Some(clicked);
                }
            });
        harness.run();
        if let Some(at) = at {
            for pressed in [true, false] {
                harness
                    .input_mut()
                    .events
                    .push(egui::Event::PointerMoved(at));
                harness.input_mut().events.push(egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::SHIFT,
                });
                harness.input_mut().modifiers = egui::Modifiers::SHIFT;
                harness.run();
            }
        }
        let zoom = harness
            .ctx
            .data(|d| d.get_temp::<Camera>(Id::new("minimap")))
            .expect("kept")
            .zoom;
        let asked = asked.lock().expect("unpoisoned").clone();
        (asked, zoom)
    };
    // You at room 3 (8, 0), the view's middle; the barn at (16, 0).
    let barn = Pos2::new(8.0f32.mul_add(ZOOM, 130.0), 100.0);
    let one = MinimapLook::default();
    let none = MinimapLook {
        maps_out: 0,
        ..MinimapLook::default()
    };
    assert_eq!(
        run(with_farm(3), one, Some(barn)).0,
        Some(Clicked::Room {
            id: 91,
            brief: false
        })
    );
    assert_eq!(run(with_farm(3), none, Some(barn)).0, None);
    let inside = MinimapLook {
        inside: 24.0,
        ..MinimapLook::default()
    };
    assert!((run(here(5), inside, None).1 - 24.0).abs() < 1e-3);
}

/// Hovering room 3 shows its card: its title, its number and map, its ways
/// out, and what it is.
#[test]
fn hovering_a_room_shows_its_card() {
    let mut harness = drawn(here(2));
    harness.run();
    let three = Pos2::new(4.0f32.mul_add(ZOOM, 130.0), 100.0);
    harness
        .input_mut()
        .events
        .push(egui::Event::PointerMoved(three));
    harness.run();
    harness.run();
    let _ = harness.get_by_label("[Room 3]");
    let _ = harness.get_by_label("#3 · test town");
    let _ = harness.get_by_label("Healer");
}

/// Travel's route: from you at 1 along the street to the dock past 3, and
/// a ring at the dock.
#[test]
fn a_route_is_drawn_from_you_to_the_goal() {
    let route = hydra_map::ShownRoute {
        rooms: vec![1, 2, 3, 6],
    };
    let MinimapView::Here {
        scene, next_door, ..
    } = here(1)
    else {
        unreachable!("here is here");
    };
    let mut harness = drawn(MinimapView::Here {
        scene,
        room: 1,
        next_door,
        route: Some(Arc::new(route)),
    });
    harness.run();
    crate::fixture::picture(&mut harness, "minimap_route");
}

/// A room on a route is at its square, or at the dot that stands for it;
/// a room not drawn is nowhere, and its steps are left out.
#[test]
fn a_route_room_is_where_it_is_drawn() {
    let town = town();
    let layers = [(&town, Vec2::ZERO), (&town, vec2(100.0, 0.0))];
    assert_eq!(route::drawn_at(&layers, 3), Some(vec2(8.0, 0.0)));
    assert_eq!(route::drawn_at(&layers, 40), Some(vec2(4.0, 4.45)));
    assert_eq!(route::drawn_at(&layers, 99), None);
}

/// You at 2 with the way to 3 shown: a click on 3, the goal, walks it; on
/// another room, shows the way there instead; on nothing, takes it off.
/// With no way shown, a click on nothing does nothing.
#[test]
fn a_click_on_the_goal_walks_and_on_nothing_clears() {
    use egui::{Modifiers, PointerButton::Primary};
    let routed = || {
        let MinimapView::Here {
            scene, next_door, ..
        } = here(2)
        else {
            unreachable!("here is here");
        };
        MinimapView::Here {
            scene,
            room: 2,
            next_door,
            route: Some(Arc::new(hydra_map::ShownRoute {
                rooms: vec![1, 2, 3],
            })),
        }
    };
    let at = |cells: f32| Pos2::new(cells.mul_add(ZOOM, 130.0), 100.0);
    assert_eq!(
        click(routed(), true, at(4.0), Primary, Modifiers::NONE),
        Some(Clicked::Command("go2 3".to_owned()))
    );
    assert_eq!(
        click(routed(), true, at(-4.0), Primary, Modifiers::NONE),
        Some(Clicked::Command("route2 1 --brief".to_owned()))
    );
    let nothing = Pos2::new(130.0, 170.0);
    assert_eq!(
        click(routed(), true, nothing, Primary, Modifiers::NONE),
        Some(Clicked::Command("route2 clear".to_owned()))
    );
    assert_eq!(
        click(here(2), true, nothing, Primary, Modifiers::NONE),
        None
    );
}

/// Aboard, with the town standing in for the deck plan.
fn aboard(sailing: hydra_map::Sailing, heading: Option<hydra_map::Heading>) -> MinimapView {
    MinimapView::Ocean {
        sailing,
        heading,
        wheel: Some("to the south".to_owned()),
        deck: Some((Arc::new(town()), 2)),
        course: None,
    }
}

/// A course shown is drawn from the ship on, with the heading to hold.
#[test]
fn a_course_is_drawn_from_the_ship_on() {
    let ocean = hydra_map::ocean().as_ref().expect("the tables read");
    let sailed = ocean.course(7_116_362, 7_116_096).expect("a course");
    let mut rooms = vec![7_116_362];
    rooms.extend(&sailed.rooms);
    // Three rooms along it: what is behind is not drawn.
    let at = rooms[3];
    let view = MinimapView::Ocean {
        sailing: hydra_map::Sailing::At {
            room: at,
            stated: true,
        },
        heading: Some(hydra_map::Heading::Southwest),
        wheel: None,
        deck: None,
        course: Some(Arc::new(hydra_map::ShownCourse {
            rooms,
            port: "Kraken's Fall".to_owned(),
        })),
    };
    let mut harness = drawn(view);
    harness.run();
    crate::fixture::picture(&mut harness, "minimap_ocean_course");
}

/// At sea north of Solhaven, where the game stated: the chart, the port
/// named, the ship ringed with a tick the way it moved, the deck in the
/// corner.
#[test]
fn aboard_the_minimap_is_the_oceans_chart() {
    let at = hydra_map::Sailing::At {
        room: 7_116_361,
        stated: true,
    };
    let mut harness = drawn(aboard(at, Some(hydra_map::Heading::North)));
    harness.run();
    crate::fixture::picture(&mut harness, "minimap_ocean");
}

/// A place reckoned from the ship's moves is ringed with a broken line.
#[test]
fn a_reckoned_place_is_ringed_broken() {
    let at = hydra_map::Sailing::At {
        room: 7_116_355,
        stated: false,
    };
    let mut harness = drawn(aboard(at, Some(hydra_map::Heading::South)));
    harness.run();
    crate::fixture::picture(&mut harness, "minimap_ocean_reckoned");
}

/// In port the ring is on the port, which is named at the top.
#[test]
fn in_port_the_port_is_ringed() {
    let docked = hydra_map::Sailing::Docked {
        port: Some(7_116_362),
    };
    let mut harness = drawn(aboard(docked, None));
    harness.run();
    crate::fixture::picture(&mut harness, "minimap_ocean_docked");
}

/// Lost, the chart is drawn with no ship on it, and says so.
#[test]
fn lost_the_chart_says_so() {
    let mut harness = drawn(aboard(hydra_map::Sailing::Lost, None));
    harness.run();
    crate::fixture::picture(&mut harness, "minimap_ocean_lost");
}
