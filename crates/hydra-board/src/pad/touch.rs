//! The web page's touch wheel: a character's wheel as its controller files
//! hold it -- every character's, its own over it -- for a phone to hold
//! open with its thumb.
//!
//! The page is given the wheel's shape alone: labels, colours, widths,
//! folders, where Back sits, and the feel it aims with. A slice fired is
//! named by its place, and its command is read here, from the files, so
//! nothing the page says is sent as a command of its own. A slice that
//! needs interact mode's focus, which a phone has not, is refused.

use std::path::Path;

use super::interact::placed;
use super::wheel::{DEFAULT, Slice};
use super::{Binds, ControllerFile, FILE, character_path};

/// The wheel a phone opens: this one when a controller file has it, else
/// the default.
pub const TOUCH: &str = "touch";

/// A wheel as the page draws and aims it.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct TouchWheel {
    /// The wheel's name, which a slice fired is named under.
    pub name: String,
    /// Where its first slice sits, in degrees from straight up, clockwise.
    pub start: f32,
    /// Where Back sits inside a folder: `down`, `up-left`, `none`.
    pub back: String,
    /// How far from the middle, of the wheel's radius, a slice can be
    /// aimed.
    pub deadzone: f32,
    /// How long a leaf is held to be committed, in milliseconds.
    pub aim_ms: u32,
    /// How long a folder or Back is held to go into it or out.
    pub nav_ms: u32,
    /// Its slices.
    pub slices: Vec<TouchSlice>,
}

/// One slice, without its command.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct TouchSlice {
    /// What it says.
    pub label: String,
    /// Its tint, `#rrggbb`.
    pub color: Option<String>,
    /// Its width in degrees; none, a share of what is left.
    pub span: Option<f32>,
    /// How far, in percent, it is pushed before it can be aimed.
    pub inner: Option<u8>,
    /// Aimed, it goes up out of the folder.
    pub back: bool,
    /// It only holds its place.
    pub none: bool,
    /// Its own slices: a folder.
    pub slices: Vec<TouchSlice>,
    /// A folder's own turn, in degrees; none, 0.
    pub start: Option<f32>,
}

impl TouchSlice {
    fn of(slice: &Slice) -> Self {
        Self {
            label: slice.label.clone(),
            color: slice.color.clone(),
            span: slice.span,
            inner: slice.inner,
            back: slice.back,
            none: slice.is_none_type(),
            slices: slice.slices.iter().map(Self::of).collect(),
            start: slice.start,
        }
    }
}

/// The binds for the character `name` on the game whose instance is
/// `instance`, from `data`: every character's file, or Hydra's own when
/// there is none, and the character's own over it.
fn binds(data: &Path, instance: Option<&str>, name: &str) -> Binds {
    let every = ControllerFile::load(&data.join(FILE))
        .map_or_else(|| ControllerFile::hydras().0, |(file, _)| file);
    let own_path = character_path(&data.join("layouts"), instance, name);
    let own = std::fs::read_to_string(own_path)
        .ok()
        .map(|text| ControllerFile::read(&text).0);
    Binds::of(&every, own.as_ref())
}

/// The touch wheel of `name` on `instance`, from `data`: `touch` when
/// there is one, else the default; none when neither has a slice.
#[must_use]
pub fn touch_wheel(data: &Path, instance: Option<&str>, name: &str) -> Option<TouchWheel> {
    let binds = binds(data, instance, name);
    let wheel = [TOUCH, DEFAULT].into_iter().find(|wheel| {
        binds
            .wheels
            .rings
            .get(*wheel)
            .is_some_and(|ring| !ring.is_empty())
    })?;
    let tuning = &binds.tuning;
    Some(TouchWheel {
        name: wheel.to_owned(),
        start: binds
            .wheels
            .meta
            .get(wheel)
            .and_then(|meta| meta.start)
            .unwrap_or(0.0),
        back: tuning.back_slice.clone(),
        deadzone: f32::from(tuning.deadzone) / 100.0,
        aim_ms: tuning.aim_dwell_ms,
        nav_ms: tuning.nav_dwell_ms,
        slices: binds.wheels.rings[wheel]
            .iter()
            .map(TouchSlice::of)
            .collect(),
    })
}

/// The command of the slice at `path` -- each folder's place, then the
/// slice's -- of wheel `wheel`, as `name`'s files have it.
///
/// # Errors
///
/// Why it is not sent: no such slice, or one that is a folder, Back, only
/// holds its place, or needs interact mode's focus.
pub fn touch_command(
    data: &Path,
    (instance, name): (Option<&str>, &str),
    wheel: &str,
    path: &[usize],
) -> Result<String, String> {
    let binds = binds(data, instance, name);
    let (last, folders) = path.split_last().ok_or("No slice was named.")?;
    let slice = binds
        .wheels
        .level(wheel, folders)
        .and_then(|level| level.get(*last))
        .ok_or("That slice is no longer on the wheel.")?;
    if slice.is_folder() || slice.back || slice.is_none_type() || slice.command.is_empty() {
        return Err(format!("{} sends nothing.", slice.label));
    }
    placed(&slice.command, None).ok_or_else(|| {
        format!(
            "{} needs a thing in interact mode's focus, which a phone has not.",
            slice.label
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE_TEXT: &str = r#"
[[controller_wheel]]
label = "Default"
command = "look"

[[controller_wheels.touch]]
label = "Hide"
command = "hide"

[[controller_wheels.touch]]
label = "Spells"
[[controller_wheels.touch.slices]]
label = "Heal"
command = "prep 1101\rcast"

[[controller_wheels.touch]]
label = "Aimed"
command = "attack #<target_id>"
"#;

    fn data() -> std::path::PathBuf {
        let data = std::env::temp_dir().join(format!("hydra-touch-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&data);
        std::fs::write(data.join(FILE), FILE_TEXT).expect("written");
        data
    }

    /// The touch wheel before the default; its shape without its commands;
    /// a slice's command read from the file by its place; one needing a
    /// focus, a folder and one not there refused.
    #[test]
    fn the_touch_wheel_and_its_commands() {
        let data = data();
        let wheel = touch_wheel(&data, Some("Prime"), "Tester").expect("a wheel");
        assert_eq!(wheel.name, TOUCH);
        assert_eq!(
            wheel
                .slices
                .iter()
                .map(|s| s.label.as_str())
                .collect::<Vec<_>>(),
            ["Hide", "Spells", "Aimed"]
        );
        assert_eq!(wheel.slices[1].slices[0].label, "Heal");
        let command = |path: &[usize]| touch_command(&data, (Some("Prime"), "Tester"), TOUCH, path);
        assert_eq!(command(&[0]), Ok("hide".to_owned()));
        assert_eq!(command(&[1, 0]), Ok("prep 1101\rcast".to_owned()));
        assert!(command(&[1]).is_err(), "a folder");
        assert!(command(&[2]).is_err(), "needs a focus");
        assert!(command(&[9]).is_err(), "not there");
        let _ = std::fs::remove_dir_all(&data);
    }
}
