//! The player's notes: named pieces of text, kept in one file for every
//! character and filed under the character that made each.
//!
//! ```text
//! <data>/notes.json
//! { "schema_version": 1,
//!   "characters": { "prime_nisugi": { "bounty": { "text": "…", "made": "2026-10-15 14:02",
//!                                                 "changed": "2026-10-15 14:10" } } } }
//! ```
//!
//! **Every note is every character's to read**: the notes are the player's.
//! A character writes under its own name; a name looked for is its own
//! first, then anyone's. Times are the wall clock's, written as a person
//! reads them, so the file is readable and mendable by hand.
//!
//! # Never written over when it cannot be read
//!
//! Prose the player wrote is not had again from anywhere: a file that cannot
//! be read, or that a newer Hydra wrote, is refused and left alone.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::player_log::links::{self, Does, LogLink};
use crate::store::{changing, safe_component, save_json};

/// The version this build writes. Bump it **with a migration**.
pub const SCHEMA_VERSION: u32 = 1;

/// Where the notes live.
#[must_use]
pub fn notes_path(dir: &Path) -> PathBuf {
    dir.join("notes.json")
}

/// One note.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    /// Its text, lines joined by newlines.
    pub text: String,
    /// When it was made, as the wall clock read.
    pub made: String,
    /// When it was last changed, as the wall clock read.
    pub changed: String,
    /// The links in its lines, by the line's number from 0: what game text
    /// clipped into it still points at, as the player log keeps them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<usize, Vec<LogLink>>,
}

impl Note {
    /// Its first line, for a listing.
    #[must_use]
    pub fn first_line(&self) -> &str {
        self.text.lines().next().unwrap_or_default()
    }

    /// Its lines, each with its links: a link that does not fall on its
    /// line's characters -- the file edited by hand, or the line changed
    /// under it -- left out, so nothing showing a note cuts a character.
    #[must_use]
    pub fn clipped(&self) -> Vec<Clipped> {
        self.text
            .lines()
            .enumerate()
            .map(|(at, line)| Clipped {
                text: line.to_owned(),
                links: self
                    .links
                    .get(&at)
                    .into_iter()
                    .flatten()
                    .filter(|link| {
                        link.from < link.to
                            && link.to <= line.len()
                            && line.is_char_boundary(link.from)
                            && line.is_char_boundary(link.to)
                    })
                    .cloned()
                    .collect(),
            })
            .collect()
    }
}

/// One line of game text with its links, as it is clipped into a note.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clipped {
    /// The words.
    pub text: String,
    /// The links in them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<LogLink>,
}

/// Lines of game text to clip: what the player copied in the story, or
/// the room.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Clip {
    /// The lines, in order.
    pub lines: Vec<Clipped>,
}

impl Clip {
    /// The room as the game last showed it: its title, description, what
    /// is here and the exits, each thing in it a link.
    #[must_use]
    pub fn of_room(room: &hydra_model::state::room::Room) -> Clip {
        let mut lines = Vec::new();
        if let Some(title) = &room.title {
            lines.push(Clipped {
                text: title.clone(),
                links: Vec::new(),
            });
        }
        if let Some(description) = &room.description {
            let mut text = String::new();
            let mut found = Vec::new();
            for run in &description.runs {
                let from = text.len();
                text.push_str(&run.text);
                if let Some(does) = run.link.as_ref().and_then(Does::of) {
                    links::add(&mut found, (from, text.len()), does);
                }
            }
            if !text.trim().is_empty() {
                lines.push(Clipped { text, links: found });
            }
        }
        let things = |items: &[hydra_model::state::room::RoomItem]| -> Clipped {
            let mut text = String::new();
            let mut found = Vec::new();
            for (at, item) in items.iter().enumerate() {
                if at > 0 {
                    text.push_str(if at + 1 == items.len() { " and " } else { ", " });
                }
                let article = item.before.as_deref().unwrap_or("a");
                text.push_str(article);
                text.push(' ');
                let from = text.len();
                text.push_str(&item.text);
                links::add(
                    &mut found,
                    (from, text.len()),
                    Does::Object {
                        exist: item.id.clone(),
                        noun: item.noun.clone(),
                        coord: None,
                    },
                );
            }
            Clipped { text, links: found }
        };
        let seen: Vec<_> = room
            .creatures
            .iter()
            .chain(room.objects.iter())
            .cloned()
            .collect();
        if !seen.is_empty() {
            let mut line = things(&seen);
            let lead = "You also see ";
            line.text = format!("{lead}{}.", line.text);
            for link in &mut line.links {
                link.from += lead.len();
                link.to += lead.len();
            }
            lines.push(line);
        }
        if !room.players.is_empty() {
            let mut line = things(&room.players);
            let lead = "Also here: ";
            line.text = format!("{lead}{}.", line.text);
            for link in &mut line.links {
                link.from += lead.len();
                link.to += lead.len();
            }
            lines.push(line);
        }
        if let Some(exits) = &room.exits {
            lines.push(Clipped {
                text: format!("Obvious exits: {}", exits.join(", ")),
                links: Vec::new(),
            });
        }
        Clip { lines }
    }
}

/// A character's notes, by name.
pub type Named = BTreeMap<String, Note>;

/// The file, as it is written.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct File {
    schema_version: u32,
    /// By `<instance>_<character>`, as the character's other files are named.
    #[serde(default)]
    characters: BTreeMap<String, Named>,
}

/// Why the notes cannot be used. A missing file is not one: nobody has
/// written a note yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Written by a newer Hydra. Not overwritten.
    Newer(u32),
    /// Not readable, or not JSON. Not overwritten.
    Unreadable(String),
    /// The character or instance has no name a file can hold.
    Unnamed,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::Newer(found) => write!(
                f,
                "notes.json is schema {found}, and this build of Hydra reads up to {SCHEMA_VERSION}"
            ),
            Refused::Unreadable(why) => write!(f, "notes.json cannot be read: {why}"),
            Refused::Unnamed => write!(f, "the character has no name a file can hold"),
        }
    }
}

impl From<Refused> for io::Error {
    fn from(refused: Refused) -> io::Error {
        io::Error::new(io::ErrorKind::InvalidData, refused.to_string())
    }
}

/// The wall clock as a note's times are written: `2026-10-15 14:02`.
#[must_use]
pub fn stamp() -> String {
    hydra_net::moment()
}

/// Who wrote a note, as the file keys it: `<instance>_<character>`; `None`
/// when either has nothing a key can hold.
#[must_use]
pub fn key_for(instance: &str, character: &str) -> Option<String> {
    key_of(instance, character).ok()
}

/// Who wrote a note: `<instance>_<character>`.
fn key_of(instance: &str, character: &str) -> Result<String, Refused> {
    let (instance, character) = (safe_component(instance), safe_component(character));
    if instance.is_empty() || character.is_empty() {
        return Err(Refused::Unnamed);
    }
    Ok(format!("{instance}_{character}"))
}

/// The character's name out of a key, for saying who wrote a note:
/// `prime_nisugi` is `nisugi`.
#[must_use]
pub fn character_of(key: &str) -> &str {
    key.split_once('_').map_or(key, |(_, character)| character)
}

/// The file as it stands; an empty one if there is none yet.
fn read(dir: &Path) -> Result<File, Refused> {
    let text = match std::fs::read_to_string(notes_path(dir)) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Ok(File {
                schema_version: SCHEMA_VERSION,
                ..File::default()
            });
        }
        Err(err) => return Err(Refused::Unreadable(err.to_string())),
    };
    let file: File =
        serde_json::from_str(&text).map_err(|err| Refused::Unreadable(err.to_string()))?;
    if file.schema_version > SCHEMA_VERSION {
        return Err(Refused::Newer(file.schema_version));
    }
    Ok(file)
}

/// Read the file afresh, change it, and write it back, with nobody else in
/// this process doing the same in between.
fn change<T>(dir: &Path, with: impl FnOnce(&mut File) -> Result<T, Refused>) -> io::Result<T> {
    let path = notes_path(dir);
    changing(&path, || {
        let mut file = read(dir)?;
        file.schema_version = SCHEMA_VERSION;
        let out = with(&mut file)?;
        save_json(dir, &path, &file)?;
        Ok(out)
    })
}

/// A note found: who wrote it, its name as written, and the note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// The writer's key, `prime_nisugi`.
    pub who: String,
    /// The name, as its writer spelled it.
    pub name: String,
    /// The note.
    pub note: Note,
}

/// Every note there is, as one character sees them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Notes {
    characters: BTreeMap<String, Named>,
}

/// What `character` on `instance` sees: every note, nobody's hidden.
///
/// # Errors
///
/// [`Refused`]: the caller must then save nothing.
pub fn load(dir: &Path) -> Result<Notes, Refused> {
    Ok(Notes {
        characters: read(dir)?.characters,
    })
}

impl Notes {
    /// Every note, by writer and then by name.
    pub fn all(&self) -> impl Iterator<Item = (&str, &str, &Note)> {
        self.characters.iter().flat_map(|(who, named)| {
            named
                .iter()
                .map(move |(name, note)| (who.as_str(), name.as_str(), note))
        })
    }

    /// The note `who` (a writer's key) wrote called `name`, as spelled.
    #[must_use]
    pub fn get(&self, who: &str, name: &str) -> Option<&Note> {
        self.characters.get(who)?.get(name)
    }

    /// The note called `name`: `character`'s own first, then anyone's,
    /// without regard to case.
    ///
    /// # Errors
    ///
    /// [`Refused::Unnamed`].
    pub fn find(
        &self,
        instance: &str,
        character: &str,
        name: &str,
    ) -> Result<Option<Found>, Refused> {
        let own = key_of(instance, character)?;
        let found = |who: &str| {
            self.characters.get(who).and_then(|named| {
                named
                    .iter()
                    .find(|(is, _)| is.eq_ignore_ascii_case(name))
                    .map(|(is, note)| Found {
                        who: who.to_owned(),
                        name: is.clone(),
                        note: note.clone(),
                    })
            })
        };
        Ok(found(&own).or_else(|| self.characters.keys().find_map(|who| found(who))))
    }

    /// Every line of every note holding `word`, without regard to case:
    /// the writer, the name, and the line.
    #[must_use]
    pub fn search(&self, word: &str) -> Vec<(String, String, String)> {
        let word = word.to_lowercase();
        self.all()
            .flat_map(|(who, name, note)| {
                note.text
                    .lines()
                    .filter(|line| line.to_lowercase().contains(&word))
                    .map(|line| (who.to_owned(), name.to_owned(), line.to_owned()))
                    .collect::<Vec<_>>()
            })
            .collect()
    }
}

/// Make the note `name` of `character`'s say `text`, in place of what it
/// said; `now` is the wall clock as a person reads it. The note as it is
/// then.
///
/// # Errors
///
/// The file cannot be read or written; it is then left as it was.
pub fn write(
    dir: &Path,
    (instance, character): (&str, &str),
    name: &str,
    text: &str,
    now: &str,
) -> io::Result<Note> {
    change(dir, |file| {
        let key = key_of(instance, character)?;
        let named = file.characters.entry(key).or_default();
        let name = named
            .keys()
            .find(|is| is.eq_ignore_ascii_case(name))
            .cloned()
            .unwrap_or_else(|| name.to_owned());
        let note = named.entry(name).or_insert_with(|| Note {
            made: now.to_owned(),
            ..Note::default()
        });
        text.clone_into(&mut note.text);
        // The whole note is new words: links clipped onto the old ones are
        // not theirs.
        note.links.clear();
        now.clone_into(&mut note.changed);
        Ok(note.clone())
    })
}

/// Add `line` to the end of `character`'s note `name`, making the note when
/// there is none. The note as it is then.
///
/// # Errors
///
/// As [`write()`].
pub fn add(
    dir: &Path,
    (instance, character): (&str, &str),
    name: &str,
    line: &str,
    now: &str,
) -> io::Result<Note> {
    change(dir, |file| {
        let key = key_of(instance, character)?;
        let named = file.characters.entry(key).or_default();
        let name = named
            .keys()
            .find(|is| is.eq_ignore_ascii_case(name))
            .cloned()
            .unwrap_or_else(|| name.to_owned());
        let note = named.entry(name).or_insert_with(|| Note {
            made: now.to_owned(),
            ..Note::default()
        });
        if !note.text.is_empty() {
            note.text.push('\n');
        }
        note.text.push_str(line);
        now.clone_into(&mut note.changed);
        Ok(note.clone())
    })
}

/// Add `clip`'s lines to the end of `character`'s note `name`, links kept,
/// making the note when there is none. The note as it is then.
///
/// # Errors
///
/// As [`write()`].
pub fn add_lines(
    dir: &Path,
    (instance, character): (&str, &str),
    name: &str,
    clip: &Clip,
    now: &str,
) -> io::Result<Note> {
    change(dir, |file| {
        let key = key_of(instance, character)?;
        let named = file.characters.entry(key).or_default();
        let name = named
            .keys()
            .find(|is| is.eq_ignore_ascii_case(name))
            .cloned()
            .unwrap_or_else(|| name.to_owned());
        let note = named.entry(name).or_insert_with(|| Note {
            made: now.to_owned(),
            ..Note::default()
        });
        // Each line's number is the newlines before it in the text written,
        // as `Note::clipped` counts them back: a blank line, ending what was
        // there or beginning the clip, keeps its place.
        let mut started = !note.text.is_empty();
        for line in &clip.lines {
            if started {
                note.text.push('\n');
            }
            started = true;
            let at = note.text.matches('\n').count();
            note.text.push_str(&line.text);
            if !line.links.is_empty() {
                note.links.insert(at, line.links.clone());
            }
        }
        now.clone_into(&mut note.changed);
        Ok(note.clone())
    })
}

/// Make the note `name` that `who` (a writer's key) wrote say `text` in
/// place of what it said, as the widget edits it: a line left as it was
/// keeps its links, a line changed loses them. The note as it is then;
/// `None` when `who` wrote no such note.
///
/// # Errors
///
/// As [`write()`].
pub fn rewrite(
    dir: &Path,
    who: &str,
    name: &str,
    text: &str,
    now: &str,
) -> io::Result<Option<Note>> {
    change(dir, |file| {
        let Some(note) = file
            .characters
            .get_mut(who)
            .and_then(|named| named.get_mut(name))
        else {
            return Ok(None);
        };
        let was: Vec<&str> = note.text.lines().collect();
        let links = std::mem::take(&mut note.links);
        for (at, line) in text.lines().enumerate() {
            if was.get(at) == Some(&line)
                && let Some(kept) = links.get(&at)
            {
                note.links.insert(at, kept.clone());
            }
        }
        text.clone_into(&mut note.text);
        now.clone_into(&mut note.changed);
        Ok(Some(note.clone()))
    })
}

/// Take out the note `name` that `who` (a writer's key) wrote: what was
/// taken; `None` when there was none.
///
/// # Errors
///
/// As [`write()`].
pub fn remove(dir: &Path, who: &str, name: &str) -> io::Result<Option<Note>> {
    change(dir, |file| {
        let Some(named) = file.characters.get_mut(who) else {
            return Ok(None);
        };
        let taken = named.remove(name);
        if named.is_empty() {
            file.characters.remove(who);
        }
        Ok(taken)
    })
}

/// Take the note `name` out: `character`'s own first, then anyone's. What
/// was taken, to say back; `None` when there was none.
///
/// # Errors
///
/// As [`write()`].
pub fn forget(
    dir: &Path,
    (instance, character): (&str, &str),
    name: &str,
) -> io::Result<Option<Found>> {
    change(dir, |file| {
        let own = key_of(instance, character)?;
        let keys: Vec<String> = std::iter::once(own.clone())
            .chain(file.characters.keys().filter(|who| **who != own).cloned())
            .collect();
        for who in keys {
            let Some(named) = file.characters.get_mut(&who) else {
                continue;
            };
            let Some(is) = named
                .keys()
                .find(|is| is.eq_ignore_ascii_case(name))
                .cloned()
            else {
                continue;
            };
            let note = named.remove(&is).unwrap_or_default();
            if named.is_empty() {
                file.characters.remove(&who);
            }
            return Ok(Some(Found {
                who,
                name: is,
                note,
            }));
        }
        Ok(None)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hydra-notes-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a test folder");
        dir
    }

    const NISUGI: (&str, &str) = ("Prime", "Nisugi");
    const ZOLETA: (&str, &str) = ("Prime", "Zoleta");

    fn command(from: usize, to: usize, command: &str) -> LogLink {
        LogLink {
            from,
            to,
            does: Does::Command {
                command: command.to_owned(),
            },
        }
    }

    /// Each clipped line's links come back on that line: after a note
    /// ending in a blank line, and in a clip beginning with one.
    #[test]
    fn clipped_links_stay_on_their_lines_around_blank_ones() {
        let dir = dir("blank-lines");
        write(&dir, NISUGI, "town", "heading\n", "now").expect("written");
        let sign = Clip {
            lines: vec![Clipped {
                text: "sign".to_owned(),
                links: vec![command(0, 4, "read sign")],
            }],
        };
        let note = add_lines(&dir, NISUGI, "town", &sign, "later").expect("clipped");
        let lines = note.clipped();
        let signed = lines
            .iter()
            .find(|line| line.text == "sign")
            .expect("the sign's line");
        assert_eq!(signed.links.len(), 1, "{lines:?}");
        assert!(
            lines
                .iter()
                .filter(|line| line.text.is_empty())
                .all(|line| line.links.is_empty())
        );
        let opening = Clip {
            lines: vec![
                Clipped::default(),
                Clipped {
                    text: "a door".to_owned(),
                    links: vec![command(2, 6, "go door")],
                },
            ],
        };
        let note = add_lines(&dir, NISUGI, "room", &opening, "now").expect("clipped");
        let lines = note.clipped();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].text.is_empty() && lines[0].links.is_empty());
        assert_eq!(
            (lines[1].text.as_str(), lines[1].links.len()),
            ("a door", 1)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A note written over takes none of the old one's links; a link that
    /// does not fall on its line's characters is never handed out.
    #[test]
    fn a_note_written_over_loses_its_links_and_a_link_never_cuts_a_character() {
        let dir = dir("relinked");
        let clip = Clip {
            lines: vec![Clipped {
                text: "a sign".to_owned(),
                links: vec![command(2, 6, "read sign")],
            }],
        };
        let clipped = add_lines(&dir, NISUGI, "town", &clip, "now").expect("clipped");
        assert_eq!(clipped.clipped()[0].links.len(), 1);
        let written = write(&dir, NISUGI, "town", "a hello", "later").expect("written");
        assert!(written.links.is_empty(), "{:?}", written.links);
        assert!(written.clipped()[0].links.is_empty());
        // A link left where the words changed under it: not handed out.
        let note = Note {
            text: "\u{e9}t\u{e9}".to_owned(),
            links: BTreeMap::from([(0, vec![command(1, 3, "split"), command(0, 2, "whole")])]),
            ..Note::default()
        };
        let links = &note.clipped()[0].links;
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].from, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A note written is read by everyone, filed under its writer; a name is
    /// the writer's own first; a line added keeps the making time.
    #[test]
    fn a_note_is_everyones_to_read_and_filed_under_its_writer() {
        let dir = dir("shared");
        assert_eq!(load(&dir), Ok(Notes::default()));
        write(
            &dir,
            NISUGI,
            "bounty",
            "troll skins to Icemule",
            "2026-10-15 14:02",
        )
        .expect("w");
        let same = write(
            &dir,
            ZOLETA,
            "Bounty",
            "herbs for Ravelin",
            "2026-10-15 14:03",
        )
        .expect("w");
        assert_eq!(same.made, "2026-10-15 14:03");
        let notes = load(&dir).expect("loads");
        assert_eq!(notes.all().count(), 2);
        let nisugis = notes
            .find("Prime", "Nisugi", "BOUNTY")
            .expect("named")
            .expect("found");
        assert_eq!(
            (nisugis.who.as_str(), nisugis.note.text.as_str()),
            ("prime_nisugi", "troll skins to Icemule")
        );
        let dicates = notes
            .find("Prime", "Dicate", "bounty")
            .expect("named")
            .expect("found");
        assert_eq!(dicates.who, "prime_nisugi", "anyone's, the first by key");
        assert_eq!(character_of(&dicates.who), "nisugi");
        let added = add(&dir, NISUGI, "bounty", "12 of them", "2026-10-15 14:10").expect("a");
        assert_eq!(added.text, "troll skins to Icemule\n12 of them");
        assert_eq!(
            (added.made.as_str(), added.changed.as_str()),
            ("2026-10-15 14:02", "2026-10-15 14:10")
        );
        let found = notes.search("ICEMULE");
        assert_eq!(
            found,
            vec![(
                "prime_nisugi".to_owned(),
                "bounty".to_owned(),
                "troll skins to Icemule".to_owned()
            )]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Forgetting takes the writer's own first, says what it took, and
    /// leaves no empty writer behind.
    #[test]
    fn forgetting_takes_the_own_note_first_and_says_what_went() {
        let dir = dir("forget");
        write(
            &dir,
            NISUGI,
            "shop",
            "Drafix, Icemule 84",
            "2026-10-15 14:02",
        )
        .expect("w");
        write(&dir, ZOLETA, "shop", "a gemshop", "2026-10-15 14:03").expect("w");
        let gone = forget(&dir, ZOLETA, "SHOP").expect("f").expect("found");
        assert_eq!(
            (gone.who.as_str(), gone.note.text.as_str()),
            ("prime_zoleta", "a gemshop")
        );
        let gone = forget(&dir, ZOLETA, "shop").expect("f").expect("found");
        assert_eq!(gone.who, "prime_nisugi", "then anyone's");
        assert_eq!(forget(&dir, ZOLETA, "shop").expect("f"), None);
        assert_eq!(load(&dir).expect("loads"), Notes::default());
        assert!(
            !std::fs::read_to_string(notes_path(&dir))
                .expect("read")
                .contains("prime_")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Lines clipped keep their links, numbered from the line they land
    /// on; the room clips as its title, description, things and exits.
    #[test]
    fn clipped_lines_keep_their_links_by_line() {
        let dir = dir("clip");
        write(&dir, NISUGI, "shop", "Drafix sells:", "now").expect("w");
        let clip = Clip {
            lines: vec![
                Clipped {
                    text: "a blue crystal".to_owned(),
                    links: vec![LogLink {
                        from: 2,
                        to: 14,
                        does: Does::Object {
                            exist: "5".to_owned(),
                            noun: "crystal".to_owned(),
                            coord: None,
                        },
                    }],
                },
                Clipped {
                    text: "and nothing else".to_owned(),
                    links: Vec::new(),
                },
            ],
        };
        let note = add_lines(&dir, NISUGI, "shop", &clip, "later").expect("added");
        assert_eq!(note.text, "Drafix sells:\na blue crystal\nand nothing else");
        assert_eq!(note.links.keys().copied().collect::<Vec<_>>(), [1]);
        let lines = note.clipped();
        assert_eq!(lines[1].links.len(), 1);
        assert!(lines[0].links.is_empty() && lines[2].links.is_empty());
        let again = load(&dir).expect("loads");
        let found = again
            .find("Prime", "Nisugi", "shop")
            .expect("n")
            .expect("f");
        assert_eq!(found.note, note, "the links are in the file");

        let mut room = hydra_model::state::room::Room::default();
        room.title = Some("[Icemule Trace, Bank]".to_owned());
        room.exits = Some(vec!["out".to_owned()]);
        room.objects.push(hydra_model::state::room::RoomItem {
            id: "7".to_owned(),
            noun: "sign".to_owned(),
            text: "large sign".to_owned(),
            before: None,
            after: None,
            status: None,
        });
        let clip = Clip::of_room(&room);
        let texts: Vec<&str> = clip.lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "[Icemule Trace, Bank]",
                "You also see a large sign.",
                "Obvious exits: out"
            ]
        );
        let link = &clip.lines[1].links[0];
        assert_eq!(&clip.lines[1].text[link.from..link.to], "large sign");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Rewritten from the widget, a line left alone keeps its links and a
    /// line changed loses them; a writer's note is got and removed by key.
    #[test]
    fn a_rewrite_keeps_the_links_of_lines_left_alone() {
        let dir = dir("rewrite");
        let clip = Clip {
            lines: vec![
                Clipped {
                    text: "a blue crystal".to_owned(),
                    links: vec![LogLink {
                        from: 2,
                        to: 14,
                        does: Does::Command {
                            command: "look crystal".to_owned(),
                        },
                    }],
                },
                Clipped {
                    text: "a red gem".to_owned(),
                    links: vec![LogLink {
                        from: 2,
                        to: 9,
                        does: Does::Command {
                            command: "look gem".to_owned(),
                        },
                    }],
                },
            ],
        };
        add_lines(&dir, NISUGI, "shop", &clip, "now").expect("added");
        let key = key_for("Prime", "Nisugi").expect("a key");
        assert!(load(&dir).expect("loads").get(&key, "shop").is_some());
        let note = rewrite(
            &dir,
            &key,
            "shop",
            "a blue crystal\na RED gem\nmore",
            "later",
        )
        .expect("rewritten")
        .expect("there");
        assert_eq!(note.links.keys().copied().collect::<Vec<_>>(), [0]);
        assert_eq!(note.changed, "later");
        assert_eq!(
            rewrite(&dir, &key, "nothing", "x", "later").expect("ok"),
            None
        );
        assert!(remove(&dir, &key, "shop").expect("removed").is_some());
        assert_eq!(remove(&dir, &key, "shop").expect("ok"), None);
        assert_eq!(load(&dir).expect("loads"), Notes::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file that cannot be read, or a newer one, is refused and left alone.
    #[test]
    fn a_file_that_cannot_be_trusted_is_left_alone() {
        let dir = dir("refused");
        std::fs::write(notes_path(&dir), "{ not json").expect("written");
        assert!(matches!(load(&dir), Err(Refused::Unreadable(_))));
        assert!(write(&dir, NISUGI, "x", "y", "now").is_err());
        assert_eq!(
            std::fs::read_to_string(notes_path(&dir)).expect("read"),
            "{ not json"
        );
        std::fs::write(notes_path(&dir), r#"{"schema_version":9,"characters":{}}"#)
            .expect("written");
        assert_eq!(load(&dir), Err(Refused::Newer(9)));
        assert!(write(&dir, ("", "Nisugi"), "x", "y", "now").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
