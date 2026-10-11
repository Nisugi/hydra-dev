//! The Skill trainer: the character's skills and goals, from the play.net
//! skill manager `goals` opens, changed a step at a time and applied
//! without a browser.
//!
//! Each skill under its heading: the ranks it has, the ranks it is to
//! have, `−` and `+` to step its goal, and what the next rank costs. The
//! step is 1, 10 or 100 ranks, chosen above them. The points left and
//! converted are above them too, as the website's arithmetic leaves them.
//! Apply posts the goals; Reset puts them back. Load sends `goals`; Website
//! sends it for the browser instead. Only the window's own character's
//! trainer shows; the goal profiles are the windows'.

use hydra_board::Seat;
use hydra_board::trainer::{Change, Status, TrainerView};
use hydra_ui::theme::Token;
use ratatui::style::Modifier;

use super::{Row, Seen, State, button, note, word};
use crate::Context;
use crate::theme::Colors;

/// The trainer's own presses.
pub(super) const VERBS: [&str; 4] = ["goal", "step", "reset", "apply"];

/// The trainer's press `verb` on `rest`, done on `seat`'s trainer.
pub(super) fn press(verb: &str, rest: &str, state: &mut State, (seat, context): (&Seat, &Context)) {
    match verb {
        "step" => state.step = rest.parse().unwrap_or(1),
        "goal" => {
            let (id, way) = rest.split_once(':').unwrap_or((rest, ""));
            if let Ok(id) = id.parse() {
                seat.change_goals(Change::Step {
                    id,
                    up: way == "up",
                    times: state.step.max(1),
                });
            }
        }
        "reset" => seat.change_goals(Change::Reset),
        "apply" => {
            if let Some(seat) = crate::seat::find(&context.sessions.seats(), seat.id) {
                seat.apply_goals(&context.runtime, context.sessions.wake());
            }
        }
        _ => {}
    }
}

/// The trainer's rows, `width` wide: the window's own character's.
pub(super) fn trainer(seen: &Seen<'_>, state: &State, width: u16) -> Vec<Row> {
    match (seen.own, seen.seated) {
        (true, Some((seat, _))) => sheet(&seat.trainer(), seen.colors, state, width),
        _ => vec![note(
            "Only the window's own character's trainer shows.",
            seen.colors,
        )],
    }
}

/// The rows of `view`: Load and Website, where it is, and once read the
/// character, its points, Apply and Reset, the step, and each skill.
fn sheet(view: &TrainerView, colors: &Colors, state: &State, width: u16) -> Vec<Row> {
    let accent = colors.text(Token::Accent);
    let busy = matches!(view.status, Status::Loading | Status::Applying);
    let mut rows = Vec::new();
    let mut top = Vec::new();
    if !busy {
        top.push(button("[Load]", accent, "typed:goals"));
        top.push(word(" ", colors.canvas()));
    }
    top.push(button("[Website]", accent, "typed:goals web"));
    rows.push(top);
    match &view.status {
        Status::Idle if view.goals.is_none() => {
            rows.push(note("Load reads your skills from play.net.", colors));
        }
        Status::Idle => {}
        Status::Loading => rows.push(note("Reading the skill manager…", colors)),
        Status::Applying => rows.push(note("Applying…", colors)),
        Status::Said(said) => rows.push(vec![word(said.clone(), colors.canvas())]),
    }
    let Some(goals) = &view.goals else {
        return rows;
    };
    let applying = view.status == Status::Applying;
    rows.push(vec![word(
        format!(
            "{}, level {} {} {}",
            goals.name, goals.level, goals.race, goals.profession
        ),
        colors.canvas().add_modifier(Modifier::BOLD),
    )]);
    rows.push(vec![word(
        format!(
            "Physical points: {} left, {} converted to mental",
            goals.physical_left, goals.physical_converted
        ),
        colors.canvas(),
    )]);
    rows.push(vec![word(
        format!(
            "Mental points: {} left, {} converted to physical",
            goals.mental_left, goals.mental_converted
        ),
        colors.canvas(),
    )]);
    let mut doing = Vec::new();
    if goals.changed() && !applying {
        doing.push(button("[Apply]", accent, "apply"));
        doing.push(word(" ", colors.canvas()));
        doing.push(button("[Reset]", accent, "reset"));
        doing.push(word(" ", colors.canvas()));
    }
    let step = state.step.max(1);
    doing.push(word("Step", colors.muted()));
    for size in [1_u32, 10, 100] {
        doing.push(word(" ", colors.canvas()));
        doing.push(if size == step {
            word(format!(" {size} "), colors.chosen())
        } else {
            button(format!(" {size} "), colors.muted(), format!("step:{size}"))
        });
    }
    rows.push(doing);
    let longest = goals
        .rows
        .iter()
        .map(|row| row.name.chars().count())
        .max()
        .unwrap_or(8)
        .max(8);
    let name_width = usize::from(width).saturating_sub(24).clamp(8, longest);
    let mut section = None;
    for row in &goals.rows {
        if section != Some(&row.section) {
            section = Some(&row.section);
            rows.push(note(row.section.clone(), colors));
        }
        let (has, goal) = (goals.has(row.id), goals.goal(row.id));
        let (physical, mental) = goals.cost_of_next(row.id);
        let name: String = row.name.chars().take(name_width).collect();
        let goal_style = if goal == has {
            colors.canvas()
        } else {
            accent.add_modifier(Modifier::BOLD)
        };
        let mut line = vec![
            word(format!("{name:<name_width$}"), colors.canvas()),
            word(format!("{has:>4}"), colors.canvas()),
            word(format!("{goal:>5} "), goal_style),
        ];
        if applying {
            line.push(word("      ", colors.canvas()));
        } else {
            line.push(button("[−]", accent, format!("goal:{}:down", row.id)));
            line.push(button("[+]", accent, format!("goal:{}:up", row.id)));
        }
        line.push(word(format!(" {physical}/{mental}"), colors.muted()));
        rows.push(line);
    }
    rows
}

#[cfg(test)]
mod tests {
    use hydra_ui::Story;
    use hydra_ui::widget::Widget;

    use super::*;
    use crate::hits::Target;
    use crate::widgets::PRESS;
    use crate::widgets::tests::{drawn, seen_of};

    /// Before anything is read, Load and Website send `goals`; another
    /// character's trainer does not show.
    #[test]
    fn load_and_website_ask_for_goals() {
        let (seat, _typed) = Seat::idle(1, "Ashryn");
        let story = Story::default();
        let colors = Colors::default();
        let data = std::env::temp_dir();
        let mut seen = seen_of(&story, None, &colors);
        seen.seated = Some((seat.as_ref(), data.as_path()));
        let (text, hits) = drawn(&Widget::Trainer, &seen, (50, 4));
        assert_eq!(text[0], "[Load] [Website]");
        assert_eq!(text[1], "Load reads your skills from play.net.");
        assert_eq!(
            hits.at(1, 0),
            Some(&Target::Button(format!("{PRESS}typed:goals")))
        );
        assert_eq!(
            hits.at(8, 0),
            Some(&Target::Button(format!("{PRESS}typed:goals web")))
        );
        seen.own = false;
        let (text, _) = drawn(&Widget::Trainer, &seen, (50, 2));
        assert_eq!(text[0], "Only the window's own character's trainer shows.");
    }

    /// The page read: the character, its points, each skill with its ranks
    /// and buttons to step its goal; a step chosen is marked.
    #[test]
    fn the_sheet_shows_the_skills() {
        let goals = hydra_net::trainer::read_page(
            include_str!("../../../hydra-net/tests/fixtures/skill_manager.html"),
            "https://www.play.net/gs4/play/cm/skills.asp",
        )
        .expect("the page");
        let view = TrainerView {
            status: Status::Idle,
            goals: Some(goals),
        };
        let state = State {
            step: 10,
            ..State::default()
        };
        let rows = sheet(&view, &Colors::default(), &state, 60);
        let text: Vec<String> = rows
            .iter()
            .map(|row| row.iter().map(|bit| bit.piece.text.as_str()).collect())
            .collect();
        assert!(text.contains(&"Nisugi, level 100 Half-Elf Ranger".to_owned()));
        assert!(text.contains(&"Physical points: 2817 left, 888 converted to mental".to_owned()));
        let armor = text
            .iter()
            .find(|row| row.starts_with("Armor Use"))
            .expect("armor use");
        assert!(armor.contains("[−][+]"), "{armor}");
        let steps = rows
            .iter()
            .find(|row| row.iter().any(|bit| bit.piece.text == "Step"))
            .expect("the steps");
        let chosen = steps
            .iter()
            .find(|bit| bit.piece.text == " 10 ")
            .expect("ten");
        assert!(chosen.press.is_none(), "the step chosen is not a button");
    }
}
