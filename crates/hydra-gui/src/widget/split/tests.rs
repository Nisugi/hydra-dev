//! The split as a player meets it, read from what it keeps: both panes
//! draw every line, so which pane shows a line is a matter of offsets, not
//! of which labels exist.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

use crate::fixture::said;

use super::Split;
use crate::widget::{Chosen, Drawn, Seen, Widget};
use hydra_ui::story::{MAX_STORY, Story};

/// A story widget 300 points tall over a story of `lines` lines.
fn story_of<'a>(lines: usize) -> Harness<'a, Story> {
    let mut story = Story::default();
    for n in 0..lines {
        said(&mut story, "", &format!("line {n}"));
    }
    let mut harness = Harness::builder().with_size((400.0, 300.0)).build_ui_state(
        |ui, story: &mut Story| {
            let seen = Seen {
                snapshot: None,
                story,
                who: None,
                open: &[],
                tags: None,
                minimap: None,
                travel: None,
                notes: None,
                trainer: None,
                hydra: true,
            };
            let _ = Widget::Story.draw_with(ui, &seen, egui::Id::new("s"), &Chosen::default());
        },
        story,
    );
    harness.run();
    harness
}

/// What the story widget's split keeps.
fn split(harness: &Harness<'_, Story>) -> Split {
    let id = egui::Id::new("s").with("story").with("split");
    harness
        .ctx
        .data(|data| data.get_temp::<Split>(id))
        .unwrap_or_default()
}

/// Whether the line saying `text` is drawn between `top` and `bottom` on
/// the screen: a pane shows it, not only lays it out out of sight.
fn in_sight(harness: &Harness<'_, Story>, text: &str, (top, bottom): (f32, f32)) -> bool {
    harness
        .query_all_by_label(text)
        .any(|node| node.rect().min.y >= top && node.rect().max.y <= bottom)
}

/// The wheel turned `by` points over the widget: back, to older lines,
/// when positive.
fn wheel(harness: &mut Harness<'_, Story>, by: f32) {
    wheel_at(harness, egui::pos2(200.0, 100.0), by);
}

/// The wheel turned `by` points with the pointer `at`.
fn wheel_at(harness: &mut Harness<'_, Story>, at: egui::Pos2, by: f32) {
    harness.hover_at(at);
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, by),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    });
    // Enough frames for egui's smooth scrolling to play the turn out.
    harness.run_steps(60);
}

/// One pane until the player scrolls back; then two, with the separator's
/// button, the top where the player left it and holding still as lines
/// come in.
#[test]
fn scrolling_back_splits_and_the_top_holds_still() {
    let mut harness = story_of(80);
    assert!(!split(&harness).open, "one pane");
    assert!(harness.query_by_label("⬇ Newest").is_none());
    wheel(&mut harness, 600.0);
    let opened = split(&harness);
    assert!(opened.open, "split");
    let bar = harness.get_by_label("⬇ Newest").rect();
    assert!(
        in_sight(&harness, "line 79", (bar.max.y, 300.0)),
        "the bottom shows the newest"
    );
    for n in 80..90 {
        said(harness.state_mut(), "", &format!("line {n}"));
    }
    harness.run();
    let now = split(&harness);
    assert!(now.open, "still split");
    assert!(
        (now.offset - opened.offset).abs() < 0.5,
        "the top held still: {} -> {}",
        opened.offset,
        now.offset
    );
}

/// With the story full, a new line drops the oldest and the rest move up;
/// the top moves with them by exactly the height of the lines gone, so it
/// stays on its lines.
#[test]
fn the_top_holds_its_lines_as_old_ones_go() {
    let mut harness = story_of(MAX_STORY);
    wheel(&mut harness, 900.0);
    let opened = split(&harness);
    assert!(opened.open);
    let five = opened.ys.get(5).copied().expect("lines marked");
    assert!(five > 0.0);
    for n in MAX_STORY..MAX_STORY + 5 {
        said(harness.state_mut(), "", &format!("line {n}"));
    }
    harness.run();
    assert_eq!(harness.state().dropped, 5, "five went");
    let now = split(&harness);
    assert!(
        (now.offset - (opened.offset - five)).abs() < 0.5,
        "moved up by the five lines' height, {five}: {} -> {}",
        opened.offset,
        now.offset
    );
}

/// Where the line saying `text` ends on the screen.
fn bottom_of(harness: &Harness<'_, Story>, text: &str) -> f32 {
    harness.get_by_label(text).rect().max.y
}

/// Stuck to the newest line, the story is drawn at its newest in the very
/// frame a line comes or goes: a line that draws nothing while it drops the
/// oldest leaves no blank under the newest, and a new line is in sight at
/// once, not a frame later.
#[test]
fn the_newest_line_holds_the_bottom_in_the_frame_lines_come() {
    let mut harness = story_of(MAX_STORY);
    let bottom = bottom_of(&harness, "line 999");
    // Hydra's own line, which a story beside a Hydra widget leaves out.
    harness.state_mut().tell("not drawn here");
    harness.step();
    assert_eq!(harness.state().dropped, 1, "the oldest went");
    assert!(
        (bottom_of(&harness, "line 999") - bottom).abs() < 0.5,
        "the newest line stayed at the bottom: {bottom} -> {}",
        bottom_of(&harness, "line 999")
    );

    let mut harness = story_of(60);
    let bottom = bottom_of(&harness, "line 59");
    said(harness.state_mut(), "", "line 60");
    harness.step();
    assert!(
        (bottom_of(&harness, "line 60") - bottom).abs() < 0.5,
        "the new line is at the bottom in its first frame"
    );
}

/// The wheel over the bottom pane scrolls the top as over the top: where
/// the pointer is does not matter.
#[test]
fn the_wheel_below_the_separator_scrolls_the_top() {
    let mut harness = story_of(200);
    wheel(&mut harness, 600.0);
    let opened = split(&harness);
    assert!(opened.open);
    let bar = harness.get_by_label("⬇ Newest").rect();
    wheel_at(&mut harness, egui::pos2(200.0, bar.max.y + 30.0), 300.0);
    let now = split(&harness);
    assert!(now.open, "still split");
    assert!(
        now.offset < opened.offset - 200.0,
        "the top went back: {} -> {}",
        opened.offset,
        now.offset
    );
    wheel_at(&mut harness, egui::pos2(200.0, bar.max.y + 30.0), -50_000.0);
    assert!(!split(&harness).open, "and down to the newest, one pane");
}

/// The separator dragged down gives the top more; its button goes back to
/// one pane at the newest line, which stays one pane.
#[test]
fn the_separator_drags_and_its_button_goes_back() {
    let mut harness = story_of(80);
    wheel(&mut harness, 600.0);
    let before = split(&harness).share;
    let bar = harness.get_by_label("⬇ Newest").rect();
    // On the separator, clear of its button.
    let grip = egui::pos2(bar.min.x - 40.0, bar.center().y);
    harness.hover_at(grip);
    harness.run();
    harness.drag_at(grip);
    harness.run();
    harness.hover_at(grip + egui::vec2(0.0, 40.0));
    harness.run();
    harness.drop_at(grip + egui::vec2(0.0, 40.0));
    harness.run();
    let after = split(&harness).share;
    assert!(after > before + 0.1, "{before} -> {after}");

    harness.get_by_label("⬇ Newest").click();
    harness.run();
    harness.run();
    assert!(!split(&harness).open, "one pane");
    assert!(
        in_sight(&harness, "line 79", (0.0, 300.0)),
        "at the newest, not scrolled past it"
    );
    said(harness.state_mut(), "", "line 80");
    harness.run();
    assert!(!split(&harness).open, "and it stays one, at the newest");
}

/// Scrolled back down to the newest line, the top closes the split.
#[test]
fn the_top_scrolled_to_the_newest_closes_the_split() {
    let mut harness = story_of(80);
    wheel(&mut harness, 600.0);
    assert!(split(&harness).open);
    wheel(&mut harness, -5_000.0);
    assert!(!split(&harness).open, "one pane again");
}

/// The split as a player sees it, rendered and compared with the committed
/// image.
#[test]
fn the_split_as_drawn() {
    let mut story = Story::default();
    for n in 0..80 {
        said(&mut story, "", &format!("line {n}"));
    }
    let mut harness = Harness::builder()
        .with_size((400.0, 300.0))
        .renderer(crate::test_gpu::renderer())
        .build_ui_state(
            |ui, story: &mut Story| {
                let seen = Seen {
                    snapshot: None,
                    story,
                    who: None,
                    open: &[],
                    tags: None,
                    minimap: None,
                    travel: None,
                    notes: None,
                    trainer: None,
                    hydra: true,
                };
                let _ = Widget::Story.draw_with(ui, &seen, egui::Id::new("s"), &Chosen::default());
            },
            story,
        );
    harness.run();
    wheel(&mut harness, 600.0);
    crate::fixture::picture(&mut harness, "split");
}

/// A key asked of the widget by its id, and the frames it takes.
fn keyed(harness: &mut Harness<'_, Story>, scroll: super::Scroll) {
    super::ask(&harness.ctx, egui::Id::new("s"), scroll);
    harness.run();
    harness.run();
}

/// A key back a page splits as the wheel does, the top a page above the
/// newest; a line back from there is a line higher; to the top is the
/// oldest line; forward pages to the newest close the split, and so does
/// the key to the newest.
#[test]
fn keys_scroll_the_split() {
    use super::Scroll;
    let mut harness = story_of(80);
    let end = split(&harness).end;
    assert!(end > 0.0, "more lines than fit");
    keyed(&mut harness, Scroll::PageUp);
    let paged = split(&harness);
    assert!(paged.open, "split");
    assert!(
        paged.offset < end - 100.0 && paged.offset > 0.0,
        "a page back: {} of {end}",
        paged.offset
    );
    keyed(&mut harness, Scroll::LineUp);
    let lined = split(&harness).offset;
    assert!(
        lined < paged.offset && lined > paged.offset - 40.0,
        "a line: {} -> {lined}",
        paged.offset
    );
    keyed(&mut harness, Scroll::Top);
    assert!(split(&harness).offset < 0.5, "the oldest line");
    assert!(harness.query_by_label("⬇ Newest").is_some());
    for _ in 0..20 {
        keyed(&mut harness, Scroll::PageDown);
    }
    assert!(!split(&harness).open, "paged to the newest: one pane");

    keyed(&mut harness, Scroll::LineUp);
    assert!(split(&harness).open, "a line back splits too");
    keyed(&mut harness, Scroll::Bottom);
    assert!(!split(&harness).open, "to the newest: one pane");
    keyed(&mut harness, Scroll::PageDown);
    assert!(!split(&harness).open, "at the newest, forward is nothing");
}

/// A widget that scrolls without splitting -- a list, the room -- takes the
/// same keys: a page, a line, the top and the bottom.
#[test]
fn keys_scroll_a_widget_that_does_not_split() {
    use super::Scroll;
    let mut harness = Harness::builder().with_size((300.0, 200.0)).build_ui_state(
        |ui, offset: &mut (f32, f32)| {
            let scroll = super::asked(ui, egui::Id::new("list"));
            let shown = egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    super::keyed(ui, scroll, |ui| {
                        for n in 0..100 {
                            ui.label(format!("item {n}"));
                        }
                    });
                });
            *offset = (shown.state.offset.y, super::newest(&shown));
        },
        (0.0, 0.0),
    );
    harness.run();
    let key = |harness: &mut Harness<'_, (f32, f32)>, scroll| {
        super::ask(&harness.ctx, egui::Id::new("list"), scroll);
        harness.run_steps(30);
        harness.state().0
    };
    let paged = key(&mut harness, Scroll::PageDown);
    assert!(paged > 100.0, "a page down: {paged}");
    let lined = key(&mut harness, Scroll::LineUp);
    assert!(
        lined < paged && lined > paged - 40.0,
        "a line up: {paged} -> {lined}"
    );
    let bottom = key(&mut harness, Scroll::Bottom);
    assert!(
        (bottom - harness.state().1).abs() < 0.5,
        "the bottom: {bottom}"
    );
    assert!(key(&mut harness, Scroll::Top) < 0.5, "back at the top");
}

/// From one pane, the key to the oldest line splits, the top at the oldest.
#[test]
fn the_key_to_the_top_splits() {
    let mut harness = story_of(80);
    keyed(&mut harness, super::Scroll::Top);
    let split = split(&harness);
    assert!(split.open && split.offset < 0.5, "{}", split.offset);
}

/// A widget of the catalog that scrolls, the Room, takes the key asked of
/// it as it is drawn.
#[test]
fn a_catalog_widget_takes_its_key() {
    let mut harness = Harness::builder().with_size((300.0, 200.0)).build_ui_state(
        |ui, story: &mut Story| {
            let seen = Seen {
                snapshot: None,
                story,
                who: None,
                open: &[],
                tags: None,
                minimap: None,
                travel: None,
                notes: None,
                trainer: None,
                hydra: true,
            };
            let _ = Widget::Room.draw_with(ui, &seen, egui::Id::new("r"), &Chosen::default());
        },
        Story::default(),
    );
    harness.run();
    super::ask(&harness.ctx, egui::Id::new("r"), super::Scroll::PageUp);
    harness.run();
    let left = harness
        .ctx
        .data(|data| data.get_temp::<super::Scroll>(egui::Id::new("r").with(super::ASKED)));
    assert_eq!(left, None, "taken");
}

/// A line selected stays the line selected as new lines drop old ones, and
/// Ctrl+C copies it: text coming in does not change which lines are
/// selected, and a selection can be copied.
#[test]
fn a_selection_holds_its_line_as_old_ones_go() {
    let mut harness = story_of(MAX_STORY);
    let chosen = format!("line {}", MAX_STORY - 4);
    let rect = harness.get_by_label(&chosen).rect();
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let (from, to) = (rect.left_center(), rect.right_center());
    harness.hover_at(from);
    harness.step();
    harness.event(button(from, true));
    harness.step();
    for step in 1..=4u8 {
        harness.hover_at(from + (to - from) * (f32::from(step) / 4.0));
        harness.step();
    }
    harness.event(button(to, false));
    harness.step();
    for n in MAX_STORY..MAX_STORY + 2 {
        said(harness.state_mut(), "", &format!("line {n}"));
    }
    harness.run();
    assert_eq!(harness.state().dropped, 2, "two went");
    harness.event(egui::Event::Copy);
    harness.step();
    let copied: Vec<String> = harness
        .output()
        .platform_output
        .commands
        .iter()
        .filter_map(|command| match command {
            egui::OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(copied, [chosen]);
}

/// What a Copy now puts on the clipboard.
fn copied(harness: &mut Harness<'_, Story>) -> String {
    harness.event(egui::Event::Copy);
    harness.step();
    harness
        .output()
        .platform_output
        .commands
        .iter()
        .filter_map(|command| match command {
            egui::OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// A selection dragged above the widget and held scrolls it back, splitting
/// it as the wheel does, and goes on over the lines that come into sight;
/// held below, the top comes forward to the newest line and one pane again.
#[test]
fn a_selection_dragged_past_the_edge_scrolls() {
    let mut harness = story_of(200);
    let rect = harness.get_by_label("line 195").rect();
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let from = rect.right_center();
    harness.hover_at(from);
    harness.step();
    harness.event(button(from, true));
    harness.step();
    // Up through the lines above, then past the widget's top, and held.
    for y in [rect.center().y - 40.0, 60.0, 5.0, -30.0] {
        harness.hover_at(egui::pos2(from.x, y));
        harness.step();
    }
    for _ in 0..60 {
        harness.step();
    }
    let held = split(&harness);
    assert!(held.open, "the widget split as it scrolled back");
    assert!(
        held.offset < held.end - 100.0,
        "{} of {}",
        held.offset,
        held.end
    );
    harness.event(button(egui::pos2(from.x, -30.0), false));
    harness.step();
    let text = copied(&mut harness);
    assert!(text.contains("line 195"), "where it began: {text:?}");
    assert!(
        text.lines().count() > 20,
        "and the lines scrolled into sight: {} lines",
        text.lines().count()
    );

    // A new selection in the top held just past the separator, over the
    // bottom, comes forward to the newest line and one pane.
    let rect = harness
        .query_all_by_label_contains("line ")
        .map(|node| node.rect())
        .find(|rect| rect.top() > 20.0 && rect.bottom() < 100.0)
        .expect("a line in the top");
    let from = rect.right_center();
    harness.hover_at(from);
    harness.step();
    harness.event(button(from, true));
    harness.step();
    for y in [from.y + 20.0, 200.0, 230.0] {
        harness.hover_at(egui::pos2(from.x, y));
        harness.step();
    }
    for _ in 0..200 {
        harness.step();
        if !split(&harness).open {
            break;
        }
    }
    assert!(!split(&harness).open, "back at the newest line, one pane");
    harness.event(button(egui::pos2(from.x, 230.0), false));
    harness.step();
    let text = copied(&mut harness);
    assert!(
        text.lines().count() > 20,
        "from the top's line down to the newest: {} lines",
        text.lines().count()
    );
}
