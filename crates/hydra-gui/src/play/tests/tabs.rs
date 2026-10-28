//! Tab stacks, as a player uses and makes them.

use super::*;
use crate::layout::Holds;
use crate::widget::Widget;
use egui::accesskit::Role;

/// Press at `from`, move to `to` frame by frame, and let go.
fn drag(harness: &mut Harness<'_, Scene>, from: egui::Pos2, to: egui::Pos2) {
    harness.hover_at(from);
    harness.step();
    harness.drag_at(from);
    harness.step();
    for step in 1..=4u8 {
        harness.hover_at(from + (to - from) * (f32::from(step) / 4.0));
        harness.step();
    }
    harness.drop_at(to);
    harness.step();
    harness.step();
}

/// The tab stacks in the window titled `title`: each cell's widgets.
fn stacks(harness: &Harness<'_, Scene>, title: &str) -> Vec<Vec<Widget>> {
    let layout = harness.state().play.layout.as_ref().expect("laid out");
    match layout.titled(title).map(|holder| &holder.holds) {
        Some(Holds::Custom(custom)) => custom
            .cells
            .iter()
            .map(|cell| cell.tabs.iter().map(|tab| tab.widget.clone()).collect())
            .collect(),
        Some(Holds::One(placed)) => vec![vec![placed.widget.clone()]],
        None => Vec::new(),
    }
}

/// A Thoughts stream added to the play window as a window of its own; its
/// widget's id.
fn with_thoughts(harness: &mut Harness<'_, Scene>) -> u32 {
    harness.run();
    let Some(layout) = harness.state_mut().play.layout.as_mut() else {
        panic!("laid out");
    };
    let thoughts = layout.add_widget(Widget::Stream("thoughts".to_owned()), None);
    harness.run();
    thoughts
}

/// A play window whose Hydra window has Thoughts stacked on it, as a drop
/// on its title bar makes it.
fn stacked<'a>() -> Harness<'a, Scene> {
    let mut harness = harness();
    let thoughts = with_thoughts(&mut harness);
    if let Some(layout) = harness.state_mut().play.layout.as_mut() {
        let (window, _) = stack_of_layout(layout, thoughts);
        let hydra = layout
            .titled("Hydra")
            .map(crate::layout::Holder::rect)
            .expect("hydra");
        assert!(layout.join(
            window,
            hydra.min + egui::vec2(40.0, 10.0),
            &[],
            &crate::layout::Zones::default()
        ));
    }
    harness.run();
    harness.step();
    harness
}

/// A play window, arranging, with a custom window holding Hydra's messages
/// in one cell and Thoughts in another below it, apart. Arranging, each
/// cell's body is its overlay, named for its widgets: what a drag takes.
fn two_cells<'a>() -> Harness<'a, Scene> {
    let mut harness = harness();
    let thoughts = with_thoughts(&mut harness);
    harness.state_mut().play.arranging = true;
    harness.run();
    let custom = {
        let layout = harness.state_mut().play.layout.as_mut().expect("laid out");
        let custom = layout.new_custom();
        layout.set(
            custom,
            egui::Rect::from_min_size(egui::pos2(20.0, 0.0), egui::vec2(420.0, 600.0)),
        );
        custom
    };
    harness.run();
    harness.step();
    let layout = harness.state_mut().play.layout.as_mut().expect("laid out");
    let anywhere = [(
        custom,
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(4000.0, 4000.0)),
    )];
    let zones = crate::layout::Zones::default();
    let hydra = layout
        .titled("Hydra")
        .map(|holder| holder.id)
        .expect("hydra");
    assert!(layout.join(hydra, egui::pos2(10.0, 40.0), &anywhere, &zones));
    let (window, _) = stack_of_layout(layout, thoughts);
    assert!(layout.join(window, egui::pos2(10.0, 330.0), &anywhere, &zones));
    harness.run();
    harness.step();
    let all: Vec<(String, Vec<Vec<Widget>>)> = super::layout(&harness)
        .holders
        .iter()
        .map(|holder| {
            (
                holder.title().into_owned(),
                stacks(&harness, &holder.title()),
            )
        })
        .collect();
    assert_eq!(stacks(&harness, "Custom window").len(), 2, "{all:?}");
    harness
}

/// The window holding widget `placed` in `layout`, and its tabs' kinds.
fn stack_of_layout(layout: &crate::layout::Layout, placed: u32) -> (u32, Vec<Widget>) {
    layout
        .holders
        .iter()
        .find_map(|holder| match &holder.holds {
            Holds::One(one) => (one.id == placed).then(|| (holder.id, vec![one.widget.clone()])),
            Holds::Custom(custom) => custom
                .cells
                .iter()
                .find(|cell| cell.tabs.iter().any(|tab| tab.id == placed))
                .map(|cell| {
                    (
                        holder.id,
                        cell.tabs.iter().map(|tab| tab.widget.clone()).collect(),
                    )
                }),
        })
        .unwrap_or_default()
}

/// A tab stack shows one widget, a tab for each, and a click on a tab
/// shows its widget instead.
#[test]
fn a_tab_stack_shows_one_widget_and_a_click_switches() {
    let mut harness = stacked();
    assert_eq!(
        stacks(&harness, "Hydra"),
        [vec![Widget::Hydra, thoughts_stream()]]
    );
    assert!(harness.query_by_label(crate::fixture::TOLD).is_some());
    harness
        .get_by_role_and_label(Role::Button, "Thoughts")
        .click();
    harness.run();
    assert!(harness.query_by_label(crate::fixture::TOLD).is_none());
}

/// The tab clicked to show is kept with the layout: the character comes
/// back to it.
#[test]
fn the_tab_clicked_is_kept_with_the_layout() {
    let mut harness = stacked();
    let dir = std::env::temp_dir().join(format!("hydra-tab-kept-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the folder");
    harness.state_mut().play.layouts = Some(dir.clone());
    harness
        .get_by_role_and_label(Role::Button, "Thoughts")
        .click();
    harness.run();
    hydra_board::store::flush();
    let saved: Vec<String> = walk(&dir)
        .into_iter()
        .filter_map(|file| std::fs::read_to_string(file).ok())
        .collect();
    assert!(
        saved.iter().any(|text| text.contains("\"showing\": 1")),
        "{saved:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every file under `dir`.
fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            files.extend(walk(&path));
        } else {
            files.push(path);
        }
    }
    files
}

/// A tab not showing counts what its widget has said since it last showed,
/// and showing it reads it all.
#[test]
fn a_tab_not_showing_counts_what_came() {
    let mut harness = stacked();
    harness
        .get_by_role_and_label(Role::Button, "Thoughts")
        .click();
    harness.run();
    for said in ["Loot: a gold ring.", "Heal: nothing to heal."] {
        harness.state_mut().story.tell(said);
    }
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Hydra 2")
            .is_some()
    );
    harness
        .get_by_role_and_label(Role::Button, "Hydra 2")
        .click();
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Hydra")
            .is_some()
    );
    assert!(harness.query_by_label("Heal: nothing to heal.").is_some());
    // Read while it showed, so hidden again it counts only what comes after;
    // and showing, it counts nothing, not even for the frame a line came in.
    harness.state_mut().story.tell("Stop.");
    harness.step();
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Hydra")
            .is_some(),
        "a tab showing counts nothing"
    );
    harness
        .get_by_role_and_label(Role::Button, "Thoughts")
        .click();
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Hydra")
            .is_some(),
        "nothing new since it showed"
    );
}

/// A tab moved left, right or to the front changes its place in the strip
/// and nothing else; the tab showing stays the one showing.
#[test]
fn a_tab_moves_along_its_strip() {
    use crate::layout::Shift;
    let mut harness = stacked();
    let layout = harness.state_mut().play.layout.as_mut().expect("laid out");
    let thoughts = layout
        .placed()
        .into_iter()
        .find(|one| one.widget == thoughts_stream())
        .map(|one| one.id)
        .expect("thoughts");
    assert!(!layout.move_tab(thoughts, Shift::Right), "already last");
    assert!(layout.move_tab(thoughts, Shift::Left));
    assert!(layout.move_tab(thoughts, Shift::Right));
    assert!(layout.move_tab(thoughts, Shift::Front));
    harness.run();
    assert_eq!(
        stacks(&harness, "Hydra"),
        [vec![thoughts_stream(), Widget::Hydra]]
    );
    assert!(
        harness.query_by_label(crate::fixture::TOLD).is_some(),
        "Hydra still shows"
    );
}

/// A tab dragged along its strip and let go over another tab takes that
/// tab's place, with Arrange off and with it on.
#[test]
fn a_tab_dragged_along_its_strip_takes_the_place_it_is_let_go_over() {
    for arrange in [false, true] {
        let mut harness = stacked();
        harness.state_mut().play.arranging = arrange;
        harness.run();
        let thoughts = harness
            .get_by_role_and_label(Role::Button, "Thoughts")
            .rect();
        let hydra = harness.get_by_role_and_label(Role::Button, "Hydra").rect();
        drag(&mut harness, thoughts.center(), hydra.center());
        assert_eq!(
            stacks(&harness, "Hydra"),
            [vec![thoughts_stream(), Widget::Hydra]],
            "arranging: {arrange}"
        );
        assert!(
            harness.query_by_label(crate::fixture::TOLD).is_some(),
            "Hydra still shows, arranging: {arrange}"
        );
    }
}

/// A cell's tab bar runs along the side its page says: across the top,
/// the tabs side by side; down the left, one under another.
#[test]
fn a_cells_tab_bar_runs_along_the_side_its_page_says() {
    let mut harness = stacked();
    let rects = |harness: &Harness<'_, Scene>| {
        (
            harness.get_by_role_and_label(Role::Button, "Hydra").rect(),
            harness
                .get_by_role_and_label(Role::Button, "Thoughts")
                .rect(),
        )
    };
    let (hydra, thoughts) = rects(&harness);
    assert!((hydra.min.y - thoughts.min.y).abs() < 0.5, "side by side");
    assert!(hydra.max.x <= thoughts.min.x + 0.5, "Hydra first");
    let play = &mut harness.state_mut().play;
    let hydra_id = play
        .layout
        .as_ref()
        .and_then(|layout| {
            layout
                .placed()
                .into_iter()
                .find(|one| one.widget == Widget::Hydra)
                .map(|one| one.id)
        })
        .expect("hydra");
    play.widget_change(
        &crate::play::options::page_id(hydra_id),
        "tab_bar",
        Some("left"),
    )
    .expect("left");
    harness.run();
    let (hydra, injuries) = rects(&harness);
    assert!(
        (hydra.min.x - injuries.min.x).abs() < 0.5,
        "one under another"
    );
    assert!(hydra.max.y <= injuries.min.y + 0.5, "Hydra first");
    assert_eq!(
        layout(&harness).tab_bar(hydra_id),
        Some(crate::layout::Bar::Left)
    );
    assert!(
        harness.query_by_label(crate::fixture::TOLD).is_some(),
        "Hydra still shows beside the strip"
    );
}

/// A cell's tabs are as tall as its page says, for every tab in the cell,
/// their text drawn smaller where it would not fit; unset, the theme's.
#[test]
fn a_cells_tabs_are_as_tall_as_its_page_says() {
    let mut harness = stacked();
    let tab = |harness: &Harness<'_, Scene>, name: &str| {
        harness.get_by_role_and_label(Role::Button, name).rect()
    };
    let before = tab(&harness, "Thoughts").height();
    let hydra_id = layout(&harness)
        .placed()
        .into_iter()
        .find(|one| one.widget == Widget::Hydra)
        .map(|one| one.id)
        .expect("hydra");
    let page = crate::play::options::page_id(hydra_id);
    let set = |harness: &mut Harness<'_, Scene>, to: Option<&str>| {
        harness
            .state_mut()
            .play
            .widget_change(&page, "tab_height", to)
            .expect("set");
        harness.run();
    };
    set(&mut harness, Some("12"));
    assert_eq!(layout(&harness).tab_height(hydra_id), Some(12));
    for name in ["Hydra", "Thoughts"] {
        let rect = tab(&harness, name);
        assert!((rect.height() - 12.0).abs() < 0.5, "{name}: {rect:?}");
    }
    assert!(
        harness.query_by_label(crate::fixture::TOLD).is_some(),
        "Hydra still shows under its strip"
    );
    let wrong = harness
        .state_mut()
        .play
        .widget_change(&page, "tab_height", Some("200"));
    assert!(wrong.is_err(), "too tall");
    set(&mut harness, None);
    assert_eq!(layout(&harness).tab_height(hydra_id), None);
    assert!(
        (tab(&harness, "Thoughts").height() - before).abs() < 0.5,
        "the theme's"
    );
}

/// A tab is called what its page says, and a quiet one marks nothing.
#[test]
fn a_tab_is_named_and_quieted_from_its_page() {
    let mut harness = stacked();
    harness
        .get_by_role_and_label(Role::Button, "Thoughts")
        .click();
    harness.run();
    let play = &mut harness.state_mut().play;
    let hydra = play
        .layout
        .as_ref()
        .and_then(|layout| {
            layout
                .placed()
                .into_iter()
                .find(|one| one.widget == Widget::Hydra)
                .map(|one| one.id)
        })
        .expect("hydra");
    play.widget_change(
        &crate::play::options::page_id(hydra),
        "tab_title",
        Some("Notes"),
    )
    .expect("titled");
    harness.run();
    harness.state_mut().story.tell("Loot: a gold ring.");
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Notes 1")
            .is_some(),
        "named, and counting"
    );
    let play = &mut harness.state_mut().play;
    play.widget_change(
        &crate::play::options::page_id(hydra),
        "tab_quiet",
        Some("on"),
    )
    .expect("quiet");
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Notes")
            .is_some(),
        "quiet"
    );
    assert!(harness.state().play.unread_tabs.is_empty(), "passed by");
}

/// With Arrange on, a standalone window carried onto another's title bar
/// stacks with it; with it off, it does not.
#[test]
fn a_window_carried_onto_a_title_stacks_only_when_arranging() {
    for arrange in [false, true] {
        let mut harness = harness();
        with_thoughts(&mut harness);
        harness.state_mut().play.arranging = arrange;
        harness.run();
        let thoughts = harness.get_by_label("Thoughts").rect();
        let hydra = harness.get_by_label("Hydra").rect();
        drag(
            &mut harness,
            egui::pos2(thoughts.center().x, thoughts.min.y + 12.0),
            egui::pos2(hydra.center().x, hydra.min.y + 12.0),
        );
        let stacked = stacks(&harness, "Hydra") == [vec![Widget::Hydra, thoughts_stream()]];
        assert_eq!(stacked, arrange, "arranging: {arrange}");
    }
}

/// Only streams stack: Injuries carried onto Hydra's title bar, arranging,
/// stays a window of its own.
#[test]
fn a_window_that_is_no_stream_never_stacks_on_a_title() {
    let mut harness = harness();
    harness.run();
    harness.state_mut().play.arranging = true;
    harness.run();
    let injuries = harness.get_by_label("Injuries").rect();
    let hydra = harness.get_by_label("Hydra").rect();
    drag(
        &mut harness,
        egui::pos2(injuries.center().x, injuries.min.y + 12.0),
        egui::pos2(hydra.center().x, hydra.min.y + 12.0),
    );
    assert_eq!(stacks(&harness, "Hydra"), [vec![Widget::Hydra]]);
    assert!(
        layout(&harness).titled("Injuries").is_some(),
        "its own still"
    );
}

/// The Thoughts stream, as a widget.
fn thoughts_stream() -> Widget {
    Widget::Stream("thoughts".to_owned())
}

/// With Arrange on, one tab dragged out of its stack onto the middle of a
/// list in another custom window lands in a cell of its own there, never
/// stacked on the list; the rest of its own stack stays.
#[test]
fn a_tab_dragged_onto_a_list_lands_beside_it_never_stacked() {
    let mut harness = stacked();
    harness.state_mut().play.arranging = true;
    harness.run();
    let tab = harness
        .get_by_role_and_label(Role::Button, "Thoughts")
        .rect();
    let creatures = harness.get_by_label("Targets").rect();
    drag(&mut harness, tab.center(), creatures.center());
    assert_eq!(stacks(&harness, "Hydra"), [vec![Widget::Hydra]]);
    let room = stacks(&harness, "Room");
    assert!(room.contains(&vec![thoughts_stream()]), "{room:?}");
    assert!(
        !room.contains(&vec![Widget::Creatures, thoughts_stream()]),
        "{room:?}"
    );
}

/// With Arrange on, a cell of a stream moved onto the middle of another
/// stream's cell in its own window joins that cell's stack; a list moved
/// onto a list does not.
#[test]
fn a_cell_moved_onto_a_streams_middle_stacks_and_a_list_never() {
    let mut harness = two_cells();
    let thoughts = harness.get_by_label("Thoughts").rect();
    let hydra = harness.get_by_label("Hydra").rect();
    drag(&mut harness, thoughts.center(), hydra.center());
    assert_eq!(
        stacks(&harness, "Custom window"),
        [vec![Widget::Hydra, thoughts_stream()]]
    );

    let mut plain = super::harness();
    plain.run();
    plain.state_mut().play.arranging = true;
    plain.run();
    let objects = plain.get_by_label("Objects").rect();
    let creatures = plain.get_by_label("Targets").rect();
    drag(&mut plain, objects.center(), creatures.center());
    let room = stacks(&plain, "Room");
    assert!(
        !room.contains(&vec![Widget::Creatures, Widget::Objects]),
        "{room:?}"
    );
    assert!(room.contains(&vec![Widget::Creatures]), "{room:?}");
    assert!(room.contains(&vec![Widget::Objects]), "{room:?}");
}

/// A widget first seen as a tab not showing counts from then, not from the
/// start of the story; once shown, it is read.
#[test]
fn a_tab_first_seen_hidden_counts_from_then() {
    let story = crate::fixture::story();
    let seen = crate::widget::Seen {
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
    let hydra = crate::layout::Placed {
        id: 7,
        widget: Widget::Hydra,
    };
    let mut read = std::collections::HashMap::new();
    assert_eq!(super::super::draw::unread(&mut read, &hydra, &seen), None);
    assert_eq!(read.get(&7), Some(&story.told));
}

/// With Arrange on, a tab still switches on a click.
#[test]
fn a_tab_switches_while_arranging() {
    let mut harness = stacked();
    harness.state_mut().play.arranging = true;
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Thoughts")
        .click();
    harness.run();
    assert!(
        harness.query_by_label(crate::fixture::TOLD).is_none(),
        "the Thoughts tab shows, Hydra's does not"
    );
}

/// Hydra's messages and a Thoughts window stacked in one cell, Hydra's
/// showing: the Thoughts tab, by its placed id.
fn hydra_and_thoughts(harness: &mut Harness<'_, Scene>) -> u32 {
    let thoughts = with_thoughts(harness);
    if let Some(layout) = harness.state_mut().play.layout.as_mut() {
        let (window, _) = stack_of_layout(layout, thoughts);
        let hydra = layout
            .titled("Hydra")
            .map(crate::layout::Holder::rect)
            .expect("hydra");
        assert!(layout.join(
            window,
            hydra.min + egui::vec2(40.0, 10.0),
            &[],
            &crate::layout::Zones::default()
        ));
    }
    harness.run();
    thoughts
}

/// A tab stack as drawn: Hydra's messages showing, and the Thoughts tab,
/// each tab boxed as the theme draws tabs unless a cell says.
#[test]
fn a_tab_stack_as_drawn() {
    let mut scene = Scene::new();
    scene.snapshot.state.roundtime_ends = None;
    let mut harness = Harness::builder()
        .with_size((1000.0, 700.0))
        .renderer(crate::test_gpu::renderer())
        .build_ui_state(|ui, scene: &mut Scene| scene.draw(ui), scene);
    harness.run();
    hydra_and_thoughts(&mut harness);
    harness.step();
    crate::fixture::picture(&mut harness, "tabs");
}

/// A cell's tab look is the cell's, set on any of its tabs' pages: a look
/// of its own, refused for one that is none, and back to the theme's.
#[test]
fn a_cells_tab_look_is_set_on_a_tabs_page() {
    let mut harness = harness();
    harness.run();
    let thoughts = hydra_and_thoughts(&mut harness);
    let page = options::page_id(thoughts);
    let play = &mut harness.state_mut().play;
    let look = |play: &Play| {
        play.layout
            .as_ref()
            .and_then(|layout| layout.tab_look(thoughts))
    };
    assert_eq!(look(play), None, "the theme's");
    play.widget_change(&page, "tab_look", Some("filled"))
        .expect("set");
    assert_eq!(look(play), Some(hydra_ui::theme::TabStyle::Filled));
    assert!(
        play.widget_change(&page, "tab_look", Some("round"))
            .is_err()
    );
    assert_eq!(look(play), Some(hydra_ui::theme::TabStyle::Filled), "kept");
    play.widget_change(&page, "tab_look", Some("theme"))
        .expect("back");
    assert_eq!(look(play), None);
}

/// While a cell is carried over the middle of another, the other lights up:
/// let go there, they stack.
#[test]
fn the_cell_it_would_stack_onto_lights_up() {
    let mut harness = two_cells();
    let thoughts = harness.get_by_label("Thoughts").rect().center();
    let hydra = harness.get_by_label("Hydra").rect().center();
    harness.hover_at(thoughts);
    harness.step();
    harness.drag_at(thoughts);
    harness.step();
    for step in 1..=4u8 {
        harness.hover_at(thoughts + (hydra - thoughts) * (f32::from(step) / 4.0));
        harness.step();
    }
    crate::fixture::picture(&mut harness, "stack");
    harness.drop_at(hydra);
    harness.step();
}

/// With Arrange on, a tab let go on empty space in its own window takes a
/// cell of its own there, leaving the rest of its stack.
#[test]
fn a_tab_let_go_on_empty_space_takes_a_cell_of_its_own() {
    let mut harness = two_cells();
    let thoughts = harness.get_by_label("Thoughts").rect().center();
    let hydra = harness.get_by_label("Hydra").rect().center();
    drag(&mut harness, thoughts, hydra);
    assert_eq!(
        stacks(&harness, "Custom window"),
        [vec![Widget::Hydra, thoughts_stream()]]
    );
    // Where Thoughts was is empty now; its tab goes back there.
    let tab = harness
        .get_by_role_and_label(Role::Button, "Thoughts")
        .rect();
    drag(&mut harness, tab.center(), thoughts);
    let custom = stacks(&harness, "Custom window");
    assert!(custom.contains(&vec![Widget::Hydra]), "{custom:?}");
    assert!(custom.contains(&vec![thoughts_stream()]), "{custom:?}");
}

/// The window holding widget `placed`, and its tabs' kinds when it is a
/// custom window of one cell.
fn stack_of(harness: &Harness<'_, Scene>, placed: u32) -> (u32, Vec<Widget>) {
    layout(harness)
        .holders
        .iter()
        .find_map(|holder| match &holder.holds {
            Holds::One(one) => (one.id == placed).then(|| (holder.id, vec![one.widget.clone()])),
            Holds::Custom(custom) => custom
                .cells
                .iter()
                .find(|cell| cell.tabs.iter().any(|tab| tab.id == placed))
                .map(|cell| {
                    (
                        holder.id,
                        cell.tabs.iter().map(|tab| tab.widget.clone()).collect(),
                    )
                }),
        })
        .unwrap_or_default()
}

/// A tab is added beside a stream from its right-click: a lone stream
/// becomes a custom window of the two where it stood, named for the first
/// as a drag names it, the new one showing; another joins the stack; Remove
/// takes one tab. What is offered is the stream's own group, less what is beside it.
#[test]
fn a_tab_is_added_and_removed_from_the_menu() {
    let stream = |id: &str| Widget::Stream(id.to_owned());
    let mut harness = harness();
    harness.run();
    let Some(laid) = &mut harness.state_mut().play.layout else {
        panic!("laid out");
    };
    let thoughts = laid.add_widget(stream("thoughts"), None);
    harness.run();
    let (window, _) = stack_of(&harness, thoughts);
    let stood = layout(&harness)
        .holder(window)
        .map(crate::layout::Holder::rect);
    let add = |harness: &mut Harness<'_, Scene>, kind: &str| {
        harness.get_by_label("Nothing yet.").click_secondary();
        harness.run();
        harness.get_by_label("Add a tab...").click();
        harness.run();
        harness.get_by_label(kind).click();
        harness.run();
    };
    add(&mut harness, "Speech");
    assert_eq!(
        stack_of(&harness, thoughts),
        (window, vec![stream("thoughts"), stream("speech")])
    );
    let showing = match layout(&harness).holder(window).map(|holder| &holder.holds) {
        Some(Holds::Custom(custom)) => custom.cells.first().map(|cell| cell.showing),
        _ => None,
    };
    assert_eq!(showing, Some(1), "the new one showing");
    let holder = layout(&harness).holder(window);
    assert_eq!(
        holder.map(crate::layout::Holder::rect),
        stood,
        "where it stood"
    );
    assert_eq!(
        holder.map(|holder| holder.title().into_owned()).as_deref(),
        Some("Thoughts"),
        "as a drag names it"
    );
    let offered = crate::play::menu::tab_kinds(
        layout(&harness),
        window,
        (thoughts, &stream("thoughts")),
        &[],
    );
    assert!(offered.contains(&Widget::Story) && offered.contains(&stream("death")));
    assert!(
        !offered.contains(&stream("thoughts")) && !offered.contains(&stream("speech")),
        "not what is beside it: {offered:?}"
    );
    assert!(!offered.contains(&Widget::Health), "its own group only");

    add(&mut harness, "Deaths");
    assert_eq!(
        stack_of(&harness, thoughts).1,
        [stream("thoughts"), stream("speech"), stream("death")]
    );
    harness.get_by_label("Nothing yet.").click_secondary();
    harness.run();
    harness.get_by_label("Remove").click();
    harness.run();
    assert_eq!(
        stack_of(&harness, thoughts).1,
        [stream("thoughts"), stream("speech")],
        "the tab showing, taken"
    );
    if let Some(laid) = &mut harness.state_mut().play.layout {
        laid.follow(thoughts, Some("Baelor".to_owned()));
    }
    let offered = crate::play::menu::tab_kinds(
        layout(&harness),
        window,
        (thoughts, &stream("thoughts")),
        &[],
    );
    assert!(
        !offered.contains(&Widget::Story),
        "no story beside another character's widget"
    );
}

/// Hydra's messages may be a tab beside a stream, and a stream beside them,
/// as may the hunt windows; a bar may not.
#[test]
fn hydra_is_a_tab_beside_a_stream() {
    let mut harness = harness();
    harness.run();
    let Some(laid) = &mut harness.state_mut().play.layout else {
        panic!("laid out");
    };
    let thoughts = laid.add_widget(Widget::Stream("thoughts".to_owned()), None);
    harness.run();
    let (window, _) = stack_of(&harness, thoughts);
    let stream = Widget::Stream("thoughts".to_owned());
    let beside = crate::play::menu::tab_kinds(layout(&harness), window, (thoughts, &stream), &[]);
    assert!(beside.contains(&Widget::Hydra), "{beside:?}");
    assert!(!beside.contains(&Widget::Health), "{beside:?}");
    assert_eq!(Widget::Hydra.kin(), stream.kin());
}

/// The tab keys turn the stack of the window in use, round, and the one
/// they show is in use; the unread key shows a tab not showing with lines
/// unread.
#[test]
fn the_tab_keys_turn_the_stack_in_use() {
    use crate::keys::Action;
    let mut harness = stacked();
    let tab = |harness: &Harness<'_, Scene>, widget: &Widget| {
        let layout = harness.state().play.layout.as_ref()?;
        layout
            .placed()
            .into_iter()
            .find(|placed| placed.widget == *widget)
            .map(|placed| placed.id)
    };
    let (hydra, injuries) = (
        tab(&harness, &Widget::Hydra),
        tab(&harness, &thoughts_stream()),
    );
    harness.state_mut().play.in_use = hydra;
    let context = harness.ctx.clone();
    let turn = |harness: &mut Harness<'_, Scene>, action| {
        assert_eq!(harness.state_mut().play.act(&context, action), None);
        harness.run();
        harness.state().play.in_use()
    };
    assert_eq!(turn(&mut harness, Action::NextTab), injuries);
    assert!(
        harness.query_by_label(crate::fixture::TOLD).is_none(),
        "turned"
    );
    assert_eq!(turn(&mut harness, Action::NextTab), hydra, "round");
    assert_eq!(turn(&mut harness, Action::PreviousTab), injuries);
    assert_eq!(
        turn(&mut harness, Action::NextUnreadTab),
        injuries,
        "nothing unread: no change"
    );
    harness.state_mut().story.tell("Something new.");
    harness.run();
    assert_eq!(turn(&mut harness, Action::NextUnreadTab), hydra);
    assert!(harness.query_by_label("Something new.").is_some());
}
