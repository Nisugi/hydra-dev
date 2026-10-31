//! Aliases: a short trigger typed in place of one or more commands.
//!
//! `aliases.json` in the data folder keeps them: everyone's, then each
//! character's own, each a trigger and its target:
//!
//! ```json
//! { "global": { "ls": "look" },
//!   "characters": { "Prime_Ashryn": { "zap": "prep 901\\rcast \\?" } } }
//! ```
//!
//! **A line expands** when it starts with a trigger, capitals aside, and
//! the trigger is followed by a space or the end of the line; what follows
//! it, its leading spaces dropped, is *the rest*. The character's own are
//! tried before everyone's, and of those that fit, the longest trigger is
//! the one meant: `go n` over `go`.
//!
//! **The target** is commands and waits, as a key macro's
//! ([`crate::steps`]): a comma, or `\r` written as the two characters,
//! between two commands, a piece `s1.5` a wait of a second and a half, `rt`
//! and `ct` the clock's. `\?` is the rest:
//!
//! - no rest: each `\?` is dropped;
//! - a target with a `\?`: each is the rest; a command `;e… "\?"`, run by
//!   the player's Lich, takes it as a quoted string;
//! - a target with `\1`, `\2`...: each is that word of the rest, or nothing
//!   when fewer words were typed; `\?` beside them is still the whole rest;
//! - a target of one command and no `\?`: the rest goes after it, `ls in
//!   bag` as `look in bag`;
//! - a target of several and no `\?`: the rest has nowhere to go, and is
//!   said to be dropped ([`Expanded::dropped`]).
//!
//! What an alias makes is sent as typed, and is never expanded again, so no
//! alias can loop.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::steps::{self, Step};

/// The file's name in the data folder.
pub const FILE: &str = "aliases.json";

/// The rest of the line, as a target writes it.
const REST: &str = "\\?";

/// Two commands' break, as a target writes it.
const BREAK: &str = "\\r";

/// Whose an alias is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose<'a> {
    /// Everyone's.
    Everyone,
    /// One character's, by its key ([`character`]).
    Own(&'a str),
}

/// A character's key in the file: `<instance>_<name>`, as its other files
/// are named.
#[must_use]
pub fn character(instance: &str, name: &str) -> String {
    format!("{instance}_{name}")
}

/// Every alias, everyone's and each character's.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AliasFile {
    /// Everyone's: trigger, target.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub global: BTreeMap<String, String>,
    /// Each character's own, by its key.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub characters: BTreeMap<String, BTreeMap<String, String>>,
}

/// What a line expands to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expanded {
    /// The trigger, as kept.
    pub trigger: String,
    /// Its commands and waits, in order.
    pub steps: Vec<Step>,
    /// The rest of the line, when the target had nowhere to put it.
    pub dropped: Option<String>,
}

impl AliasFile {
    /// The file in the data folder `dir`; none there, no aliases.
    ///
    /// # Errors
    ///
    /// It is there and does not read.
    pub fn load(dir: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(dir.join(FILE)) {
            Ok(text) => serde_json::from_str(&text).map_err(|why| format!("{FILE}: {why}")),
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(why) => Err(format!("{FILE} cannot be read: {why}")),
        }
    }

    /// The aliases `whose` names.
    #[must_use]
    pub fn of(&self, whose: Whose<'_>) -> Option<&BTreeMap<String, String>> {
        match whose {
            Whose::Everyone => Some(&self.global),
            Whose::Own(key) => self.characters.get(key),
        }
    }

    fn of_mut(&mut self, whose: Whose<'_>) -> &mut BTreeMap<String, String> {
        match whose {
            Whose::Everyone => &mut self.global,
            Whose::Own(key) => self.characters.entry(key.to_owned()).or_default(),
        }
    }

    /// Keep `trigger` as `target` for `whose`, in place of one of the same
    /// trigger, capitals aside, which keeps its own spelling. The target it
    /// had, when it had one.
    ///
    /// # Errors
    ///
    /// No trigger, a trigger with `=` in it, or a target that cannot be
    /// sent.
    pub fn put(
        &mut self,
        whose: Whose<'_>,
        trigger: &str,
        target: &str,
    ) -> Result<Option<String>, String> {
        let trigger = trigger.trim();
        let target = target.trim();
        if trigger.is_empty() {
            return Err("an alias needs a trigger".to_owned());
        }
        if trigger.contains('=') {
            return Err("a trigger cannot hold `=`".to_owned());
        }
        steps::steps(&target.replace(BREAK, "\r")).map_err(|why| format!("its target: {why}"))?;
        let aliases = self.of_mut(whose);
        let kept = named(aliases, trigger).unwrap_or(trigger).to_owned();
        Ok(aliases.insert(kept, target.to_owned()))
    }

    /// Take `trigger` away from `whose`, capitals aside: its spelling and
    /// target, when there was one.
    pub fn remove(&mut self, whose: Whose<'_>, trigger: &str) -> Option<(String, String)> {
        let aliases = self.of_mut(whose);
        let kept = named(aliases, trigger.trim())?.to_owned();
        let target = aliases.remove(&kept)?;
        if let Whose::Own(key) = whose
            && self.characters.get(key).is_some_and(BTreeMap::is_empty)
        {
            self.characters.remove(key);
        }
        Some((kept, target))
    }

    /// What `line`, typed on the character keyed `character`, expands to;
    /// `None` when no alias fits it.
    ///
    /// # Errors
    ///
    /// The alias that fits cannot be sent: a wait too long, or nothing left
    /// to send.
    #[must_use]
    pub fn expand(&self, character: Option<&str>, line: &str) -> Option<Result<Expanded, String>> {
        let own = character.and_then(|key| self.characters.get(key));
        let (trigger, target, rest) = own
            .and_then(|aliases| fitting(aliases, line))
            .or_else(|| fitting(&self.global, line))?;
        Some(
            expanded(target, rest)
                .map(|(steps, dropped)| Expanded {
                    trigger: trigger.to_owned(),
                    steps,
                    dropped,
                })
                .map_err(|why| format!("The alias {trigger}: {why}")),
        )
    }
}

impl AliasFile {
    /// The triggers the character keyed `character` has, its own and
    /// everyone's, that are `symbol` and then one of `words`, capitals
    /// aside: aliases that run where Hydra's command of that word would.
    #[must_use]
    pub fn clashes(&self, character: &str, symbol: char, words: &[String]) -> Vec<String> {
        let own = self
            .characters
            .get(character)
            .into_iter()
            .flat_map(BTreeMap::keys);
        own.chain(self.global.keys())
            .filter(|trigger| {
                trigger.strip_prefix(symbol).is_some_and(|word| {
                    words
                        .iter()
                        .any(|command| command.eq_ignore_ascii_case(word))
                })
            })
            .cloned()
            .collect()
    }
}

/// The trigger of `aliases` that is `trigger`, capitals aside.
fn named<'a>(aliases: &'a BTreeMap<String, String>, trigger: &str) -> Option<&'a str> {
    aliases
        .keys()
        .find(|have| have.eq_ignore_ascii_case(trigger))
        .map(String::as_str)
}

/// The longest trigger of `aliases` that `line` starts with, followed by a
/// space or the end: it, its target, and the rest of the line.
fn fitting<'a>(
    aliases: &'a BTreeMap<String, String>,
    line: &'a str,
) -> Option<(&'a str, &'a str, &'a str)> {
    aliases
        .iter()
        .filter_map(|(trigger, target)| {
            let head = line.get(..trigger.len())?;
            let after = &line[trigger.len()..];
            (head.eq_ignore_ascii_case(trigger)
                && after.chars().next().is_none_or(char::is_whitespace))
            .then(|| (trigger.as_str(), target.as_str(), after.trim_start()))
        })
        .max_by_key(|(trigger, ..)| trigger.len())
}

/// `target`'s steps with `rest` put where it says; and the rest, when it
/// had nowhere to go.
fn expanded(target: &str, rest: &str) -> Result<(Vec<Step>, Option<String>), String> {
    let mut pieces: Vec<String> = steps::pieces(&target.replace(BREAK, "\r"))
        .into_iter()
        .map(|piece| piece.replace(',', "\\,"))
        .collect();
    let mut dropped = None;
    let words: Vec<&str> = rest.split_whitespace().collect();
    let takes_words = pieces.iter().any(|piece| has_word_mark(piece));
    if takes_words {
        for piece in &mut pieces {
            *piece = with_words(piece, &words);
        }
    }
    if rest.is_empty() {
        for piece in &mut pieces {
            *piece = piece.replace(REST, "");
        }
    } else if pieces.iter().any(|piece| piece.contains(REST)) {
        for piece in &mut pieces {
            *piece = if piece.trim_start().starts_with(";e") && piece.contains("\"\\?\"") {
                piece.replace("\"\\?\"", &quoted(rest))
            } else {
                piece.replace(REST, rest)
            };
        }
    } else if takes_words {
        // The words went where the marks are.
    } else {
        let commands: Vec<usize> = pieces
            .iter()
            .enumerate()
            .filter(|(_, piece)| {
                steps::steps(piece).is_ok_and(|steps| steps.iter().any(Step::sends))
            })
            .map(|(at, _)| at)
            .collect();
        match commands.as_slice() {
            [only] => {
                let piece = &mut pieces[*only];
                *piece = format!("{} {rest}", piece.trim_end());
            }
            _ => dropped = Some(rest.to_owned()),
        }
    }
    let steps = steps::steps(&pieces.join("\r"))?;
    Ok((steps, dropped))
}

/// Whether `piece` holds a word mark, `\1` to `\9`.
fn has_word_mark(piece: &str) -> bool {
    piece
        .match_indices('\\')
        .any(|(at, _)| piece[at + 1..].starts_with(|c: char| c.is_ascii_digit() && c != '0'))
}

/// `piece` with each word mark `\N` as the Nth of `words`, or nothing when
/// fewer were typed.
fn with_words(piece: &str, words: &[&str]) -> String {
    let mut out = String::with_capacity(piece.len());
    let mut letters = piece.chars().peekable();
    while let Some(letter) = letters.next() {
        if letter == '\\'
            && let Some(digit) = letters.peek().copied()
            && digit.is_ascii_digit()
            && digit != '0'
        {
            letters.next();
            let at = usize::from(digit as u8 - b'1');
            out.push_str(words.get(at).copied().unwrap_or_default());
            continue;
        }
        out.push(letter);
    }
    out
}

/// `text` as a quoted string Lich's Ruby reads back as `text`.
fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '#' if matches!(letters.peek(), Some('{' | '$' | '@')) => out.push_str("\\#"),
            letter => out.push(letter),
        }
    }
    out.push('"');
    out
}

/// One character's aliases, as its session expands what is typed: the file
/// read again whenever its modified time moves, so a change by hand or by
/// `.alias` holds from the next line.
#[derive(Debug)]
pub struct Aliases {
    dir: PathBuf,
    character: String,
    read: Mutex<Read>,
}

/// The file as last read.
#[derive(Debug, Default)]
struct Read {
    /// When it was modified, as last looked; `None`, not there.
    modified: Option<SystemTime>,
    /// It has been looked at.
    looked: bool,
    file: Arc<AliasFile>,
    /// Why it did not read, until said.
    problem: Option<String>,
}

impl Aliases {
    /// The aliases of the character keyed `character` ([`character`]),
    /// from the data folder `dir`.
    #[must_use]
    pub fn new(dir: PathBuf, character: String) -> Self {
        Self {
            dir,
            character,
            read: Mutex::default(),
        }
    }

    /// The aliases of the character `name` on the game `game_code`, from the
    /// data folder `dir`; `None` for a game Hydra does not know.
    #[must_use]
    pub fn for_character(dir: PathBuf, game_code: &str, name: &str) -> Option<Self> {
        let instance = hydra_net::instance(game_code)?;
        Some(Self::new(dir, character(instance, name)))
    }

    /// What `line` expands to; `None` when no alias fits. A file that does
    /// not read has no aliases until it does.
    #[must_use]
    pub fn expand(&self, line: &str) -> Option<Result<Expanded, String>> {
        self.fresh().expand(Some(&self.character), line)
    }

    /// Whether an alias fits `line`, whether or not it can be sent.
    #[must_use]
    pub fn fits(&self, line: &str) -> bool {
        self.expand(line).is_some()
    }

    /// The file as it now reads.
    #[must_use]
    pub fn file(&self) -> Arc<AliasFile> {
        self.fresh()
    }

    /// Why the file did not read, once.
    pub fn problem(&self) -> Option<String> {
        self.read
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .problem
            .take()
    }

    /// The file, read again when it changed.
    fn fresh(&self) -> Arc<AliasFile> {
        let modified = std::fs::metadata(self.dir.join(FILE))
            .and_then(|meta| meta.modified())
            .ok();
        let mut read = self.read.lock().unwrap_or_else(PoisonError::into_inner);
        if !read.looked || read.modified != modified {
            read.looked = true;
            read.modified = modified;
            match AliasFile::load(&self.dir) {
                Ok(file) => {
                    read.file = Arc::new(file);
                    read.problem = None;
                }
                Err(why) => {
                    read.file = Arc::default();
                    read.problem = Some(format!("No aliases while {why}"));
                }
            }
        }
        Arc::clone(&read.file)
    }
}

/// Change the file in the data folder `dir` by `change`, and write it,
/// with its lock held, so two changes at once both land. What `change` said.
///
/// # Errors
///
/// The file does not read, `change` refused, or it was not written; the
/// file is as it was. A file that does not read is never written over.
pub fn change<T>(
    dir: &Path,
    change: impl FnOnce(&mut AliasFile) -> Result<T, String>,
) -> Result<T, String> {
    let path = dir.join(FILE);
    crate::store::changing(&path, || {
        let mut file = AliasFile::load(dir)?;
        let said = change(&mut file)?;
        crate::store::save_json(dir, &path, &file)
            .map_err(|why| format!("{FILE} was not written: {why}"))?;
        Ok(said)
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    const ME: &str = "Prime_Ashryn";

    fn file(global: &[(&str, &str)], own: &[(&str, &str)]) -> AliasFile {
        let mut file = AliasFile::default();
        for (trigger, target) in global {
            file.put(Whose::Everyone, trigger, target).unwrap();
        }
        for (trigger, target) in own {
            file.put(Whose::Own(ME), trigger, target).unwrap();
        }
        file
    }

    /// The commands and waits `line` expands to, and what was dropped.
    fn sent(file: &AliasFile, line: &str) -> Option<(Vec<String>, Option<String>)> {
        let expanded = file.expand(Some(ME), line)?.unwrap();
        let steps = expanded
            .steps
            .iter()
            .map(|step| match step {
                Step::Line(line) => line.clone(),
                Step::Wait(wait) => format!("wait {}ms", wait.as_millis()),
                other => steps::said(std::slice::from_ref(other)),
            })
            .collect();
        Some((steps, expanded.dropped))
    }

    fn lines(file: &AliasFile, line: &str) -> Vec<String> {
        sent(file, line).map(|(steps, _)| steps).unwrap_or_default()
    }

    #[test]
    fn a_dotted_trigger_fits_only_with_its_dot() {
        let aliases = file(&[(".s", "stance offensive")], &[]);
        assert_eq!(lines(&aliases, ".s"), ["stance offensive"]);
        assert_eq!(sent(&aliases, "s"), None, "south is the game's");
    }

    #[test]
    fn a_dotted_trigger_named_like_a_command_clashes() {
        let aliases = file(
            &[(".Go2", "say hi"), ("go2", "say bare")],
            &[(".loot", "look")],
        );
        let words = ["go2".to_owned(), "loot".to_owned(), "help".to_owned()];
        let mut clashes = aliases.clashes(ME, '.', &words);
        clashes.sort();
        assert_eq!(clashes, [".Go2", ".loot"]);
        assert!(aliases.clashes("Prime_Other", '.', &words) == [".Go2"]);
        assert!(aliases.clashes(ME, ';', &words).is_empty());
    }

    #[test]
    fn a_trigger_fits_as_a_word_capitals_aside() {
        let aliases = file(&[("ls", "look")], &[]);
        assert_eq!(lines(&aliases, "ls"), ["look"]);
        assert_eq!(lines(&aliases, "LS in bag"), ["look in bag"]);
        assert_eq!(sent(&aliases, "lsx"), None, "not a word of its own");
        assert_eq!(sent(&aliases, "look"), None);
        assert_eq!(sent(&aliases, " ls"), None, "it starts the line");
    }

    #[test]
    fn the_longest_fits_and_a_characters_own_before_everyones() {
        let aliases = file(
            &[("go", "go2 \\?"), ("go n", "north"), ("ls", "look")],
            &[("ls", "look in my backpack")],
        );
        assert_eq!(lines(&aliases, "go n"), ["north"]);
        assert_eq!(lines(&aliases, "go bank"), ["go2 bank"]);
        assert_eq!(lines(&aliases, "ls"), ["look in my backpack"]);
        let elsewhere = aliases.expand(Some("Prime_Other"), "ls").unwrap().unwrap();
        assert_eq!(elsewhere.steps, [Step::Line("look".to_owned())]);
        assert_eq!(aliases.expand(None, "ls").unwrap().unwrap().steps.len(), 1);
    }

    #[test]
    fn several_commands_and_waits() {
        let aliases = file(
            &[(
                "hit",
                "stance offensive\\rs1.5\\rattack\\r\\rstance defensive",
            )],
            &[],
        );
        assert_eq!(
            lines(&aliases, "hit"),
            [
                "stance offensive",
                "wait 1500ms",
                "attack",
                "stance defensive"
            ]
        );
        assert_eq!(
            file(&[], &[]).put(Whose::Everyone, "slow", "look\\rs90"),
            Err("its target: `s90` waits from a moment to 60 seconds".to_owned()),
            "refused as kept"
        );
        let mut hand = AliasFile::default();
        hand.global
            .insert("slow".to_owned(), "look\\rs90".to_owned());
        assert!(
            hand.expand(None, "slow").unwrap().is_err(),
            "and as written by hand"
        );
        assert_eq!(
            file(&[("w", "s2\\rlook")], &[])
                .expand(None, "w")
                .unwrap()
                .unwrap()
                .steps[0],
            Step::Wait(Duration::from_secs(2))
        );
    }

    #[test]
    fn the_words_typed_go_by_number() {
        let aliases = file(&[], &[("s", "get \\1 from my \\2\\rsell \\1\\rstow all")]);
        assert_eq!(
            sent(&aliases, "s sword back"),
            Some((
                vec![
                    "get sword from my back".to_owned(),
                    "sell sword".to_owned(),
                    "stow all".to_owned()
                ],
                None
            ))
        );
        // Fewer words than marks: the missing one is nothing.
        assert_eq!(
            sent(&aliases, "s sword"),
            Some((
                vec![
                    "get sword from my".to_owned(),
                    "sell sword".to_owned(),
                    "stow all".to_owned()
                ],
                None
            ))
        );
        let both = file(&[], &[("w", "whisper \\1 \\?")]);
        assert_eq!(
            sent(&both, "w zoleta hello there"),
            Some((vec!["whisper zoleta zoleta hello there".to_owned()], None))
        );
    }

    #[test]
    fn the_rest_goes_where_the_target_says() {
        let aliases = file(
            &[
                ("zap", "prep 901\\rcast \\?"),
                ("ls", "look"),
                ("both", "look\\rinv"),
                ("eq", ";eq cast(901, \"\\?\")"),
            ],
            &[],
        );
        assert_eq!(lines(&aliases, "zap kobold"), ["prep 901", "cast kobold"]);
        assert_eq!(
            lines(&aliases, "zap"),
            ["prep 901", "cast"],
            "no rest, no \\?"
        );
        assert_eq!(lines(&aliases, "ls  in bag"), ["look in bag"]);
        assert_eq!(
            sent(&aliases, "both now"),
            Some((
                vec!["look".to_owned(), "inv".to_owned()],
                Some("now".to_owned())
            )),
            "nowhere to put it: said to be dropped"
        );
        assert_eq!(lines(&aliases, "both"), ["look", "inv"]);
        assert_eq!(
            lines(&aliases, "eq a \"big\" #{rat}"),
            [r#";eq cast(901, "a \"big\" \#{rat}")"#]
        );
        // One command and a wait: the rest goes after the command.
        let waits = file(&[("later", "s1\\rlook")], &[]);
        assert_eq!(lines(&waits, "later at me"), ["wait 1000ms", "look at me"]);
    }

    #[test]
    fn put_and_remove_keep_one_trigger_capitals_aside() {
        let mut aliases = AliasFile::default();
        assert_eq!(aliases.put(Whose::Own(ME), "Zap", "cast"), Ok(None));
        assert_eq!(
            aliases.put(Whose::Own(ME), "zap", "cast at \\?"),
            Ok(Some("cast".to_owned()))
        );
        assert_eq!(
            aliases
                .of(Whose::Own(ME))
                .map(|own| own.keys().collect::<Vec<_>>()),
            Some(vec![&"Zap".to_owned()]),
            "its own spelling kept"
        );
        assert!(aliases.put(Whose::Everyone, " ", "look").is_err());
        assert!(aliases.put(Whose::Everyone, "a=b", "look").is_err());
        assert!(
            aliases.put(Whose::Everyone, "x", "s1").is_err(),
            "sends nothing"
        );
        assert_eq!(
            aliases.remove(Whose::Own(ME), "ZAP"),
            Some(("Zap".to_owned(), "cast at \\?".to_owned()))
        );
        assert!(aliases.characters.is_empty(), "an empty list is not kept");
        assert_eq!(aliases.remove(Whose::Everyone, "zap"), None);
    }

    #[test]
    fn a_change_is_written_and_a_broken_file_never_written_over() {
        let dir = std::env::temp_dir().join(format!("hydra-alias-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(AliasFile::load(&dir), Ok(AliasFile::default()), "none yet");
        change(&dir, |file| file.put(Whose::Everyone, "ls", "look")).unwrap();
        change(&dir, |file| file.put(Whose::Own(ME), "zap", "cast \\?")).unwrap();
        let kept = AliasFile::load(&dir).unwrap();
        assert_eq!(kept.global["ls"], "look");
        assert_eq!(kept.characters[ME]["zap"], "cast \\?");
        std::fs::write(dir.join(FILE), "{ nonsense").unwrap();
        assert!(change(&dir, |file| file.put(Whose::Everyone, "x", "look")).is_err());
        assert_eq!(
            std::fs::read_to_string(dir.join(FILE)).unwrap(),
            "{ nonsense"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
