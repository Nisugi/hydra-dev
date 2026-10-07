//! The tasks on the page: the bounty, in brief and in the game's own words,
//! and the objectives the game has stated, as the window's Bounty and
//! Objectives widgets show them.

use hydra_model::GameState;
use hydra_model::state::bounty::{STREAM, classify};
use hydra_ui::{Shown, Story, StyledRun};
use serde::Serialize;

use crate::wire::{self, Line};

/// The tasks as the page shows them.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TasksOut {
    /// The bounty in brief, when what the bounty stream says is a task.
    pub brief: Vec<String>,
    /// The bounty as the game last said it, its links kept.
    pub bounty: Vec<Line>,
    /// The objectives; none while the character is not known.
    pub objectives: Option<Vec<ObjectiveOut>>,
}

/// An objective.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ObjectiveOut {
    /// Its name, or its id when it has none.
    pub name: String,
    /// What kind it is, in lower case: `quest`, `bounty`.
    pub kind: String,
    /// Where.
    pub location: Option<String>,
    /// Its state: `available`, `offered`.
    pub state: Option<String>,
    /// What the game says of it.
    pub description: Option<String>,
}

/// `runs` as plain text.
fn plain(runs: &[StyledRun]) -> String {
    runs.iter().map(|run| run.text.as_str()).collect()
}

/// The tasks as `story` and `state` have them.
#[must_use]
pub fn tasks(story: &Story, state: Option<&GameState>) -> TasksOut {
    let kept = story.streams.get(STREAM);
    let said: Vec<String> = kept
        .into_iter()
        .flat_map(|kept| kept.lines.iter())
        .map(|(_, runs)| plain(runs))
        .collect();
    // Read from the stream's own words, so the brief is never another's.
    let brief = classify(&said.join(" "))
        .map(|task| hydra_ui::bounty::brief(&task))
        .unwrap_or_default();
    let bounty = kept
        .into_iter()
        .flat_map(|kept| kept.lines.iter())
        .map(|(_, runs)| wire::line(&Shown::Game(runs.clone())))
        .collect();
    let objectives = state.map(|state| {
        state
            .objectives
            .all()
            .map(|objective| ObjectiveOut {
                name: objective
                    .name
                    .clone()
                    .unwrap_or_else(|| objective.id.clone()),
                kind: objective.kind.to_lowercase(),
                location: objective.location.clone(),
                state: objective.state.clone(),
                description: objective.description.clone(),
            })
            .collect()
    });
    TasksOut {
        brief,
        bounty,
        objectives,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No bounty said and no character known: nothing, and the objectives
    /// unknown rather than none.
    #[test]
    fn nothing_said_is_nothing_shown() {
        let out = tasks(&Story::default(), None);
        assert!(out.brief.is_empty() && out.bounty.is_empty());
        assert_eq!(out.objectives, None);
        let out = tasks(&Story::default(), Some(&GameState::default()));
        assert_eq!(out.objectives, Some(Vec::new()));
    }
}
