//! The effect lists, with the character's tracked effects: the four lists
//! (Active spells, Buffs, Debuffs, Cooldowns), the Missing widget, and the
//! Timers panel that merges them.
//!
//! Each effect up is a bar: its name, or its tracked label, and its time
//! left, in its tracked colour, its spell's circle's, or its list's. A
//! tracked one with a command runs it when clicked. A tracked effect with
//! missing on that is not up is listed under *Missing* at the top of its
//! list, and in the Missing widget. The tracked effects are the
//! character's, kept beside its layout by the windows, where they are
//! tracked and changed; a terminal reads them.
//!
//! The Timers panel merges the buffs, debuffs and cooldowns, each row
//! marked with its list's glyph, after the player's own custom timers.

use std::collections::BTreeMap;
use std::path::Path;

use hydra_model::state::custom_timers::List;
use hydra_model::{Effect, GameState};
use hydra_ui::theme::Token;
use hydra_ui::widget::{Category, clock};
use ratatui::style::Color;
use serde::Deserialize;

use super::{Row, Seen, button, gauge_row, note, tinted, word};
use crate::theme::rgb;

/// The tracked effects' file's version: one of another is not read.
const VERSION: u32 = 1;

/// A character's tracked effects, as the windows keep them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
struct Tracking {
    version: u32,
    /// Each, in the order tracked.
    #[serde(default)]
    effects: Vec<Tracked>,
}

/// One tracked effect.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
struct Tracked {
    /// The list it is in.
    category: Category,
    /// Its name, as the game said it when tracked.
    name: String,
    /// What its row says in place of the name.
    #[serde(default)]
    label: Option<String>,
    /// Its row's colour.
    #[serde(default)]
    color: Option<[u8; 3]>,
    /// What clicking its name sends; without one, a missing spell the
    /// character knows is incanted.
    #[serde(default)]
    command: Option<String>,
    /// Listed as missing while it is not up.
    #[serde(default = "yes")]
    missing: bool,
}

const fn yes() -> bool {
    true
}

/// The base of an effect's name: without a trailing `(…)` or ` - …`.
fn base(name: &str) -> &str {
    let name = name.trim();
    let name = match name.rfind(" (") {
        Some(at) if name.ends_with(')') => &name[..at],
        _ => name,
    };
    name.split(" - ").next().unwrap_or(name).trim()
}

/// The spell an effect's name is, when the spell table knows it.
fn spell_number(name: &str) -> Option<u16> {
    hydra_model::spell_named(base(name)).map(|spell| spell.number)
}

/// Whether two names are the same effect: by spell number when both are
/// spells, else by the base of their names.
fn same(one: &str, other: &str) -> bool {
    match (spell_number(one), spell_number(other)) {
        (Some(one), Some(other)) => one == other,
        _ => base(one).eq_ignore_ascii_case(base(other)),
    }
}

impl Tracking {
    /// The tracked entry for `name` in `category`.
    fn find(&self, category: Category, name: &str) -> Option<&Tracked> {
        self.effects
            .iter()
            .find(|tracked| tracked.category == category && same(&tracked.name, name))
    }

    /// The tracked effects of `category` with missing on that are not up
    /// now; none while the game has not yet listed the category.
    fn missing(&self, category: Category, state: &GameState) -> Vec<&Tracked> {
        if !state.effects.saw_category(category.game_id()) {
            return Vec::new();
        }
        let now = state.game_time_now();
        let up: Vec<&str> = state
            .effects
            .in_category(category.game_id())
            .filter(|(id, _)| now.is_none_or(|now| state.effects.active(id, now) != Some(false)))
            .map(|(_, effect)| effect.text.as_str())
            .collect();
        self.effects
            .iter()
            .filter(|tracked| tracked.category == category && tracked.missing)
            .filter(|tracked| !up.iter().any(|name| same(name, &tracked.name)))
            .collect()
    }
}

/// What clicking `tracked`'s name sends: its command, or, for a spell the
/// character knows, `incant <number>`.
fn command(tracked: &Tracked, state: &GameState) -> Option<String> {
    if let Some(command) = &tracked.command {
        return Some(command.clone());
    }
    let number = spell_number(&tracked.name)?;
    (state.known_spells.knows(u32::from(number)) == Some(true)).then(|| format!("incant {number}"))
}

/// The character's tracked effects, read from its file in `data` off the
/// drawing thread and kept until the file changes; none before the first
/// read, with no file, or one of another version.
fn tracking(seen: &Seen<'_>) -> Tracking {
    let Some((seat, data)) = seen.seated else {
        return Tracking::default();
    };
    let path = file(data, seat.instance.as_deref(), &seat.name);
    let key = format!("tui-tracked:{}", path.display());
    hydra_board::disk::Disk::hydras()
        .kept(&key, &path, None, |path| {
            std::fs::read_to_string(path)
                .ok()
                .and_then(|text| serde_json::from_str::<Tracking>(&text).ok())
                .filter(|kept| kept.version == VERSION)
        })
        .map(|(_, tracking)| tracking)
        .unwrap_or_default()
}

/// The file the character `name` on `instance` keeps its tracked effects
/// in, under the data folder `data`.
fn file(data: &Path, instance: Option<&str>, name: &str) -> std::path::PathBuf {
    hydra_board::kept::file(&data.join("layouts"), instance, name).with_extension("tracked.json")
}

/// The circles' colours an effect's bar wears for its spell: Hydra's own.
fn circles() -> BTreeMap<u16, [u8; 3]> {
    [
        (1, [0x8f, 0xb8, 0xde]),  // Minor Spirit
        (2, [0x4f, 0x7f, 0xc0]),  // Major Spirit
        (3, [0xe0, 0xd0, 0x80]),  // Cleric
        (4, [0x9f, 0xd4, 0x9f]),  // Minor Elemental
        (5, [0x4f, 0xa8, 0x5f]),  // Major Elemental
        (6, [0x8f, 0x6f, 0x3f]),  // Ranger
        (7, [0x9f, 0x5f, 0xbf]),  // Sorcerer
        (9, [0xd0, 0x70, 0x40]),  // Wizard
        (10, [0xe0, 0x90, 0xc0]), // Bard
        (11, [0x60, 0xc0, 0xc0]), // Empath
        (12, [0xa0, 0xa0, 0xe0]), // Minor Mental
        (16, [0xf0, 0xf0, 0xf0]), // Paladin
        (17, [0xb0, 0xb0, 0xb0]), // Arcane
        (97, [0xc0, 0x40, 0x40]), // Guardians of Sunfist
        (98, [0x70, 0x70, 0x90]), // Order of Voln
        (99, [0xd0, 0xd0, 0x60]), // Council of Light
    ]
    .into_iter()
    .collect()
}

/// The colour `effect` wears for its spell's circle, when it names a spell.
fn circle_color(effect: &str) -> Option<[u8; 3]> {
    let name = effect.split(" (").next().unwrap_or(effect).trim();
    let spell = hydra_model::spell_named(name)?;
    circles().get(&spell.circle()).copied()
}

/// One effect up, and its seconds left.
struct Up {
    category: Category,
    effect: Effect,
    left: Option<u32>,
}

/// The player's own timers in `list` running now, each as an effect of the
/// list `game_id`, filled by how much of it is left, and its seconds left.
fn own_timers(state: &GameState, list: List, game_id: &str) -> Vec<(Effect, u32)> {
    let Some(now) = state.game_time_now() else {
        return Vec::new();
    };
    state
        .custom_timers
        .timers()
        .filter(|(_, timer)| timer.list == list)
        .filter_map(|(name, timer)| {
            let left = timer.ends.checked_sub(now).filter(|left| *left > 0)?;
            let whole = timer
                .set_at
                .and_then(|set_at| timer.ends.checked_sub(set_at))
                .filter(|whole| *whole >= left);
            let percent = whole.map_or(100, |whole| left * 100 / whole);
            Some((
                Effect {
                    category: game_id.to_owned(),
                    text: name.to_owned(),
                    ends_at: Some(timer.ends),
                    percent,
                },
                left,
            ))
        })
        .collect()
}

/// The effects of `category` that are up, one per name, the one with the
/// most time left; the player's own timers filed with it after.
fn up(state: &GameState, category: Category) -> Vec<Up> {
    let now = state.game_time_now();
    let mut rows: Vec<Up> = Vec::new();
    for (id, effect) in state.effects.in_category(category.game_id()) {
        // Still listed, but run out by the clock: down, as Missing has it.
        if now.is_some_and(|now| state.effects.active(id, now) == Some(false)) {
            continue;
        }
        let left = now.and_then(|now| state.effects.remaining(id, now));
        match rows.iter_mut().find(|row| row.effect.text == effect.text) {
            Some(row) if left > row.left => {
                row.effect = effect.clone();
                row.left = left;
            }
            Some(_) => {}
            None => rows.push(Up {
                category,
                effect: effect.clone(),
                left,
            }),
        }
    }
    let list = List::named(category.game_id()).unwrap_or_default();
    rows.extend(
        own_timers(state, list, category.game_id())
            .into_iter()
            .map(|(effect, left)| Up {
                category,
                effect,
                left: Some(left),
            }),
    );
    rows
}

/// An effect up as a bar `width` wide, after `mark` in the Timers panel:
/// its label or name and its time left, in its colour; a button running
/// its tracked command, on the window's own character's.
fn effect_row(
    row: &Up,
    (state, tracking): (&GameState, &Tracking),
    (seen, width): (&Seen<'_>, u16),
    mark: Option<(&str, Token)>,
) -> Row {
    let colors = seen.colors;
    let entry = tracking.find(row.category, &row.effect.text);
    let name = entry
        .and_then(|entry| entry.label.as_deref())
        .unwrap_or(&row.effect.text);
    let said = row.left.map_or_else(String::new, clock);
    let fill = entry
        .and_then(|entry| entry.color)
        .or_else(|| circle_color(&row.effect.text))
        .map_or_else(|| colors.color(row.category.token()), rgb);
    let mut bits = Vec::new();
    let mut width = width;
    if let Some((glyph, token)) = mark {
        bits.push(word(format!("{glyph} "), colors.text(token)));
        width = width.saturating_sub(2);
    }
    let mut gauge = gauge_row(
        width,
        (name, &said),
        Some(row.effect.percent),
        (fill, colors),
    );
    if seen.own
        && let Some(command) = entry.and_then(|entry| command(entry, state))
        && let Some(label) = gauge.first_mut()
    {
        label.press = Some(format!("typed:{command}"));
    }
    bits.extend(gauge);
    bits
}

/// The tracked effects not up, under *Missing*, each a button running its
/// command when it has one.
fn missing_rows(gone: &[&Tracked], (state, seen): (&GameState, &Seen<'_>)) -> Vec<Row> {
    let colors = seen.colors;
    if gone.is_empty() {
        return Vec::new();
    }
    let mut rows = vec![vec![word("Missing", colors.text(Token::Warning))]];
    for entry in gone {
        let name = entry.label.as_deref().unwrap_or(&entry.name);
        let style = entry.color.map_or_else(
            || colors.text(Token::Warning),
            |color| tinted(rgb(color), colors),
        );
        let shown = format!("  {name}");
        rows.push(vec![match command(entry, state).filter(|_| seen.own) {
            Some(command) => button(shown, style, format!("typed:{command}")),
            None => word(shown, style),
        }]);
    }
    rows
}

/// One of the four lists: its Missing, then its rows, a bar each.
pub(super) fn list(category: Category, seen: &Seen<'_>, width: u16) -> Vec<Row> {
    let colors = seen.colors;
    let Some(state) = seen.state() else {
        return vec![note(format!("{} unknown", category.name()), colors)];
    };
    let tracking = tracking(seen);
    let mut rows = missing_rows(&tracking.missing(category, state), (state, seen));
    let up = up(state, category);
    if up.is_empty() {
        rows.push(note("None.", colors));
    }
    for row in &up {
        rows.push(effect_row(row, (state, &tracking), (seen, width), None));
    }
    rows
}

/// The Missing widget: every tracked effect with missing on that is not
/// up, in every list.
pub(super) fn missing(seen: &Seen<'_>) -> Vec<Row> {
    let colors = seen.colors;
    let Some(state) = seen.state() else {
        return vec![note("Missing unknown", colors)];
    };
    let tracking = tracking(seen);
    let gone: Vec<&Tracked> = Category::ALL
        .into_iter()
        .flat_map(|category| tracking.missing(category, state))
        .collect();
    if gone.is_empty() {
        return vec![note("Nothing missing.", colors)];
    }
    missing_rows(&gone, (state, seen))
        .into_iter()
        .skip(1)
        .collect()
}

/// A list's mark in the Timers panel.
fn glyph(category: Category) -> (&'static str, Token) {
    match category {
        Category::ActiveSpells => ("✦", Token::ActiveSpells),
        Category::Buffs => ("▲", Token::Buffs),
        Category::Debuffs => ("▼", Token::Debuffs),
        Category::Cooldowns => ("◷", Token::Cooldowns),
    }
}

/// The Timers panel: the player's own timers, then the buffs, debuffs and
/// cooldowns merged, each row marked with its list's glyph.
pub(super) fn timers(seen: &Seen<'_>, width: u16) -> Vec<Row> {
    let colors = seen.colors;
    let Some(state) = seen.state() else {
        return vec![note("Timers unknown", colors)];
    };
    let tracking = tracking(seen);
    let mut rows = Vec::new();
    let accent: Color = colors.color(Token::Accent);
    for (effect, left) in own_timers(state, List::Custom, "") {
        let mut row = vec![word("◆ ", tinted(accent, colors))];
        row.extend(gauge_row(
            width.saturating_sub(2),
            (&effect.text, &clock(left)),
            Some(effect.percent),
            (accent, colors),
        ));
        rows.push(row);
    }
    for category in [Category::Buffs, Category::Debuffs, Category::Cooldowns] {
        for row in up(state, category) {
            rows.push(effect_row(
                &row,
                (state, &tracking),
                (seen, width),
                Some(glyph(category)),
            ));
        }
    }
    if rows.is_empty() {
        rows.push(note("None.", colors));
    }
    rows
}

#[cfg(test)]
mod tests {
    use hydra_board::Seat;
    use hydra_ui::Story;
    use hydra_ui::widget::Widget;

    use super::*;
    use crate::hits::Target;
    use crate::theme::Colors;
    use crate::widgets::PRESS;
    use crate::widgets::tests::{drawn, seen_of};

    /// A state whose `category` lists `names`, half full.
    fn listing(lists: &[(Category, &[&str])]) -> GameState {
        let mut state = GameState::default();
        for (category, names) in lists {
            state.effects.clear_category(category.game_id());
            for name in *names {
                state.effects.insert(
                    format!("{}:{name}", category.game_id()),
                    Effect {
                        category: category.game_id().to_owned(),
                        text: (*name).to_owned(),
                        ends_at: None,
                        percent: 50,
                    },
                );
            }
        }
        state
    }

    /// An effect's name loses what the game adds to it; a spell is the
    /// same spell by its number.
    #[test]
    fn an_effect_is_known_by_its_base() {
        assert_eq!(base("Resist Nature (50%)"), "Resist Nature");
        assert_eq!(base("Mage Armor - Fire"), "Mage Armor");
        assert!(same("Spirit Warding I", "spirit warding i"));
    }

    /// The tracked effects are read from the character's file: a tracked
    /// one up wears its label and runs its command; one not up is missing,
    /// in its list and in the Missing widget.
    #[test]
    fn tracked_effects_are_read_and_shown() {
        let data = std::env::temp_dir().join(format!("hydra-tui-tracked-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(data.join("layouts")).expect("made");
        let (seat, _typed) = Seat::idle(1, "Ashryn");
        std::fs::write(
            file(&data, seat.instance.as_deref(), &seat.name),
            r#"{"version":1,"effects":[
                {"category":"buffs","name":"Rapid Fire","label":"RF","command":"incant 515"},
                {"category":"buffs","name":"Mobility"}]}"#,
        )
        .expect("written");
        let story = Story::default();
        let snapshot = hydra_session::Snapshot {
            state: listing(&[(Category::Buffs, &["Rapid Fire", "Heroism"])]),
            ..hydra_ui::fixture::snapshot()
        };
        let colors = Colors::default();
        let mut seen = seen_of(&story, Some(&snapshot), &colors);
        seen.seated = Some((seat.as_ref(), data.as_path()));
        let (text, hits) = drawn(&Widget::Effects(Category::Buffs), &seen, (30, 6));
        assert_eq!(text[0], "Missing");
        assert_eq!(text[1], "  Mobility");
        // In the game's order, as the model files them.
        assert!(text[2].starts_with("Heroism █"), "{text:?}");
        assert!(text[3].starts_with("RF █"), "{text:?}");
        assert_eq!(
            hits.at(0, 3),
            Some(&Target::Button(format!("{PRESS}typed:incant 515")))
        );
        let (text, _) = drawn(&Widget::Missing, &seen, (30, 3));
        assert_eq!(text[0], "  Mobility");
        let _ = std::fs::remove_dir_all(&data);
    }

    /// The Timers panel merges its lists, each row marked; with nothing
    /// up it says so.
    #[test]
    fn the_timers_merge_their_lists() {
        let story = Story::default();
        let snapshot = hydra_session::Snapshot {
            state: listing(&[
                (Category::Debuffs, &["Vulnerable"]),
                (Category::ActiveSpells, &["Heroism"]),
            ]),
            ..hydra_ui::fixture::snapshot()
        };
        let colors = Colors::default();
        let seen = seen_of(&story, Some(&snapshot), &colors);
        let (text, _) = drawn(&Widget::Timers, &seen, (30, 3));
        assert!(text[0].starts_with("▼ Vulnerable"), "{text:?}");
        assert!(
            !text.iter().any(|row| row.contains("Heroism")),
            "not merged"
        );
        let empty = hydra_session::Snapshot {
            state: GameState::default(),
            ..hydra_ui::fixture::snapshot()
        };
        let seen = seen_of(&story, Some(&empty), &colors);
        let (text, _) = drawn(&Widget::Timers, &seen, (30, 2));
        assert_eq!(text[0], "None.");
    }
}
