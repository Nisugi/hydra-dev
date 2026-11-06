//! A widget's own page, which its right-click opens: a bar's look and a
//! Room widget's parts, each kept with the layout by the widget's id.

use super::*;
use crate::layout::Holds;
use crate::widget::Widget;

/// The first Health bar in the play window, and its page's id.
fn health_page(harness: &Harness<'_, Scene>) -> (u32, String) {
    let health = layout(harness)
        .holders
        .iter()
        .find_map(|holder| match &holder.holds {
            Holds::Custom(custom) => custom
                .cells
                .iter()
                .flat_map(|cell| cell.tabs.iter())
                .find(|placed| placed.widget == Widget::Health)
                .map(|placed| placed.id),
            Holds::One(_) => None,
        })
        .unwrap_or_default();
    (health, format!("widget:{health}"))
}

/// The page of the custom window the Health widget is in: Vitals.
fn vitals_window_page(harness: &Harness<'_, Scene>) -> String {
    let (health, _) = health_page(harness);
    let holder = layout(harness)
        .holders
        .iter()
        .find(|holder| holder.holds.placed().any(|one| one.id == health))
        .map(|holder| holder.id)
        .unwrap_or_default();
    crate::play::options::window_page_id(holder)
}

/// A bar's page takes a ring's thickness, no thinner than a ring may be,
/// and its three images by their paths: each kept with the layout, and put
/// back to the kind's own.
#[test]
fn a_bars_page_takes_a_ring_and_its_images() {
    let mut harness = harness();
    harness.run();
    let (health, page) = health_page(&harness);
    let glass = "C:/overlays/glass.png";
    let play = &mut harness.state_mut().play;
    play.widget_change(&page, "ring", Some("60"))
        .expect("changed");
    assert!(
        play.widget_change(&page, "ring", Some("3")).is_err(),
        "thinner than a ring may be"
    );
    for key in ["fill_image", "background", "overlay"] {
        play.widget_change(&page, key, Some(glass))
            .expect("changed");
    }
    let look = layout(&harness).looks.get(&health).cloned().expect("kept");
    assert_eq!(look.ring, 60);
    assert_eq!(
        [look.fill_image, look.background, look.overlay]
            .map(|image| image.as_deref() == Some(glass)),
        [true; 3]
    );
    let play = &mut harness.state_mut().play;
    for key in [
        "ring",
        "fill_image",
        "background",
        "overlay",
        "font",
        "text_size",
    ] {
        play.widget_change(&page, key, None).expect("put back");
    }
    assert!(
        !layout(&harness).looks.contains_key(&health),
        "all its own again"
    );
}

/// A bar's words take a colour and an outline of the player's own from its
/// page, kept with the layout; a width wider than an outline may be is
/// refused; put back, nothing is kept.
#[test]
fn a_bars_words_take_their_colours() {
    let mut harness = harness();
    harness.run();
    let (health, page) = health_page(&harness);
    let play = &mut harness.state_mut().play;
    play.widget_change(&page, "text_color", Some("#f0e040"))
        .expect("changed");
    play.widget_change(&page, "outline_color", Some("#200040"))
        .expect("changed");
    play.widget_change(&page, "outline", Some("3"))
        .expect("changed");
    assert!(
        play.widget_change(&page, "outline", Some("9")).is_err(),
        "wider than an outline may be"
    );
    assert!(
        play.widget_change(&page, "text_color", Some("gold"))
            .is_err()
    );
    let look = layout(&harness).looks.get(&health).cloned().expect("kept");
    assert_eq!(
        (look.text_color, look.outline_color, look.outline),
        (Some([0xf0, 0xe0, 0x40]), Some([0x20, 0, 0x40]), 3)
    );
    harness.run();
    let play = &mut harness.state_mut().play;
    for key in ["text_color", "outline_color", "outline"] {
        play.widget_change(&page, key, None).expect("put back");
    }
    assert!(
        !layout(&harness).looks.contains_key(&health),
        "all its own again"
    );
}

/// A vital's bar's own rows, in order, before its window's.
const BAR_ROWS: [&str; 25] = [
    "",
    "label",
    "numbers",
    "percent",
    "",
    "fills",
    "ring",
    "text",
    "fill_image",
    "background",
    "track",
    "overlay",
    "",
    "color",
    "thresholds",
    "text_color",
    "outline_color",
    "outline",
    "",
    "widget_text_color",
    "widget_background",
    "widget_border",
    "",
    "font",
    "text_size",
];

/// The *Colours* fold every widget's page has, and its rows.
const COLOUR_ROWS: [&str; 4] = [
    "# Colours",
    "widget_text_color",
    "widget_background",
    "widget_border",
];

/// The rows every widget's page ends with: its window's own, under the
/// *Window* fold, which has no key.
const WINDOW_ROWS: [&str; 5] = [
    "titled",
    "window_title_color",
    "window_title_size",
    "window_background",
    "window_layer",
];

/// A bar widget's own page, which its right-click opens, says how it draws;
/// each change is kept with the layout by the widget's id, and drawn at
/// once; back at the kind's own, nothing is kept; the widget's look goes
/// with it when it is removed.
#[test]
fn a_bar_is_drawn_as_its_page_says() {
    use crate::bar::{Fills, Place};
    use hydra_ui::settings::Value;
    let mut harness = harness();
    harness.run();
    let (health, page) = health_page(&harness);
    let pages = harness
        .state()
        .play
        .widget_pages(&crate::play::Pictures::default());
    let own = pages
        .iter()
        .find(|found| found.id == page)
        .expect("its page");
    assert_eq!(own.title, "Health (Vitals)");
    let keys: Vec<&str> = own.rows.iter().map(|row| row.key.as_str()).collect();
    assert_eq!(
        keys, BAR_ROWS,
        "its window's rows are its custom window's own"
    );
    assert!(own.rows.iter().all(|row| !row.here), "the kind's own");

    let across = harness.get_by_label_contains("HP ").rect().height();
    let play = &mut harness.state_mut().play;
    play.widget_change(&page, "text", Some("below"))
        .expect("changed");
    harness.run();
    let below = harness.get_by_label_contains("HP ").rect().height();
    assert!(
        below > across + 4.0,
        "drawn at once: {below} against {across}"
    );

    let play = &mut harness.state_mut().play;
    play.widget_change(&page, "fills", Some("up"))
        .expect("changed");
    play.widget_change(&page, "color", Some("#102030"))
        .expect("changed");
    play.widget_change(&page, "numbers", Some("off"))
        .expect("changed");
    assert!(
        play.widget_change(&page, "fills", Some("sideways"))
            .is_err()
    );
    assert!(play.widget_change(&page, "volume", Some("on")).is_err());
    let look = layout(&harness).looks.get(&health).cloned().expect("kept");
    assert_eq!((look.fills, look.place), (Fills::Up, Place::Below));
    assert_eq!(look.color, Some([0x10, 0x20, 0x30]));
    assert!(!look.says.numbers);
    let pages = harness
        .state()
        .play
        .widget_pages(&crate::play::Pictures::default());
    let own = pages
        .iter()
        .find(|found| found.id == page)
        .expect("its page");
    let color = own
        .rows
        .iter()
        .find(|row| row.key == "color")
        .expect("a colour row");
    assert_eq!(
        (&color.value, color.here),
        (&Value::Text("#102030".to_owned()), true)
    );

    let play = &mut harness.state_mut().play;
    for key in ["fills", "text", "color", "numbers"] {
        play.widget_change(&page, key, None).expect("put back");
    }
    assert!(
        !layout(&harness).looks.contains_key(&health),
        "all its own again"
    );

    harness
        .state_mut()
        .play
        .widget_change(&page, "fills", Some("down"))
        .expect("changed");
    harness.get_by_label_contains("HP ").click_secondary();
    harness.run();
    harness.get_by_label("Remove").click();
    harness.run();
    assert!(
        !layout(&harness).looks.contains_key(&health),
        "its look goes with it"
    );
}

/// A change on a bar's own page is saved with the layout at once, and a
/// window opened again draws the bar so.
#[test]
fn a_bars_page_is_saved_with_the_layout() {
    let dir = std::env::temp_dir().join(format!("hydra-bar-page-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut play = Play::new(0, "Ashryn", Some("Prime".to_owned()), Some(dir.clone()));
    let mut harness = Harness::builder()
        .with_size((1000.0, 700.0))
        .build_ui_state(
            |ui, scene: &mut Scene| scene.draw(ui),
            Scene {
                play: std::mem::replace(&mut play, Play::new(0, "Ashryn", None, None)),
                ..Scene::new()
            },
        );
    harness.run();
    let page = harness
        .state()
        .play
        .widget_pages(&crate::play::Pictures::default())
        .into_iter()
        .find(|page| page.title.starts_with("Health"))
        .map(|page| page.id)
        .expect("a health bar's page");
    harness
        .state_mut()
        .play
        .widget_change(&page, "fills", Some("up"))
        .expect("changed");
    let reopened = Play::new(0, "Ashryn", Some("Prime".to_owned()), Some(dir.clone()));
    let fills = reopened
        .widget_pages(&crate::play::Pictures::default())
        .into_iter()
        .find(|found| found.id == page)
        .and_then(|found| found.rows.into_iter().find(|row| row.key == "fills"))
        .map(|row| row.value);
    assert_eq!(
        fills,
        Some(hydra_ui::settings::Value::Text("up".to_owned()))
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A play window laid out as a player's first is, with the Room widget,
/// and that widget's page.
fn with_the_room_widget<'a>() -> (Harness<'a, Scene>, u32, String) {
    let mut harness = Harness::builder()
        .with_size((1000.0, 700.0))
        .build_ui_state(
            |ui, scene: &mut Scene| scene.draw(ui),
            Scene {
                play: Play::new(0, "Ashryn", None, None),
                ..Scene::new()
            },
        );
    harness.run();
    let room = layout(&harness)
        .holders
        .iter()
        .find_map(|holder| match &holder.holds {
            Holds::One(placed) if placed.widget == Widget::Room => Some(placed.id),
            Holds::One(_) | Holds::Custom(_) => None,
        })
        .unwrap_or_default();
    (harness, room, format!("widget:{room}"))
}

/// The Room widget's right-click opens its own page, to pick which streams
/// show in the Room window: each part, all on, and the creatures not apart.
#[test]
fn the_rooms_right_click_opens_its_page() {
    use hydra_ui::settings::Value;
    let (mut harness, _, page) = with_the_room_widget();
    harness
        .get_by_label("Obvious exits: north, out")
        .click_secondary();
    harness.run();
    harness.get_by_label("Settings...").click();
    harness.run();
    assert!(
        harness
            .state()
            .asked
            .contains(&Asked::Settings(Some(page.clone()))),
        "the settings menu asked for, at its own page"
    );
    let pages = harness
        .state()
        .play
        .widget_pages(&crate::play::Pictures::default());
    let own = pages
        .iter()
        .find(|found| found.id == page)
        .expect("its page");
    assert_eq!(own.title, "Room");
    let rows: Vec<(&str, &Value)> = own
        .rows
        .iter()
        .map(|row| (row.key.as_str(), &row.value))
        .collect();
    assert_eq!(
        rows,
        [
            ("title", &Value::On(true)),
            ("description", &Value::On(true)),
            ("objects", &Value::On(true)),
            ("creatures", &Value::On(true)),
            ("players", &Value::On(true)),
            ("exits", &Value::On(true)),
            ("apart", &Value::On(false)),
            ("", &Value::Unset),
            ("widget_text_color", &Value::Text(String::new())),
            ("widget_background", &Value::Text(String::new())),
            ("widget_border", &Value::Text(String::new())),
            ("", &Value::Unset),
            ("font", &Value::Unset),
            ("text_size", &Value::Unset),
            ("", &Value::Unset),
            ("titled", &Value::On(true)),
            ("window_title_color", &Value::Text(String::new())),
            ("window_title_size", &Value::Unset),
            ("window_background", &Value::Text("100".to_owned())),
            ("window_layer", &Value::Text("0".to_owned())),
        ]
    );
    assert!(own.rows.iter().all(|row| !row.here), "as it comes");
}

/// A change on the Room widget's page is kept by the widget's id and drawn
/// at once; every part back as it was keeps nothing; its parts go with it
/// when it is removed.
#[test]
fn the_room_shows_the_parts_its_page_picks() {
    let (mut harness, room, page) = with_the_room_widget();
    assert!(harness.query_by_label_contains("Also here:").is_some());
    assert!(harness.query_by_label_contains("Creatures:").is_none());
    let play = &mut harness.state_mut().play;
    play.widget_change(&page, "players", Some("off"))
        .expect("changed");
    play.widget_change(&page, "apart", Some("on"))
        .expect("changed");
    assert!(play.widget_change(&page, "apart", Some("maybe")).is_err());
    assert!(play.widget_change(&page, "weather", Some("on")).is_err());
    harness.run();
    assert!(
        harness.query_by_label_contains("Also here:").is_none(),
        "drawn at once"
    );
    assert!(
        harness.query_by_label_contains("Creatures:").is_some(),
        "apart"
    );
    let kept = layout(&harness).rooms.get(&room).copied().expect("kept");
    assert!(!kept.players && kept.apart && kept.exits);
    let pages = harness
        .state()
        .play
        .widget_pages(&crate::play::Pictures::default());
    let here: Vec<&str> = pages
        .iter()
        .find(|found| found.id == page)
        .expect("its page")
        .rows
        .iter()
        .filter(|row| row.here)
        .map(|row| row.key.as_str())
        .collect();
    assert_eq!(here, ["players", "apart"]);

    let play = &mut harness.state_mut().play;
    play.widget_change(&page, "players", Some("on"))
        .expect("put back");
    play.widget_change(&page, "apart", None).expect("put back");
    assert!(
        !layout(&harness).rooms.contains_key(&room),
        "as it comes again"
    );
    harness
        .state_mut()
        .play
        .widget_change(&page, "description", Some("off"))
        .expect("changed");
    harness.run();
    assert!(layout(&harness).rooms.contains_key(&room), "kept");
    harness
        .get_by_label("Obvious exits: north, out")
        .click_secondary();
    harness.run();
    harness.get_by_label("Remove").click();
    harness.run();
    assert!(
        !layout(&harness).rooms.contains_key(&room),
        "its parts go with it"
    );
}

/// The id of the first `widget` in the window's layout.
fn placed(harness: &Harness<'_, Scene>, widget: &Widget) -> u32 {
    layout(harness)
        .holders
        .iter()
        .find_map(|holder| match &holder.holds {
            Holds::One(one) if one.widget == *widget => Some(one.id),
            Holds::One(_) => None,
            Holds::Custom(custom) => custom
                .cells
                .iter()
                .flat_map(|cell| cell.tabs.iter())
                .find(|one| one.widget == *widget)
                .map(|one| one.id),
        })
        .unwrap_or_default()
}

/// The keys of page `page`, in order.
fn keys(harness: &Harness<'_, Scene>, page: &str) -> Vec<String> {
    harness
        .state()
        .play
        .widget_pages(&crate::play::Pictures::default())
        .into_iter()
        .find(|found| found.id == page)
        .map(|found| {
            found
                .rows
                .into_iter()
                .filter(|row| !row.key.is_empty())
                .map(|row| row.key)
                .collect()
        })
        .unwrap_or_default()
}

/// The rows of the page `page`, each by its key, a heading's or a fold's
/// by its label after `# `.
fn named(harness: &Harness<'_, Scene>, page: &str) -> Vec<String> {
    harness
        .state()
        .play
        .widget_pages(&crate::play::Pictures::default())
        .into_iter()
        .find(|found| found.id == page)
        .map(|found| {
            found
                .rows
                .into_iter()
                .map(|row| {
                    if row.key.is_empty() {
                        format!("# {}", row.label)
                    } else {
                        row.key
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// An effects window's page: its bars, its text, its window folded, then
/// every effects window's -- how they all draw, the tracked effects, and
/// the circles' colours folded. A change to every effects window's is the
/// character's, and a window follows it until its own page says.
#[test]
fn an_effects_windows_page_follows_every_one() {
    let mut harness = harness();
    harness.run();
    let placed = harness
        .state_mut()
        .play
        .layout
        .as_mut()
        .expect("laid out")
        .add_widget(
            Widget::Effects(crate::widget::status::Category::Buffs),
            None,
        );
    let page = crate::play::options::page_id(placed);
    let named = named(&harness, &page);
    let expected: Vec<String> = [
        "# Bars",
        "spell_numbers",
        "bar_height",
        "bar_gap",
        "word_outline",
    ]
    .into_iter()
    .chain(COLOUR_ROWS)
    .chain(["# Text", "font", "text_size", "# Window"])
    .chain(WINDOW_ROWS)
    .chain([
        "# Every effects window",
        "every_spell_numbers",
        "every_bar_height",
        "every_bar_gap",
        "every_word_outline",
        "every_effects_font",
        "every_effects_text_size",
        "tracked",
        "# Spell circle colours",
        "circles",
    ])
    .map(str::to_owned)
    .collect();
    assert_eq!(named, expected);

    let mut change = |key: &str, to: Option<&str>| {
        harness
            .state_mut()
            .play
            .widget_change(&page, key, to)
            .expect("changed");
    };
    change("every_bar_height", Some("12"));
    change("every_effects_text_size", Some("9"));
    let every = layout(&harness).every_effects.clone();
    assert_eq!(every.rows.height, 12);
    assert_eq!(every.face.size, Some(9.0));
    assert!(
        !layout(&harness).effects.contains_key(&placed),
        "not the window's"
    );
    let row = |harness: &Harness<'_, Scene>, key: &str| {
        harness
            .state()
            .play
            .widget_pages(&crate::play::Pictures::default())
            .into_iter()
            .find(|found| found.id == page)
            .and_then(|found| found.rows.into_iter().find(|row| row.key == key))
            .expect("its row")
    };
    let height = row(&harness, "bar_height");
    assert_eq!(
        height.value,
        hydra_ui::settings::Value::Text("12".to_owned())
    );
    assert_eq!(
        height.from.as_deref(),
        Some(crate::widget::effects::FROM_EVERY)
    );
    let size = row(&harness, "text_size");
    assert_eq!(size.value, hydra_ui::settings::Value::Text("9".to_owned()));
    assert!(!size.here);
    harness
        .state_mut()
        .play
        .widget_change(&page, "bar_height", Some("20"))
        .expect("its own");
    let height = row(&harness, "bar_height");
    assert_eq!(
        height.value,
        hydra_ui::settings::Value::Text("20".to_owned())
    );
    assert!(height.here);
    assert_eq!(
        layout(&harness).every_effects.rows.height,
        12,
        "every one's kept"
    );
}

/// A custom window has a page of its own, which its right-click menu opens:
/// its name and how its window is drawn, said of the window itself; its
/// widgets' pages have none of those. A name changed there is the window's.
#[test]
fn a_custom_window_has_a_page_of_its_own() {
    let mut harness = harness();
    harness.run();
    let page = vitals_window_page(&harness);
    harness.get_by_label("Vitals").click_secondary();
    harness.run();
    harness.get_by_label("Window settings...").click();
    harness.run();
    assert!(
        harness
            .state()
            .asked
            .contains(&Asked::Settings(Some(page.clone()))),
        "the settings menu asked for, at the window's own page"
    );
    let pages = harness
        .state()
        .play
        .widget_pages(&crate::play::Pictures::default());
    let own = pages
        .iter()
        .find(|found| found.id == page)
        .expect("its page");
    assert_eq!(own.title, "Vitals");
    let rows: Vec<(&str, &str)> = own
        .rows
        .iter()
        .map(|row| (row.key.as_str(), row.label.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            ("window_name", "Name"),
            ("titled", "Show its title"),
            ("window_title_color", "Title colour"),
            ("window_title_size", "Title size"),
            ("window_background", "Background"),
            ("window_layer", "Layer"),
        ]
    );
    let (_, health) = health_page(&harness);
    let health_keys = keys(&harness, &health);
    assert!(
        health_keys
            .iter()
            .all(|key| !WINDOW_ROWS.contains(&key.as_str())),
        "{health_keys:?}"
    );
    harness
        .state_mut()
        .play
        .widget_change(&page, "window_name", Some("Life"))
        .expect("renamed");
    assert!(layout(&harness).titled("Life").is_some());
    assert!(
        harness
            .state_mut()
            .play
            .widget_change(&page, "window_name", Some("  "))
            .is_err(),
        "a window needs a name"
    );
}

/// The story's own page, which its right-click opens, says how it draws its
/// lines -- its timestamp's granularity among them, `XX:XX`, `XX:XX:XX`,
/// `XX:XX:XX AM/PM`, 12 or 24 hour: a change is
/// drawn at once, a value it does not take is refused, and all back as it
/// was keeps nothing. A stream's page is the same less the story's own two.
/// `own` keys, then the font, tab and title rows every stream page ends with.
fn with_tab_keys(own: &[&str]) -> Vec<String> {
    own.iter()
        .copied()
        .chain([
            "widget_text_color",
            "widget_background",
            "widget_border",
            "font",
            "text_size",
            "tab_title",
            "tab_width",
            "tab_quiet",
            "tab_mark",
            "tab_words",
            "tab_unread",
            "tab_showing",
            "tab_bar",
            "tab_look",
            "tab_height",
        ])
        .chain(WINDOW_ROWS)
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_story_draws_its_lines_as_its_page_says() {
    let mut harness = harness();
    harness.run();
    let page = format!("widget:{}", placed(&harness, &Widget::Story));
    harness
        .get_by_label("You swing a steel broadsword at a kobold!")
        .click_secondary();
    harness.run();
    harness.get_by_label("Settings...").click();
    harness.run();
    assert!(
        harness
            .state()
            .asked
            .contains(&Asked::Settings(Some(page.clone()))),
        "the settings menu asked for, at its own page"
    );
    assert_eq!(
        keys(&harness, &page),
        with_tab_keys(&["stamps", "seconds", "hours", "wrap", "prompts", "echo"])
    );

    let play = &mut harness.state_mut().play;
    play.widget_change(&page, "stamps", Some("start"))
        .expect("changed");
    play.widget_change(&page, "hours", Some("24"))
        .expect("changed");
    play.widget_change(&page, "echo", Some("off"))
        .expect("changed");
    assert!(play.widget_change(&page, "stamps", Some("middle")).is_err());
    assert!(play.widget_change(&page, "hours", Some("13")).is_err());
    harness.run();
    assert!(
        harness
            .query_by_label_contains("] You swing a steel broadsword at a kobold!")
            .is_some(),
        "its time before it"
    );
    assert!(
        harness.query_by_label_contains("M] You swing").is_none(),
        "on a 24-hour clock"
    );
    assert!(harness.query_by_label(">look").is_none(), "nothing typed");

    let play = &mut harness.state_mut().play;
    for key in ["stamps", "hours", "echo"] {
        play.widget_change(&page, key, None).expect("put back");
    }
    assert!(layout(&harness).lines.is_empty(), "as it always was");

    let Some(laid) = &mut harness.state_mut().play.layout else {
        panic!("laid out");
    };
    let thoughts = laid.add_widget(Widget::Stream("thoughts".to_owned()), None);
    let stream = format!("widget:{thoughts}");
    harness.run();
    assert_eq!(
        keys(&harness, &stream),
        with_tab_keys(&["stamps", "seconds", "hours", "wrap"])
    );
    let play = &mut harness.state_mut().play;
    assert!(
        play.widget_change(&stream, "prompts", Some("off")).is_err(),
        "a stream has no prompts"
    );
    play.widget_change(&stream, "wrap", Some("off"))
        .expect("changed");
    assert!(layout(&harness).lines.contains_key(&thoughts), "kept");
    let window = layout(&harness)
        .holders
        .iter()
        .find(|holder| matches!(&holder.holds, Holds::One(one) if one.id == thoughts))
        .map(|holder| holder.id)
        .unwrap_or_default();
    if let Some(layout) = &mut harness.state_mut().play.layout {
        layout.remove_widget(window, thoughts);
    }
    assert!(layout(&harness).lines.is_empty(), "gone with it");
}

/// A play window with a Stunned indicator added; its widget's id, and its
/// page's.
fn with_stunned<'a>() -> (Harness<'a, Scene>, u32, String) {
    let mut harness = harness();
    let stunned = harness
        .state_mut()
        .play
        .layout
        .as_mut()
        .map(|layout| layout.add_widget(Widget::Indicator(crate::widget::Indicator::Stunned), None))
        .unwrap_or_default();
    harness.run();
    (harness, stunned, format!("widget:{stunned}"))
}

/// An indicator's page in groups: how it is drawn and its size; *When
/// off*; its pill's text; its window, folded; and last *Every indicator*,
/// the character's. Drawn as an icon of its own it offers the icon, and
/// once it has one, the icon's look, folded.
#[test]
fn an_indicators_page_is_in_groups() {
    let (mut harness, _, page) = with_stunned();
    let tail = [
        "# When off",
        "indicator_hide",
        "indicator_faded",
        "indicator_grey",
    ]
    .into_iter()
    .chain(COLOUR_ROWS)
    .chain(["# Pill text", "font", "text_size", "# Window"])
    .chain(WINDOW_ROWS)
    .chain([
        "# Every indicator",
        "indicator_style",
        "every_indicator_size",
        "every_indicator_hide",
        "every_indicator_faded",
        "every_indicator_grey",
    ]);
    let expect = |head: &[&str]| -> Vec<String> {
        head.iter()
            .copied()
            .chain(tail.clone())
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(
        named(&harness, &page),
        expect(&["indicator_drawn", "indicator_size"]),
        "a pill, with no style worn"
    );
    let play = &mut harness.state_mut().play;
    play.widget_change(&page, "indicator_drawn", Some("icon"))
        .expect("an icon of its own");
    assert_eq!(
        named(&harness, &page),
        expect(&["indicator_drawn", "indicator_icon", "indicator_size"]),
        "its icon to pick"
    );
    let icon = hydra_ui::hotbar::Icon::of(hydra_ui::hotbar::Art::Image("stun.png".to_owned()));
    let json = serde_json::to_string(&icon).unwrap();
    let play = &mut harness.state_mut().play;
    play.widget_change(&page, "indicator_icon", Some(&json))
        .expect("an icon");
    assert_eq!(
        named(&harness, &page),
        expect(&[
            "indicator_drawn",
            "indicator_icon",
            "indicator_size",
            "# Icon look",
            "indicator_icon_look",
        ]),
        "and its look, folded"
    );
}

/// What an indicator's page sets is kept with the layout by the widget's
/// id, read back as the layout is, and put back takes it away; one it
/// leaves unset follows every indicator's, and its row says so.
#[test]
fn an_indicators_look_is_kept_and_follows_every_indicator() {
    let (mut harness, stunned, page) = with_stunned();
    let icon = hydra_ui::hotbar::Icon::of(hydra_ui::hotbar::Art::Image("stun.png".to_owned()));
    let json = serde_json::to_string(&icon).unwrap();
    let play = &mut harness.state_mut().play;
    play.widget_change(&page, "indicator_drawn", Some("icon"))
        .expect("an icon of its own");
    play.widget_change(&page, "indicator_icon", Some(&json))
        .expect("an icon");
    play.widget_change(&page, "indicator_hide", Some("on"))
        .expect("hidden while off");
    let kept = layout(&harness).indicators.get(&stunned).cloned();
    assert_eq!(
        kept,
        Some(crate::widget::IndicatorLook {
            drawn: Some(crate::widget::status::Drawn::Icon),
            icon: Some(icon),
            hide_off: Some(true),
            ..crate::widget::IndicatorLook::default()
        })
    );
    let written = serde_json::to_string(layout(&harness)).unwrap();
    let read: crate::layout::Layout = serde_json::from_str(&written).unwrap();
    assert_eq!(
        read.indicators.get(&stunned),
        kept.as_ref(),
        "kept with the layout"
    );

    // Every indicator's fade, which this one leaves unset, and says so.
    let play = &mut harness.state_mut().play;
    play.widget_change(&page, "every_indicator_faded", Some("70"))
        .expect("every indicator's");
    assert_eq!(layout(&harness).every_indicator.faded, 70);
    let faded = harness
        .state()
        .play
        .widget_pages(&crate::play::Pictures::default())
        .into_iter()
        .find(|found| found.id == page)
        .and_then(|found| {
            found
                .rows
                .into_iter()
                .find(|row| row.key == "indicator_faded")
        })
        .expect("its row");
    assert_eq!(
        faded.value,
        hydra_ui::settings::Value::Text("70".to_owned())
    );
    assert!(!faded.here);
    assert_eq!(faded.from.as_deref(), Some("as every indicator"));

    let play = &mut harness.state_mut().play;
    for key in [
        "indicator_drawn",
        "indicator_icon",
        "indicator_hide",
        "every_indicator_faded",
    ] {
        play.widget_change(&page, key, None).expect("put back");
    }
    assert!(
        !layout(&harness).indicators.contains_key(&stunned),
        "nothing kept"
    );
    assert!(layout(&harness).every_indicator.is_plain());
}

/// A custom indicator's page offers its name and its rule, then how it is
/// drawn, its window's rows and every indicator's; what is set on it is
/// kept with the layout by the widget's id, names its page and its window,
/// and goes with the widget.
#[test]
fn a_custom_indicators_page_takes_its_rule() {
    use crate::widget::custom_indicator::{self as custom, CustomIndicator};
    let mut harness = harness();
    let placed = harness
        .state_mut()
        .play
        .layout
        .as_mut()
        .map(|layout| layout.add_widget(Widget::CustomIndicator, None))
        .unwrap_or_default();
    harness.run();
    let page = format!("widget:{placed}");
    let page_of = |harness: &Harness<'_, Scene>| {
        harness
            .state()
            .play
            .widget_pages(&crate::play::Pictures::default())
            .into_iter()
            .find(|found| found.id == page)
    };
    let keys = named(&harness, &page);
    let own = [
        custom::NAME,
        custom::BY,
        custom::WHEN,
        "# How it is drawn",
        "indicator_drawn",
        "indicator_size",
        "# When off",
        "indicator_hide",
        "indicator_faded",
        "indicator_grey",
    ]
    .into_iter()
    .chain(COLOUR_ROWS)
    .chain(["# Pill text", "font", "text_size", "# Window"]);
    // Every indicator's, but the style, which no custom indicator wears.
    let every = [
        "# Every indicator",
        "every_indicator_size",
        "every_indicator_hide",
        "every_indicator_faded",
        "every_indicator_grey",
    ];
    assert_eq!(
        keys,
        own.chain(WINDOW_ROWS).chain(every).collect::<Vec<_>>(),
        "its rule, how it is drawn, its window's, then every indicator's"
    );

    let play = &mut harness.state_mut().play;
    play.widget_change(&page, custom::NAME, Some("Low mana"))
        .expect("a name");
    play.widget_change(&page, custom::BY, Some("value"))
        .expect("by a game value");
    play.widget_change(&page, custom::VALUE, Some(r#"["prepared"]"#))
        .expect("a value");
    let kept = layout(&harness).customs.get(&placed).cloned();
    assert_eq!(
        kept,
        Some(CustomIndicator {
            name: "Low mana".to_owned(),
            by: custom::By::Value,
            value: vec!["prepared".to_owned()],
            ..CustomIndicator::default()
        })
    );
    assert_eq!(
        page_of(&harness).map(|found| found.title),
        Some("Low mana".to_owned()),
        "its page is called by its name"
    );
    let written = serde_json::to_string(layout(&harness)).unwrap();
    let read: crate::layout::Layout = serde_json::from_str(&written).unwrap();
    assert_eq!(
        read.customs.get(&placed),
        kept.as_ref(),
        "kept with the layout"
    );

    harness.run();
    assert!(
        harness.query_by_label("Low mana: no").is_some(),
        "drawn by its name, off: nothing is prepared"
    );

    let layout = harness.state_mut().play.layout.as_mut().unwrap();
    let holder = layout
        .holders
        .iter()
        .find(|holder| holder.holds.placed().any(|one| one.id == placed))
        .unwrap();
    assert_eq!(
        crate::play::draw::title(&holder.holds, &layout.follows, &layout.customs),
        "Low mana",
        "its window is called by its name"
    );
    let holder = holder.id;
    layout.remove_window(holder);
    assert!(!layout.customs.contains_key(&placed), "gone with it");
}

/// A Compass widget's page offers the compass sets after Words; the set
/// chosen is kept with the layout by the widget's id, a set that cannot be
/// read leaves the compass in words, and the choice goes with the widget.
#[test]
fn a_compass_page_takes_a_set() {
    use hydra_ui::settings::RowKind;
    let mut harness = harness();
    let placed = harness
        .state_mut()
        .play
        .layout
        .as_mut()
        .map(|layout| layout.add_widget(Widget::Compass, None))
        .unwrap_or_default();
    harness.run();
    let page = format!("widget:{placed}");
    let amber = std::env::temp_dir()
        .join("hydra-no-such-pool")
        .join("amber")
        .display()
        .to_string();
    let pictures = crate::play::Pictures {
        compasses: vec![amber.clone().into()],
        ..crate::play::Pictures::default()
    };
    let row = harness
        .state()
        .play
        .widget_pages(&pictures)
        .into_iter()
        .find(|found| found.id == page)
        .and_then(|found| found.rows.into_iter().next())
        .expect("its first row");
    assert_eq!(row.key, crate::compass_art::PICTURE);
    let RowKind::Choice(choices) = row.kind else {
        panic!("a choice");
    };
    assert_eq!(
        choices
            .iter()
            .map(|(_, called)| called.as_str())
            .collect::<Vec<_>>(),
        ["Words", "amber"]
    );

    harness
        .state_mut()
        .play
        .widget_change(&page, crate::compass_art::PICTURE, Some(&amber))
        .expect("chosen");
    let kept = layout(&harness).compasses.get(&placed).cloned();
    assert_eq!(
        kept.as_ref().and_then(|look| look.picture.as_deref()),
        Some(amber.as_str())
    );
    let written = serde_json::to_string(layout(&harness)).unwrap();
    let read: crate::layout::Layout = serde_json::from_str(&written).unwrap();
    assert_eq!(
        read.compasses.get(&placed),
        kept.as_ref(),
        "kept with the layout"
    );
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "north")
            .is_some(),
        "no such set: the compass in words"
    );

    let layout = harness.state_mut().play.layout.as_mut().unwrap();
    let holder = layout
        .holders
        .iter()
        .find(|holder| holder.holds.placed().any(|one| one.id == placed))
        .map(|holder| holder.id)
        .unwrap();
    layout.remove_window(holder);
    assert!(!layout.compasses.contains_key(&placed), "gone with it");
}

/// The Injuries widget's page offers the dolls folder's pictures and keeps
/// the one chosen with the layout; None puts the body back.
#[test]
fn the_injury_dolls_page_takes_a_picture() {
    let mut harness = harness();
    let doll = harness
        .state_mut()
        .play
        .layout
        .as_mut()
        .map(|layout| layout.add_widget(Widget::Injuries, None))
        .unwrap_or_default();
    harness.run();
    let pictures = crate::play::Pictures {
        dolls: vec!["C:/dolls/ranger.png".into()],
        ..crate::play::Pictures::default()
    };
    let pages = harness.state().play.widget_pages(&pictures);
    let page = pages
        .iter()
        .find(|page| page.id == format!("widget:{doll}"))
        .expect("a page of its own");
    assert!(page.rows.iter().any(|row| row.key == "picture"));

    let play = &mut harness.state_mut().play;
    play.widget_change(&page.id, "picture", Some("C:/dolls/ranger.png"))
        .expect("changed");
    let kept = layout(&harness).dolls.get(&doll).cloned();
    assert_eq!(
        kept.and_then(|look| look.picture).as_deref(),
        Some("C:/dolls/ranger.png")
    );
    let play = &mut harness.state_mut().play;
    play.widget_change(&format!("widget:{doll}"), "picture", None)
        .expect("put back");
    assert!(!layout(&harness).dolls.contains_key(&doll));

    // Infinite, where this build has it; an unknown style refused.
    let play = &mut harness.state_mut().play;
    let page = format!("widget:{doll}");
    assert!(play.widget_change(&page, "style", Some("paper")).is_err());
    play.widget_change(&page, "style", Some("infinite"))
        .expect("changed");
    let kept = layout(&harness).dolls.get(&doll).map(|look| look.style);
    assert_eq!(kept, Some(crate::widget::doll::Style::Infinite));

    // Its race and figure, of those gs_studio installed; an unknown one
    // refused, and no humanoid.
    #[cfg(feature = "doll-infinite")]
    look_kept(&mut harness, &page, doll);
}

/// The Injuries page `page` keeps how the doll `doll` looks.
#[cfg(feature = "doll-infinite")]
fn look_kept(harness: &mut Harness<'_, Scene>, page: &str, doll: u32) {
    let play = &mut harness.state_mut().play;
    assert!(play.widget_change(page, "race", Some("paper")).is_err());
    assert!(play.widget_change(page, "figure", Some("paper")).is_err());
    assert!(
        play.widget_change(page, "figure", Some("humanoid"))
            .is_err()
    );
    assert!(
        play.widget_change(page, "skin", Some("lay_figure"))
            .is_err()
    );

    // Its backdrop, and the colour of a solid one; nonsense refused.
    let play = &mut harness.state_mut().play;
    assert!(play.widget_change(page, "backdrop", Some("paper")).is_err());
    assert!(play.widget_change(page, "colour", Some("red")).is_err());
    play.widget_change(page, "backdrop", Some("colour"))
        .expect("changed");
    play.widget_change(page, "colour", Some("#336699"))
        .expect("changed");
    let kept = layout(harness).dolls.get(&doll).cloned().expect("kept");
    assert_eq!(kept.backdrop, crate::widget::doll::Backdrop::Colour);
    assert_eq!(kept.colour.as_deref(), Some("#336699"));
    assert!(keys(harness, page).contains(&"colour".to_owned()));
    let play = &mut harness.state_mut().play;
    play.widget_change(page, "backdrop", Some("black"))
        .expect("changed");
    assert!(
        !keys(harness, page).contains(&"colour".to_owned()),
        "a colour row only for a solid colour"
    );

    // Its light: turned (wrapped), raised (to straight overhead at most) and
    // dimmed, as its sliders set them; nonsense refused.
    let play = &mut harness.state_mut().play;
    assert!(
        play.widget_change(page, "light_from", Some("left"))
            .is_err()
    );
    play.widget_change(page, "light_from", Some("270"))
        .expect("changed");
    play.widget_change(page, "light_height", Some("120"))
        .expect("changed");
    play.widget_change(page, "light_strength", Some("50%"))
        .expect("changed");
    let kept = layout(harness).dolls.get(&doll).cloned().expect("kept");
    assert_eq!(
        (kept.light_from, kept.light_height, kept.light_strength),
        (Some(-90), Some(90), Some(50))
    );
    assert!(keys(harness, page).contains(&"light_from".to_owned()));

    // Statuses shown whatever the character is under, a group's buttons
    // at a time; none that is not of the group; never kept, and all gone
    // as Settings closes.
    let play = &mut harness.state_mut().play;
    play.widget_change(page, "statuses_body", Some("frozen,poisoned"))
        .expect("changed");
    play.widget_change(page, "statuses_pose", Some("kneeling"))
        .expect("changed");
    assert!(
        play.widget_change(page, "statuses_body", Some("kneeling"))
            .is_err()
    );
    let kept = layout(harness).dolls.get(&doll).cloned().expect("kept");
    assert_eq!(kept.shown, ["frozen", "poisoned", "kneeling"]);
    assert!(keys(harness, page).contains(&"statuses_body".to_owned()));
    let play = &mut harness.state_mut().play;
    play.widget_change(page, "statuses_body", Some("poisoned"))
        .expect("changed");
    let kept = layout(harness).dolls.get(&doll).cloned().expect("kept");
    assert_eq!(kept.shown, ["kneeling", "poisoned"]);
    harness.state_mut().play.forget_shown();
    let kept = layout(harness).dolls.get(&doll).cloned().expect("kept");
    assert!(kept.shown.is_empty(), "gone as Settings closes");

    // The sky's time of day, as a clock reads it, wrapped round the day.
    let play = &mut harness.state_mut().play;
    play.widget_change(page, "hour", Some("14:15"))
        .expect("changed");
    let kept = layout(harness).dolls.get(&doll).cloned().expect("kept");
    assert_eq!(kept.hour, Some(14 * 60 + 15));
    let play = &mut harness.state_mut().play;
    play.widget_change(page, "hour", Some("25"))
        .expect("changed");
    let kept = layout(harness).dolls.get(&doll).cloned().expect("kept");
    assert_eq!(kept.hour, Some(60));

    // Its facing, as the slider sets it, wrapped.
    let play = &mut harness.state_mut().play;
    assert!(play.widget_change(page, "facing", Some("left")).is_err());
    play.widget_change(page, "facing", Some("270"))
        .expect("changed");
    let kept = layout(harness).dolls.get(&doll).cloned().expect("kept");
    assert_eq!(kept.facing, Some(-90));
}

/// Stance is a bar as a vital is: the same page, with the game's word where a
/// vital has current/max, and its label, word and percent in any
/// combination.
#[test]
fn stance_is_a_bar_with_its_word() {
    let mut harness = harness();
    harness.run();
    let stance = harness
        .state_mut()
        .play
        .layout
        .as_mut()
        .map(|layout| layout.add_widget(Widget::Stance, None))
        .expect("laid out");
    let character = &mut harness.state_mut().snapshot.state.character;
    character.stance = Some("offensive (80%)".to_owned());
    character.stance_percent = Some(80);
    harness.run();
    assert!(harness.query_by_label("Stance: offensive 80%").is_some());
    let page = format!("widget:{stance}");
    let pages = harness
        .state()
        .play
        .widget_pages(&crate::play::Pictures::default());
    let own = pages
        .iter()
        .find(|found| found.id == page)
        .expect("its page");
    let keys: Vec<&str> = own.rows.iter().map(|row| row.key.as_str()).collect();
    assert_eq!(&keys[..6], ["", "label", "words", "percent", "", "fills"]);

    let play = &mut harness.state_mut().play;
    play.widget_change(&page, "words", Some("off"))
        .expect("changed");
    harness.run();
    assert!(harness.query_by_label("Stance 80%").is_some(), "no word");
    let play = &mut harness.state_mut().play;
    play.widget_change(&page, "words", None).expect("changed");
    play.widget_change(&page, "label", Some("off"))
        .expect("changed");
    play.widget_change(&page, "percent", Some("off"))
        .expect("changed");
    harness.run();
    assert!(
        harness.query_by_label("offensive").is_some(),
        "the word alone"
    );
}

/// The injury doll's Text style, chosen from the dropdown on its page: a
/// line a part, drawn at once.
#[test]
fn the_injury_doll_as_text() {
    let mut harness = harness();
    let doll = harness
        .state_mut()
        .play
        .layout
        .as_mut()
        .map(|layout| layout.add_widget(Widget::Injuries, None))
        .unwrap_or_default();
    harness
        .state_mut()
        .snapshot
        .state
        .character
        .injuries
        .insert("head".to_owned(), hydra_model::Injury { wound: 2, scar: 0 });
    harness.run();
    assert!(harness.query_by_label("Head: wound").is_none(), "the Doll");
    let play = &mut harness.state_mut().play;
    play.widget_change(&format!("widget:{doll}"), "style", Some("text"))
        .expect("changed");
    harness.run();
    assert!(harness.query_by_label("Head: wound").is_some());
}

/// The tracked effects' table, edited on any effect list's page, is the
/// character's: every list shares it, and it is kept in its own file beside
/// the layout, which a layout laid out afresh does not touch.
#[test]
fn the_tracked_effects_table_is_the_characters() {
    let dir = std::env::temp_dir().join(format!("hydra-tracked-page-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut harness = Harness::builder()
        .with_size((1000.0, 700.0))
        .build_ui_state(
            |ui, scene: &mut Scene| scene.draw(ui),
            Scene {
                play: Play::new(0, "Ashryn", Some("Prime".to_owned()), Some(dir.clone())),
                ..Scene::new()
            },
        );
    harness.run();
    let play = &mut harness.state_mut().play;
    let layout = play.layout.as_mut().expect("a layout");
    layout.add_widget(Widget::Effects(crate::widget::Category::Buffs), None);
    layout.add_widget(Widget::Missing, None);
    let placed = |widget: &Widget| {
        layout
            .placed()
            .into_iter()
            .find(|one| &one.widget == widget)
            .map(|one| format!("widget:{}", one.id))
            .expect("placed")
    };
    let (buffs, missing) = (
        placed(&Widget::Effects(crate::widget::Category::Buffs)),
        placed(&Widget::Missing),
    );
    play.widget_change(
        &buffs,
        "tracked",
        Some(r#"[["Buffs","Rapid Fire","","","",""]]"#),
    )
    .expect("changed");
    assert!(
        play.widget_change(&buffs, "tracked", Some(r#"[["Hats","x","","","",""]]"#))
            .is_err()
    );
    let table = |play: &Play, page: &str| {
        play.widget_pages(&crate::play::Pictures::default())
            .into_iter()
            .find(|found| found.id == page)
            .and_then(|found| found.rows.into_iter().find(|row| row.key == "tracked"))
            .map(|row| row.value)
    };
    let rapid = Some(hydra_ui::settings::Value::Table(vec![
        ["Buffs", "Rapid Fire", "", "", "", "yes"]
            .map(str::to_owned)
            .to_vec(),
    ]));
    assert_eq!(
        table(play, &missing),
        rapid,
        "the Missing widget's page shows the same"
    );
    assert!(
        dir.join("prime_ashryn.tracked.json").exists(),
        "kept beside the layout"
    );
    let reopened = Play::new(0, "Ashryn", Some("Prime".to_owned()), Some(dir.clone()));
    assert_eq!(reopened.tracked.effects.len(), 1, "read back");
    let _ = std::fs::remove_dir_all(&dir);
}

/// How far below the Vitals window's top its first bar is drawn: its title
/// strip, when it has one, and the frame's margin.
fn vitals_inset(harness: &Harness<'_, Scene>) -> f32 {
    let window = harness.get_by_label("Vitals").rect();
    let bar = harness
        .query_all_by_label_contains("HP")
        .map(|node| node.rect())
        .filter(|rect| window.contains_rect(*rect))
        .map(|rect| rect.min.y)
        .fold(f32::INFINITY, f32::min);
    bar - window.min.y
}

/// A window's title is hidden from any of its widgets' pages, the row
/// saying so, and its widgets move up into the room; while the play window
/// is arranged every title shows again; put back, it is there for good.
#[test]
fn a_windows_title_hides_from_its_page_and_shows_while_arranging() {
    let mut harness = harness();
    harness.run();
    let titled = vitals_inset(&harness);
    let page = vitals_window_page(&harness);
    harness
        .state_mut()
        .play
        .widget_change(&page, "titled", Some("off"))
        .expect("changed");
    harness.run();
    let hidden = vitals_inset(&harness);
    assert!(
        hidden + 10.0 < titled,
        "the strip is gone: {titled} then {hidden}"
    );
    let row = harness
        .state()
        .play
        .widget_pages(&crate::play::Pictures::default())
        .into_iter()
        .find(|found| found.id == page)
        .and_then(|found| found.rows.into_iter().find(|row| row.key == "titled"))
        .map(|row| row.value);
    assert_eq!(row, Some(hydra_ui::settings::Value::On(false)));

    // Hidden stays hidden while arranging: the window keeps its size.
    harness.state_mut().play.arranging = true;
    harness.run();
    assert!(
        (vitals_inset(&harness) - hidden).abs() < 1.0,
        "still hidden while arranging"
    );
    harness.state_mut().play.arranging = false;
    harness.run();
    assert!(
        (vitals_inset(&harness) - hidden).abs() < 1.0,
        "hidden still"
    );

    harness
        .state_mut()
        .play
        .widget_change(&page, "titled", None)
        .expect("put back");
    harness.run();
    assert!(
        (vitals_inset(&harness) - titled).abs() < 1.0,
        "titled again"
    );
}

/// The layer at `at`: the window there that takes a click, or what is
/// under it.
fn layer_at(harness: &Harness<'_, Scene>, at: egui::Pos2) -> Option<egui::Id> {
    harness
        .ctx
        .memory(|memory| memory.layer_id_at(at))
        .map(|layer| layer.id)
}

/// A window cleared from a widget's page is its widgets alone: no title
/// strip, and a click at its middle goes through it; while the play window
/// is arranged it is whole again. Kept above the others, it is the top
/// window. Each row says what it was set to, and put back, it is as before.
#[test]
fn a_window_clears_and_keeps_above_from_its_page() {
    use hydra_ui::settings::Value;
    let mut harness = harness();
    harness.run();
    let titled = vitals_inset(&harness);
    let middle = harness.get_by_label("Vitals").rect().center();
    let window = layer_at(&harness, middle).expect("the window takes a click");
    let page = vitals_window_page(&harness);
    let change = |harness: &mut Harness<'_, Scene>, key: &str, to: Option<&str>| {
        harness
            .state_mut()
            .play
            .widget_change(&page, key, to)
            .expect("changed");
        harness.run();
    };

    change(&mut harness, "window_background", Some("0"));
    assert!(vitals_inset(&harness) + 10.0 < titled, "no title strip");
    assert_ne!(
        layer_at(&harness, middle),
        Some(window),
        "a click goes through"
    );
    harness.state_mut().play.arranging = true;
    harness.run();
    assert_eq!(
        layer_at(&harness, middle),
        Some(window),
        "whole while arranging"
    );
    harness.state_mut().play.arranging = false;
    harness.run();

    let rows: Vec<(String, Value)> = harness
        .state()
        .play
        .widget_pages(&crate::play::Pictures::default())
        .into_iter()
        .find(|found| found.id == page)
        .map(|found| found.rows)
        .unwrap_or_default()
        .into_iter()
        .filter(|row| row.key.starts_with("window_"))
        .map(|row| (row.key, row.value))
        .collect();
    assert_eq!(
        rows,
        [
            ("window_name".to_owned(), Value::Text("Vitals".to_owned())),
            ("window_title_color".to_owned(), Value::Text(String::new())),
            ("window_title_size".to_owned(), Value::Unset),
            ("window_background".to_owned(), Value::Text("0".to_owned())),
            ("window_layer".to_owned(), Value::Text("0".to_owned())),
        ]
    );
    assert!(
        harness
            .state_mut()
            .play
            .widget_change(&page, "window_background", Some("solid"))
            .is_err(),
        "a percent or nothing"
    );

    change(&mut harness, "window_background", None);
    assert_eq!(layer_at(&harness, middle), Some(window), "solid again");
    assert!(
        harness
            .state_mut()
            .play
            .widget_change(&page, "window_layer", Some("100"))
            .is_err(),
        "no higher than 99"
    );
    change(&mut harness, "window_layer", Some("1"));
    let top = harness
        .ctx
        .memory(|memory| memory.areas().top_layer_id(egui::Order::Foreground));
    assert_eq!(top.map(|layer| layer.id), Some(window), "above the others");
    change(&mut harness, "window_layer", None);
    assert!((vitals_inset(&harness) - titled).abs() < 1.0, "as it was");
}

/// A window's title takes a colour and a size from any of its widgets'
/// pages, kept with the window; a larger title makes its title bar taller,
/// moving its widgets down. What does not read is refused, and put back,
/// it is the theme's again.
#[test]
fn a_windows_title_takes_a_colour_and_a_size() {
    let mut harness = harness();
    harness.run();
    let before = vitals_inset(&harness);
    let (health, page) = health_page(&harness);
    let holder = |harness: &Harness<'_, Scene>| {
        layout(harness)
            .holders
            .iter()
            .find(|holder| holder.holds.placed().any(|one| one.id == health))
            .map(|holder| (holder.title_color, holder.title_size))
    };
    let play = &mut harness.state_mut().play;
    play.widget_change(&page, "window_title_color", Some("#c03030"))
        .expect("a colour");
    play.widget_change(&page, "window_title_size", Some("30"))
        .expect("a size");
    for (key, to) in [
        ("window_title_size", "100"),
        ("window_title_size", "big"),
        ("window_title_color", "teal"),
    ] {
        assert!(
            play.widget_change(&page, key, Some(to)).is_err(),
            "{key} {to}"
        );
    }
    harness.run();
    assert_eq!(
        holder(&harness),
        Some((Some([0xc0, 0x30, 0x30]), Some(30.0)))
    );
    assert!(
        vitals_inset(&harness) > before + 8.0,
        "a taller title bar: {before} -> {}",
        vitals_inset(&harness)
    );
    let written = serde_json::to_string(layout(&harness)).unwrap();
    let read: crate::layout::Layout = serde_json::from_str(&written).unwrap();
    assert!(
        read.holders
            .iter()
            .any(|holder| holder.title_size == Some(30.0)),
        "kept with the layout"
    );

    let play = &mut harness.state_mut().play;
    for key in ["window_title_color", "window_title_size"] {
        play.widget_change(&page, key, None).expect("put back");
    }
    harness.run();
    assert_eq!(holder(&harness), Some((None, None)));
    assert!((vitals_inset(&harness) - before).abs() < 1.0, "as it was");
}

/// The thresholds row of page `page`: its rows of cells.
fn thresholds_shown(harness: &Harness<'_, Scene>, page: &str) -> Vec<Vec<String>> {
    harness
        .state()
        .play
        .widget_pages(&crate::play::Pictures::default())
        .into_iter()
        .find(|found| found.id == page)
        .and_then(|found| found.rows.into_iter().find(|row| row.key == "thresholds"))
        .map(|row| match row.value {
            hydra_ui::settings::Value::Table(rows) => rows,
            other => panic!("a table, not {other:?}"),
        })
        .expect("a thresholds row")
}

/// Every bar's page takes thresholds, each a percent and the colour the
/// bar fills with from it: as many as the player writes, kept with the
/// layout; one not a percent or not a colour is refused. A bar has none
/// unless set, but Encumbrance: green from 0, yellow from 21, red from 41.
#[test]
fn a_bars_page_takes_thresholds() {
    let mut harness = harness();
    harness.run();
    let Some(laid) = &mut harness.state_mut().play.layout else {
        panic!("laid out");
    };
    let encumbrance = laid.add_widget(Widget::Encumbrance, None);
    let page = format!("widget:{encumbrance}");
    harness.run();
    let (_, health) = health_page(&harness);
    assert!(thresholds_shown(&harness, &health).is_empty(), "none set");
    let cells = |from: &str, color: &str| vec![from.to_owned(), color.to_owned()];
    assert_eq!(
        thresholds_shown(&harness, &page),
        [
            cells("0", "#40a040"),
            cells("21", "#d0b000"),
            cells("41", "#c03030"),
        ],
        "Encumbrance's own"
    );

    let play = &mut harness.state_mut().play;
    play.widget_change(
        &page,
        "thresholds",
        Some(r##"[["50","#c0a000"],["20","#00a000"],["80","#c00000"],["",""]]"##),
    )
    .expect("taken");
    let kept = layout(&harness)
        .looks
        .get(&encumbrance)
        .map(|look| look.thresholds.clone())
        .unwrap_or_default();
    let threshold = |from, color| crate::bar::Threshold { from, color };
    assert_eq!(
        kept,
        [
            threshold(20, [0x00, 0xa0, 0x00]),
            threshold(50, [0xc0, 0xa0, 0x00]),
            threshold(80, [0xc0, 0x00, 0x00]),
        ],
        "in order, the empty row left out"
    );
    let play = &mut harness.state_mut().play;
    for wrong in [r##"[["101","#c00000"]]"##, r#"[["50","red"]]"#, "not rows"] {
        assert!(
            play.widget_change(&page, "thresholds", Some(wrong))
                .is_err(),
            "{wrong}"
        );
    }
    play.widget_change(&page, "thresholds", None)
        .expect("put back");
    assert!(
        !layout(&harness).looks.contains_key(&encumbrance),
        "none kept"
    );
}

/// The bounty stream's page has Summary, kept with the layout; another
/// stream's does not, and refuses it.
#[test]
fn the_bounty_streams_page_has_summary() {
    let mut harness = harness();
    harness.run();
    let Some(laid) = &mut harness.state_mut().play.layout else {
        panic!("laid out");
    };
    let bounty = laid.add_widget(Widget::Stream("bounty".to_owned()), None);
    let thoughts = laid.add_widget(Widget::Stream("thoughts".to_owned()), None);
    let (bounty_page, thoughts_page) = (format!("widget:{bounty}"), format!("widget:{thoughts}"));
    harness.run();
    assert!(keys(&harness, &bounty_page).contains(&"summary".to_owned()));
    assert!(!keys(&harness, &thoughts_page).contains(&"summary".to_owned()));
    let play = &mut harness.state_mut().play;
    play.widget_change(&bounty_page, "summary", Some("on"))
        .expect("taken");
    assert!(
        play.widget_change(&thoughts_page, "summary", Some("on"))
            .is_err()
    );
    assert!(
        layout(&harness)
            .lines
            .get(&bounty)
            .is_some_and(|lines| lines.summary),
        "kept"
    );
}

/// Each stat's bar names its emblem, stamina and the pulse a second they may
/// show instead; a panel's page offers the two, and a bar made a panel puts
/// its words above it and in its corner.
#[test]
fn a_stats_panel_shows_its_emblem() {
    assert_eq!(Widget::Health.emblem(false), Some("health"));
    assert_eq!(Widget::Stamina.emblem(true), Some("stamina_lungs"));
    assert_eq!(Widget::Pulse.emblem(true), Some("pulse_bell"));
    assert_eq!(
        Widget::FieldExperience.emblem(true),
        Some("field_experience")
    );
    assert_eq!(Widget::Story.emblem(false), None);
    assert!(Widget::Health.emblems().is_none());
    let mut harness = harness();
    harness.run();
    let pages = harness
        .state()
        .play
        .widget_pages(&crate::play::Pictures::default());
    let stamina = pages
        .iter()
        .find(|page| page.title.starts_with("Stamina"))
        .expect("stamina's page");
    let emblem = stamina
        .rows
        .iter()
        .find(|row| row.key == "emblem")
        .expect("a second emblem to choose");
    assert_eq!(
        emblem.value,
        hydra_ui::settings::Value::Text("first".to_owned())
    );
    let page = stamina.id.clone();
    let play = &mut harness.state_mut().play;
    play.widget_change(&page, "emblem", Some("second"))
        .expect("changed");
    play.widget_change(&page, "fills", Some("panel"))
        .expect("changed");
    let (_, health) = health_page(&harness);
    let play = &mut harness.state_mut().play;
    play.widget_change(&health, "text", Some("below"))
        .expect("changed");
    play.widget_change(&health, "fills", Some("panel"))
        .expect("changed");
    let looks = &layout(&harness).looks;
    let stamina_look = looks
        .values()
        .find(|look| look.second_emblem)
        .expect("kept");
    assert_eq!(stamina_look.fills, crate::bar::Fills::Panel);
    assert_eq!(
        stamina_look.place,
        crate::bar::Place::Corner,
        "a panel's own"
    );
    assert!(
        looks
            .values()
            .any(|look| look.fills == crate::bar::Fills::Panel
                && look.place == crate::bar::Place::Below),
        "a place chosen first is kept"
    );
}

/// An indicator's page offers the style every indicator wears; one chosen
/// on any indicator's page is the layout's, kept with it, and put back to
/// none.
#[test]
fn an_indicator_style_is_the_layouts() {
    let mut harness = harness();
    harness.run();
    let placed = harness
        .state_mut()
        .play
        .layout
        .as_mut()
        .expect("fitted")
        .add_widget(
            Widget::Indicator(crate::widget::status::Indicator::Leader),
            None,
        );
    harness.run();
    let page = format!("widget:{placed}");
    let pages = harness
        .state()
        .play
        .widget_pages(&crate::play::Pictures::default());
    let own = pages
        .iter()
        .find(|found| found.id == page)
        .expect("the leader's page");
    assert!(own.title.starts_with("Group leader"), "{}", own.title);
    // Under *Every indicator*: the character's, not this indicator's.
    let at = own
        .rows
        .iter()
        .position(|row| row.key == "indicator_style")
        .expect("its style's row");
    assert_eq!(own.rows[at - 1].label, "Every indicator");
    let style = "C:/data/global/images/indicators/indicators_wood/oak";
    harness
        .state_mut()
        .play
        .widget_change(&page, "indicator_style", Some(style))
        .expect("changed");
    assert_eq!(layout(&harness).indicator_style.as_deref(), Some(style));
    harness
        .state_mut()
        .play
        .widget_change(&page, "indicator_style", None)
        .expect("changed");
    assert_eq!(layout(&harness).indicator_style, None);
}

/// The play window's own pages: *Window*, its title bar, the arranging
/// guides being the Menu's *Layout* list's; and *Drawers*, each drawer's
/// rows. A change is the layout's, and put back, it is as it was.
#[test]
fn the_windows_own_pages_are_window_and_drawers() {
    use crate::play::DRAWERS_PAGE;
    use crate::play::titlebar::PAGE as WINDOW;
    let mut harness = harness();
    harness.run();
    let pages = harness
        .state()
        .play
        .widget_pages(&crate::play::Pictures::default());
    let window = pages
        .iter()
        .find(|found| found.id == WINDOW)
        .expect("Window");
    assert_eq!(window.title, "Window");
    let keys: Vec<&str> = window.rows.iter().map(|row| row.key.as_str()).collect();
    for key in ["own", "left"] {
        assert!(keys.contains(&key), "{key}: {keys:?}");
    }
    for key in ["grid", "grid_lines", "veil"] {
        assert!(!keys.contains(&key), "{key}: the Layout list's");
    }
    let drawers = pages
        .iter()
        .find(|found| found.id == DRAWERS_PAGE)
        .expect("Drawers");
    assert!(drawers.rows.iter().any(|row| row.key == "top_open"));

    let play = &mut harness.state_mut().play;
    play.widget_change(DRAWERS_PAGE, "left_open", Some("on"))
        .expect("open");
    assert!(layout(&harness).drawers.left.open);
    let play = &mut harness.state_mut().play;
    play.widget_change(DRAWERS_PAGE, "left_open", None)
        .expect("put back");
    assert!(!layout(&harness).drawers.left.open);
}

/// The Resources widget's page is a fold for each row the character has,
/// then one for all rows; a change on it is kept with the layout by the
/// widget's id, and a row with nothing left set is let go.
#[test]
fn the_resources_page_sets_each_rows_look() {
    let mut harness = Harness::builder()
        .with_size((1000.0, 700.0))
        .build_ui_state(
            |ui, scene: &mut Scene| scene.draw(ui),
            Scene {
                play: Play::new(0, "Ashryn", None, None),
                ..Scene::new()
            },
        );
    harness.run();
    let resources = harness
        .state_mut()
        .play
        .layout
        .as_mut()
        .map(|layout| layout.add_widget(Widget::Resources, None))
        .unwrap_or_default();
    let page = format!("widget:{resources}");
    let mut state = hydra_model::GameState::default();
    state.character.standing.suffused = Some(12_000);
    state.character.standing.shadow_essence = Some(2);
    let rows = |harness: &Harness<'_, Scene>| -> Vec<String> {
        harness
            .state()
            .play
            .widget_pages_at(&crate::play::Pictures::default(), None, Some(&state))
            .into_iter()
            .find(|found| found.id == page)
            .map(|found| {
                found
                    .rows
                    .into_iter()
                    .map(|row| match row.kind {
                        hydra_ui::settings::RowKind::Fold => format!("# {}", row.label),
                        _ => row.key,
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let listed = rows(&harness);
    assert_eq!(listed[0], "# Suffused", "a fold for each row it has");
    assert!(listed.contains(&"# Shadow essence".to_owned()));
    assert!(listed.contains(&"# All rows".to_owned()));
    assert!(listed.contains(&"row:shadow_essence:color".to_owned()));
    assert!(
        !listed.contains(&"# Covert Arts charges".to_owned()),
        "a row the character has not is not listed"
    );
    let play = &mut harness.state_mut().play;
    play.widget_change(&page, "row:shadow_essence:says_label", Some("off"))
        .expect("changed");
    play.widget_change(&page, "row:suffused:label", Some("Flux"))
        .expect("changed");
    let kept = layout(&harness)
        .row_looks
        .get(&resources)
        .cloned()
        .expect("kept by the widget's id");
    assert!(!kept.of("shadow_essence").says_label);
    assert_eq!(kept.of("suffused").label.as_deref(), Some("Flux"));
    let play = &mut harness.state_mut().play;
    play.widget_change(&page, "row:shadow_essence:says_label", None)
        .expect("put back");
    play.widget_change(&page, "row:suffused:label", None)
        .expect("put back");
    assert!(
        !layout(&harness).row_looks.contains_key(&resources),
        "nothing set, nothing kept"
    );
}

/// The Experience totals page is a fold a row the game has told, the field
/// experience's a bar's; the Vitals stack's page is its bar's rows then a
/// fold an orb or ring with colours alone; each change is kept by the
/// widget's id among the rows' looks, a bar's key still the bar's.
#[test]
fn experience_rows_and_vitals_rings_have_their_own_folds() {
    let mut harness = Harness::builder()
        .with_size((1000.0, 700.0))
        .build_ui_state(
            |ui, scene: &mut Scene| scene.draw(ui),
            Scene {
                play: Play::new(0, "Ashryn", None, None),
                ..Scene::new()
            },
        );
    harness.run();
    let (experience, vitals) = harness
        .state_mut()
        .play
        .layout
        .as_mut()
        .map(|layout| {
            (
                layout.add_widget(Widget::ExperienceTotals, None),
                layout.add_widget(Widget::Vitals, None),
            )
        })
        .unwrap_or_default();
    let mut state = hydra_model::GameState::default();
    state.character.experience.total_experience = Some(1_000_000);
    state.character.experience.field_experience = Some(988);
    state.character.experience.field_experience_max = Some(1405);
    let rows = |harness: &Harness<'_, Scene>, placed: u32| -> Vec<String> {
        harness
            .state()
            .play
            .widget_pages_at(&crate::play::Pictures::default(), None, Some(&state))
            .into_iter()
            .find(|found| found.id == format!("widget:{placed}"))
            .map(|found| {
                found
                    .rows
                    .into_iter()
                    .map(|row| match row.kind {
                        hydra_ui::settings::RowKind::Fold => format!("# {}", row.label),
                        _ => row.key,
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let listed = rows(&harness, experience);
    assert_eq!(listed[0], "# Total");
    assert!(listed.contains(&"# Field".to_owned()));
    assert!(listed.contains(&"row:field:color".to_owned()), "a bar");
    assert!(!listed.contains(&"row:total:color".to_owned()), "a line");
    assert!(!listed.contains(&"# Deeds".to_owned()), "not told");
    let listed = rows(&harness, vitals);
    assert!(listed.contains(&"fills".to_owned()), "its bar's rows too");
    assert!(
        listed.iter().position(|key| key == "fills")
            < listed.iter().position(|key| key == "# Spirit orb"),
        "the bar's rows first"
    );
    assert!(listed.contains(&"# Spirit orb".to_owned()));
    assert!(listed.contains(&"row:health:stops".to_owned()));
    assert!(
        !listed.contains(&"row:health:shown".to_owned()),
        "a ring has nothing to say"
    );
    let play = &mut harness.state_mut().play;
    let page = format!("widget:{vitals}");
    play.widget_change(&page, "row:health:color", Some("#00ff00"))
        .expect("changed");
    play.widget_change(&page, "color", Some("#0000ff"))
        .expect("the bar's own");
    let kept = layout(&harness);
    assert_eq!(
        kept.row_looks
            .get(&vitals)
            .map(|looks| looks.of("health").color),
        Some(Some([0, 255, 0])),
        "the ring's, among the rows' looks"
    );
    assert_eq!(
        kept.looks.get(&vitals).and_then(|look| look.color),
        Some([0, 0, 255]),
        "the bar's, as before"
    );
    let play = &mut harness.state_mut().play;
    play.widget_change(
        &format!("widget:{experience}"),
        "row:total:label",
        Some("XP"),
    )
    .expect("changed");
    assert_eq!(
        layout(&harness)
            .row_looks
            .get(&experience)
            .map(|looks| looks.of("total").label),
        Some(Some("XP".to_owned()))
    );
}

/// Every widget's page has its colours, folded: its words, its ground, a
/// border; one set is kept with the layout by the widget's id and drawn,
/// and a widget with none set keeps nothing.
#[test]
fn a_widgets_colours_are_its_own() {
    let (mut harness, room, page) = with_the_room_widget();
    let play = &mut harness.state_mut().play;
    play.widget_change(&page, "widget_text_color", Some("#ff8800"))
        .expect("changed");
    play.widget_change(&page, "widget_border", Some("#0000ff"))
        .expect("changed");
    assert!(
        play.widget_change(&page, "widget_background", Some("blue"))
            .is_err(),
        "not a colour"
    );
    let kept = layout(&harness)
        .colours
        .get(&room)
        .cloned()
        .expect("kept by the widget's id");
    assert_eq!(kept.text, Some([0xff, 0x88, 0x00]));
    assert_eq!(kept.border, Some([0, 0, 0xff]));
    assert_eq!(kept.background, None);
    harness.run();
    let rows: Vec<(String, bool)> = harness
        .state()
        .play
        .widget_pages(&crate::play::Pictures::default())
        .into_iter()
        .find(|found| found.id == page)
        .map(|found| {
            found
                .rows
                .into_iter()
                .filter(|row| row.key.starts_with("widget_"))
                .map(|row| (row.key, row.here))
                .collect()
        })
        .unwrap_or_default();
    assert_eq!(
        rows,
        [
            ("widget_text_color".to_owned(), true),
            ("widget_background".to_owned(), false),
            ("widget_border".to_owned(), true),
        ]
    );
    let play = &mut harness.state_mut().play;
    play.widget_change(&page, "widget_text_color", None)
        .expect("put back");
    play.widget_change(&page, "widget_border", Some(""))
        .expect("put back");
    assert!(
        !layout(&harness).colours.contains_key(&room),
        "nothing set, nothing kept"
    );
}

/// A clock -- the roundtime's -- has a bar's page, its *Clock* row on
/// until the player asks for the bar, and takes a bar's changes.
#[test]
fn a_clock_has_a_bars_page_as_a_clock_until_asked() {
    let (mut harness, _, _) = with_the_room_widget();
    let roundtime = harness
        .state_mut()
        .play
        .layout
        .as_mut()
        .map(|layout| layout.add_widget(Widget::Roundtime, None))
        .unwrap_or_default();
    let page = format!("widget:{roundtime}");
    let rows = |harness: &Harness<'_, Scene>| {
        harness
            .state()
            .play
            .widget_pages(&crate::play::Pictures::default())
            .into_iter()
            .find(|found| found.id == page)
            .map(|found| found.rows)
            .unwrap_or_default()
    };
    let before = rows(&harness);
    let clock = before
        .iter()
        .find(|row| row.key == "clock")
        .expect("a clock row");
    assert_eq!(clock.value, hydra_ui::settings::Value::On(true));
    assert!(!clock.here, "a clock as it comes");
    assert!(before.iter().any(|row| row.key == "fills"), "a bar's page");
    let play = &mut harness.state_mut().play;
    play.widget_change(&page, "clock", Some("off"))
        .expect("the bar");
    play.widget_change(&page, "percent", Some("on"))
        .expect("its percent");
    let kept = layout(&harness)
        .looks
        .get(&roundtime)
        .cloned()
        .expect("kept by the widget's id");
    assert!(!kept.clock && kept.says.percent);
    harness.run();
}
