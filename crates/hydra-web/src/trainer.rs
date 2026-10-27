//! The skill trainer on the page: the character's skills and goals from the
//! play.net skill manager `goals` opened, as the window's Skill trainer
//! widget shows them, with the goal profiles saved. The page draws what is
//! said here and does no arithmetic of its own.

use hydra_board::trainer::{Status, TrainerView};
use serde::Serialize;

/// The trainer as the page shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TrainerOut {
    /// What the trainer says of where it is, when it says anything: that
    /// Load reads the skills, that it is reading or applying, or what came
    /// of the last.
    pub said: Option<String>,
    /// Reading or applying: Load waits.
    pub busy: bool,
    /// The skill manager as it was read; none until it is.
    pub sheet: Option<SheetOut>,
    /// The goal profiles saved, by name.
    pub profiles: Vec<String>,
}

/// The skill manager read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SheetOut {
    /// The character: `Nisugi, level 100 Half-Elf Ranger`.
    pub title: String,
    /// The physical training points left and converted, in words.
    pub physical: String,
    /// The mental training points left and converted, in words.
    pub mental: String,
    /// Whether a goal is other than the ranks it has.
    pub changed: bool,
    /// Every skill, in the skill manager's order.
    pub skills: Vec<SkillOut>,
}

/// One skill.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SkillOut {
    /// Its id on the skill manager.
    pub id: u32,
    /// The heading it stands under.
    pub section: String,
    /// Its name.
    pub name: String,
    /// The ranks it has.
    pub has: i64,
    /// The ranks it is to have.
    pub goal: i64,
    /// What its next rank costs, physical points then mental: `3/1`.
    pub cost: String,
}

/// The trainer `view` shows, with the profiles saved as `profiles`.
#[must_use]
pub fn trainer(view: &TrainerView, profiles: Vec<String>) -> TrainerOut {
    let said = match &view.status {
        Status::Idle if view.goals.is_none() => {
            Some("Load reads your skills from play.net.".to_owned())
        }
        Status::Idle => None,
        Status::Loading => Some("Reading the skill manager…".to_owned()),
        Status::Applying => Some("Applying…".to_owned()),
        Status::Said(said) => Some(said.clone()),
    };
    let sheet = view.goals.as_ref().map(|goals| SheetOut {
        title: format!(
            "{}, level {} {} {}",
            goals.name, goals.level, goals.race, goals.profession
        ),
        physical: format!(
            "Physical points: {} left, {} converted to mental",
            goals.physical_left, goals.physical_converted
        ),
        mental: format!(
            "Mental points: {} left, {} converted to physical",
            goals.mental_left, goals.mental_converted
        ),
        changed: goals.changed(),
        skills: goals
            .rows
            .iter()
            .map(|row| {
                let (physical, mental) = goals.cost_of_next(row.id);
                SkillOut {
                    id: row.id,
                    section: row.section.clone(),
                    name: row.name.clone(),
                    has: goals.has(row.id),
                    goal: goals.goal(row.id),
                    cost: format!("{physical}/{mental}"),
                }
            })
            .collect(),
    });
    TrainerOut {
        said,
        busy: matches!(view.status, Status::Loading | Status::Applying),
        sheet,
        profiles,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Before anything is read, the trainer says Load reads the skills;
    /// read, the character, its points and every skill under its heading,
    /// a goal stepped shown as changed.
    #[test]
    fn the_trainer_is_sent_as_the_window_shows_it() {
        let unread = trainer(&TrainerView::default(), Vec::new());
        assert_eq!(
            unread.said.as_deref(),
            Some("Load reads your skills from play.net.")
        );
        assert!(unread.sheet.is_none() && !unread.busy);

        let mut goals = hydra_net::trainer::read_page(
            include_str!("../../hydra-net/tests/fixtures/skill_manager.html"),
            "https://www.play.net/gs4/play/cm/skills.asp",
        )
        .expect("the page");
        let sheet = |goals: &hydra_net::trainer::SkillGoals| {
            let view = TrainerView {
                status: Status::Idle,
                goals: Some(goals.clone()),
                saved: false,
            };
            let out = trainer(&view, vec!["normal".to_owned()]);
            assert_eq!(out.said, None);
            assert_eq!(out.profiles, ["normal"]);
            out.sheet.expect("read")
        };
        let read = sheet(&goals);
        assert_eq!(read.title, "Nisugi, level 100 Half-Elf Ranger");
        assert_eq!(
            read.physical,
            "Physical points: 2817 left, 888 converted to mental"
        );
        assert!(!read.changed);
        // The first skill with room for a rank more, stepped.
        let id = goals
            .rows
            .iter()
            .map(|row| row.id)
            .find(|id| goals.clone().step(*id, 1, true) == 1)
            .expect("a skill with room");
        goals.step(id, 1, true);
        let sheet = sheet(&goals);
        assert!(sheet.changed);
        let stepped = sheet
            .skills
            .iter()
            .find(|skill| skill.id == id)
            .expect("the skill stepped");
        assert_eq!(stepped.goal, stepped.has + 1);
        assert!(sheet.skills.iter().any(|skill| skill.name == "Armor Use"));
        assert!(stepped.cost.contains('/'));
    }
}
