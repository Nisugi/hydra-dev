use std::collections::BTreeMap;
use std::fmt::Write as _;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::{group_title, kinds};
use crate::frames::packs::{Catalogue, preview_asked};

/// A catalogue of 23 compass sets and 3 dolls, none with a preview to
/// fetch, each id this test's own.
fn catalogue() -> Catalogue {
    let mut text = String::new();
    for n in 1..=23 {
        let _ = write!(
            text,
            "[[pack]]\nid = \"compass_grouped_{n}\"\ntitle = \"set {n}\"\nkind = \"compass\"\n\
             version = \"1\"\nurl = \"https://x/c{n}.zip\"\n"
        );
    }
    for n in 1..=3 {
        let _ = write!(
            text,
            "[[pack]]\nid = \"doll_grouped_{n}\"\ntitle = \"doll {n}\"\nkind = \"dolls\"\n\
             version = \"1\"\nurl = \"https://x/d{n}.zip\"\n"
        );
    }
    Catalogue::parse(&text).expect("a catalogue")
}

/// A group is called by the places of its first and last packs.
#[test]
fn a_group_says_which_sets_it_holds() {
    assert_eq!(group_title(0, 10), "Sets 1–10");
    assert_eq!(group_title(1, 10), "Sets 11–20");
    assert_eq!(group_title(2, 3), "Sets 21–23");
}

/// The list is a section for each kind, with its count, closed; a kind of
/// more than ten is in groups of ten, each closed; a group's packs show,
/// and its previews are asked for, only once it is opened; a kind of ten
/// or fewer shows its packs as it opens.
#[test]
fn the_list_is_by_kind_then_by_tens_and_a_group_is_fetched_as_it_opens() {
    let pool = std::env::temp_dir().join(format!("hydra-pack-groups-{}", std::process::id()));
    let shown = pool.clone();
    let catalogue = catalogue();
    let mut harness = Harness::builder()
        .with_size((600.0, 900.0))
        .build_ui(move |ui| {
            let (fetches, have) = (BTreeMap::new(), BTreeMap::new());
            let offered = kinds(ui, &catalogue, (&fetches, &have), &shown, &|| {});
            assert_eq!(offered.len(), 26, "every pack offered, opened or not");
        });
    harness.run();
    for heading in ["Compasses (23)", "Dolls (3)"] {
        assert!(harness.query_by_label(heading).is_some(), "{heading}");
    }
    assert!(harness.query_by_label("Sets 1–10").is_none(), "closed");

    harness.get_by_label("Compasses (23)").click();
    harness.run();
    for group in ["Sets 1–10", "Sets 11–20", "Sets 21–23"] {
        assert!(harness.query_by_label(group).is_some(), "{group}");
    }
    assert!(
        harness.query_by_label("set 11").is_none(),
        "its groups closed"
    );
    assert!(!preview_asked("compass_grouped_11"), "nothing asked yet");

    harness.get_by_label("Sets 11–20").click();
    harness.run();
    assert!(harness.query_by_label("set 11").is_some());
    assert!(harness.query_by_label("set 20").is_some());
    assert!(harness.query_by_label("set 1").is_none(), "another group's");
    assert!(
        preview_asked("compass_grouped_11"),
        "its previews asked for"
    );
    assert!(!preview_asked("compass_grouped_1"), "not a closed group's");
    assert!(!preview_asked("compass_grouped_21"));

    harness.get_by_label("Dolls (3)").click();
    harness.run();
    assert!(
        harness.query_by_label("doll 2").is_some(),
        "no groups for three"
    );
    assert!(preview_asked("doll_grouped_2"));
}
