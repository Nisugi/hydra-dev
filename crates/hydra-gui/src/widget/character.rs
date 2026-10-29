//! Widgets of what the character is and has: stance, encumbrance, mind and
//! the next level as bars; level, training points, the experience numbers,
//! the prepared spell, society, resources and objectives as lines. Each
//! reads a fact the model already holds, and says so when the game has not
//! told it yet (`hydra_ui::sheet`).

use hydra_model::GameState;
use hydra_ui::sheet::{self, Resource, worded};

use crate::bar::{self, Amount, Bar};
use crate::theme::{self, T};

/// A bar the game words, drawn as a vital is, with all a progress bar has:
/// `label`, the game's `words` for its state, and how full,
/// each said as `look` asks, filling what it is given as `look` fills.
pub(super) fn gauge(
    ui: &mut egui::Ui,
    (label, words): (&str, Option<&str>),
    percent: Option<u32>,
    token: T,
    look: Option<&bar::Look>,
) {
    let amount = percent.map(|percent| Amount {
        percent,
        current: None,
        max: None,
    });
    let color = theme::color(ui.ctx(), token);
    let drawn = super::draw::as_looks(ui, Bar::new(label, amount).fill(color).state(words), look);
    ui.add(drawn.fitted(ui));
}

/// Stance as a bar: what the game calls it, and how much of it guards.
pub(super) fn stance(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    named: &dyn Fn(&str) -> String,
    look: Option<&bar::Look>,
) {
    let character = state.map(|state| &state.character);
    let text = character.and_then(|c| c.stance.as_deref()).map(worded);
    let percent = character.and_then(|c| c.stance_percent);
    gauge(ui, (&named("Stance"), text), percent, T::Stance, look);
}

/// Encumbrance as a bar.
pub(super) fn encumbrance(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    named: &dyn Fn(&str) -> String,
    look: Option<&bar::Look>,
) {
    let character = state.map(|state| &state.character);
    let text = character
        .and_then(|c| c.encumbrance.level.as_deref())
        .map(worded);
    let percent = character.and_then(|c| c.encumbrance.percent);
    gauge(
        ui,
        (&named("Encumbrance"), text),
        percent,
        T::Encumbrance,
        look,
    );
}

/// The mind as a bar: how full of experience, in the game's words.
pub(super) fn mind(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    named: &dyn Fn(&str) -> String,
    look: Option<&bar::Look>,
) {
    let experience = state.map(|state| &state.character.experience);
    let text = experience.and_then(|e| e.mind_state.as_deref()).map(worded);
    let percent = experience.and_then(|e| e.mind_percent);
    gauge(ui, (&named("Mind"), text), percent, T::Mind, look);
}

/// How near the next level, as a bar.
pub(super) fn next_level(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    named: &dyn Fn(&str) -> String,
    look: Option<&bar::Look>,
) {
    let experience = state.map(|state| &state.character.experience);
    let text = experience.and_then(|e| e.next_level.as_deref()).map(worded);
    let percent = experience.and_then(|e| e.next_level_percent);
    gauge(ui, (&named("Next level"), text), percent, T::Level, look);
}

/// The experience numbers the game has told, one a line.
pub(super) fn experience(ui: &mut egui::Ui, state: Option<&GameState>) {
    let Some(state) = state else {
        ui.weak("Experience unknown");
        return;
    };
    let lines = sheet::experience(state);
    if lines.is_empty() {
        ui.weak("Experience unknown");
    }
    for line in lines {
        ui.label(line);
    }
}

/// The resource the character's profession gathers, and its kin.
pub(super) fn resources(ui: &mut egui::Ui, state: Option<&GameState>) {
    let found = state.map(sheet::resources).unwrap_or_default();
    if found.is_empty() {
        ui.weak("Resources unknown");
    }
    for resource in found {
        match resource {
            // A line each, so every gauge gets drawn rather than the first
            // taking all the room left.
            Resource::Gauge { label, amount, cap } => {
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), hydra_ui::widget::LINE),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| resource_bar(ui, &label, amount, cap),
                );
            }
            Resource::Line(line) => {
                ui.label(line);
            }
        }
    }
}

/// One resource as a bar: `label`, how much of `cap`, said as numbers.
fn resource_bar(ui: &mut egui::Ui, label: &str, amount: u64, cap: u64) {
    let bar = Bar::new(
        label,
        Some(Amount {
            percent: sheet::percent_of(amount, cap),
            current: i32::try_from(amount).ok(),
            max: i32::try_from(cap).ok(),
        }),
    )
    .fill(theme::color(ui.ctx(), T::Mind))
    .says(crate::bar::Says {
        label: true,
        numbers: true,
        percent: false,
        words: false,
    });
    ui.add(bar.fitted(ui));
}

/// Every objective the game has stated.
pub(super) fn objectives(ui: &mut egui::Ui, state: Option<&GameState>) {
    let Some(state) = state else {
        ui.weak("Objectives unknown");
        return;
    };
    if state.objectives.is_empty() {
        ui.weak("No objectives");
    }
    for line in sheet::objectives(state) {
        ui.label(line);
    }
}
