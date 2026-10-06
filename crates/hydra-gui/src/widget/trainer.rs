//! The Skill trainer widget: the character's skills and goals, from the
//! play.net skill manager `goals` opens (`trainer.rs`), changed a rank at a
//! time and applied without a browser.
//!
//! Each skill under its heading: the ranks it has, the ranks it is to have,
//! and what the next rank costs; − and + step its goal, ten at a time with
//! Shift or Ctrl held. The points left and converted are above them, as the
//! website's arithmetic leaves them. Apply posts the goals; Reset puts them
//! back. Load sends `goals`; Website sends it for the browser instead.

use egui::RichText;
use hydra_net::trainer::SkillGoals;

use super::Clicked;
use crate::theme::{self, T};
use crate::trainer::{Ask, Change, Status, TrainerView};

/// Ranks a step with Shift or Ctrl held.
const MANY: u32 = 10;

/// The widget, over `view`, the window's own character's trainer: none on
/// another's.
pub(super) fn trainer(ui: &mut egui::Ui, view: Option<&TrainerView>) -> Option<Clicked> {
    let Some(view) = view else {
        ui.weak("Only the window's own character's trainer shows.");
        return None;
    };
    let mut asked = None;
    ui.horizontal(|ui| {
        let busy = matches!(view.status, Status::Loading | Status::Applying);
        if ui
            .add_enabled(!busy, egui::Button::new("Load"))
            .on_hover_text("Send GOALS, and read the skill manager here")
            .clicked()
        {
            asked = Some(Ask::Load);
        }
        if ui
            .button("Website")
            .on_hover_text("Send GOALS, and open the skill manager in the browser")
            .clicked()
        {
            asked = Some(Ask::Web);
        }
        match &view.status {
            Status::Idle if view.goals.is_none() => {
                ui.weak("Load reads your skills from play.net.");
            }
            Status::Idle => {}
            Status::Loading => {
                ui.weak("Reading the skill manager…");
            }
            Status::Applying => {
                ui.weak("Applying…");
            }
            Status::Said(said) => {
                ui.label(said);
            }
        }
    });
    if let Some(goals) = &view.goals
        && let Some(now) = sheet(ui, goals, view.status == Status::Applying)
    {
        asked = Some(now);
    }
    asked.map(Clicked::Trainer)
}

/// The character, its points, its skills under their headings, and Apply
/// and Reset; `applying`, Apply is held.
fn sheet(ui: &mut egui::Ui, goals: &SkillGoals, applying: bool) -> Option<Ask> {
    let mut asked = None;
    ui.label(
        RichText::new(format!(
            "{}, level {} {} {}",
            goals.name, goals.level, goals.race, goals.profession
        ))
        .strong(),
    );
    ui.label(format!(
        "Physical points: {} left, {} converted to mental",
        goals.physical_left, goals.physical_converted
    ));
    ui.label(format!(
        "Mental points: {} left, {} converted to physical",
        goals.mental_left, goals.mental_converted
    ));
    ui.horizontal(|ui| {
        let changed = goals.changed();
        if ui
            .add_enabled(changed && !applying, egui::Button::new("Apply"))
            .on_hover_text("Save these goals on play.net, and tell the game")
            .clicked()
        {
            asked = Some(Ask::Apply);
        }
        if ui
            .add_enabled(changed && !applying, egui::Button::new("Reset"))
            .on_hover_text("Every goal back to the ranks it has")
            .clicked()
        {
            asked = Some(Ask::Change(Change::Reset));
        }
    });
    let many = ui.input(|input| input.modifiers.shift || input.modifiers.ctrl);
    let times = if many { MANY } else { 1 };
    let mut section = None;
    let changed_color = theme::color(ui.ctx(), T::Accent);
    egui::Grid::new("trainer-rows")
        .num_columns(6)
        .striped(true)
        .show(ui, |ui| {
            for row in &goals.rows {
                if section != Some(&row.section) {
                    section = Some(&row.section);
                    ui.label(RichText::new(&row.section).small().weak());
                    ui.end_row();
                }
                let (has, goal) = (goals.has(row.id), goals.goal(row.id));
                ui.label(&row.name);
                ui.label(has.to_string());
                let goal_text = RichText::new(goal.to_string());
                ui.label(if goal == has {
                    goal_text
                } else {
                    goal_text.color(changed_color).strong()
                });
                let step = |up: bool| {
                    Ask::Change(Change::Step {
                        id: row.id,
                        up,
                        times,
                    })
                };
                if ui
                    .small_button("−")
                    .on_hover_text(format!("{times} rank(s) less"))
                    .clicked()
                {
                    asked = Some(step(false));
                }
                if ui
                    .small_button("+")
                    .on_hover_text(format!("{times} rank(s) more"))
                    .clicked()
                {
                    asked = Some(step(true));
                }
                let (physical, mental) = goals.cost_of_next(row.id);
                ui.weak(format!("{physical}/{mental}"));
                ui.end_row();
            }
        });
    asked
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;

    use super::*;

    fn read() -> SkillGoals {
        hydra_net::trainer::read_page(
            include_str!("../../../hydra-net/tests/fixtures/skill_manager.html"),
            "https://www.play.net/gs4/play/cm/skills.asp",
        )
        .expect("the page")
    }

    /// What a click on the `at`th widget labelled `label` asks, the widget
    /// drawn over `view`.
    fn clicked_on(view: TrainerView, label: &str, at: usize) -> Option<Clicked> {
        let mut harness = Harness::builder().with_size((500.0, 600.0)).build_ui_state(
            move |ui, clicked: &mut Option<Clicked>| {
                if let Some(now) = trainer(ui, Some(&view)) {
                    *clicked = Some(now);
                }
            },
            None,
        );
        harness.run();
        harness
            .get_all_by_label(label)
            .nth(at)
            .expect(label)
            .click();
        harness.run();
        harness.state().clone()
    }

    /// Before anything is read, Load and Website send `goals`, each for its
    /// own.
    #[test]
    fn load_and_website_ask_for_goals() {
        assert_eq!(
            clicked_on(TrainerView::default(), "Load", 0),
            Some(Clicked::Trainer(Ask::Load))
        );
        assert_eq!(
            clicked_on(TrainerView::default(), "Website", 0),
            Some(Clicked::Trainer(Ask::Web))
        );
    }

    /// The page read: the character, its points, each skill with its ranks
    /// and the cost of the next; + steps a goal, and Apply waits for a
    /// change.
    #[test]
    fn the_sheet_shows_the_skills_and_steps_a_goal() {
        let view = TrainerView {
            status: Status::Idle,
            goals: Some(read()),
        };
        let shown = view.clone();
        let harness = Harness::builder()
            .with_size((500.0, 600.0))
            .build_ui(move |ui| {
                let _ = trainer(ui, Some(&shown));
            });
        for words in [
            "Nisugi, level 100 Half-Elf Ranger",
            "Physical points: 2817 left, 888 converted to mental",
            "Armor Use",
            "Minor Spiritual",
            "Elemental Lore",
        ] {
            assert!(harness.query_by_label(words).is_some(), "{words}");
        }
        // Two Weapon Combat is the third row: its +.
        let row = view
            .goals
            .as_ref()
            .and_then(|goals| goals.rows.iter().position(|row| row.id == 0))
            .expect("two weapon combat");
        assert_eq!(
            clicked_on(view.clone(), "+", row),
            Some(Clicked::Trainer(Ask::Change(Change::Step {
                id: 0,
                up: true,
                times: 1
            })))
        );
        assert_eq!(
            clicked_on(view.clone(), "Apply", 0),
            None,
            "nothing changed"
        );
        let mut changed = view;
        if let Some(goals) = &mut changed.goals {
            goals.step(5, 1, true);
        }
        assert_eq!(
            clicked_on(changed, "Apply", 0),
            Some(Clicked::Trainer(Ask::Apply))
        );
    }
}
