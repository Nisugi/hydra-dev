//! The label before what a hand holds, a spell prepared, or an item kept
//! in reserve, as the player chose it on the widget's page.
//!
//! Each of the Right hand, Left hand, Spell hand and Reserve slots
//! widgets draws a label and then what the game says: `Right: a steel
//! broadsword`. The label is the player's to write, colon and all: `[R]`,
//! a glyph, an emoji; blank, and what the game says stands alone. The
//! Reserve slots widget's label is written once for every slot, `{n}` in
//! it the slot's number from 1: `R{n}:`.

use hydra_ui::settings::{Row, RowKind, Value};
use serde::{Deserialize, Serialize};

use super::Widget;

/// What the player chose for one such widget on its page.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LabelLook {
    /// The label as written; `None`, the widget's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) label: Option<String>,
}

/// The key of the label row.
const LABEL: &str = "label";

/// Where the slot's number goes in the Reserve slots widget's label.
pub(crate) const NUMBER: &str = "{n}";

/// The label `widget` draws unless the player wrote one; `None` for a
/// widget that draws none.
pub(crate) fn own(widget: &Widget) -> Option<&'static str> {
    match widget {
        Widget::RightHand => Some("Right:"),
        Widget::LeftHand => Some("Left:"),
        Widget::Prepared => Some("Spell:"),
        Widget::Reserve => Some("R{n}:"),
        _ => None,
    }
}

/// The label `widget` draws: the player's when written, else its own. A
/// `:shortcode:` in it is its emoji.
pub(crate) fn label(widget: &Widget, look: Option<&LabelLook>) -> String {
    let label = look
        .and_then(|look| look.label.clone())
        .or_else(|| own(widget).map(str::to_owned))
        .unwrap_or_default();
    hydra_ui::emoji::expanded(&label).unwrap_or(label)
}

/// `label`, then `said`: the two a space apart, or `said` alone when the
/// label is blank. For a reserve slot, `number` is put where `{n}` is.
pub(crate) fn before(label: &str, number: Option<usize>, said: &str) -> String {
    let label = match number {
        Some(n) => label.replace(NUMBER, &n.to_string()),
        None => label.to_owned(),
    };
    if label.trim().is_empty() {
        said.to_owned()
    } else {
        format!("{label} {said}")
    }
}

/// The widget's rows: its label.
pub(crate) fn rows(widget: &Widget, look: Option<&LabelLook>) -> Vec<Row> {
    let Some(own) = own(widget) else {
        return Vec::new();
    };
    let written = look.and_then(|look| look.label.as_deref());
    let slots = if *widget == Widget::Reserve {
        format!(" {NUMBER} in it is the slot's number, from 1.")
    } else {
        String::new()
    };
    vec![Row {
        key: LABEL.to_owned(),
        label: "Label".to_owned(),
        help: format!(
            "Before what the game says, as written: `{own}`, `[R]`, an emoji; blank, and \
             what the game says stands alone.{slots}"
        ),
        kind: RowKind::Text,
        value: Value::Text(written.unwrap_or(own).to_owned()),
        here: written.is_some(),
        from: None,
        needs: None,
    }]
}

/// Set the widget's `key` to `to`, or back to its own.
pub(crate) fn set(look: &mut LabelLook, key: &str, to: Option<&str>) -> Result<(), String> {
    match key {
        LABEL => {
            look.label = to.map(str::trim).map(str::to_owned);
            Ok(())
        }
        other => Err(format!("The label widget has no setting {other}.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A label written is drawn before what the game says, a blank one
    /// leaves it alone, and a reserve slot's takes its number.
    #[test]
    fn a_label_is_drawn_as_written() {
        let mut look = LabelLook::default();
        assert_eq!(label(&Widget::RightHand, Some(&look)), "Right:");
        set(&mut look, "label", Some(" [R] ")).expect("set");
        assert_eq!(label(&Widget::RightHand, Some(&look)), "[R]");
        set(&mut look, "label", Some(":crossed_swords:")).expect("set");
        assert_eq!(label(&Widget::RightHand, Some(&look)), "\u{2694}\u{fe0f}");
        assert_eq!(before("[R]", None, "a broadsword"), "[R] a broadsword");
        assert_eq!(before("", None, "a broadsword"), "a broadsword");
        assert_eq!(before("R{n}:", Some(2), "a wand"), "R2: a wand");
        set(&mut look, "label", None).expect("back");
        assert_eq!(look, LabelLook::default());
        assert!(set(&mut look, "colour", Some("red")).is_err());
        assert_eq!(
            rows(&Widget::Reserve, None)[0].value,
            Value::Text("R{n}:".to_owned())
        );
        assert!(rows(&Widget::Aim, None).is_empty());
    }
}
