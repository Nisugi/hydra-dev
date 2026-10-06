use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use hydra_protocol::Frame;
use hydra_ui::hotbar::HotbarFile;

use super::*;

/// Two rows of three: Attack dimmed and counting down in roundtime, Hide
/// green and reading Hidden while hidden, a long label made to fit, and a
/// slot left empty.
const COMBAT: &str = r##"
[[bars]]
name = "combat"
rows = 2
columns = 3
button_width = 84
button_height = 32

[[bars.buttons]]
id = "attack"
label = "Attack"
command = "attack"
countdown = { source = "roundtime" }
[[bars.buttons.states]]
when = { type = "rt_active" }
style = { dim = true }

[[bars.buttons]]
id = "hide"
label = "Hide"
command = "hide"
[[bars.buttons.states]]
when = { type = "indicator", id = "hidden" }
style = { label = "Hidden", fg = "#80ff80" }

[[bars.buttons]]
id = "909"
slot = 4
label = "Incant Tremors at the room"
command = "incant 909"

[[bars.buttons]]
id = "look"
label = "Look"
command = "look"
"##;

fn bar() -> Bar {
    HotbarFile::parse(COMBAT).unwrap().bars.remove(0)
}

/// In roundtime to second 1003 at second 1000, hidden.
fn state() -> GameState {
    let mut state = GameState::default();
    state.apply(&Frame::Prompt {
        time: "1000".to_owned(),
        text: ">".to_owned(),
    });
    state.apply(&Frame::RoundTime { value: 1003 });
    state.status.set("hidden", true);
    state
}

fn shown() -> Shown {
    Shown {
        bar: Some(bar()),
        ..Shown::default()
    }
}

#[test]
fn a_bar_as_drawn() {
    let (shown, state, flags) = (shown(), state(), Flags::default());
    let mut harness = Harness::builder().with_size((280.0, 80.0)).build_ui(|ui| {
        let _ = hotbar(
            ui,
            &shown,
            (Some(&state), Some((&flags, &flags))),
            true,
            Id::new("bar"),
        );
    });
    harness.run();
    crate::fixture::picture(&mut harness, "hotbar");
}

#[test]
fn a_click_sends_what_the_state_chooses_and_another_characters_only_shows() {
    let (shown, state, flags) = (shown(), state(), Flags::default());
    for own in [true, false] {
        let clicked = std::cell::RefCell::new(None);
        let mut harness = Harness::builder().with_size((280.0, 80.0)).build_ui(|ui| {
            let marks = own.then_some((&flags, &flags));
            if let Some(click) = hotbar(ui, &shown, (Some(&state), marks), own, Id::new("bar")) {
                *clicked.borrow_mut() = Some(click);
            }
        });
        harness.run();
        harness.get_by_label("Hidden").click();
        harness.run();
        drop(harness);
        let expected = own.then(|| Clicked::Send("hide".to_owned()));
        assert_eq!(clicked.into_inner(), expected, "own: {own}");
    }
}

#[test]
fn a_widget_shows_its_bar_or_the_first() {
    let mut hotbars = crate::hotbars::Hotbars::default();
    hotbars.file = HotbarFile::parse(COMBAT).unwrap();
    hotbars.file.bars.push(Bar {
        name: "travel".to_owned(),
        ..Bar::default()
    });
    let named = |name: &str| HotbarLook {
        bar: Some(name.to_owned()),
    };
    let first = Shown::of(&hotbars, None);
    assert_eq!(first.bar.map(|bar| bar.name).as_deref(), Some("combat"));
    let travel = Shown::of(&hotbars, Some(&named("Travel")));
    assert_eq!(travel.bar.map(|bar| bar.name).as_deref(), Some("travel"));
    let gone = Shown::of(&hotbars, Some(&named("magic")));
    assert_eq!((gone.bar, gone.missing.as_deref()), (None, Some("magic")));
}

#[test]
fn its_page_chooses_the_bar() {
    let names = ["combat".to_owned(), "travel".to_owned()];
    let mut look = HotbarLook::default();
    assert_eq!(rows(Some(&look), &names)[0].value, Value::Unset);
    set(&mut look, BAR, Some("travel")).unwrap();
    assert_eq!(look.bar.as_deref(), Some("travel"));
    assert_eq!(
        rows(Some(&look), &names)[0].value,
        Value::Text("travel".to_owned())
    );
    set(&mut look, BAR, None).unwrap();
    assert_eq!(look, HotbarLook::default());
    assert!(set(&mut look, "size", Some("3")).is_err());
}
