//! The Injuries widget's page: its rows and a change to its look.

use std::path::PathBuf;

use hydra_ui::settings::{Row, RowKind, Value};

use super::overlay_choice;
use crate::widget::doll::{Backdrop, DollLook, Style};

/// The Injuries widget's rows: its picture, any in the data folder's
/// `dolls`, or none for the body drawn in code.
pub(super) fn doll_rows(look: Option<&DollLook>, dolls: &[PathBuf]) -> Vec<Row> {
    let picture = look.and_then(|look| look.picture.clone());
    let style = look.map(|look| look.style).unwrap_or_default();
    let mut styles = vec![
        ("doll".to_owned(), "Doll".to_owned()),
        ("text".to_owned(), "Text".to_owned()),
    ];
    if cfg!(feature = "doll-infinite") {
        styles.push(("infinite".to_owned(), "Infinite".to_owned()));
    }
    let mut rows = vec![Row {
        key: "style".to_owned(),
        label: "Style".to_owned(),
        help: "The Doll: dots on a picture or a body, or a picture's own art. Text: a line \
               for each part hurt or scarred. Infinite: a puppet that moves as your \
               character does."
            .to_owned(),
        kind: RowKind::Choice(styles),
        value: Value::Text(
            match style {
                Style::Doll => "doll",
                Style::Text => "text",
                Style::Infinite => "infinite",
            }
            .to_owned(),
        ),
        here: style != Style::Doll,
        from: None,
    }];
    rows.push(Row {
        key: "picture".to_owned(),
        label: "Picture".to_owned(),
        help: "A picture of your own for the doll, from the dolls folder in Hydra's data \
               folder; None draws a body. Calibrate it from the doll's right-click menu."
            .to_owned(),
        kind: overlay_choice(dolls),
        value: Value::Text(picture.clone().unwrap_or_default()),
        here: picture.is_some(),
        from: None,
    });
    #[cfg(feature = "doll-infinite")]
    if style == Style::Infinite {
        rows.extend(figure_rows(look));
        let backdrop = look.map_or(Backdrop::Day, |look| look.backdrop);
        rows.push(Row {
            key: "backdrop".to_owned(),
            label: "Backdrop".to_owned(),
            help: "What the puppet stands in front of: a day sky, a dark display, \
                   black, or a colour of your own."
                .to_owned(),
            kind: RowKind::Choice(
                BACKDROPS
                    .iter()
                    .map(|(_, value, called)| ((*value).to_owned(), (*called).to_owned()))
                    .collect(),
            ),
            value: Value::Text(backdrop_value(backdrop)),
            here: backdrop != Backdrop::Day,
            from: None,
        });
        if backdrop == Backdrop::Colour {
            let colour = look.and_then(|look| look.colour.clone());
            rows.push(Row {
                key: "colour".to_owned(),
                label: "Colour".to_owned(),
                help: "The colour behind the puppet.".to_owned(),
                kind: RowKind::Color,
                value: Value::Text(colour.clone().unwrap_or_else(|| "#000000".to_owned())),
                here: colour.is_some(),
                from: None,
            });
        }
    }
    rows
}

/// The Infinite puppet's race and figure rows: the playable races
/// `gs_studio` installed, and the chosen race's figures.
#[cfg(feature = "doll-infinite")]
fn figure_rows(look: Option<&DollLook>) -> [Row; 2] {
    let races = crate::widget::infinite::races();
    let chosen = look.and_then(|look| look.figure.clone());
    let shown = crate::widget::infinite::figure(&races, chosen.as_deref());
    let race = races.iter().find(|race| {
        race.figures
            .iter()
            .any(|one| Some(&one.form) == shown.as_ref())
    });
    [
        Row {
            key: "race".to_owned(),
            label: "Race".to_owned(),
            help: "The playable race the Infinite puppet is drawn as, of those gs_studio \
                   has installed in Hydra's data folder."
                .to_owned(),
            kind: RowKind::Choice(
                races
                    .iter()
                    .map(|race| (race.name.clone(), race.name.clone()))
                    .collect(),
            ),
            value: Value::Text(race.map(|race| race.name.clone()).unwrap_or_default()),
            here: chosen.is_some(),
            from: None,
        },
        Row {
            key: "figure".to_owned(),
            label: "Figure".to_owned(),
            help: "Which of the race's figures: painted, or on a grid that shows where \
                   each wound lies."
                .to_owned(),
            kind: RowKind::Choice(race.map_or_else(Vec::new, |race| {
                race.figures
                    .iter()
                    .map(|one| (one.form.clone(), one.variant.clone()))
                    .collect()
            })),
            value: Value::Text(shown.unwrap_or_default()),
            here: chosen.is_some(),
            from: None,
        },
    ]
}

/// The Injuries widget's backdrops: each, how it is written, its name.
const BACKDROPS: [(Backdrop, &str, &str); 4] = [
    (Backdrop::Day, "day", "Day sky"),
    (Backdrop::Display, "display", "Display"),
    (Backdrop::Black, "black", "Black"),
    (Backdrop::Colour, "colour", "Solid colour"),
];

/// How `backdrop` is written on the page.
#[cfg_attr(
    not(feature = "doll-infinite"),
    expect(dead_code, reason = "the doll's page")
)]
fn backdrop_value(backdrop: Backdrop) -> String {
    BACKDROPS
        .iter()
        .find(|(each, ..)| *each == backdrop)
        .map_or("", |(_, value, _)| value)
        .to_owned()
}

/// Set the Injuries widget's `key` to `to`, or back to its own.
pub(super) fn doll_set(look: &mut DollLook, key: &str, to: Option<&str>) -> Result<(), String> {
    match key {
        "picture" => {
            look.picture = to.filter(|path| !path.is_empty()).map(str::to_owned);
            Ok(())
        }
        #[cfg(feature = "doll-infinite")]
        "race" => {
            look.figure = match to.filter(|race| !race.is_empty()) {
                None => None,
                Some(name) => Some(
                    crate::widget::infinite::races()
                        .iter()
                        .find(|race| race.name == name)
                        .and_then(|race| race.figures.first())
                        .map(|one| one.form.clone())
                        .ok_or_else(|| format!("Injuries has no race {name}."))?,
                ),
            };
            Ok(())
        }
        #[cfg(feature = "doll-infinite")]
        "figure" => {
            let figure = to.filter(|figure| !figure.is_empty());
            if let Some(figure) = figure
                && !crate::widget::infinite::races()
                    .iter()
                    .flat_map(|race| &race.figures)
                    .any(|one| one.form == figure)
            {
                return Err(format!("Injuries has no figure {figure}."));
            }
            look.figure = figure.map(str::to_owned);
            Ok(())
        }
        "facing" => {
            look.facing = match to.map(str::trim).filter(|to| !to.is_empty()) {
                None => None,
                Some(to) => {
                    let deg: f32 = to
                        .trim_end_matches('\u{b0}')
                        .parse()
                        .ok()
                        .filter(|deg: &f32| deg.is_finite())
                        .ok_or_else(|| format!("`{to}` is not a facing in degrees."))?;
                    #[expect(
                        clippy::cast_possible_truncation,
                        reason = "wrapped to -180..180 first"
                    )]
                    Some(((deg + 180.0).rem_euclid(360.0) - 180.0).round() as i16)
                }
            };
            Ok(())
        }
        "backdrop" => {
            look.backdrop = match to {
                None => Backdrop::Day,
                Some(to) => BACKDROPS
                    .iter()
                    .find(|(_, value, _)| *value == to)
                    .map(|(each, ..)| *each)
                    .ok_or_else(|| format!("Injuries has no backdrop {to}."))?,
            };
            Ok(())
        }
        "colour" => {
            look.colour = match to.filter(|colour| !colour.is_empty()) {
                None => None,
                Some(to) => Some(
                    crate::menu::rgb(to)
                        .map(crate::menu::hex)
                        .ok_or_else(|| format!("`{to}` is not a colour."))?,
                ),
            };
            Ok(())
        }
        "style" => {
            look.style = match to {
                None | Some("doll") => Style::Doll,
                Some("infinite") => Style::Infinite,
                Some("text") => Style::Text,
                Some(other) => return Err(format!("Injuries has no style {other}.")),
            };
            Ok(())
        }
        _ => Err(format!("Injuries has no setting {key}.")),
    }
}
