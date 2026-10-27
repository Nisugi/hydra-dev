//! The Injuries widget's page: its rows and a change to its look.

use std::path::PathBuf;

use hydra_ui::settings::{Row, RowKind, Value};

use super::overlay_choice;
use crate::widget::doll::{Backdrop, DollLook, Style};

/// The Injuries widget's rows: its picture, any in the data folder's
/// `dolls`, or none for the body drawn in code. `now`: the game's clock,
/// unix seconds, where it is known (the time of day the sky shows).
pub(super) fn doll_rows(look: Option<&DollLook>, dolls: &[PathBuf], now: Option<u32>) -> Vec<Row> {
    #[cfg(not(feature = "doll-infinite"))]
    let _ = now;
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
        needs: None,
    }];
    rows.push(Row {
        key: "picture".to_owned(),
        label: "Picture".to_owned(),
        help: "A picture for the doll: your own from the dolls folder in Hydra's data \
               folder, or a pack's; None draws a body. Calibrate it from the doll's \
               right-click menu."
            .to_owned(),
        kind: overlay_choice(dolls),
        value: Value::Text(picture.clone().unwrap_or_default()),
        here: picture.is_some(),
        from: None,
        // Only the Doll style draws a picture.
        needs: (style != Style::Doll).then(|| "Set Style to Doll first.".to_owned()),
    });
    #[cfg(feature = "doll-infinite")]
    if style == Style::Infinite {
        rows.extend(figure_rows(look));
        let backdrop = look.map_or(Backdrop::Day, |look| look.backdrop);
        let lit = light_rows(look, backdrop, now);
        rows.push(Row {
            key: "backdrop".to_owned(),
            label: "Backdrop".to_owned(),
            help: "What the puppet stands in front of: the game's own sky now, looking \
                   south, its sun and moons where they stand; a dark display; black; or a \
                   colour of your own."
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
            needs: None,
        });
        rows.extend(lit);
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
                needs: None,
            });
        }
        rows.extend(status_rows(look));
    }
    rows
}

/// The statuses the Infinite puppet can be shown under, grouped as
/// `gs_studio`'s doll groups them: how it is posed, what is on its body, how
/// it holds itself, how it breathes, and the rest. A group is a row of
/// buttons on the page, under its name.
#[cfg(feature = "doll-infinite")]
const STATUS_GROUPS: [(&str, &[injury_doll::state::Status]); 5] = {
    use injury_doll::state::Status as S;
    [
        (
            "Pose",
            &[
                S::Kneeling,
                S::Sitting,
                S::Prone,
                S::Stunned,
                S::Sleeping,
                S::Unconscious,
                S::Webbed,
                S::Dead,
            ],
        ),
        (
            "Body",
            &[
                S::Frozen,
                S::Immobile,
                S::Poisoned,
                S::Diseased,
                S::Bleeding,
                S::Rooted,
                S::Bound,
                S::Hidden,
                S::Invisible,
                S::Possessed,
                S::Blinded,
                S::Cutthroat,
                S::Silenced,
            ],
        ),
        (
            "Bearing",
            &[
                S::Calmed,
                S::Terrified,
                S::Demoralized,
                S::Feeble,
                S::Crippled,
                S::Staggered,
                S::Dazed,
                S::Confused,
            ],
        ),
        ("Breath", &[S::Frenzied, S::Overexerted, S::Slowed]),
        ("Other", &[S::Vulnerable]),
    ]
};

/// The statuses to put on the puppet, a row of buttons a group, each
/// lit while it is on: on until it is clicked again, or until Settings
/// closes. The character's own show whatever these are.
#[cfg(feature = "doll-infinite")]
fn status_rows(look: Option<&DollLook>) -> Vec<Row> {
    let shown = look.map_or(&[][..], |look| &look.shown);
    STATUS_GROUPS
        .iter()
        .map(|(group, statuses)| {
            let words: Vec<(String, String)> = statuses
                .iter()
                .map(|status| (status.id().to_owned(), capitalised(status.id())))
                .collect();
            let on: Vec<String> = words
                .iter()
                .filter(|(id, _)| shown.contains(id))
                .map(|(id, _)| id.clone())
                .collect();
            Row {
                key: format!("statuses_{}", group.to_ascii_lowercase()),
                label: (*group).to_owned(),
                help: "Put a status on the puppet to see how it looks: on until it is \
                       clicked again, or until Settings closes. Your character's own show \
                       whatever these are."
                    .to_owned(),
                kind: RowKind::Buttons(words),
                here: !on.is_empty(),
                value: Value::List(on),
                from: None,
                needs: None,
            }
        })
        .collect()
}

/// `word` with its first letter a capital: a status's name on its button.
#[cfg(feature = "doll-infinite")]
fn capitalised(word: &str) -> String {
    let mut called = word.to_owned();
    if let Some(first) = called.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    called
}

/// The statuses a row of buttons' `key` holds (`statuses_body`: the body's),
/// when it is one.
#[cfg(feature = "doll-infinite")]
fn shown_group(key: &str) -> Option<&'static [injury_doll::state::Status]> {
    let group = key.strip_prefix("statuses_")?;
    STATUS_GROUPS
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(group))
        .map(|(_, statuses)| *statuses)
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
            needs: None,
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
            needs: None,
        },
    ]
}

/// The Infinite puppet's light: where it comes from and how high (not
/// under the sky, whose sun and moons stand where they are), and how
/// strong; each a slider, at the backdrop's own until moved. Under the
/// sky, the time of day it is lit at: the game's own now (`now`, its
/// clock in unix seconds; noon before it is known) until moved.
#[cfg(feature = "doll-infinite")]
fn light_rows(look: Option<&DollLook>, backdrop: Backdrop, now: Option<u32>) -> Vec<Row> {
    let (from, height) = crate::widget::infinite::key_light();
    let slider = |key: &str,
                  label: &str,
                  help: &str,
                  (min, max, step): (f64, f64, f64),
                  set: Option<f64>,
                  own: f64| Row {
        key: key.to_owned(),
        label: label.to_owned(),
        help: help.to_owned(),
        kind: RowKind::Slider { min, max, step },
        value: Value::Text(set.unwrap_or(own).to_string()),
        here: set.is_some(),
        from: None,
        needs: None,
    };
    let mut rows = Vec::new();
    if backdrop != Backdrop::Day {
        rows.push(slider(
            "light_from",
            "Light from",
            "Where the light comes from, degrees round the puppet: 0 from the front, 90 from the right, -90 from the left, 180 from behind.",
            (-180.0, 180.0, 5.0),
            look.and_then(|look| look.light_from).map(f64::from),
            f64::from(from).round(),
        ));
        rows.push(slider(
            "light_height",
            "Light height",
            "How high the light stands, degrees over the horizon: 0 level with the puppet, 90 straight overhead.",
            (0.0, 90.0, 1.0),
            look.and_then(|look| look.light_height).map(f64::from),
            f64::from(height).round(),
        ));
    }
    rows.push(slider(
        "light_strength",
        "Light strength",
        "How strong the light on the puppet is, percent of its backdrop's own.",
        (0.0, 300.0, 5.0),
        look.and_then(|look| look.light_strength).map(f64::from),
        100.0,
    ));
    if backdrop == Backdrop::Day {
        let set = look
            .and_then(|look| look.hour)
            .map(|minutes| f64::from(minutes) / 60.0);
        // the game's hour now, to the quarter
        let own = now.map_or(12.0, |now| {
            (f64::from(injury_doll::base::elanthian_time::elanthian_hour_f(
                f64::from(now),
            )) * 4.0)
                .round()
                / 4.0
        });
        rows.push(Row {
            key: "hour".to_owned(),
            label: "Time of day".to_owned(),
            help: "The hour the sky lights the puppet at, the sun where it stands then: the \
                   game's own hour until moved."
                .to_owned(),
            kind: RowKind::TimeOfDay,
            value: Value::Text(set.unwrap_or(own).to_string()),
            here: set.is_some(),
            from: None,
            needs: None,
        });
    }
    rows
}

/// Set the Infinite puppet's light `key` to `to`, or back to its own; None
/// for another key.
#[cfg(feature = "doll-infinite")]
fn light_set(look: &mut DollLook, key: &str, to: Option<&str>) -> Option<Result<(), String>> {
    let number = |what: &str| -> Result<Option<f32>, String> {
        to.map(str::trim)
            .filter(|to| !to.is_empty())
            .map(|to| {
                to.trim_end_matches(['\u{b0}', '%'])
                    .parse::<f32>()
                    .ok()
                    .filter(|n| n.is_finite())
                    .ok_or_else(|| format!("`{to}` is not {what}."))
            })
            .transpose()
    };
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "wrapped or clamped into the setting's range first"
    )]
    let done = match key {
        "light_from" => number("a direction in degrees").map(|n| {
            look.light_from = n.map(|deg| ((deg + 180.0).rem_euclid(360.0) - 180.0).round() as i16);
        }),
        "light_height" => number("a height in degrees").map(|n| {
            look.light_height = n.map(|deg| deg.clamp(0.0, 90.0).round() as i16);
        }),
        "light_strength" => number("a strength in percent").map(|n| {
            look.light_strength = n.map(|pct| pct.clamp(0.0, 300.0).round() as u16);
        }),
        // a time of day, as hours (`14.25`) or as a clock reads it (`14:15`)
        "hour" => {
            let clock = to
                .and_then(|to| to.split_once(':'))
                .and_then(|(hours, minutes)| {
                    Some(
                        hours.trim().parse::<f32>().ok()?
                            + minutes.trim().parse::<f32>().ok()? / 60.0,
                    )
                })
                .filter(|hours| hours.is_finite());
            let hours = match clock {
                Some(hours) => Ok(Some(hours)),
                None => number("a time of day"),
            };
            hours.map(|n| {
                look.hour = n.map(|hours| (hours.rem_euclid(24.0) * 60.0).round() as u16 % 1440);
            })
        }
        _ => return None,
    };
    Some(done)
}

/// The Injuries widget's backdrops: each, how it is written, its name.
const BACKDROPS: [(Backdrop, &str, &str); 4] = [
    (Backdrop::Day, "day", "The sky (south)"),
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
#[cfg_attr(
    feature = "doll-infinite",
    expect(
        clippy::too_many_lines,
        reason = "one arm per setting of the widget, the Infinite doll's statuses with them"
    )
)]
pub(super) fn doll_set(look: &mut DollLook, key: &str, to: Option<&str>) -> Result<(), String> {
    #[cfg(feature = "doll-infinite")]
    if let Some(group) = shown_group(key) {
        // the group's statuses on now, a comma between each
        let ids: Vec<&str> = group.iter().map(|status| status.id()).collect();
        let on: Vec<&str> = to.map_or_else(Vec::new, |to| {
            to.split(',')
                .map(str::trim)
                .filter(|one| !one.is_empty())
                .collect()
        });
        if let Some(other) = on.iter().find(|one| !ids.contains(*one)) {
            return Err(format!("Injuries has no status {other} there."));
        }
        look.shown.retain(|one| !ids.contains(&one.as_str()));
        look.shown.extend(on.into_iter().map(str::to_owned));
        return Ok(());
    }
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
        #[cfg(feature = "doll-infinite")]
        "light_from" | "light_height" | "light_strength" | "hour" => light_set(look, key, to)
            .unwrap_or_else(|| Err(format!("Injuries has no setting {key}."))),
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
                    hydra_ui::settings::rgb(to)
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
