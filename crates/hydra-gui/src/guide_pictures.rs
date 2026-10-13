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
            "trigger_move",
            "LNet window",
            Rule {
                category: "Tidy".to_owned(),
                text: Some("[LNet]".to_owned()),
                redirect: Some("lnet".to_owned()),
                ..Rule::default()
            },
            LNET,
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
