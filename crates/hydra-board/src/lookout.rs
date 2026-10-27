//! The lookout's page among Hydra's own in the settings menu: its choices,
//! kept in `lookout.toml` in the data folder for every character
//! (`hydra_lookout::settings`), taken by every session at once.
//!
//! The ignore list is the Editors window's Lookout page; the lines a player
//! forgets or always shows are its stream's right-click menu and
//! `.lookout`.

use std::path::Path;

use hydra_lookout::Settings;
use hydra_ui::settings::{Page, Row, RowKind, Value};

/// The page's id.
pub const PAGE: &str = "hydra_lookout";

/// What a row's key begins with, so Hydra's own pages tell it apart.
pub const KEY: &str = "lookout.";

/// The page, as `dir`'s file has the lookout's choices, with how much it
/// has learned of `games` (each `(game, learned, learning, bytes)`).
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "the page's rows, one after another, each with its words"
)]
pub fn page(dir: &Path, games: &[(String, hydra_lookout::Counts)]) -> Page {
    let (settings, problem) = match Settings::read(dir) {
        Ok(settings) => (settings, None),
        Err(why) => (
            Settings::default(),
            Some(format!("Nothing here is changed while {why}")),
        ),
    };
    let defaults = Settings::default();
    let whole = |key: &str, label: &str, help: &str, value: u32, default: u32, (min, max)| Row {
        key: format!("{KEY}{key}"),
        label: label.to_owned(),
        help: help.to_owned(),
        kind: RowKind::Whole { min, max },
        value: Value::Text(value.to_string()),
        here: value != default,
        from: None,
        needs: None,
    };
    let toggle = |key: &str, label: &str, help: &str, on: bool, default: bool| Row {
        key: format!("{KEY}{key}"),
        label: label.to_owned(),
        help: help.to_owned(),
        kind: RowKind::Toggle,
        value: Value::On(on),
        here: on != default,
        from: None,
        needs: None,
    };
    let mut rows = vec![
        toggle(
            "paused",
            "Paused",
            "On, nothing is read, learned or shown, for every character.",
            settings.paused,
            defaults.paused,
        ),
        toggle(
            "mark",
            "Mark in the story",
            "Each new line marked where it came in the story as well, in the lookout's colour: \
             best left off while the lookout is still learning most lines. A line whose stat is \
             absurd is marked always.",
            settings.mark,
            defaults.mark,
        ),
        Row {
            key: format!("{KEY}off"),
            label: "Characters not read".to_owned(),
            help: "Their lines are not read, learned or shown: names, apart by commas.".to_owned(),
            kind: RowKind::Words,
            value: Value::List(settings.off.clone()),
            here: !settings.off.is_empty(),
            from: None,
            needs: None,
        },
        Row::heading("Learning"),
        whole(
            "occasions",
            "Occasions to learn a line",
            "How many times a line, or a thing in one, comes before it is learned and no \
             longer shown.",
            u32::from(settings.occasions),
            u32::from(defaults.occasions),
            (1, 50),
        ),
        Row {
            key: format!("{KEY}window"),
            label: "Same moment, seconds".to_owned(),
            help: "Seconds in which one line heard by several of your characters counts as one \
                   occasion: a group must not learn a line the first time it comes."
                .to_owned(),
            kind: RowKind::Number {
                min: 0.0,
                max: 30.0,
            },
            value: Value::Text(settings.window.to_string()),
            here: (settings.window - defaults.window).abs() > f64::EPSILON,
            from: None,
            needs: None,
        },
        whole(
            "forget_days",
            "Forget one still learning after, days",
            "Days: a line not yet learned that has not come in this long is dropped, which keeps \
             the file small. 0, never.",
            settings.forget_days,
            defaults.forget_days,
            (0, 3650),
        ),
        whole(
            "quiet_secs",
            "Quiet after login, seconds",
            "Seconds after a character is in the game in which its lines are learned and not \
             shown: the login's burst of lines said once.",
            settings.quiet_secs,
            defaults.quiet_secs,
            (0, 3600),
        ),
        Row::heading("Combat"),
        whole(
            "stat_floor",
            "Stat floor",
            "A resolution stat -- AS, DS, CS, TD, UAF, UDF, AvD, CvA -- at or over this is shown \
             always, marked, however often its line has come: one no character reaches is a \
             script check's. A floor, not a most: a capped, buffed character can reach 1300 AS.",
            u32::try_from(settings.stat_floor).unwrap_or(u32::MAX),
            u32::try_from(defaults.stat_floor).unwrap_or(u32::MAX),
            (100, 1_000_000),
        ),
        Row::heading("Learned"),
    ];
    if games.is_empty() {
        rows.push(note(
            "Nothing yet: a character's lines are learned once it is in the game.",
        ));
    }
    for (game, counts) in games {
        rows.push(note(&format!(
            "{game}: {} learned, {} still learning, {} on disk.",
            counts.learned,
            counts.learning,
            size(counts.bytes)
        )));
    }
    Page {
        id: PAGE.to_owned(),
        title: "Lookout".to_owned(),
        file: hydra_lookout::FILE.to_owned(),
        takes: "at once".to_owned(),
        problem,
        rows,
    }
}

/// A line of words on the page, with nothing to change: a heading of its
/// own, the page having no plainer row.
fn note(said: &str) -> Row {
    Row::heading(said)
}

/// `bytes`, as a person reads a file's size.
fn size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} bytes"),
        1024..1_048_576 => format!("{} KB", bytes / 1024),
        _ => {
            #[expect(clippy::cast_precision_loss, reason = "a size said to a tenth")]
            let megabytes = bytes as f64 / 1_048_576.0;
            format!("{megabytes:.1} MB")
        }
    }
}

/// The row `key` (after [`KEY`]) changed to `to`, `None` its default:
/// written to `dir`'s file, and taken by every lookout open. What was done.
///
/// # Errors
///
/// The value is not one the row takes, or the file does not read or could
/// not be written.
pub fn change(dir: &Path, key: &str, to: Option<&str>) -> Result<String, String> {
    let mut settings = Settings::read(dir)?;
    let defaults = Settings::default();
    let typed = to.map(str::trim).filter(|typed| !typed.is_empty());
    let on = |typed: Option<&str>, default: bool| match typed {
        None => Ok(default),
        Some("on") => Ok(true),
        Some("off") => Ok(false),
        Some(other) => Err(format!("{key} is on or off, not {other}.")),
    };
    let number = |typed: Option<&str>| -> Result<Option<f64>, String> {
        typed
            .map(|typed| {
                typed
                    .parse::<f64>()
                    .ok()
                    .filter(|value| value.is_finite() && *value >= 0.0)
                    .ok_or_else(|| format!("{key} is a number, not {typed}."))
            })
            .transpose()
    };
    let said = match key {
        "paused" => {
            settings.paused = on(typed, defaults.paused)?;
            if settings.paused {
                "The lookout is paused.".to_owned()
            } else {
                "The lookout is watching.".to_owned()
            }
        }
        "mark" => {
            settings.mark = on(typed, defaults.mark)?;
            if settings.mark {
                "Each new line is marked in the story too.".to_owned()
            } else {
                "New lines are marked in the story only when their stat is absurd.".to_owned()
            }
        }
        "off" => {
            // The menu writes a list as the file would, `["Zoleta"]`; a
            // command, as typed.
            settings.off = typed
                .unwrap_or_default()
                .trim_start_matches('[')
                .trim_end_matches(']')
                .split(',')
                .map(|name| name.trim().trim_matches(['"', '\'']).trim())
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
                .collect();
            if settings.off.is_empty() {
                "Every character's lines are read.".to_owned()
            } else {
                format!("Not read: {}.", settings.off.join(", "))
            }
        }
        "occasions" => {
            let value = number(typed)?.map_or(f64::from(defaults.occasions), f64::round);
            settings.occasions = (1.0..=50.0)
                .contains(&value)
                .then_some(value)
                .and_then(|value| format!("{value}").parse().ok())
                .ok_or_else(|| format!("Occasions are from 1 to 50, not {value}."))?;
            format!("A line is learned after {} occasions.", settings.occasions)
        }
        "window" => {
            settings.window = number(typed)?.unwrap_or(defaults.window).min(30.0);
            format!("One moment is {} seconds.", settings.window)
        }
        "forget_days" | "quiet_secs" | "stat_floor" => {
            let whole = number(typed)?.map(f64::round);
            let value = |default: u32| -> Result<u32, String> {
                whole.map_or(Ok(default), |whole| {
                    format!("{whole}")
                        .parse::<u32>()
                        .map_err(|_| format!("{key} is a whole number, not {whole}."))
                })
            };
            match key {
                "forget_days" => {
                    settings.forget_days = value(defaults.forget_days)?;
                    format!(
                        "A line still learning is forgotten after {} days.",
                        settings.forget_days
                    )
                }
                "quiet_secs" => {
                    settings.quiet_secs = value(defaults.quiet_secs)?;
                    format!("Quiet for {} seconds after a login.", settings.quiet_secs)
                }
                _ => {
                    let default = u32::try_from(defaults.stat_floor).unwrap_or(u32::MAX);
                    settings.stat_floor = i64::from(value(default)?.max(100));
                    format!("A stat of {} or more is shown always.", settings.stat_floor)
                }
            }
        }
        other => return Err(format!("The lookout has no setting {other}.")),
    };
    settings.write(dir)?;
    hydra_lookout::reload(dir);
    Ok(said)
}

/// The trigger the lookout comes with, by its name in the triggers file.
pub const TRIGGER: &str = "Lookout";

/// The sound it plays, in the sounds folder.
pub const SOUND: &str = "lookout.wav";

/// The key of the page's row that switches the trigger on or off.
pub const TRIGGER_KEY: &str = "lookout.trigger";

/// The trigger the lookout comes with: a sound and a banner for each line
/// put in its stream, ten seconds apart at most. Switched off until the
/// player switches it on: while the lookout is still learning, most lines
/// are new.
#[must_use]
pub fn trigger() -> hydra_ui::highlight::Rule {
    hydra_ui::highlight::Rule {
        off: true,
        category: "Lookout".to_owned(),
        stream: Some(hydra_lookout::STREAM.to_owned()),
        sound: Some(SOUND.to_owned()),
        alert: Some(hydra_ui::highlight::Say::Line(true)),
        cooldown: Some(10.0),
        ..hydra_ui::highlight::Rule::default()
    }
}

/// `pages`, Hydra's own, with the Lookout page's row that switches its
/// trigger, as `highlights` have it: on, off, or gone from the triggers.
pub fn with_trigger_row(pages: &mut [Page], highlights: &crate::highlights::Highlights) {
    let Some(page) = pages.iter_mut().find(|page| page.id == PAGE) else {
        return;
    };
    let file = highlights.file();
    let rule = file.rules.get(TRIGGER);
    let on = rule.is_some_and(|rule| !rule.off);
    let row = Row {
        key: TRIGGER_KEY.to_owned(),
        label: "Sound and banner".to_owned(),
        help: format!(
            "The {TRIGGER} trigger: a sound and a banner for each new line, at most one every \
             ten seconds. Off unless switched on: while the lookout is still learning, most \
             lines are new. Its sound and words are changed in Editors > Triggers{}.",
            if rule.is_none() {
                "; it is not there now, and switching this on puts it back"
            } else {
                ""
            }
        ),
        kind: RowKind::Toggle,
        value: Value::On(on),
        here: on,
        from: None,
        needs: None,
    };
    // Under Paused, the first row.
    let at = page.rows.len().min(1);
    page.rows.insert(at, row);
}

/// Switch the lookout's trigger on or off in `highlights` and its file in
/// `dir`; switched on when it is gone, it is put back. What was done.
///
/// # Errors
///
/// The triggers could not be changed.
pub fn set_trigger(
    dir: &Path,
    highlights: &crate::highlights::Highlights,
    on: bool,
) -> Result<String, String> {
    highlights.change(dir, move |file| {
        let rule = file.rules.entry(TRIGGER.to_owned()).or_insert_with(trigger);
        rule.off = !on;
        Ok(if on {
            "The lookout's sound and banner are on.".to_owned()
        } else {
            "The lookout's sound and banner are off.".to_owned()
        })
    })
}

/// Add the lookout's trigger to `highlights` and its file in `dir`, and its
/// sound to the sounds folder, once: one the player has since removed or
/// changed is left as it is. What was done, when something was.
#[must_use]
pub fn add_trigger(dir: &Path, highlights: &crate::highlights::Highlights) -> Option<String> {
    let mut settings = Settings::read(dir).ok()?;
    if settings.trigger_added {
        return None;
    }
    let sound = dir.join("sounds").join(SOUND);
    if !sound.exists() {
        if let Some(folder) = sound.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        if let Err(why) = std::fs::write(&sound, chime()) {
            return Some(format!(
                "The lookout's sound was not written to {}: {why}",
                sound.display()
            ));
        }
    }
    let added = highlights.change(dir, |file| {
        file.rules.entry(TRIGGER.to_owned()).or_insert_with(trigger);
        Ok(String::new())
    });
    if let Err(why) = added {
        return Some(format!("The lookout's trigger was not added: {why}"));
    }
    settings.trigger_added = true;
    match settings.write(dir) {
        Ok(()) => Some(format!(
            "The trigger {TRIGGER} is added, switched off: Settings > Lookout switches it on."
        )),
        Err(why) => Some(format!("The lookout's choices were not written: {why}")),
    }
}

/// The lookout's sound: two short rising notes, as a WAV file's bytes.
#[must_use]
pub fn chime() -> Vec<u8> {
    const RATE: u32 = 22_050;
    let mut samples: Vec<i16> = Vec::new();
    // Each note's pitch and length in samples: a tenth of a second and a
    // bit, then a fifth.
    for (pitch, count) in [(880.0_f64, 2_646_u32), (1320.0, 4_410)] {
        for at in 0..count {
            let at = f64::from(at);
            let t = at / f64::from(RATE);
            // Up quickly, down slowly: a bell's shape, with no click.
            let rise = (at / 200.0).min(1.0);
            let fall = 1.0 - at / f64::from(count);
            let wave = (std::f64::consts::TAU * pitch * t).sin();
            #[expect(
                clippy::cast_possible_truncation,
                reason = "a sample held to a third of the loudest a WAV takes"
            )]
            samples.push((wave * rise * fall * f64::from(i16::MAX) / 3.0) as i16);
        }
    }
    let data = u32::try_from(samples.len() * 2).unwrap_or(0);
    let mut bytes = Vec::with_capacity(44 + samples.len() * 2);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes()); // PCM
    bytes.extend_from_slice(&1u16.to_le_bytes()); // one channel
    bytes.extend_from_slice(&RATE.to_le_bytes());
    bytes.extend_from_slice(&(RATE * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data.to_le_bytes());
    for sample in samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_trigger_is_added_once() {
        let dir = std::env::temp_dir().join(format!(
            "hydra-board-lookout-trigger-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let highlights = crate::highlights::Highlights::default();
        assert!(add_trigger(&dir, &highlights).is_some());
        assert_eq!(highlights.file().rules.get(TRIGGER), Some(&trigger()));
        assert!(dir.join("sounds").join(SOUND).is_file());
        assert!(hydra_ui::highlight::Matcher::check_rule(TRIGGER, &trigger()).is_ok());
        // Removed by the player: not added again.
        let _ = highlights.change(&dir, |file| {
            file.rules.remove(TRIGGER);
            Ok(String::new())
        });
        assert!(add_trigger(&dir, &highlights).is_none());
        assert!(!highlights.file().rules.contains_key(TRIGGER));
        // Switched on from the page: put back, on.
        assert!(set_trigger(&dir, &highlights, true).is_ok());
        assert_eq!(
            highlights.file().rules.get(TRIGGER).map(|rule| rule.off),
            Some(false)
        );
        let mut pages = vec![page(&dir, &[])];
        with_trigger_row(&mut pages, &highlights);
        let row = pages[0]
            .rows
            .iter()
            .find(|row| row.key == TRIGGER_KEY)
            .unwrap();
        assert_eq!(row.value, Value::On(true));
        assert!(set_trigger(&dir, &highlights, false).is_ok());
        assert_eq!(
            highlights.file().rules.get(TRIGGER).map(|rule| rule.off),
            Some(true)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_chime_is_a_wav() {
        let chime = chime();
        assert_eq!(&chime[..4], b"RIFF");
        assert_eq!(&chime[8..16], b"WAVEfmt ");
        assert_eq!(chime.len(), 44 + (2646 + 4410) * 2);
    }

    #[test]
    fn a_change_is_written_and_read_by_the_page() {
        let dir = std::env::temp_dir().join(format!("hydra-board-lookout-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(change(&dir, "mark", Some("on")).is_ok());
        assert!(change(&dir, "occasions", Some("7")).is_ok());
        assert!(change(&dir, "off", Some(r#"["Zoleta", "Sugiin"]"#)).is_ok());
        assert!(change(&dir, "occasions", Some("0")).is_err());
        assert!(change(&dir, "nothing", Some("1")).is_err());
        let settings = Settings::read(&dir).unwrap();
        assert!(settings.mark);
        assert_eq!(settings.occasions, 7);
        assert_eq!(settings.off, ["Zoleta", "Sugiin"]);
        let page = page(&dir, &[]);
        let mark = page
            .rows
            .iter()
            .find(|row| row.key == "lookout.mark")
            .unwrap();
        assert_eq!(mark.value, Value::On(true));
        assert!(mark.here);
        // Back to its default.
        assert!(change(&dir, "occasions", None).is_ok());
        assert_eq!(Settings::read(&dir).unwrap().occasions, 5);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
