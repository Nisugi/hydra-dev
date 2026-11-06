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

/// The experience numbers the game has told, each row as `looks` has it:
/// the field experience a bar against its most, the rest lines.
pub(super) fn experience(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    looks: &hydra_board::rows::RowLooks,
) {
    let found = state.map(sheet::experience_rows).unwrap_or_default();
    if found.is_empty() {
        ui.weak("Experience unknown");
    }
    figures(ui, found, looks);
}

/// The Experience totals widget's rows as its page names them, for
/// `state`'s character: those the game has told.
pub(crate) fn experience_rows(state: Option<&GameState>) -> Vec<super::rows::Named> {
    named(&state.map(sheet::experience_rows).unwrap_or_default())
}

/// `found` drawn a row each as `looks` has it: a gauge as a bar in the
/// mind's colour, a line as its number.
fn figures(ui: &mut egui::Ui, found: Vec<Resource>, looks: &hydra_board::rows::RowLooks) {
    for figure in found {
        let look = looks.of(figure.key());
        match figure {
            Resource::Gauge {
                label, amount, cap, ..
            } => super::rows::gauge(
                ui,
                &look,
                &label,
                Some(super::rows::amount_of(amount, cap)),
                T::Mind,
            ),
            Resource::Line { label, amount, .. } => {
                super::rows::line(ui, &look, &label, (&sheet::grouped(amount), Some(amount)));
            }
        }
    }
}

/// `found` as a page names them.
fn named(found: &[Resource]) -> Vec<super::rows::Named> {
    found
        .iter()
        .map(|figure| super::rows::Named {
            key: figure.key().to_owned(),
            name: figure.label().to_owned(),
            kind: if figure.is_gauge() {
                super::rows::Kind::Bar
            } else {
                super::rows::Kind::Line
            },
        })
        .collect()
}

/// The resource the character's profession gathers, and its kin, each row
/// as `looks` has it: shown or not, its label, its colours.
pub(super) fn resources(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    looks: &hydra_board::rows::RowLooks,
) {
    let found = state.map(sheet::resources).unwrap_or_default();
    if found.is_empty() {
        ui.weak("Resources unknown");
    }
    figures(ui, found, looks);
}

/// The Resources widget's rows as its page names them, for `state`'s
/// character: those it has.
pub(crate) fn resource_rows(state: Option<&GameState>) -> Vec<super::rows::Named> {
    named(&state.map(sheet::resources).unwrap_or_default())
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
