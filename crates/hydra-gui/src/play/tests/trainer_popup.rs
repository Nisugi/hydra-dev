//! The trainer's window of its own: opened as `goals` is typed, closed as
//! the goals are applied or by its Close.

use super::*;
use crate::trainer::{Status, TrainerView};

/// The skill manager's page, read.
fn goals() -> hydra_net::trainer::SkillGoals {
    hydra_net::trainer::read_page(
        include_str!("../../../../hydra-net/tests/fixtures/skill_manager.html"),
        "https://www.play.net/gs4/play/cm/skills.asp",
    )
    .expect("the page")
}

fn with_trainer(status: Status, read: bool, saved: bool) -> Harness<'static, Scene> {
    let mut scene = Scene::new();
    scene.trainer = Some(TrainerView {
        status,
        goals: read.then(goals),
        saved,
    });
    let mut harness = Harness::builder()
        .with_size((1000.0, 700.0))
        .build_ui_state(|ui, scene: &mut Scene| scene.draw(ui), scene);
    harness.run();
    harness
}

fn set_trainer(harness: &mut Harness<'_, Scene>, status: Status, saved: bool) {
    let trainer = harness.state_mut().trainer.as_mut().expect("a trainer");
    trainer.status = status;
    trainer.saved = saved;
    harness.run();
    harness.run();
}

/// `goals` typed starts the trainer loading, which opens its window; the
/// goals applied and saved close it.
#[test]
fn the_window_opens_on_goals_and_closes_once_applied() {
    let mut harness = with_trainer(Status::Idle, false, false);
    assert!(
        !harness.state().play.trainer_popup.open,
        "nothing asked yet"
    );
    set_trainer(&mut harness, Status::Loading, false);
    assert!(harness.state().play.trainer_popup.open, "goals typed");
    assert!(harness.query_by_label("Skill trainer").is_some());
    harness
        .state_mut()
        .trainer
        .as_mut()
        .expect("a trainer")
        .goals = Some(goals());
    set_trainer(&mut harness, Status::Idle, false);
    assert!(harness.state().play.trainer_popup.open, "read: still open");
    set_trainer(&mut harness, Status::Applying, false);
    assert!(harness.state().play.trainer_popup.open, "applying");
    set_trainer(
        &mut harness,
        Status::Said("Goals saved, and the game told.".to_owned()),
        true,
    );
    assert!(!harness.state().play.trainer_popup.open, "applied: closed");
    assert!(harness.query_by_label("Skill trainer").is_none());
}

/// An apply that failed leaves the window open to try again; Close closes
/// it with nothing applied.
#[test]
fn a_failed_apply_leaves_it_open_and_close_closes_it() {
    let mut harness = with_trainer(Status::Loading, true, false);
    assert!(harness.state().play.trainer_popup.open);
    set_trainer(&mut harness, Status::Applying, false);
    set_trainer(
        &mut harness,
        Status::Said("Not applied: no session.".to_owned()),
        false,
    );
    assert!(
        harness.state().play.trainer_popup.open,
        "failed: still open"
    );
    harness.get_by_label("Close").click();
    harness.run();
    assert!(!harness.state().play.trainer_popup.open, "closed");
    assert!(
        harness.state().asked.is_empty(),
        "nothing asked: {:?}",
        harness.state().asked
    );
}
