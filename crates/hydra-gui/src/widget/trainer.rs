//! The Skill trainer widget: the character's skills and goals, from the
//! play.net skill manager `goals` opens (`trainer.rs`), changed a rank at a
//! time and applied without a browser.
//!
//! Each skill under its heading: the ranks it has, the ranks it is to have,
//! and what the next rank costs; − and + step its goal, ten at a time with
//! Shift or Ctrl held. The points left and converted are above them, as the
//! website's arithmetic leaves them. Apply posts the goals; Reset puts them
//! back. Load sends `goals`; Website sends it for the browser instead.
//! Profiles saves the goals under a name, and loads or deletes one saved.

use egui::RichText;
use hydra_net::trainer::SkillGoals;

use super::Clicked;
use crate::theme::{self, T};
use crate::trainer::{Ask, Change, Profiled, Status, TrainerView};

/// Ranks a step with Shift or Ctrl held.
const MANY: u32 = 10;

/// The widget, over `view`, the window's own character's trainer, and its
/// goal profiles' names: none on another's. In a window of its own
/// (`popup`), Close is offered after Reset.
pub(crate) fn trainer(
    ui: &mut egui::Ui,
    view: Option<&TrainerView>,
    profiles: Option<&[String]>,
    popup: bool,
) -> Option<Clicked> {
    let (Some(view), Some(profiles)) = (view, profiles) else {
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
            asked = Some(Clicked::Trainer(Ask::Load));
        }
        if ui
            .button("Website")
            .on_hover_text("Send GOALS, and open the skill manager in the browser")
            .clicked()
        {
            asked = Some(Clicked::Trainer(Ask::Web));
        }
    });
    // On a line of its own, wrapped: a long one never holds the window wide.
    let said = match &view.status {
        Status::Idle if view.goals.is_none() => Some("Load reads your skills from play.net."),
        Status::Idle => None,
        Status::Loading => Some("Reading the skill manager…"),
        Status::Applying => Some("Applying…"),
        Status::Said(said) => {
            ui.add(egui::Label::new(said.as_str()).wrap());
            None
        }
    };
    if let Some(said) = said {
        ui.add(egui::Label::new(RichText::new(said).weak()).wrap());
    }
    if let Some(goals) = &view.goals {
        let applying = view.status == Status::Applying;
        if let Some(now) = saved(ui, goals, profiles, applying) {
            asked = Some(Clicked::Trainer(now));
        }
        if let Some(now) = sheet(ui, goals, applying, popup) {
            asked = Some(now);
        }
    }
    asked
}

/// The profiles: one loaded or deleted from the menu, the goals saved under
/// the name written. `applying`, nothing is loaded.
fn saved(
    ui: &mut egui::Ui,
    goals: &SkillGoals,
    profiles: &[String],
    applying: bool,
) -> Option<Ask> {
    let mut asked = None;
    ui.horizontal(|ui| {
        ui.add_enabled_ui(!applying, |ui| {
            ui.menu_button("Profiles", |ui| {
                if profiles.is_empty() {
                    ui.weak("None saved.");
                }
                for name in profiles {
                    ui.horizontal(|ui| {
                        if ui
                            .button(name)
                            .on_hover_text("Load these goals: Apply saves them")
                            .clicked()
                        {
                            asked = Some(Profiled::Load(name.clone()));
                        }
                        if ui.small_button("🗑").on_hover_text("Delete it").clicked() {
                            asked = Some(Profiled::Delete(name.clone()));
                        }
                    });
                }
            });
        });
        let id = ui.id().with("profile-name");
        let mut name: String = ui.data_mut(|data| data.get_temp(id).unwrap_or_default());
        ui.add(
            egui::TextEdit::singleline(&mut name)
                .hint_text("Profile name")
                .desired_width(120.0),
        );
        let named = name.trim().to_owned();
        if ui
            .add_enabled(!named.is_empty(), egui::Button::new("Save"))
            .on_hover_text("Save the goals now under this name")
            .clicked()
        {
            asked = Some(Profiled::Save {
                name: named,
                goals: goals.targets(),
            });
            name.clear();
        }
        ui.data_mut(|data| data.insert_temp(id, name));
    });
    asked.map(Ask::Profile)
}

/// Apply and Reset, each `enabled` with a change to apply, and Close in a
/// window of its own (`popup`).
fn buttons(ui: &mut egui::Ui, enabled: bool, popup: bool) -> Option<Clicked> {
    let mut asked = None;
    ui.horizontal(|ui| {
        if ui
            .add_enabled(enabled, egui::Button::new("Apply"))
            .on_hover_text("Save these goals on play.net, and tell the game")
            .clicked()
        {
            asked = Some(Clicked::Trainer(Ask::Apply));
        }
        if ui
            .add_enabled(enabled, egui::Button::new("Reset"))
            .on_hover_text("Every goal back to the ranks it has")
            .clicked()
        {
            asked = Some(Clicked::Trainer(Ask::Change(Change::Reset)));
        }
        if popup
            && ui
                .button("Close")
                .on_hover_text("Close this window; goals not applied are kept as they are")
                .clicked()
        {
            asked = Some(Clicked::Close);
        }
    });
    asked
}

/// The character, its points, its skills under their headings, and Apply
/// and Reset, with Close after them in a window of its own (`popup`);
/// `applying`, Apply is held.
fn sheet(ui: &mut egui::Ui, goals: &SkillGoals, applying: bool, popup: bool) -> Option<Clicked> {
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
    if let Some(now) = buttons(ui, goals.changed() && !applying, popup) {
        asked = Some(now);
    }
    // How many ranks a press of − or + moves: 1, 10 or 100, chosen on the
    // bar and kept while the window lives; Shift or Ctrl held multiplies
    // that again.
    let step_id = egui::Id::new(("trainer-step", ui.id()));
    let mut step: u32 = ui.ctx().data(|data| data.get_temp(step_id)).unwrap_or(1);
    ui.horizontal(|ui| {
        ui.weak("Step");
        for size in [1_u32, 10, 100] {
            if ui
                .selectable_label(step == size, size.to_string())
                .on_hover_text(format!("− and + move {size} rank(s) at a time"))
                .clicked()
            {
                step = size;
            }
        }
    });
    ui.ctx().data_mut(|data| data.insert_temp(step_id, step));
    let many = ui.input(|input| input.modifiers.shift || input.modifiers.ctrl);
    let times = if many { step * MANY } else { step };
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
                    asked = Some(Clicked::Trainer(step(false)));
                }
                if ui
                    .small_button("+")
                    .on_hover_text(format!("{times} rank(s) more"))
                    .clicked()
                {
                    asked = Some(Clicked::Trainer(step(true)));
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
                if let Some(now) = trainer(ui, Some(&view), Some(&[]), false) {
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
            saved: false,
        };
        let shown = view.clone();
        let harness = Harness::builder()
            .with_size((500.0, 600.0))
            .build_ui(move |ui| {
                let _ = trainer(ui, Some(&shown), Some(&[]), false);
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
