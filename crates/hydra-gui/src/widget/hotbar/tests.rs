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
        // A click is a press of the button, run as its state chooses.
        let expected = own.then(|| Clicked::Press {
            bar: "combat".to_owned(),
            id: "hide".to_owned(),
        });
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

/// Icons: a sheet's cells, one with a border of one colour and one of two;
/// an image kept to its shape beside its label; and a cell grey while its
/// button is dimmed.
#[test]
fn a_bar_of_icons_as_drawn() {
    use hydra_ui::hotbar::{Art, GradientDir, Icon, IconMode, Sheet, Sheets};
    let dir = std::env::temp_dir().join(format!("hydra-hotbar-icons-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // Four cells of 16 pixels: red, green, blue, yellow.
    let colours = [[220, 40, 40], [40, 200, 60], [50, 90, 230], [230, 210, 40]];
    let runes = image::RgbaImage::from_fn(32, 32, |x, y| {
        let [red, green, blue] = colours[usize::try_from(y / 16 * 2 + x / 16).unwrap()];
        image::Rgba([red, green, blue, 255])
    });
    runes.save(dir.join("runes.png")).unwrap();
    // Twice as wide as it is high.
    image::RgbaImage::from_pixel(24, 12, image::Rgba([240, 150, 40, 255]))
        .save(dir.join("sword.png"))
        .unwrap();
    let cell = |cell| Art::Cell {
        sheet: "runes".to_owned(),
        cell,
    };
    let button = |id: &str, mode, icon: Icon| hydra_ui::hotbar::Button {
        id: id.to_owned(),
        label: id.to_owned(),
        command: id.to_owned(),
        icon: Some(icon),
        icon_mode: mode,
        ..hydra_ui::hotbar::Button::default()
    };
    let mut solid = Icon::of(cell(2));
    solid.border = Some("#ffffff".to_owned());
    let mut two = Icon::of(cell(3));
    two.border = Some("#ff0000".to_owned());
    two.border_end = Some("#0000ff".to_owned());
    two.border_dir = GradientDir::Radial;
    two.border_width = Some(4);
    let mut dimmed = button("Busy", IconMode::Icon, Icon::of(cell(1)));
    dimmed.states.push(hydra_ui::hotbar::ButtonState {
        when: hydra_ui::condition::Condition::RtActive,
        style: hydra_ui::hotbar::Style {
            dim: true,
            ..hydra_ui::hotbar::Style::default()
        },
        countdown: hydra_ui::hotbar::Countdowns::default(),
        command: None,
    });
    let bar = Bar {
        name: "icons".to_owned(),
        button_width: Some(64),
        button_height: Some(44),
        buttons: vec![
            button("Green", IconMode::Icon, solid),
            button("Blue", IconMode::Icon, two),
            button(
                "Sword",
                IconMode::IconAndLabel,
                Icon::of(Art::Image("sword.png".to_owned())),
            ),
            dimmed,
        ],
        ..Bar::default()
    };
    let mut sheets = Sheets::default();
    sheets.sheets.insert(
        "runes".to_owned(),
        Sheet {
            path: "runes.png".to_owned(),
            cell: Some(16),
        },
    );
    let shown = Shown {
        bar: Some(bar),
        icons: Icons {
            dir: dir.clone(),
            sheets,
            size: None,
        },
        ..Shown::default()
    };
    let (state, flags) = (state(), Flags::default());
    let mut harness = Harness::builder().with_size((300.0, 60.0)).build_ui(|ui| {
        let marks = Some((&flags, &flags));
        let _ = hotbar(ui, &shown, (Some(&state), marks), true, Id::new("icons"));
    });
    // The pictures load on the first frame and are drawn on the next.
    harness.run();
    harness.run();
    crate::fixture::picture(&mut harness, "hotbar_icons");
    drop(harness);
    let _ = std::fs::remove_dir_all(&dir);
}
