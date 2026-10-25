use hydra_model::GameState;
use hydra_protocol::Frame;
use hydra_ui::condition::Flags;

use super::*;
use crate::keys::Chord;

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
    assert_eq!(hotbars.problem(), None);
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
        press(
            &file,
            (
                &hydra_ui::macros::MacroFile::default(),
                &mut hydra_ui::macros::Runs::default(),
            ),
            "Combat",
            "attack",
            &world(&state)
        )
        .unwrap(),
        "attack"
    );
    state.apply(&Frame::RoundTime { value: 1004 });
    assert_eq!(
        press(
            &file,
            (
                &hydra_ui::macros::MacroFile::default(),
                &mut hydra_ui::macros::Runs::default(),
            ),
            "combat",
            "attack",
            &world(&state)
        )
        .unwrap(),
        "stance defensive"
    );
    // By its nickname, whatever its slot.
    assert_eq!(
        press(
            &file,
            (
                &hydra_ui::macros::MacroFile::default(),
                &mut hydra_ui::macros::Runs::default(),
            ),
            "combat",
            "Sneak",
            &world(&state)
        )
        .unwrap(),
        "hide"
    );
    assert!(
        press(
            &file,
            (
                &hydra_ui::macros::MacroFile::default(),
                &mut hydra_ui::macros::Runs::default(),
            ),
            "combat",
            "stab",
            &world(&state)
        )
        .is_err()
    );
    assert!(
        press(
            &file,
            (
                &hydra_ui::macros::MacroFile::default(),
                &mut hydra_ui::macros::Runs::default(),
            ),
            "travel",
            "go",
            &world(&state)
        )
        .is_err()
    );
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

#[test]
fn a_hotkey_is_read_as_vellum_or_the_keybinds_file_writes_it() {
    let written = |text: &str| hotkey(text).map(|chord| chord.written());
    assert_eq!(written("alt+h").as_deref(), Ok("Alt+KeyH"));
    assert_eq!(written("F5").as_deref(), Ok("F5"));
    assert_eq!(written("ctrl+up").as_deref(), Ok("Ctrl+ArrowUp"));
    assert_eq!(written("ctrl+shift+1").as_deref(), Ok("Ctrl+Shift+Digit1"));
    assert_eq!(written("Alt+KeyH").as_deref(), Ok("Alt+KeyH"));
    // A key that types, alone, or one Hydra does not know.
    assert!(hotkey("h").is_err());
    assert!(hotkey("shift+h").is_err());
    assert!(hotkey("hyper+h").is_err());
}

/// Of two buttons on one key, the first has it; a key a keybind holds is
/// the keybind's; each button says why its key does nothing.
#[test]
fn a_hotkey_presses_its_button_unless_another_holds_it() {
    let text = r#"
[[bars]]
name = "combat"
[[bars.buttons]]
id = "attack"
label = "Attack"
command = "attack"
hotkey = "f5"
[[bars.buttons]]
id = "hide"
label = "Hide"
command = "hide"
hotkey = "alt+h"
[[bars]]
name = "magic"
[[bars.buttons]]
id = "cast"
label = "Cast"
command = "cast"
hotkey = "F5"
[[bars.buttons]]
id = "typing"
label = "Typing"
command = "x"
hotkey = "x"
"#;
    let data = folder("keys");
    std::fs::write(data.join(FILE), text).unwrap();
    let mut hotbars = Hotbars::load(&data.join("layouts"), None, "Ashryn");
    let f5 = Chord::parse("F5").unwrap();
    let alt_h = Chord::parse("Alt+KeyH").unwrap();
    let button = |bar: &str, id: &str| Pressed::Button {
        bar: bar.to_owned(),
        id: id.to_owned(),
    };
    assert_eq!(hotbars.pressed_by(&f5), Some(&button("combat", "attack")));
    assert_eq!(hotbars.pressed_by(&alt_h), Some(&button("combat", "hide")));
    assert_eq!(
        hotbars.hotkey_of("combat", "attack"),
        Some(Ok("F5".to_owned()))
    );
    assert!(
        hotbars
            .hotkey_of("magic", "cast")
            .is_some_and(|said| said.is_err_and(|why| why.contains("combat's attack")))
    );
    assert!(
        hotbars
            .hotkey_of("magic", "typing")
            .is_some_and(|said| said.is_err())
    );
    assert_eq!(hotbars.hotkey_of("combat", "nothing"), None);
    // A keybind holds Alt+H: the keybind's.
    hotbars.keybinds_hold(|chord| *chord == alt_h);
    assert_eq!(hotbars.pressed_by(&alt_h), None);
    assert!(
        hotbars
            .hotkey_of("combat", "hide")
            .is_some_and(|said| said.is_err_and(|why| why.contains("keybind")))
    );
    let _ = std::fs::remove_dir_all(&data);
}

#[test]
fn a_bar_saved_replaces_its_own_and_keeps_the_rest_of_the_file() {
    let mut bar = HotbarFile::parse(COMBAT).unwrap().bars.remove(0);
    bar.rows = Some(2);
    let text = with_bar(COMBAT, &bar, Some("combat")).unwrap();
    assert!(text.contains("# My bars."));
    let file = HotbarFile::parse(&text).unwrap();
    assert_eq!((file.bars.len(), file.bars[0].rows), (1, Some(2)));
    // Renamed: in place of the one it was.
    bar.name = "fight".to_owned();
    let file = HotbarFile::parse(&with_bar(COMBAT, &bar, Some("combat")).unwrap()).unwrap();
    assert_eq!(bar_names(&file), ["fight"]);
    // A new one goes after; one of a name taken is refused.
    let travel = Bar {
        name: "travel".to_owned(),
        ..Bar::default()
    };
    let file = HotbarFile::parse(&with_bar(COMBAT, &travel, None).unwrap()).unwrap();
    assert_eq!(bar_names(&file), ["combat", "travel"]);
    let mut clash = travel.clone();
    clash.name = "combat".to_owned();
    assert!(with_bar(COMBAT, &clash, Some("travel")).is_err());
    // A new bar named as one already there is refused, its buttons kept.
    assert_eq!(
        with_bar(COMBAT, &clash, None),
        Err("There is a hotbar combat already.".to_owned())
    );
    // Into an empty file.
    assert_eq!(
        bar_names(&HotbarFile::parse(&with_bar("", &travel, None).unwrap()).unwrap()),
        ["travel"]
    );
    let gone = without_bar(COMBAT, "combat").unwrap();
    assert!(gone.contains("# My bars.") && HotbarFile::parse(&gone).unwrap().bars.is_empty());
}

#[test]
fn a_bar_made_a_characters_own_leaves_every_characters_file() {
    let data = folder("scope");
    let layouts = data.join("layouts");
    std::fs::write(data.join(FILE), COMBAT).unwrap();
    let mut hotbars = Hotbars::load(&layouts, Some("GS3"), "Ashryn");
    let bar = hotbars.file.bars[0].clone();
    assert!(!hotbars.is_own("combat"));
    hotbars
        .save_bar(&bar, true, Some(("combat", false)))
        .unwrap();
    assert!(hotbars.is_own("combat"));
    let every = std::fs::read_to_string(data.join(FILE)).unwrap();
    assert!(every.contains("# My bars.") && !every.contains("[[bars]]"));
    // Moved back while every character's file has a bar of its name again:
    // refused, not put over it.
    let mut theirs = bar.clone();
    theirs.rows = Some(3);
    hotbars.save_bar(&theirs, false, None).unwrap();
    assert!(
        hotbars
            .save_bar(&bar, false, Some(("combat", true)))
            .is_err()
    );
    hotbars.remove_bar("combat", true).unwrap();
    hotbars.remove_bar("combat", false).unwrap();
    assert!(hotbars.file.bars.is_empty());
    let _ = std::fs::remove_dir_all(&data);
}

fn bar_names(file: &HotbarFile) -> Vec<&str> {
    file.bars.iter().map(|bar| bar.name.as_str()).collect()
}

#[test]
fn a_sheet_is_named_in_the_manifest_and_the_rest_kept() {
    let old = "# My icons.\n[sheets.rogue]\npath = \"rogue.png\"\n";
    let text = with_sheet(old, "mage", ("mage.png", 32)).unwrap();
    assert!(text.contains("# My icons."));
    let sheets = hydra_ui::hotbar::Sheets::parse(&text).unwrap();
    assert_eq!(sheets.sheets.len(), 2);
    assert_eq!(sheets.sheets["mage"].cell(), 32);
    // Named again: in place of the one it was.
    let text = with_sheet(&text, "rogue", ("rogue2.png", 48)).unwrap();
    let sheets = hydra_ui::hotbar::Sheets::parse(&text).unwrap();
    assert_eq!(sheets.sheets["rogue"].path, "rogue2.png");
    assert!(with_sheet("", "rogue", ("rogue.png", 64)).is_ok());
}

/// A sheet whose manifest does not read is refused before the image is
/// copied: an icon of the same name already there is left as it was.
#[test]
fn a_refused_sheet_copies_no_image() {
    let data = folder("icons-refused");
    let icons = data.join(ICONS);
    std::fs::create_dir_all(&icons).unwrap();
    std::fs::write(icons.join(SHEETS), "sheets = [").unwrap();
    std::fs::write(icons.join("rogue.png"), b"the icon already there").unwrap();
    let source = data.join("elsewhere");
    std::fs::create_dir_all(&source).unwrap();
    let file = source.join("rogue.png");
    image::RgbaImage::new(64, 32).save(&file).unwrap();
    let mut hotbars = Hotbars::load(&data.join("layouts"), None, "Ashryn");
    assert!(hotbars.copy_in(&file, Some(("rogue", 32))).is_err());
    crate::store::flush();
    assert_eq!(
        std::fs::read(icons.join("rogue.png")).unwrap(),
        b"the icon already there"
    );
    let _ = std::fs::remove_dir_all(&data);
}

#[test]
fn an_image_is_copied_into_the_icons_folder_and_a_sheet_named() {
    let data = folder("icons");
    let source = data.join("elsewhere");
    std::fs::create_dir_all(&source).unwrap();
    let file = source.join("rogue.png");
    image::RgbaImage::new(64, 32).save(&file).unwrap();
    let mut hotbars = Hotbars::load(&data.join("layouts"), None, "Ashryn");
    assert!(hotbars.copy_in(&source.join("notes.txt"), None).is_err());
    let done = hotbars.copy_in(&file, Some(("rogue", 32))).unwrap();
    assert!(done.contains("rogue"), "{done}");
    assert!(data.join(ICONS).join("rogue.png").is_file());
    assert_eq!(hotbars.sheets.sheets["rogue"].cell(), 32);
    assert_eq!(hotbars.icons_dir(), data.join(ICONS));
    let _ = std::fs::remove_dir_all(&data);
}
