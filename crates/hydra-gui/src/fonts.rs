//! The fonts a theme names, loaded into egui beside its own: a file in the
//! data folder's `fonts`, named by its stem (`Iosevka-Regular`), or a font
//! installed on the computer, named by its family (`Consolas`), the folder
//! first. Each is a family of its own in egui, named as the theme names it,
//! with the theme's fallbacks after it and egui's own after those.
//!
//! Installed fonts are found through `fontdb`.
//!
//! **Hydra's own symbols font** comes last in every family: `DejaVu Sans`,
//! built into Hydra, for the marks egui's own fonts do not hold -- a
//! timer's list (▲ ▼ ✦ ◆), a dot, an arrow -- which would be drawn as an
//! empty box. Its licence is beside it, in `fonts/`.
//!
//! **Only what the theme names is loaded**, not the folder whole nor the
//! computer's hundreds; and a file that does not parse as a font is refused
//! before egui sees it, since egui stops on one it cannot read.
//!
//! **A family is used only once egui has it**: fonts given now take effect
//! at the next frame, and a style naming a family egui does not have yet
//! stops it. So [`loaded`] answers from the fonts in force, and the app
//! wears a theme again when they change.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::{FontData, FontDefinitions, FontFamily};
use hydra_ui::theme::Type;

/// Hydra's symbols font, by the name egui knows it.
const SYMBOLS: &str = "Hydra symbols (DejaVu Sans)";

/// egui's own fonts, and Hydra's symbols font after them in each family:
/// what every window draws with before a theme names a font of its own.
pub(crate) fn hydras() -> FontDefinitions {
    let mut definitions = FontDefinitions::default();
    definitions.font_data.insert(
        SYMBOLS.to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../fonts/DejaVuSans.ttf"
        ))),
    );
    for chain in definitions.families.values_mut() {
        chain.push(SYMBOLS.to_owned());
    }
    definitions
}

/// The families in force in `ctx`: the fonts a theme names that egui has
/// now. Fonts given take effect at the start of the next pass, so those
/// given in this one are not yet.
pub(crate) fn loaded(ctx: &egui::Context) -> BTreeSet<String> {
    let Some(given) = ctx.data(|data| data.get_temp::<Given>(given_id())) else {
        return BTreeSet::new();
    };
    if ctx.cumulative_pass_nr() > given.at {
        given.now
    } else {
        given.before
    }
}

/// What was given to egui, and when, in its data: the families before and
/// after, and the pass they were given in.
#[derive(Clone, Debug, Default)]
struct Given {
    before: BTreeSet<String>,
    now: BTreeSet<String>,
    at: u64,
}

/// Where [`Given`] is kept in egui's data.
fn given_id() -> egui::Id {
    egui::Id::new("theme-fonts-given")
}

/// The fonts a theme may name: the folder's, by stem, and the computer's,
/// by family.
#[derive(Clone, Debug, Default)]
pub(crate) struct Names {
    /// The data folder's `fonts`, by stem.
    pub(crate) folder: Vec<String>,
    /// The computer's, by family.
    pub(crate) system: Vec<String>,
    /// Whether the computer's are all here: `false` while they are still
    /// being read, and `system` is empty.
    pub(crate) complete: bool,
}

impl Names {
    /// Whether `name` is one of them, exactly.
    pub(crate) fn knows(&self, name: &str) -> bool {
        self.folder
            .iter()
            .chain(&self.system)
            .any(|known| known == name)
    }
}

/// A font chosen from a list that drops down, found by typing part of its
/// name: `none` for no font of its own, then the folder's, then the
/// computer's. Picking is the only way in, so a name is always one that
/// exists, exactly. Whether the choice changed.
pub(crate) fn picker(
    ui: &mut egui::Ui,
    id: egui::Id,
    chosen: &mut Option<String>,
    names: &Names,
    none: &str,
) -> bool {
    let before = chosen.clone();
    let shown = chosen.clone().unwrap_or_else(|| none.to_owned());
    let filter_id = id.with("filter");
    egui::ComboBox::from_id_salt(id)
        .selected_text(shown)
        .width(220.0)
        .height(320.0)
        .show_ui(ui, |ui| {
            let mut filter: String = ui.data(|data| data.get_temp(filter_id)).unwrap_or_default();
            let field = ui.add(egui::TextEdit::singleline(&mut filter).hint_text("Type to find"));
            // Typed into as the list opens, without taking the keys from
            // anything else that has them.
            if ui.memory(|memory| memory.focused().is_none()) {
                field.request_focus();
            }
            ui.data_mut(|data| data.insert_temp(filter_id, filter.clone()));
            let wanted = filter.to_lowercase();
            let fits = |name: &&String| name.to_lowercase().contains(&wanted);
            ui.selectable_value(chosen, None, none);
            for name in names.folder.iter().filter(fits) {
                ui.selectable_value(chosen, Some(name.clone()), format!("{name} (fonts folder)"));
            }
            for name in names.system.iter().filter(fits).take(200) {
                ui.selectable_value(chosen, Some(name.clone()), name);
            }
        });
    *chosen != before
}

/// Where fonts are found, and what was last given to egui.
#[derive(Default)]
pub(crate) struct Fonts {
    /// The data folder's `fonts`.
    folder: PathBuf,
    /// The computer's fonts being read on a thread of their own: every
    /// file in its font folders opened and parsed, seconds where many are
    /// installed.
    reading: Option<std::thread::JoinHandle<fontdb::Database>>,
    /// The computer's fonts, once read.
    system: Option<fontdb::Database>,
    /// The fonts and the fallbacks last given to egui.
    given: Option<(Vec<String>, Vec<String>)>,
    /// What was not found or did not parse, the last time.
    pub(crate) missing: Vec<String>,
}

impl std::fmt::Debug for Fonts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Fonts")
            .field("folder", &self.folder)
            .field("missing", &self.missing)
            .finish_non_exhaustive()
    }
}

/// The computer's fonts, read here and now.
fn read_system() -> fontdb::Database {
    let mut database = fontdb::Database::new();
    database.load_system_fonts();
    database
}

impl Fonts {
    /// Fonts found in `data`'s `fonts`, and on the computer: the computer's
    /// begun reading now, so no window waits for them.
    pub(crate) fn new(data: &Path) -> Self {
        // With no thread to be had, they are read when first wanted.
        let reading = std::thread::Builder::new()
            .name("hydra-fonts".to_owned())
            .spawn(read_system)
            .ok();
        Self {
            folder: data.join("fonts"),
            reading,
            ..Self::default()
        }
    }

    /// The fonts in the folder, by stem, and the computer's, by family:
    /// what a theme may name. Never waits: while the computer's are still
    /// being read, the folder's alone, said not complete.
    pub(crate) fn names(&mut self) -> Names {
        let folder = files(&self.folder).into_keys().collect();
        let Some(database) = self.system_if_read() else {
            return Names {
                folder,
                system: Vec::new(),
                complete: false,
            };
        };
        let mut families: Vec<String> = database
            .faces()
            .filter_map(|face| face.families.first().map(|(name, _)| name.clone()))
            .collect();
        families.sort_by_key(|name| name.to_lowercase());
        families.dedup();
        Names {
            folder,
            system: families,
            complete: true,
        }
    }

    /// The computer's fonts once they are read; `None` while they are
    /// still being read.
    fn system_if_read(&mut self) -> Option<&fontdb::Database> {
        if self
            .reading
            .as_ref()
            .is_none_or(std::thread::JoinHandle::is_finished)
        {
            self.system();
        }
        self.system.as_ref()
    }

    /// The computer's fonts, waited for if they are still being read, and
    /// read here if they were never begun.
    fn system(&mut self) -> &fontdb::Database {
        if self.system.is_none() {
            let database = match self.reading.take() {
                Some(reading) => reading.join().unwrap_or_default(),
                None => read_system(),
            };
            self.system = Some(database);
        }
        self.system.get_or_insert_with(fontdb::Database::new)
    }

    /// Give egui the fonts `kinds` name -- Hydra's theme's and each
    /// character's own -- when they differ from those given last. Whether
    /// anything was given: it takes effect at the next frame.
    pub(crate) fn give(&mut self, ctx: &egui::Context, kinds: &[&Type]) -> bool {
        let mut names: Vec<String> = kinds.iter().flat_map(|kind| kind.fonts()).collect();
        names.sort();
        names.dedup();
        let mut fallbacks: Vec<String> = Vec::new();
        for name in kinds.iter().flat_map(|kind| &kind.fallbacks) {
            if !fallbacks.contains(name) {
                fallbacks.push(name.clone());
            }
        }
        let wanted = (names, fallbacks);
        if self.given.as_ref() == Some(&wanted) {
            return false;
        }
        let (names, fallbacks) = &wanted;
        let mut definitions = hydras();
        let on_disk = files(&self.folder);
        self.missing.clear();
        let mut found = BTreeSet::new();
        for name in names {
            match self.read(name, &on_disk) {
                Some((bytes, index)) => {
                    let mut data = FontData::from_owned(bytes);
                    data.index = index;
                    definitions.font_data.insert(name.clone(), Arc::new(data));
                    found.insert(name.clone());
                }
                None => self.missing.push(name.clone()),
            }
        }
        let fallbacks: Vec<String> = fallbacks
            .iter()
            .filter(|name| found.contains(*name))
            .cloned()
            .collect();
        let proportional = definitions
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        for name in &found {
            let mut chain = vec![name.clone()];
            chain.extend(fallbacks.iter().filter(|f| *f != name).cloned());
            chain.extend(proportional.iter().cloned());
            definitions
                .families
                .insert(FontFamily::Name(name.as_str().into()), chain);
        }
        // egui's own families try the fallbacks too, after their own.
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            if let Some(chain) = definitions.families.get_mut(&family) {
                chain.extend(fallbacks.iter().cloned());
            }
        }
        // Read before egui's data is held: a call back into the context
        // while it is would wait on itself.
        let given = Given {
            before: loaded(ctx),
            now: found,
            at: ctx.cumulative_pass_nr(),
        };
        ctx.set_fonts(definitions);
        ctx.data_mut(|data| data.insert_temp(given_id(), given));
        self.given = Some(wanted);
        true
    }

    /// The bytes of the font `name` and the face in them: the folder's
    /// file of that stem, else the computer's font of that family; `None`
    /// when neither has one that parses.
    fn read(&mut self, name: &str, on_disk: &BTreeMap<String, PathBuf>) -> Option<(Vec<u8>, u32)> {
        if let Some(path) = on_disk.get(name)
            && let Ok(bytes) = std::fs::read(path)
            && parses(&bytes, 0)
        {
            return Some((bytes, 0));
        }
        let database = self.system();
        let id = database.query(&fontdb::Query {
            families: &[fontdb::Family::Name(name)],
            ..fontdb::Query::default()
        })?;
        database
            .with_face_data(id, |bytes, index| (bytes.to_vec(), index))
            .filter(|(bytes, index)| parses(bytes, *index))
    }
}

/// Whether `bytes` hold a font whose face `index` can be read.
fn parses(bytes: &[u8], index: u32) -> bool {
    ttf_parser::Face::parse(bytes, index).is_ok()
}

/// Each `.ttf`, `.otf`, `.ttc` and `.otc` in `folder`, by its stem.
fn files(folder: &Path) -> BTreeMap<String, PathBuf> {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| {
                    ["ttf", "otf", "ttc", "otc"]
                        .iter()
                        .any(|known| ext.eq_ignore_ascii_case(known))
                })
        })
        .filter_map(|path| {
            let stem = path.file_stem()?.to_str()?.to_owned();
            Some((stem, path))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every mark Hydra draws in its own widgets and editors -- a timer's
    /// list, a dot, an arrow, a star, a check -- is in Hydra's fonts, and
    /// is not drawn as an empty box.
    #[test]
    fn hydras_fonts_hold_every_mark_it_draws() {
        let context = egui::Context::default();
        context.set_fonts(hydras());
        let _ = context.run_ui(egui::RawInput::default(), |_| {});
        // Asked of the proportional family: egui says a mark is missing
        // when the face that has it is also the one its missing-glyph box
        // comes from, which in the monospace family is this one.
        let font = egui::FontId::proportional(14.0);
        for mark in [
            '\u{25b2}', '\u{25bc}', '\u{2726}', '\u{25c6}', '\u{23f1}', '\u{25cf}', '\u{2605}',
            '\u{2713}', '\u{25be}',
        ] {
            let held = context.fonts_mut(|fonts| fonts.has_glyph(&font, mark));
            assert!(held, "{mark}");
        }
        // And every family falls back on it.
        for (family, chain) in &hydras().families {
            assert_eq!(
                chain.last().map(String::as_str),
                Some(SYMBOLS),
                "{family:?}"
            );
        }
    }

    /// The names never wait on the computer's fonts: while they are being
    /// read, the folder's alone, not complete; once read, every one, the
    /// same each time asked.
    #[test]
    fn the_names_never_wait_for_the_computers_fonts() {
        let data = std::env::temp_dir().join(format!("hydra-fonts-names-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(data.join("fonts")).expect("made");
        std::fs::write(data.join("fonts").join("Mine.ttf"), b"").expect("written");
        let mut fonts = Fonts::new(&data);
        let early = fonts.names();
        assert_eq!(early.folder, ["Mine"]);
        if !early.complete {
            assert!(early.system.is_empty(), "none until all are read");
        }
        let _ = fonts.system();
        let read = fonts.names();
        assert!(read.complete);
        assert_eq!(read.folder, ["Mine"]);
        assert_eq!(fonts.names().system, read.system);
        let _ = std::fs::remove_dir_all(&data);
    }

    /// A file that is not a font is refused, and a name nothing knows is
    /// said missing; egui keeps its own, and nothing is in force until the
    /// next frame.
    #[test]
    fn what_is_not_a_font_is_refused_and_said() {
        let data = std::env::temp_dir().join(format!("hydra-fonts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(data.join("fonts")).expect("made");
        std::fs::write(data.join("fonts").join("Broken.ttf"), b"not a font").expect("written");
        let ctx = egui::Context::default();
        let mut fonts = Fonts::new(&data);
        assert_eq!(fonts.names().folder, ["Broken"]);
        let kind = Type {
            ui_font: Some("Broken".to_owned()),
            story_font: Some("No Such Font Anywhere".to_owned()),
            ..Type::default()
        };
        assert!(fonts.give(&ctx, &[&kind]));
        assert_eq!(fonts.missing, ["Broken", "No Such Font Anywhere"]);
        assert!(!fonts.give(&ctx, &[&kind]), "given once");
        assert!(loaded(&ctx).is_empty());
        let _ = std::fs::remove_dir_all(&data);
    }

    /// A font in the folder is given to egui, and is in force from the next
    /// pass, not this one: a style naming it before then would stop egui.
    #[test]
    fn a_folder_font_is_in_force_from_the_next_pass() {
        let data = std::env::temp_dir().join(format!("hydra-fonts-in-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(data.join("fonts")).expect("made");
        // egui's own fixed-width font, as a file of the player's.
        let hack = FontDefinitions::default()
            .font_data
            .get("Hack")
            .map(|data| data.font.to_vec())
            .expect("egui bundles Hack");
        std::fs::write(data.join("fonts").join("MyMono.ttf"), hack).expect("written");
        let ctx = egui::Context::default();
        let mut fonts = Fonts::new(&data);
        let kind = Type {
            mono_font: Some("MyMono".to_owned()),
            fallbacks: vec!["MyMono".to_owned()],
            ..Type::default()
        };
        // Given in a pass, as the app gives them.
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            assert!(fonts.give(ui.ctx(), &[&kind]));
            assert!(loaded(ui.ctx()).is_empty(), "not this pass");
        });
        assert!(fonts.missing.is_empty(), "{:?}", fonts.missing);
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            assert!(loaded(ui.ctx()).contains("MyMono"), "the next");
            let mut style = (*ui.ctx().global_style()).clone();
            crate::theme::typed(&mut style, &kind, &loaded(ui.ctx()));
            ui.set_style(style);
            ui.monospace("drawn in it, and egui does not stop");
        });
        let _ = std::fs::remove_dir_all(&data);
    }
}
