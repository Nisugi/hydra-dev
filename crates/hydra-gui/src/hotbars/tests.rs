use hydra_model::GameState;
use hydra_protocol::Frame;
use hydra_ui::condition::Flags;

use super::*;

const COMBAT: &str = r#"# My bars.
[[bars]]
name = "combat"   # the one I fight with
columns = 3

[[bars.buttons]]
id = "attack"
label = "Attack"
command = "attack"

[[bars.buttons.states]]
when = { type = "rt_active" }
command = "stance defensive"

[[bars.buttons]]
id = "hide"
nickname = "sneak"
label = "Hide"
command = "hide"
"#;

/// A data folder of its own, with its layouts folder.
fn folder(name: &str) -> PathBuf {
    let data = std::env::temp_dir().join(format!("hydra-hotbars-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(data.join("layouts")).unwrap();
    data
}

fn world(state: &GameState) -> World<'_> {
    static NONE: std::sync::LazyLock<Flags> = std::sync::LazyLock::new(Flags::default);
    World {
        state,
        flags: &NONE,
        statuses: &NONE,
        unix: 0,
    }
}

#[test]
fn slots_are_written_and_the_rest_of_the_file_kept() {
    let text = slotted(COMBAT, "combat", &[Some(2), Some(0)]).unwrap();
    assert!(text.contains("# My bars.") && text.contains("# the one I fight with"));
    let file = HotbarFile::parse(&text).unwrap();
    let slots: Vec<_> = file.bars[0]
        .buttons
        .iter()
        .map(|button| button.slot)
        .collect();
    assert_eq!(slots, [Some(2), Some(0)]);
    assert_eq!(file.bars[0].buttons[0].states.len(), 1);
    // Buttons written inline are slotted too.
    let inline =
        "[[bars]]\nname = \"a\"\nbuttons = [{ id = \"x\", label = \"x\", command = \"x\" }]\n";
    let text = slotted(inline, "a", &[Some(4)]).unwrap();
    assert_eq!(
        HotbarFile::parse(&text).unwrap().bars[0].buttons[0].slot,
        Some(4)
    );
    // A bar the file does not hold, or another count of buttons: refused.
    assert!(slotted(COMBAT, "travel", &[None]).is_err());
    assert!(slotted(COMBAT, "combat", &[None]).is_err());
}

#[test]
fn a_characters_own_bar_is_over_every_characters_and_moves_in_its_own_file() {
    let data = folder("own");
    let layouts = data.join("layouts");
    std::fs::write(data.join(FILE), COMBAT).unwrap();
    let mut hotbars = Hotbars::load(&layouts, Some("GS3"), "Ashryn");
    assert_eq!(hotbars.names(), ["combat"]);
    assert_eq!(hotbars.file.bars[0].buttons.len(), 2);
    // A move is written to every character's file, which holds the bar.
    hotbars.move_button("combat", 0, 2);
    assert_eq!(hotbars.problem, None);
    let every = std::fs::read_to_string(data.join(FILE)).unwrap();
    assert!(every.contains("# My bars.") && every.contains("slot = 2"));
    assert_eq!(hotbars.file.bars[0].grid().slots, [None, Some(1), Some(0)]);
    // The character's own bar of that name is the one shown, and moved.
    let own = character_path(&layouts, Some("GS3"), "Ashryn");
    assert!(own.ends_with("gs3_ashryn.hotbars.toml"));
    std::fs::write(
        &own,
        "[[bars]]\nname = \"combat\"\ncolumns = 2\n[[bars.buttons]]\nid = \"cast\"\nlabel = \"Cast\"\ncommand = \"cast\"\n",
    )
    .unwrap();
    let mut hotbars = Hotbars::load(&layouts, Some("GS3"), "Ashryn");
    assert_eq!(hotbars.file.bars[0].buttons[0].id, "cast");
    hotbars.move_button("combat", 0, 1);
    assert!(std::fs::read_to_string(&own).unwrap().contains("slot = 1"));
    assert_eq!(std::fs::read_to_string(data.join(FILE)).unwrap(), every);
    let _ = std::fs::remove_dir_all(&data);
}

#[test]
fn a_file_that_does_not_read_is_said() {
    let data = folder("broken");
    std::fs::write(data.join(FILE), "[[bars]]\nname = 3\n").unwrap();
    let hotbars = Hotbars::load(&data.join("layouts"), None, "Ashryn");
    assert!(
        hotbars
            .problem
            .as_deref()
            .is_some_and(|why| why.starts_with(FILE))
    );
    assert!(hotbars.file.bars.is_empty());
    let _ = std::fs::remove_dir_all(&data);
}

#[test]
fn a_press_sends_what_the_buttons_state_chooses() {
    let file = HotbarFile::parse(COMBAT).unwrap();
    let mut state = GameState::default();
    state.apply(&Frame::Prompt {
        time: "1000".to_owned(),
        text: ">".to_owned(),
    });
    assert_eq!(
        press(&file, "Combat", "attack", &world(&state)).unwrap(),
        "attack"
    );
    state.apply(&Frame::RoundTime { value: 1004 });
    assert_eq!(
        press(&file, "combat", "attack", &world(&state)).unwrap(),
        "stance defensive"
    );
    // By its nickname, whatever its slot.
    assert_eq!(
        press(&file, "combat", "Sneak", &world(&state)).unwrap(),
        "hide"
    );
    assert!(press(&file, "combat", "stab", &world(&state)).is_err());
    assert!(press(&file, "travel", "go", &world(&state)).is_err());
}

#[test]
fn a_press_names_a_bar_then_a_button() {
    assert_eq!(
        named(" combat  sneak attack "),
        Some(("combat", "sneak attack"))
    );
    assert_eq!(named("combat"), None);
    assert_eq!(named(""), None);
}
