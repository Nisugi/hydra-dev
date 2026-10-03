//! A theme's type: the UI's font, the story's and the fixed-width one, and
//! their sizes; the story's line spacing; the fonts tried in turn for a
//! character a font lacks; and a font or size of its own for a kind of
//! widget.
//!
//! Blueprint: Cena's `cena-ui/src/theme/typeface.rs` (the UI's and the
//! story's fonts and sizes), widened by the author (2026-10-02) with a
//! fixed-width font, line spacing, fallbacks and a font per kind of widget.
//!
//! A font is named by a file in the data folder's `fonts` (its stem:
//! `Iosevka-Regular.ttf` is `Iosevka-Regular`) or by an installed font's
//! family (`Consolas`); a name neither knows is egui's own. **Every default
//! is egui's**, 13 points and its own fonts, so a theme that says nothing of
//! its type changes nothing.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The least and most a size may be, in points.
const SIZES: (f32, f32) = (6.0, 48.0);

/// A font and a size of a kind of widget's own; what it leaves out is the
/// theme's.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Face {
    /// The font, by its file's stem or its family.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// The size, in points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f32>,
}

impl Face {
    /// Whether it sets nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.font.is_none() && self.size.is_none()
    }

    /// `self` with what `over` sets laid over it.
    #[must_use]
    pub fn under(&self, over: &Face) -> Face {
        Face {
            font: over.font.clone().or_else(|| self.font.clone()),
            size: over.size.or(self.size),
        }
    }

    /// Kept within bounds, an empty font name none.
    #[must_use]
    pub fn bounded(&self) -> Face {
        Face {
            font: named(self.font.as_ref()),
            size: self.size.map(|size| size.clamp(SIZES.0, SIZES.1)),
        }
    }
}

/// A theme's type, whole.
#[derive(Clone, Debug, PartialEq)]
pub struct Type {
    /// The UI's font; `None`, egui's.
    pub ui_font: Option<String>,
    /// The UI's text size, in points.
    pub ui_size: f32,
    /// The story's font, its streams' and the room's; `None`, the UI's.
    pub story_font: Option<String>,
    /// The story's text size, in points.
    pub story_size: f32,
    /// The fixed-width font, for tables and the log window; `None`,
    /// egui's.
    pub mono_font: Option<String>,
    /// The fixed-width text's size, in points.
    pub mono_size: f32,
    /// Points added between two lines of the story and its streams.
    pub line_spacing: f32,
    /// Fonts tried in turn for a character the font drawing it lacks.
    pub fallbacks: Vec<String>,
    /// A font or size of a kind of widget's own, by the kind's key:
    /// `story`, `room`, a stream's id (`thoughts`).
    pub widgets: BTreeMap<String, Face>,
}

impl Default for Type {
    /// egui's own fonts at its own sizes.
    fn default() -> Self {
        Self {
            ui_font: None,
            ui_size: 13.0,
            story_font: None,
            story_size: 13.0,
            mono_font: None,
            mono_size: 13.0,
            line_spacing: 0.0,
            fallbacks: Vec::new(),
            widgets: BTreeMap::new(),
        }
    }
}

impl Type {
    /// Every font it names: what has to be loaded to draw it.
    #[must_use]
    pub fn fonts(&self) -> Vec<String> {
        let mut fonts: Vec<String> = [&self.ui_font, &self.story_font, &self.mono_font]
            .into_iter()
            .flatten()
            .cloned()
            .chain(self.fallbacks.iter().cloned())
            .chain(self.widgets.values().filter_map(|face| face.font.clone()))
            .collect();
        fonts.sort();
        fonts.dedup();
        fonts
    }
}

/// The type as a file writes it: a part left out is the base's.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TypeFile {
    /// The UI's font; empty, egui's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_font: Option<String>,
    /// The UI's text size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_size: Option<f32>,
    /// The story's font; empty, the UI's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub story_font: Option<String>,
    /// The story's text size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub story_size: Option<f32>,
    /// The fixed-width font; empty, egui's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mono_font: Option<String>,
    /// The fixed-width text's size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mono_size: Option<f32>,
    /// The story's line spacing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_spacing: Option<f32>,
    /// The fallbacks, in turn; in place of the base's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallbacks: Option<Vec<String>>,
    /// Each kind of widget's own, laid over the base's kind by kind.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub widgets: BTreeMap<String, Face>,
}

/// A font name as kept: trimmed, and none when empty.
fn named(name: Option<&String>) -> Option<String> {
    name.map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
}

impl TypeFile {
    /// Whether it sets nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// What `kind` says that `base` does not, as a file writes it; a font
    /// the base names and this does not is written empty, egui's own.
    #[must_use]
    pub fn differing(kind: &Type, base: &Type) -> Self {
        let font = |a: &Option<String>, b: &Option<String>| {
            (a != b).then(|| a.clone().unwrap_or_default())
        };
        let differs = |a: f32, b: f32| ((a - b).abs() > f32::EPSILON).then_some(a);
        Self {
            ui_font: font(&kind.ui_font, &base.ui_font),
            ui_size: differs(kind.ui_size, base.ui_size),
            story_font: font(&kind.story_font, &base.story_font),
            story_size: differs(kind.story_size, base.story_size),
            mono_font: font(&kind.mono_font, &base.mono_font),
            mono_size: differs(kind.mono_size, base.mono_size),
            line_spacing: differs(kind.line_spacing, base.line_spacing),
            fallbacks: (kind.fallbacks != base.fallbacks).then(|| kind.fallbacks.clone()),
            widgets: kind
                .widgets
                .iter()
                .filter(|(key, face)| base.widgets.get(*key) != Some(*face))
                .map(|(key, face)| (key.clone(), face.clone()))
                .collect(),
        }
    }

    /// `kind` with what this file sets laid over it, each within its
    /// bounds; an empty font name is egui's own.
    #[must_use]
    pub fn over(&self, kind: Type) -> Type {
        let font = |set: &Option<String>, base: Option<String>| match set {
            Some(_) => named(set.as_ref()),
            None => base,
        };
        let size = |set: Option<f32>, base: f32| set.unwrap_or(base).clamp(SIZES.0, SIZES.1);
        let mut widgets = kind.widgets;
        for (key, face) in &self.widgets {
            let face = face.bounded();
            if face.is_empty() {
                widgets.remove(key);
            } else {
                widgets.insert(key.clone(), face);
            }
        }
        Type {
            ui_font: font(&self.ui_font, kind.ui_font),
            ui_size: size(self.ui_size, kind.ui_size),
            story_font: font(&self.story_font, kind.story_font),
            story_size: size(self.story_size, kind.story_size),
            mono_font: font(&self.mono_font, kind.mono_font),
            mono_size: size(self.mono_size, kind.mono_size),
            line_spacing: self
                .line_spacing
                .unwrap_or(kind.line_spacing)
                .clamp(0.0, 24.0),
            fallbacks: self.fallbacks.as_ref().map_or(kind.fallbacks, |fallbacks| {
                fallbacks
                    .iter()
                    .filter_map(|name| named(Some(name)))
                    .collect()
            }),
            widgets,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_sets_what_it_says_within_bounds_and_an_empty_font_is_eguis() {
        let file: TypeFile = toml::from_str(
            "ui_font = \"Iosevka\"\nstory_size = 100\nline_spacing = 3\nfallbacks = [\"Segoe UI Symbol\", \" \"]\n[widgets.thoughts]\nsize = 11\n[widgets.room]\nfont = \"Consolas\"\n",
        )
        .expect("reads");
        let kind = file.over(Type {
            story_font: Some("Hack".to_owned()),
            ..Type::default()
        });
        assert_eq!(kind.ui_font.as_deref(), Some("Iosevka"));
        assert_eq!(kind.story_font.as_deref(), Some("Hack"), "the base's");
        assert!((kind.story_size - 48.0).abs() < f32::EPSILON, "at most");
        assert!((kind.ui_size - 13.0).abs() < f32::EPSILON, "the base's");
        assert!((kind.line_spacing - 3.0).abs() < f32::EPSILON);
        assert_eq!(kind.fallbacks, ["Segoe UI Symbol"]);
        assert_eq!(kind.widgets["thoughts"].size, Some(11.0));
        assert_eq!(kind.widgets["room"].font.as_deref(), Some("Consolas"));
        assert_eq!(
            kind.fonts(),
            ["Consolas", "Hack", "Iosevka", "Segoe UI Symbol"]
        );
        let cleared: TypeFile = toml::from_str("story_font = \"\"\n").expect("reads");
        assert_eq!(cleared.over(kind).story_font, None);
        assert!(toml::from_str::<TypeFile>("weight = 700\n").is_err());
        assert!(toml::from_str::<TypeFile>("[widgets.room]\nweight = 7\n").is_err());
        assert!(TypeFile::default().is_empty());
    }

    #[test]
    fn only_what_differs_is_written_and_reads_back() {
        let base = Type::default();
        let mut kind = base.clone();
        kind.mono_font = Some("Consolas".to_owned());
        kind.widgets.insert(
            "thoughts".to_owned(),
            Face {
                font: None,
                size: Some(11.0),
            },
        );
        let file = TypeFile::differing(&kind, &base);
        assert_eq!(file.mono_font.as_deref(), Some("Consolas"));
        assert_eq!(file.ui_font, None);
        assert_eq!(file.widgets.len(), 1);
        let text = toml::to_string(&file).expect("written");
        let read: TypeFile = toml::from_str(&text).expect("read");
        assert_eq!(read.over(base), kind);
    }
}
