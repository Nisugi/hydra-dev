//! The window in use (`plan/52` step 4): the story until another widget is
//! clicked in, and what the scrolling and tab keys act on; and the keys'
//! other actions on the window: the targets, the drawers, Lock and Arrange.

use super::*;
use crate::keys::Action;

/// The story told `lines` more lines.
fn told(story: &mut Story, lines: usize) {
    for n in 0..lines {
        crate::fixture::said(story, "", &format!("line {n}"));
    }
}

/// The placed id of the widget `widget`.
fn placed(harness: &Harness<'_, Scene>, widget: &crate::widget::Widget) -> Option<u32> {
    harness
        .state()
        .play
        .layout
        .as_ref()?
        .placed()
        .into_iter()
        .find(|placed| placed.widget == *widget)
        .map(|placed| placed.id)
}

/// `action` done on the play window, which sends nothing, and the frames
/// it takes.
fn act(harness: &mut Harness<'_, Scene>, action: Action) {
    let context = harness.ctx.clone();
    assert_eq!(harness.state_mut().play.act(&context, action), None);
    harness.run();
    harness.run();
}

/// The story is in use until another widget is clicked in; a scrolling key
/// acts on the one in use, so a page back splits the story, and once the
/// room is clicked, the room scrolls and the story does not.
#[test]
fn the_scrolling_keys_act_on_the_window_in_use() {
    let mut harness = harness();
    told(&mut harness.state_mut().story, 200);
    harness.run();
    let story = placed(&harness, &crate::widget::Widget::Story);
    assert!(story.is_some());
    assert_eq!(harness.state().play.in_use(), story, "the story at first");

    act(&mut harness, Action::ScrollPageUp);
    assert!(
        harness.query_by_label("⬇ Newest").is_some(),
        "the story split"
    );
    act(&mut harness, Action::ScrollBottom);
    assert!(harness.query_by_label("⬇ Newest").is_none(), "and joined");

    harness.get_by_label("Rawknuckle's, Watering Hole").click();
    harness.run();
    let clicked = harness.state().play.in_use();
    assert!(
        clicked.is_some() && clicked != story,
        "the room's name, in use"
    );
    act(&mut harness, Action::ScrollPageUp);
    assert!(
        harness.query_by_label("⬇ Newest").is_none(),
        "the room scrolls, not the story"
    );
}

/// The next window and the one before go round the widgets showing, from
/// the one in use.
#[test]
fn the_window_keys_go_round_the_widgets_showing() {
    let mut harness = harness();
    harness.run();
    let showing = harness
        .state()
        .play
        .layout
        .as_ref()
        .map(crate::layout::Layout::showing)
        .unwrap_or_default();
    assert!(showing.len() > 2, "{showing:?}");
    let story = harness.state().play.in_use();
    assert_eq!(story, showing.first().copied(), "the story first");
    act(&mut harness, Action::NextWindow);
    assert_eq!(harness.state().play.in_use(), showing.get(1).copied());
    act(&mut harness, Action::PreviousWindow);
    act(&mut harness, Action::PreviousWindow);
    assert_eq!(
        harness.state().play.in_use(),
        showing.last().copied(),
        "round, from the first to the last"
    );
}

/// Tab and Shift+Tab's actions target the creature after and before the one
/// the game says is targeted, round its list (`plan/52` step 7).
#[test]
fn the_targets_go_round_the_games_list() {
    let mut harness = harness();
    let targeting = &mut harness.state_mut().snapshot.state.targeting;
    targeting.read("#101,#202,#303", Some("a kobold"));
    harness.run();
    let context = harness.ctx.clone();
    let play = &mut harness.state_mut().play;
    assert_eq!(
        play.act(&context, Action::TargetNext).as_deref(),
        Some("target #202")
    );
    assert_eq!(
        play.act(&context, Action::TargetPrevious).as_deref(),
        Some("target #303"),
        "round, from the first"
    );
    assert_eq!(
        play.act(&context, Action::TargetClear).as_deref(),
        Some("target clear")
    );
}

/// Hydra's own actions on the window: each drawer opened and shut, Lock
/// holding every window and ending Arrange, Arrange only while unlocked
/// (`plan/52` step 8).
#[test]
fn the_drawers_lock_and_arrange_by_key() {
    let mut harness = harness();
    harness.run();
    let context = harness.ctx.clone();
    let play = &mut harness.state_mut().play;
    let open = |play: &Play| {
        play.layout
            .as_ref()
            .map(|layout| (layout.drawers.left.open, layout.drawers.top.open))
    };
    assert_eq!(open(play), Some((false, false)));
    assert_eq!(play.act(&context, Action::DrawerLeft), None);
    assert_eq!(open(play), Some((true, false)), "the left one");
    let _ = play.act(&context, Action::DrawerLeft);
    assert_eq!(open(play), Some((false, false)), "and shut");

    let _ = play.act(&context, Action::Arrange);
    assert!(play.arranging);
    let _ = play.act(&context, Action::Lock);
    assert!(play.layout.as_ref().is_some_and(|layout| layout.locked));
    assert!(!play.arranging, "locked, not arranging");
    let _ = play.act(&context, Action::Arrange);
    assert!(!play.arranging, "not while locked");
    let _ = play.act(&context, Action::Lock);
    let _ = play.act(&context, Action::Arrange);
    assert!(play.arranging, "free again");
}
