//! The keys, as the windows have them: Hydra's defaults, every character's
//! keybinds file over them, and a character's own file over that, in the
//! macro set it has chosen (`hydra_board::keys`). A key pressed on a
//! character's screen does what its binding says before anything else sees
//! it; one bound to nothing types, or moves the line, as keys do.
//!
//! The files are read again when they change, looked at no oftener than
//! every [`LOOK_EVERY`]: a key changed on the windows' Keys page, or by
//! hand, works here a moment later.
//!
//! A terminal names the key that typed a character, not always the key: a
//! numpad key is told apart only in the Windows console and in the
//! terminals that speak the kitty keyboard protocol. A numpad key bound
//! does its binding; unbound, it types its digit.
//!
//! The files are changed here too ([`Files`]): by the Keys editor, and by
//! `.keys import`, a Wrayth settings file's key sets, and `.keys vellum`,
//! a Vellum keybinds file's keys ([`vellum`]), each into the character's
//! own keys or, with `global`, every character's.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use hydra_board::Seat;
use hydra_board::binding::Macro;
use hydra_board::keys::Imported;
use hydra_board::keys::{Chord, KeyChange, KeyFile, KeyRow, Keybinds, Place, Whose, write};

use crate::wire::Key;

/// How often the files are looked at again.
const LOOK_EVERY: Duration = Duration::from_secs(2);

/// A file as last read: when it was changed, and what it says.
#[derive(Debug)]
struct Read<T> {
    modified: Option<SystemTime>,
    held: T,
}

/// The keys every screen of one terminal presses.
#[derive(Debug)]
pub struct Keys {
    data: PathBuf,
    every: Read<Keybinds>,
    /// What is wrong in the keybinds file, not yet told.
    pub problems: Vec<String>,
    mine: HashMap<PathBuf, Read<KeyFile>>,
    looked: Option<Instant>,
}

/// When the file at `path` was last changed; `None` for none there.
fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
}

impl Keys {
    /// The keys of the data folder `data`, read now.
    #[must_use]
    pub fn read(data: &Path) -> Self {
        let mut keys = Self {
            data: data.to_path_buf(),
            every: Read {
                modified: None,
                held: Keybinds::default(),
            },
            problems: Vec::new(),
            mine: HashMap::new(),
            looked: None,
        };
        keys.read_every();
        keys
    }

    /// Every character's file read again.
    fn read_every(&mut self) {
        let path = hydra_board::keys::path(&self.data);
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let (binds, problems) = Keybinds::read(&text);
        self.every = Read {
            modified: modified(&path),
            held: binds,
        };
        self.problems = problems
            .into_iter()
            .map(|why| format!("{}: {why}", hydra_board::keys::FILE))
            .collect();
    }

    /// The files read again where they have changed, once [`LOOK_EVERY`]
    /// has passed since they were last looked at.
    fn look(&mut self, now: Instant) {
        if self
            .looked
            .is_some_and(|at| now.saturating_duration_since(at) < LOOK_EVERY)
        {
            return;
        }
        self.looked = Some(now);
        if modified(&hydra_board::keys::path(&self.data)) != self.every.modified {
            self.read_every();
        }
        self.mine
            .retain(|path, read| modified(path) == read.modified);
    }

    /// `seat`'s own keys file.
    fn own(&mut self, seat: &Seat) -> &KeyFile {
        let path = hydra_board::keys::character_path(
            &self.data.join("layouts"),
            seat.instance.as_deref(),
            &seat.name,
        );
        let read = self.mine.entry(path.clone()).or_insert_with(|| {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            Read {
                modified: modified(&path),
                held: KeyFile::read(&text, Whose::Character).0,
            }
        });
        &read.held
    }

    /// What `key` does on `seat`'s screen, if it is bound.
    pub fn does(&mut self, key: &Key, seat: &Seat) -> Option<Macro> {
        self.look(Instant::now());
        let chord = Chord::new(&key.name, key.mods.0);
        // A key that types is never bound; Shift held with one types too.
        if chord.refused().is_some() {
            return None;
        }
        let mine = self.own(seat).clone();
        self.every.held.of(Some(&mine)).does(&chord).cloned()
    }

    /// The macro set `seat` has chosen.
    pub fn chosen(&mut self, seat: &Seat) -> u8 {
        self.own(seat).chosen
    }
}

/// What `.keys` says when it is not given a word it knows and a file.
const USAGE: &str = "keys import <Wrayth settings file>: its key sets into this character's \
                     keys; keys import global <file>: into every character's. keys vellum \
                     <keybinds.toml>: a Vellum keybinds file's [user] keys into this \
                     character's; keys vellum global <file>: into every character's.";

/// Where keys are imported from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    /// A Wrayth settings file's key sets.
    Wrayth,
    /// A Vellum keybinds file's `[user]` keys.
    Vellum,
}

impl Source {
    /// What the player calls it.
    const fn name(self) -> &'static str {
        match self {
            Self::Wrayth => "Wrayth",
            Self::Vellum => "Vellum",
        }
    }

    /// The keys in `text`, a file of this kind, and what could not be
    /// bound.
    fn read(self, text: &str) -> (Vec<Imported>, Vec<String>) {
        match self {
            Self::Wrayth => hydra_board::keys::wrayth::read(text),
            Self::Vellum => vellum::read(text),
        }
    }
}

/// `.keys`, its words after it `rest`, typed on `seat`'s screen with the
/// data folder `data`: what was done, a line at a time.
#[must_use]
pub fn command(rest: &str, seat: &Seat, data: &Path) -> Vec<String> {
    let rest = rest.trim();
    let (verb, after) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    let source = match verb.to_ascii_lowercase().as_str() {
        "import" => Source::Wrayth,
        "vellum" => Source::Vellum,
        _ => return vec![USAGE.to_owned()],
    };
    let after = after.trim();
    let (every, file) = match after.split_once(char::is_whitespace) {
        Some((word, file)) if word.eq_ignore_ascii_case("global") => (true, file.trim()),
        _ => (false, after),
    };
    if file.is_empty() || file.eq_ignore_ascii_case("global") {
        return vec![USAGE.to_owned()];
    }
    let mut files = Files::read(data, Some((seat.instance.as_deref(), &seat.name)));
    files.import(Path::new(file.trim_matches('"')), every, source)
}

/// A character's own keys file, read to be changed.
#[derive(Debug)]
struct Mine {
    /// Where it is.
    path: PathBuf,
    /// The character's name.
    name: String,
    /// Its text.
    text: String,
    /// What it binds.
    file: KeyFile,
    /// What is wrong in it.
    problems: Vec<String>,
}

/// The keys files as they are, read to be changed: every character's, and
/// a character's own. A change is made to the file as it then stands, with
/// the batch of saves (`hydra_board::store`), so one made by the windows at
/// the same time is kept too; the batch is written at once, so the keys
/// pressed next do it, and the files are read again.
#[derive(Debug)]
pub struct Files {
    /// Every character's file.
    every_path: PathBuf,
    /// Its text.
    every_text: String,
    /// Every character's keys over Hydra's.
    pub every: Keybinds,
    /// What is wrong in every character's file.
    pub problems: Vec<String>,
    /// The character's own, when they are a character's.
    mine: Option<Mine>,
}

impl Files {
    /// The keys files of the data folder `data`, the character on the game
    /// `instance` called `name`'s own among them when there is one.
    #[must_use]
    pub fn read(data: &Path, character: Option<(Option<&str>, &str)>) -> Self {
        let every_path = hydra_board::keys::path(data);
        let mut files = Self {
            every_path,
            every_text: String::new(),
            every: Keybinds::default(),
            problems: Vec::new(),
            mine: character.map(|(instance, name)| Mine {
                path: hydra_board::keys::character_path(&data.join("layouts"), instance, name),
                name: name.to_owned(),
                text: String::new(),
                file: KeyFile::default(),
                problems: Vec::new(),
            }),
        };
        files.read_again();
        files
    }

    /// Every file read again from the disk.
    fn read_again(&mut self) {
        self.every_text = std::fs::read_to_string(&self.every_path).unwrap_or_default();
        let (every, problems) = Keybinds::read(&self.every_text);
        self.every = every;
        self.problems = problems
            .into_iter()
            .map(|why| format!("{}: {why}", hydra_board::keys::FILE))
            .collect();
        if let Some(mine) = &mut self.mine {
            mine.text = std::fs::read_to_string(&mine.path).unwrap_or_default();
            let (file, problems) = KeyFile::read(&mine.text, Whose::Character);
            mine.file = file;
            mine.problems = problems;
        }
    }

    /// The character's own file as read, when the keys are a character's.
    #[must_use]
    pub fn mine(&self) -> Option<&KeyFile> {
        self.mine.as_ref().map(|mine| &mine.file)
    }

    /// The character's name, when the keys are a character's.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.mine.as_ref().map(|mine| mine.name.as_str())
    }

    /// What is wrong in the files: every character's, then the
    /// character's.
    #[must_use]
    pub fn wrong(&self) -> Vec<String> {
        let mut wrong = self.problems.clone();
        if let Some(mine) = &self.mine {
            let name = name_of(&mine.path);
            wrong.extend(mine.problems.iter().map(|why| format!("{name}: {why}")));
        }
        wrong
    }

    /// Every key set `set` binds or unbinds, Hydra's own among them in set
    /// 0, as the Keys page lists them.
    #[must_use]
    pub fn rows(&self, set: u8) -> Vec<KeyRow> {
        self.every.rows(set, self.mine())
    }

    /// The file a change goes to: every character's (`every`), or the
    /// character's own; whose it is, and the words for whose keys they are.
    ///
    /// # Errors
    ///
    /// The keys are no character's, and a character's own was asked.
    fn file(&self, every: bool) -> Result<(PathBuf, Whose, String), String> {
        match (every, &self.mine) {
            (true, _) => Ok((
                self.every_path.clone(),
                Whose::Every,
                "Every character's keys".to_owned(),
            )),
            (false, Some(mine)) => Ok((
                mine.path.clone(),
                Whose::Character,
                format!("{}'s keys", mine.name),
            )),
            (false, None) => Err("Pick a character to change its own keys.".to_owned()),
        }
    }

    /// The text of the file `whose` it is.
    fn text(&self, whose: Whose) -> &str {
        match (whose, &self.mine) {
            (Whose::Character, Some(mine)) => &mine.text,
            _ => &self.every_text,
        }
    }

    /// `edit` made to the file at `path` with the batch, written now, and
    /// the files read again.
    ///
    /// # Errors
    ///
    /// The file was not written.
    fn write(&mut self, path: &Path, edit: hydra_board::store::Edit) -> Result<(), String> {
        let dir = path.parent().unwrap_or(Path::new(".")).to_owned();
        hydra_board::store::edit(&dir, path, edit);
        hydra_board::store::flush();
        let failed = hydra_board::store::failed(path);
        self.read_again();
        failed.map_or(Ok(()), |why| {
            Err(format!("{} was not saved: {why}", name_of(path)))
        })
    }

    /// Make `change`, asked on the Keys page, to the file it is for: what
    /// was done, in words for the player.
    ///
    /// # Errors
    ///
    /// Why nothing was changed.
    pub fn change(&mut self, change: &KeyChange) -> Result<String, String> {
        let every = match change {
            KeyChange::Bind { place, .. }
            | KeyChange::Unbind { place, .. }
            | KeyChange::Restore { place, .. } => place.every,
            KeyChange::NumpadAlways(_) => true,
            KeyChange::Choose(_) => false,
            KeyChange::Share {
                key,
                does,
                set,
                every,
            } => return self.share(key, does, *set, *every),
        };
        let (path, whose, said) = self.file(every)?;
        let name = name_of(&path);
        let (_, done) = write::made(
            self.text(whose),
            (&name, whose),
            change,
            (&self.every, &said),
        )?;
        let (keys, made) = (self.every.clone(), change.clone());
        self.write(
            &path,
            Box::new(move |now: &str| {
                write::made(now, (&name, whose), &made, (&keys, &said)).map(|(text, _)| text)
            }),
        )?;
        Ok(done)
    }

    /// `key`, doing `does` in set `set`, moved to every character's file
    /// (`to_every`) or to the character's own, and taken out of the other.
    ///
    /// # Errors
    ///
    /// Why nothing was changed.
    fn share(
        &mut self,
        key: &str,
        does: &Macro,
        set: u8,
        to_every: bool,
    ) -> Result<String, String> {
        let (to, to_whose, said) = self.file(to_every)?;
        let (from, from_whose, _) = self.file(!to_every)?;
        let place = |every| Place { set, every };
        let bound = KeyChange::Bind {
            key: key.to_owned(),
            does: does.clone(),
            was: None,
            place: place(to_every),
        };
        let taken = KeyChange::Restore {
            key: key.to_owned(),
            place: place(!to_every),
        };
        let (to_name, from_name) = (name_of(&to), name_of(&from));
        write::made_pair(
            ((&to_name, self.text(to_whose)), to_whose, &bound),
            ((&from_name, self.text(from_whose)), from_whose, &taken),
            (&self.every, &said),
        )?;
        let keys = self.every.clone();
        for (path, name, whose, made) in [
            (to, to_name, to_whose, bound),
            (from, from_name, from_whose, taken),
        ] {
            let (keys, said) = (keys.clone(), said.clone());
            self.write(
                &path,
                Box::new(move |now: &str| {
                    write::made(now, (&name, whose), &made, (&keys, &said)).map(|(text, _)| text)
                }),
            )?;
        }
        Ok(format!(
            "{said}: {key} is {} now.",
            if to_every {
                "every character's"
            } else {
                "only this character's"
            }
        ))
    }

    /// The keys in `file`, a file of `source`'s, into the character's own
    /// keys, or every character's (`every`): what was done, a line at a
    /// time. A key already doing what it would, in that file as it is now,
    /// is left as it is.
    fn import(&mut self, file: &Path, every: bool, source: Source) -> Vec<String> {
        let text = match std::fs::read_to_string(file) {
            Ok(text) => text,
            Err(why) => return vec![format!("Keys: {} could not be read: {why}", file.display())],
        };
        let (imported, mut said) = source.read(&text);
        let (path, whose, whom) = match self.file(every) {
            Ok((path, Whose::Every, _)) => {
                (path, Whose::Every, "every character's keys".to_owned())
            }
            Ok((path, whose, whom)) => (path, whose, whom),
            Err(why) => return vec![why],
        };
        let mine = if every { None } else { self.mine() };
        let (mut changes, mut already, mut moved) = (Vec::new(), 0, Vec::new());
        for key in &imported {
            if key.set == 0 && self.every.in_file(whose, mine, &key.chord) == Some(&key.does) {
                already += 1;
                continue;
            }
            let beneath = self.every.beneath(whose, &key.chord);
            if key.set == 0 && beneath.is_some_and(|beneath| *beneath != key.does) {
                moved.push(key.chord.written());
            }
            changes.push(KeyChange::Bind {
                key: key.chord.written(),
                does: key.does.clone(),
                was: None,
                place: Place {
                    set: key.set,
                    every,
                },
            });
        }
        let name = name_of(&path);
        let (_, made, mut refused) = match write::made_all(
            self.text(whose),
            (&name, whose),
            &changes,
            (&self.every, "Keys"),
        ) {
            Ok(done) => done,
            Err(why) => return vec![why],
        };
        let keys = self.every.clone();
        let written = self.write(
            &path,
            Box::new(move |now: &str| {
                write::made_all(now, (&name, whose), &changes, (&keys, "Keys"))
                    .map(|(text, _, _)| text)
            }),
        );
        if let Err(why) = written {
            return vec![why];
        }
        let mut lines = vec![format!(
            "Keys: {made} imported from {} into {whom}; {already} already so.",
            name_of(file)
        )];
        if !moved.is_empty() {
            lines.push(format!(
                "These now do what {} had them do, not Hydra's: {}. Restore one on the Keys \
                 page for Hydra's.",
                source.name(),
                moved.join(", ")
            ));
        }
        said.append(&mut refused);
        if !said.is_empty() {
            lines.push("Not imported:".to_owned());
            lines.append(&mut said);
        }
        lines
    }
}

/// One of Vellum's keybinds files, `file`, into the keys of the character
/// `name` on `instance`, or every character's (`every`), in the data folder
/// `data`: what was done, a line at a time.
#[must_use]
pub fn vellum_into(
    data: &Path,
    (instance, name): (Option<&str>, &str),
    file: &Path,
    every: bool,
) -> Vec<String> {
    let mut files = Files::read(data, Some((instance, name)));
    files.import(file, every, Source::Vellum)
}

/// A file's name, for what is said of it.
fn name_of(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

pub mod vellum;

#[cfg(test)]
mod tests {
    use hydra_board::binding::Action;

    use super::*;
    use crate::wire::Mods;

    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("hydra-tui-keys-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("layouts")).expect("made");
        dir
    }

    /// Hydra's own keys work with no file; a letter is never bound; the
    /// file binds over them.
    #[test]
    fn the_defaults_and_the_file_bind() {
        let dir = folder("bind");
        let (seat, _typed) = Seat::idle(1, "Ashryn");
        let mut keys = Keys::read(&dir);
        assert_eq!(
            keys.does(&Key::named("Numpad8"), &seat),
            Some(Macro::Send("north".to_owned()))
        );
        assert_eq!(
            keys.does(&Key::named("ArrowUp"), &seat),
            Some(Macro::Act(Action::HistoryBack))
        );
        assert_eq!(keys.does(&Key::typing('a'), &seat), None, "a letter types");
        std::fs::write(
            dir.join(hydra_board::keys::FILE),
            "[keys]\nF2 = \"stance offensive\"\n",
        )
        .expect("written");
        let mut keys = Keys::read(&dir);
        assert_eq!(
            keys.does(&Key::named("F2"), &seat),
            Some(Macro::Send("stance offensive".to_owned()))
        );
        let ctrl_f = Key {
            name: "KeyF".to_owned(),
            text: None,
            mods: Mods(Mods::CTRL),
        };
        assert_eq!(keys.does(&ctrl_f, &seat), Some(Macro::Act(Action::Find)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `.keys vellum` brings a Vellum file's keys into the character's own
    /// file, a key Hydra already binds so left as it is; `global` into
    /// every character's; the keys pressed after do them.
    #[test]
    fn a_vellum_file_is_imported() {
        let dir = folder("vellum");
        let (seat, _typed) = Seat::idle(1, "Ashryn");
        let file = dir.join("vellum.toml");
        std::fs::write(
            &file,
            "[user]\nup = \"previous_command\"\nf2 = { macro_text = \"stance offensive\\r\" }\n\
             \"alt+page_up\" = \"scroll_current_window_up_one\"\nright = \"cursor_right\"\n",
        )
        .expect("written");
        let said = command(&format!("vellum {}", file.display()), &seat, &dir);
        assert_eq!(
            said[0], "Keys: 2 imported from vellum.toml into Ashryn's keys; 1 already so.",
            "{said:?}"
        );
        assert_eq!(said[1], "Not imported:", "{said:?}");
        assert!(said[2].starts_with("right:"), "{said:?}");
        let mut keys = Keys::read(&dir);
        assert_eq!(
            keys.does(&Key::named("F2"), &seat),
            Some(Macro::Send("stance offensive".to_owned()))
        );
        assert!(
            !hydra_board::keys::path(&dir).exists(),
            "only the character's"
        );

        let said = command(
            &format!("vellum global \"{}\"", file.display()),
            &seat,
            &dir,
        );
        assert!(said[0].contains("into every character's keys"), "{said:?}");
        let (every, _) = Keybinds::read(
            &std::fs::read_to_string(hydra_board::keys::path(&dir)).expect("written"),
        );
        assert_eq!(
            every.of(None).does(&Chord::new("F2", 0)),
            Some(&Macro::Send("stance offensive".to_owned()))
        );
        assert_eq!(command("vellum", &seat, &dir), [USAGE]);
        assert!(command("vellum nowhere.toml", &seat, &dir)[0].contains("could not be read"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A change on the Keys page is made to its file: a key bound, moved to
    /// every character's, and unbound.
    #[test]
    fn a_change_is_made_to_its_file() {
        let dir = folder("change");
        let mut files = Files::read(&dir, Some((None, "Ashryn")));
        let mine = Place {
            set: 0,
            every: false,
        };
        let done = files.change(&KeyChange::Bind {
            key: "F5".to_owned(),
            does: Macro::Send("hide".to_owned()),
            was: None,
            place: mine,
        });
        assert_eq!(done.as_deref(), Ok("Ashryn's keys: F5 sends `hide`."));
        let row = |files: &Files, key: &str| {
            files
                .rows(0)
                .into_iter()
                .find(|row| row.key == key)
                .expect("a row")
        };
        assert_eq!(row(&files, "F5").from, Some(Whose::Character));
        let shared = files.change(&KeyChange::Share {
            key: "F5".to_owned(),
            does: Macro::Send("hide".to_owned()),
            set: 0,
            every: true,
        });
        assert!(shared.is_ok(), "{shared:?}");
        assert_eq!(row(&files, "F5").from, Some(Whose::Every));
        let gone = files.change(&KeyChange::Unbind {
            key: "F5".to_owned(),
            place: Place {
                set: 0,
                every: true,
            },
        });
        assert!(gone.is_ok(), "{gone:?}");
        assert!(files.rows(0).iter().all(|row| row.key != "F5"));
        let mut every = Files::read(&dir, None);
        assert!(every.change(&KeyChange::Choose(2)).is_err(), "no character");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
