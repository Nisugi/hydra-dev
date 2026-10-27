//! Presets, Hydra's and a player's library.

use std::collections::HashSet;

use egui::Vec2;

use super::*;
use crate::layout::{CellRect, Custom, Holds, Layout, Placed};
use crate::widget::Widget;

/// The widgets of a custom window, in its cells' order.
fn in_custom(custom: &Custom) -> Vec<Widget> {
    custom
        .cells
        .iter()
        .flat_map(|cell| cell.tabs.iter().map(|tab| tab.widget.clone()))
        .collect()
}

/// Hydra's presets: each named once; the loadout the hands, spell, reserve
/// and the two clocks side by side.
#[test]
fn hydras_presets_are_put_together() {
    let presets = Preset::hydras();
    let names: HashSet<&str> = presets.iter().map(|preset| preset.name.as_str()).collect();
    assert_eq!(names.len(), presets.len());
    let mut layout = Layout::with_room_parts(Vec2::new(900.0, 600.0));
    let loadout = presets
        .iter()
        .find(|preset| preset.name == "Loadout")
        .expect("a loadout");
    let placed = layout.add_preset(loadout, None);
    let Some(Holds::Custom(custom)) = layout.holder(placed).map(|holder| &holder.holds) else {
        panic!("a custom window");
    };
    assert_eq!(
        in_custom(custom),
        [
            Widget::RightHand,
            Widget::LeftHand,
            Widget::Prepared,
            Widget::Reserve,
            Widget::Roundtime,
            Widget::CastTime
        ]
    );
    let top = |widget: &Widget| {
        custom
            .cells
            .iter()
            .find(|cell| cell.tabs.iter().any(|tab| &tab.widget == widget))
            .map(|cell| cell.rect().min.y)
    };
    assert_eq!(
        top(&Widget::Roundtime),
        top(&Widget::CastTime),
        "the clocks in one row"
    );
}

/// Placing a preset places a copy: its widgets get ids of their own, each
/// copy apart, and saving over the preset later changes no copy.
#[test]
fn a_preset_placed_is_a_copy() {
    let mut layout = Layout::with_room_parts(Vec2::new(900.0, 600.0));
    let shipped = Preset::hydras().remove(0);
    let first = layout.add_preset(&shipped, None);
    let second = layout.add_preset(&shipped, None);
    assert_ne!(first, second);
    let mut ids = HashSet::new();
    for holder in &layout.holders {
        let placed: Vec<u32> = match &holder.holds {
            Holds::One(placed) => vec![placed.id],
            Holds::Custom(custom) => custom
                .cells
                .iter()
                .flat_map(|cell| cell.tabs.iter().map(|tab| tab.id))
                .collect(),
        };
        for id in placed {
            assert!(ids.insert(id), "widget {id} twice");
        }
        assert!(ids.insert(holder.id), "window {}", holder.id);
    }
    let mut library = Library::load(None);
    library.keep(shipped.clone());
    let Some(Holds::Custom(custom)) = layout.holder(first).map(|holder| &holder.holds) else {
        panic!("a custom window");
    };
    library.keep(Preset::of(
        &shipped.name,
        &Custom::empty(&shipped.name, Vec2::new(10.0, 10.0)),
    ));
    let Some(Holds::Custom(after)) = layout.holder(first).map(|holder| &holder.holds) else {
        panic!("still a custom window");
    };
    assert_eq!(after, custom, "the copy placed is untouched");
    assert_eq!(library.presets().len(), 1, "kept over the same name");
}

/// A preset placed for another character: each widget follows that one,
/// but a story, which stays its own window's.
#[test]
fn a_preset_placed_for_another_follows_but_its_story() {
    let mut layout = Layout::with_room_parts(Vec2::new(900.0, 600.0));
    let placed = |id, widget| Placed { id, widget };
    let custom = Custom::rows(
        "Mixed",
        vec![
            vec![placed(0, Widget::Story)],
            vec![placed(0, Widget::Health)],
        ],
        Vec2::new(200.0, 200.0).into(),
    );
    let window = layout.add_preset(&Preset::of("Mixed", &custom), Some("Baelor"));
    let Some(Holds::Custom(custom)) = layout.holder(window).map(|holder| &holder.holds) else {
        panic!("a custom window");
    };
    for tab in custom.cells.iter().flat_map(|cell| cell.tabs.iter()) {
        let follows = layout.follows.get(&tab.id).map(String::as_str);
        match tab.widget {
            Widget::Story => assert_eq!(follows, None),
            _ => assert_eq!(follows, Some("Baelor")),
        }
    }
}

/// The library is kept in its file: what is kept is there when it is read
/// again, one of the same name kept over, a forgotten one gone; no file, or
/// one of another version, is an empty library.
#[test]
fn the_library_is_kept_in_its_file() {
    let dir = std::env::temp_dir().join(format!("hydra-presets-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        Library::load(Some(dir.clone())).presets().is_empty(),
        "no file"
    );
    let mut library = Library::load(Some(dir.clone()));
    let mut hydras = Preset::hydras().into_iter();
    let (Some(one), Some(other)) = (hydras.next(), hydras.next()) else {
        panic!("Hydra's presets");
    };
    let (forgotten, kept) = (one.name.clone(), other.name.clone());
    library.keep(one);
    library.keep(other);
    assert_eq!(
        Library::load(Some(dir.clone())).presets(),
        library.presets()
    );
    library.forget(&forgotten);
    let read = Library::load(Some(dir.clone()));
    let names: Vec<&str> = read
        .presets()
        .iter()
        .map(|preset| preset.name.as_str())
        .collect();
    assert_eq!(names, [kept.as_str()]);
    let file = dir.join(FILE);
    let text = std::fs::read_to_string(&file).expect("written");
    std::fs::write(&file, text.replace("\"version\": 1", "\"version\": 2")).expect("written");
    assert!(
        Library::load(Some(dir.clone())).presets().is_empty(),
        "another version"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A library that cannot be read is not loaded empty and then written over
/// by the next preset saved: it is kept beside as `.unread`, and the player
/// is told.
#[test]
fn an_unreadable_library_is_kept_not_written_over() {
    let dir = std::env::temp_dir().join(format!("hydra-presets-unread-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("made");
    let file = dir.join(FILE);
    std::fs::write(&file, "{ \"version\": 1, \"presets\": [ broken").expect("written");
    let mut library = Library::load(Some(dir.clone()));
    assert!(library.presets().is_empty());
    assert!(library.unsaved.is_some(), "the player is told");
    let Some(vitals) = Preset::hydras().into_iter().next() else {
        panic!("Hydra's presets");
    };
    library.keep(vitals);
    let kept = std::fs::read_to_string(crate::layout::kept::unread(&file)).expect("kept beside");
    assert!(kept.contains("broken"), "{kept}");
    assert_eq!(Library::load(Some(dir.clone())).presets().len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A character named Presets keeps its layout beside the library, not over
/// it: both are read back whole.
#[test]
fn a_character_named_presets_keeps_the_library_whole() {
    let dir = std::env::temp_dir().join(format!("hydra-presets-named-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut library = Library::load(Some(dir.clone()));
    let Some(vitals) = Preset::hydras().into_iter().next() else {
        panic!("Hydra's presets");
    };
    library.keep(vitals);
    let layout = Layout::with_room_parts(Vec2::new(1200.0, 800.0));
    layout.save(&dir, None, "Presets").expect("saved");
    assert_eq!(
        Library::load(Some(dir.clone())).presets(),
        library.presets()
    );
    assert_eq!(Layout::load(&dir, None, "Presets").as_ref(), Some(&layout));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Hydra's Indicators preset holds all twenty, three a row; its Effects
/// preset is one tab stack of the four lists, Active Spells showing.
#[test]
fn the_indicators_and_effects_presets_are_whole() {
    let presets = Preset::hydras();
    let found = |name: &str| {
        presets
            .iter()
            .find(|preset| preset.name == name)
            .cloned()
            .expect(name)
    };
    let mut layout = Layout::with_room_parts(Vec2::new(900.0, 600.0));
    let indicators = layout.add_preset(&found("Indicators"), None);
    let Some(Holds::Custom(custom)) = layout.holder(indicators).map(|holder| &holder.holds) else {
        panic!("a custom window");
    };
    assert_eq!(
        custom.cells.len(),
        20,
        "the game's nineteen and the group leader"
    );
    let effects = layout.add_preset(&found("Effects"), None);
    let Some(Holds::Custom(custom)) = layout.holder(effects).map(|holder| &holder.holds) else {
        panic!("a custom window");
    };
    assert_eq!(custom.cells.len(), 1, "one tab stack");
    assert_eq!(custom.cells[0].tabs.len(), 4);
    assert_eq!(
        custom.cells[0].shown().map(|shown| shown.widget.clone()),
        Some(Widget::Effects(crate::widget::Category::ActiveSpells))
    );
}

/// Hydra's Streams preset is one tab stack of the streams most read.
#[test]
fn the_streams_preset_stacks_the_streams_most_read() {
    let streams = Preset::hydras()
        .into_iter()
        .find(|preset| preset.name == "Streams")
        .expect("a streams preset");
    let mut layout = Layout::with_room_parts(Vec2::new(900.0, 600.0));
    let window = layout.add_preset(&streams, None);
    let Some(Holds::Custom(custom)) = layout.holder(window).map(|holder| &holder.holds) else {
        panic!("a custom window");
    };
    assert_eq!(custom.cells.len(), 1);
    let names: Vec<String> = custom.cells[0]
        .tabs
        .iter()
        .map(|tab| tab.widget.name().into_owned())
        .collect();
    assert_eq!(
        names,
        ["Thoughts", "Speech", "Arrivals", "Deaths", "Announcements"]
    );
    assert_eq!(layout.streams().len(), 5, "each an open stream");
}
