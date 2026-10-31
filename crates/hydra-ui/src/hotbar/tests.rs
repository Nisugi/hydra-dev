use hydra_model::GameState;
use hydra_model::state::effects::Effect;
use hydra_protocol::Frame;

use super::*;
use crate::condition::Flags;

/// A bar as Vellum's own documentation writes one: a countdown of an
/// effect, a state, a default look, an icon Hydra does not read yet.
const VELLUMS: &str = r##"
[[bars]]
name = "combat"
title = "Combat"
icon_size = 32

[[bars.buttons]]
id = "hide"
label = "Hide"
command = "hide"
hotkey = "alt+h"
tooltip = "Attempt to hide"
category = "Stealth"
icon_mode = "icon"

[bars.buttons.icon]
sheet = "rogue"
cell = 5

[bars.buttons.countdown]
source = "effect"
category = "Cooldowns"
name = "Shadow Mastery"
name_match = "contains"

[[bars.buttons.states]]
[bars.buttons.states.when]
type = "indicator"
id = "hidden"
active = true
[bars.buttons.states.style]
label = "Hidden"
fg = "#80ff80"

[[bars.buttons.states]]
[bars.buttons.states.when]
type = "rt_active"
[bars.buttons.states.style]
dim = true

[bars.buttons.default_style]
fg = "#d0d0d0"
"##;

/// A character at server second 1000, standing in the open.
fn state() -> GameState {
    let mut state = GameState::default();
    state.apply(&Frame::Prompt {
        time: "1000".to_owned(),
        text: ">".to_owned(),
    });
    state
}

fn look(button: &Button, state: &GameState) -> Look {
    button.look(&World {
        state,
        flags: &Flags::default(),
        statuses: &Flags::default(),
        unix: 0,
    })
}

fn button(id: &str) -> Button {
    Button {
        id: id.to_owned(),
        label: id.to_owned(),
        command: id.to_owned(),
        ..Button::default()
    }
}

#[test]
fn a_bar_written_for_vellum_reads_and_is_written_back_whole() {
    let file = HotbarFile::parse(VELLUMS).unwrap();
    let bar = file.bar("COMBAT").unwrap();
    assert_eq!(bar.title.as_deref(), Some("Combat"));
    let hide = &bar.buttons[0];
    assert_eq!(hide.hotkey.as_deref(), Some("alt+h"));
    assert_eq!(hide.states.len(), 2);
    assert_eq!(
        hide.countdown,
        Countdowns::from(Some(Countdown::Effect {
            category: EffectCategory::Cooldowns,
            name: "Shadow Mastery".to_owned(),
            name_match: NameMatch::Contains,
        }))
    );
    // Its icon, a sheet's cell, and its face.
    assert_eq!(bar.icon_size, Some(32));
    assert_eq!(
        hide.icon.as_ref().map(|icon| &icon.art),
        Some(&Art::Cell {
            sheet: "rogue".to_owned(),
            cell: 5,
        })
    );
    assert_eq!(hide.icon_mode, IconMode::Icon);
    assert!(bar.rest.is_empty() && hide.rest.is_empty());
    assert_eq!(HotbarFile::parse(&file.to_toml()).unwrap(), file);
}

/// An icon, as each of the ways a file writes one.
fn icon(text: &str) -> Result<Icon, String> {
    #[derive(serde::Deserialize)]
    struct Holder {
        icon: Icon,
    }
    toml::from_str::<Holder>(text)
        .map(|holder| holder.icon)
        .map_err(|why| why.to_string())
}

#[test]
fn an_icon_reads_as_each_way_a_file_writes_one() {
    let rogue = Art::Cell {
        sheet: "rogue".to_owned(),
        cell: 5,
    };
    assert_eq!(
        icon("icon = { sheet = \"rogue\", cell = 5 }").unwrap().art,
        rogue
    );
    assert_eq!(
        icon("icon = { icon = { sheet_cell = { sheet = \"rogue\", cell = 5 } } }")
            .unwrap()
            .art,
        rogue
    );
    let sword = Art::Image("sword.png".to_owned());
    assert_eq!(
        icon("icon = { icon = { image = { path = \"sword.png\" } } }")
            .unwrap()
            .art,
        sword
    );
    let short = icon("icon = { image = \"sword.png\", grayscale = true }").unwrap();
    assert_eq!((short.art.clone(), short.grayscale), (sword, true));
    let bordered = icon(
        "icon = { sheet = \"rogue\", cell = 5, border = \"#00ff00\", border_end = \"#004400\",          border_dir = \"radial\", border_width = 3 }",
    )
    .unwrap();
    assert_eq!(
        (bordered.border_dir, bordered.border_width),
        (GradientDir::Radial, Some(3))
    );
    assert!(icon("icon = { grayscale = true }").is_err());
    assert!(icon("icon = { sheet = \"rogue\", cell = 0 }").is_err());
    // Written back, a cell flat and an image as Vellum nests one.
    let written = |icon: &Icon| {
        #[derive(serde::Serialize)]
        struct Holder<'a> {
            icon: &'a Icon,
        }
        toml::to_string(&Holder { icon }).unwrap()
    };
    assert!(written(&bordered).contains("sheet = \"rogue\""));
    assert!(written(&short).contains("path = \"sword.png\""));
    for one in [bordered, short] {
        assert_eq!(icon(&written(&one)).unwrap(), one);
    }
}

#[test]
fn a_sheets_cell_is_counted_along_its_rows() {
    // Four cells across, two down.
    let sheet = (256, 128);
    assert_eq!(cell_in(1, 64, sheet), Some([0.0, 0.0, 0.25, 0.5]));
    assert_eq!(cell_in(6, 64, sheet), Some([0.25, 0.5, 0.5, 1.0]));
    assert_eq!(cell_in(9, 64, sheet), None);
    assert_eq!(cell_in(0, 64, sheet), None);
    let sheets = Sheets::parse(
        "[sheets.rogue]
path = \"rogue.png\"
",
    )
    .unwrap();
    let dir = std::path::Path::new("icons");
    let rogue = Art::Cell {
        sheet: "rogue".to_owned(),
        cell: 3,
    };
    assert_eq!(
        source(&rogue, dir, &sheets),
        Some((dir.join("rogue.png"), Some((3, CELL))))
    );
    assert_eq!(
        source(&Art::Image("sword.png".to_owned()), dir, &sheets),
        Some((dir.join("sword.png"), None))
    );
    let missing = Art::Cell {
        sheet: "mage".to_owned(),
        cell: 1,
    };
    assert_eq!(source(&missing, dir, &sheets), None);
}

#[test]
fn a_states_icon_shows_instead_of_the_buttons() {
    let mut hide = button("hide");
    hide.icon = Some(Icon::of(Art::Image("hide.png".to_owned())));
    hide.icon_mode = IconMode::IconAndLabel;
    hide.states.push(ButtonState {
        when: Condition::Indicator {
            id: "hidden".to_owned(),
            active: true,
        },
        style: Style {
            icon: Some(Icon::of(Art::Image("hidden.png".to_owned()))),
            ..Style::default()
        },
        countdown: Countdowns::default(),
        command: None,
    });
    let mut state = state();
    let shown = |state: &GameState| look(&hide, state).icon.map(|icon| icon.art);
    assert_eq!(shown(&state), Some(Art::Image("hide.png".to_owned())));
    state.status.set("hidden", true);
    assert_eq!(shown(&state), Some(Art::Image("hidden.png".to_owned())));
    assert_eq!(look(&hide, &state).face, IconMode::IconAndLabel);
}

#[test]
fn an_unknown_condition_does_not_read() {
    let text = "[[bars]]\nname = \"a\"\n[[bars.buttons]]\nid = \"x\"\nlabel = \"x\"\n\
                command = \"x\"\n[[bars.buttons.states]]\nwhen = { type = \"moon_full\" }\n";
    assert!(HotbarFile::parse(text).is_err());
}

#[test]
fn the_first_state_that_holds_styles_the_button() {
    let file = HotbarFile::parse(VELLUMS).unwrap();
    let hide = &file.bars[0].buttons[0];
    let mut state = state();
    // Neither holds: the default look, the button's label.
    let plain = look(hide, &state);
    assert_eq!(
        (
            plain.label.as_str(),
            plain.fg.as_deref(),
            plain.dim,
            plain.state
        ),
        ("Hide", Some("#d0d0d0"), false, None)
    );
    // In roundtime: dimmed, the default look's colour beneath.
    state.apply(&Frame::RoundTime { value: 1005 });
    let busy = look(hide, &state);
    assert_eq!(
        (busy.dim, busy.fg.as_deref(), busy.state),
        (true, Some("#d0d0d0"), Some(1))
    );
    // Hidden as well: the first state wins, whole.
    state.status.set("hidden", true);
    let hidden = look(hide, &state);
    assert_eq!(
        (
            hidden.label.as_str(),
            hidden.fg.as_deref(),
            hidden.dim,
            hidden.state
        ),
        ("Hidden", Some("#80ff80"), false, Some(0))
    );
    assert_eq!(hidden.command, "hide");
}

#[test]
fn a_state_counts_down_and_sends_instead_of_the_button() {
    let mut attack = button("attack");
    attack.countdown = Countdowns::from(Some(Countdown::Roundtime));
    attack.states.push(ButtonState {
        when: Condition::CtActive,
        style: Style::default(),
        countdown: Countdowns::from(Some(Countdown::Casttime)),
        command: Some("stance defensive".to_owned()),
    });
    let mut state = state();
    // Nothing running: no countdown.
    assert_eq!(look(&attack, &state).countdown, None);
    state.apply(&Frame::RoundTime { value: 1003 });
    let swinging = look(&attack, &state);
    assert_eq!(
        (swinging.countdown, swinging.command.as_str()),
        (Some(3), "attack")
    );
    state.apply(&Frame::CastTime { value: 1007 });
    let casting = look(&attack, &state);
    assert_eq!(
        (casting.countdown, casting.command.as_str()),
        (Some(7), "stance defensive")
    );
}

#[test]
fn an_effect_counts_down_its_time_left() {
    let countdown = Countdown::Effect {
        category: EffectCategory::Cooldowns,
        name: "shadow".to_owned(),
        name_match: NameMatch::Contains,
    };
    let mut state = state();
    let left = |state: &GameState| {
        countdown.left(&World {
            state,
            flags: &Flags::default(),
            statuses: &Flags::default(),
            unix: 0,
        })
    };
    assert_eq!(left(&state), None);
    state.effects.insert(
        "9701".to_owned(),
        Effect {
            category: "Cooldowns".to_owned(),
            text: "Shadow Mastery".to_owned(),
            ends_at: Some(1090),
            percent: 50,
        },
    );
    assert_eq!(left(&state), Some(90));
}

#[test]
fn a_characters_bar_replaces_one_of_its_name_whole() {
    let bar = |name: &str, ids: &[&str]| Bar {
        name: name.to_owned(),
        buttons: ids.iter().map(|id| button(id)).collect(),
        ..Bar::default()
    };
    let every = HotbarFile {
        bars: vec![bar("combat", &["attack", "hide"]), bar("travel", &["go"])],
    };
    let own = HotbarFile {
        bars: vec![bar("combat", &["cast"]), bar("magic", &["prep"])],
    };
    let merged = every.merged(own);
    let names: Vec<_> = merged.bars.iter().map(|bar| bar.name.as_str()).collect();
    assert_eq!(names, ["combat", "travel", "magic"]);
    assert_eq!(merged.bars[0].buttons.len(), 1);
    assert_eq!(merged.bars[0].buttons[0].id, "cast");
}

#[test]
fn a_button_is_found_by_its_id_or_its_nickname() {
    let mut hide = button("hide");
    hide.nickname = Some("Sneak".to_owned());
    let mut other = button("sneak-attack");
    other.nickname = Some("hide".to_owned());
    let bar = Bar {
        name: "combat".to_owned(),
        buttons: vec![other, hide],
        ..Bar::default()
    };
    assert_eq!(bar.button("SNEAK").map(|b| b.id.as_str()), Some("hide"));
    // An id is found before a nickname.
    assert_eq!(bar.button("hide").map(|b| b.id.as_str()), Some("hide"));
    assert_eq!(
        bar.button("Sneak-Attack").map(|b| b.id.as_str()),
        Some("sneak-attack")
    );
    assert!(bar.button("stab").is_none());
}

#[test]
fn a_bar_with_no_grid_is_one_row_of_its_buttons() {
    let bar = Bar {
        buttons: vec![button("a"), button("b"), button("c")],
        ..Bar::default()
    };
    let grid = bar.grid();
    assert_eq!((grid.rows, grid.columns), (1, 3));
    assert_eq!(grid.slots, [Some(0), Some(1), Some(2)]);
    assert_eq!(Bar::default().grid().slots, [None]);
}

#[test]
fn buttons_take_their_slots_and_the_rest_fill_in() {
    let mut placed = button("b");
    placed.slot = Some(0);
    let mut clash = button("c");
    clash.slot = Some(0);
    let mut off = button("d");
    off.slot = Some(40);
    let mut corner = button("e");
    corner.slot = Some(5);
    let bar = Bar {
        rows: Some(2),
        columns: Some(3),
        buttons: vec![button("a"), placed, clash, off, corner],
        ..Bar::default()
    };
    let grid = bar.grid();
    assert_eq!((grid.rows, grid.columns), (2, 3));
    // b holds slot 0; a, the taken c and the off-grid d fill in in order.
    assert_eq!(
        grid.slots,
        [Some(1), Some(0), Some(2), Some(3), None, Some(4)]
    );
}

#[test]
fn a_grid_too_small_grows_rows() {
    let bar = Bar {
        rows: Some(1),
        columns: Some(2),
        buttons: vec![button("a"), button("b"), button("c")],
        ..Bar::default()
    };
    let grid = bar.grid();
    assert_eq!((grid.rows, grid.columns), (2, 2));
    assert_eq!(grid.slots, [Some(0), Some(1), Some(2), None]);
}

/// A grid the file makes too big is held to the most a bar may have.
#[test]
fn a_grid_is_held_to_the_most_a_bar_may_have() {
    let bar = Bar {
        rows: Some(60_000),
        columns: Some(60_000),
        buttons: vec![button("a")],
        ..Bar::default()
    };
    let grid = bar.grid();
    assert_eq!((grid.rows, grid.columns), (MOST_ROWS, MOST_COLUMNS));
    assert_eq!(
        grid.slots.len(),
        usize::from(MOST_ROWS) * usize::from(MOST_COLUMNS)
    );
}

#[test]
fn a_button_moved_trades_places_and_the_rest_stay() {
    let mut bar = Bar {
        rows: Some(2),
        columns: Some(2),
        buttons: vec![button("a"), button("b"), button("c")],
        ..Bar::default()
    };
    // To an empty slot.
    bar.move_button(0, 3);
    assert_eq!(bar.grid().slots, [None, Some(1), Some(2), Some(0)]);
    // Onto another: the two trade.
    bar.move_button(3, 1);
    assert_eq!(bar.grid().slots, [None, Some(0), Some(2), Some(1)]);
    // Off the grid, or from an empty slot: nothing moves.
    bar.move_button(1, 9);
    bar.move_button(0, 2);
    assert_eq!(bar.grid().slots, [None, Some(0), Some(2), Some(1)]);
    let slots: Vec<_> = bar.buttons.iter().map(|button| button.slot).collect();
    assert_eq!(slots, [Some(1), Some(3), Some(2)]);
}

/// Timers in order, the first running counted down in its colour: a buff's
/// time while it is up, its cooldown's once it is down, nothing when
/// neither runs. One timer is written as a table, as a file before lists
/// wrote it; more as a list.
#[test]
fn the_first_timer_running_is_counted_down_in_its_colour() {
    let written = r##"
[[bars]]
name = "spells"

[[bars.buttons]]
id = "barkskin"
label = "Bark"
command = "incant 605"
countdown = [
    { source = "effect", category = "Buffs", name = "Barkskin", colour = "#40c040" },
    { source = "effect", category = "Cooldowns", name = "Barkskin", colour = "#e04040" },
]

[[bars.buttons]]
id = "hide"
label = "Hide"
command = "hide"
countdown = { source = "roundtime" }
"##;
    let file = HotbarFile::parse(written).unwrap();
    let bark = &file.bars[0].buttons[0];
    assert_eq!(bark.countdown.0.len(), 2);
    assert_eq!(file.bars[0].buttons[1].countdown.0.len(), 1);
    assert_eq!(
        HotbarFile::parse(&file.to_toml()).unwrap(),
        file,
        "written back as read"
    );
    let effect = |category: &str, ends_at: u32| Effect {
        category: category.to_owned(),
        text: "Barkskin".to_owned(),
        ends_at: Some(ends_at),
        percent: 50,
    };
    let mut state = state();
    let counted = |state: &GameState| {
        let look = look(bark, state);
        (look.countdown, look.countdown_colour)
    };
    assert_eq!(counted(&state), (None, None), "neither runs");
    state
        .effects
        .insert("605c".to_owned(), effect("Cooldowns", 1120));
    assert_eq!(counted(&state), (Some(120), Some("#e04040".to_owned())));
    state
        .effects
        .insert("605".to_owned(), effect("Buffs", 1300));
    assert_eq!(counted(&state), (Some(300), Some("#40c040".to_owned())));
}
