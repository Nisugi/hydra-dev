//! A bar widget's page: its rows and a change to its look.

use hydra_ui::settings::{Column, Row, RowKind, Value};

use super::{FILLS, PLACES, Pictures, art_choice, choice, on_off, rim_or_vessel_choice};
use crate::bar::Track;

/// A bar's tracks, as the page names each.
const TRACKS: [(Track, &str, &str); 3] = [
    (Track::Tube, "tube", "Tube"),
    (Track::Tinted, "tinted", "Tinted tube"),
    (Track::Ghost, "ghost", "Ghost of the fill"),
];
use crate::bar::{Fills, Look, Place, Threshold};

/// `look`'s `key` set to `to`, or to `default`'s.
pub(super) fn set(
    look: &mut Look,
    default: &Look,
    key: &str,
    to: Option<&str>,
) -> Result<(), String> {
    let on = on_off;
    match (key, to) {
        ("fills", Some(to)) => {
            look.fills = FILLS
                .iter()
                .find(|(_, value, _)| *value == to)
                .map(|(fills, ..)| *fills)
                .ok_or_else(|| format!("A bar does not fill `{to}`."))?;
            // A panel's words go above it and in its corner, unless the
            // player put them somewhere already.
            if look.fills == Fills::Panel && look.place == default.place {
                look.place = Place::Corner;
            }
        }
        ("fills", None) => look.fills = default.fills,
        ("emblem", Some("second")) => look.second_emblem = true,
        ("emblem", Some(_) | None) => look.second_emblem = false,
        ("text", Some(to)) => {
            look.place = PLACES
                .iter()
                .find(|(_, value, _)| *value == to)
                .map(|(place, ..)| *place)
                .ok_or_else(|| format!("A bar's text does not go `{to}`."))?;
        }
        ("text", None) => look.place = default.place,
        ("label", to) => look.says.label = to.map_or(Ok(default.says.label), on)?,
        ("numbers", to) => look.says.numbers = to.map_or(Ok(default.says.numbers), on)?,
        ("percent", to) => look.says.percent = to.map_or(Ok(default.says.percent), on)?,
        ("words", to) => look.says.words = to.map_or(Ok(default.says.words), on)?,
        ("clock", to) => look.clock = to.map_or(Ok(default.clock), on)?,
        ("color", Some(to)) => {
            look.color = Some(
                hydra_ui::settings::rgb(to).ok_or_else(|| format!("`{to}` is not a colour."))?,
            );
        }
        ("color", None) => look.color = None,
        ("text_color", Some(to)) => {
            look.text_color =
                Some(crate::menu::rgb(to).ok_or_else(|| format!("`{to}` is not a colour."))?);
        }
        ("text_color", None) => look.text_color = None,
        ("outline_color", Some(to)) => {
            look.outline_color =
                Some(crate::menu::rgb(to).ok_or_else(|| format!("`{to}` is not a colour."))?);
        }
        ("outline_color", None) => look.outline_color = None,
        ("outline", Some(to)) => {
            look.outline = to
                .trim()
                .parse::<u8>()
                .ok()
                .filter(|width| *width <= Look::OUTLINE_MOST)
                .ok_or_else(|| {
                    format!("`{to}` is not a width from 0 to {}.", Look::OUTLINE_MOST)
                })?;
        }
        ("outline", None) => look.outline = default.outline,
        ("ring", Some(to)) => {
            look.ring = to
                .parse::<u8>()
                .ok()
                .filter(|width| (RING_LEAST..=100).contains(width))
                .ok_or_else(|| format!("`{to}` is not a thickness from {RING_LEAST} to 100."))?;
        }
        ("ring", None) => look.ring = default.ring,
        ("overlay", Some("") | None) => look.overlay = None,
        ("overlay", Some(path)) => look.overlay = Some(path.to_owned()),
        ("background", Some("") | None) => look.background = None,
        ("background", Some(path)) => look.background = Some(path.to_owned()),
        ("track", None) => look.track = default.track,
        ("track", Some(to)) => {
            look.track = TRACKS
                .iter()
                .find(|(_, value, _)| *value == to)
                .map(|(track, ..)| *track)
                .ok_or_else(|| format!("`{to}` is not a track."))?;
        }
        ("fill_image", Some("") | None) => look.fill_image = None,
        ("fill_image", Some(path)) => look.fill_image = Some(path.to_owned()),
        (THRESHOLDS, Some(written)) => look.thresholds = thresholds(written)?,
        (THRESHOLDS, None) => look.thresholds.clone_from(&default.thresholds),
        (key, _) => return Err(format!("A bar has no setting {key}.")),
    }
    Ok(())
}

/// The key of a bar's thresholds row.
pub(super) const THRESHOLDS: &str = "thresholds";

/// The thresholds a table `written` says, each row a percent and a colour,
/// lowest first; a row with both empty left out.
pub(crate) fn thresholds(written: &str) -> Result<Vec<Threshold>, String> {
    let rows: Vec<Vec<String>> =
        serde_json::from_str(written).map_err(|_| "not rows of cells".to_owned())?;
    let mut thresholds = rows
        .into_iter()
        .filter_map(|mut cells| {
            cells.resize(2, String::new());
            let (from, color) = (cells[0].trim().to_owned(), cells[1].trim().to_owned());
            if from.is_empty() && color.is_empty() {
                return None;
            }
            Some(
                from.trim_end_matches('%')
                    .parse::<u8>()
                    .ok()
                    .filter(|from| *from <= 100)
                    .ok_or_else(|| format!("{from:?} is not a percent from 0 to 100"))
                    .and_then(|from| {
                        hydra_ui::settings::rgb(&color)
                            .map(|color| Threshold { from, color })
                            .ok_or_else(|| format!("{color:?} is not a colour #rrggbb"))
                    }),
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    thresholds.sort_by_key(|threshold| threshold.from);
    Ok(thresholds)
}

/// The thresholds row: from each percent up, the bar's colour.
fn thresholds_row(now: &Look, default: &Look) -> Row {
    Row {
        key: THRESHOLDS.to_owned(),
        label: "Colour by how full".to_owned(),
        help: "From each percent up, the bar fills in that row's colour until a higher \
               row's percent; below them all, its Colour. As many rows as you like."
            .to_owned(),
        kind: RowKind::Table(vec![Column::words("From %"), Column::colour("Colour")]),
        value: Value::Table(
            now.thresholds
                .iter()
                .map(|threshold| {
                    vec![
                        threshold.from.to_string(),
                        crate::menu::hex(threshold.color),
                    ]
                })
                .collect(),
        ),
        here: now.thresholds != default.thresholds,
        from: None,
        needs: None,
    }
}

/// How `fills` is written on the page.
fn fills_value(fills: Fills) -> String {
    FILLS
        .iter()
        .find(|(each, ..)| *each == fills)
        .map_or("", |(_, value, _)| value)
        .to_owned()
}

/// How `place` is written on the page.
fn place_value(place: Place) -> String {
    PLACES
        .iter()
        .find(|(each, ..)| *each == place)
        .map_or("", |(_, value, _)| value)
        .to_owned()
}

/// A bar widget's rows: how it draws, as `look` says, or its kind's own;
/// `clock`, the pulse's clock row; `emblems`, its stat's two emblems'
/// names, when it has a second.
pub(super) fn bar_rows(
    look: Option<&Look>,
    default: &Look,
    pictures: &Pictures,
    (clock, emblems): (bool, Option<(&str, &str)>),
) -> Vec<Row> {
    let now = look.unwrap_or(default);
    let row = |key: &str, label: &str, help: &str, kind: RowKind, value: Value, here: bool| Row {
        key: key.to_owned(),
        label: label.to_owned(),
        help: help.to_owned(),
        kind,
        value,
        here,
        from: None,
        needs: None,
    };
    says_rows(now, default)
        .into_iter()
        .chain(clock.then(|| clock_row(now, default)))
        .chain([
        Row::heading("Bar"),
        row(
            "fills",
            "Fills",
            "Across or upright and from which edge, or round: an orb or a ring. A bar takes its whole space, a round one the square in its middle: size it by its window or cell.",
            choice(FILLS.iter().map(|(_, value, called)| (*value, *called))),
            Value::Text(fills_value(now.fills)),
            now.fills != default.fills,
        ),
        row(
            "ring",
            "Ring thickness",
            "A ring's thickness, in percent of its radius: 100 is a disc.",
            RowKind::Whole {
                min: u32::from(RING_LEAST),
                max: 100,
            },
            Value::Text(now.ring.to_string()),
            now.ring != default.ring,
        ),
        row(
            "text",
            "Text",
            "Where its words go: inside, beside it, or none.",
            choice(PLACES.iter().map(|(_, value, called)| (*value, *called))),
            Value::Text(place_value(now.place)),
            now.place != default.place,
        ),
    ])
    .chain(image_rows(now, pictures))
    .chain(emblems.map(|names| emblem_row(now, names)))
    .chain([
        Row::fold("Bar colours"),
        row(
            "color",
            "Colour",
            "Its fill's colour; empty, the theme's.",
            RowKind::Color,
            Value::Text(now.color.map(crate::menu::hex).unwrap_or_default()),
            now.color.is_some(),
        ),
        thresholds_row(now, default),
    ])
    .chain(text_rows(now, default))
    .map(|row| Row {
        needs: rests_on(&row.key, now),
        ..row
    })
    .collect()
}

/// What a bar shows, under its heading: its label, the game's word or its
/// current/max, and its percent.
fn says_rows(now: &Look, default: &Look) -> Vec<Row> {
    let says = |key: &str, label: &str, help: &str, on: bool, default: bool| Row {
        key: key.to_owned(),
        label: label.to_owned(),
        help: help.to_owned(),
        kind: RowKind::Toggle,
        value: Value::On(on),
        here: on != default,
        from: None,
        needs: None,
    };
    vec![
        Row::heading("Shows"),
        says(
            "label",
            "Says its label",
            "Its name: HP, MP, Stance, Mind.",
            now.says.label,
            default.says.label,
        ),
        // A bar the game words has its word to say, and no current/max.
        if default.says.words {
            says(
                "words",
                "Says the game's word",
                "What the game calls it: offensive, Light, clear as a bell.",
                now.says.words,
                default.says.words,
            )
        } else {
            says(
                "numbers",
                "Says current/max",
                "350/400, when the game has said both.",
                now.says.numbers,
                default.says.numbers,
            )
        },
        says(
            "percent",
            "Says its percent",
            "87%.",
            now.says.percent,
            default.says.percent,
        ),
    ]
}

/// Why the row `key` of a bar looking as `now` does nothing now, when it
/// does nothing: what it shapes is not drawn.
fn rests_on(key: &str, now: &Look) -> Option<String> {
    match key {
        "ring" if now.fills != Fills::Ring => Some("Set Fills to a ring first."),
        "label" | "words" | "numbers" | "percent" | "text_color" | "outline_color" | "outline"
            if now.place == Place::Hidden =>
        {
            Some("Set Text to show the words first.")
        }
        "track" if now.fills == Fills::Orb => Some("An orb has no track: it wears its glass."),
        "track" if now.background.is_some() => {
            Some("Take the background away first: the track shows only without one.")
        }
        _ => None,
    }
    .map(str::to_owned)
}

/// A bar's words' colour and their outline's colour and width, as `now`
/// has them.
fn text_rows(now: &Look, default: &Look) -> [Row; 3] {
    let color = |key: &str, label: &str, help: &str, set: Option<[u8; 3]>| Row {
        key: key.to_owned(),
        label: label.to_owned(),
        help: help.to_owned(),
        kind: RowKind::Color,
        value: Value::Text(set.map(crate::menu::hex).unwrap_or_default()),
        here: set.is_some(),
        from: None,
        needs: None,
    };
    [
        color(
            "text_color",
            "Text colour",
            "Its words' colour; empty, black or white inside the bar, whichever reads over what \
             is behind them, and the theme's text colour beside it.",
            now.text_color,
        ),
        color(
            "outline_color",
            "Outline colour",
            "The outline round its words; empty, the other of black and white from the words \
             inside the bar, and no outline beside it.",
            now.outline_color,
        ),
        Row {
            key: "outline".to_owned(),
            label: "Outline width".to_owned(),
            help: format!(
                "The outline's width, in points, 0 to {}: 0 is none.",
                Look::OUTLINE_MOST
            ),
            kind: RowKind::Whole {
                min: 0,
                max: u32::from(Look::OUTLINE_MOST),
            },
            value: Value::Text(now.outline.to_string()),
            here: now.outline != default.outline,
            from: None,
            needs: None,
        },
    ]
}

/// The pulse's Clock row: just a clock, in place of its bar.
fn clock_row(now: &Look, default: &Look) -> Row {
    Row {
        key: "clock".to_owned(),
        label: "Clock".to_owned(),
        help: "Just the words, no bar: a roundtime's seconds left, or the pulse's seconds to \
               its earliest, then below zero until it comes."
            .to_owned(),
        kind: RowKind::Toggle,
        value: Value::On(now.clock),
        here: now.clock != default.clock,
        from: None,
        needs: None,
    }
}

/// A bar widget's images, as `now` has them: the fill's, the one under it
/// and the one over it, each from the pool. An orb's are the orb art, each
/// from its own folder: the liquids, the glasses, the rims. A ring's or a
/// bar's are the strips, fills and backgrounds, and the overlay kits.
fn image_rows(now: &Look, pictures: &Pictures) -> Vec<Row> {
    let (orb, panel) = (now.fills == Fills::Orb, now.fills == Fills::Panel);
    let row = |key: &str, label: &str, help: &str, set: &Option<String>, kind: RowKind| Row {
        key: key.to_owned(),
        label: label.to_owned(),
        help: help.to_owned(),
        kind,
        value: Value::Text(set.clone().unwrap_or_default()),
        here: set.is_some(),
        from: None,
        needs: None,
    };
    vec![
        row(
            "fill_image",
            "Fill image",
            "Grey art the fill uncovers as it fills, in the fill's colour: a liquid. A ring's or a bar's is a strip, wrapped round or laid along it; an upright bar turns it a quarter.",
            &now.fill_image,
            if orb {
                art_choice(&pictures.orbs.fills)
            } else {
                art_choice(&pictures.strips.fills)
            },
        ),
        row(
            "background",
            "Background",
            "An image under the fill, in place of the empty part: an orb's glass, or a ring's or a bar's track from a pack. An orb with none wears the glass Hydra ships; a ring or a bar with none draws its track.",
            &now.background,
            if orb {
                art_choice(&pictures.orbs.backgrounds)
            } else {
                art_choice(&pictures.strips.backgrounds)
            },
        ),
        Row {
            key: "track".to_owned(),
            label: "Track".to_owned(),
            help: "What a ring or a bar shows under its fill with no background chosen: a tube shaded across, the tube with a cast of the bar's colour, or the fill's own strip, faint, brought to full brightness as it fills.".to_owned(),
            kind: choice(TRACKS.iter().map(|(_, value, called)| (*value, *called))),
            value: Value::Text(
                TRACKS
                    .iter()
                    .find(|(track, ..)| *track == now.track)
                    .map_or("", |(_, value, _)| value)
                    .to_owned(),
            ),
            here: now.track != Track::default(),
            from: None,
            needs: None,
        },
        row(
            "overlay",
            "Overlay",
            "Art laid over the bar and its fill: an orb's rim, or a vessel -- an hourglass, a flask, a lantern -- whose glass the orb's fill shows through, with no background under it; a ring's or a bar's kit, rails along it or round it and caps at a bar's ends, the fill kept between them.",
            &now.overlay,
            if orb {
                rim_or_vessel_choice(&pictures.orbs.overlays, &pictures.orbs.vessels)
            } else if panel {
                art_choice(&pictures.emblems)
            } else {
                art_choice(&pictures.strips.overlays)
            },
        ),
    ]
}

/// Which of its stat's two emblems a panel shows, `names` the two's.
fn emblem_row(now: &Look, (first, second): (&str, &str)) -> Row {
    Row {
        key: "emblem".to_owned(),
        label: "Emblem".to_owned(),
        help: "Which emblem a panel shows for this stat, from the emblem style its overlay is."
            .to_owned(),
        kind: choice([("first", first), ("second", second)].into_iter()),
        value: Value::Text(if now.second_emblem { "second" } else { "first" }.to_owned()),
        here: now.second_emblem,
        from: None,
        needs: None,
    }
}

/// The thinnest a ring may be, in percent of its radius.
const RING_LEAST: u8 = 5;
