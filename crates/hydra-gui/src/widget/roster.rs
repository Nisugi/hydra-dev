//! The Targets and Players widgets: who is in the room, one to a line,
//! with what the game says of each.
//!
//! **Targets** stacks the hostile creatures: each a link to it, marked
//! when it is the one targeted, its statuses after it, and its health as
//! a thin bar with the percent when the game states it. A dead creature,
//! an animated decoy and a bare appendage (an arm, a claw, a tentacle) are
//! left out, as `CreatureInstance::valid_target` leaves them; a line at
//! the foot can count the appendages instead.
//!
//! **Players** stacks the players: each a link, what they are doing after
//! it (`hiding`, `sitting`, `appears dead`), and `[G]` before a member of
//! the character's group when asked.

use egui::Color32;
use hydra_model::GameState;
use hydra_session::Snapshot;
use hydra_ui::settings::{Row, RowKind, Value};
use serde::{Deserialize, Serialize};

use super::Clicked;
use super::described::{object_run, player_runs, say};
use crate::bar::{Amount, Bar, Says};
use crate::theme::{self, T};

/// What the player chose for one Targets or Players widget on its page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RosterLook {
    /// Targets: a line at the foot counting the appendages left out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) arms: bool,
    /// Players: `[G]` before each member of the character's group.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) group: bool,
}

const ARMS: &str = "arms";
const GROUP: &str = "group";

/// The Targets widget's rows.
pub(crate) fn targets_rows(look: Option<&RosterLook>) -> Vec<Row> {
    let arms = look.is_some_and(|look| look.arms);
    vec![Row {
        key: ARMS.to_owned(),
        label: "Count the appendages".to_owned(),
        help: "Arms, claws and tentacles are not listed; on, a line at the foot says how \
               many there are."
            .to_owned(),
        kind: RowKind::Toggle,
        value: Value::On(arms),
        here: arms,
        from: None,
    }]
}

/// The Players widget's rows.
pub(crate) fn players_rows(look: Option<&RosterLook>) -> Vec<Row> {
    let group = look.is_some_and(|look| look.group);
    vec![Row {
        key: GROUP.to_owned(),
        label: "Mark your group".to_owned(),
        help: "[G] before each player in your group.".to_owned(),
        kind: RowKind::Toggle,
        value: Value::On(group),
        here: group,
        from: None,
    }]
}

/// Set the widget's `key` to `to`, or back to its own.
pub(crate) fn set(look: &mut RosterLook, key: &str, to: Option<&str>) -> Result<(), String> {
    let on = match to.map(str::trim) {
        None | Some("off") => false,
        Some("on") => true,
        Some(other) => return Err(format!("`{other}` is not on or off.")),
    };
    match key {
        ARMS => look.arms = on,
        GROUP => look.group = on,
        other => return Err(format!("The list has no setting {other}.")),
    }
    Ok(())
}

/// One creature as the Targets list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) name: String,
    pub(crate) id: i64,
    pub(crate) noun: Option<String>,
    /// Its tag (`.targetid`), when shown.
    pub(crate) tag: Option<String>,
    /// The one targeted now.
    pub(crate) current: bool,
    /// Its statuses, in words.
    pub(crate) statuses: Vec<String>,
    /// Its health, 0-100, when the game states it.
    pub(crate) health: Option<u32>,
}

/// The targets in the room, in the game's order, and how many appendages
/// were left out; `None` until the game has said what is here.
pub(crate) fn targets(
    snapshot: &Snapshot,
    tags: Option<hydra_model::targetid::Style>,
) -> Option<(Vec<Target>, usize)> {
    let state = &snapshot.state;
    state.room.component("room objs")?;
    let now = state.game_time_now();
    let current = state.targeting.current();
    let mut arms = 0;
    let mut listed = Vec::new();
    for creature in state.creatures().in_room() {
        if creature.hostile_when_first_seen() != Some(true) {
            continue;
        }
        if creature.appendage() {
            arms += 1;
            continue;
        }
        if !creature.valid_target() {
            continue;
        }
        let tag = tags.and_then(|style| {
            let (mark, health) = hydra_model::targetid::of(creature)?;
            Some(hydra_model::targetid::tag(mark, style, Some(health)))
        });
        let health = creature.hp_is_stated().then(|| {
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "rounded and clamped to 0-100 in the same expression"
            )]
            let percent = creature.hp_percent().clamp(0.0, 100.0).round() as u32;
            percent
        });
        // Named as the room's line names it, `a kobold`, article and all,
        // where it does; by its link's words alone otherwise.
        let said = state
            .room
            .creatures
            .iter()
            .find(|item| item.id.parse::<i64>().ok() == Some(creature.id));
        listed.push(Target {
            name: said.map_or_else(|| creature.name.clone(), |item| item.text.clone()),
            id: creature.id,
            noun: creature.noun.clone(),
            tag,
            current: current == Some(creature.id),
            statuses: creature
                .statuses(now)
                .into_iter()
                .map(|status| status.as_str().replace('_', " "))
                .collect(),
            health,
        });
    }
    Some((listed, arms))
}

/// Draw the Targets list for `snapshot`; links live when `own`.
pub(super) fn draw_targets(
    ui: &mut egui::Ui,
    snapshot: Option<&Snapshot>,
    tags: Option<hydra_model::targetid::Style>,
    look: RosterLook,
    own: bool,
) -> Option<Clicked> {
    let Some((listed, arms)) = snapshot.and_then(|snapshot| targets(snapshot, tags)) else {
        ui.weak("Targets unknown");
        return None;
    };
    if listed.is_empty() {
        ui.weak("No targets");
    }
    let mut clicked = None;
    for target in &listed {
        clicked = clicked.or(draw_target(ui, target, own));
    }
    if look.arms && arms > 0 {
        ui.weak(format!(
            "{arms} {}",
            if arms == 1 { "appendage" } else { "appendages" }
        ));
    }
    clicked
}

/// One target: its name, a link to it, in the accent when targeted; its
/// tag; its statuses; its health as a thin bar and a percent when stated.
fn draw_target(ui: &mut egui::Ui, target: &Target, own: bool) -> Option<Clicked> {
    let color = if target.current {
        theme::color(ui.ctx(), T::Accent)
    } else {
        theme::color(ui.ctx(), T::Creature)
    };
    let clicked = ui
        .horizontal_wrapped(|ui| {
            if target.current {
                ui.colored_label(color, "\u{25b8}");
            }
            let id = target.id.to_string();
            let name = object_run(
                &target.name,
                (&id, target.noun.as_deref().unwrap_or_default()),
                color,
            );
            let clicked = say(ui, &[name], own);
            if let Some(tag) = &target.tag {
                ui.weak(format!("({tag})"));
            }
            if !target.statuses.is_empty() {
                ui.weak(target.statuses.join(", "));
            }
            if let Some(percent) = target.health {
                ui.weak(format!("{percent}%"));
            }
            clicked
        })
        .inner;
    if let Some(percent) = target.health {
        let bar = Bar::new(
            &target.name,
            Some(Amount {
                percent,
                current: None,
                max: None,
            }),
        )
        .fill(health_color(ui.ctx(), percent))
        .size([ui.available_width(), 6.0])
        .says(Says {
            label: false,
            numbers: false,
            percent: false,
            words: false,
        });
        ui.add(bar);
    }
    clicked
}

/// The bar's colour for `percent` left: the health colour while it is
/// above half, the warning colour to a quarter, and the wound colour below.
fn health_color(ctx: &egui::Context, percent: u32) -> Color32 {
    if percent > 50 {
        theme::color(ctx, T::Health)
    } else if percent > 25 {
        theme::color(ctx, T::Warning)
    } else {
        theme::color(ctx, T::Wrong)
    }
}

/// Draw the Players list for `state`; links live when `own`.
pub(super) fn draw_players(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    look: RosterLook,
    own: bool,
) -> Option<Clicked> {
    let Some(state) = state.filter(|state| state.room.saw_players()) else {
        ui.weak("Players unknown");
        return None;
    };
    if state.room.players.is_empty() {
        ui.weak("No players");
    }
    let color = theme::color(ui.ctx(), T::Player);
    let mut clicked = None;
    for player in &state.room.players {
        let grouped = look.group && state.group.contains(&player.id);
        let here = ui
            .horizontal_wrapped(|ui| {
                if grouped {
                    ui.colored_label(theme::color(ui.ctx(), T::Accent), "[G]");
                }
                let clicked = say(ui, &player_runs(player, color), own);
                if let Some(status) = &player.status {
                    ui.weak(status.as_str());
                }
                clicked
            })
            .inner;
        clicked = clicked.or(here);
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rows_switch() {
        let mut look = RosterLook::default();
        set(&mut look, "arms", Some("on")).expect("on");
        set(&mut look, "group", Some("on")).expect("on");
        assert_eq!(
            look,
            RosterLook {
                arms: true,
                group: true
            }
        );
        assert_eq!(targets_rows(Some(&look))[0].value, Value::On(true));
        assert_eq!(players_rows(Some(&look))[0].value, Value::On(true));
        set(&mut look, "arms", None).expect("back");
        assert!(!look.arms);
        assert!(set(&mut look, "arms", Some("maybe")).is_err());
        assert!(set(&mut look, "colour", Some("on")).is_err());
    }
}
