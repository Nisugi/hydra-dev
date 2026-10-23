//! The colour an effect's bar wears for the spell circle its spell is in:
//! a Minor Spirit spell's bar one colour, a Wizard spell's another, so a
//! glance at a list tells which circles are up.
//!
//! The colours are the character's, one for every effect list, kept with
//! the layout and shown on each list's page as a table of circle and
//! colour. Hydra starts with a palette over the circles a character casts
//! from; a row removed leaves its circle in the list's own colour, and the
//! table emptied leaves every bar so. An effect's spell is found by the
//! effect's name, as the spell table names it; an effect that is no spell,
//! or a tracked effect given a colour of its own, is not coloured by its
//! circle.

use std::collections::BTreeMap;

use hydra_model::spells;
use hydra_ui::settings::{Column, Row, RowKind, Value};

/// The circles' colours, by circle number.
pub(crate) type Circles = BTreeMap<u16, [u8; 3]>;

/// The key of the table row on an effect list's page.
pub(crate) const TABLE: &str = "circles";

/// The palette Hydra starts with: the circles a character casts from,
/// each a hue of its own.
pub(crate) fn palette() -> Circles {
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
pub(crate) fn color(circles: &Circles, effect: &str) -> Option<[u8; 3]> {
    let name = effect.split(" (").next().unwrap_or(effect).trim();
    let spell = spells::spell_named(name)?;
    circles.get(&spell.circle()).copied()
}

/// What a player calls circle `circle`: its name, and the hundreds its
/// spells are numbered in: `Minor Spirit (100s)`, `Council of Light
/// (9900s)`.
pub(crate) fn called(circle: u16) -> String {
    let hundreds = u32::from(circle) * 100;
    spells::circle_name(circle).map_or_else(
        || format!("{hundreds}s"),
        |name| format!("{name} ({hundreds}s)"),
    )
}

/// Every circle the spell table names, for the table's Circle column: each
/// its number and what a player calls it.
fn choices() -> Vec<(String, String)> {
    (1..=99)
        .filter(|circle| spells::circle_name(*circle).is_some())
        .map(|circle| (circle.to_string(), called(circle)))
        .collect()
}

/// The table row: each circle, picked from those there are, and its
/// colour.
pub(crate) fn row(circles: Option<&Circles>) -> Row {
    let palette = palette();
    let now = circles.unwrap_or(&palette);
    Row {
        key: TABLE.to_owned(),
        label: "By circle".to_owned(),
        help: "A bar in its spell's circle's colour, when the effect is a spell of a \
               circle listed. Shared by every effects window. A tracked effect's own \
               colour comes first; a circle not listed leaves the list's colour."
            .to_owned(),
        kind: RowKind::Table(vec![
            Column::choice("Circle", choices()),
            Column::colour("Colour"),
        ]),
        value: Value::Table(
            now.iter()
                .map(|(circle, color)| vec![circle.to_string(), crate::menu::hex(*color)])
                .collect(),
        ),
        here: circles.is_some(),
        from: None,
        needs: None,
    }
}

/// The circles the table `written` says: each row a circle, by name or
/// number, and its colour.
pub(crate) fn read(written: &str) -> Result<Circles, String> {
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
        let color =
            crate::menu::rgb(color).ok_or_else(|| format!("`{color}` is not a colour #rrggbb."))?;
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
        let circles = palette();
        assert_eq!(
            color(&circles, "Spirit Warding I"),
            circles.get(&1).copied()
        );
        assert_eq!(
            color(&circles, "Elemental Defense I (50%)"),
            circles.get(&4).copied()
        );
        assert_eq!(color(&circles, "Stunned"), None, "not a spell");
        assert_eq!(color(&Circles::new(), "Spirit Warding I"), None);
    }

    /// The table reads back by name or number and refuses what is neither;
    /// the row shows the palette until the player chose.
    #[test]
    fn the_table_names_circles_and_reads_them_back() {
        let read = read(r##"[["Wizard","#d07040"],["1","#8fb8de"],["",""]]"##).expect("read");
        assert_eq!(read.len(), 2);
        assert_eq!(read.get(&9), Some(&[0xd0, 0x70, 0x40]));
        assert!(read_err("[[\"Weather\",\"#000000\"]]").contains("spell circle"));
        assert!(read_err("[[\"Wizard\",\"red\"]]").contains("#rrggbb"));
        let row = row(None);
        assert!(!row.here);
        assert!(matches!(&row.value, Value::Table(rows) if rows.iter().any(|r| r[0] == "9")));
    }

    /// A circle is offered by its name and the hundreds its spells are
    /// numbered in, the societies' among them.
    #[test]
    fn a_circle_is_called_by_its_hundreds() {
        assert_eq!(called(1), "Minor Spirit (100s)");
        assert_eq!(called(16), "Paladin (1600s)");
        assert_eq!(called(99), "Council of Light (9900s)");
        let offered = choices();
        assert!(offered.contains(&("9".to_owned(), "Wizard (900s)".to_owned())));
        assert!(offered.contains(&("97".to_owned(), "Guardians of Sunfist (9700s)".to_owned())));
        assert!(
            offered.iter().all(|(number, _)| number != "13"),
            "no name, not offered"
        );
    }

    fn read_err(written: &str) -> String {
        read(written).expect_err("refused")
    }
}
