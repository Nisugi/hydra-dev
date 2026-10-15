use std::time::{Duration, Instant};

use super::*;

fn leaf(label: &str) -> Slice {
    Slice {
        label: label.to_owned(),
        command: label.to_owned(),
        ..Slice::default()
    }
}

fn folder(label: &str, slices: Vec<Slice>) -> Slice {
    Slice {
        label: label.to_owned(),
        slices,
        ..Slice::default()
    }
}

fn timing(fire_mode: FireMode) -> Timing {
    Timing {
        deadzone: 0.5,
        aim_ms: 150,
        nav_ms: 150,
        fire_mode,
        edge_threshold: 0.9,
        retract_delta: 0.1,
    }
}

#[expect(clippy::cast_possible_truncation, reason = "the table's small numbers")]
fn whole(value: &serde_json::Value) -> Option<usize> {
    value.as_u64().map(|value| value as usize)
}

#[expect(clippy::cast_possible_truncation, reason = "the table's small numbers")]
fn real_number(value: &serde_json::Value) -> f32 {
    value.as_f64().expect("a number") as f32
}

/// The truth table: where a stick points, where Back sits, and every
/// scenario frame by frame.
#[test]
fn the_wheel_keeps_its_truth_table() {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("golden.json")).expect("the table");

    for case in data["geometry"].as_array().expect("geometry") {
        let count = whole(&case["count"]).expect("count");
        let view = View::build(&vec![leaf("s"); count], false, "down", 0.0);
        let got = view.seat_at(
            real_number(&case["x"]),
            real_number(&case["yUp"]),
            real_number(&case["deadzone"]),
        );
        assert_eq!(got, whole(&case["expect"]), "geometry {case}");
    }

    for case in data["back_placement"].as_array().expect("back placement") {
        let count = whole(&case["realCount"]).expect("count");
        let real: Vec<Slice> = (0..count).map(|at| leaf(&format!("s{at}"))).collect();
        let anchor = case["anchor"].as_str().expect("anchor");
        let view = View::build(&real, true, anchor, 0.0);
        assert_eq!(
            view.real(view.slices.len() - 1).map(Place::real),
            Some(None),
            "Back last: {case}"
        );
        let back = view.seats.last().expect("a seat");
        let want = real_number(&case["expectBackCenterDeg"]);
        assert!(gap(back.centre(), want) < 1e-2, "{case}: {}", back.centre());
    }

    for case in data["scenarios"].as_array().expect("scenarios") {
        scenario(case);
    }
}

/// One scenario of the table, played.
fn scenario(case: &serde_json::Value) {
    let name = case["name"].as_str().expect("a name");
    let ring = &case["ring"];
    let indexes = |key: &str| -> Vec<usize> {
        ring[key]
            .as_array()
            .map(|all| all.iter().filter_map(whole).collect())
            .unwrap_or_default()
    };
    let (folders, backs) = (indexes("folders"), indexes("backs"));
    let real: Vec<Slice> = ring["labels"]
        .as_array()
        .expect("labels")
        .iter()
        .enumerate()
        .map(|(at, label)| {
            let label = label.as_str().expect("a label");
            let mut slice = if folders.contains(&at) {
                folder(label, vec![leaf("child")])
            } else {
                leaf(label)
            };
            if backs.contains(&at) {
                slice.back = true;
                slice.command.clear();
            }
            let key = at.to_string();
            slice.span = ring["spans"].get(&key).map(real_number);
            slice.inner = ring["inner"]
                .get(&key)
                .and_then(serde_json::Value::as_u64)
                .and_then(|inner| u8::try_from(inner).ok());
            slice
        })
        .collect();
    let view = View::build(
        &real,
        ring["inFolder"].as_bool().unwrap_or(false),
        ring["anchor"].as_str().unwrap_or("down"),
        0.0,
    );
    let timing = timing(FireMode::named(
        case["fireMode"].as_str().unwrap_or("release"),
    ));
    let mut open = Open::new("w", false);
    if let Some(path) = case["initialPath"].as_array() {
        open.path = path.iter().filter_map(whole).collect();
    }
    open.rearm = case["initialRearm"].as_bool() == Some(true);
    let began = Instant::now();
    let mut fired = None;
    for frame in case["frames"].as_array().expect("frames") {
        let at = began + Duration::from_millis(frame["t"].as_u64().expect("t"));
        let stick = (real_number(&frame["x"]), real_number(&frame["y"]));
        if let Some(shown) = open.aim(&view, &timing, stick, at) {
            fired = Some(shown);
            break;
        }
    }
    let expect = &case["expect"];
    if let Some(want) = expect.get("fired") {
        assert_eq!(fired, whole(want), "{name}: fired");
    }
    if let Some(want) = expect.get("aimed") {
        assert_eq!(open.aimed, whole(want), "{name}: aimed");
    }
    if let Some(want) = expect.get("path") {
        let want: Vec<usize> = want
            .as_array()
            .expect("a path")
            .iter()
            .filter_map(whole)
            .collect();
        assert_eq!(open.path, want, "{name}: path");
    }
    if let Some(want) = expect.get("releaseReal") {
        let got = open
            .aimed
            .and_then(|shown| view.leaf(shown).and(view.real(shown).and_then(Place::real)));
        assert_eq!(got, whole(want), "{name}: releaseReal");
    }
}

/// South fires the leaf under the stick, goes into a folder, and up out of
/// it by Back.
#[test]
fn south_fires_a_leaf_goes_into_a_folder_and_back_out() {
    let ring = vec![folder("f", vec![leaf("a")]), leaf("x")];
    let top = View::build(&ring, false, "down", 0.0);
    let feel = timing(FireMode::Release);
    let now = Instant::now();
    let mut open = Open::new("w", false);
    open.aim(&top, &feel, (0.0, -1.0), now);
    assert_eq!(open.south(&top), Some(1), "x fires");
    open.aim(&top, &feel, (0.0, 1.0), now);
    assert_eq!(open.south(&top), None);
    assert_eq!(open.path, vec![0], "into the folder");
    let inside = View::build(&ring[0].slices, true, "down", 0.0);
    // Back is the second seat, at the bottom.
    open.aim(&inside, &feel, (0.0, 0.0), now);
    open.aim(&inside, &feel, (0.0, -1.0), now);
    assert_eq!(open.south(&inside), None);
    assert!(open.path.is_empty(), "back out");
}

/// The wheels read from a file: the default, a named one, a folder, and a
/// wheel's settings; a character's over every character's, name by name.
#[test]
fn wheels_are_read_from_the_file() {
    let table: toml::Table = r##"
[[controller_wheel]]
label = "look"
command = "look"

[[controller_wheel]]
label = "stance"

  [[controller_wheel.slices]]
  label = "defensive"
  command = "stance defensive"
  color = "#2e8b57"

[[controller_wheels.combat]]
label = "hit"
command = "attack"
span = 90.0
fire_type = "edge"

[controller_wheels_meta.combat]
button = "l1"
stick = "right"
start = 45.0
"##
    .parse()
    .expect("toml");
    let (mut wheels, problems) = Wheels::read(&table);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(wheels.level(DEFAULT, &[]).map(<[Slice]>::len), Some(2));
    let stance = wheels.level(DEFAULT, &[1]).expect("a folder");
    assert_eq!(stance[0].color.as_deref(), Some("#2e8b57"));
    let combat = wheels.level("combat", &[]).expect("combat");
    assert_eq!(combat[0].span, Some(90.0));
    assert_eq!(
        fire_mode(&combat[0], FireMode::Release),
        Some(FireMode::Edge)
    );
    assert_eq!(wheels.meta["combat"].stick.as_deref(), Some("right"));
    assert_eq!(wheels.meta["combat"].start, Some(45.0));

    let own: toml::Table = "[[controller_wheels.combat]]\nlabel = \"flee\"\ncommand = \"flee\"\n"
        .parse()
        .expect("toml");
    let (own, _) = Wheels::read(&own);
    wheels.over(&own);
    assert_eq!(
        wheels.level("combat", &[]).expect("combat")[0].label,
        "flee"
    );
    assert_eq!(wheels.level(DEFAULT, &[]).map(<[Slice]>::len), Some(2));

    let (_, problems) = Wheels::read(&"controller_wheel = 3".parse().expect("toml"));
    assert_eq!(problems.len(), 1);
}

/// Widths given are kept, the rest share what is left, and the ring closes.
#[test]
fn the_ring_closes_at_360() {
    let seats = lay_out(&[Some(90.0), None, None], 0.0);
    let widths: Vec<f32> = seats.iter().map(|seat| seat.span).collect();
    assert_eq!(widths, vec![90.0, 135.0, 135.0]);
    assert!((seats[0].centre()).abs() < 1e-3, "first centred up");
    let squeezed = lay_out(&[Some(300.0), Some(10.0)], 0.0);
    let total: f32 = squeezed.iter().map(|seat| seat.span).sum();
    assert!((total - 360.0).abs() < 1e-3);
    assert!(
        squeezed[1].span > 20.0,
        "never narrower than the least, scaled"
    );
}

/// A folder's own turn turns its ring, Back with it, that much further
/// than Back places it; the wheel's turn is the top ring's alone, and a
/// folder without one is not turned by it.
#[test]
fn a_folders_turn_is_its_own() {
    let inside = vec![leaf("a"), leaf("b"), leaf("c")];
    let placed = View::build(&inside, true, "down", 0.0);
    let turned = View::build(&inside, true, "down", 30.0);
    for (was, now) in placed.seats.iter().zip(&turned.seats) {
        let moved = (now.start - was.start).rem_euclid(360.0);
        assert!((moved - 30.0).abs() < 0.01, "{moved}");
    }
    let mut wheels = Wheels::default();
    wheels.rings.insert(
        "w".to_owned(),
        vec![
            Slice {
                start: Some(30.0),
                ..folder("turned", inside.clone())
            },
            folder("plain", inside),
            leaf("d"),
        ],
    );
    wheels.meta.insert(
        "w".to_owned(),
        Meta {
            start: Some(90.0),
            ..Meta::default()
        },
    );
    let near = |a: f32, b: f32| (a - b).abs() < f32::EPSILON;
    assert!(near(wheels.start_of("w", &[]), 90.0), "the wheel's");
    assert!(near(wheels.start_of("w", &[0]), 30.0), "the folder's own");
    assert!(near(wheels.start_of("w", &[1]), 0.0), "not the wheel's");
}
