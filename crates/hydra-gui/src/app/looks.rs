//! A character's own theme and accent, read from its settings file: the
//! `theme` section the binary's *Theme* page and `.theme` write
//! ([`Chosen`]), which its play window wears in place of Hydra's; and
//! whether its creatures' tags are shown (`.targetid`, [`Shown`]), read
//! with it.
//!
//! Blueprint: Cena's `cena-gui/src/app/looks.rs`. The file is the binary's
//! to write; this reads it, once a second at most and only when its
//! modified time has moved, and keeps the outfit worked out from it until
//! the file, Hydra's theme or the themes change.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use hydra_model::targetid::{Shown, Style};
use hydra_session::settings_store;
use hydra_ui::theme::{Chosen, Outfit, Themes};

/// How often a character's file is looked at.
const EVERY: Duration = Duration::from_secs(1);

/// One character's look, as its file last said.
#[derive(Debug, Default)]
struct Looked {
    /// When the file was last looked at; `None`, never, or not since Hydra's
    /// theme changed.
    checked: Option<Instant>,
    /// The file's modified time when last read; `None`, no file.
    modified: Option<SystemTime>,
    /// The outfit its window wears; `None` when it chose nothing, or what
    /// it chose cannot be worn, so the window wears Hydra's.
    outfit: Option<Outfit>,
    /// How its creatures' tags look, while shown.
    tags: Option<Style>,
}

/// The characters' looks, by settings file.
#[derive(Debug, Default)]
pub(super) struct Looks {
    looked: HashMap<PathBuf, Looked>,
}

impl Looks {
    /// Forget every outfit worked out, so each is worked out again over the
    /// theme Hydra wears now.
    pub(super) fn wear_again(&mut self) {
        self.looked.clear();
    }

    /// The outfit the character `name` on `instance` wears, its file in
    /// `dir`, read again when it has changed; `None`, Hydra's own, `hydras`.
    pub(super) fn outfit(
        &mut self,
        dir: &Path,
        (instance, name): (&str, &str),
        themes: &Themes,
        hydras: &str,
    ) -> Option<Outfit> {
        let file = settings_store::settings_path(dir, instance, name)?;
        let now = Instant::now();
        let looked = self.looked.entry(file.clone()).or_default();
        if looked
            .checked
            .is_none_or(|checked| now.duration_since(checked) >= EVERY)
        {
            let first = looked.checked.is_none();
            looked.checked = Some(now);
            let modified = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
            if first || modified != looked.modified {
                looked.modified = modified;
                let read = settings_store::load(dir, instance, name).ok();
                let chosen: Chosen = read
                    .as_ref()
                    .and_then(|file| file.section(Chosen::SECTION).ok())
                    .unwrap_or_default();
                looked.tags = read
                    .as_ref()
                    .and_then(|file| file.section::<Shown>(Shown::SECTION).ok())
                    .and_then(|shown| shown.style());
                looked.outfit = (chosen != Chosen::default())
                    .then(|| themes.outfit_for(hydras, &chosen).ok())
                    .flatten();
            }
        }
        looked.outfit.clone()
    }

    /// How the character `name` on `instance` shows its creatures' tags, as
    /// its file said when [`Looks::outfit`] last read it; `None`, not shown.
    pub(super) fn tags(&self, dir: &Path, (instance, name): (&str, &str)) -> Option<Style> {
        let file = settings_store::settings_path(dir, instance, name)?;
        self.looked.get(&file).and_then(|looked| looked.tags)
    }

    /// Every outfit a character wears now.
    pub(super) fn outfits(&self) -> impl Iterator<Item = &Outfit> {
        self.looked
            .values()
            .filter_map(|looked| looked.outfit.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use hydra_ui::theme::{Theme, Token};

    use super::*;

    #[test]
    fn a_characters_own_theme_and_accent_are_read_and_worn() {
        let dir = std::env::temp_dir().join(format!("hydra-looks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("made");
        let themes = Themes::built_in();
        let who = ("Prime", "Ashryn");
        let mut looks = Looks::default();
        assert_eq!(
            looks.outfit(&dir, who, &themes, Theme::DEFAULT),
            None,
            "no file: Hydra's"
        );
        let mut settings = settings_store::SettingsFile::new(who.0, who.1);
        let chosen = Chosen {
            theme: Some(Theme::LIGHT.to_owned()),
            accent: Some("#c9733a".to_owned()),
        };
        settings.set_section(Chosen::SECTION, &chosen).expect("set");
        settings_store::save(&dir, &settings).expect("saved");
        looks.wear_again();
        let palette = looks
            .outfit(&dir, who, &themes, Theme::DEFAULT)
            .expect("its own")
            .palette;
        assert_eq!(palette.get(Token::Accent), [0xc9, 0x73, 0x3a]);
        assert_eq!(
            palette.get(Token::Canvas),
            themes
                .outfit(Theme::LIGHT)
                .expect("light")
                .palette
                .get(Token::Canvas)
        );
        assert_eq!(looks.outfits().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Creature tags off until the file says on; read with the look.
    #[test]
    fn creature_tags_are_read_from_the_file() {
        let dir = std::env::temp_dir().join(format!("hydra-looks-tags-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("made");
        let (themes, who) = (Themes::built_in(), ("Prime", "Ashryn"));
        let mut looks = Looks::default();
        let _ = looks.outfit(&dir, who, &themes, Theme::DEFAULT);
        assert_eq!(looks.tags(&dir, who), None, "off until asked");
        let mut settings = settings_store::SettingsFile::new(who.0, who.1);
        settings
            .set_section(
                Shown::SECTION,
                &Shown {
                    enabled: Some(true),
                },
            )
            .expect("set");
        settings_store::save(&dir, &settings).expect("saved");
        looks.wear_again();
        let _ = looks.outfit(&dir, who, &themes, Theme::DEFAULT);
        assert_eq!(looks.tags(&dir, who), Some(Style::default()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
