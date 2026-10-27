//! A tab of a stack, as the player chose it on the widget's page: what it
//! is called, how wide it is, whether it keeps quiet, how it marks lines
//! unread, and its colours.
//!
//! A tab not showing marks what has come since it last showed: the count
//! after its name unless the player chose a dot or words of their own. A
//! quiet tab marks nothing and the next-unread key passes it by. The name
//! is the widget's unless the player wrote one; an emoji in it is its
//! glyph. The unread colour paints the tab while it has lines unread, the
//! showing colour while it is the one shown. A tab given a width takes it
//! in a strip across the top or bottom, and the tabs given none share what
//! is left (`crate::layout::tabs_and_body`).

use std::collections::BTreeMap;

use hydra_ui::settings::{Row, RowKind, Value};
use serde::{Deserialize, Serialize};

use crate::layout::Placed;

/// What the player chose for one tab.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TabLook {
    /// What the tab is called; `None`, the widget's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) title: Option<String>,
    /// How wide its tab is in a strip across the top or bottom, in points;
    /// `None`, it shares what the tabs given a width leave.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) width: Option<u16>,
    /// Marks nothing unread, and the next-unread key passes it by.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) quiet: bool,
    /// How lines unread are marked after the name.
    #[serde(default, skip_serializing_if = "Mark::is_count")]
    pub(crate) mark: Mark,
    /// The tab's colour while it has lines unread; `None`, the theme's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) unread: Option<[u8; 3]>,
    /// The tab's colour while it is the one showing; `None`, the theme's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) showing: Option<[u8; 3]>,
}

/// How a tab marks lines unread.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Mark {
    /// `Thoughts 3`: how many.
    #[default]
    Count,
    /// `Thoughts •`.
    Dot,
    /// The player's own words or glyph after the name.
    Words(String),
}

impl Mark {
    fn is_count(&self) -> bool {
        *self == Mark::Count
    }

    /// What follows the name for `unread` lines.
    fn said(&self, unread: u64) -> String {
        match self {
            Mark::Count => unread.to_string(),
            Mark::Dot => "\u{2022}".to_owned(),
            Mark::Words(words) => words.clone(),
        }
    }

    /// The choice's value on the page.
    fn key(&self) -> &str {
        match self {
            Mark::Count => "count",
            Mark::Dot => "dot",
            Mark::Words(_) => "words",
        }
    }
}

/// The keys of the tab rows on a widget's page, each beginning `tab_`.
pub(crate) const PREFIX: &str = "tab_";
const TITLE: &str = "tab_title";
const WIDTH: &str = "tab_width";
const QUIET: &str = "tab_quiet";
const MARK: &str = "tab_mark";
const WORDS: &str = "tab_words";
const UNREAD: &str = "tab_unread";
const SHOWING: &str = "tab_showing";
/// The key of the strip's side, which is the cell's, not the tab's.
pub(crate) const BAR: &str = "tab_bar";
/// The key of how the strip's tabs are drawn, the cell's too.
pub(crate) const LOOK: &str = "tab_look";
/// The key of how tall the strip's tabs are, the cell's too.
pub(crate) const HEIGHT: &str = "tab_height";
/// The least and most a tab may be tall, in points.
pub(crate) const HEIGHTS: (u8, u8) = (12, 64);
/// The tab look that is the theme's.
pub(crate) const THEMES: &str = "theme";

/// The row for which side the strip of the tab's cell runs along; `bar` as
/// it is, or `None` for a widget in no cell.
pub(crate) fn bar_row(bar: Option<crate::layout::Bar>) -> Row {
    use crate::layout::Bar;
    let now = bar.unwrap_or_default();
    Row {
        key: BAR.to_owned(),
        label: "Tab bar".to_owned(),
        help: "Which side of the cell its tabs run along, for every tab in the cell: \
               across the top or the bottom, or down the left or the right."
            .to_owned(),
        kind: RowKind::Choice(
            Bar::ALL
                .into_iter()
                .map(|bar| (bar.key().to_owned(), bar.label().to_owned()))
                .collect(),
        ),
        value: Value::Text(now.key().to_owned()),
        here: now != Bar::default(),
        from: None,
        needs: None,
    }
}

/// The row for how the tabs of the cell are drawn: as the theme says
/// (`look` none), or a style of the cell's own.
pub(crate) fn look_row(look: Option<hydra_ui::theme::TabStyle>) -> Row {
    use hydra_ui::theme::TabStyle;
    let mut choices = vec![(THEMES.to_owned(), "As the theme says".to_owned())];
    choices.extend(TabStyle::ALL.into_iter().map(|style| {
        let label = match style {
            TabStyle::Plain => "Plain words",
            TabStyle::Separated => "A line between each",
            TabStyle::Boxed => "An edge round each",
            TabStyle::Filled => "Each filled",
        };
        (style.name().to_owned(), label.to_owned())
    }));
    Row {
        key: LOOK.to_owned(),
        label: "Tab look".to_owned(),
        help: "How the cell's tabs are drawn, for every tab in the cell, so each reads as a \
               tab to press: the shown one is always marked."
            .to_owned(),
        kind: RowKind::Choice(choices),
        value: Value::Text(look.map_or(THEMES, TabStyle::name).to_owned()),
        here: look.is_some(),
        from: None,
        needs: None,
    }
}

/// The row for how tall the cell's tabs are: the theme's title bars'
/// height (`height` none), or the cell's own.
pub(crate) fn height_row(height: Option<u8>) -> Row {
    Row {
        key: HEIGHT.to_owned(),
        label: "Tab height".to_owned(),
        help: format!(
            "How tall each tab is, for every tab in the cell, in points, {} to {}; unset, the theme's title bars' height. Text taller than its tab is drawn smaller to fit.",
            HEIGHTS.0, HEIGHTS.1
        ),
        kind: RowKind::Whole {
            min: u32::from(HEIGHTS.0),
            max: u32::from(HEIGHTS.1),
        },
        value: height.map_or(Value::Unset, |height| Value::Text(height.to_string())),
        here: height.is_some(),
        from: None,
        needs: None,
    }
}

/// What a tab is called, with its unread mark when it has `unread` lines
/// and is not quiet: `Thoughts 3`. `:shortcode:`s are emoji.
pub(crate) fn name(look: Option<&TabLook>, widget_name: &str, unread: Option<u64>) -> String {
    let title = look
        .and_then(|look| look.title.clone())
        .unwrap_or_else(|| widget_name.to_owned());
    let title = hydra_ui::emoji::expanded(&title).unwrap_or(title);
    let quiet = look.is_some_and(|look| look.quiet);
    match unread.filter(|_| !quiet) {
        Some(unread) => {
            let mark = look
                .map_or(Mark::Count, |look| look.mark.clone())
                .said(unread);
            if mark.is_empty() {
                title
            } else {
                format!("{title} {mark}")
            }
        }
        None => title,
    }
}

/// The widest a tab can be made, in points.
const WIDEST: u16 = 1000;

/// Each of `tabs`' widths as its look in `looks` chose, in points; `None`
/// for one that shares.
pub(crate) fn widths(tabs: &[Placed], looks: &BTreeMap<u32, TabLook>) -> Vec<Option<f32>> {
    tabs.iter()
        .map(|tab| {
            looks
                .get(&tab.id)
                .and_then(|look| look.width)
                .map(f32::from)
        })
        .collect()
}

/// The tab's rows on its widget's page.
pub(crate) fn rows(look: Option<&TabLook>) -> Vec<Row> {
    let now = look.cloned().unwrap_or_default();
    let color = |key: &str, label: &str, help: &str, value: Option<[u8; 3]>| Row {
        key: key.to_owned(),
        label: label.to_owned(),
        help: help.to_owned(),
        kind: RowKind::Color,
        value: Value::Text(value.map(crate::menu::hex).unwrap_or_default()),
        here: value.is_some(),
        from: None,
        needs: None,
    };
    vec![
        Row {
            key: TITLE.to_owned(),
            label: "Tab title".to_owned(),
            help: "What its tab is called in a stack; empty, the widget's name. A \
                   :shortcode: is its emoji."
                .to_owned(),
            kind: RowKind::Text,
            value: Value::Text(now.title.clone().unwrap_or_default()),
            here: now.title.is_some(),
            from: None,
            needs: None,
        },
        Row {
            key: WIDTH.to_owned(),
            label: "Tab width".to_owned(),
            help: "How wide its tab is in a strip across the top or bottom, in points; 0, \
                   unless chosen, shares what the tabs given a width leave. Down a side, \
                   every tab is a line tall."
                .to_owned(),
            kind: RowKind::Whole {
                min: 0,
                max: u32::from(WIDEST),
            },
            value: Value::Text(now.width.unwrap_or(0).to_string()),
            here: now.width.is_some(),
            from: None,
            needs: None,
        },
        Row {
            key: QUIET.to_owned(),
            label: "Quiet tab".to_owned(),
            help: "Its tab marks nothing unread, and the next-unread key passes it by.".to_owned(),
            kind: RowKind::Toggle,
            value: Value::On(now.quiet),
            here: now.quiet,
            from: None,
            needs: None,
        },
        Row {
            key: MARK.to_owned(),
            label: "Unread mark".to_owned(),
            help: "After its tab's name while lines are unread: how many, a dot, or the \
                   words below."
                .to_owned(),
            kind: RowKind::Choice(vec![
                ("count".to_owned(), "How many".to_owned()),
                ("dot".to_owned(), "A dot".to_owned()),
                ("words".to_owned(), "These words".to_owned()),
            ]),
            value: Value::Text(now.mark.key().to_owned()),
            here: !now.mark.is_count(),
            from: None,
            needs: None,
        },
        Row {
            key: WORDS.to_owned(),
            label: "Unread words".to_owned(),
            help: "The words, or glyph, after the name when the mark is these words; a \
                   :shortcode: is its emoji."
                .to_owned(),
            kind: RowKind::Text,
            value: Value::Text(match &now.mark {
                Mark::Words(words) => words.clone(),
                _ => String::new(),
            }),
            here: matches!(now.mark, Mark::Words(_)),
            from: None,
            needs: None,
        },
        color(
            UNREAD,
            "Unread colour",
            "Its tab's colour while it has lines unread, #rrggbb; empty, the theme's.",
            now.unread,
        ),
        color(
            SHOWING,
            "Showing colour",
            "Its tab's colour while it is the one showing, #rrggbb; empty, the theme's.",
            now.showing,
        ),
    ]
    .into_iter()
    .map(|row| quieted(row, now.quiet))
    .collect()
}

/// `row` greyed when it says how unread lines are marked and the tab is
/// `quiet`: a quiet tab marks none.
fn quieted(row: Row, quiet: bool) -> Row {
    let unread = [MARK, WORDS, UNREAD].contains(&row.key.as_str());
    Row {
        needs: (unread && quiet)
            .then(|| "Turn off Quiet tab first: a quiet tab marks nothing unread.".to_owned()),
        ..row
    }
}

/// Set the tab's `key` to `to`, or back to its own.
pub(crate) fn set(look: &mut TabLook, key: &str, to: Option<&str>) -> Result<(), String> {
    let named = to.map(str::trim).filter(|to| !to.is_empty());
    let color = |named: Option<&str>| -> Result<Option<[u8; 3]>, String> {
        named
            .map(|to| hydra_ui::settings::rgb(to).ok_or_else(|| format!("`{to}` is not a colour.")))
            .transpose()
    };
    match key {
        TITLE => look.title = named.map(str::to_owned),
        WIDTH => {
            look.width = match named {
                None => None,
                Some(written) => {
                    let width = written
                        .parse::<u16>()
                        .ok()
                        .filter(|width| *width <= WIDEST)
                        .ok_or_else(|| {
                            format!("`{written}` is not a width from 0 to {WIDEST} points.")
                        })?;
                    (width > 0).then_some(width)
                }
            };
        }
        QUIET => {
            look.quiet = match named {
                None | Some("off") => false,
                Some("on") => true,
                Some(other) => return Err(format!("`{other}` is not on or off.")),
            };
        }
        MARK => {
            look.mark = match named {
                None | Some("count") => Mark::Count,
                Some("dot") => Mark::Dot,
                Some("words") => match &look.mark {
                    Mark::Words(_) => look.mark.clone(),
                    _ => Mark::Words(String::new()),
                },
                Some(other) => return Err(format!("`{other}` is not a mark.")),
            };
        }
        WORDS => {
            look.mark = match named {
                Some(words) => Mark::Words(words.to_owned()),
                None => match &look.mark {
                    Mark::Words(_) => Mark::Count,
                    other => other.clone(),
                },
            };
        }
        UNREAD => look.unread = color(named)?,
        SHOWING => look.showing = color(named)?,
        other => return Err(format!("A tab has no setting {other}.")),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tab is named as written, marks its unread as chosen, and keeps
    /// quiet when told to.
    #[test]
    fn a_tab_is_named_and_marked_as_chosen() {
        assert_eq!(name(None, "Thoughts", Some(3)), "Thoughts 3");
        assert_eq!(name(None, "Thoughts", None), "Thoughts");
        let mut look = TabLook::default();
        set(&mut look, "tab_title", Some(" Chat ")).expect("set");
        set(&mut look, "tab_mark", Some("dot")).expect("set");
        assert_eq!(name(Some(&look), "Thoughts", Some(3)), "Chat \u{2022}");
        set(&mut look, "tab_words", Some("!")).expect("set");
        assert_eq!(look.mark, Mark::Words("!".to_owned()));
        assert_eq!(name(Some(&look), "Thoughts", Some(3)), "Chat !");
        set(&mut look, "tab_quiet", Some("on")).expect("set");
        assert_eq!(name(Some(&look), "Thoughts", Some(3)), "Chat");
        set(&mut look, "tab_unread", Some("#ff0000")).expect("set");
        assert_eq!(look.unread, Some([0xff, 0, 0]));
        assert!(set(&mut look, "tab_unread", Some("red")).is_err());
        assert!(set(&mut look, "tab_size", Some("1")).is_err());
        set(&mut look, "tab_width", Some("30")).expect("set");
        assert_eq!(look.width, Some(30));
        assert!(set(&mut look, "tab_width", Some("wide")).is_err());
        assert_eq!(look.width, Some(30), "kept");
        let back: TabLook =
            serde_json::from_str(&serde_json::to_string(&look).expect("w")).expect("read");
        assert_eq!(back, look);
        assert_eq!(rows(None).len(), 7);
        set(&mut look, "tab_width", Some("0")).expect("set");
        assert_eq!(look.width, None, "0 shares");
    }
}
