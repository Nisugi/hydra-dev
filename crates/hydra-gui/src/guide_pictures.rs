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
