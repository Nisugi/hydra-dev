//! The guide's pictures: the tests' scenes drawn once more and written as
//! PNGs into the folder `HYDRA_GUIDE_IMAGES` names, which `docs.ps1` sets
//! to the guide's images folder. With the variable unset every test here
//! does nothing, so a plain `cargo test` never writes into the repository.
//! Each is ignored, and run with `--ignored`, so a picture is drawn only
//! when asked for.

use std::path::PathBuf;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

/// Where the pictures go, when they are asked for.
fn folder() -> Option<PathBuf> {
    std::env::var_os("HYDRA_GUIDE_IMAGES").map(PathBuf::from)
}

/// `harness` drawn and written as `<folder>/<name>.png`; nothing with no
/// folder asked for.
fn guide_picture<State>(harness: &mut Harness<'_, State>, name: &str) {
    let Some(folder) = folder() else {
        return;
    };
    let _turn = crate::fixture::one_at_a_time();
    std::fs::create_dir_all(&folder).expect("the images folder");
    let image = harness.render().expect("the picture drawn");
    let path = folder.join(format!("{name}.png"));
    image.save(&path).expect("the picture written");
}

/// The hub's Offline tab: the roster, nobody running.
#[test]
#[ignore = "draws a guide picture, only where HYDRA_GUIDE_IMAGES says"]
fn hub_offline() {
    let mut harness = crate::hub::tests::harness(crate::hub::Tab::Offline);
    guide_picture(&mut harness, "hub_offline");
}

/// The play window over Ashryn, in its first layout.
#[test]
#[ignore = "draws a guide picture, only where HYDRA_GUIDE_IMAGES says"]
fn play() {
    let mut harness = crate::play::tests::pictured();
    guide_picture(&mut harness, "play");
}

/// The settings menu, open on Ashryn's pages with a widget's page unfolded.
#[test]
#[ignore = "draws a guide picture, only where HYDRA_GUIDE_IMAGES says"]
fn settings_menu() {
    let mut opened = crate::app::tests::settings::opened_on_ashryns_pages();
    // The test's clicks leave the pointer on the menu; a guide's picture
    // shows none.
    opened.harness.remove_cursor();
    opened.harness.run();
    guide_picture(&mut opened.harness, "settings_menu");
    opened.tidy();
}

/// The theme editor over its default draft.
#[test]
#[ignore = "draws a guide picture, only where HYDRA_GUIDE_IMAGES says"]
fn theme_editor() {
    let mut harness = crate::theme_editor::tests::drawn();
    guide_picture(&mut harness, "theme_editor");
}

/// The theme editor over a draft started from the built-in `from`, `made`
/// as the picture wants it, the sections and groups `opened` clicked in
/// turn; drawn as `name`.
fn theme_picture(
    name: &str,
    from: &str,
    made: impl FnOnce(&mut crate::theme_editor::Editor),
    opened: &[&str],
) {
    let themes = hydra_ui::theme::Themes::built_in();
    let mut editor = crate::theme_editor::Editor::default();
    editor.open();
    editor.start_from(&themes, from);
    made(&mut editor);
    let mut harness = crate::theme_editor::tests::drawn_with(editor, themes);
    for label in opened {
        harness.get_by_label(label).click();
        harness.run();
    }
    harness.remove_cursor();
    harness.run();
    guide_picture(&mut harness, name);
}

/// A theme from one colour: over nothing, an orange seed, three hues.
#[test]
#[ignore = "draws a guide picture, only where HYDRA_GUIDE_IMAGES says"]
fn theme_generate() {
    theme_picture(
        "theme_generate",
        hydra_ui::theme::Theme::DEFAULT,
        |editor| {
            editor.set_base(None);
            let recipe = editor.recipe_mut();
            recipe.seed = [0xc9, 0x73, 0x3a];
            recipe.scheme = hydra_ui::theme::Scheme::Triadic;
        },
        &[],
    );
}

/// A draft from Light: its warm white ground and its blue.
#[test]
#[ignore = "draws a guide picture, only where HYDRA_GUIDE_IMAGES says"]
fn theme_light() {
    theme_picture("theme_light", hydra_ui::theme::Theme::LIGHT, |_| {}, &[]);
}

/// Pins, open on the story's colours: the kinds of line and their None.
#[test]
#[ignore = "draws a guide picture, only where HYDRA_GUIDE_IMAGES says"]
fn theme_pins() {
    theme_picture(
        "theme_pins",
        hydra_ui::theme::Theme::DEFAULT,
        |_| {},
        &["Generate", "Pins", "The story and the room"],
    );
}

/// Pins, open on the channels, each pinned a colour of its own.
#[test]
#[ignore = "draws a guide picture, only where HYDRA_GUIDE_IMAGES says"]
fn theme_channels() {
    use hydra_ui::theme::Token;
    theme_picture(
        "theme_channels",
        hydra_ui::theme::Theme::DEFAULT,
        |editor| {
            let pins = &mut editor.recipe_mut().pins;
            for (token, color) in [
                (Token::ChannelMerchant, [0xe8, 0xb8, 0x4a]),
                (Token::ChannelGeneral, [0x7c, 0xb8, 0xf0]),
                (Token::ChannelHelp, [0x6c, 0xd8, 0x84]),
                (Token::ChannelOoc, [0xf0, 0x8c, 0x80]),
            ] {
                pins.insert(token, color);
            }
        },
        &["Generate", "Pins", "Channels"],
    );
}

/// Shape, open as a theme starts.
#[test]
#[ignore = "draws a guide picture, only where HYDRA_GUIDE_IMAGES says"]
fn theme_shape() {
    theme_picture(
        "theme_shape",
        hydra_ui::theme::Theme::DEFAULT,
        |_| {},
        &["Generate", "Shape"],
    );
}

/// A square, tight look: no corners, tight controls, outlined buttons and
/// filled tabs.
#[test]
#[ignore = "draws a guide picture, only where HYDRA_GUIDE_IMAGES says"]
fn theme_square() {
    use hydra_ui::theme::{Buttons, Density, TabStyle};
    theme_picture(
        "theme_square",
        hydra_ui::theme::Theme::DEFAULT,
        |editor| {
            let shape = editor.shape_mut();
            shape.corners.controls = 0;
            shape.corners.windows = 0;
            shape.corners.bars = 0;
            shape.corners.panes = 0;
            shape.density = Density::Tight;
            shape.buttons = Buttons::Outlined;
            shape.tabs = TabStyle::Filled;
        },
        &["Generate", "Shape"],
    );
}

/// The minimap: the test town, you at its middle room, drawn at twice the
/// scale, since the widget is small.
#[test]
#[ignore = "draws a guide picture, only where HYDRA_GUIDE_IMAGES says"]
fn minimap() {
    use crate::widget::minimap::tests::{drawn_at, here};
    let mut harness = drawn_at(here(2), 2.0);
    harness.run();
    guide_picture(&mut harness, "minimap");
}

/// The hub's New login tab, nothing typed yet.
#[test]
#[ignore = "draws a guide picture, only where HYDRA_GUIDE_IMAGES says"]
fn hub_login() {
    let mut harness = crate::hub::tests::harness(crate::hub::Tab::NewLogin);
    guide_picture(&mut harness, "hub_login");
}

/// The hub with its Menu open.
#[test]
#[ignore = "draws a guide picture, only where HYDRA_GUIDE_IMAGES says"]
fn hub_menu() {
    let mut harness = crate::hub::tests::harness(crate::hub::Tab::Offline);
    harness.get_by_label("Menu").click();
    harness.run();
    harness.remove_cursor();
    harness.run();
    guide_picture(&mut harness, "hub_menu");
}

/// The Teams tab: one team kept, and the editor open on it.
#[test]
#[ignore = "draws a guide picture, only where HYDRA_GUIDE_IMAGES says"]
fn teams() {
    let hunt = hydra_ui::TeamCard {
        name: "Hunt".to_owned(),
        members: vec!["GS3:Nisugi".to_owned(), "GS3:Ashryn".to_owned()],
        mode: hydra_ui::TeamMode::Gui,
    };
    let mut harness = crate::teams::tests::harness(vec![hunt]);
    harness.get_by_label("Edit").click();
    harness.run();
    harness.remove_cursor();
    harness.run();
    guide_picture(&mut harness, "teams");
}

/// One example of the Triggers chapter: its picture's name, the
/// trigger's name, the trigger, and a line from the game to try it on.
type Example = (
    &'static str,
    &'static str,
    hydra_ui::highlight::Rule,
    &'static str,
);

/// A line the game sends: Nexushealbot speaking to Tevye.
const SPEAKING: &str = "Speaking to Tevye, Nexushealbot says, \"I'm running low on mana.\"";
/// A line of Lich's `LNet` chat.
const LNET: &str = "[LNet]-GSIV:Bob: \"hello\"";
/// Spirit Warding I's up message.
const GLOW: &str = "A light blue glow surrounds you.";

/// The examples the Triggers chapter walks through.
fn trigger_examples() -> Vec<Example> {
    let mut examples = line_examples();
    examples.extend(doing_examples());
    examples
}

/// The examples that change a line or call for attention.
fn line_examples() -> Vec<Example> {
    use hydra_ui::highlight::{Rule, Say};
    vec![
        (
            "trigger_colour",
            "My friends",
            Rule {
                category: "Friends".to_owned(),
                text: Some("Tevye | Zelas".to_owned()),
                whole_word: true,
                color: Some("#ecc013".to_owned()),
                ..Rule::default()
            },
            SPEAKING,
        ),
        (
            "trigger_hide",
            "LNet chatter",
            Rule {
                category: "Quiet".to_owned(),
                text: Some("[LNet]".to_owned()),
                squelch: true,
                ..Rule::default()
            },
            LNET,
        ),
        (
            "trigger_alert",
            "Spoken to",
            Rule {
                category: "Alerts".to_owned(),
                text: Some("Speaking to Nisugi".to_owned()),
                sound: Some("ding.wav".to_owned()),
                alert: Some(Say::Line(true)),
                notify: Some(Say::Line(true)),
                cooldown: Some(10.0),
                ..Rule::default()
            },
            "Speaking to Nisugi, Tevye says, \"Are you there?\"",
        ),
    ]
}

/// The examples that do something beyond the line.
fn doing_examples() -> Vec<Example> {
    use hydra_ui::condition::{Cmp, Condition, VitalKind, VitalUnit};
    use hydra_ui::highlight::{Mark, Rule, Say};
    vec![
        (
            "trigger_stun",
            "Stunned",
            Rule {
                category: "Timers".to_owned(),
                regex: Some(r"You are stunned for (\d+) rounds?!".to_owned()),
                timer: Some("Stunned".to_owned()),
                seconds: Some(5),
                caught: Some("$1".to_owned()),
                times: Some(5),
                list: Some("debuff".to_owned()),
                speak: Some(Say::Words("Stunned".to_owned())),
                ..Rule::default()
            },
            "You are stunned for 2 rounds!",
        ),
        (
            "trigger_spell",
            "Spirit Warding I",
            Rule {
                category: "Timers".to_owned(),
                text: Some(GLOW.to_owned()),
                timer: Some("Spirit Warding I".to_owned()),
                seconds: Some(1200),
                down: Some("The light blue glow leaves you.".to_owned()),
                list: Some("active spell".to_owned()),
                ..Rule::default()
            },
            GLOW,
        ),
        (
            "trigger_shorten",
            "Short speech",
            Rule {
                category: "Tidy".to_owned(),
                regex: Some(r#"Speaking to (\w+), (\w+) says, "(.*)""#.to_owned()),
                substitute: Some("$2 to $1: \"$3\"".to_owned()),
                ..Rule::default()
            },
            SPEAKING,
        ),
        (
            "trigger_send",
            "Cast when ready",
            Rule {
                category: "Hunting".to_owned(),
                text: Some("Your spell is ready.".to_owned()),
                send: Some("cast".to_owned()),
                ..Rule::default()
            },
            "Your spell is ready.",
        ),
        (
            "trigger_watch",
            "Health low",
            Rule {
                category: "Alerts".to_owned(),
                when: Some(Condition::Vital {
                    vital: VitalKind::Health,
                    cmp: Cmp::Lt,
                    value: 50,
                    unit: VitalUnit::Percent,
                }),
                sound: Some("alarm.wav".to_owned()),
                alert: Some(Say::Words("Health is low".to_owned())),
                ..Rule::default()
            },
            "",
        ),
        (
            "trigger_status",
            "Ward up",
            Rule {
                category: "Timers".to_owned(),
                text: Some(GLOW.to_owned()),
                status: Some(Mark::Named("Warded".to_owned())),
                ..Rule::default()
            },
            GLOW,
        ),
    ]
}

/// Each example of the Triggers chapter: the trigger form alone, as wide
/// as a page of the guide, with its line tried on it.
#[test]
#[ignore = "draws a guide picture, only where HYDRA_GUIDE_IMAGES says"]
fn trigger_examples_as_drawn() {
    for (picture, name, rule, line) in trigger_examples() {
        let mut draft = crate::highlight_editor::Draft::of(name, &rule);
        line.clone_into(&mut draft.test);
        let categories = vec![rule.category.clone()];
        let mut harness = Harness::builder()
            .with_size((760.0, 1400.0))
            .build_ui_state(
                |ui, draft: &mut crate::highlight_editor::Draft| {
                    egui::Frame::NONE.inner_margin(8.0).show(ui, |ui| {
                        ui.set_max_width(744.0);
                        let _ = draft.show(ui, Some(name), &categories);
                    });
                },
                draft,
            );
        harness.run();
        harness.fit_contents();
        guide_picture(&mut harness, picture);
    }
}

/// The Streams page: a rule sending `[LNet]` lines to a window of their own,
/// made from one of them, chosen in the list over the rule built in, its
/// line tried on it.
#[test]
#[ignore = "draws a guide picture, only where HYDRA_GUIDE_IMAGES says"]
fn streams_page() {
    use hydra_session::stream_rules::{Rule, Rules};
    let lnet = Rule {
        name: "LNet window".to_owned(),
        text: Some("[LNet]".to_owned()),
        regex: None,
        ..Rule::like(None, LNET, &[], "lnet")
    };
    let rules = Rules {
        loot_given: true,
        rules: vec![lnet.clone(), Rule::fighting()],
    };
    let mut editor = crate::stream_editor::Editor::default();
    editor.brought(crate::stream_editor::Brought {
        rule: lnet,
        line: LNET.to_owned(),
    });
    let mut harness = Harness::builder()
        .with_size((1000.0, 640.0))
        .build_ui_state(
            |ui, editor: &mut crate::stream_editor::Editor| {
                let _ = editor.show(ui, &rules);
            },
            editor,
        );
    harness.run();
    harness.get_by_label("LNet window").click();
    harness.run();
    harness.remove_cursor();
    harness.run();
    guide_picture(&mut harness, "streams_lnet");
}

/// The trigger editor over the chapter's examples: the list by category,
/// one chosen.
#[test]
#[ignore = "draws a guide picture, only where HYDRA_GUIDE_IMAGES says"]
fn triggers_editor() {
    let mut file = hydra_ui::highlight::HighlightFile::default();
    for (_, name, rule, _) in trigger_examples() {
        file.rules.insert(name.to_owned(), rule);
    }
    let mut harness = Harness::builder()
        .with_size((1000.0, 640.0))
        .build_ui_state(
            |ui, editor: &mut crate::highlight_editor::Editor| {
                let _ = editor.show(ui, &file);
            },
            crate::highlight_editor::Editor::default(),
        );
    harness.run();
    harness.get_by_label("Alerts (2)").click();
    harness.run();
    harness.get_by_label("Spoken to").click();
    harness.run();
    harness.remove_cursor();
    harness.run();
    guide_picture(&mut harness, "triggers_editor");
}

/// The Macros page: the editor over a macro with its key, its commands
/// read back, and its condition.
#[test]
#[ignore = "draws a guide picture, only where HYDRA_GUIDE_IMAGES says"]
fn macros_page() {
    use hydra_ui::condition::{Cmp, Condition, VitalKind, VitalUnit};
    use hydra_ui::macros::MacroDef;
    let barrage = MacroDef {
        name: "barrage".to_owned(),
        chain: "stance off
rt
weapon barrage"
            .to_owned(),
        key: Some("F5".to_owned()),
        set: Some(1),
        alias: Some("wb".to_owned()),
        when: Some(Condition::Vital {
            vital: VitalKind::Stamina,
            cmp: Cmp::Ge,
            value: 60,
            unit: VitalUnit::Absolute,
        }),
        ..MacroDef::default()
    };
    let flee = MacroDef {
        name: "flee".to_owned(),
        chain: "stance def, hide".to_owned(),
        key: Some("F6".to_owned()),
        ..MacroDef::default()
    };
    let view = crate::macro_editor::View {
        macros: vec![(barrage, true), (flee, false)],
        character: Some("Ashryn"),
        world: None,
        folder: crate::hotbar_editor::Folder::default(),
    };
    let mut harness = Harness::builder()
        .with_size((1000.0, 560.0))
        .build_ui_state(
            |ui, editor: &mut crate::macro_editor::Editor| {
                let _ = editor.show(ui, &view);
            },
            crate::macro_editor::Editor::default(),
        );
    harness.run();
    harness.get_by_label("barrage  [own]").click();
    harness.run();
    harness.remove_cursor();
    harness.run();
    guide_picture(&mut harness, "macros_page");
}

/// The hotbar editor over a bar whose button runs a macro.
#[test]
#[ignore = "draws a guide picture, only where HYDRA_GUIDE_IMAGES says"]
fn hotbar_macro() {
    use hydra_ui::hotbar::{Bar, Button};
    let bar = Bar {
        name: "combat".to_owned(),
        rows: Some(1),
        columns: Some(4),
        buttons: vec![
            Button {
                id: "barrage".to_owned(),
                macro_name: Some("barrage".to_owned()),
                ..Button::default()
            },
            Button {
                id: "flee".to_owned(),
                macro_name: Some("flee".to_owned()),
                ..Button::default()
            },
        ],
        ..Bar::default()
    };
    let view = crate::hotbar_editor::View {
        bars: vec![(bar, true)],
        macros: hydra_ui::macros::MacroFile {
            macros: vec![
                hydra_ui::macros::MacroDef {
                    name: "barrage".to_owned(),
                    chain: "weapon barrage".to_owned(),
                    label: Some("Barrage".to_owned()),
                    ..hydra_ui::macros::MacroDef::default()
                },
                hydra_ui::macros::MacroDef {
                    name: "flee".to_owned(),
                    chain: "stance def, hide".to_owned(),
                    ..hydra_ui::macros::MacroDef::default()
                },
            ],
        },
        character: Some("Ashryn"),
        world: None,
        folder: crate::hotbar_editor::icon::Folder::default(),
    };
    let mut harness = Harness::builder()
        .with_size((1000.0, 700.0))
        .build_ui_state(
            |ui, editor: &mut crate::hotbar_editor::Editor| {
                let _ = editor.show(ui, &view);
            },
            crate::hotbar_editor::Editor::default(),
        );
    harness.run();
    harness.get_by_label("combat  [own]").click();
    harness.run();
    // The bar's preview shows the button too: the chooser's is the last.
    if let Some(chooser) = harness.get_all_by_label("Barrage").last() {
        chooser.click();
    }
    harness.run();
    harness.remove_cursor();
    harness.run();
    guide_picture(&mut harness, "hotbar_macro");
}

/// The trigger editor's New, open on the kinds of trigger.
#[test]
#[ignore = "draws a guide picture, only where HYDRA_GUIDE_IMAGES says"]
fn triggers_new() {
    let file = hydra_ui::highlight::HighlightFile::default();
    let mut harness = Harness::builder().with_size((760.0, 280.0)).build_ui_state(
        |ui, editor: &mut crate::highlight_editor::Editor| {
            let _ = editor.show(ui, &file);
        },
        crate::highlight_editor::Editor::default(),
    );
    harness.run();
    harness.get_by_label("New").click();
    harness.run();
    harness.remove_cursor();
    harness.run();
    guide_picture(&mut harness, "triggers_new");
}

/// The Lookout page of the settings menu: its choices as they come, and how
/// much a game's lookout has learned from three weeks of a group's logs.
#[test]
#[ignore = "draws a guide picture, only where HYDRA_GUIDE_IMAGES says"]
fn lookout_page() {
    let dir = std::env::temp_dir().join(format!("hydra-guide-lookout-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a folder");
    let learned = hydra_lookout::Counts {
        learned: 7_489,
        learning: 11_374,
        bytes: 207_790,
    };
    let page = hydra_board::lookout::page(&dir, &[("Prime".to_owned(), learned)]);
    let fonts = crate::fonts::Names::default();
    let icons = crate::hotbar_editor::icon::Folder::default();
    let mut harness = Harness::builder().with_size((720.0, 430.0)).build_ui_state(
        move |ui, menu: &mut crate::menu::Menu| {
            egui::Frame::NONE.inner_margin(8.0).show(ui, |ui| {
                let pickers = crate::menu::Pickers {
                    fonts: &fonts,
                    icons: &icons,
                    live: crate::highlight_editor::when::Live {
                        world: None,
                        names: &[],
                    },
                };
                let _ = menu.page(ui, &page, pickers);
            });
        },
        crate::menu::Menu::default(),
    );
    harness.run();
    guide_picture(&mut harness, "lookout_page");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The story with another player's kill told briefly: the attack's first
/// line, its roll, the damage on the line that ended it, and the kill.
#[test]
#[ignore = "draws a guide picture, only where HYDRA_GUIDE_IMAGES says"]
fn fights_brief() {
    use crate::widget::{Chosen, Drawn as _, Seen, Widget};
    use hydra_session::Event;
    use hydra_session::brief::{Attacker, Brief, BriefLine, Target};
    const KILL: [&str; 4] = [
        "Ashryn gestures at a grizzled troll.",
        "  CS: +538 - TD: +434 + CvA: -10 + d100: +27 == +121",
        "   ... 47 points of damage!",
        "   The blow shatters the troll's skull, killing it instantly.",
    ];
    let mut story = hydra_ui::Story::default();
    let mut wire = KILL.join("\n");
    wire.push('\n');
    wire.push_str("<prompt time=\"1\">&gt;</prompt>\n");
    let mut parser = hydra_protocol::Parser::new();
    for frame in parser.push_bytes(wire.as_bytes()) {
        let prompt = match &frame {
            hydra_protocol::Frame::Prompt { text, .. } => Some(text.clone()),
            _ => None,
        };
        story.hear(&Event::Frame(Box::new(frame)));
        if let Some(prompt) = prompt {
            story.hear(&Event::Prompt(prompt));
        }
    }
    story.hear(&Event::Brief(Box::new(Brief {
        attacker: Attacker::Player("Ashryn".to_owned()),
        lines: KILL.iter().map(|line| (*line).to_owned()).collect(),
        block: vec![
            BriefLine::Line(0),
            BriefLine::Roll(1),
            BriefLine::Damage {
                damage: 47,
                then: Some(3),
            },
            BriefLine::Left {
                target: Target {
                    exist: "123".to_owned(),
                    noun: "troll".to_owned(),
                    name: "grizzled troll".to_owned(),
                },
                state: "KILLED".to_owned(),
            },
        ],
        first: 0,
        others: 0,
        left_over: Vec::new(),
        shooter: None,
        told: Vec::new(),
    })));
    story.hear(&Event::ChunkDone);
    let mut harness = Harness::builder()
        .with_size((620.0, 140.0))
        .build_ui(move |ui| {
            let seen = Seen {
                snapshot: None,
                story: &story,
                who: None,
                open: &[],
                tags: None,
                minimap: None,
                travel: None,
                notes: None,
                trainer: None,
                hydra: true,
            };
            let _ = Widget::Story.draw_with(ui, &seen, egui::Id::new("brief"), &Chosen::default());
        });
    harness.run();
    guide_picture(&mut harness, "fights_brief");
}
