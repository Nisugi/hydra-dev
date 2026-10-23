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

/// What is installed is read with the kind its ledger says and its first
/// picture; named under its kind without the kind it starts with.
#[test]
fn an_installed_pack_is_read_by_its_kind_and_named_under_it() {
    use crate::frames::packs::{kept, kept_name};
    let pool = std::env::temp_dir().join(format!("hydra-pack-kept-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&pool);
    std::fs::create_dir_all(pool.join("packs")).expect("made");
    std::fs::write(
        pool.join("packs").join("installed.toml"),
        "[pack.doll_amber]\nversion = \"2\"\nkind = \"dolls\"\n\
         [pack.doll_amber.files]\n\"global/images/dolls/stealth_female_amber.png\" = \"x\"\n\
         [pack.bodies_elf]\nversion = \"1\"\nkind = \"bodies\"\n",
    )
    .expect("written");
    let read = kept(&pool);
    assert_eq!(read.len(), 1, "a kind Hydra does not read is left out");
    let amber = &read["doll_amber"];
    assert_eq!(amber.kind, "dolls");
    assert_eq!(
        amber.picture.as_deref(),
        Some(
            pool.join("global/images/dolls/stealth_female_amber.png")
                .as_path()
        )
    );
    let _ = std::fs::remove_dir_all(&pool);

    assert_eq!(kept_name("doll_amber", "dolls"), "Amber");
    assert_eq!(kept_name("orb_fills_arcane", "orb_fills"), "Arcane");
    assert_eq!(kept_name("compass_bardic_brass", "compass"), "Bardic brass");
    assert_eq!(kept_name("frame_kits_craft", "frame_kits"), "Craft");
    assert_eq!(kept_name("odd_one", "dolls"), "Odd one");
}

/// Before the catalogue is looked at, what is installed is a section for
/// each kind, closed, with its count, a kind of more than ten in groups of
/// ten; a pack is named under its kind, with Remove.
#[test]
fn what_is_installed_is_by_kind_then_by_tens() {
    use super::installed_only;
    use crate::frames::packs::Kept;
    let pack = |kind: &str| Kept {
        version: "2".to_owned(),
        kind: kind.to_owned(),
        picture: None,
    };
    let mut kept: BTreeMap<String, Kept> = (1..=12)
        .map(|n| (format!("doll_kept_{n:02}"), pack("dolls")))
        .collect();
    kept.insert("compass_amber".to_owned(), pack("compass"));
    let pool = std::env::temp_dir().join(format!("hydra-pack-installed-{}", std::process::id()));
    let mut harness = Harness::builder()
        .with_size((600.0, 900.0))
        .build_ui(move |ui| installed_only(ui, &kept, &[], &pool));
    harness.run();
    for heading in ["Installed", "Dolls (12)", "Compasses (1)"] {
        assert!(harness.query_by_label(heading).is_some(), "{heading}");
    }
    assert!(harness.query_by_label("Amber").is_none(), "closed");
    harness.get_by_label("Compasses (1)").click();
    harness.run();
    assert!(
        harness.query_by_label("Amber").is_some(),
        "named under its kind"
    );
    assert!(harness.query_by_label("Remove").is_some());
    harness.get_by_label("Dolls (12)").click();
    harness.run();
    for group in ["Sets 1–10", "Sets 11–12"] {
        assert!(harness.query_by_label(group).is_some(), "{group}");
    }
}
