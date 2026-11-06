//! The effect lists as their widgets show them, whatever draws them: the
//! effects of a list that are up, one row a name, the player's own timers
//! filed with them; and the colour an effect's bar wears for the spell
//! circle its spell is in.
//!
//! **Circles.** A Minor Spirit spell's bar one colour, a Wizard spell's
//! another, so a glance at a list tells which circles are up. The colours
//! are the character's, one for every effect list, kept with the layout and
//! shown on each list's page as a table of circle and colour. Hydra starts
//! with a palette over the circles a character casts from; a row removed
//! leaves its circle in the list's own colour, and the table emptied
//! leaves every bar so. An effect's spell is found by the effect's name, as
//! the spell table names it; an effect that is no spell, or a tracked
//! effect given a colour of its own, is not coloured by its circle.

use std::borrow::Cow;
use std::collections::BTreeMap;

use hydra_model::state::custom_timers::List;
use hydra_model::{Effect, GameState, spells};

use crate::settings::{Column, Row, RowKind, Value};
use crate::theme::{Rgb, hex};
use crate::widget::Category;

/// One row of a list: an effect that is up, and its time left. A timer of
/// the player's own is a row too, made an effect of its list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Up<'a> {
    /// The list it is in.
    pub category: Category,
    /// The effect, as the game lists it or as a timer is made one.
    pub effect: Cow<'a, Effect>,
    /// Its seconds left, when the game's clock says.
    pub left: Option<u32>,
}

/// The player's own timers in `list` that are running at the game's
/// second now: each as an effect of the list `game_id`, filled by how much
/// of it is left, and its seconds left.
#[must_use]
pub fn own_timers(state: &GameState, list: List, game_id: &str) -> Vec<(Effect, u32)> {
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

/// The effects of `category` that are up, one per name: the one with the
/// most time left; the spells by their number, lowest first, then the
/// rest by name; the player's own timers filed with the list after the
/// game's. One still listed but run out by the clock is down, as Missing
/// has it.
#[must_use]
pub fn up(state: &GameState, category: Category) -> Vec<Up<'_>> {
    let now = state.game_time_now();
    let mut rows: Vec<(Order, Up<'_>)> = Vec::new();
    for (id, effect) in state.effects.in_category(category.game_id()) {
        if now.is_some_and(|now| state.effects.active(id, now) == Some(false)) {
            continue;
        }
        let left = now.and_then(|now| state.effects.remaining(id, now));
        match rows
            .iter_mut()
            .find(|(_, row)| row.effect.text == effect.text)
        {
            Some((_, row)) if left > row.left => {
                row.effect = Cow::Borrowed(effect);
                row.left = left;
            }
            Some(_) => {}
            None => rows.push((
                order(id, &effect.text),
                Up {
                    category,
                    effect: Cow::Borrowed(effect),
                    left,
                },
            )),
        }
    }
    rows.sort_by(|(a, _), (b, _)| a.cmp(b));
    let mut rows: Vec<Up<'_>> = rows.into_iter().map(|(_, row)| row).collect();
    let list = List::named(category.game_id()).unwrap_or_default();
    for (effect, left) in own_timers(state, list, category.game_id()) {
        rows.push(Up {
            category,
            effect: Cow::Owned(effect),
            left: Some(left),
        });
    }
    rows
}

/// Where a row stands among its list's: a spell by its number, which its
/// id is, before every effect that is none, those by name.
type Order = (u32, String);

/// The order of the effect `id` names, called `text`: a number as the
/// game ids a spell, or the spell's own number by its name, else after
/// every number.
fn order(id: &str, text: &str) -> Order {
    let id = id.rsplit(':').next().unwrap_or(id);
    let number = id
        .parse::<u32>()
        .ok()
        .or_else(|| {
            let name = text.split(" (").next().unwrap_or(text).trim();
            spells::spell_named(name).map(|spell| u32::from(spell.number))
        })
        .unwrap_or(u32::MAX);
    (number, text.to_lowercase())
}

/// The circles' colours, by circle number.
pub type Circles = BTreeMap<u16, Rgb>;

/// The key of the circles' table row on an effect list's page.
pub const CIRCLES: &str = "circles";

/// The palette Hydra starts with: the circles a character casts from,
/// each a hue of its own.
#[must_use]
pub fn circle_palette() -> Circles {
    [
        (1, [0x8f, 0xb8, 0xde]),  // Minor Spirit: pale blue
        (2, [0x4f, 0x7f, 0xc0]),  // Major Spirit: blue
        (3, [0xe0, 0xd0, 0x80]),  // Cleric: gold
        (4, [0x9f, 0xd4, 0x9f]),  // Minor Elemental: pale green
        (5, [0x4f, 0xa8, 0x5f]),  // Major Elemental: green
        (6, [0x8f, 0x6f, 0x3f]),  // Ranger: bark
        (7, [0x9f, 0x5f, 0xbf]),  // Sorcerer: violet
        (9, [0xd0, 0x70, 0x40]),  // Wizard: flame
        (10, [0xe0, 0x90, 0xc0]), // Bard: rose
        (11, [0x60, 0xc0, 0xc0]), // Empath: teal
        (12, [0xa0, 0xa0, 0xe0]), // Minor Mental: lavender
        (16, [0xf0, 0xf0, 0xf0]), // Paladin: white
        (17, [0xb0, 0xb0, 0xb0]), // Arcane: grey
        (97, [0xc0, 0x40, 0x40]), // Guardians of Sunfist: red
        (98, [0x70, 0x70, 0x90]), // Order of Voln: slate
        (99, [0xd0, 0xd0, 0x60]), // Council of Light: light
    ]
    .into_iter()
    .collect()
}

/// The colour `effect` wears for its spell's circle, when the effect names
/// a spell whose circle has one. A percent or count after the name,
/// `Resist Nature (50%)`, is not part of the name.
#[must_use]
pub fn circle_color(circles: &Circles, effect: &str) -> Option<Rgb> {
    let name = effect.split(" (").next().unwrap_or(effect).trim();
    let spell = spells::spell_named(name)?;
    circles.get(&spell.circle()).copied()
}

/// What a player calls circle `circle`: its name, and the hundreds its
/// spells are numbered in: `Minor Spirit (100s)`, `Council of Light
/// (9900s)`.
#[must_use]
pub fn circle_called(circle: u16) -> String {
    let hundreds = u32::from(circle) * 100;
    spells::circle_name(circle).map_or_else(
        || format!("{hundreds}s"),
        |name| format!("{name} ({hundreds}s)"),
    )
}

/// Every circle the spell table names, for the table's Circle column: each
/// its number and what a player calls it.
fn circle_choices() -> Vec<(String, String)> {
    (1..=99)
        .filter(|circle| spells::circle_name(*circle).is_some())
        .map(|circle| (circle.to_string(), circle_called(circle)))
        .collect()
}

/// The circles' table row: each circle, picked from those there are, and
/// its colour; the palette until the player chose.
#[must_use]
pub fn circles_row(circles: Option<&Circles>) -> Row {
    let palette = circle_palette();
    let now = circles.unwrap_or(&palette);
    Row {
        key: CIRCLES.to_owned(),
        label: "By circle".to_owned(),
        help: "A bar in its spell's circle's colour, when the effect is a spell of a \
               circle listed. Shared by every effects window. A tracked effect's own \
               colour comes first; a circle not listed leaves the list's colour."
            .to_owned(),
        kind: RowKind::Table(vec![
            Column::choice("Circle", circle_choices()),
            Column::colour("Colour"),
        ]),
        value: Value::Table(
            now.iter()
                .map(|(circle, color)| vec![circle.to_string(), hex(*color)])
                .collect(),
        ),
        here: circles.is_some(),
        from: None,
        needs: None,
    }
}

/// The circles the table `written` says: each row a circle, by name or
/// number, and its colour.
///
/// # Errors
///
/// Not rows of cells, a circle that is none, or a colour not `#rrggbb`.
pub fn read_circles(written: &str) -> Result<Circles, String> {
    let rows: Vec<Vec<String>> =
        serde_json::from_str(written).map_err(|_| "not rows of cells".to_owned())?;
    let mut circles = Circles::new();
    for mut cells in rows {
        cells.resize(2, String::new());
        let (circle, color) = (cells[0].trim(), cells[1].trim());
        if circle.is_empty() && color.is_empty() {
            continue;
        }
        let number = circle.parse::<u16>().ok().or_else(|| {
            (1..=99).find(|n| {
                spells::circle_name(*n).is_some_and(|name| name.eq_ignore_ascii_case(circle))
            })
        });
        let number = number.ok_or_else(|| format!("`{circle}` is not a spell circle."))?;
        let color = crate::settings::rgb(color)
            .ok_or_else(|| format!("`{color}` is not a colour #rrggbb."))?;
        circles.insert(number, color);
    }
    Ok(circles)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A spell's bar takes its circle's colour, by the effect's name
    /// without what follows it; a tracked colour or no spell leaves none.
    #[test]
    fn an_effect_is_coloured_by_its_spells_circle() {
        let circles = circle_palette();
        assert_eq!(
            circle_color(&circles, "Spirit Warding I"),
            circles.get(&1).copied()
        );
        assert_eq!(
            circle_color(&circles, "Elemental Defense I (50%)"),
            circles.get(&4).copied()
        );
        assert_eq!(circle_color(&circles, "Stunned"), None, "not a spell");
        assert_eq!(circle_color(&Circles::new(), "Spirit Warding I"), None);
    }

    /// The table reads back by name or number and refuses what is neither;
    /// the row shows the palette until the player chose.
    #[test]
    fn the_table_names_circles_and_reads_them_back() {
        let read =
            read_circles(r##"[["Wizard","#d07040"],["1","#8fb8de"],["",""]]"##).expect("read");
        assert_eq!(read.len(), 2);
        assert_eq!(read.get(&9), Some(&[0xd0, 0x70, 0x40]));
        assert!(read_err("[[\"Weather\",\"#000000\"]]").contains("spell circle"));
        assert!(read_err("[[\"Wizard\",\"red\"]]").contains("#rrggbb"));
        let row = circles_row(None);
        assert!(!row.here);
        assert!(matches!(&row.value, Value::Table(rows) if rows.iter().any(|r| r[0] == "9")));
    }

    /// A circle is offered by its name and the hundreds its spells are
    /// numbered in, the societies' among them.
    #[test]
    fn a_circle_is_called_by_its_hundreds() {
        assert_eq!(circle_called(1), "Minor Spirit (100s)");
        assert_eq!(circle_called(16), "Paladin (1600s)");
        assert_eq!(circle_called(99), "Council of Light (9900s)");
        let offered = circle_choices();
        assert!(offered.contains(&("9".to_owned(), "Wizard (900s)".to_owned())));
        assert!(offered.contains(&("97".to_owned(), "Guardians of Sunfist (9700s)".to_owned())));
        assert!(
            offered.iter().all(|(number, _)| number != "13"),
            "no name, not offered"
        );
    }

    fn read_err(written: &str) -> String {
        read_circles(written).expect_err("refused")
    }

    /// A state whose `category` lists `names`, half full.
    fn listing(category: Category, names: &[&str]) -> GameState {
        let mut state = GameState::default();
        state.effects.clear_category(category.game_id());
        for name in names {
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
        state
    }

    /// A list's effects up are its rows, one a name, the spells by their
    /// number and the rest after by name; another list's are not.
    #[test]
    fn a_lists_effects_up_are_its_rows() {
        let state = listing(
            Category::Buffs,
            &[
                "Rapid Fire",
                "Heroism",
                "Stunned",
                "Spirit Warding II",
                "Bravery",
            ],
        );
        let rows = up(&state, Category::Buffs);
        let names: Vec<&str> = rows.iter().map(|row| row.effect.text.as_str()).collect();
        assert_eq!(
            names,
            [
                "Spirit Warding II",
                "Bravery",
                "Heroism",
                "Rapid Fire",
                "Stunned"
            ],
            "107, 211 and 215 by number, then the rest by name"
        );
        assert!(up(&state, Category::Debuffs).is_empty());
        assert!(
            own_timers(&state, List::Custom, "").is_empty(),
            "no clock, no timer"
        );
    }
}
