//! A Vellum terminal layout read as a Hydra one: each window it shows, at
//! its place, as the widget that shows the same thing; the size of terminal
//! it was arranged for kept, so it scales as Vellum's did. A dashboard of
//! indicators becomes a row of indicators, and the four vitals in one
//! become four bars side by side.
//!
//! What has no widget here is said, not guessed: the command line (Hydra's
//! is at the foot of every screen), a window Vellum keeps hidden, a spacer,
//! another program's panel.

use hydra_ui::widget::{Category, Indicator, Widget};
use toml::{Table, Value};

use super::{Border, Layout, Window};

/// A window's text field, when it has one.
fn field<'a>(window: &'a Table, key: &str) -> Option<&'a str> {
    window.get(key).and_then(Value::as_str)
}

/// A window's number field, as a terminal's cells.
fn cells(window: &Table, key: &str) -> Option<u16> {
    window
        .get(key)
        .and_then(Value::as_integer)
        .and_then(|n| u16::try_from(n).ok())
}

/// A window's streams.
fn streams(window: &Table) -> Vec<String> {
    window
        .get("streams")
        .and_then(Value::as_array)
        .map(|streams| {
            streams
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// The widget showing what a text window of `streams` shows.
fn text_widget(streams: &[String]) -> Widget {
    match streams.first().map(String::as_str) {
        None | Some("main") => Widget::Story,
        Some("inv") => Widget::Stream("inv".to_owned()),
        Some(stream) => Widget::Stream(stream.to_owned()),
    }
}

/// The indicator Vellum names `id`.
fn indicator(id: &str) -> Option<Indicator> {
    let id = id.to_ascii_lowercase();
    let id = id.strip_prefix("icon").unwrap_or(&id);
    Indicator::ALL
        .into_iter()
        .find(|indicator| indicator.id() == id || indicator.name().eq_ignore_ascii_case(id))
}

/// What a Vellum window becomes.
enum Made {
    /// One widget.
    One(Widget),
    /// One window of these tabs.
    Tabs(Vec<Widget>),
    /// These widgets side by side, each its share of the window.
    Across(Vec<Widget>),
}

/// What a Vellum window of `kind` shows, as Hydra's widgets; or why it has
/// no widget here.
#[allow(
    clippy::too_many_lines,
    reason = "the table of Vellum's kinds, one arm each, read top to bottom"
)]
fn widgets(kind: &str, window: &Table) -> Result<Made, &'static str> {
    let id = field(window, "id").unwrap_or_default();
    let name = field(window, "name").unwrap_or_default();
    Ok(Made::One(match kind {
        "text" => text_widget(&streams(window)),
        "tabbedtext" => {
            let tabs = window
                .get("tabs")
                .and_then(Value::as_array)
                .map(|tabs| {
                    tabs.iter()
                        .filter_map(Value::as_table)
                        .map(|tab| text_widget(&streams(tab)))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            return Ok(if tabs.is_empty() {
                Made::One(Widget::Story)
            } else {
                Made::Tabs(tabs)
            });
        }
        "room" => Widget::Room,
        "compass" => Widget::Compass,
        "injury_doll" => Widget::Injuries,
        "hand" => match name.to_ascii_lowercase().as_str() {
            "left" => Widget::LeftHand,
            "spell" => Widget::Prepared,
            _ => Widget::RightHand,
        },
        "countdown" => match id {
            "casttime" => Widget::CastTime,
            "stun" | "stuntime" => Widget::Stun,
            _ => Widget::Roundtime,
        },
        "progress" => match id {
            "health" => Widget::Health,
            "mana" => Widget::Mana,
            "stamina" => Widget::Stamina,
            "spirit" => Widget::Spirit,
            "encumlevel" | "encumbrance" => Widget::Encumbrance,
            "pbarStance" | "stance" => Widget::Stance,
            "mindState" | "mind" => Widget::Mind,
            "nextLvlPB" => Widget::NextLevel,
            _ => return Err("a bar Hydra has no widget for"),
        },
        "indicator" => match field(window, "indicator_id")
            .or(Some(id))
            .and_then(indicator)
        {
            Some(which) => Widget::Indicator(which),
            None => return Err("an indicator Hydra does not know"),
        },
        "dashboard" => {
            let shown: Vec<Widget> = window
                .get("dashboard_indicators")
                .and_then(Value::as_array)
                .map(|ids| {
                    ids.iter()
                        .filter_map(Value::as_table)
                        .filter_map(|each| field(each, "id"))
                        .filter_map(indicator)
                        .map(Widget::Indicator)
                        .collect()
                })
                .unwrap_or_default();
            return if shown.is_empty() {
                Err("a dashboard of nothing Hydra knows")
            } else {
                Ok(Made::Across(shown))
            };
        }
        "minivitals" => {
            return Ok(Made::Across(vec![
                Widget::Health,
                Widget::Mana,
                Widget::Stamina,
                Widget::Spirit,
            ]));
        }
        "active_effects" => match field(window, "category").unwrap_or("ActiveSpells") {
            "Buffs" => Widget::Effects(Category::Buffs),
            "Debuffs" => Widget::Effects(Category::Debuffs),
            "Cooldowns" => Widget::Effects(Category::Cooldowns),
            _ => Widget::Effects(Category::ActiveSpells),
        },
        "targets" | "creaturefield" => Widget::Creatures,
        "players" => Widget::Players,
        "items" => Widget::Objects,
        "container" | "containers" => Widget::Containers,
        "quickbar" => Widget::Quick,
        "hotkeybar" => Widget::Hotbar,
        "spells" => Widget::Stream("Spells".to_owned()),
        "missingspells" => Widget::Missing,
        "inventory" => Widget::Stream("inv".to_owned()),
        "reserve" => Widget::Reserve,
        "quests" => Widget::Objectives,
        "bestiaryview" => Widget::Bestiary,
        "map" => Widget::Minimap,
        "gs4_experience" => Widget::ExperienceTotals,
        "encum" => Widget::EncumbranceDetail,
        "betrayer" => Widget::Dialog("BetrayerPanel".to_owned()),
        "dialogpanel" => Widget::Dialog(id.to_owned()),
        "performance" => Widget::Lag,
        "perception" => Widget::Stream("perception".to_owned()),
        "experience" => Widget::Stream("experience".to_owned()),
        "command_input" => return Err("Hydra's command line is at the foot of every screen"),
        "spacer" => return Err("a spacer, which Hydra leaves empty"),
        "multiaccount" => return Err("Hydra's hub does that"),
        "webui" | "lichui" => return Err("a script's own panel"),
        _ => return Err("a kind of window Hydra does not know"),
    }))
}

/// The frame a Vellum window has.
fn border(window: &Table) -> Border {
    if window.get("show_border").and_then(Value::as_bool) == Some(false) {
        return Border::None;
    }
    match field(window, "border_style").unwrap_or("single") {
        "rounded" => Border::Rounded,
        "double" => Border::Double,
        "thick" => Border::Thick,
        "none" => Border::None,
        _ => Border::Plain,
    }
}

/// `text`, a Vellum layout file, read as a Hydra layout, and what of it
/// was not brought: a line each.
///
/// # Errors
///
/// It is not TOML, or holds no windows.
pub fn import(text: &str) -> Result<(Layout, Vec<String>), String> {
    let table: Table = toml::from_str(text).map_err(|why| why.to_string())?;
    let cols = cells(&table, "terminal_width").unwrap_or(120);
    let rows = cells(&table, "terminal_height").unwrap_or(40);
    let windows = table
        .get("windows")
        .and_then(Value::as_array)
        .ok_or("It holds no [[windows]]: is it a Vellum layout?")?;
    let mut layout = Layout {
        cols,
        rows,
        windows: Vec::new(),
    };
    let mut left = Vec::new();
    for window in windows.iter().filter_map(Value::as_table) {
        let name = field(window, "name").unwrap_or("a window");
        if window.get("visible").and_then(Value::as_bool) == Some(false) {
            continue;
        }
        let kind = field(window, "widget_type").unwrap_or("text");
        let (row, col) = (
            cells(window, "row").unwrap_or(0),
            cells(window, "col").unwrap_or(0),
        );
        let (height, width) = (
            cells(window, "rows").unwrap_or(1),
            cells(window, "cols").unwrap_or(1),
        );
        let shown = match widgets(kind, window) {
            Ok(shown) => shown,
            Err(why) => {
                left.push(format!("{name} ({kind}): {why}."));
                continue;
            }
        };
        let frame = border(window);
        let title = field(window, "title")
            .filter(|title| !title.is_empty())
            .filter(|_| window.get("show_title").and_then(Value::as_bool) != Some(false))
            .map(str::to_owned);
        let shown = match shown {
            Made::One(widget) => {
                let mut each = Window::new((row, col), (height, width), vec![widget], frame);
                each.title = title;
                layout.windows.push(each);
                continue;
            }
            Made::Tabs(tabs) => {
                layout
                    .windows
                    .push(Window::new((row, col), (height, width), tabs, frame));
                continue;
            }
            Made::Across(shown) => shown,
        };
        // Several side by side, each its share of the width, unframed.
        let count = u16::try_from(shown.len()).unwrap_or(1);
        let share = (width / count).max(1);
        for (at, widget) in shown.into_iter().enumerate() {
            let at = u16::try_from(at).unwrap_or(0);
            let x = col + at * share;
            let cols = if at + 1 == count {
                width.saturating_sub(at * share)
            } else {
                share
            };
            layout.windows.push(Window::new(
                (row, x),
                (height, cols.max(1)),
                vec![widget],
                Border::None,
            ));
        }
    }
    if layout.windows.is_empty() {
        return Err("None of its windows has a widget here.".to_owned());
    }
    Ok((layout, left))
}

#[cfg(test)]
mod tests {
    use super::*;

    const VELLUM: &str = r#"
terminal_width = 120
terminal_height = 40

[[windows]]
name = "main"
widget_type = "tabbedtext"
row = 0
col = 0
rows = 30
cols = 90
border_style = "rounded"

[[windows.tabs]]
name = "Main"
streams = ["main"]

[[windows.tabs]]
name = "Thoughts"
streams = ["thoughts"]

[[windows]]
name = "command_input"
widget_type = "command_input"
row = 37
col = 0
rows = 3
cols = 120

[[windows]]
name = "stance"
widget_type = "progress"
id = "pbarStance"
row = 30
col = 0
rows = 1
cols = 30
show_border = false

[[windows]]
name = "minivitals"
widget_type = "minivitals"
row = 31
col = 0
rows = 1
cols = 40

[[windows]]
name = "thoughts"
widget_type = "text"
streams = ["thoughts"]
row = 0
col = 90
rows = 20
cols = 30
visible = false

[[windows]]
name = "dashboard"
widget_type = "dashboard"
row = 32
col = 0
rows = 1
cols = 20
[[windows.dashboard_indicators]]
id = "STUNNED"
[[windows.dashboard_indicators]]
id = "BLEEDING"
"#;

    /// Each window shown comes as the widget that shows the same thing; a
    /// tabbed window keeps its tabs; the vitals and a dashboard come side by
    /// side; the command line and a hidden window are said and left.
    #[test]
    fn a_vellum_layout_comes_as_hydras() {
        let (layout, left) = import(VELLUM).expect("read");
        assert_eq!((layout.cols, layout.rows), (120, 40));
        assert_eq!(
            layout.windows[0].tabs,
            [Widget::Story, Widget::Stream("thoughts".to_owned())]
        );
        assert_eq!(layout.windows[0].border, Border::Rounded);
        assert_eq!(layout.windows[1].tabs, [Widget::Stance]);
        assert_eq!(layout.windows[1].border, Border::None);
        let vitals: Vec<&Widget> = layout.windows[2..6].iter().map(|w| &w.tabs[0]).collect();
        assert_eq!(
            vitals,
            [
                &Widget::Health,
                &Widget::Mana,
                &Widget::Stamina,
                &Widget::Spirit
            ]
        );
        assert_eq!(layout.windows[2].cols + layout.windows[3].cols, 20);
        assert_eq!(
            layout.windows[6].tabs,
            [Widget::Indicator(Indicator::Stunned)]
        );
        assert_eq!(layout.windows.len(), 8);
        assert_eq!(left.len(), 1, "{left:?}");
        assert!(left[0].starts_with("command_input"));
    }

    /// What is not a Vellum layout is said so.
    #[test]
    fn what_is_not_a_layout_is_said() {
        assert!(import("not = [toml").is_err());
        assert!(import("x = 1").is_err());
    }
}
