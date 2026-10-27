//! The play window's own *Drawers* page, besides its widgets': each drawer
//! open or shut, how it shares the play area, its size and how much of the
//! main area a clip drawer hides. The arranging guides -- the grid, its
//! lines, the veil -- are set in the Menu's *Layout* list
//! (`crate::main_menu`).

use hydra_ui::settings::{Page, Row, RowKind, Value};

use crate::layout::{CLEAR, Drawer, Drawers, Mode, THINNEST, Zone};

/// The *Drawers* page's id: a page of the play window's, as its widgets'
/// are.
pub(crate) const DRAWERS_PAGE: &str = "widget:drawers";

/// The most a drawer may be, across or down, in points.
const WIDEST: f32 = 2000.0;

/// The *Drawers* page: each drawer under its name.
pub(super) fn drawers_page(drawers: &Drawers, file: String) -> Page {
    let plain = Drawers::default();
    let mut rows = Vec::new();
    for zone in Zone::DRAWERS {
        let (Some(drawer), Some(was)) = (drawers.get(zone), plain.get(zone)) else {
            continue;
        };
        rows.extend(drawer_rows(zone, drawer, was));
    }
    Page {
        id: DRAWERS_PAGE.to_owned(),
        title: "Drawers".to_owned(),
        file,
        takes: "at once".to_owned(),
        problem: None,
        rows,
    }
}

/// One drawer's rows, under its name, `was` as it is unless chosen.
fn drawer_rows(zone: Zone, drawer: &Drawer, was: &Drawer) -> Vec<Row> {
    let key = |what: &str| format!("{}_{what}", side(zone));
    let across = matches!(zone, Zone::Top | Zone::Bottom);
    let mut rows = vec![
        Row::heading(zone.name()),
        Row {
            key: key("open"),
            label: "Open".to_owned(),
            help: "Drawn, with its windows. Drag a window into an open drawer to keep it \
                   there."
                .to_owned(),
            kind: RowKind::Toggle,
            value: Value::On(drawer.open),
            here: drawer.open != was.open,
            from: None,
            needs: None,
        },
        Row {
            key: key("mode"),
            label: "Opens by".to_owned(),
            help: "Pushing: it takes its room from the main area, whose windows move over. \
                   Clipping: it lies over the main area, which stays where it is."
                .to_owned(),
            kind: RowKind::Choice(vec![
                ("push".to_owned(), "Pushing".to_owned()),
                ("clip".to_owned(), "Clipping".to_owned()),
            ]),
            value: Value::Text(mode_key(drawer.mode).to_owned()),
            here: drawer.mode != was.mode,
            from: None,
            needs: None,
        },
        Row {
            key: key("size"),
            label: if across { "Height" } else { "Width" }.to_owned(),
            help: format!("In points, {THINNEST} to {WIDEST}; dragging its edge sizes it too."),
            kind: RowKind::Slider {
                min: f64::from(THINNEST),
                max: f64::from(WIDEST),
                step: 10.0,
            },
            value: Value::Text(format!("{}", drawer.size.round())),
            here: (drawer.size - was.size).abs() > f32::EPSILON,
            from: None,
            needs: None,
        },
    ];
    if drawer.mode == Mode::Clip {
        rows.push(Row {
            key: key("opacity"),
            label: "Opacity".to_owned(),
            help: format!(
                "How much of the main area it hides, in percent. Below {}, a click on the \
                 drawer where no window is reaches what is under it.",
                (CLEAR * 100.0).round()
            ),
            kind: RowKind::Slider {
                min: 0.0,
                max: 100.0,
                step: 5.0,
            },
            value: Value::Text(format!("{}", (drawer.opacity * 100.0).round())),
            here: (drawer.opacity - was.opacity).abs() > f32::EPSILON,
            from: None,
            needs: None,
        });
    }
    rows
}

/// The *Drawers* page's `key` set to `to` in `drawers`, or back to its
/// own. What was done.
///
/// # Errors
///
/// The key names no drawer's row, or `to` does not read as its row's.
pub(super) fn drawers_set(
    drawers: &mut Drawers,
    key: &str,
    to: Option<&str>,
) -> Result<String, String> {
    let (zone, what) = Zone::DRAWERS
        .into_iter()
        .find_map(|zone| {
            key.strip_prefix(side(zone))
                .and_then(|rest| rest.strip_prefix('_'))
                .map(|what| (zone, what))
        })
        .ok_or_else(|| format!("The drawers have no setting {key}."))?;
    let was = *Drawers::default()
        .get(zone)
        .ok_or_else(|| format!("No {}.", zone.name()))?;
    let drawer = drawers
        .get_mut(zone)
        .ok_or_else(|| format!("No {}.", zone.name()))?;
    let name = zone.name();
    Ok(match what {
        "open" => {
            drawer.open = match to {
                None => was.open,
                Some("on") => true,
                Some("off") => false,
                Some(other) => return Err(format!("`{other}` is not on or off.")),
            };
            format!(
                "The {} is {}.",
                name.to_lowercase(),
                if drawer.open { "open" } else { "shut" }
            )
        }
        "mode" => {
            drawer.mode = match to {
                None => was.mode,
                Some("push") => Mode::Push,
                Some("clip") => Mode::Clip,
                Some(other) => return Err(format!("`{other}` is not push or clip.")),
            };
            format!(
                "The {} opens by {}.",
                name.to_lowercase(),
                mode_said(drawer.mode)
            )
        }
        "size" => {
            drawer.size = match to {
                None => was.size,
                Some(written) => number(written, f64::from(WIDEST))?.max(THINNEST),
            };
            format!("The {} is {} points.", name.to_lowercase(), drawer.size)
        }
        "opacity" => {
            drawer.opacity = match to {
                None => was.opacity,
                Some(written) => number(written, 100.0)? / 100.0,
            };
            format!(
                "The {} hides {}% of what is under it.",
                name.to_lowercase(),
                (drawer.opacity * 100.0).round()
            )
        }
        other => return Err(format!("The {name} has no setting {other}.")),
    })
}

/// How a drawer's rows' keys name it.
fn side(zone: Zone) -> &'static str {
    match zone {
        Zone::Top => "top",
        Zone::Bottom => "bottom",
        Zone::Left => "left",
        Zone::Right | Zone::Main => "right",
    }
}

/// How the *Drawers* page writes `mode`.
fn mode_key(mode: Mode) -> &'static str {
    match mode {
        Mode::Push => "push",
        Mode::Clip => "clip",
    }
}

/// How a player says `mode`.
fn mode_said(mode: Mode) -> &'static str {
    match mode {
        Mode::Push => "pushing",
        Mode::Clip => "clipping",
    }
}

/// `written` read as a number from 0 to `most`.
fn number(written: &str, most: f64) -> Result<f32, String> {
    let written = written.trim();
    let read = written
        .parse::<f64>()
        .ok()
        .filter(|read| (0.0..=most).contains(read))
        .ok_or_else(|| format!("`{written}` is not a number from 0 to {most}."))?;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a number of points or a percent, checked"
    )]
    Ok(read as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each drawer is under its name, opened, pushing or clipping, sized,
    /// and while it clips, as solid as its page says; put back, as it was.
    #[test]
    fn a_drawer_is_set_from_its_rows() {
        let mut drawers = Drawers::default();
        let page = drawers_page(&drawers, String::new());
        assert_eq!(page.id, DRAWERS_PAGE);
        let keys: Vec<&str> = page.rows.iter().map(|row| row.key.as_str()).collect();
        assert!(keys.contains(&"left_open") && keys.contains(&"bottom_size"));
        assert!(!keys.contains(&"left_opacity"), "only while it clips");
        drawers_set(&mut drawers, "left_open", Some("on")).expect("open");
        drawers_set(&mut drawers, "left_mode", Some("clip")).expect("clips");
        drawers_set(&mut drawers, "left_size", Some("300")).expect("sized");
        drawers_set(&mut drawers, "left_opacity", Some("40")).expect("seen through");
        assert!(drawers.left.open);
        assert_eq!(drawers.left.mode, Mode::Clip);
        assert!((drawers.left.size - 300.0).abs() < f32::EPSILON);
        assert!((drawers.left.opacity - 0.4).abs() < 0.001);
        let page = drawers_page(&drawers, String::new());
        assert!(
            page.rows
                .iter()
                .any(|row| row.key == "left_opacity" && row.here)
        );
        assert!(drawers_set(&mut drawers, "left_mode", Some("slide")).is_err());
        assert!(drawers_set(&mut drawers, "middle_open", Some("on")).is_err());
        for what in ["open", "mode", "size", "opacity"] {
            drawers_set(&mut drawers, &format!("left_{what}"), None).expect("put back");
        }
        assert_eq!(drawers, Drawers::default());
    }
}
