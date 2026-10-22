//! The play window's own pages, besides its widgets': *Drawers* -- each
//! drawer open or shut, how it shares the play area, its size and how much
//! of the main area a clip drawer hides -- and the arranging rows of the
//! *Window* page, under its title bar's: the grid's pitch, its lines'
//! strength and the veil over a custom window's cells.

use hydra_ui::settings::{Page, Row, RowKind, Value};

use crate::layout::{CLEAR, Drawer, Drawers, Guides, Mode, THINNEST, Zone};

/// The *Drawers* page's id: a page of the play window's, as its widgets'
/// are.
pub(crate) const DRAWERS_PAGE: &str = "widget:drawers";

/// The arranging rows' keys.
const GRID: &str = "grid";
const LINES: &str = "grid_lines";
const VEIL: &str = "veil";

/// The most a drawer may be, across or down, in points.
const WIDEST: f32 = 2000.0;

/// The *Window* page's arranging rows, under a heading of their own.
pub(super) fn arranging_rows(guides: Guides) -> Vec<Row> {
    let plain = Guides::default();
    let slider = |key: &str, label: &str, help: &str, (now, was): (f32, f32), most: f64| Row {
        key: key.to_owned(),
        label: label.to_owned(),
        help: help.to_owned(),
        kind: RowKind::Slider {
            min: 0.0,
            max: most,
            step: 1.0,
        },
        value: Value::Text(format!("{now}")),
        here: (now - was).abs() > f32::EPSILON,
        from: None,
    };
    vec![
        Row::heading("Arranging"),
        slider(
            GRID,
            "Grid",
            "What the windows' edges snap to, in points; 0 for none. Shift while \
             dragging snaps to nothing.",
            (guides.grid, plain.grid),
            64.0,
        ),
        slider(
            LINES,
            "Grid lines",
            "How strongly the grid shows while something is dragged, in percent.",
            (guides.lines, plain.lines),
            100.0,
        ),
        slider(
            VEIL,
            "Veil",
            "How much the wash over a custom window's cells hides while arranging, in \
             percent; 0 to see what they hold.",
            (guides.veil, plain.veil),
            100.0,
        ),
    ]
}

/// Whether `key` is one of the arranging rows'.
pub(super) fn is_arranging(key: &str) -> bool {
    [GRID, LINES, VEIL].contains(&key)
}

/// The arranging row `key` set to `to` in `guides`, or back to its own.
/// What was done.
///
/// # Errors
///
/// The key is not an arranging row's, or `to` is no number in its bounds.
pub(super) fn arranging_set(
    guides: &mut Guides,
    key: &str,
    to: Option<&str>,
) -> Result<String, String> {
    let plain = Guides::default();
    let (now, was, most, said) = match key {
        GRID => (&mut guides.grid, plain.grid, 64.0, "The grid"),
        LINES => (&mut guides.lines, plain.lines, 100.0, "The grid lines"),
        VEIL => (&mut guides.veil, plain.veil, 100.0, "The veil"),
        other => return Err(format!("The window has no setting {other}.")),
    };
    *now = match to {
        None => was,
        Some(written) => number(written, most)?,
    };
    Ok(format!("{said} is {} now.", *now))
}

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

    /// The arranging rows are the guides', set within their bounds and put
    /// back; one that differs is set here.
    #[test]
    fn the_arranging_rows_set_the_guides() {
        let mut guides = Guides::default();
        assert!(arranging_rows(guides).iter().all(|row| !row.here));
        arranging_set(&mut guides, GRID, Some("16")).expect("a pitch");
        arranging_set(&mut guides, VEIL, Some("30")).expect("a veil");
        assert!((guides.grid - 16.0).abs() < f32::EPSILON);
        assert!((guides.veil - 30.0).abs() < f32::EPSILON);
        let rows = arranging_rows(guides);
        assert_eq!(rows[0].kind, RowKind::Heading, "under a heading");
        assert!(rows.iter().any(|row| row.key == GRID && row.here));
        assert!(arranging_set(&mut guides, GRID, Some("65")).is_err());
        assert!(arranging_set(&mut guides, "pitch", Some("4")).is_err());
        arranging_set(&mut guides, GRID, None).expect("put back");
        assert!((guides.grid - Guides::default().grid).abs() < f32::EPSILON);
        assert!(is_arranging(LINES) && !is_arranging("left"));
    }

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
