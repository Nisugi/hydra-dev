//! Custom indicators: one the player makes, with a name, lit by a rule of
//! their own, and drawn as the game's indicators are (`status.rs`): a pill,
//! or an icon, hidden while off when its look says.
//!
//! **Its rule** is one of two, chosen on its page:
//! - **a condition**, built as a highlight's *When* is: vitals, effects,
//!   the game's indicators, hands, the stance, the room, the flags triggers
//!   set and the custom statuses they light;
//! - **a game value**, any value of the game state, picked by its path as a
//!   hub card's field is (`field.rs`), and a test of it: it is set, it
//!   equals some words, it is more or less than a number.
//!
//! Each is kept in the layout by the widget's id: its name, its rule and its
//! look together, a change on its page kept at once.
//!
//! **What cannot be told is off**, as a game indicator not yet reported is:
//! one with no rule yet, with the character's state not known yet, or
//! whose value is no longer in the game state is drawn off, and its hover
//! says why.

use std::time::Duration;

use egui::Id;
use hydra_model::GameState;
use hydra_ui::condition::{Condition, Flags, World};
use hydra_ui::settings::{Row, RowKind, Value};
use serde::{Deserialize, Serialize};

use super::status::{self, IndicatorLook, IndicatorShown};
use crate::theme::T;

/// What a custom indicator with no name of its own is called.
pub(crate) const UNNAMED: &str = hydra_ui::widget::UNNAMED_INDICATOR;

/// A custom indicator: its name, its rule and its look.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct CustomIndicator {
    /// What it is called: drawn on its pill, and its page's and window's
    /// title. None, [`UNNAMED`].
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) name: String,
    /// Which rule lights it: the condition, or the game value.
    #[serde(default)]
    pub(crate) by: By,
    /// The condition it is lit by, once one is built.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) when: Option<Condition>,
    /// The game value it is lit by: its path through the state's print,
    /// once one is picked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) value: Vec<String>,
    /// The test of the game value.
    #[serde(default)]
    pub(crate) test: Test,
    /// What the game value is compared to: words or a number for
    /// *equals*, a number for *more than* and *less than*.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) than: String,
    /// Its look: a pill or an icon, hidden while off or not.
    #[serde(default, skip_serializing_if = "is_plain")]
    pub(crate) look: IndicatorLook,
}

impl CustomIndicator {
    /// What it is called: its own name, or [`UNNAMED`].
    pub(crate) fn name(&self) -> &str {
        if self.name.is_empty() {
            UNNAMED
        } else {
            &self.name
        }
    }
}

/// Whether `look` is the plain one, a pill shown while off.
fn is_plain(look: &IndicatorLook) -> bool {
    *look == IndicatorLook::default()
}

/// Which of its rules lights a custom indicator.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum By {
    /// A condition holds.
    #[default]
    When,
    /// A game value passes its test.
    Value,
}

impl By {
    /// Each, as its page's row writes it and as a player calls it.
    const ALL: [(By, &'static str, &'static str); 2] = [
        (By::When, "when", "a condition"),
        (By::Value, "value", "a game value"),
    ];
}

/// A test of a game value, as the Field widget says the value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Test {
    /// It holds something: not none, not empty, not false, not zero, not
    /// an empty list.
    #[default]
    Set,
    /// It is these words, case aside; or this number, when both are
    /// numbers.
    Equals,
    /// It is a number more than this one.
    More,
    /// It is a number less than this one.
    Less,
}

impl Test {
    /// Each, as its page's row writes it and as a player calls it.
    const ALL: [(Test, &'static str, &'static str); 4] = [
        (Test::Set, "set", "is set"),
        (Test::Equals, "equals", "equals"),
        (Test::More, "more", "is more than"),
        (Test::Less, "less", "is less than"),
    ];
}

/// The key of a custom indicator's page row for its name.
pub(crate) const NAME: &str = "custom_name";
/// The key of the row for which rule lights it.
pub(crate) const BY: &str = "custom_by";
/// The key of the row for its condition.
pub(crate) const WHEN: &str = "custom_when";
/// The key of the row for its game value.
pub(crate) const VALUE: &str = "custom_value";
/// The key of the row for its game value's test.
pub(crate) const TEST: &str = "custom_test";
/// The key of the row for what its game value is compared to.
pub(crate) const THAN: &str = "custom_than";

/// How a page's choice row offers `all`: each as it is written and called.
fn choices<K>(all: &[(K, &str, &str)]) -> RowKind {
    RowKind::Choice(
        all.iter()
            .map(|(_, written, called)| ((*written).to_owned(), (*called).to_owned()))
            .collect(),
    )
}

/// How `kind` is written, from `all`.
fn written<K: PartialEq>(all: &[(K, &'static str, &str)], kind: &K) -> &'static str {
    all.iter()
        .find(|(one, _, _)| one == kind)
        .map_or("", |(_, written, _)| *written)
}

/// A custom indicator's page rows: its name, which rule lights it and that
/// rule's own rows, then how it is drawn, `every` what every indicator
/// follows.
pub(crate) fn rows(custom: Option<&CustomIndicator>, every: &status::EveryIndicator) -> Vec<Row> {
    let custom = custom.cloned().unwrap_or_default();
    let row =
        |key: &str, label: &str, help: &str, kind: RowKind, (value, here): (Value, bool)| Row {
            key: key.to_owned(),
            label: label.to_owned(),
            help: help.to_owned(),
            kind,
            value,
            here,
            from: None,
            needs: None,
        };
    let mut rows = vec![
        row(
            NAME,
            "Name",
            "Drawn on its pill, and its window's title.",
            RowKind::Text,
            (Value::Text(custom.name.clone()), !custom.name.is_empty()),
        ),
        row(
            BY,
            "Lit by",
            "A condition, built as a trigger's When is; or any value of the character's \
             game state, and a test of it.",
            choices(&By::ALL),
            (
                Value::Text(written(&By::ALL, &custom.by).to_owned()),
                custom.by != By::default(),
            ),
        ),
    ];
    match custom.by {
        By::When => rows.push(row(
            WHEN,
            "When",
            "Lit while this holds: vitals, effects, the game's indicators, hands, the stance, \
             the room, the flags triggers set and the custom statuses they light. The mark \
             beside each test shows whether it holds now.",
            RowKind::Condition,
            (
                custom
                    .when
                    .as_ref()
                    .and_then(|when| serde_json::to_string(when).ok())
                    .map_or(Value::Unset, Value::Text),
                custom.when.is_some(),
            ),
        )),
        By::Value => {
            rows.push(row(
                VALUE,
                "Game value",
                "Any value of the character's game state, picked from its print as a hub \
                 card's field is.",
                RowKind::GameValue,
                (
                    (!custom.value.is_empty())
                        .then(|| serde_json::to_string(&custom.value).ok())
                        .flatten()
                        .map_or(Value::Unset, Value::Text),
                    !custom.value.is_empty(),
                ),
            ));
            rows.push(row(
                TEST,
                "Lit when it",
                "Is set: it holds something, not none, empty, false or zero. Equals: these \
                 words, case aside, or this number. More than, less than: a number. A list \
                 or a record counts as how many it holds.",
                choices(&Test::ALL),
                (
                    Value::Text(written(&Test::ALL, &custom.test).to_owned()),
                    custom.test != Test::default(),
                ),
            ));
            if custom.test != Test::Set {
                rows.push(row(
                    THAN,
                    "Compared to",
                    "The words or the number the value is compared to.",
                    RowKind::Text,
                    (Value::Text(custom.than.clone()), !custom.than.is_empty()),
                ));
            }
        }
    }
    // How it is drawn: never a style's, which has no picture for it.
    rows.push(Row::heading("How it is drawn"));
    rows.extend(status::indicator_rows(
        Some(&custom.look),
        every,
        (false, None),
    ));
    rows
}

/// `key`, one of a custom indicator's page rows, set to `to` in `custom`;
/// back to its default with none.
///
/// # Errors
///
/// The key is not a custom indicator's, or `to` does not read as its
/// row's.
pub(crate) fn set(custom: &mut CustomIndicator, key: &str, to: Option<&str>) -> Result<(), String> {
    match key {
        NAME => to
            .map(str::trim)
            .unwrap_or_default()
            .clone_into(&mut custom.name),
        BY => {
            custom.by = match to {
                None => By::default(),
                Some(written) => By::ALL
                    .iter()
                    .find(|(_, one, _)| *one == written)
                    .map(|(by, _, _)| *by)
                    .ok_or_else(|| format!("`{written}` is not a condition or a game value."))?,
            };
        }
        WHEN => {
            custom.when = match to {
                None => None,
                Some(written) => Some(
                    serde_json::from_str(written)
                        .map_err(|why| format!("That is not a condition: {why}."))?,
                ),
            };
        }
        VALUE => {
            custom.value = match to {
                None => Vec::new(),
                Some(written) => serde_json::from_str(written)
                    .map_err(|why| format!("That is not a game value's path: {why}."))?,
            };
        }
        TEST => {
            custom.test = match to {
                None => Test::default(),
                Some(written) => Test::ALL
                    .iter()
                    .find(|(_, one, _)| *one == written)
                    .map(|(test, _, _)| *test)
                    .ok_or_else(|| {
                        format!("`{written}` is not a test: set, equals, more or less.")
                    })?,
            };
        }
        THAN => {
            let than = to.map(str::trim).unwrap_or_default();
            if matches!(custom.test, Test::More | Test::Less)
                && !than.is_empty()
                && number(than).is_none()
            {
                return Err(format!("`{than}` is not a number."));
            }
            than.clone_into(&mut custom.than);
        }
        _ => status::indicator_set(&mut custom.look, key, to)?,
    }
    Ok(())
}

/// Whether `value`, as the Field widget says a value, passes `test`
/// against `than`.
pub(crate) fn passes(test: Test, than: &str, value: &str) -> bool {
    let (than, value) = (than.trim(), value.trim());
    match test {
        Test::Set => is_set(value),
        Test::Equals => match (number(value), number(than)) {
            (Some(left), Some(right)) => (left - right).abs() < f64::EPSILON,
            _ => value.to_lowercase() == than.to_lowercase(),
        },
        Test::More => number(value)
            .zip(number(than))
            .is_some_and(|(left, right)| left > right),
        Test::Less => number(value)
            .zip(number(than))
            .is_some_and(|(left, right)| left < right),
    }
}

/// Whether a value holds something: not none (`—`), not empty, not false,
/// not zero, not an empty list or record.
fn is_set(value: &str) -> bool {
    !matches!(value, "" | "—" | "false" | "[]" | "{}" | "\"\"")
        && !number(value).is_some_and(|number| number.abs() < f64::EPSILON)
}

/// The number a value says: itself, or how many a list or record holds as
/// the Field widget says it, after its kind -- `Effects (3)`.
fn number(value: &str) -> Option<f64> {
    let value = value.trim();
    let number = value.parse::<f64>().ok().or_else(|| {
        let (_, count) = value.strip_suffix(')')?.rsplit_once('(')?;
        count.trim().parse::<f64>().ok()
    })?;
    number.is_finite().then_some(number)
}

/// Why it cannot be told whether a custom indicator is lit: no condition
/// built yet.
const NO_CONDITION: &str = "it has no condition yet: build one on its page.";
/// No game value picked yet.
const NO_VALUE: &str = "it has no game value yet: pick one on its page.";
/// Nothing known of the character yet.
const NOT_KNOWN: &str = "nothing is known of the character yet.";
/// Its game value is not in the game state.
const NOT_FOUND: &str = "its game value is not in the game state now: pick it again on its page.";

/// Draw `custom` for the character in `state`, its flags and custom
/// statuses `marks` (none for another character's); `name` what it is
/// shown as and `shown` its look and icons; `key` where the state's print
/// is kept, for a game value. One with no rule is drawn off.
pub(super) fn draw(
    ui: &mut egui::Ui,
    custom: Option<&CustomIndicator>,
    (state, marks): (Option<&GameState>, Option<(&Flags, &Flags)>),
    (name, shown): (&str, Option<&IndicatorShown>),
    key: Id,
) {
    let told = match custom {
        Some(custom) => told(ui, custom, (state, marks), key),
        None => Err(NO_CONDITION),
    };
    let told = told.map_err(|why| ("not known", format!("{name}: {why} It counts as off.")));
    status::lamp(ui, name, &told, T::Accent, shown);
}

/// Whether `custom` is lit for the character in `state`, its flags and
/// custom statuses `marks`; why that cannot be told, when it cannot.
fn told(
    ui: &egui::Ui,
    custom: &CustomIndicator,
    (state, marks): (Option<&GameState>, Option<(&Flags, &Flags)>),
    key: Id,
) -> Result<bool, &'static str> {
    match custom.by {
        By::When => {
            let when = custom.when.as_ref().ok_or(NO_CONDITION)?;
            let state = state.ok_or(NOT_KNOWN)?;
            let none = Flags::default();
            let (flags, statuses) = marks.unwrap_or((&none, &none));
            // A flag, a status or an effect runs out on the clock, with no
            // word from the game: looked at again each second.
            ui.ctx().request_repaint_after(Duration::from_secs(1));
            Ok(when.holds(&World {
                state,
                flags,
                statuses,
                unix: unix_now(),
            }))
        }
        By::Value => {
            if custom.value.is_empty() {
                return Err(NO_VALUE);
            }
            let state = state.ok_or(NOT_KNOWN)?;
            let value = super::field::read(ui, state, &custom.value, key).ok_or(NOT_FOUND)?;
            Ok(passes(custom.test, &custom.than, &value))
        }
    }
}

/// The wall clock's seconds, for a condition's time of day.
fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
        })
}

#[cfg(test)]
mod tests;
