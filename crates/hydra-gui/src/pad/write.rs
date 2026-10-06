//! The controller file's writer: one change at a time, the file's own text
//! kept -- comments, order, the tables the change does not touch -- and
//! the result read back before it is saved, so a change that would leave
//! the file unreadable is refused and the file left as it was.
//!
//! Every character's file, when there is none yet, starts from Hydra's own
//! binds, so a change to one bind keeps the rest; a character's starts
//! empty, and holds only what is that character's.

use std::path::Path;

use toml_edit::{Array, DocumentMut, InlineTable, Item, Table, Value, value};

use super::ControllerFile;
use super::rumble::Pattern;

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
}

/// A tuning field's value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Tuned {
    Word(String),
    Number(i64),
}

/// Make `change` to the controller file at `path`, starting from `seed`
/// when there is no file, and save it. What was done, in words.
///
/// # Errors
///
/// Why nothing was changed: the file does not read, or would not after,
/// or could not be saved.
pub(crate) fn apply(path: &Path, seed: &str, change: &ControllerChange) -> Result<String, String> {
    let name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let old = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => seed.to_owned(),
        Err(why) => return Err(format!("Nothing was changed: {name}: {why}")),
    };
    let (text, done) = changed(&old, change)?;
    save(path, &text).map_err(|why| format!("{done}, but {name} was not saved: {why}"))?;
    Ok(format!("{done}, in {name}."))
}

/// `old` with `change` made, and what was done.
///
/// # Errors
///
/// Why it cannot be made.
pub(crate) fn changed(old: &str, change: &ControllerChange) -> Result<(String, String), String> {
    let mut document: DocumentMut = old
        .parse()
        .map_err(|why| format!("Nothing was changed while the file does not read: {why}"))?;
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

fn save(path: &Path, text: &str) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    crate::store::save_bytes(dir, path, text.as_bytes())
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

    /// A file that does not read is not changed.
    #[test]
    fn a_file_that_does_not_read_is_left() {
        assert!(changed("[controller", &ControllerChange::RumbleOn(true)).is_err());
    }
}
