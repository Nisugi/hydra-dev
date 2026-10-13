use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use hydra_ui::settings::{RowKind, Value};

use super::{CompassLook, PICTURE, Set, WAYS, compass, name, rows, set, sets};

/// A folder of the test's own, empty.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hydra-compass-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a folder");
    dir
}

/// A set's file names its ways, those it knows, in its order; one that
/// names none has all eleven; one that is not TOML is none.
#[test]
fn a_sets_file_says_its_ways() {
    let set = Set::of_toml("layout = \"hub\"\nways = [\"n\", \"OUT\", \"sideways\", \"up\"]\n");
    assert_eq!(
        set.map(|set| set.ways),
        Some(vec!["n".to_owned(), "out".to_owned(), "up".to_owned()])
    );
    assert_eq!(
        Set::of_toml("layout = \"hub\"\n").map(|set| set.ways.len()),
        Some(WAYS.len())
    );
    assert_eq!(Set::of_toml("ways = ["), None);
}

/// The sets are the pool's folders that hold a `compass.toml`, in name
/// order, each called by its folder's name; the page offers them after
/// Words, and keeps the one chosen until put back.
#[test]
fn the_page_offers_the_pools_sets() {
    let data = folder("pool");
    let pool = super::pool(&data);
    for set in ["sorcerers_obsidian", "amber"] {
        std::fs::create_dir_all(pool.join(set)).expect("a set's folder");
        std::fs::write(pool.join(set).join("compass.toml"), "layout = \"hub\"\n").expect("written");
    }
    std::fs::create_dir_all(pool.join("half_copied")).expect("a folder with no file");
    let found = sets(&data);
    assert_eq!(
        found.iter().map(|path| name(path)).collect::<Vec<_>>(),
        ["amber", "sorcerers obsidian"]
    );

    let row = rows(None, &found).remove(0);
    assert_eq!(row.key, PICTURE);
    let RowKind::Choice(choices) = &row.kind else {
        panic!("a choice: {:?}", row.kind);
    };
    let called: Vec<&str> = choices.iter().map(|(_, called)| called.as_str()).collect();
    assert_eq!(called, ["Words", "amber", "sorcerers obsidian"]);
    assert_eq!((row.value, row.here), (Value::Text(String::new()), false));

    let mut look = CompassLook::default();
    let amber = found[0].display().to_string();
    set(&mut look, PICTURE, Some(&amber)).expect("chosen");
    assert_eq!(look.picture.as_deref(), Some(amber.as_str()));
    let row = rows(Some(&look), &found).remove(0);
    assert_eq!((row.value, row.here), (Value::Text(amber), true));
    set(&mut look, PICTURE, None).expect("put back");
    assert_eq!(look, CompassLook::default(), "words again");
    assert!(set(&mut look, "colour", Some("red")).is_err());
    let _ = std::fs::remove_dir_all(&data);
}

/// A layer of a set made here, the rose's size, 160 by 120: clear but for
/// a block from `(left, top)` to `(right, bottom)`, `alpha` solid.
fn block(
    (left, top, right, bottom): (u32, u32, u32, u32),
    alpha: u8,
    rgb: [u8; 3],
) -> image::RgbaImage {
    let mut image = image::RgbaImage::new(160, 120);
    for y in top..bottom {
        for x in left..right {
            image.put_pixel(x, y, image::Rgba([rgb[0], rgb[1], rgb[2], alpha]));
        }
    }
    image
}

/// A hub set made here: a grey rose; `n` a bar at the top whose glow
/// reaches faintly over the middle; `out` a solid square in the middle;
/// `ne` a block to the top right.
fn a_set(dir: &Path) {
    let (width, height) = (160, 120);
    block((0, 0, width, height), 255, [60, 60, 66])
        .save(dir.join("rose.png"))
        .expect("the rose");
    let mut north = block((70, 0, 90, 50), 255, [240, 180, 40]);
    // Its glow, faint, over the middle where `out` is.
    for y in 50..70 {
        for x in 70..90 {
            north.put_pixel(x, y, image::Rgba([240, 180, 40, 90]));
        }
    }
    north.save(dir.join("n.png")).expect("n");
    block((65, 50, 95, 75), 255, [250, 210, 60])
        .save(dir.join("out.png"))
        .expect("out");
    block((110, 10, 150, 45), 255, [240, 180, 40])
        .save(dir.join("ne.png"))
        .expect("ne");
    // North last: its button is on top where it meets the centre's.
    std::fs::write(
        dir.join("compass.toml"),
        "layout = \"hub\"\nways = [\"out\", \"ne\", \"n\"]\n",
    )
    .expect("its file");
}

/// What a test's compass sent.
type Sent = Arc<Mutex<Vec<String>>>;

/// The compass drawn as the set in `dir` for a room with `exits`, at 160 by
/// 120, and what its clicks sent.
fn drawn(dir: &Path, exits: &[&str]) -> (Harness<'static, ()>, Sent) {
    let mut state = crate::fixture::snapshot().state;
    state.room.exits = Some(exits.iter().map(|exit| (*exit).to_owned()).collect());
    let folder = dir.display().to_string();
    let sent: Sent = Arc::new(Mutex::new(Vec::new()));
    let heard = Arc::clone(&sent);
    let mut harness = Harness::builder()
        .with_size((160.0, 120.0))
        .build_ui(move |ui| {
            if let Some(super::Drawn { went: Some(went) }) =
                compass(ui, Some(&state), &folder, true)
            {
                heard
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(went);
            }
        });
    // Its pictures are read off the window's thread.
    for _ in 0..100 {
        harness.run();
        if harness.query_by_label("north").is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    (harness, sent)
}

/// A click at `at`, pressed and let go.
fn click_at(harness: &mut Harness<'_, ()>, at: egui::Pos2) {
    harness.hover_at(at);
    harness.run();
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run();
    }
}

/// A set's compass lights the ways the room has, each a button a screen
/// reader hears; a click on a lit way goes that way, and on one the room
/// has not, nowhere. Where a point's glow lies over the centre, the centre
/// is the most solid there, and a click there goes `out`; where no layer
/// is solid, a click goes nowhere.
#[test]
fn a_sets_compass_lights_the_ways_out_and_a_click_goes_the_way_it_is_on() {
    let dir = folder("set");
    a_set(&dir);
    let (mut harness, sent) = drawn(&dir, &["n", "out"]);
    for way in ["north", "northeast", "out"] {
        assert!(harness.query_by_label(way).is_some(), "{way}'s button");
    }
    crate::fixture::picture(&mut harness, "compass_set");

    harness.get_by_label("north").click();
    harness.run();
    harness.get_by_label("northeast").click();
    harness.run();
    // The middle: the north point's glow over it, the centre solid.
    click_at(&mut harness, egui::pos2(80.0, 62.0));
    // The rose alone, no layer there.
    click_at(&mut harness, egui::pos2(20.0, 100.0));
    assert_eq!(
        *sent.lock().unwrap_or_else(PoisonError::into_inner),
        ["north", "out"],
        "north, not the unlit northeast, out under the glow, and nothing on the bare rose"
    );
    drop(harness);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A column set made here: the four points meet at a bare centre that is
/// no way's, and `out` is the disc in the column at the right, between
/// `up` and `down`.
fn a_column_set(dir: &Path) {
    let gold = [240, 180, 40];
    block((0, 0, 160, 120), 255, [60, 60, 66])
        .save(dir.join("rose.png"))
        .expect("the rose");
    for (way, area) in [
        ("n", (55, 0, 65, 55)),
        ("s", (55, 65, 65, 120)),
        ("w", (0, 55, 55, 65)),
        ("e", (65, 55, 120, 65)),
        ("up", (135, 5, 155, 35)),
        ("out", (135, 45, 155, 75)),
        ("down", (135, 85, 155, 115)),
    ] {
        block(area, 255, gold)
            .save(dir.join(format!("{way}.png")))
            .expect("a way");
    }
    std::fs::write(
        dir.join("compass.toml"),
        "layout = \"column\"
ways = [\"n\", \"e\", \"s\", \"w\", \"up\", \"out\", \"down\"]
",
    )
    .expect("its file");
}

/// A column set is drawn and answered as a hub is: a click on each way goes
/// that way, `out` in the column among them, and one on the bare centre
/// where the points meet goes nowhere.
#[test]
fn a_column_sets_ways_go_where_its_art_puts_them() {
    let dir = folder("column");
    a_column_set(&dir);
    let (mut harness, sent) = drawn(&dir, &["n", "e", "s", "w", "up", "out", "down"]);
    let ways = ["north", "east", "south", "west", "up", "out", "down"];
    for way in ways {
        harness.get_by_label(way).click();
        harness.run();
    }
    click_at(&mut harness, egui::pos2(60.0, 60.0));
    assert_eq!(
        *sent.lock().unwrap_or_else(PoisonError::into_inner),
        ways,
        "each way, and nothing for the centre"
    );
    drop(harness);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A set that cannot be read is no compass of its own: the words compass
/// is drawn instead.
#[test]
fn a_set_that_cannot_be_read_leaves_the_compass_in_words() {
    let dir = folder("missing");
    let missing = dir.join("not_here").display().to_string();
    let drew = Arc::new(Mutex::new(None));
    let seen = Arc::clone(&drew);
    let mut harness = Harness::new_ui(move |ui| {
        let drawn = compass(ui, None, &missing, true).is_some();
        *seen.lock().unwrap_or_else(PoisonError::into_inner) = Some(drawn);
    });
    for _ in 0..5 {
        harness.run();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(
        *drew.lock().unwrap_or_else(PoisonError::into_inner),
        Some(false),
        "words, by the caller"
    );
    drop(harness);
    let _ = std::fs::remove_dir_all(&dir);
}
