//! Presets: custom windows already put together -- Hydra's own, such as a
//! row of vitals, and any a player saved. Not special code: a preset is a
//! custom window kept aside.
//!
//! One library every character adds from, in `_presets.json` beside the
//! layouts; each layout stays its character's own. **Adding a preset places
//! the character's own copy**:
//! its widgets get new ids, and nothing done to the copy reaches the preset,
//! nor anything saved over the preset reaches a copy already placed.

use std::path::{Path, PathBuf};

use egui::{Rect, Vec2};
use serde::{Deserialize, Serialize};

use super::{CHROME, Custom, CustomGeometry, Holds, Layout, Placed};
use crate::widget::{Category, Indicator, Widget};

/// The version of the library file this build writes and reads.
const VERSION: u32 = 1;

/// The library's file, in the layouts folder: a name no layout can have,
/// since a layout's keeps only a character's letters and digits. It was
/// `presets.json`, which a character named Presets would have written its
/// layout over.
const FILE: &str = "_presets.json";

/// A custom window kept aside to be placed again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Preset {
    /// What the list calls it.
    pub(crate) name: String,
    /// The window, as it was put together.
    custom: Custom,
}

impl Preset {
    /// Custom window `custom` kept as a preset named `name`.
    pub(crate) fn of(name: &str, custom: &Custom) -> Self {
        Self {
            name: name.trim().to_owned(),
            custom: custom.clone(),
        }
    }

    /// The presets Hydra ships: what the hands hold with the clocks, the
    /// indicators, the streams and the effects, each stacked as tabs.
    pub(crate) fn hydras() -> Vec<Preset> {
        vec![
            shipped(
                "Loadout",
                &[
                    vec![Widget::RightHand],
                    vec![Widget::LeftHand],
                    vec![Widget::Prepared],
                    vec![Widget::Reserve],
                    vec![Widget::Roundtime, Widget::CastTime],
                ],
                Vec2::new(300.0, 146.0),
            ),
            shipped(
                "Indicators",
                &Indicator::ALL
                    .chunks(3)
                    .map(|row| {
                        row.iter()
                            .map(|indicator| Widget::Indicator(*indicator))
                            .collect()
                    })
                    .collect::<Vec<_>>(),
                Vec2::new(300.0, 140.0),
            ),
            Preset {
                name: "Streams".to_owned(),
                custom: Custom::stack(
                    "Streams",
                    ["thoughts", "speech", "logons", "death", "announcements"]
                        .map(|id| Placed {
                            id: 0,
                            widget: Widget::Stream(id.to_owned()),
                        })
                        .to_vec(),
                    0,
                    Vec2::new(320.0, 200.0),
                ),
            },
            Preset {
                name: "Effects".to_owned(),
                custom: Custom::stack(
                    "Effects",
                    Category::ALL
                        .map(|category| Placed {
                            id: 0,
                            widget: Widget::Effects(category),
                        })
                        .to_vec(),
                    0,
                    Vec2::new(300.0, 160.0),
                ),
            },
        ]
    }
}

/// One of Hydra's presets, its widgets in `rows`, its inside `inside`
/// across. The ids are placeholders: placing a preset gives new ones.
fn shipped(name: &str, rows: &[Vec<Widget>], inside: Vec2) -> Preset {
    let rows = rows
        .iter()
        .map(|row| {
            row.iter()
                .map(|widget| Placed {
                    id: 0,
                    widget: widget.clone(),
                })
                .collect()
        })
        .collect();
    Preset {
        name: name.to_owned(),
        custom: Custom::rows(name, rows, inside.into()),
    }
}

impl Layout {
    /// A copy of `preset` in a custom window of its own, its widgets given
    /// ids of their own, placed where a widget added from the list goes; each
    /// following `whose`, when another character, but a story. Its id.
    pub(crate) fn add_preset(&mut self, preset: &Preset, whose: Option<&str>) -> u32 {
        let mut custom = preset.custom.clone();
        for tab in custom
            .cells
            .iter_mut()
            .flat_map(|cell| cell.tabs.iter_mut())
        {
            tab.id = self.next;
            self.next += 1;
            if let Some(whose) = whose.filter(|_| !tab.widget.is_story()) {
                self.follows.insert(tab.id, whose.to_owned());
            }
        }
        let size = custom.inside() + CHROME;
        let corner = self.next_corner();
        self.add(Rect::from_min_size(corner, size), Holds::Custom(custom))
    }
}

/// The presets a player saved, shared by every character.
#[derive(Debug, Default)]
pub(crate) struct Library {
    /// Where the file is kept; `None`, and nothing is.
    dir: Option<PathBuf>,
    /// The presets, in the order they were first saved.
    presets: Vec<Preset>,
    /// Why the file could not be written, until it can.
    pub(crate) unsaved: Option<String>,
}

/// The library file's shape.
#[derive(Serialize, Deserialize)]
struct File {
    version: u32,
    presets: Vec<Preset>,
}

impl Library {
    /// The library kept in `dir`, the layouts folder: empty when there is
    /// none yet, or it cannot be read. One that cannot be read is said, and
    /// kept beside as `.unread` when the next preset is saved, never written
    /// over.
    pub(crate) fn load(dir: Option<PathBuf>) -> Self {
        let text = dir
            .as_deref()
            .and_then(|dir| std::fs::read_to_string(dir.join(FILE)).ok());
        let presets = text.as_deref().and_then(read);
        let unsaved = (text.is_some() && presets.is_none()).then(|| {
            format!("{FILE} could not be read; it is kept beside as .unread when a preset is saved")
        });
        Self {
            dir,
            presets: presets.unwrap_or_default(),
            unsaved,
        }
    }

    /// The presets saved.
    pub(crate) fn presets(&self) -> &[Preset] {
        &self.presets
    }

    /// Keep `preset`, over one of the same name.
    pub(crate) fn keep(&mut self, preset: Preset) {
        match self
            .presets
            .iter_mut()
            .find(|kept| kept.name.eq_ignore_ascii_case(&preset.name))
        {
            Some(kept) => *kept = preset,
            None => self.presets.push(preset),
        }
        self.save();
    }

    /// Forget the preset named `name`.
    pub(crate) fn forget(&mut self, name: &str) {
        self.presets.retain(|kept| kept.name != name);
        self.save();
    }

    fn save(&mut self) {
        let Some(dir) = &self.dir else {
            return;
        };
        self.unsaved = write(dir, &self.presets).err().map(|why| why.to_string());
    }

    /// Why the library is not saved, when it is not: it would not be read
    /// or written, or the last batch of saves failed to write it.
    pub(crate) fn not_saved(&self) -> Option<String> {
        self.unsaved.clone().or_else(|| {
            let dir = self.dir.as_ref()?;
            crate::store::failed(&dir.join(FILE))
        })
    }
}

/// The presets a library file holds, when it reads as this build's.
fn read(text: &str) -> Option<Vec<Preset>> {
    serde_json::from_str::<File>(text)
        .ok()
        .filter(|file| file.version == VERSION)
        .map(|file| file.presets)
}

fn write(dir: &Path, presets: &[Preset]) -> std::io::Result<()> {
    let file = File {
        version: VERSION,
        presets: presets.to_vec(),
    };
    let path = dir.join(FILE);
    let text = serde_json::to_string_pretty(&file).map_err(std::io::Error::other)?;
    crate::store::whole_keeping_unread(dir, &path, text.into_bytes(), reads);
    Ok(())
}

/// Whether `text` reads as a preset library this build keeps.
fn reads(text: &str) -> bool {
    read(text).is_some()
}

#[cfg(test)]
mod tests;
