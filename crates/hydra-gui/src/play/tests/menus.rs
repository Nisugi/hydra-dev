//! The Add-a-widget list and the right-click menu, as a player uses them.

use std::sync::Arc;

use super::*;
use crate::layout::Holds;
use crate::widget::{Character, Widget};
use egui::accesskit::Role;

/// Ashryn's play window with Baelor running too.
fn with_baelor<'a>() -> Harness<'a, Scene> {
    let mut scene = Scene::new();
    scene.others = vec![Character {
        name: "Baelor".to_owned(),
        game: "GS3".to_owned(),
        snapshot: Some(Arc::new(crate::fixture::snapshot())),
        minimap: None,
    }];
    let mut harness = Harness::builder()
        .with_size((1000.0, 700.0))
        .build_ui_state(|ui, scene: &mut Scene| scene.draw(ui), scene);
    harness.run();
    harness
}

fn open_the_list(harness: &mut Harness<'_, Scene>) {
    super::open_layout(harness);
    harness.get_by_label("Add a widget...").click();
    harness.run();
}

/// The list is above every widget window, those in the foreground among
/// them: the Find bar opened after it shows under it, so a window the list
/// adds to is never drawn over it.
#[test]
fn the_list_is_above_every_widget_window() {
    let mut harness = harness();
    open_the_list(&mut harness);
    let context = harness.ctx.clone();
    assert_eq!(
        harness
            .state_mut()
            .play
            .act(&context, crate::keys::Action::Find),
        None
    );
    harness.run();
    harness.run();
    let top = harness
        .ctx
        .memory(|memory| memory.areas().top_layer_id(egui::Order::Foreground));
    let list = Id::new(("add-widget", harness.state().play.session));
    assert_eq!(top.map(|layer| layer.id), Some(list));
}

/// The list left open holds no keys: the arrows still walk the history,
/// until its search has the keyboard.
#[test]
fn the_list_left_open_holds_no_keys() {
    let mut harness = harness();
    open_the_list(&mut harness);
    assert!(harness.state().play.adding.is_some(), "open");
    assert!(harness.state().play.typing(&harness.ctx));
    harness
        .query_all_by_role(Role::TextInput)
        .find(|input| !input.is_focused())
        .expect("the search")
        .click();
    harness.run();
    assert!(!harness.state().play.typing(&harness.ctx), "searching");
}

/// Type `text` into the list's search, as a player does: a click into it,
/// then the keys, over what was searched before.
fn search(harness: &mut Harness<'_, Scene>, text: &str) {
    harness
        .query_all_by_role(Role::TextInput)
        .find(|input| !input.is_focused())
        .expect("the search")
        .click();
    harness.run();
    // What is there already is replaced, as a player selects it and types.
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.run();
    typed(harness, text);
}

/// Type `text` into the input that has the keyboard.
fn typed(harness: &mut Harness<'_, Scene>, text: &str) {
    harness
        .query_all_by_role(Role::TextInput)
        .find(egui_kittest::Node::is_focused)
        .expect("an input with the keyboard")
        .type_text(text);
    harness.run();
}

fn holds<'a>(harness: &'a Harness<'_, Scene>, title: &str) -> Option<&'a Holds> {
    harness
        .state()
        .play
        .layout
        .as_ref()
        .and_then(|layout| layout.titled(title))
        .map(|holder| &holder.holds)
}

/// The list finds a widget by what is typed, and a click adds it in a
/// window of its own.
#[test]
fn the_list_adds_a_widget_found_by_typing() {
    let mut harness = with_baelor();
    open_the_list(&mut harness);
    search(&mut harness, "cast");
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Health")
            .is_none()
    );
    assert!(
        harness.query_by_label("PRESETS").is_none(),
        "no preset is called so"
    );
    harness
        .get_by_role_and_label(Role::Button, "Cast time")
        .click();
    harness.run();
    assert!(matches!(
        holds(&harness, "Cast time"),
        Some(Holds::One(placed)) if placed.widget == Widget::CastTime
    ));
}

/// The list's categories are folds, closed until opened, the room and its
/// parts one of them; each kind already shown says so. A search lists what
/// it finds under each category's name, without opening a fold.
#[test]
fn the_list_says_what_is_shown() {
    let mut harness = with_baelor();
    open_the_list(&mut harness);
    for heading in ["PRESETS", "STREAMS", "ROOM", "CHARACTER", "HYDRA"] {
        assert!(harness.query_by_label(heading).is_some(), "{heading}");
    }
    let targets = |harness: &Harness<'_, Scene>| {
        harness
            .query_by_role_and_label(Role::Button, "Targets")
            .is_some()
    };
    assert!(!targets(&harness), "folded");
    assert_eq!(harness.query_all_by_label("shown").count(), 0);
    harness.get_by_label("ROOM").click();
    harness.run();
    assert!(targets(&harness), "unfolded");
    // The first layout shows five of the room's parts: all but its
    // description, and not the Room whole.
    assert_eq!(harness.query_all_by_label("shown").count(), 5);
    search(&mut harness, "description");
    assert_eq!(harness.query_all_by_label("shown").count(), 0);
    harness
        .get_by_role_and_label(Role::Button, "Room description")
        .click();
    harness.run();
    assert_eq!(harness.query_all_by_label("shown").count(), 1);
}

/// The Advanced place is closed until opened; there, a widget added follows
/// another character, named on it, and a story cannot be. The list is
/// narrowed first, as a player would, so its bottom is in view.
#[test]
fn advanced_adds_a_widget_for_another_character() {
    let mut harness = with_baelor();
    open_the_list(&mut harness);
    search(&mut harness, "story");
    assert!(harness.query_by_label("Show for").is_none(), "closed");
    harness.get_by_label("Advanced").click();
    harness.run();
    harness.get_by_label("Baelor").click();
    harness.run();
    let windows = |harness: &Harness<'_, Scene>| {
        harness
            .state()
            .play
            .layout
            .as_ref()
            .map_or(0, |layout| layout.holders.len())
    };
    let before = windows(&harness);
    harness.get_by_role_and_label(Role::Button, "Story").click();
    harness.run();
    assert_eq!(
        windows(&harness),
        before,
        "a story stays its own character's"
    );
    search(&mut harness, "stamina");
    harness
        .get_by_role_and_label(Role::Button, "Stamina")
        .click();
    harness.run();
    assert!(harness.query_by_label("Stamina (Baelor)").is_some());
    assert!(harness.query_by_label("Baelor SP ?").is_some());
}

/// A right-click on a standalone window removes it.
#[test]
fn a_right_click_removes_a_window_of_one() {
    let mut harness = with_baelor();
    harness.get_by_label("Injuries").click_secondary();
    harness.run();
    harness.get_by_label("Remove").click();
    harness.run();
    assert!(holds(&harness, "Injuries").is_none());
}

/// A right-click on a widget in a custom window removes that widget only.
#[test]
fn a_right_click_removes_one_widget_of_a_custom_window() {
    let mut harness = with_baelor();
    harness
        .get_by_label("Obvious exits: north, out")
        .click_secondary();
    harness.run();
    harness.get_by_label("Remove").click();
    harness.run();
    let Some(Holds::Custom(room)) = holds(&harness, "Room") else {
        panic!("still a custom window");
    };
    let widgets: Vec<Widget> = room
        .cells
        .iter()
        .flat_map(|cell| cell.tabs.iter().map(|tab| tab.widget.clone()))
        .collect();
    assert_eq!(widgets.len(), 4);
    assert!(!widgets.contains(&Widget::Exits));
}

/// A custom window is renamed and removed from its menu.
#[test]
fn a_custom_window_is_renamed_and_removed() {
    let mut harness = with_baelor();
    harness
        .get_by_label("Left: a steel broadsword")
        .click_secondary();
    harness.run();
    harness.get_by_label("Rename...").click();
    harness.run();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.run();
    typed(&mut harness, "Hands");
    harness.key_press(egui::Key::Enter);
    harness.run();
    assert!(holds(&harness, "Hands").is_some(), "renamed");
    harness
        .get_by_label("Left: a steel broadsword")
        .click_secondary();
    harness.run();
    harness.get_by_label("Remove window").click();
    harness.run();
    assert!(holds(&harness, "Hands").is_none());
    assert!(harness.query_by_label("Left: a steel broadsword").is_none());
}

/// Sent to the back, a window is first among the holders, so it is drawn
/// first and lowest, now and when the layout is read again.
#[test]
fn a_window_sent_to_the_back_is_first_among_the_holders() {
    let mut harness = with_baelor();
    let hands = |harness: &Harness<'_, Scene>| {
        harness
            .state()
            .play
            .layout
            .as_ref()
            .and_then(|layout| {
                layout.holders.iter().position(|holder| {
                    holder
                        .holds
                        .placed()
                        .any(|placed| placed.widget == crate::widget::Widget::LeftHand)
                })
            })
            .expect("the hands' window")
    };
    assert_ne!(hands(&harness), 0, "not first to begin with");
    harness
        .get_by_label("Left: a steel broadsword")
        .click_secondary();
    harness.run();
    harness.get_by_label("Send to back").click();
    harness.run();
    assert_eq!(hands(&harness), 0, "first drawn, lowest");
}

/// The menu's Advanced entry, closed, makes a widget follow another
/// character; a story's menu has none.
#[test]
fn the_menus_advanced_entry_follows_another_character() {
    let mut harness = with_baelor();
    harness
        .get_by_label("You swing a steel broadsword at a kobold!")
        .click_secondary();
    harness.run();
    assert!(harness.query_by_label("Remove").is_some(), "a menu");
    assert!(
        harness.query_by_label("Advanced").is_none(),
        "none for a story"
    );
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert!(
        harness.query_by_label("Remove").is_none(),
        "Escape closes it"
    );
    harness.get_by_label("HP 348/400 87%").click_secondary();
    harness.run();
    harness.get_by_label("Advanced").click();
    harness.run();
    harness.get_by_label("Baelor").click();
    harness.run();
    assert!(harness.query_by_label("Baelor HP 348/400 87%").is_some());
}

/// One name on two games: the menu offers each by its game, and the
/// widget follows the one picked.
#[test]
fn the_menu_tells_one_name_on_two_games_apart() {
    let mut scene = Scene::new();
    let baelor = |game: &str| Character {
        name: "Baelor".to_owned(),
        game: game.to_owned(),
        snapshot: Some(Arc::new(crate::fixture::snapshot())),
        minimap: None,
    };
    scene.others = vec![baelor("GS3"), baelor("GSF")];
    let mut harness = Harness::builder()
        .with_size((1000.0, 700.0))
        .build_ui_state(|ui, scene: &mut Scene| scene.draw(ui), scene);
    harness.run();
    harness.get_by_label("HP 348/400 87%").click_secondary();
    harness.run();
    harness.get_by_label("Advanced").click();
    harness.run();
    harness.get_by_label("GSF:Baelor").click();
    harness.run();
    assert!(
        harness
            .query_by_label("GSF:Baelor HP 348/400 87%")
            .is_some()
    );
}

/// A follow kept as a bare name, with that name on two games, follows
/// neither, and says to choose.
#[test]
fn a_bare_name_two_share_follows_neither() {
    let mut scene = Scene::new();
    let baelor = |game: &str| Character {
        name: "Baelor".to_owned(),
        game: game.to_owned(),
        snapshot: Some(Arc::new(crate::fixture::snapshot())),
        minimap: None,
    };
    scene.others = vec![baelor("GS3"), baelor("GSF")];
    let mut harness = Harness::builder()
        .with_size((1000.0, 700.0))
        .build_ui_state(|ui, scene: &mut Scene| scene.draw(ui), scene);
    harness.run();
    harness.get_by_label("HP 348/400 87%").click_secondary();
    harness.run();
    harness.get_by_label("Advanced").click();
    harness.run();
    harness.get_by_label("GS3:Baelor").click();
    harness.run();
    // As an older layout kept it: the name alone.
    let layout = &mut harness.state_mut().play.layout;
    if let Some(layout) = layout.as_mut() {
        for who in layout.follows.values_mut() {
            *who = "Baelor".to_owned();
        }
    }
    harness.run();
    assert!(
        harness
            .query_by_label_contains("More than one Baelor")
            .is_some()
    );
}

/// A widget following a character who is not running says so.
#[test]
fn a_widget_following_someone_not_running_says_so() {
    let mut harness = with_baelor();
    let health = {
        let layout = harness.state().play.layout.as_ref().expect("laid out");
        let Some(Holds::Custom(vitals)) = layout.titled("Vitals").map(|holder| &holder.holds)
        else {
            panic!("a custom window");
        };
        vitals.cells[0].tabs[0].id
    };
    if let Some(layout) = harness.state_mut().play.layout.as_mut() {
        layout.follow(health, Some("Lorwyn".to_owned()));
    }
    harness.run();
    assert!(harness.query_by_label("Lorwyn is not running.").is_some());
}

/// A click outside an open menu closes it, doing nothing.
#[test]
fn a_click_outside_closes_the_menu() {
    let mut harness = with_baelor();
    harness.get_by_label("Injuries").click_secondary();
    harness.run();
    assert!(harness.query_by_label("Remove").is_some());
    harness
        .get_by_label("You swing a steel broadsword at a kobold!")
        .click();
    harness.run();
    assert!(harness.query_by_label("Remove").is_none());
    assert!(holds(&harness, "Injuries").is_some());
}

/// A story never follows another character, whatever a layout file says:
/// it shows its own window's lines, even named after one not running.
#[test]
fn a_story_stays_its_own_whatever_the_file_says() {
    let mut harness = with_baelor();
    let story = match holds(&harness, "Story") {
        Some(Holds::One(placed)) => placed.id,
        _ => panic!("a story window"),
    };
    if let Some(layout) = harness.state_mut().play.layout.as_mut() {
        layout.follow(story, Some("Lorwyn".to_owned()));
    }
    harness.run();
    assert!(
        harness.query_by_label("Story").is_some(),
        "not Story (Baelor)"
    );
    assert!(
        harness
            .query_by_label("You swing a steel broadsword at a kobold!")
            .is_some()
    );
}

/// A widget of several lines following another character says whose, on a
/// line of its own above what it shows.
#[test]
fn a_widget_of_lines_names_whose_it_is() {
    let mut harness = with_baelor();
    if let Some(layout) = harness.state_mut().play.layout.as_mut() {
        let combat = layout.add_widget(Widget::Combat, None);
        layout.follow(combat, Some("Baelor".to_owned()));
    }
    harness.run();
    assert!(harness.query_by_label("Combat (Baelor)").is_some());
    assert!(harness.query_by_label("Baelor").is_some());
    assert!(harness.query_by_label("FRIENDLY").is_some(), "Baelor's");
}

/// The list's presets come first: a click places a copy, and with Advanced
/// showing another character, its widgets follow that one.
#[test]
fn the_list_places_a_preset() {
    let mut harness = with_baelor();
    open_the_list(&mut harness);
    harness.get_by_label("PRESETS").click();
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Indicators")
        .click();
    harness.run();
    assert!(matches!(
        holds(&harness, "Indicators"),
        Some(Holds::Custom(custom)) if custom.cells.len() == 20
    ));
    search(&mut harness, "loadout");
    harness.get_by_label("Advanced").click();
    harness.run();
    harness.get_by_label("Baelor").click();
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Loadout")
        .click();
    harness.run();
    assert!(
        harness
            .query_by_label("Baelor Left: a steel broadsword")
            .is_some()
    );
}

/// A custom window saved as a preset from its menu asks the app to keep it,
/// under the name typed; a preset saved before can be forgotten from the
/// list.
#[test]
fn a_custom_window_is_saved_as_a_preset_and_forgotten() {
    let mut harness = with_baelor();
    harness
        .get_by_label("Left: a steel broadsword")
        .click_secondary();
    harness.run();
    harness.get_by_label("Save as preset...").click();
    harness.run();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.run();
    harness.key_press(egui::Key::Backspace);
    harness.run();
    harness.key_press(egui::Key::Enter);
    harness.run();
    assert!(harness.state().asked.is_empty(), "a preset needs a name");
    typed(&mut harness, "Kit");
    harness.key_press(egui::Key::Enter);
    harness.run();
    let saved = harness.state().asked.iter().find_map(|asked| match asked {
        Asked::SavePreset(preset) => Some(preset.clone()),
        _ => None,
    });
    let saved = saved.expect("asked to keep it");
    assert_eq!(saved.name, "Kit");
    harness.state_mut().presets = {
        let mut library = crate::layout::Library::default();
        library.keep(saved);
        library
    };
    open_the_list(&mut harness);
    harness.get_by_label("PRESETS").click();
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Forget")
        .click();
    harness.run();
    assert!(
        harness
            .state()
            .asked
            .contains(&Asked::ForgetPreset("Kit".to_owned()))
    );
}

/// A library whose file cannot be written says so in the list.
#[test]
fn presets_not_saved_say_so() {
    let mut harness = with_baelor();
    let blocked =
        std::env::temp_dir().join(format!("hydra-presets-blocked-{}", std::process::id()));
    std::fs::write(&blocked, "a file, not a folder").expect("written");
    let mut library = crate::layout::Library::load(Some(blocked.clone()));
    library.keep(crate::layout::Preset::hydras().remove(0));
    harness.state_mut().presets = library;
    open_the_list(&mut harness);
    assert!(
        harness
            .query_by_label_contains("Presets not saved")
            .is_some()
    );
    let _ = std::fs::remove_file(&blocked);
}

/// A compass added to a play window moves its character when clicked, as
/// if the direction were typed.
#[test]
fn a_compass_moves_its_character() {
    let mut harness = with_baelor();
    if let Some(layout) = harness.state_mut().play.layout.as_mut() {
        layout.add_widget(Widget::Compass, None);
    }
    harness.run();
    harness.get_by_role_and_label(Role::Button, "north").click();
    harness.run();
    assert!(
        harness
            .state()
            .asked
            .contains(&Asked::Send("north".to_owned()))
    );
}

/// A thought reaches the story while no widget shows thoughts; with a
/// Thoughts widget open, it is there, once, and not in the story.
#[test]
fn a_streams_widget_takes_its_lines_from_the_story() {
    let mut harness = with_baelor();
    crate::fixture::said(
        &mut harness.state_mut().story,
        "thoughts",
        "[General] anyone hunting?",
    );
    harness.run();
    assert_eq!(
        harness
            .query_all_by_label("[General] anyone hunting?")
            .count(),
        1,
        "in the story"
    );
    if let Some(layout) = harness.state_mut().play.layout.as_mut() {
        layout.add_widget(Widget::Stream("thoughts".to_owned()), None);
    }
    harness.run();
    assert!(holds(&harness, "Thoughts").is_some());
    assert_eq!(
        harness
            .query_all_by_label("[General] anyone hunting?")
            .count(),
        1,
        "in the Thoughts window alone"
    );
}

/// The list offers every stream the character has received, known by name
/// or not: one that comes with a position the game gives, too.
#[test]
fn the_list_offers_a_stream_the_character_received() {
    let mut harness = with_baelor();
    crate::fixture::said(&mut harness.state_mut().story, "mentor", "[Mentor] welcome");
    harness.run();
    open_the_list(&mut harness);
    search(&mut harness, "mentor");
    harness
        .get_by_role_and_label(Role::Button, "Mentor")
        .click();
    harness.run();
    assert!(matches!(
        holds(&harness, "Mentor"),
        Some(Holds::One(placed)) if placed.widget == Widget::Stream("mentor".to_owned())
    ));
    assert!(harness.query_by_label("[Mentor] welcome").is_some());
}

/// The list offers the streams the stream rules make, before a line has
/// come to one.
#[test]
fn the_list_offers_a_stream_the_rules_make() {
    let mut harness = with_baelor();
    harness.state_mut().streams = vec!["guild".to_owned()];
    harness.run();
    open_the_list(&mut harness);
    search(&mut harness, "guild");
    harness.get_by_role_and_label(Role::Button, "Guild").click();
    harness.run();
    assert!(matches!(
        holds(&harness, "Guild"),
        Some(Holds::One(placed)) if placed.widget == Widget::Stream("guild".to_owned())
    ));
}

/// A stream's menu has no Advanced entry: a stream is its character's
/// story, and never follows another.
#[test]
fn a_streams_menu_offers_no_following() {
    let mut harness = with_baelor();
    if let Some(layout) = harness.state_mut().play.layout.as_mut() {
        layout.add_widget(Widget::Stream("thoughts".to_owned()), None);
    }
    harness.run();
    harness.get_by_label("Nothing yet.").click_secondary();
    harness.run();
    assert!(harness.query_by_label("Remove").is_some(), "a menu");
    assert!(harness.query_by_label("Advanced").is_none());
}

/// A value of the game state is a widget from the list: picked by its
/// path, the room's id here, it is placed as a Field widget.
#[test]
fn a_value_of_the_game_state_is_picked_from_the_list() {
    let mut harness = harness();
    open_the_list(&mut harness);
    harness.get_by_label(super::menu::FIELD_FOLD).click();
    harness.run();
    // The picker's filter, as typing into it leaves it.
    let session = harness.state().play.session;
    let filter = Id::new(("play-field-pick", session)).with("pick-filter");
    harness
        .ctx
        .data_mut(|data| data.insert_temp(filter, "id:".to_owned()));
    harness.run();
    harness.run();
    // (below the categories: scrolled to first)
    harness
        .query_all_by_label_contains("room › id =")
        .next()
        .expect("the room's id, found by the filter")
        .scroll_to_me();
    harness.run();
    let found = harness
        .query_all_by_label_contains("room › id =")
        .next()
        .expect("the room's id, found by the filter");
    found.click();
    harness.run();
    let placed: Vec<Widget> = harness
        .state()
        .play
        .layout
        .as_ref()
        .expect("a layout")
        .placed()
        .into_iter()
        .map(|placed| placed.widget.clone())
        .collect();
    assert!(
        placed.contains(&Widget::Field(vec!["room".to_owned(), "id".to_owned()])),
        "{placed:?}"
    );
}

/// The rule a play window asked to bring to the Streams page, if it asked.
fn brought(harness: &Harness<'_, Scene>) -> Option<crate::stream_editor::Brought> {
    harness.state().asked.iter().find_map(|asked| match asked {
        Asked::StreamRule(brought) => Some((**brought).clone()),
        _ => None,
    })
}

/// A right-click on a line of the story offers to send the lines like it
/// to another stream, the player's own among them: picked, the rule made
/// from it -- the name the game linked and the number loosened, from main
/// -- is asked to be brought to the Streams page. A right-click on no line
/// offers none.
#[test]
fn a_story_line_right_clicked_is_sent_to_another_stream() {
    let mut harness = with_baelor();
    harness.state_mut().streams = vec!["noise".to_owned()];
    crate::fixture::heard(
        &mut harness.state_mut().story,
        "A <a exist=\"1\" noun=\"warg\">grey warg</a> howls 3 times.\n",
    );
    harness.run();
    harness.get_by_label("Injuries").click_secondary();
    harness.run();
    assert!(harness.query_by_label("Remove").is_some(), "a menu");
    assert!(
        harness
            .query_by_label("Send lines like this to...")
            .is_none(),
        "on no line"
    );
    harness
        .get_by_label("A grey warg howls 3 times.")
        .click_secondary();
    harness.run();
    harness.get_by_label("Send lines like this to...").click();
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "noise")
            .is_some(),
        "the player's own"
    );
    harness
        .get_by_role_and_label(Role::Button, "Ambients")
        .click();
    harness.run();
    let brought = brought(&harness).expect("a rule brought");
    assert_eq!(brought.line, "A grey warg howls 3 times.");
    assert_eq!(
        brought.rule.regex.as_deref(),
        Some(r"^.+? howls [\d,]+ times\.$")
    );
    assert_eq!(
        (brought.rule.from.as_deref(), brought.rule.to.as_str()),
        (Some("main"), "ambients")
    );
    assert!(
        harness.query_by_label("Send lines like this to:").is_none(),
        "the menu closed"
    );
}

/// A line of a stream's widget may be one a rule put there: the rule made
/// from it takes the lines like it from any stream, and is not offered the
/// stream it is shown in.
#[test]
fn a_streams_line_right_clicked_is_taken_from_any_stream() {
    let mut harness = with_baelor();
    if let Some(layout) = harness.state_mut().play.layout.as_mut() {
        layout.add_widget(Widget::Stream("thoughts".to_owned()), None);
    }
    crate::fixture::said(
        &mut harness.state_mut().story,
        "thoughts",
        "[General] anyone hunting?",
    );
    harness.run();
    harness
        .get_by_label("[General] anyone hunting?")
        .click_secondary();
    harness.run();
    harness.get_by_label("Send lines like this to...").click();
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Thoughts")
            .is_none(),
        "its own"
    );
    harness
        .get_by_role_and_label(Role::Button, "Speech")
        .click();
    harness.run();
    let brought = brought(&harness).expect("a rule brought");
    assert_eq!(
        (brought.rule.from, brought.rule.to.as_str()),
        (None, "speech")
    );
}

/// The combat stream's menu says whether fights stay in the story too, and
/// a click asks for the other.
#[test]
fn the_combat_menu_keeps_or_moves_fights() {
    let mut harness = with_baelor();
    if let Some(layout) = harness.state_mut().play.layout.as_mut() {
        layout.add_widget(Widget::Stream("combat".to_owned()), None);
    }
    harness.run();
    harness.get_by_label("Combat").click_secondary();
    harness.run();
    // Ticked, as the rules keep them: a click asks to move them.
    harness.get_by_label("Keep fights in the story").click();
    harness.run();
    assert!(
        harness
            .state()
            .asked
            .iter()
            .any(|asked| matches!(asked, Asked::KeepCombat(false))),
        "asked to move them"
    );
}

/// Another stream's menu has no such check.
#[test]
fn only_the_combat_menu_keeps_fights() {
    let mut harness = with_baelor();
    if let Some(layout) = harness.state_mut().play.layout.as_mut() {
        layout.add_widget(Widget::Stream("thoughts".to_owned()), None);
    }
    harness.run();
    harness.get_by_label("Thoughts").click_secondary();
    harness.run();
    assert!(harness.query_by_label("Keep fights in the story").is_none());
}
