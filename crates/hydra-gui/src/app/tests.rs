//! Keys pressed in a play window: sent on the
//! window's character even on a frame drawn twice, a macro's waits, the
//! input filled and an action asked, the keys the fork catches, a
//! character's own keys and its set, and a key bound on the *Keys* page.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use tokio::sync::mpsc;

use super::*;
use crate::keys::page::Place;

/// Set 0 of every character's keys.
const EVERY: Place = Place {
    set: 0,
    every: true,
};

/// A data folder of its own for test `name`, empty.
fn data(name: &str) -> PathBuf {
    let data = std::env::temp_dir().join(format!("hydra-app-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    data
}

/// The windows over Ashryn, seated over no session, keeping what they keep
/// in `data`; what is sent on Ashryn; and the runtime the hub asks on.
fn ashryn(
    data: &Path,
) -> (
    App,
    Arc<Seat>,
    mpsc::UnboundedReceiver<String>,
    tokio::runtime::Runtime,
) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("a runtime");
    let sessions = Sessions::default();
    let (seat, lines) = Seat::idle(1, "Ashryn");
    sessions.attach(Arc::clone(&seat));
    let app = App::new(sessions, runtime.handle().clone(), data);
    (app, seat, lines, runtime)
}

/// What was sent so far.
fn sent(lines: &mut mpsc::UnboundedReceiver<String>) -> Vec<String> {
    std::iter::from_fn(|| lines.try_recv().ok()).collect()
}

/// The app drawn in a harness, as the window draws it.
fn harness<'a>(app: App) -> Harness<'a, App> {
    let mut harness = Harness::builder()
        .with_size((1200.0, 900.0))
        .build_ui_state(
            |ui, app: &mut App| {
                crate::fixture::steady_cursor(ui.ctx());
                app.draw(ui);
            },
            app,
        );
    harness.run();
    harness
}

/// The play window's command input's text.
fn input(harness: &Harness<'_, App>) -> Option<String> {
    harness.get_by_role(Role::TextInput).value()
}

/// Events waiting for the play window they are given to.
type Given = Arc<std::sync::Mutex<Option<(egui::ViewportId, Vec<egui::Event>)>>>;

/// A context whose play windows are drawn twice a frame, as egui does while
/// a layout settles, the first pass discarded: `events` are given to the
/// viewport they name, once.
fn windows_drawn_twice(events: &Given) -> egui::Context {
    let context = egui::Context::default();
    context.set_embed_viewports(false);
    let events = Arc::clone(events);
    egui::Context::set_immediate_viewport_renderer(move |context, viewport| {
        let mut input = egui::RawInput {
            viewport_id: viewport.ids.this,
            ..egui::RawInput::default()
        };
        input.viewports.insert(
            viewport.ids.this,
            egui::ViewportInfo {
                focused: Some(true),
                ..egui::ViewportInfo::default()
            },
        );
        let mut waiting = events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((_, given)) = waiting.take_if(|(id, _)| *id == viewport.ids.this) {
            input.events = given;
        }
        drop(waiting);
        let mut draw = viewport.viewport_ui_cb;
        let mut first = true;
        let _ = context.run_ui(input, |ui| {
            if std::mem::take(&mut first) {
                ui.ctx().request_discard("a layout settling");
            }
            draw(ui);
        });
    });
    context
}

/// A bound key pressed on a frame egui draws twice still sends its line:
/// the key is in the first pass alone, and what that pass asked was kept.
#[test]
fn a_key_on_a_frame_drawn_twice_still_sends() {
    let data = data("twice");
    let (mut app, seat, mut lines, _runtime) = ashryn(&data);
    app.keys = Keybinds::read("[keys]\nF5 = \"look\"\n").0;
    let press = egui::Event::Key {
        key: egui::Key::F5,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let given = Arc::new(std::sync::Mutex::new(Some((seat.viewport(), vec![press]))));
    let context = windows_drawn_twice(&given);
    let _ = context.run_ui(egui::RawInput::default(), |ui| app.draw(ui));
    assert_eq!(sent(&mut lines), ["look"]);
}

/// A line typed and entered on a frame egui draws twice still goes: the
/// Enter is in the first pass alone.
#[test]
fn a_line_entered_on_a_frame_drawn_twice_still_goes() {
    let data = data("entered");
    let (mut app, seat, mut lines, _runtime) = ashryn(&data);
    let given = Arc::new(std::sync::Mutex::new(None));
    let context = windows_drawn_twice(&given);
    let _ = context.run_ui(egui::RawInput::default(), |ui| app.draw(ui));
    if let Some(character) = app.characters.get_mut(&seat.id) {
        character.play.fill("look");
    }
    let id = Play::new(seat.id, "Ashryn", None, None).input_id();
    context.memory_mut(|memory| memory.request_focus(id));
    let enter = egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    *given
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some((seat.viewport(), vec![enter]));
    let _ = context.run_ui(egui::RawInput::default(), |ui| app.draw(ui));
    assert_eq!(sent(&mut lines), ["look"]);
}

/// A bound key sends its line on the character whose window has it, as
/// if typed there; the command input never sees the key.
#[test]
fn a_bound_key_sends_on_its_window() {
    let data = data("bound");
    let (mut app, _seat, mut lines, _runtime) = ashryn(&data);
    app.keys = Keybinds::read("[keys]\nF5 = \"look\"\n").0;
    let mut harness = harness(app);
    harness.key_press(egui::Key::F5);
    harness.run();
    assert_eq!(sent(&mut lines), ["look"]);
    assert_eq!(
        input(&harness).as_deref(),
        Some(""),
        "the input never saw it"
    );
}

/// The commands a key's macro sends, in order: those before a wait at
/// once, the rest once it is over, and a wait's frame asked for.
#[test]
fn a_macro_waits_between_its_commands() {
    let data = data("waits");
    let (mut app, seat, mut lines, _runtime) = ashryn(&data);
    let seats = [Arc::clone(&seat)];
    let now = Instant::now();
    let made = Macro::Send("stance off\rprep 118\rs1.5\rcast\rs1\rstance def".to_owned());
    app.send_macro(&seat, &made, now);
    assert_eq!(sent(&mut lines), ["stance off", "prep 118"]);
    assert_eq!(
        app.send_due(&seats, now + Duration::from_millis(1400)),
        Some(Duration::from_millis(100)),
        "nothing yet, and a frame asked for when the first is due"
    );
    assert_eq!(
        app.send_due(&seats, now + Duration::from_millis(1500)),
        Some(Duration::from_secs(1))
    );
    assert_eq!(sent(&mut lines), ["cast"]);
    assert_eq!(app.send_due(&seats, now + Duration::from_secs(3)), None);
    assert_eq!(sent(&mut lines), ["stance def"]);

    // A command due on a character that has gone is dropped, not kept for
    // a seat that may be given out again; the wait it was in is over.
    let now = Instant::now();
    app.send_macro(&seat, &Macro::Send("s1\rhide".to_owned()), now);
    assert_eq!(app.send_due(&[], now + Duration::from_secs(2)), None);
    assert_eq!(app.send_due(&seats, now + Duration::from_secs(3)), None);
    assert!(sent(&mut lines).is_empty(), "gone: its hide is dropped");
}

/// A key that fills the input puts its text there, not sent, the cursor
/// at its end; one that acts does what the window's own button does.
#[test]
fn a_key_fills_the_input_or_acts() {
    let data = data("fills");
    let (mut app, seat, mut lines, _runtime) = ashryn(&data);
    app.keys =
        Keybinds::read("[keys]\nF5 = { fill = \"prep 111 \" }\nF6 = { action = \"lock\" }\n").0;
    let mut harness = harness(app);
    harness.key_press(egui::Key::F5);
    harness.run();
    assert_eq!(input(&harness).as_deref(), Some("prep 111 "));
    assert!(sent(&mut lines).is_empty(), "not sent");
    harness.get_by_role(Role::TextInput).type_text("kobold");
    harness.run();
    assert_eq!(
        input(&harness).as_deref(),
        Some("prep 111 kobold"),
        "typed on at its end"
    );
    harness.key_press(egui::Key::F6);
    harness.run();
    let locked = |harness: &Harness<'_, App>| {
        harness
            .state()
            .characters
            .get(&seat.id)
            .and_then(|character| character.play.locked())
    };
    assert_eq!(locked(&harness), Some(true), "Lock, as its button");
}

/// Ctrl+Enter sends the last command typed again and Alt+Enter the one
/// before it; `NumpadEnter`, caught by the fork, sends what is typed or, on
/// an empty line, repeats; Escape clears the input.
#[test]
fn the_sending_keys() {
    let data = data("sending");
    let (app, _seat, mut lines, _runtime) = ashryn(&data);
    let mut harness = harness(app);
    for line in ["look", "north"] {
        harness.get_by_role(Role::TextInput).type_text(line);
        harness.run();
        harness.key_press(egui::Key::Enter);
        harness.run();
    }
    harness.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::Enter);
    harness.run();
    harness.key_press_modifiers(egui::Modifiers::ALT, egui::Key::Enter);
    harness.run();
    assert_eq!(sent(&mut lines), ["look", "north", "north", "look"]);
    assert_eq!(
        input(&harness).as_deref(),
        Some(""),
        "the input never saw them"
    );

    let numpad_enter = || keys::Chord::parse("NumpadEnter").expect("a key");
    harness.state_mut().caught.push(numpad_enter());
    harness.run();
    assert_eq!(sent(&mut lines), ["north"], "an empty line repeats");
    harness.get_by_role(Role::TextInput).type_text("search");
    harness.run();
    harness.state_mut().caught.push(numpad_enter());
    harness.run();
    assert_eq!(sent(&mut lines), ["search"]);

    harness.key_press(egui::Key::ArrowUp);
    harness.run();
    assert_eq!(input(&harness).as_deref(), Some("search"), "up walks back");
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert_eq!(input(&harness).as_deref(), Some(""), "Escape clears");
}

/// A press of `code` the fork's key capture caught, with `modifiers`.
fn captured(
    code: winit::keyboard::KeyCode,
    modifiers: egui::Modifiers,
) -> eframe::CapturedKeyEvent {
    eframe::CapturedKeyEvent {
        physical_key: winit::keyboard::PhysicalKey::Code(code),
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// A key egui has no name for, bound, is caught by the fork and kept for
/// the play window with the keyboard; one not bound is not.
#[test]
fn a_key_egui_cannot_name_is_caught_when_bound() {
    let data = data("pause");
    let (mut app, _seat, _lines, _runtime) = ashryn(&data);
    app.keys =
        Keybinds::read("[keys]\n\"Ctrl+Pause\" = \"stance defensive\"\nScrollLock = \"hide\"\n").0;
    let code = winit::keyboard::KeyCode::Pause;
    assert_eq!(
        app.keys.of(None).key_capture(),
        HashSet::from([code, winit::keyboard::KeyCode::ScrollLock]),
        "the fork is told the bound ones, whatever the modifiers"
    );
    app.caught_pressed(&[], &[captured(code, egui::Modifiers::CTRL)], false);
    assert_eq!(
        app.caught,
        keys::Chord::parse("Ctrl+Pause")
            .into_iter()
            .collect::<Vec<_>>()
    );
    app.caught_pressed(&[], &[captured(code, egui::Modifiers::NONE)], false);
    assert!(app.caught.is_empty(), "Pause alone is not bound");
}

/// On a Mac, Clear, which winit calls `NumLock`, switches the numpad
/// between typing and sending its keys; elsewhere `NumLock` is the
/// system's, and switches nothing here.
#[test]
fn clear_switches_the_numpad_on_a_mac() {
    use eframe::NumpadCaptureMode::{Always, NumLockAware, Off};
    let data = data("clear");
    let (mut app, _seat, _lines, _runtime) = ashryn(&data);
    let clear = || [captured(keys::NUM_LOCK, egui::Modifiers::NONE)];
    assert!(!app.clear_sends);
    app.caught_pressed(&[], &clear(), false);
    assert!(!app.clear_sends, "not on Windows or Linux");
    app.catch_again = false;
    app.caught_pressed(&[], &clear(), true);
    assert!(app.clear_sends, "switched");
    assert!(app.catch_again, "and the fork told again");
    assert!(app.caught.is_empty(), "Clear does no macro");
    app.caught_pressed(&[], &clear(), true);
    assert!(!app.clear_sends, "and back");

    let mode = keyed::numpad_mode;
    assert_eq!(
        mode(false, Some(false), false),
        Off,
        "a Mac types until Clear"
    );
    assert_eq!(mode(false, Some(true), false), Always);
    assert_eq!(mode(false, None, false), NumLockAware, "NumLock decides");
    assert_eq!(mode(false, None, true), Always, "numpad = \"always\"");
    assert_eq!(
        mode(true, Some(false), false),
        Always,
        "the Keys page waits"
    );
}

/// A character's own keys go over every character's in its play window,
/// and Alt with a digit chooses its macro set, kept in its own file and
/// shown on the window's bar.
#[test]
fn a_characters_keys_and_its_set() {
    let data = data("sets");
    std::fs::create_dir_all(data.join("layouts")).expect("a folder");
    std::fs::write(keys::path(&data), "[keys]\nF5 = \"look\"\nF6 = \"hide\"\n").expect("written");
    let (app, seat, mut lines, _runtime) = ashryn(&data);
    let mine = app.mine_path(&seat);
    std::fs::write(&mine, "[keys]\nF5 = \"search\"\n[set1]\nF6 = \"stand\"\n").expect("written");
    let mut harness = harness(app);
    harness.key_press(egui::Key::F5);
    harness.key_press(egui::Key::F6);
    harness.run();
    assert_eq!(
        sent(&mut lines),
        ["search", "hide"],
        "its own, then everyone's"
    );
    assert!(harness.query_by_label("Set 1").is_none());

    harness.key_press_modifiers(egui::Modifiers::ALT, egui::Key::Num1);
    harness.run();
    harness.run();
    assert!(
        std::fs::read_to_string(&mine).is_ok_and(|text| text.starts_with("set = 1\n")),
        "kept in its own file"
    );
    assert!(
        harness.query_by_label("Set 1").is_some(),
        "shown on the bar"
    );
    harness.key_press(egui::Key::F6);
    harness.run();
    assert_eq!(sent(&mut lines), ["stand"], "set 1's F6");

    harness.key_press_modifiers(egui::Modifiers::ALT, egui::Key::Num0);
    harness.run();
    harness.run();
    assert!(harness.query_by_label("Set 1").is_none(), "set 0 alone");
    assert!(
        std::fs::read_to_string(&mine).is_ok_and(|text| !text.contains("set =")),
        "taken out of its file"
    );
    let _ = std::fs::remove_dir_all(&data);
}

/// A key bound on the *Keys* page is written to its file and binds at
/// once; one made every character's leaves the character's file for the
/// keybinds file, and made the character's alone goes back.
#[test]
fn a_key_bound_on_the_page_binds_and_moves_between_files() {
    let data = data("share");
    let (mut app, seat, _lines, _runtime) = ashryn(&data);
    let mine = app.mine_path(&seat);
    let read = |path: &Path| std::fs::read_to_string(path).unwrap_or_default();
    let look = Macro::Send("look".to_owned());
    let done = app.key_change(
        &seat,
        &KeyChange::Bind {
            key: "F5".to_owned(),
            does: look.clone(),
            was: None,
            place: Place {
                set: 2,
                every: false,
            },
        },
    );
    assert_eq!(
        done.as_deref(),
        Ok("Ashryn's keys: F5 sends `look` in set 2.")
    );
    assert_eq!(read(&mine), "[set2]\n\"F5\" = \"look\"\n");
    let shared = |every| KeyChange::Share {
        key: "F5".to_owned(),
        does: look.clone(),
        set: 2,
        every,
    };
    assert!(app.key_change(&seat, &shared(true)).is_ok());
    assert_eq!(read(&keys::path(&data)), "[set2]\n\"F5\" = \"look\"\n");
    assert!(!read(&mine).contains("F5"), "{}", read(&mine));
    assert!(app.key_change(&seat, &shared(false)).is_ok());
    assert!(read(&mine).contains("\"F5\" = \"look\""));
    assert!(!read(&keys::path(&data)).contains("F5"));

    let bound = KeyChange::Bind {
        key: "Numpad8".to_owned(),
        does: Macro::Send("hide".to_owned()),
        was: None,
        place: EVERY,
    };
    assert!(app.key_change(&seat, &bound).is_ok());
    let numpad8 = keys::Chord::parse("Numpad8").expect("a key");
    assert_eq!(
        app.keys.of(None).does(&numpad8),
        Some(&Macro::Send("hide".to_owned())),
        "binds at once"
    );
    let _ = std::fs::remove_dir_all(&data);
}

/// While the Keys page waits for a key, a numpad press the fork caught goes
/// to it and to no play window.
#[test]
fn the_page_waiting_takes_the_forks_key() {
    let data = data("waiting");
    let (mut app, seat, _lines, _runtime) = ashryn(&data);
    app.settings.open_at(
        Some(format!("{}:{}", seat.game, seat.name)),
        Some(crate::settings_menu::KEYS),
    );
    let mut harness = harness(app);
    // A frame for the menu's scrolled contents to settle.
    harness.run();
    harness.get_by_label("Add a key").click();
    harness.run();
    let press = eframe::NumpadKeyEvent {
        physical_key: winit::keyboard::PhysicalKey::Code(winit::keyboard::KeyCode::Numpad8),
        consumed: true,
        numlock_on: Some(true),
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
        character: None,
    };
    harness
        .state_mut()
        .caught
        .push(keys::Chord::parse("F9").expect("a key"));
    harness.state_mut().caught_pressed(&[press], &[], false);
    assert_eq!(harness.state().caught_for_page.as_deref(), Some("Numpad8"));
    assert!(harness.state().caught.is_empty(), "no play window's");
    harness.run();
    assert!(
        harness.query_by_label("Numpad8").is_some(),
        "the new key's row, waiting for what it does"
    );
}

/// A key pressed with a modifier, while the Keys page waits for one, is
/// taken with it held: the modifier's own press, which comes first, is
/// passed over, never taken for the key.
#[test]
fn the_page_waiting_takes_a_key_with_its_modifier() {
    let data = data("modifier");
    let (mut app, seat, _lines, _runtime) = ashryn(&data);
    app.settings.open_at(
        Some(format!("{}:{}", seat.game, seat.name)),
        Some(crate::settings_menu::KEYS),
    );
    let mut harness = harness(app);
    // A frame for the menu's scrolled contents to settle.
    harness.run();
    harness.get_by_label("Add a key").click();
    harness.run();
    let press = |key| egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::ALT,
    };
    harness.event(press(egui::Key::AltLeft));
    harness.run();
    assert!(
        harness.query_by_label_contains("AltLeft").is_none(),
        "Alt alone is no key"
    );
    harness.event(press(egui::Key::Num1));
    harness.run();
    assert!(
        harness.query_by_label("Alt+Digit1").is_some(),
        "the new key's row, Alt held"
    );
    let _ = std::fs::remove_dir_all(&data);
}

/// The play window with the keyboard is the one whose keys the fork is told
/// to catch, its character's own among them: a window taking the keyboard
/// has the fork told again, and a key it caught is that character's.
#[test]
fn the_fork_catches_the_keys_of_the_window_with_the_keyboard() {
    let data = data("focus");
    std::fs::create_dir_all(data.join("layouts")).expect("a folder");
    let (mut app, seat, _lines, _runtime) = ashryn(&data);
    let mine = app.mine_path(&seat);
    std::fs::write(&mine, "[keys]\nPause = \"hide\"\n").expect("written");
    let pause = || {
        [captured(
            winit::keyboard::KeyCode::Pause,
            egui::Modifiers::NONE,
        )]
    };
    app.caught_pressed(&[], &pause(), false);
    assert!(app.caught.is_empty(), "no window has had the keyboard");
    app.catch_again = false;
    let mut harness = harness(app);
    harness.run();
    assert_eq!(
        harness.state().focused,
        Some((seat.id, mine.clone())),
        "Ashryn's window"
    );
    assert!(harness.state().catch_again, "the fork told again");
    harness.state_mut().caught_pressed(&[], &pause(), false);
    assert_eq!(
        harness.state().caught,
        keys::Chord::parse("Pause").into_iter().collect::<Vec<_>>(),
        "Ashryn's own key"
    );
    let _ = std::fs::remove_dir_all(&data);
}

/// A bound key that types, held with Alt: egui sends the letter's text
/// beside the press, and the text is taken with the key.
#[test]
fn a_bound_letter_with_alt_does_its_macro_and_types_nothing() {
    let data = data("alt");
    let (mut app, _seat, mut lines, _runtime) = ashryn(&data);
    app.keys = Keybinds::read("[keys]\n\"Alt+KeyC\" = \"look\"\n").0;
    let mut harness = harness(app);
    // Both in one frame, as winit sends them.
    harness.input_mut().events.extend([
        egui::Event::Key {
            key: egui::Key::C,
            physical_key: Some(egui::Key::C),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::ALT,
        },
        egui::Event::Text("c".to_owned()),
    ]);
    harness.run();
    assert_eq!(sent(&mut lines), ["look"]);
    assert_eq!(
        input(&harness).as_deref(),
        Some(""),
        "the letter went with the key"
    );
}

/// A letter no key binds is typed as ever, with a bound key in the frame.
#[test]
fn a_letter_nothing_binds_is_still_typed() {
    let data = data("letter");
    let (mut app, _seat, mut lines, _runtime) = ashryn(&data);
    app.keys = Keybinds::read("[keys]\nF5 = \"look\"\n").0;
    let mut harness = harness(app);
    harness.input_mut().events.extend([
        egui::Event::Key {
            key: egui::Key::F5,
            physical_key: Some(egui::Key::F5),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        },
        egui::Event::Text("c".to_owned()),
    ]);
    harness.run();
    assert_eq!(sent(&mut lines), ["look"]);
    assert_eq!(
        input(&harness).as_deref(),
        Some("c"),
        "F5 types nothing, so nothing typed is taken"
    );
}

pub(crate) mod settings;

/// `.keys import` of a player's Wrayth set: its keys into Ashryn's own
/// file, bound at once, the story answering; the line never sent to the
/// game; a line that is not `.keys` sent as ever.
#[test]
fn keys_import_brings_a_wrayth_set_into_the_characters_keys() {
    let data = data("import");
    std::fs::create_dir_all(data.join("layouts")).expect("a folder");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/wrayth_macros.xml");
    let (mut app, seat, mut lines, _runtime) = ashryn(&data);
    app.asked(
        &egui::Context::default(),
        &[Arc::clone(&seat)],
        &seat,
        Asked::Send(format!(".keys import {}", fixture.display())),
    );
    assert!(sent(&mut lines).is_empty(), "never the game's");
    let mine = std::fs::read_to_string(app.mine_path(&seat)).expect("written");
    assert!(mine.contains("[set1]"), "{mine}");
    assert!(mine.contains("prep 111"), "{mine}");
    let answered: Vec<String> = seat
        .story()
        .lines
        .iter()
        .filter_map(|(_, shown)| match shown {
            hydra_ui::Shown::Said(notice) => Some(notice.lines().join(" ")),
            _ => None,
        })
        .collect();
    assert!(
        answered
            .iter()
            .any(|said| said.contains("imported from wrayth_macros.xml into Ashryn's keys")),
        "{answered:?}"
    );
    assert!(
        answered.iter().any(|said| said.contains("{ToggleMusic}")),
        "{answered:?}"
    );
    app.asked(
        &egui::Context::default(),
        &[Arc::clone(&seat)],
        &seat,
        Asked::Send("look".to_owned()),
    );
    assert_eq!(sent(&mut lines), ["look"]);
    let _ = std::fs::remove_dir_all(&data);
}

/// `.keys import` of Vellum's folder: its global keys into every
/// character's, Vellum's own defaults left; Ashryn's profile into Ashryn's
/// keys, a key every character's now does left out; a profile of a
/// character Hydra does not know named, not imported; never the game's.
#[test]
fn keys_import_brings_vellums_folder_into_each_characters_keys() {
    let data = data("import-vellum");
    std::fs::create_dir_all(data.join("layouts")).expect("a folder");
    let vellum = data.join(".vellum-fe");
    let shipped = include_str!("../../tests/fixtures/vellum_keybinds.toml");
    let write = |file: &str, text: &str| {
        let path = vellum.join(file);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("a folder");
        std::fs::write(path, text).expect("written");
    };
    write(
        "global/keybinds.toml",
        &format!("{shipped}\n\"ctrl+f5\" = {{ macro_text = \"stance offensive\\r\" }}\n"),
    );
    write(
        "profiles/Ashryn/keybinds.toml",
        "[user]\nf5 = { macro_text = \"hide\\r\" }\n\"ctrl+f5\" = { macro_text = \"stance offensive\\r\" }\n",
    );
    write(
        "profiles/Zorak/keybinds.toml",
        "[user]\nf5 = { macro_text = \"search\\r\" }\n",
    );
    let (mut app, seat, mut lines, _runtime) = ashryn(&data);
    app.seat(&[Arc::clone(&seat)]);
    app.asked(
        &egui::Context::default(),
        &[Arc::clone(&seat)],
        &seat,
        Asked::Send(format!(".keys import {}", vellum.display())),
    );
    assert!(sent(&mut lines).is_empty(), "never the game's");
    let every = std::fs::read_to_string(data.join(crate::keys::FILE)).expect("written");
    let mine = std::fs::read_to_string(app.mine_path(&seat)).expect("written");
    let answered: Vec<String> = seat
        .story()
        .lines
        .iter()
        .filter_map(|(_, shown)| match shown {
            hydra_ui::Shown::Said(notice) => Some(notice.lines().join(" ")),
            _ => None,
        })
        .collect();
    let _ = std::fs::remove_dir_all(&data);
    assert!(every.contains("stance offensive"), "{every}");
    assert!(!every.contains("sw"), "Vellum's own numpad left: {every}");
    assert!(mine.contains("hide"), "{mine}");
    assert!(
        !mine.contains("stance"),
        "every character's does it: {mine}"
    );
    for words in [
        "1 imported from global/keybinds.toml into every character's keys",
        "56 still at Vellum's own defaults",
        "1 imported from profiles/Ashryn/keybinds.toml into Ashryn's keys; 1 already so",
        "Not characters Hydra knows, so not imported: Zorak.",
    ] {
        assert!(
            answered.iter().any(|said| said.contains(words)),
            "{words}: {answered:?}"
        );
    }
}

/// `.controller` opens the settings menu at the Controller page, the
/// character's own or with `global` every character's; never the game's.
#[test]
fn controller_opens_its_settings_page() {
    let data = data("controller");
    let (mut app, seat, mut lines, _runtime) = ashryn(&data);
    let ask = |app: &mut App, line: &str| {
        app.asked(
            &egui::Context::default(),
            &[Arc::clone(&seat)],
            &seat,
            Asked::Send(line.to_owned()),
        );
    };
    ask(&mut app, ".controller");
    assert!(sent(&mut lines).is_empty(), "never the game's");
    assert!(app.settings.open);
    assert_eq!(app.settings.page(), Some(crate::settings_menu::CONTROLLER));
    assert_eq!(app.settings.character(), Some("GS3:Ashryn"));
    ask(&mut app, ".controller global");
    assert_eq!(app.settings.character(), None);
    ask(&mut app, ".controller reload");
    assert!(sent(&mut lines).is_empty());
    let _ = std::fs::remove_dir_all(&data);
}

/// A key already rebound in the file being imported into is changed when
/// the import says otherwise, though Hydra's default is what the import
/// says: what counts as already so is what the key does there now.
#[test]
fn keys_import_changes_a_key_rebound_away_from_what_it_brings() {
    let data = data("import-rebound");
    std::fs::create_dir_all(data.join("layouts")).expect("a folder");
    std::fs::write(
        data.join(crate::keys::FILE),
        "[keys]
NumpadAdd = \"inventory\"
",
    )
    .expect("every character's keys");
    let wrayth = data.join("keys.xml");
    std::fs::write(
        &wrayth,
        r"<settings><macros set='1'><keys id='0' name='(default)'><k key='Keypad +' action='look\r'/></keys></macros></settings>",
    )
    .expect("a Wrayth key set");
    let (mut app, seat, _lines, _runtime) = ashryn(&data);
    app.asked(
        &egui::Context::default(),
        &[Arc::clone(&seat)],
        &seat,
        Asked::Send(format!(".keys import global {}", wrayth.display())),
    );
    let every = std::fs::read_to_string(data.join(crate::keys::FILE)).unwrap_or_default();
    let answered: Vec<String> = seat
        .story()
        .lines
        .iter()
        .filter_map(|(_, shown)| match shown {
            hydra_ui::Shown::Said(notice) => Some(notice.lines().join(" ")),
            _ => None,
        })
        .collect();
    let _ = std::fs::remove_dir_all(&data);
    assert!(
        answered
            .iter()
            .any(|said| said.contains("1 imported") && !said.contains("not Hydra's")),
        "{answered:?} {every}"
    );
    assert!(!every.contains("inventory"), "{every}");
}

/// A line the game gave that is more than one line sends nothing, and
/// the player is told; one line goes as it is.
#[test]
fn a_line_from_the_game_goes_only_as_one_game_line() {
    let data = data("from-game");
    let (mut app, seat, mut lines, _runtime) = ashryn(&data);
    let context = egui::Context::default();
    app.asked(
        &context,
        &[Arc::clone(&seat)],
        &seat,
        Asked::FromGame(
            "look
quit"
                .to_owned(),
        ),
    );
    assert!(sent(&mut lines).is_empty(), "nothing sent");
    app.asked(
        &context,
        &[Arc::clone(&seat)],
        &seat,
        Asked::FromGame("look".to_owned()),
    );
    assert_eq!(sent(&mut lines), ["look"]);
    let _ = std::fs::remove_dir_all(&data);
}

/// Two theme names that make one file name: the second is refused, and
/// the first's file is not written over.
#[test]
fn a_theme_is_not_saved_over_another_of_a_like_name() {
    let data = data("theme-clash");
    let (mut app, _seat, _lines, _runtime) = ashryn(&data);
    let named = |name: &str| hydra_ui::theme::Theme {
        name: name.to_owned(),
        ..hydra_ui::theme::Theme::light()
    };
    let first = app.save_theme(&named("Storm 2.0"));
    let second = app.save_theme(&named("Storm 2-0"));
    let kept =
        std::fs::read_to_string(data.join("themes").join("storm-2-0.toml")).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&data);
    assert!(first.contains("written"), "{first}");
    assert!(second.contains("already holds"), "{second}");
    assert!(kept.contains("Storm 2.0"), "{kept}");
}

/// `.doll`: its help, a facing that is not one refused, and an import of
/// a folder's doll pictures into the data folder's; none of it sent to the
/// game.
#[test]
fn doll_turns_and_imports_in_the_window() {
    let data = data("doll");
    std::fs::create_dir_all(data.join("layouts")).expect("a folder");
    let vellum = data.join("vellum");
    std::fs::create_dir_all(&vellum).expect("a folder");
    image::RgbaImage::new(2, 2)
        .save(vellum.join("ranger.png"))
        .expect("a picture");
    let (mut app, seat, mut lines, _runtime) = ashryn(&data);
    let context = egui::Context::default();
    for line in [
        ".doll".to_owned(),
        ".doll face north".to_owned(),
        ".doll face 90".to_owned(),
        format!(".doll import {}", vellum.display()),
    ] {
        app.asked(&context, &[Arc::clone(&seat)], &seat, Asked::Send(line));
    }
    assert!(sent(&mut lines).is_empty(), "never the game's");
    let answered: Vec<String> = seat
        .story()
        .lines
        .iter()
        .filter_map(|(_, shown)| match shown {
            hydra_ui::Shown::Said(notice) => Some(notice.lines().join(" ")),
            _ => None,
        })
        .collect();
    assert_eq!(answered.len(), 4, "{answered:?}");
    assert!(answered[0].starts_with("doll face"), "{answered:?}");
    assert!(answered[1].contains("not a facing"), "{answered:?}");
    assert!(answered[3].contains("1 picture(s)"), "{answered:?}");
    assert!(data.join("dolls").join("ranger.png").exists());
    let _ = std::fs::remove_dir_all(&data);
}

/// A character gone from the table has closed its window: the next of its
/// name opens where that one was left, not where it had opened.
#[test]
fn a_window_opens_where_its_character_left_it() {
    let data = data("place-left");
    let (mut app, seat, _lines, _runtime) = ashryn(&data);
    let key = crate::placement::key("play", &seat.game, &seat.name);
    app.seat(&[Arc::clone(&seat)]);
    let opened = app.placements.builder(&key, [980.0, 680.0]);
    assert_eq!(
        opened.position, None,
        "the first time, the system places it"
    );

    let moved = egui::ViewportInfo {
        outer_rect: Some(egui::Rect::from_min_size(
            egui::pos2(300.0, 200.0),
            egui::vec2(716.0, 939.0),
        )),
        inner_rect: Some(egui::Rect::from_min_size(
            egui::pos2(308.0, 231.0),
            egui::vec2(700.0, 900.0),
        )),
        minimized: Some(false),
        maximized: Some(false),
        ..egui::ViewportInfo::default()
    };
    app.placements.note(&key, &moved, std::time::Instant::now());
    app.seat(&[]);

    let again = app.placements.builder(&key, [980.0, 680.0]);
    assert_eq!(again.position, Some(egui::pos2(300.0, 200.0)));
    assert_eq!(again.inner_size, Some(egui::vec2(700.0, 900.0)));
    let _ = std::fs::remove_dir_all(&data);
}

/// The windows opened again give each character its play window as it was
/// when they last closed: one still playing with its window open gets it
/// back; one whose window the player closed, and one that has quit, do not.
/// A character seated while they are open opens its window, unless it was
/// started headless.
#[test]
fn opened_again_the_windows_open_only_the_play_windows_left_open() {
    let data = data("reopened");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("a runtime");
    let sessions = Sessions::default();
    let (open, _open) = Seat::idle(1, "Ashryn");
    let (shut, _shut) = Seat::idle(2, "Nisugi");
    let (quit, _quit) = Seat::idle(3, "Nerten");
    for seat in [&open, &shut, &quit] {
        sessions.attach(Arc::clone(seat));
    }
    // The windows closed with Nisugi's play window shut, and Nerten quit.
    shut.keep_window(false);
    quit.end();

    let mut app = App::new(sessions.clone(), runtime.handle().clone(), &data);
    app.seat(&sessions.glance(Instant::now()).seats);
    let opened: Vec<u32> = app
        .characters
        .iter()
        .filter(|(_, character)| character.open)
        .map(|(id, _)| *id)
        .collect();
    assert_eq!(opened, [1]);

    let (new, _new) = Seat::idle(4, "Ashryn");
    sessions.attach(Arc::clone(&new));
    // A team's member started headless, or for the web, opens none.
    let (headless, _headless) = Seat::idle(5, "Ashryn");
    headless.keep_window(false);
    sessions.attach(Arc::clone(&headless));
    app.seat(&sessions.glance(Instant::now()).seats);
    assert!(app.characters[&4].open, "a character come since opens");
    assert!(!app.characters[&5].open, "a headless one does not");

    // Closing, the windows say which were open.
    app.write_waiting();
    assert!(open.window_kept());
    assert!(!shut.window_kept());
    let _ = std::fs::remove_dir_all(&data);
}

/// A frame that panics is caught, and every window is asked to close: the
/// characters play on behind them rather than ending with Hydra.
#[test]
fn a_frame_that_panics_closes_the_windows() {
    let mut harness = Harness::builder().build_ui_state(
        |ui, caught: &mut Option<bool>| {
            let drawn = shielded(|| panic!("a fault while drawing"));
            if !drawn {
                close_all(ui.ctx());
            }
            *caught = Some(drawn);
        },
        None,
    );
    // One frame: a window asked to close asks for another, so this never
    // settles.
    harness.step();
    assert_eq!(harness.state(), &Some(false), "caught");
    let root = &harness.output().viewport_output[&egui::ViewportId::ROOT];
    assert!(
        root.commands.contains(&egui::ViewportCommand::Close),
        "{:?}",
        root.commands
    );
}

/// A character reconnected is a new seat: its window is carried over as it
/// was, the history typed into it still there, rather than read again from
/// a file a save may not have reached.
#[test]
fn a_reconnected_character_keeps_its_window() {
    let data = data("reconnected");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("a runtime");
    let sessions = Sessions::default();
    let (first, _first) = Seat::idle(1, "Ashryn");
    sessions.attach(Arc::clone(&first));
    let mut app = App::new(sessions.clone(), runtime.handle().clone(), &data);
    app.seat(&sessions.glance(Instant::now()).seats);
    let typed = app
        .characters
        .get_mut(&1)
        .expect("seated")
        .play
        .type_line("look");
    assert_eq!(typed.as_deref(), Some("look"));

    sessions.detach(1);
    let (again, _again) = Seat::idle(2, "Ashryn");
    sessions.attach(Arc::clone(&again));
    app.seat(&sessions.glance(Instant::now()).seats);
    assert!(!app.characters.contains_key(&1), "the old seat is gone");
    let play = &app.characters.get(&2).expect("seated again").play;
    assert_eq!(play.history_lines(), ["look"], "carried over");
    let _ = std::fs::remove_dir_all(&data);
}
