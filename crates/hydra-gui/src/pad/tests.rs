use std::collections::BTreeSet;

use super::file::Menu;
use super::*;
use crate::keys::{Action, Macro};

fn send(text: &str) -> Bound {
    Bound::Does(Macro::Send(text.to_owned()))
}

fn held<'a>(buttons: &[&'a str]) -> BTreeSet<&'a str> {
    buttons.iter().copied().collect()
}

/// A key's modifiers are put in one order, the button not among them, so
/// `r1+l2+south` and `l2+r1+south` are one key.
#[test]
fn a_key_is_written_one_way() {
    let key = BindKey::parse("r1+l2+south").expect("a key");
    assert_eq!(BindKey::parse("l2+r1+south"), Some(key.clone()));
    assert_eq!(key.canonical(), "r1+l2+south");
    assert_eq!(
        BindKey::new("south", ["south".to_owned()]).canonical(),
        "south"
    );
    assert_eq!(BindKey::parse(""), None);
    assert!(!BindKey::parse("l2+trigger").expect("a key").known());
}

/// Hydra's own binds read whole: the macros, the modifier, the chords, the
/// wheel, the legend.
#[test]
fn hydras_binds_are_read() {
    let (file, problems) = ControllerFile::hydras();
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(file.binds.get("south"), Some(&send("look")));
    assert_eq!(file.binds.get("l2"), Some(&Bound::Modifier));
    assert_eq!(file.binds.get("l2+south"), Some(&send("stand")));
    assert_eq!(
        file.binds.get("l2+dpad_up"),
        Some(&Bound::Does(Macro::Act(Action::ScrollPageUp)))
    );
    assert_eq!(file.binds.get("r2"), Some(&Bound::Wheel(None)));
    assert_eq!(
        file.binds.get("r3"),
        Some(&Bound::Wheel(Some("portals".to_owned())))
    );
    assert_eq!(file.overlay.as_ref().map(Vec::len), Some(4));
}

/// A file written for Vellum works as it is: its action names are
/// Hydra's, its other tables are left to their own readers, and an action
/// Hydra does not have is said and left out.
#[test]
fn a_vellum_file_is_read_as_it_is() {
    let (file, problems) = ControllerFile::read(
        r#"
[controller]
dpad_left = { macro_text = ".portal\r" }
"l2+dpad_down" = "scroll_current_window_down_page"
"r1+l2+west" = "send_last_command"
l1 = "controller_shift"
north = "toggle_sounds"
east = "menu_cancel"

[controller_overlay]
buttons = ["l2+r1+west", "nothing+"]

[controller_rumble]
enabled = true

[[controller_wheel]]
label = "look"
command = "look"
"#,
    );
    assert_eq!(file.binds.get("dpad_left"), Some(&send(".portal")));
    assert_eq!(
        file.binds.get("l2+dpad_down"),
        Some(&Bound::Does(Macro::Act(Action::ScrollPageDown)))
    );
    assert_eq!(
        file.binds.get("r1+l2+west"),
        Some(&Bound::Does(Macro::Act(Action::RepeatLast)))
    );
    assert_eq!(file.binds.get("l1"), Some(&Bound::Modifier));
    assert_eq!(file.binds.get("east"), Some(&Bound::Menu(Menu::Cancel)));
    assert!(!file.binds.contains_key("north"));
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].starts_with("north: toggle_sounds"));
    assert_eq!(
        file.overlay,
        Some(vec!["r1+l2+west".to_owned(), "nothing".to_owned()])
    );
}

/// What is wrong in a bind is said, and the bind left out.
#[test]
fn a_wrong_bind_is_said() {
    let (file, problems) = ControllerFile::read(
        r#"
[controller]
"l2+r1" = "controller_modifier"
paddle = { macro_text = "look" }
south = { macro_text = "\r" }
west = 3
"#,
    );
    assert!(file.binds.is_empty());
    assert_eq!(problems.len(), 4, "{problems:?}");
    let (_, unread) = ControllerFile::read("[controller");
    assert!(unread[0].starts_with("not read"));
}

/// A press does the bind of exactly the modifiers held: a modifier alone
/// does nothing, and a button held that is no modifier changes nothing.
#[test]
fn a_press_does_the_bind_of_the_modifiers_held() {
    let (file, _) = ControllerFile::hydras();
    let binds = Binds::of(&file, None);
    assert_eq!(binds.pressed("south", &held(&[])), Some(&send("look")));
    assert_eq!(
        binds.pressed("south", &held(&["l2", "south"])),
        Some(&send("stand"))
    );
    assert_eq!(
        binds.pressed("l2", &held(&["l2"])),
        None,
        "a modifier alone"
    );
    assert_eq!(
        binds.pressed("south", &held(&["r1", "south"])),
        Some(&send("look")),
        "r1 is no modifier"
    );
    assert_eq!(binds.pressed("west", &held(&["l2"])), None, "nothing bound");
}

/// A character's own binds are taken over every character's key by key;
/// its legend, when it names one, in place of theirs.
#[test]
fn a_characters_own_binds_are_over_everyones() {
    let (every, _) = ControllerFile::hydras();
    let (own, _) = ControllerFile::read(
        r#"
[controller]
south = { macro_text = "hide" }
"#,
    );
    let binds = Binds::of(&every, Some(&own));
    assert_eq!(binds.pressed("south", &held(&[])), Some(&send("hide")));
    assert_eq!(
        binds.pressed("south", &held(&["l2"])),
        Some(&send("stand")),
        "every character's"
    );
    assert_eq!(
        binds.legend(&held(&[])).len(),
        4,
        "every character's legend"
    );
    let (listed, _) = ControllerFile::read("[controller_overlay]\nbuttons = [\"south\"]\n");
    let binds = Binds::of(&every, Some(&listed));
    assert_eq!(
        binds.legend(&held(&[])),
        vec![("south - look".to_owned(), true)]
    );
}

/// The legend lists its binds, a chord's strong while exactly its
/// modifiers are held.
#[test]
fn the_legend_is_strong_for_the_modifiers_held() {
    let (file, _) = ControllerFile::hydras();
    let binds = Binds::of(&file, None);
    let lines = binds.legend(&held(&["l2"]));
    assert_eq!(
        lines,
        vec![
            ("start - interact_mode".to_owned(), false),
            ("l2 - controller_modifier".to_owned(), false),
            ("r2 - controller_wheel".to_owned(), false),
            ("[l2] south - stand".to_owned(), true),
        ]
    );
    let lines = binds.legend(&held(&[]));
    assert!(lines[0].1 && !lines[3].1);
}

/// A character's file is kept beside its layout.
#[test]
fn a_characters_file_is_beside_its_layout() {
    let dir = std::path::Path::new("layouts");
    assert_eq!(
        character_path(dir, Some("GS3"), "Ashryn"),
        dir.join("gs3_ashryn.controller.toml")
    );
}

/// The pad's frame driven on a play window: `presses`, each a button and
/// what was held, and the sticks; what it made.
fn drive(
    pad: &mut Pad,
    play: &mut crate::play::Play,
    snapshot: &hydra_session::Snapshot,
    presses: &[(&'static str, &[&'static str])],
    sticks: Option<Sticks>,
) -> drive::Driven {
    let (file, _) = ControllerFile::hydras();
    drive_with(&file, pad, play, snapshot, presses, sticks)
}

/// As [`drive`], by `file`'s binds.
fn drive_with(
    file: &ControllerFile,
    pad: &mut Pad,
    play: &mut crate::play::Play,
    snapshot: &hydra_session::Snapshot,
    presses: &[(&'static str, &[&'static str])],
    sticks: Option<Sticks>,
) -> drive::Driven {
    let binds = Binds::of(file, None);
    pad.presses = presses
        .iter()
        .map(|(button, held)| Press {
            button,
            held: held.iter().copied().collect(),
        })
        .collect();
    pad.sticks = sticks;
    let story = hydra_ui::Story::default();
    let context = egui::Context::default();
    let mut driven = None;
    let _ = context.run_ui(egui::RawInput::default(), |ui| {
        let window = Window {
            session: 1,
            snapshot: Some(snapshot),
            story: &story,
            portals: &[],
        };
        driven = Some(pad.drive(ui.ctx(), &binds, play, &window));
    });
    driven.expect("driven")
}

/// A press does its bind; the walking stick walks a step each time it is
/// pushed a new way, and the other stick, not walking, does not.
#[test]
fn presses_and_the_walking_stick_send() {
    let snapshot = crate::fixture::snapshot();
    let mut play = crate::play::Play::new(1, "Ashryn", None, None);
    let mut pad = Pad::default();
    let driven = drive(
        &mut pad,
        &mut play,
        &snapshot,
        &[("south", &[]), ("south", &["l2"])],
        None,
    );
    assert_eq!(
        driven.made,
        vec![Macro::Send("look".into()), Macro::Send("stand".into())]
    );
    let north = Some(((0.0, 0.9), (0.0, 0.0)));
    let driven = drive(&mut pad, &mut play, &snapshot, &[], north);
    assert_eq!(driven.made, vec![Macro::Send("n".into())]);
    let driven = drive(&mut pad, &mut play, &snapshot, &[], north);
    assert!(driven.made.is_empty(), "held");
    let southwest = Some(((-0.7, -0.7), (0.0, 0.0)));
    let driven = drive(&mut pad, &mut play, &snapshot, &[], southwest);
    assert_eq!(driven.made, vec![Macro::Send("sw".into())]);
}

/// Interact mode: begun on the room's first creature, its links marked; a
/// macro names it; South asks the game for its menu; East leaves.
#[test]
fn interact_mode_focuses_and_acts() {
    let snapshot = crate::fixture::snapshot();
    let mut play = crate::play::Play::new(1, "Ashryn", None, None);
    let mut pad = Pad::default();
    let driven = drive(&mut pad, &mut play, &snapshot, &[("start", &[])], None);
    assert!(driven.made.is_empty());
    let (_, interact) = pad.interact.as_mut().expect("on");
    let line = interact.line(&snapshot.state);
    assert!(line.starts_with("Creatures 1/"), "{line}");
    let exist = interact.exist(&snapshot.state).expect("a creature");
    let (mut file, _) = ControllerFile::hydras();
    file.binds.insert(
        "north".into(),
        Bound::Does(Macro::Send("target #<target_id>".into())),
    );
    let driven = drive_with(
        &file,
        &mut pad,
        &mut play,
        &snapshot,
        &[("north", &[])],
        None,
    );
    assert_eq!(driven.made, vec![Macro::Send(format!("target #{exist}"))]);
    drive(&mut pad, &mut play, &snapshot, &[("south", &[])], None);
    assert_eq!(
        play.take_out(),
        Some(crate::play::Asked::Quietly(format!("_menu #{exist} 1")))
    );
    drive(&mut pad, &mut play, &snapshot, &[("east", &[])], None);
    assert!(pad.interact.is_none(), "left");
}

/// The wheel held open with `r2`, its trigger pulled: aimed up at its first
/// slice and held, then let go, the slice fires once; the wheel stays shut
/// while the trigger is down, and the stick that aimed it does not walk.
#[test]
fn the_wheel_opens_aims_and_fires_on_release() {
    use std::time::{Duration, Instant};
    let snapshot = crate::fixture::snapshot();
    let mut play = crate::play::Play::new(1, "Ashryn", None, None);
    let mut pad = Pad::default();
    let began = Instant::now();
    let mut frame = |pad: &mut Pad, millis: u64, trigger: f32, aim: (f32, f32)| {
        pad.now = Some(began + Duration::from_millis(millis));
        pad.wheeling.triggers = (0.0, trigger);
        drive(pad, &mut play, &snapshot, &[], Some(((0.0, 0.0), aim)))
    };
    assert!(frame(&mut pad, 0, 1.0, (0.0, 0.0)).made.is_empty());
    assert!(pad.wheeling.open.is_some(), "open");
    frame(&mut pad, 10, 1.0, (0.0, 1.0));
    frame(&mut pad, 200, 1.0, (0.0, 1.0));
    assert_eq!(
        pad.wheeling.open.as_ref().and_then(|open| open.aimed),
        Some(0)
    );
    let fired = frame(&mut pad, 300, 0.0, (0.0, 1.0));
    assert_eq!(fired.made, vec![Macro::Send("look".into())]);
    assert!(pad.wheeling.open.is_none(), "shut");
    let again = frame(&mut pad, 400, 1.0, (0.0, 1.0));
    assert!(again.made.is_empty());
    assert!(pad.wheeling.open.is_some(), "a new hold opens it");
    assert_eq!(
        pad.wheeling.open.as_ref().and_then(|open| open.aimed),
        None,
        "nothing aimed until the stick is back in the middle"
    );
}

/// The portals wheel is the map's ways out and the room's doors by their
/// nouns; a crossing Hydra walks itself fires as its own command.
#[test]
fn the_portals_wheel_fires_hydras_go2() {
    let mut state = hydra_model::GameState::default();
    state.room.objects = vec![hydra_model::state::room::RoomItem {
        id: "1".into(),
        noun: "gate".into(),
        text: "iron gate".into(),
        before: None,
        after: None,
        status: None,
    }];
    let portals = vec![wheel::Slice {
        label: "Town Square".into(),
        command: "go2 228".into(),
        hydra: true,
        ..wheel::Slice::default()
    }];
    let (file, _) = ControllerFile::hydras();
    let binds = Binds::of(&file, None);
    let view = Pad::view(&binds, wheel::PORTALS, &[], (&portals, Some(&state))).expect("a ring");
    let labels: Vec<&str> = view
        .slices
        .iter()
        .map(|slice| slice.label.as_str())
        .collect();
    assert_eq!(labels, ["Town Square", "gate"]);
    assert_eq!(view.slices[1].command, "go gate");
    assert!(
        Pad::view(&binds, wheel::PORTALS, &[], (&[], None)).is_none(),
        "no ways, no wheel"
    );
}

/// The wheel as drawn open on Hydra's default ring, a slice committed.
#[test]
fn the_wheel_as_drawn() {
    use egui_kittest::Harness;
    let (file, _) = ControllerFile::hydras();
    let binds = Binds::of(&file, None);
    let view = Pad::view(&binds, wheel::DEFAULT, &[], (&[], None)).expect("a ring");
    let mut open = wheel::Open::new(wheel::DEFAULT, false);
    let timing = binds.tuning.timing();
    let began = std::time::Instant::now();
    open.aim(&view, &timing, (0.0, 1.0), began);
    open.aim(
        &view,
        &timing,
        (0.0, 1.0),
        began + std::time::Duration::from_millis(200),
    );
    let mut harness = Harness::builder()
        .with_size((700.0, 560.0))
        .build_ui(|ui| wheeling::draw(ui.ctx(), &open, &view, &timing, true));
    harness.run();
    crate::fixture::picture(&mut harness, "controller_wheel");
}

/// A button bound to a hotbar's button presses it; one naming no button
/// is said.
#[test]
fn a_bind_presses_a_hotbars_button() {
    let (file, problems) = ControllerFile::read(
        r#"
[controller]
south = { hotbar = "combat", button = "sneak" }
north = { hotbar = "combat" }
"#,
    );
    assert_eq!(
        file.binds.get("south"),
        Some(&Bound::Does(Macro::Hotbar {
            bar: "combat".to_owned(),
            button: "sneak".to_owned(),
        }))
    );
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(file.binds["south"].said(), "hotbar combat sneak");
}
