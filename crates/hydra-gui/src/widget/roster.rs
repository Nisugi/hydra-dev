//! The Targets and Players widgets: who is in the room, one to a line,
//! with what the game says of each.
//!
//! **Targets** stacks the hostile creatures: each a link to it, marked
//! when it is the one targeted, its statuses after it, and its health as
//! a thin bar with the percent when the game states it. A dead creature,
//! an animated decoy and a bare appendage (an arm, a claw, a tentacle) are
//! left out, as `CreatureInstance::valid_target` leaves them; a line at
//! the foot can count the appendages instead. Its page chooses the bar,
//! the percent, the bar's colour from each percent up, the colour of the
//! one targeted, and how each status is said: the game's word, or
//! whatever the player puts in its place, `STN` or a glyph.
//!
//! **Players** stacks the players: each a link, what they are doing after
//! it (`hiding`, `sitting`, `appears dead`), and `[G]` before a member of
//! the character's group when asked.

use std::collections::BTreeMap;

use egui::Color32;
use hydra_model::{GameState, StatusName};
use hydra_session::Snapshot;
use hydra_ui::settings::{Row, RowKind, Value};
use serde::{Deserialize, Serialize};

use super::Clicked;
use super::described::{object_run, player_runs, say};
use crate::bar::{Amount, Bar, Says, Threshold};
use crate::theme::{self, T};

/// What the player chose for one Targets or Players widget on its page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a switch on the page, and reads as one"
)]
pub(crate) struct RosterLook {
    /// Targets: a line at the foot counting the appendages left out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) arms: bool,
    /// Players: `[G]` before each member of the character's group.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) group: bool,
    /// Targets: a thin health bar under each, when the game states it.
    #[serde(default = "yes", skip_serializing_if = "Clone::clone")]
    pub(crate) bar: bool,
    /// Targets: the health percent after the statuses.
    #[serde(default = "yes", skip_serializing_if = "Clone::clone")]
    pub(crate) percent: bool,
    /// Targets: the bar's colour from each percent up, lowest first;
    /// below them all, the health colour. None: the theme's three bands.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) thresholds: Vec<Threshold>,
    /// Targets: the colour of the one targeted; none, the accent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) current: Option<[u8; 3]>,
    /// Targets: the colour of a creature the bestiary calls a boss; none,
    /// the creature colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) boss: Option<[u8; 3]>,
    /// Players: one the room says is dead drawn faint.
    #[serde(default = "yes", skip_serializing_if = "Clone::clone")]
    pub(crate) dim_dead: bool,
    /// Targets: what stands for each status, by the game's word, where
    /// the player chose something other than the word.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) statuses: BTreeMap<String, String>,
}

const fn yes() -> bool {
    true
}

impl Default for RosterLook {
    fn default() -> Self {
        Self {
            arms: false,
            group: false,
            bar: true,
            percent: true,
            thresholds: Vec::new(),
            current: None,
            boss: None,
            dim_dead: true,
            statuses: BTreeMap::new(),
        }
    }
}

const ARMS: &str = "arms";
const GROUP: &str = "group";
const BAR: &str = "bar";
const PERCENT: &str = "percent";
const THRESHOLDS: &str = "thresholds";
const CURRENT: &str = "current";
/// See [`CURRENT`].
const BOSS: &str = "boss";
/// See [`CURRENT`].
const DIM_DEAD: &str = "dim_dead";
const STATUSES: &str = "statuses";

/// A status's word as the game says it: `natures_decay` as `natures decay`.
fn word(status: StatusName) -> String {
    status.as_str().replace('_', " ")
}

impl RosterLook {
    /// What stands for `status`: what the player chose, or its word.
    pub(crate) fn status_shown(&self, status: StatusName) -> String {
        let word = word(status);
        self.statuses.get(&word).cloned().unwrap_or(word)
    }

    /// The bar's colour at `percent` left: the player's thresholds, from
    /// each percent up; with none, the theme's health colour above half,
    /// the warning colour to a quarter, the wound colour below.
    fn health_color(&self, ctx: &egui::Context, percent: u32) -> Color32 {
        let reached = self
            .thresholds
            .iter()
            .rev()
            .find(|threshold| u32::from(threshold.from) <= percent);
        if let Some(threshold) = reached {
            let [r, g, b] = threshold.color;
            return Color32::from_rgb(r, g, b);
        }
        if !self.thresholds.is_empty() || percent > 50 {
            theme::color(ctx, T::Health)
        } else if percent > 25 {
            theme::color(ctx, T::Warning)
        } else {
            theme::color(ctx, T::Wrong)
        }
    }

    /// The colour of the one targeted.
    fn current_color(&self, ctx: &egui::Context) -> Color32 {
        self.current.map_or_else(
            || theme::color(ctx, T::Accent),
            |[r, g, b]| Color32::from_rgb(r, g, b),
        )
    }
}

fn toggle(key: &str, label: &str, help: &str, on: bool, default: bool) -> Row {
    Row {
        key: key.to_owned(),
        label: label.to_owned(),
        help: help.to_owned(),
        kind: RowKind::Toggle,
        value: Value::On(on),
        here: on != default,
        from: None,
    }
}

/// The Targets widget's rows.
pub(crate) fn targets_rows(look: Option<&RosterLook>) -> Vec<Row> {
    let default = RosterLook::default();
    let look = look.cloned().unwrap_or_default();
    vec![
        toggle(
            BAR,
            "Health bar",
            "A thin bar under each creature's line, as full as its health, when the game \
             states it.",
            look.bar,
            default.bar,
        ),
        toggle(
            PERCENT,
            "Health percent",
            "The percent left, after the statuses, when the game states it.",
            look.percent,
            default.percent,
        ),
        Row {
            key: THRESHOLDS.to_owned(),
            label: "Bar colour by health".to_owned(),
            help: "From each percent up, the bar in that row's colour, #rrggbb, until a \
                   higher row's percent; below them all, the theme's health colour. With \
                   no rows, the theme's: health above half, warning to a quarter, wound \
                   below. Put the percents your skills turn on at."
                .to_owned(),
            kind: RowKind::Table(vec!["From %".to_owned(), "Colour".to_owned()]),
            value: Value::Table(
                look.thresholds
                    .iter()
                    .map(|threshold| {
                        vec![
                            threshold.from.to_string(),
                            crate::menu::hex(threshold.color),
                        ]
                    })
                    .collect(),
            ),
            here: !look.thresholds.is_empty(),
            from: None,
        },
        Row {
            key: CURRENT.to_owned(),
            label: "Targeted colour".to_owned(),
            help: "The colour of the creature targeted now, #rrggbb; empty, the theme's accent."
                .to_owned(),
            kind: RowKind::Color,
            value: Value::Text(look.current.map(crate::menu::hex).unwrap_or_default()),
            here: look.current.is_some(),
            from: None,
        },
        Row {
            key: BOSS.to_owned(),
            label: "Boss colour".to_owned(),
            help: "The colour of a creature the bestiary calls a boss, #rrggbb, unless it \
                   is the one targeted; empty, the creature colour."
                .to_owned(),
            kind: RowKind::Color,
            value: Value::Text(look.boss.map(crate::menu::hex).unwrap_or_default()),
            here: look.boss.is_some(),
            from: None,
        },
        toggle(
            ARMS,
            "Count the appendages",
            "Arms, claws and tentacles are not listed; on, a line at the foot says how many \
             there are.",
            look.arms,
            default.arms,
        ),
        Row {
            key: STATUSES.to_owned(),
            label: "Statuses".to_owned(),
            help: "What stands for each status after a creature's name: the game's word as \
                   it comes, or put anything in its place, STN or a glyph. Every status the \
                   game can say is here."
                .to_owned(),
            kind: RowKind::Table(vec!["Status".to_owned(), "Shown as".to_owned()]),
            value: Value::Table(
                StatusName::ALL
                    .into_iter()
                    .map(|status| vec![word(status), look.status_shown(status)])
                    .collect(),
            ),
            here: !look.statuses.is_empty(),
            from: None,
        },
    ]
}

/// The Players widget's rows.
pub(crate) fn players_rows(look: Option<&RosterLook>) -> Vec<Row> {
    let group = look.is_some_and(|look| look.group);
    let dim_dead = look.is_none_or(|look| look.dim_dead);
    vec![
        toggle(
            GROUP,
            "Mark your group",
            "[G] before each player in your group.",
            group,
            false,
        ),
        toggle(
            DIM_DEAD,
            "Dim the dead",
            "A player the room says is dead is drawn faint.",
            dim_dead,
            true,
        ),
    ]
}

/// On or off, as the page writes a switch; none, `default`.
fn switch(to: Option<&str>, default: bool) -> Result<bool, String> {
    match to.map(str::trim) {
        None => Ok(default),
        Some("on") => Ok(true),
        Some("off") => Ok(false),
        Some(other) => Err(format!("`{other}` is not on or off.")),
    }
}

/// The statuses the table `written` says: each row the game's word and
/// what stands for it; a row whose second cell is empty or the word
/// itself leaves the word as it is.
fn statuses(written: &str) -> Result<BTreeMap<String, String>, String> {
    let rows: Vec<Vec<String>> =
        serde_json::from_str(written).map_err(|_| "not rows of cells".to_owned())?;
    let mut chosen = BTreeMap::new();
    for mut cells in rows {
        cells.resize(2, String::new());
        let (status, shown) = (cells[0].trim().to_owned(), cells[1].trim().to_owned());
        if status.is_empty() {
            continue;
        }
        let known = StatusName::ALL
            .into_iter()
            .any(|known| word(known) == status.to_ascii_lowercase());
        if !known {
            return Err(format!("`{status}` is not a status the game says."));
        }
        let status = status.to_ascii_lowercase();
        if !shown.is_empty() && shown != status {
            chosen.insert(status, shown);
        }
    }
    Ok(chosen)
}

/// Set the widget's `key` to `to`, or back to its own.
pub(crate) fn set(look: &mut RosterLook, key: &str, to: Option<&str>) -> Result<(), String> {
    let default = RosterLook::default();
    match key {
        ARMS => look.arms = switch(to, default.arms)?,
        GROUP => look.group = switch(to, default.group)?,
        BAR => look.bar = switch(to, default.bar)?,
        PERCENT => look.percent = switch(to, default.percent)?,
        DIM_DEAD => look.dim_dead = switch(to, default.dim_dead)?,
        BOSS => {
            look.boss = match to.map(str::trim).filter(|to| !to.is_empty()) {
                None => None,
                Some(to) => {
                    Some(crate::menu::rgb(to).ok_or_else(|| format!("`{to}` is not a colour."))?)
                }
            };
        }
        THRESHOLDS => {
            look.thresholds = match to {
                None => Vec::new(),
                Some(written) => crate::play::thresholds(written)?,
            };
        }
        CURRENT => {
            look.current = match to.map(str::trim).filter(|to| !to.is_empty()) {
                None => None,
                Some(to) => {
                    Some(crate::menu::rgb(to).ok_or_else(|| format!("`{to}` is not a colour."))?)
                }
            };
        }
        STATUSES => {
            look.statuses = match to {
                None => BTreeMap::new(),
                Some(written) => statuses(written)?,
            };
        }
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
    /// One the bestiary calls a boss.
    pub(crate) boss: bool,
    /// What the bestiary says of it, for a hint and its entry: its
    /// template's name, level and hit points.
    pub(crate) codex: Option<(String, Option<i32>, Option<String>)>,
    /// Its statuses, as the look says them.
    pub(crate) statuses: Vec<String>,
    /// Its health, 0-100, when the game states it.
    pub(crate) health: Option<u32>,
}

/// The targets in the room, in the game's order, and how many appendages
/// were left out; `None` until the game has said what is here.
pub(crate) fn targets(
    snapshot: &Snapshot,
    tags: Option<hydra_model::targetid::Style>,
    look: &RosterLook,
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
            boss: creature.is_boss(),
            codex: creature.template().map(|template| {
                (
                    template.name.clone(),
                    template.level,
                    template.max_hp.map(|hp| match hp {
                        hydra_model::state::creature::Stat::Exact(hp) => hp.to_string(),
                        hydra_model::state::creature::Stat::Range(low, high) => {
                            format!("{low}-{high}")
                        }
                    }),
                )
            }),
            statuses: creature
                .statuses(now)
                .into_iter()
                .map(|status| look.status_shown(status))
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
    look: &RosterLook,
    own: bool,
) -> Option<Clicked> {
    let Some((listed, arms)) = snapshot.and_then(|snapshot| targets(snapshot, tags, look)) else {
        ui.weak("Targets unknown");
        return None;
    };
    if listed.is_empty() {
        ui.weak("No targets");
    }
    let mut clicked = None;
    for target in &listed {
        clicked = clicked.or(draw_target(ui, target, look, own));
    }
    if look.arms && arms > 0 {
        ui.weak(format!(
            "{arms} {}",
            if arms == 1 { "appendage" } else { "appendages" }
        ));
    }
    clicked
}

/// One target: its name, a link to it, in the targeted colour when
/// targeted; its tag; its statuses; its health as a percent and a thin
/// bar when stated, as the look asks.
fn draw_target(
    ui: &mut egui::Ui,
    target: &Target,
    look: &RosterLook,
    own: bool,
) -> Option<Clicked> {
    let color = if target.current {
        look.current_color(ui.ctx())
    } else if let (true, Some([r, g, b])) = (target.boss, look.boss) {
        Color32::from_rgb(r, g, b)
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
            let mut clicked = say(ui, &[name], own);
            if let Some(tag) = &target.tag {
                ui.weak(format!("({tag})"));
            }
            // The book: a hint of its level and hit points, and its entry.
            if let (true, Some((template, level, hp))) = (own, &target.codex) {
                let hint = match (level, hp) {
                    (Some(level), Some(hp)) => format!("Level {level}, HP {hp}"),
                    (Some(level), None) => format!("Level {level}"),
                    (None, Some(hp)) => format!("HP {hp}"),
                    (None, None) => template.clone(),
                };
                if ui
                    .small_button("\u{1f4d6}")
                    .on_hover_text(format!("{hint}; its bestiary entry"))
                    .clicked()
                {
                    clicked = Some(Clicked::Command(format!("bestiary {template}")));
                }
            }
            if !target.statuses.is_empty() {
                ui.weak(target.statuses.join(", "));
            }
            if let (Some(percent), true) = (target.health, look.percent) {
                ui.weak(format!("{percent}%"));
            }
            clicked
        })
        .inner;
    if let (Some(percent), true) = (target.health, look.bar) {
        let bar = Bar::new(
            &target.name,
            Some(Amount {
                percent,
                current: None,
                max: None,
            }),
        )
        .fill(look.health_color(ui.ctx(), percent))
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

/// Draw the Players list for `state`; links live when `own`.
pub(super) fn draw_players(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    look: &RosterLook,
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
        // The dead drawn faint: the room says `who appears dead`.
        let dead = look.dim_dead
            && player
                .status
                .as_ref()
                .is_some_and(|status| status.as_str().contains("dead"));
        let color = if dead {
            color.gamma_multiply(0.45)
        } else {
            color
        };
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
        set(&mut look, "bar", Some("off")).expect("off");
        set(&mut look, "percent", Some("off")).expect("off");
        assert!(look.arms && look.group && !look.bar && !look.percent);
        assert_eq!(targets_rows(Some(&look))[0].value, Value::On(false));
        assert_eq!(players_rows(Some(&look))[0].value, Value::On(true));
        set(&mut look, "arms", None).expect("back");
        set(&mut look, "bar", None).expect("back");
        assert!(!look.arms && look.bar);
        assert!(set(&mut look, "arms", Some("maybe")).is_err());
        assert!(set(&mut look, "colour", Some("on")).is_err());
    }

    /// A status shown as the player wrote, the rest as the game's words;
    /// a word that is not a status refused; the table lists every one.
    #[test]
    fn statuses_are_shown_as_written() {
        let mut look = RosterLook::default();
        let table =
            r#"[["stunned","STN"],["prone",""],["webbed","webbed"],["natures decay","leaf"]]"#;
        set(&mut look, "statuses", Some(table)).expect("set");
        assert_eq!(look.status_shown(StatusName::Stunned), "STN");
        assert_eq!(look.status_shown(StatusName::Prone), "prone");
        assert_eq!(look.status_shown(StatusName::Webbed), "webbed");
        assert_eq!(look.statuses.len(), 2, "only what differs is kept");
        assert!(set(&mut look, "statuses", Some(r#"[["sleepy","Z"]]"#)).is_err());
        let rows = targets_rows(Some(&look));
        let table = rows
            .iter()
            .find(|row| row.key == "statuses")
            .expect("a row");
        assert!(table.here);
        if let Value::Table(rows) = &table.value {
            assert_eq!(rows.len(), StatusName::ALL.len());
            assert!(rows.contains(&vec!["stunned".to_owned(), "STN".to_owned()]));
        } else {
            panic!("a table");
        }
        set(&mut look, "statuses", None).expect("back");
        assert!(look.statuses.is_empty());
    }

    /// The bar's colour comes from the thresholds from each percent up,
    /// and the theme's bands with none; the targeted colour is chosen.
    #[test]
    fn colours_follow_the_thresholds_and_the_choice() {
        let ctx = egui::Context::default();
        let mut look = RosterLook::default();
        set(
            &mut look,
            "thresholds",
            Some(r##"[["75","#00ff00"],["40","#ffff00"]]"##),
        )
        .expect("set");
        assert_eq!(look.thresholds.len(), 2);
        assert_eq!(look.thresholds[0].from, 40, "lowest first");
        assert_eq!(look.health_color(&ctx, 80), Color32::from_rgb(0, 255, 0));
        assert_eq!(look.health_color(&ctx, 50), Color32::from_rgb(255, 255, 0));
        assert_eq!(
            look.health_color(&ctx, 10),
            theme::color(&ctx, T::Health),
            "below them all, the health colour"
        );
        set(&mut look, "current", Some("#102030")).expect("set");
        assert_eq!(look.current, Some([0x10, 0x20, 0x30]));
        assert_eq!(
            look.current_color(&ctx),
            Color32::from_rgb(0x10, 0x20, 0x30)
        );
        set(&mut look, "current", Some("")).expect("empty is none");
        assert_eq!(look.current, None);
        set(&mut look, "boss", Some("#ff0000")).expect("set");
        assert_eq!(look.boss, Some([0xff, 0, 0]));
        assert!(set(&mut look, "boss", Some("red")).is_err());
        set(&mut look, "dim_dead", Some("off")).expect("off");
        assert!(!look.dim_dead);
        set(&mut look, "dim_dead", None).expect("back");
        assert!(look.dim_dead, "on unless chosen");
        assert!(set(&mut look, "thresholds", Some(r##"[["x","#000000"]]"##)).is_err());
    }
}
