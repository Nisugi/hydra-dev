//! The guide's pictures: the tests' scenes drawn once more and written as
//! PNGs into the folder `HYDRA_GUIDE_IMAGES` names, which `docs.ps1` sets
//! to the guide's images folder. With the variable unset every test here
//! does nothing, so a plain `cargo test` never writes into the repository.
//! Each is ignored, and run with `--ignored`, so a picture is drawn only
//! when asked for.

use std::path::PathBuf;

use egui_kittest::Harness;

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

/// The minimap: the test town, you at its middle room.
#[test]
#[ignore = "draws a guide picture, only where HYDRA_GUIDE_IMAGES says"]
fn minimap() {
    let mut harness = crate::widget::minimap::tests::drawn(crate::widget::minimap::tests::here(2));
    harness.run();
    guide_picture(&mut harness, "minimap");
}
