//! A character's own theme and accent, read from its settings file: the
//! `theme` section the binary's *Theme* page and `.theme` write
//! ([`Chosen`]), which its windows wear in place of Hydra's; and whether
//! its creatures' tags are shown (`.targetid`, [`Shown`]), how its
//! container looks are sorted (`.sorter`, [`Sorting`]), and how short a
//! typed line its history keeps, read with it.
//!
//! The file is the binary's to write; this reads it off the caller's
//! thread (`crate::disk`), once a second at most and only when its modified
//! time has moved, and keeps the outfit worked out from it until the file,
//! Hydra's theme or the themes change.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use hydra_model::targetid::{Shown, Style};
use hydra_session::settings_store;
use hydra_ui::history::Kept;
use hydra_ui::sorter::{Sorted, Sorting};
use hydra_ui::story::Scrollback;
use hydra_ui::story::fights::Fights;
use hydra_ui::theme::{Chosen, Outfit, Themes};

/// One character's look, as its file last said.
#[derive(Debug, Default)]
struct Looked {
    /// The file's read last taken, by its generation; `None`, none yet, or
    /// it is to be taken again.
    seen: Option<u64>,
    /// The theme and accent it chose.
    chosen: Chosen,
    /// Whether the outfit was worked out from the read last taken, over the
    /// theme Hydra wears now.
    worn: bool,
    /// The outfit its windows wear; `None` when it chose nothing, or what
    /// it chose cannot be worn, so they wear Hydra's.
    outfit: Option<Outfit>,
    /// How its creatures' tags look, while shown.
    tags: Option<Style>,
    /// How its container looks are sorted; `None`, not.
    sorting: Option<Sorted>,
    /// What its history keeps of the lines it types.
    history: Kept,
    /// How many lines its story and streams keep.
    scrollback: Scrollback,
    /// How its story shows fights, where it chose for itself.
    fights: Fights,
}

/// The characters' looks, by settings file.
#[derive(Debug, Default)]
pub struct Looks {
    looked: HashMap<PathBuf, Looked>,
}

impl Looks {
    /// Forget every outfit worked out, so each is worked out again over the
    /// theme Hydra wears now.
    pub fn wear_again(&mut self) {
        for (file, looked) in &mut self.looked {
            looked.seen = None;
            looked.worn = false;
            crate::disk::Disk::hydras().look_again(&key(file));
        }
    }

    /// The character `name` on `instance`'s look, its file in `dir`, read
    /// again when it has changed; `None` for a character with no file name.
    fn read(&mut self, dir: &Path, (instance, name): (&str, &str)) -> Option<&mut Looked> {
        let file = settings_store::settings_path(dir, instance, name)?;
        let (owned, instance, name) = (dir.to_owned(), instance.to_owned(), name.to_owned());
        // Shared, not copied: the whole file would otherwise be copied out
        // for every character every frame.
        let kept = crate::disk::Disk::hydras().kept(&key(&file), &file, None, move |_| {
            Some(std::sync::Arc::new(
                settings_store::load(&owned, &instance, &name).ok(),
            ))
        });
        let looked = self.looked.entry(file).or_default();
        if let Some((generation, read)) = kept
            && looked.seen != Some(generation)
        {
            let read: &Option<settings_store::SettingsFile> = &read;
            looked.seen = Some(generation);
            looked.worn = false;
            looked.chosen = read
                .as_ref()
                .and_then(|file| file.section(Chosen::SECTION).ok())
                .unwrap_or_default();
            looked.tags = read
                .as_ref()
                .and_then(|file| file.section::<Shown>(Shown::SECTION).ok())
                .and_then(|shown| shown.style());
            looked.sorting = read
                .as_ref()
                .and_then(|file| file.section::<Sorting>(Sorting::SECTION).ok())
                .and_then(|sorting| sorting.sorted());
            looked.history = read
                .as_ref()
                .and_then(|file| file.section::<Kept>(Kept::SECTION).ok())
                .unwrap_or_default();
            looked.scrollback = read
                .as_ref()
                .and_then(|file| file.section::<Scrollback>(Scrollback::SECTION).ok())
                .unwrap_or_default();
            looked.fights = read
                .as_ref()
                .and_then(|file| file.section::<Fights>(Fights::SECTION).ok())
                .unwrap_or_default();
        }
        Some(looked)
    }

    /// The outfit the character `name` on `instance` wears, its file in
    /// `dir`, read again when it has changed; `None`, Hydra's own, `hydras`.
    pub fn outfit(
        &mut self,
        dir: &Path,
        who: (&str, &str),
        themes: &Themes,
        hydras: &str,
    ) -> Option<Outfit> {
        let looked = self.read(dir, who)?;
        if !looked.worn {
            looked.worn = true;
            looked.outfit = (looked.chosen != Chosen::default())
                .then(|| themes.outfit_for(hydras, &looked.chosen).ok())
                .flatten();
        }
        looked.outfit.clone()
    }

    /// How the character `name` on `instance` sorts its container looks,
    /// its file in `dir` read again when it has changed; `None`, not.
    pub fn sorting_now(&mut self, dir: &Path, who: (&str, &str)) -> Option<Sorted> {
        self.read(dir, who)?.sorting
    }

    /// How the character `name` on `instance` shows its creatures' tags, as
    /// its file said when [`Looks::outfit`] last read it; `None`, not shown.
    #[must_use]
    pub fn tags(&self, dir: &Path, (instance, name): (&str, &str)) -> Option<Style> {
        let file = settings_store::settings_path(dir, instance, name)?;
        self.looked.get(&file).and_then(|looked| looked.tags)
    }

    /// How the character `name` on `instance` sorts its container looks, as
    /// its file said when it was last read; `None`, not.
    #[must_use]
    pub fn sorting(&self, dir: &Path, (instance, name): (&str, &str)) -> Option<Sorted> {
        let file = settings_store::settings_path(dir, instance, name)?;
        self.looked.get(&file).and_then(|looked| looked.sorting)
    }

    /// What the history of the character `name` on `instance` keeps of
    /// the lines it types, as its file said when it was last read; the
    /// default until then.
    #[must_use]
    pub fn history(&self, dir: &Path, (instance, name): (&str, &str)) -> Kept {
        settings_store::settings_path(dir, instance, name)
            .and_then(|file| self.looked.get(&file))
            .map_or_else(Kept::default, |looked| looked.history)
    }

    /// How many lines the story and streams of the character `name` on
    /// `instance` keep, as its file said when it was last read;
    /// the default until then.
    #[must_use]
    pub fn scrollback(&self, dir: &Path, (instance, name): (&str, &str)) -> Scrollback {
        settings_store::settings_path(dir, instance, name)
            .and_then(|file| self.looked.get(&file))
            .map_or_else(Scrollback::default, |looked| looked.scrollback)
    }

    /// How the story of the character `name` on `instance` shows fights,
    /// where it chose for itself, as its file said when it was last read;
    /// nothing chosen until then.
    #[must_use]
    pub fn fights(&self, dir: &Path, (instance, name): (&str, &str)) -> Fights {
        settings_store::settings_path(dir, instance, name)
            .and_then(|file| self.looked.get(&file))
            .map_or_else(Fights::default, |looked| looked.fights.clone())
    }

    /// Every outfit a character wears now.
    pub fn outfits(&self) -> impl Iterator<Item = &Outfit> {
        self.looked
            .values()
            .filter_map(|looked| looked.outfit.as_ref())
    }
}

/// What a character's settings file is kept under.
fn key(file: &Path) -> String {
    format!("settings:{}", file.display())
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
