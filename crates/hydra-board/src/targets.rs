//! The Targets list, as the window's widget and the page's panel both
//! show it: which creatures in the room are targets, and the look the
//! player chose for them on the widget's page, read from the character's
//! layout file so the page shows what the window shows.
//!
//! A line names a creature (whole, without its article, its noun, or its
//! noun once the line is full), its statuses (each as the player says it,
//! in its colour, the most important first and no more than chosen) and
//! its health percent, in the order chosen; a thin bar under it as tall
//! as chosen, its colour from each percent up.

use std::path::Path;

use hydra_model::{GameState, StatusName, targetid};
use serde::{Deserialize, Deserializer, Serialize};

/// From `from` percent up, a bar fills in `color`, until a higher
/// threshold takes over.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Threshold {
    /// The percent it begins at, 0-100.
    pub from: u8,
    /// Its colour, red, green and blue.
    pub color: [u8; 3],
}

/// How a creature's name is said on its line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NameShown {
    /// As the room's line names it, article and all: `a kobold warrior`.
    #[default]
    Full,
    /// Without its article: `kobold warrior`.
    Bare,
    /// Its noun alone: `warrior`.
    Noun,
    /// Whole while the line has room for it with the rest; the noun once
    /// it would wrap.
    Fit,
}

/// Each way a name is said: as a page writes it, and as it calls it.
pub const NAMES: [(NameShown, &str, &str); 4] = [
    (NameShown::Full, "full", "Full name"),
    (NameShown::Bare, "bare", "Name without article"),
    (NameShown::Noun, "noun", "Noun"),
    (NameShown::Fit, "fit", "Noun when the line is full"),
];

impl NameShown {
    /// As a page writes it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        NAMES
            .iter()
            .find(|(name, _, _)| *name == self)
            .map_or("full", |(_, written, _)| written)
    }

    /// The way `written` names.
    ///
    /// # Errors
    ///
    /// A word that is not one of the ways.
    pub fn parse(written: &str) -> Result<Self, String> {
        NAMES
            .iter()
            .find(|(_, candidate, _)| *candidate == written.trim())
            .map(|(name, _, _)| *name)
            .ok_or_else(|| format!("`{written}` is not a way to say a name."))
    }
}

/// One of the three parts of a creature's line, put in the order chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    /// The name, with its mark when targeted, its tag and its book.
    Name,
    /// Its statuses.
    Statuses,
    /// Its health percent.
    Health,
}

/// Each part: as a page writes it, and as it calls it.
pub const PARTS: [(Part, &str, &str); 3] = [
    (Part::Name, "name", "Name"),
    (Part::Statuses, "statuses", "Statuses"),
    (Part::Health, "health", "Health percent"),
];

/// The parts in the order they come unless chosen.
pub const ORDER: [Part; 3] = [Part::Name, Part::Statuses, Part::Health];

impl Part {
    /// As a page writes it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        PARTS
            .iter()
            .find(|(part, _, _)| *part == self)
            .map_or("name", |(_, written, _)| written)
    }

    /// The part `written` names.
    ///
    /// # Errors
    ///
    /// A word that is not one of the parts.
    pub fn parse(written: &str) -> Result<Self, String> {
        PARTS
            .iter()
            .find(|(_, candidate, _)| *candidate == written.trim())
            .map(|(part, _, _)| *part)
            .ok_or_else(|| format!("`{written}` is not a part of the line."))
    }
}

/// What the player chose for one status: what stands for it and its
/// colour, each kept only where chosen; its place in the list is its
/// importance, first the most.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusLook {
    /// The game's word, `natures decay`.
    pub status: String,
    /// What stands for it; none, the word.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shown: Option<String>,
    /// Its colour; none, faint text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    /// The colour behind it; none, nothing behind it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<[u8; 3]>,
}

/// A status as a target's line shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusShown {
    /// What stands for it.
    pub words: String,
    /// Its colour; none, faint text.
    pub color: Option<[u8; 3]>,
    /// The colour behind it; none, nothing behind it.
    pub background: Option<[u8; 3]>,
}

/// The statuses as a layout file writes them: the list, or the map of
/// word to what stands for it that an older file holds.
#[derive(Deserialize)]
#[serde(untagged)]
enum StatusesWritten {
    Listed(Vec<StatusLook>),
    Mapped(std::collections::BTreeMap<String, String>),
}

fn read_statuses<'de, D: Deserializer<'de>>(reader: D) -> Result<Vec<StatusLook>, D::Error> {
    Ok(match StatusesWritten::deserialize(reader)? {
        StatusesWritten::Listed(listed) => listed,
        StatusesWritten::Mapped(mapped) => mapped
            .into_iter()
            .map(|(status, shown)| StatusLook {
                status,
                shown: Some(shown),
                color: None,
                background: None,
            })
            .collect(),
    })
}

/// How tall the health bar is unless chosen, points.
pub const BAR_HEIGHT: u32 = 6;

/// What the player chose for a Targets list on its page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a switch on the page, and reads as one"
)]
pub struct TargetsLook {
    /// A line at the foot counting the appendages left out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub arms: bool,
    /// How each creature's name is said.
    #[serde(default, skip_serializing_if = "is_default")]
    pub name: NameShown,
    /// The bestiary's book after the name, a hint of its level and hit
    /// points and a way to its entry.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub book: bool,
    /// The order of the name, the statuses and the percent on the line,
    /// each once.
    #[serde(default = "order", skip_serializing_if = "is_order")]
    pub order: [Part; 3],
    /// A thin health bar under each, when the game states it.
    #[serde(default = "yes", skip_serializing_if = "Clone::clone")]
    pub bar: bool,
    /// How tall the bar is, points.
    #[serde(default = "bar_height", skip_serializing_if = "is_bar_height")]
    pub height: u32,
    /// The health percent on the line.
    #[serde(default = "yes", skip_serializing_if = "Clone::clone")]
    pub percent: bool,
    /// The bar's colour from each percent up, lowest first; below them
    /// all, the health colour. None: the theme's three bands.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub thresholds: Vec<Threshold>,
    /// The colour of the one targeted; none, the accent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<[u8; 3]>,
    /// The colour of a creature the bestiary calls a boss; none, the
    /// creature colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boss: Option<[u8; 3]>,
    /// How many of a creature's statuses are shown at most, the most
    /// important first; 0, all of them.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub shown: u32,
    /// A line longer than the widget wraps onto the next; off, it is cut
    /// at the edge, the statuses that matter first.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wrap: bool,
    /// The statuses the player chose something for, in their order of
    /// importance; every status not here comes after them, in the game's
    /// order, as its word and faint.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "read_statuses"
    )]
    pub statuses: Vec<StatusLook>,
}

const fn yes() -> bool {
    true
}

const fn order() -> [Part; 3] {
    ORDER
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if hands a reference"
)]
fn is_order(order: &[Part; 3]) -> bool {
    *order == ORDER
}

const fn bar_height() -> u32 {
    BAR_HEIGHT
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if hands a reference"
)]
fn is_bar_height(height: &u32) -> bool {
    *height == BAR_HEIGHT
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if hands a reference"
)]
fn is_zero(n: &u32) -> bool {
    *n == 0
}

fn is_default<D: Default + PartialEq>(value: &D) -> bool {
    *value == D::default()
}

impl Default for TargetsLook {
    fn default() -> Self {
        Self {
            arms: false,
            name: NameShown::Full,
            book: false,
            order: ORDER,
            bar: true,
            height: BAR_HEIGHT,
            percent: true,
            thresholds: Vec::new(),
            current: None,
            boss: None,
            shown: 0,
            wrap: false,
            statuses: Vec::new(),
        }
    }
}

/// A status's word as the game says it: `natures_decay` as `natures decay`.
#[must_use]
pub fn word(status: StatusName) -> String {
    status.as_str().replace('_', " ")
}

/// The status a word names, or none for a word that is not a status.
#[must_use]
pub fn status_named(written: &str) -> Option<StatusName> {
    let wanted = written.trim().to_ascii_lowercase();
    StatusName::ALL
        .into_iter()
        .find(|known| word(*known) == wanted)
}

impl TargetsLook {
    /// Every status in its order of importance: those chosen first, as
    /// chosen, then the rest as their words.
    #[must_use]
    pub fn listed(&self) -> Vec<StatusLook> {
        let mut listed: Vec<StatusLook> = self
            .statuses
            .iter()
            .filter(|look| status_named(&look.status).is_some())
            .cloned()
            .collect();
        for status in StatusName::ALL {
            let word = word(status);
            if !listed.iter().any(|look| look.status == word) {
                listed.push(StatusLook {
                    status: word,
                    shown: None,
                    color: None,
                    background: None,
                });
            }
        }
        listed
    }

    fn chosen(&self, status: StatusName) -> Option<&StatusLook> {
        let word = word(status);
        self.statuses.iter().find(|look| look.status == word)
    }

    /// What stands for `status`: what the player chose, or its word.
    #[must_use]
    pub fn status_shown(&self, status: StatusName) -> String {
        self.chosen(status)
            .and_then(|look| look.shown.clone())
            .unwrap_or_else(|| word(status))
    }

    /// The colour of `status`, when the player chose one.
    #[must_use]
    pub fn status_color(&self, status: StatusName) -> Option<[u8; 3]> {
        self.chosen(status).and_then(|look| look.color)
    }

    /// Where `status` stands in importance: 0 the most.
    fn importance(&self, status: StatusName) -> usize {
        let word = word(status);
        self.listed()
            .iter()
            .position(|look| look.status == word)
            .unwrap_or(usize::MAX)
    }

    /// `statuses` as the line shows them: the most important first, no
    /// more than chosen, each as it is said and in its colour.
    #[must_use]
    pub fn statuses_shown(&self, mut statuses: Vec<StatusName>) -> Vec<StatusShown> {
        statuses.sort_by_key(|status| self.importance(*status));
        if self.shown > 0 {
            statuses.truncate(self.shown as usize);
        }
        statuses
            .into_iter()
            .map(|status| StatusShown {
                words: self.status_shown(status),
                color: self.status_color(status),
                background: self.chosen(status).and_then(|look| look.background),
            })
            .collect()
    }

    /// The bar's colour at `percent` left from the player's thresholds,
    /// from each percent up; none where no threshold is reached, or none
    /// was chosen, when the theme's colours say.
    #[must_use]
    pub fn threshold_color(&self, percent: u32) -> Option<[u8; 3]> {
        self.thresholds
            .iter()
            .rev()
            .find(|threshold| u32::from(threshold.from) <= percent)
            .map(|threshold| threshold.color)
    }

    /// The look `character`'s layout on `instance` in `layouts` gives its
    /// first Targets widget: the one the page follows. The look unless
    /// chosen when there is no layout, no Targets widget placed, or
    /// nothing chosen for it.
    #[must_use]
    pub fn load(layouts: &Path, instance: Option<&str>, character: &str) -> Self {
        let read = |path: std::path::PathBuf| -> Option<Self> {
            let text = std::fs::read_to_string(path).ok()?;
            let layout: serde_json::Value = serde_json::from_str(&text).ok()?;
            Self::in_layout(&layout)
        };
        read(crate::kept::file(layouts, instance, character))
            .or_else(|| instance.and_then(|_| read(crate::kept::file(layouts, None, character))))
            .unwrap_or_default()
    }

    /// The look `layout` gives its first Targets widget, by the lowest id
    /// placed, from its rosters.
    fn in_layout(layout: &serde_json::Value) -> Option<Self> {
        let mut ids = Vec::new();
        placed_targets(layout, &mut ids);
        let id = ids.into_iter().min()?;
        let look = layout.get("rosters")?.get(id.to_string())?;
        serde_json::from_value(look.clone()).ok()
    }
}

/// The ids of every Targets widget placed in `value`, wherever it is.
fn placed_targets(value: &serde_json::Value, ids: &mut Vec<u64>) {
    match value {
        serde_json::Value::Object(fields) => {
            if fields.get("widget").and_then(|widget| widget.as_str()) == Some("creatures")
                && let Some(id) = fields.get("id").and_then(serde_json::Value::as_u64)
            {
                ids.push(id);
            }
            for field in fields.values() {
                placed_targets(field, ids);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                placed_targets(item, ids);
            }
        }
        _ => {}
    }
}

/// One creature as the Targets list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    /// Its name as the room's line says it, article and all.
    pub name: String,
    /// Its id.
    pub id: i64,
    /// Its noun, as the game tags it.
    pub noun: Option<String>,
    /// Its tag (`.targetid`), when shown.
    pub tag: Option<String>,
    /// The one targeted now.
    pub current: bool,
    /// One the bestiary calls a boss.
    pub boss: bool,
    /// What the bestiary says of it, for a hint and its entry: its
    /// template's name, level and hit points.
    pub codex: Option<(String, Option<i32>, Option<String>)>,
    /// Its statuses, as the look says them: the most important first, no
    /// more than it shows, each in its colour when one was chosen.
    pub statuses: Vec<StatusShown>,
    /// Its health, 0-100, when the game states it.
    pub health: Option<u32>,
}

impl Target {
    /// Its name without its article: `a kobold` as `kobold`.
    #[must_use]
    pub fn bare(&self) -> &str {
        let name = self.name.trim();
        match name.split_once(' ') {
            Some((article, rest))
                if ["a", "an", "the", "some"].contains(&article.to_ascii_lowercase().as_str()) =>
            {
                rest.trim_start()
            }
            _ => name,
        }
    }

    /// Its noun: as the game tags it, or its name's last word.
    #[must_use]
    pub fn noun(&self) -> &str {
        self.noun
            .as_deref()
            .filter(|noun| !noun.is_empty())
            .or_else(|| self.name.split_whitespace().last())
            .unwrap_or(&self.name)
    }

    /// Its name as `how` says it, `fits` telling whether the whole name
    /// has room on the line.
    pub fn named(&self, how: NameShown, fits: impl FnOnce() -> bool) -> &str {
        match how {
            NameShown::Full => &self.name,
            NameShown::Bare => self.bare(),
            NameShown::Noun => self.noun(),
            NameShown::Fit => {
                if fits() {
                    &self.name
                } else {
                    self.noun()
                }
            }
        }
    }

    /// The bestiary's hint of it: its level and hit points, or its
    /// template's name when neither is known.
    #[must_use]
    pub fn hint(&self) -> Option<String> {
        let (template, level, hp) = self.codex.as_ref()?;
        Some(match (level, hp) {
            (Some(level), Some(hp)) => format!("Level {level}, HP {hp}"),
            (Some(level), None) => format!("Level {level}"),
            (None, Some(hp)) => format!("HP {hp}"),
            (None, None) => template.clone(),
        })
    }
}

/// The targets in `state`'s room, in the game's order, and how many
/// appendages were left out; `None` until the game has said what is here.
/// A dead creature, an animated decoy and a bare appendage are left out.
#[must_use]
pub fn targets(
    state: &GameState,
    tags: Option<targetid::Style>,
    look: &TargetsLook,
) -> Option<(Vec<Target>, usize)> {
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
            let (mark, health) = targetid::of(creature)?;
            Some(targetid::tag(mark, style, Some(health)))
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
            statuses: look.statuses_shown(creature.statuses(now)),
            health,
        });
    }
    Some((listed, arms))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(name: &str, noun: Option<&str>) -> Target {
        Target {
            name: name.to_owned(),
            id: 1,
            noun: noun.map(str::to_owned),
            tag: None,
            current: false,
            boss: false,
            codex: None,
            statuses: Vec::new(),
            health: None,
        }
    }

    /// The name is said each way; a name with no noun tagged and no
    /// article is itself.
    #[test]
    fn a_name_is_said_each_way() {
        let warrior = target("an ancient kobold warrior", Some("warrior"));
        assert_eq!(
            warrior.named(NameShown::Full, || true),
            "an ancient kobold warrior"
        );
        assert_eq!(
            warrior.named(NameShown::Bare, || true),
            "ancient kobold warrior"
        );
        assert_eq!(warrior.named(NameShown::Noun, || true), "warrior");
        assert_eq!(
            warrior.named(NameShown::Fit, || true),
            "an ancient kobold warrior"
        );
        assert_eq!(warrior.named(NameShown::Fit, || false), "warrior");
        let kobold = target("kobold", None);
        assert_eq!(kobold.bare(), "kobold");
        assert_eq!(kobold.noun(), "kobold");
        assert_eq!(NameShown::parse("bare"), Ok(NameShown::Bare));
        assert!(NameShown::parse("short").is_err());
        assert_eq!(Part::parse("health"), Ok(Part::Health));
        assert_eq!(Part::Statuses.as_str(), "statuses");
    }

    /// The chosen statuses come first in their order, the rest after in
    /// the game's; a line shows the most important first and no more than
    /// chosen; the look reads from an older file's map, and reads back as
    /// written.
    #[test]
    fn statuses_are_ranked_and_capped() {
        let mut look = TargetsLook {
            statuses: vec![
                StatusLook {
                    status: "stunned".to_owned(),
                    shown: Some("STN".to_owned()),
                    color: Some([255, 0, 0]),
                    background: Some([0, 0, 64]),
                },
                StatusLook {
                    status: "prone".to_owned(),
                    shown: None,
                    color: None,
                    background: None,
                },
            ],
            ..TargetsLook::default()
        };
        assert_eq!(look.listed().len(), StatusName::ALL.len());
        assert_eq!(look.listed()[0].status, "stunned");
        assert_eq!(look.listed()[1].status, "prone");
        assert_eq!(look.status_shown(StatusName::Stunned), "STN");
        assert_eq!(look.status_color(StatusName::Stunned), Some([255, 0, 0]));
        assert_eq!(look.status_shown(StatusName::Webbed), "webbed");
        let shown = look.statuses_shown(vec![
            StatusName::Webbed,
            StatusName::Prone,
            StatusName::Stunned,
        ]);
        let words: Vec<&str> = shown.iter().map(|status| status.words.as_str()).collect();
        assert_eq!(words, ["STN", "prone", "webbed"]);
        assert_eq!(shown[0].background, Some([0, 0, 64]));
        assert_eq!(shown[1].background, None);
        look.shown = 2;
        assert_eq!(
            look.statuses_shown(vec![
                StatusName::Webbed,
                StatusName::Prone,
                StatusName::Stunned
            ])
            .len(),
            2
        );
        let older: TargetsLook =
            serde_json::from_str(r#"{"statuses":{"stunned":"STN"}}"#).expect("an older file");
        assert_eq!(older.status_shown(StatusName::Stunned), "STN");
        let written = serde_json::to_string(&look).expect("written");
        let read: TargetsLook = serde_json::from_str(&written).expect("read back");
        assert_eq!(read, look);
        assert_eq!(
            serde_json::to_string(&TargetsLook::default()).expect("written"),
            "{}",
            "nothing chosen writes nothing"
        );
    }

    /// The look comes from the layout's first Targets widget, by the
    /// lowest id placed, wherever it sits; a layout with none, or none,
    /// gives the look unless chosen.
    #[test]
    fn the_look_is_read_from_the_layout() {
        let layout: serde_json::Value = serde_json::json!({
            "version": 2,
            "holders": [
                {"id": 7, "holds": {"one": {"id": 9, "widget": "creatures"}}},
                {"id": 3, "holds": {"custom": {"cells": [
                    {"placed": {"id": 4, "widget": "creatures"}},
                    {"placed": {"id": 5, "widget": "players"}}
                ]}}}
            ],
            "rosters": {
                "4": {"name": "noun", "shown": 2, "group": true},
                "9": {"name": "bare"}
            }
        });
        let look = TargetsLook::in_layout(&layout).expect("a look");
        assert_eq!(look.name, NameShown::Noun);
        assert_eq!(look.shown, 2);
        assert!(TargetsLook::in_layout(&serde_json::json!({"holders": []})).is_none());
        let dir = std::env::temp_dir().join(format!("hydra-targets-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder");
        assert_eq!(
            TargetsLook::load(&dir, Some("GS4"), "Nobody"),
            TargetsLook::default()
        );
        std::fs::write(
            crate::kept::file(&dir, Some("GS4"), "Nobody"),
            layout.to_string(),
        )
        .expect("written");
        assert_eq!(
            TargetsLook::load(&dir, Some("GS4"), "Nobody").name,
            NameShown::Noun
        );
        std::fs::remove_dir_all(&dir).expect("gone");
    }

    /// The bar's colour comes from the thresholds from each percent up,
    /// none below them all.
    #[test]
    fn the_bar_colour_follows_the_thresholds() {
        let look = TargetsLook {
            thresholds: vec![
                Threshold {
                    from: 40,
                    color: [255, 255, 0],
                },
                Threshold {
                    from: 75,
                    color: [0, 255, 0],
                },
            ],
            ..TargetsLook::default()
        };
        assert_eq!(look.threshold_color(80), Some([0, 255, 0]));
        assert_eq!(look.threshold_color(50), Some([255, 255, 0]));
        assert_eq!(look.threshold_color(10), None);
        assert_eq!(TargetsLook::default().threshold_color(80), None);
    }
}
