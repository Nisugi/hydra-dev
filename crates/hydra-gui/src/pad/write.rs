//! The controller file's writer: one change at a time, the file's own text
//! kept -- comments, order, the tables the change does not touch -- and
//! the result read back first, so a change that would leave the file
//! unreadable is refused and the file left as it was. The controller page
//! makes a change to the text Hydra holds at once, and the same change to
//! the file with the next batch of saves (`crate::store`).
//!
//! Every character's file, when there is none yet, starts from Hydra's own
//! binds, so a change to one bind keeps the rest; a character's starts
//! empty, and holds only what is that character's.

use toml_edit::{Array, DocumentMut, InlineTable, Item, Table, Value, value};

use super::ControllerFile;
use super::rumble::Pattern;
use super::wheel::{DEFAULT, Slice};

/// What a bind is made to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BindTo {
    /// An action, by its name: `scroll_page_up`, `controller_modifier`.
    Action(String),
    /// Commands sent: a macro's text.
    Macro(String),
}

/// A change the Controller page asks for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ControllerChange {
    /// The bind of `key` made to do `to`, or taken out; the bind it was
    /// changed from, `was`, taken out.
    Bind {
        key: String,
        to: Option<BindTo>,
        was: Option<String>,
    },
    /// The legend made to list these keys.
    Legend(Vec<String>),
    /// Rumble on or off.
    RumbleOn(bool),
    /// The pattern a moment rumbles: `roundtime_end`, `stunned`, `death`.
    Moment { moment: String, pattern: String },
    /// The pattern at `at` among the file's made `to`, or taken out; one
    /// added for none.
    Pattern {
        at: Option<usize>,
        to: Option<Pattern>,
    },
    /// A tuning field made a word or a number.
    Tune { key: String, to: Tuned },
    /// The wheel `name` made these slices, or taken out.
    Wheel {
        name: String,
        ring: Option<Vec<Slice>>,
    },
    /// The wheel `name` aimed with a stick of its own, and its first slice
    /// set at an angle; none, the usual.
    WheelMeta {
        name: String,
        stick: Option<String>,
        start: Option<f32>,
    },
    /// The wheel `name` opened by `button`, every other button that opened
    /// it let go; by none, none.
    WheelButton {
        name: String,
        button: Option<String>,
    },
}

/// The action a button opens the wheel `name` with.
pub(crate) fn wheel_action(name: &str) -> String {
    if name == DEFAULT {
        "controller_wheel".to_owned()
    } else {
        format!("controller_wheel:{name}")
    }
}

/// `slice` as the file writes it, its folder's slices within it.
fn slice_table(slice: &Slice) -> InlineTable {
    let mut table = InlineTable::new();
    table.insert("label", Value::from(slice.label.as_str()));
    if !slice.command.is_empty() {
        table.insert("command", Value::from(slice.command.as_str()));
    }
    if let Some(color) = &slice.color {
        table.insert("color", Value::from(color.as_str()));
    }
    if let Some(span) = slice.span {
        table.insert("span", Value::from(f64::from(span)));
    }
    if let Some(inner) = slice.inner {
        table.insert("inner", Value::from(i64::from(inner)));
    }
    if slice.back {
        table.insert("back", Value::from(true));
    }
    if let Some(fire) = &slice.fire_type {
        table.insert("fire_type", Value::from(fire.as_str()));
    }
    if let Some(start) = slice.start {
        table.insert("start", Value::from(f64::from(start)));
    }
    if !slice.slices.is_empty() {
        let mut inner = Array::new();
        for child in &slice.slices {
            inner.push(Value::InlineTable(slice_table(child)));
        }
        table.insert("slices", Value::Array(inner));
    }
    table
}

/// A ring as the file writes it: an array of tables, a folder's slices
/// within its own.
fn ring_tables(ring: &[Slice]) -> toml_edit::ArrayOfTables {
    let mut tables = toml_edit::ArrayOfTables::new();
    for slice in ring {
        tables.push(slice_table(slice).into_table());
    }
    tables
}

/// A tuning field's value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Tuned {
    Word(String),
    Number(i64),
}

/// `old` with `change` made, and what was done.
///
/// # Errors
///
/// Why it cannot be made.
#[cfg(test)]
pub(crate) fn changed(old: &str, change: &ControllerChange) -> Result<(String, String), String> {
    changed_over(old, None, change)
}

/// [`changed`], `old` being a character's own file over everyone's,
/// `beneath`. A table the change touches that the character's file does
/// not have yet is taken whole from beneath first: the page showed
/// everyone's values, and a character's table replaces everyone's whole
/// (`Binds::of`), so one key written alone would reset the rest.
///
/// # Errors
///
/// Why it cannot be made.
pub(crate) fn changed_over(
    old: &str,
    beneath: Option<&str>,
    change: &ControllerChange,
) -> Result<(String, String), String> {
    let mut document: DocumentMut = old
        .parse()
        .map_err(|why| format!("Nothing was changed while the file does not read: {why}"))?;
    let table_touched = match change {
        ControllerChange::Tune { .. } => Some("controller_tuning"),
        ControllerChange::RumbleOn(_)
        | ControllerChange::Moment { .. }
        | ControllerChange::Pattern { .. } => Some("controller_rumble"),
        _ => None,
    };
    if let (Some(key), Some(beneath)) = (table_touched, beneath)
        && !document.contains_key(key)
        && let Ok(beneath) = beneath.parse::<DocumentMut>()
        && let Some(table) = beneath.get(key)
    {
        document.insert(key, table.clone());
    }
    let done = make(&mut document, change)?;
    let text = document.to_string();
    let (_, problems) = ControllerFile::read(&text);
    let (_, before) = ControllerFile::read(old);
    if problems.len() > before.len() {
        return Err(format!(
            "Nothing was changed: it would not read: {}",
            problems.join("; ")
        ));
    }
    Ok((text, done))
}

/// The table `key` of `document`, made when there is none.
fn table<'a>(document: &'a mut DocumentMut, key: &str) -> Result<&'a mut Table, String> {
    document
        .entry(key)
        .or_insert_with(|| Item::Table(Table::new()))
        .as_table_mut()
        .ok_or_else(|| format!("[{key}] is not a table this can change"))
}

fn make(document: &mut DocumentMut, change: &ControllerChange) -> Result<String, String> {
    match change {
        ControllerChange::Bind { key, to, was } => {
            let binds = table(document, "controller")?;
            if let Some(was) = was.as_ref().filter(|was| *was != key) {
                binds.remove(was);
            }
            match to {
                None => {
                    binds.remove(key);
                    Ok(format!("{key} is bound to nothing here"))
                }
                Some(BindTo::Action(name)) => {
                    binds.insert(key, value(name.as_str()));
                    Ok(format!("{key} does {name}"))
                }
                Some(BindTo::Macro(text)) => {
                    let mut written = InlineTable::new();
                    written.insert("macro_text", Value::from(text.as_str()));
                    binds.insert(key, Item::Value(Value::InlineTable(written)));
                    Ok(format!(
                        "{key} sends {}",
                        text.replace(['\r', '\n'], " ").trim()
                    ))
                }
            }
        }
        ControllerChange::Legend(keys) => {
            let legend = table(document, "controller_overlay")?;
            let mut buttons = Array::new();
            for key in keys {
                buttons.push(key.as_str());
            }
            legend.insert("buttons", value(buttons));
            Ok(if keys.is_empty() {
                "The legend lists nothing".to_owned()
            } else {
                format!("The legend lists {}", keys.join(", "))
            })
        }
        ControllerChange::RumbleOn(on) => {
            table(document, "controller_rumble")?.insert("enabled", value(*on));
            Ok(if *on { "Rumble on" } else { "Rumble off" }.to_owned())
        }
        ControllerChange::Moment { moment, pattern } => {
            table(document, "controller_rumble")?.insert(moment, value(pattern.as_str()));
            Ok(format!("{moment} rumbles {pattern}"))
        }
        ControllerChange::Pattern { at, to } => pattern(document, *at, to.as_ref()),
        ControllerChange::Wheel { name, ring } => wheel(document, name, ring.as_deref()),
        ControllerChange::WheelMeta { name, stick, start } => {
            let metas = table(document, "controller_wheels_meta")?;
            let meta = metas
                .entry(name)
                .or_insert_with(|| Item::Table(Table::new()))
                .as_table_mut()
                .ok_or("a wheel's settings are not a table this can change")?;
            match stick {
                Some(stick) => meta.insert("stick", value(stick.as_str())),
                None => meta.remove("stick"),
            };
            match start {
                Some(start) => meta.insert("start", value(f64::from(*start))),
                None => meta.remove("start"),
            };
            Ok(format!("The {name} wheel's settings are kept"))
        }
        ControllerChange::WheelButton { name, button } => {
            let action = wheel_action(name);
            let binds = table(document, "controller")?;
            let opening: Vec<String> = binds
                .iter()
                .filter(|(_, bound)| bound.as_str() == Some(action.as_str()))
                .map(|(key, _)| key.to_owned())
                .collect();
            for key in opening {
                binds.remove(&key);
            }
            match button {
                Some(button) => {
                    binds.insert(button, value(action.as_str()));
                    Ok(format!("{button} opens the {name} wheel"))
                }
                None => Ok(format!("No button opens the {name} wheel")),
            }
        }
        ControllerChange::Tune { key, to } => {
            let tuning = table(document, "controller_tuning")?;
            match to {
                Tuned::Word(word) => tuning.insert(key, value(word.as_str())),
                Tuned::Number(number) => tuning.insert(key, value(*number)),
            };
            Ok(format!(
                "{key} is {}",
                match to {
                    Tuned::Word(word) => word.clone(),
                    Tuned::Number(number) => number.to_string(),
                }
            ))
        }
    }
}

/// The rumble pattern at `at` made `to`, taken out for none; one added at
/// none.
fn pattern(
    document: &mut DocumentMut,
    at: Option<usize>,
    to: Option<&Pattern>,
) -> Result<String, String> {
    let rumble = table(document, "controller_rumble")?;
    let patterns = rumble
        .entry("patterns")
        .or_insert_with(|| Item::ArrayOfTables(toml_edit::ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .ok_or("the rumble's patterns are not a list of tables this can change")?;
    let written = |pattern: &Pattern| {
        let mut table = Table::new();
        table.insert("name", value(pattern.name.as_str()));
        table.insert("strength", value(f64::from(pattern.strength)));
        table.insert("pulse_ms", value(i64::from(pattern.pulse_ms)));
        table.insert("pulses", value(i64::from(pattern.pulses)));
        table.insert("gap_ms", value(i64::from(pattern.gap_ms)));
        table
    };
    match (at, to) {
        (None, Some(pattern)) => {
            patterns.push(written(pattern));
            Ok(format!("The pattern {} is added", pattern.name))
        }
        (Some(at), None) if at < patterns.len() => {
            patterns.remove(at);
            Ok("The pattern is taken out".to_owned())
        }
        (Some(at), Some(pattern)) => {
            let slot = patterns
                .get_mut(at)
                .ok_or("that pattern is no longer in the file")?;
            *slot = written(pattern);
            Ok(format!("The pattern {} is changed", pattern.name))
        }
        _ => Err("that pattern is no longer in the file".to_owned()),
    }
}

/// The wheel `name` made `ring`, or taken out with its settings.
fn wheel(document: &mut DocumentMut, name: &str, ring: Option<&[Slice]>) -> Result<String, String> {
    if name == DEFAULT {
        // The default wheel is [[controller_wheel]]; a
        // [controller_wheels.default] is let go, so one ring is the default.
        if let Some(named) = document
            .get_mut("controller_wheels")
            .and_then(Item::as_table_mut)
        {
            named.remove(DEFAULT);
        }
        let Some(ring) = ring else {
            document.remove("controller_wheel");
            return Ok("The default wheel is taken out".to_owned());
        };
        document.insert("controller_wheel", Item::ArrayOfTables(ring_tables(ring)));
        return Ok("The default wheel is kept".to_owned());
    }
    let named = table(document, "controller_wheels")?;
    named.set_implicit(true);
    let Some(ring) = ring else {
        named.remove(name);
        if let Some(metas) = document
            .get_mut("controller_wheels_meta")
            .and_then(Item::as_table_mut)
        {
            metas.remove(name);
        }
        return Ok(format!("The {name} wheel is taken out"));
    };
    named.insert(name, Item::ArrayOfTables(ring_tables(ring)));
    Ok(format!("The {name} wheel is kept"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"# My controller.
[controller]
south = { macro_text = "look\r" }   # A
l2 = "controller_modifier"

[[controller_wheel]]
label = "look"
command = "look"
"#;

    fn change(old: &str, change: &ControllerChange) -> String {
        changed(old, change).expect("changed").0
    }

    /// A bind set and taken out, the file's comments and wheel kept.
    #[test]
    fn a_bind_is_changed_and_the_rest_kept() {
        let text = change(
            FILE,
            &ControllerChange::Bind {
                key: "l2+south".into(),
                to: Some(BindTo::Macro("stand".into())),
                was: None,
            },
        );
        assert!(text.contains("# My controller."));
        assert!(text.contains("# A"));
        assert!(text.contains("[[controller_wheel]]"));
        let (file, problems) = ControllerFile::read(&text);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(
            file.binds.get("l2+south"),
            Some(&super::super::Bound::Does(crate::keys::Macro::Send(
                "stand".into()
            )))
        );
        let text = change(
            &text,
            &ControllerChange::Bind {
                key: "south".into(),
                to: None,
                was: None,
            },
        );
        assert!(!ControllerFile::read(&text).0.binds.contains_key("south"));
        let refused = changed(
            &text,
            &ControllerChange::Bind {
                key: "north".into(),
                to: Some(BindTo::Action("nothing_at_all".into())),
                was: Some("l2".into()),
            },
        );
        assert!(refused.is_err(), "an action Hydra does not have");
    }

    /// The legend, rumble, a pattern and a tuning field, each written as the
    /// file reads them back.
    #[test]
    fn the_legend_rumble_and_tuning_are_written() {
        let mut text = FILE.to_owned();
        for made in [
            ControllerChange::Legend(vec!["south".into()]),
            ControllerChange::RumbleOn(false),
            ControllerChange::Moment {
                moment: "death".into(),
                pattern: "knock".into(),
            },
            ControllerChange::Pattern {
                at: None,
                to: Some(Pattern {
                    name: "knock".into(),
                    strength: 0.5,
                    pulse_ms: 100,
                    pulses: 3,
                    gap_ms: 50,
                }),
            },
            ControllerChange::Tune {
                key: "deadzone".into(),
                to: Tuned::Number(40),
            },
            ControllerChange::Tune {
                key: "fire_mode".into(),
                to: Tuned::Word("edge".into()),
            },
        ] {
            text = change(&text, &made);
        }
        let (file, problems) = ControllerFile::read(&text);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(file.overlay, Some(vec!["south".to_owned()]));
        let rumble = file.rumble.expect("rumble");
        assert!(!rumble.enabled);
        assert_eq!(rumble.death, "knock");
        assert_eq!(rumble.pattern("knock").map(|buzz| buzz.pulses), Some(3));
        let tuning = file.tuning.expect("tuning");
        assert_eq!(tuning.deadzone, 40);
        assert_eq!(tuning.fire_mode, super::super::wheel::FireMode::Edge);
        let text = change(
            &text,
            &ControllerChange::Pattern {
                at: Some(0),
                to: None,
            },
        );
        assert!(
            ControllerFile::read(&text)
                .0
                .rumble
                .expect("rumble")
                .patterns
                .is_empty()
        );
        let text = change(&text, &ControllerChange::Legend(Vec::new()));
        assert_eq!(ControllerFile::read(&text).0.overlay, Some(Vec::new()));
    }

    /// A character's own file with no tuning or rumble of its own: a change
    /// to one key takes the table from everyone's file first, so the rest
    /// of what the page showed stays as it was for that character.
    #[test]
    fn a_characters_change_keeps_the_table_it_was_shown() {
        let every = "[controller_tuning]\ndeadzone = 20\nfire_mode = \"edge\"\n\n\
                     [controller_rumble]\nenabled = true\ndeath = \"knock\"\n";
        let own = "[controller]\nsouth = { macro_text = \"look\\r\" }\n";
        let (text, _) = changed_over(
            own,
            Some(every),
            &ControllerChange::Tune {
                key: "deadzone".into(),
                to: Tuned::Number(40),
            },
        )
        .expect("changed");
        let (file, problems) = ControllerFile::read(&text);
        assert!(problems.is_empty(), "{problems:?}");
        let tuning = file.tuning.expect("tuning");
        assert_eq!(tuning.deadzone, 40);
        assert_eq!(
            tuning.fire_mode,
            super::super::wheel::FireMode::Edge,
            "everyone's, kept"
        );
        let (text, _) =
            changed_over(&text, Some(every), &ControllerChange::RumbleOn(false)).expect("changed");
        let rumble = ControllerFile::read(&text).0.rumble.expect("rumble");
        assert!(!rumble.enabled);
        assert_eq!(rumble.death, "knock", "everyone's, kept");
        // A table the character has already is its own, untouched beneath.
        let (text, _) = changed_over(
            &text,
            Some("[controller_tuning]\ndeadzone = 5\n"),
            &ControllerChange::Tune {
                key: "deadzone".into(),
                to: Tuned::Number(41),
            },
        )
        .expect("changed");
        assert_eq!(
            ControllerFile::read(&text)
                .0
                .tuning
                .expect("tuning")
                .deadzone,
            41
        );
    }

    /// A file that does not read is not changed.
    #[test]
    fn a_file_that_does_not_read_is_left() {
        assert!(changed("[controller", &ControllerChange::RumbleOn(true)).is_err());
    }

    /// A wheel written, a folder's slices within, read back as it was; its
    /// button and settings; and taken out.
    #[test]
    fn a_wheel_is_written_and_read_back() {
        let ring = vec![
            Slice {
                label: "hit".into(),
                command: "attack".into(),
                span: Some(90.0),
                fire_type: Some("edge".into()),
                ..Slice::default()
            },
            Slice {
                label: "stance".into(),
                color: Some("#2e8b57".into()),
                slices: vec![Slice {
                    label: "defensive".into(),
                    command: "stance defensive".into(),
                    inner: Some(70),
                    ..Slice::default()
                }],
                ..Slice::default()
            },
        ];
        let mut text = FILE.to_owned();
        for made in [
            ControllerChange::Wheel {
                name: "combat".into(),
                ring: Some(ring.clone()),
            },
            ControllerChange::Wheel {
                name: DEFAULT.into(),
                ring: Some(ring.clone()),
            },
            ControllerChange::WheelMeta {
                name: "combat".into(),
                stick: Some("right".into()),
                start: Some(45.0),
            },
            ControllerChange::WheelButton {
                name: "combat".into(),
                button: Some("l1".into()),
            },
            ControllerChange::WheelButton {
                name: "combat".into(),
                button: Some("r1".into()),
            },
        ] {
            text = change(&text, &made);
        }
        assert!(text.contains("# My controller."));
        let (file, problems) = ControllerFile::read(&text);
        assert!(problems.is_empty(), "{problems:?}\n{text}");
        assert_eq!(file.wheels.level("combat", &[]), Some(ring.as_slice()));
        assert_eq!(file.wheels.level(DEFAULT, &[]), Some(ring.as_slice()));
        assert_eq!(file.wheels.meta["combat"].start, Some(45.0));
        assert!(!file.binds.contains_key("l1"), "the old button let go");
        assert_eq!(
            file.binds.get("r1"),
            Some(&super::super::Bound::Wheel(Some("combat".into())))
        );
        let text = change(
            &text,
            &ControllerChange::Wheel {
                name: "combat".into(),
                ring: None,
            },
        );
        let (file, _) = ControllerFile::read(&text);
        assert!(file.wheels.level("combat", &[]).is_none());
        assert!(!file.wheels.meta.contains_key("combat"));
    }

    /// A folder's own turn is written with it, and read back as it was.
    #[test]
    fn a_folders_turn_is_written_and_read_back() {
        let folder = Slice {
            label: "spells".to_owned(),
            start: Some(30.0),
            slices: vec![Slice {
                label: "look".to_owned(),
                command: "look".to_owned(),
                ..Slice::default()
            }],
            ..Slice::default()
        };
        let written = format!("folder = {}", slice_table(&folder));
        let read: std::collections::BTreeMap<String, Slice> =
            toml::from_str(&written).expect("reads");
        assert_eq!(read["folder"], folder, "{written}");
    }
}
