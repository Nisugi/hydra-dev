//! A settings page, as a frontend draws it.
//!
//! There is one settings menu, reached by one button. It draws the pages it
//! is given; it knows no behavior.
//! The binary builds each page from a behavior's table of keys and its file,
//! and applies a change through the writer that behavior's `;` command
//! uses. So the command and the menu cannot disagree about a value, and a
//! file has one writer. Here so any frontend can draw the same pages.

/// One page of the menu: one file's settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    /// What a change names it by.
    pub id: String,
    /// What a player calls it.
    pub title: String,
    /// The file it is kept in, as the player would look for it.
    pub file: String,
    /// When what is changed takes effect: *"the next time Heal runs"*.
    pub takes: String,
    /// Why nothing on the page can be changed: its file is there and does not
    /// read, and is never written over.
    pub problem: Option<String>,
    /// Its settings, in the behavior's order.
    pub rows: Vec<Row>,
}

/// One setting on a page.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// The key a change names.
    pub key: String,
    /// What a player calls it.
    pub label: String,
    /// A line of what it does.
    pub help: String,
    /// How it is edited.
    pub kind: RowKind,
    /// Its value in effect.
    pub value: Value,
    /// Whether this page's file sets it, rather than its default.
    pub here: bool,
    /// Where its value came from, when there is more than one place it
    /// can: a setting's level -- `built in`, `global`, `the profile`, `the
    /// character's file`. Shown in place of *default*.
    pub from: Option<String>,
    /// Why it cannot be changed now, when it cannot: the setting it rests
    /// on is off -- `Turn on Claim the login reward first.` Drawn greyed
    /// and still, the reason on hover; `None`, it can be.
    pub needs: Option<String>,
}

impl Row {
    /// A heading `label` over the rows after it.
    #[must_use]
    pub fn heading(label: &str) -> Self {
        Self::titled(label, RowKind::Heading)
    }

    /// A heading `label` over the rows after it, up to the next heading,
    /// folded shut until it is clicked.
    #[must_use]
    pub fn fold(label: &str) -> Self {
        Self::titled(label, RowKind::Fold)
    }

    /// A row that is only its `label`, of `kind`.
    fn titled(label: &str, kind: RowKind) -> Self {
        Self {
            key: String::new(),
            label: label.to_owned(),
            help: String::new(),
            kind,
            value: Value::Unset,
            here: false,
            from: None,
            needs: None,
        }
    }
}

/// A table's column: its heading, and what its cells hold.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    /// Its heading.
    pub heading: String,
    /// What each of its cells holds, and so how one is edited.
    pub cell: Cell,
}

/// What a table's cell holds, and so how it is edited.
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    /// Words, typed.
    Words,
    /// A colour, written `#rrggbb`, picked; `none` when the cell may be
    /// left without one, written empty.
    Colour {
        /// It may be left without a colour.
        none: bool,
    },
    /// One of these, each its value and what a player calls it.
    Choice(Vec<(String, String)>),
}

impl Column {
    /// A column of words headed `heading`.
    #[must_use]
    pub fn words(heading: &str) -> Self {
        Self::of(heading, Cell::Words)
    }

    /// A column of colours headed `heading`, each cell holding one.
    #[must_use]
    pub fn colour(heading: &str) -> Self {
        Self::of(heading, Cell::Colour { none: false })
    }

    /// A column of colours headed `heading`, a cell holding one or none.
    #[must_use]
    pub fn colour_or_none(heading: &str) -> Self {
        Self::of(heading, Cell::Colour { none: true })
    }

    /// A column headed `heading`, each cell one of `choices`: each its
    /// value and what a player calls it.
    #[must_use]
    pub fn choice(heading: &str, choices: Vec<(String, String)>) -> Self {
        Self::of(heading, Cell::Choice(choices))
    }

    /// Columns of words, one under each of `headings`.
    #[must_use]
    pub fn all_words(headings: &[&str]) -> Vec<Self> {
        headings
            .iter()
            .map(|heading| Self::words(heading))
            .collect()
    }

    /// A column headed `heading` of `cell`.
    fn of(heading: &str, cell: Cell) -> Self {
        Self {
            heading: heading.to_owned(),
            cell,
        }
    }

    /// What a new row's cell in this column holds: a colour every cell
    /// must have, a grey to start from; else nothing.
    #[must_use]
    pub fn blank(&self) -> String {
        match self.cell {
            Cell::Colour { none: false } => "#808080".to_owned(),
            Cell::Words | Cell::Colour { none: true } | Cell::Choice(_) => String::new(),
        }
    }
}

/// How a setting is edited.
#[derive(Clone, Debug, PartialEq)]
pub enum RowKind {
    /// On or off.
    Toggle,
    /// A whole number, from `min` to `max`.
    Whole {
        /// The least.
        min: u32,
        /// The most.
        max: u32,
    },
    /// A number, from `min` to `max`.
    Number {
        /// The least.
        min: f64,
        /// The most.
        max: f64,
    },
    /// A number from `min` to `max` on a slider, in steps of `step`: a
    /// setting best judged by eye as it moves (a light's direction).
    Slider {
        /// The least.
        min: f64,
        /// The most.
        max: f64,
        /// How far one step moves it.
        step: f64,
    },
    /// Words.
    Text,
    /// A list of whole numbers.
    Numbers,
    /// A list of words.
    Words,
    /// Names each given a value: shown, and changed with the behavior's own
    /// command, which the row's help names.
    Map,
    /// One of these, each its value and what a player calls it: which way
    /// a bar fills.
    Choice(Vec<(String, String)>),
    /// A colour, its value written `#rrggbb`.
    Color,
    /// A font, chosen from those there are: a font file's stem or an
    /// installed font's family, as a theme names one.
    Font,
    /// A table of rows, each a cell under each of these columns: a quick
    /// bar's own links, page, name and command. Edited row by row, each cell
    /// as its column holds it; the change is written as a JSON array of
    /// rows, each an array of its cells.
    Table(Vec<Column>),
    /// A time of day on a slider, hours from midnight (0 to 24, a quarter
    /// hour a step), shown as a clock reads it (`14:15`).
    TimeOfDay,
    /// Words to toggle, each a button with its word on it, side by side
    /// across the page under the page's other rows, the row's label a
    /// heading over them: each on or off as it is clicked, none a default
    /// (the Infinite puppet's statuses, put on it to see how each looks).
    /// Each its value and what a player calls it. The row's value is the
    /// words on, a [`Value::List`]; a click writes the list as it is then,
    /// a comma between each (none on: back to its default, none).
    Buttons(Vec<(String, String)>),
    /// A heading over the rows after it.
    Heading,
    /// A heading over the rows after it, up to the next heading, folded
    /// shut until it is clicked.
    Fold,
    /// An icon: a cell of one of the icons folder's sheets, or a picture
    /// in it, as a hotbar's button takes one. Its value is the icon as a
    /// hotbar file writes one, in JSON; none, unset.
    Icon,
    /// How an icon is drawn over its picture: grey or not, and its border.
    /// Its value is the whole icon, in JSON, as an [`RowKind::Icon`] row's
    /// is; a change writes the whole icon.
    IconLook,
    /// A condition, built as a highlight's *When* is: vitals, effects,
    /// indicators, hands, the stance, the room, flags and custom statuses
    /// (`crate::condition`). Its value is the condition in JSON; none,
    /// unset.
    Condition,
    /// A value of the character's game state, picked from the state's print
    /// as a hub card's field is: its path, each step a field's name or an
    /// item's place in a list, `[2]`. Its value is the path in JSON, a list
    /// of the steps; none, unset.
    GameValue,
}

/// A setting's value, as written: numbers are text, so nothing is lost to a
/// conversion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// Unset, with no default.
    Unset,
    /// On or off.
    On(bool),
    /// A number or words.
    Text(String),
    /// A list.
    List(Vec<String>),
    /// Names each given a value.
    Map(Vec<(String, String)>),
    /// Rows of cells, for a [`RowKind::Table`].
    Table(Vec<Vec<String>>),
}

/// One setting changed from the menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// The character, as the roster names it: `GAME:Name`.
    pub character: String,
    /// The page's [`Page::id`].
    pub page: String,
    /// The row's [`Row::key`].
    pub key: String,
    /// The value, written as it would be typed after `;heal set <key>`;
    /// `None` puts it back to its default.
    pub to: Option<String>,
}

/// A value as a field shows it: a list's items joined by commas, a map's
/// pairs `name = value`, a table's rows with their cells between bars.
#[must_use]
pub fn shown(value: &Value) -> String {
    match value {
        Value::Unset => String::new(),
        Value::On(on) => on.to_string(),
        Value::Text(text) => text.clone(),
        Value::List(items) => items.join(", "),
        Value::Map(pairs) => pairs
            .iter()
            .map(|(name, value)| format!("{name} = {value}"))
            .collect::<Vec<_>>()
            .join(", "),
        Value::Table(rows) => rows
            .iter()
            .map(|cells| cells.join(" | "))
            .collect::<Vec<_>>()
            .join(", "),
    }
}

/// What was typed for a setting of `kind`, written as it would be typed
/// after the setting's own command (`;heal set <key>`): a number as it is,
/// words quoted, a list in brackets.
///
/// # Errors
///
/// What was typed is not of that kind, in words for the player; a kind
/// changed another way than by typing.
pub fn typed(kind: &RowKind, text: &str) -> Result<String, String> {
    let text = text.trim();
    let items = || {
        text.split([',', ' '])
            .map(str::trim)
            .filter(|item| !item.is_empty())
    };
    match kind {
        RowKind::Whole { min, max } => match text.parse::<u32>() {
            Ok(n) if (*min..=*max).contains(&n) => Ok(n.to_string()),
            _ => Err(format!("a whole number from {min} to {max}")),
        },
        RowKind::Number { min, max } | RowKind::Slider { min, max, .. } => {
            match text.parse::<f64>() {
                Ok(n) if (*min..=*max).contains(&n) => Ok(text.to_owned()),
                _ => Err(format!("a number from {min} to {max}")),
            }
        }
        RowKind::Text => Ok(quoted(text)),
        RowKind::Numbers => {
            let numbers: Result<Vec<u32>, _> = items().map(str::parse::<u32>).collect();
            numbers
                .map(|numbers| {
                    let listed: Vec<String> = numbers.iter().map(u32::to_string).collect();
                    format!("[{}]", listed.join(", "))
                })
                .map_err(|_| "whole numbers, separated by commas".to_owned())
        }
        RowKind::Words => {
            let words: Vec<String> = text
                .split(',')
                .map(str::trim)
                .filter(|word| !word.is_empty())
                .map(quoted)
                .collect();
            Ok(format!("[{}]", words.join(", ")))
        }
        RowKind::Toggle
        | RowKind::Map
        | RowKind::Choice(_)
        | RowKind::Color
        | RowKind::Font
        | RowKind::Table(_)
        | RowKind::TimeOfDay
        | RowKind::Buttons(_)
        | RowKind::Heading
        | RowKind::Fold
        | RowKind::Icon
        | RowKind::IconLook
        | RowKind::Condition
        | RowKind::GameValue => Err("changed another way".to_owned()),
    }
}

/// `text` as a TOML string: in quotes, a quote or a backslash in it escaped.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Words [`typed`] quoted, as they were typed; anything not in quotes, as
/// it is.
#[must_use]
pub fn unquoted(written: &str) -> String {
    let Some(inner) = written
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    else {
        return written.to_owned();
    };
    let mut words = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        words.push(match c {
            '\\' => chars.next().unwrap_or(c),
            _ => c,
        });
    }
    words
}

/// `hours` from midnight as a clock reads them: `14:15`.
#[must_use]
pub fn clock(hours: f64) -> String {
    let whole = hours.floor();
    let minutes = ((hours - whole) * 60.0).round();
    format!("{whole:02.0}:{minutes:02.0}")
}

/// A time of day typed as a clock reads it (`14:15`) or as hours
/// (`14.25`): hours from midnight.
#[must_use]
pub fn clock_read(text: &str) -> Option<f64> {
    let text = text.trim();
    match text.split_once(':') {
        Some((hours, minutes)) => {
            Some(hours.trim().parse::<f64>().ok()? + minutes.trim().parse::<f64>().ok()? / 60.0)
        }
        None => text.parse().ok(),
    }
    .filter(|hours| hours.is_finite())
}

/// A colour written `#rrggbb`, as a colour row holds it: six digits, no
/// other way of writing one.
#[must_use]
pub fn rgb(written: &str) -> Option<crate::theme::Rgb> {
    let digits = written.trim().strip_prefix('#')?;
    if digits.len() != 6 {
        return None;
    }
    let byte = |at: usize| u8::from_str_radix(digits.get(at..at + 2)?, 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// Bytes as a person reads them: `980 KB`, `56.8 MB`, `1.2 GB`. What the
/// *Player log* page, `;history` and the log window say a log takes.
#[must_use]
pub fn size(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;
    // Tenths by integer arithmetic, so no float cast is needed.
    let tenths = |unit: u64| {
        let t = (bytes.saturating_mul(10) + unit / 2) / unit;
        format!("{}.{}", t / 10, t % 10)
    };
    if bytes >= GB {
        format!("{} GB", tenths(GB))
    } else if bytes >= MB {
        format!("{} MB", tenths(MB))
    } else {
        format!("{} KB", bytes.div_ceil(KB))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A value is shown as a field has it.
    #[test]
    fn a_value_is_shown_as_a_field_has_it() {
        assert_eq!(shown(&Value::Unset), "");
        assert_eq!(shown(&Value::On(true)), "true");
        assert_eq!(
            shown(&Value::List(vec!["a".to_owned(), "b".to_owned()])),
            "a, b"
        );
        assert_eq!(
            shown(&Value::Map(vec![("x".to_owned(), "1".to_owned())])),
            "x = 1"
        );
        assert_eq!(
            shown(&Value::Table(vec![
                vec!["a".to_owned(), "b".to_owned()],
                vec!["c".to_owned()],
            ])),
            "a | b, c"
        );
    }

    /// What is typed is written as the setting's command takes it, or
    /// refused in words for the player.
    #[test]
    fn what_is_typed_is_written_or_refused() {
        let whole = RowKind::Whole { min: 1, max: 10 };
        assert_eq!(typed(&whole, " 7 ").as_deref(), Ok("7"));
        assert_eq!(
            typed(&whole, "11"),
            Err("a whole number from 1 to 10".to_owned())
        );
        let number = RowKind::Number { min: 0.0, max: 1.0 };
        assert_eq!(typed(&number, "0.5").as_deref(), Ok("0.5"));
        assert!(typed(&number, "2").is_err());
        assert_eq!(
            typed(&RowKind::Text, r#"say "hi" \o/"#).as_deref(),
            Ok(r#""say \"hi\" \\o/""#)
        );
        assert_eq!(
            typed(&RowKind::Numbers, "1, 2 3").as_deref(),
            Ok("[1, 2, 3]")
        );
        assert!(typed(&RowKind::Numbers, "1, x").is_err());
        assert_eq!(
            typed(&RowKind::Words, "a kobold, a rat,").as_deref(),
            Ok(r#"["a kobold", "a rat"]"#)
        );
        assert_eq!(
            typed(&RowKind::Toggle, "on"),
            Err("changed another way".to_owned())
        );
    }

    /// A time of day reads as a clock, and is read back from one or from
    /// hours.
    #[test]
    fn a_time_of_day_reads_as_a_clock() {
        assert_eq!(clock(14.25), "14:15");
        assert_eq!(clock(0.0), "00:00");
        assert_eq!(clock_read("14:15"), Some(14.25));
        assert_eq!(clock_read(" 6.5 "), Some(6.5));
        assert_eq!(clock_read("noon"), None);
        assert_eq!(clock_read("inf"), None);
    }

    /// A colour row's colour is six digits after `#`, and nothing else.
    #[test]
    fn a_colour_is_six_digits() {
        assert_eq!(rgb(" #12abFF "), Some([0x12, 0xab, 0xff]));
        assert_eq!(rgb("#fff"), None);
        assert_eq!(rgb("12abff"), None);
        assert_eq!(rgb("#12abfg"), None);
    }

    #[test]
    fn sizes_read_as_a_person_reads_them() {
        assert_eq!(size(0), "0 KB");
        assert_eq!(size(1), "1 KB");
        assert_eq!(size(980 * 1024), "980 KB");
        assert_eq!(size(66_400 * 1024), "64.8 MB");
        assert_eq!(size(3 * 1024 * 1024 * 1024 / 2), "1.5 GB");
    }
}
