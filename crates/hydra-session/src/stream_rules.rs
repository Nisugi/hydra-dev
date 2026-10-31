//! Stream rules: which stream a line of the game's belongs to, as the player
//! sorts them, beside the one the game sent it to. One list for every
//! character, [`FILE`] in the data folder; the first rule that matches a
//! line sorts it.
//!
//! A rule matches a line by its words or a regular expression, and by what
//! Hydra knows of it: that it came in a chunk the combat reader found
//! fighting in, that the reader marked it (a flare, a status landing on the
//! character, a killing blow), or that the bestiary knows it as one of a
//! creature's messages of the kinds named (its idle flavour, its arrival,
//! its death...). A rule that names a stream looks only at the lines the
//! game sent there. Every condition a rule gives must hold.
//!
//! A line a rule matches is logged under its stream after the one the game
//! sent it to, `main/ambients`: where it came from, and where the player
//! put it. The windows are told it too ([`crate::Event::Sorted`]): it goes
//! to its stream's windows, and leaves the stream the game sent it to unless
//! the rule copies it.
//!
//! With no file, the rules are [`Rules::default`]: the two built in, every
//! main line of a chunk with fighting in it to `combat`, and every main line
//! of a chunk with a search or a skin in it to `loot`, each kept in main
//! too. A file is the whole list: the built-in rules are in it to edit, or
//! not. A file read before the loot rule was built in is given it once
//! ([`Rules::parse`]).
//!
//! A rule can be made from a line the player points at ([`Rule::like`]):
//! its words as they are, with the names in it and its numbers loosened, so
//! it takes the lines like it.
//!
//! A command goes with its chunk to the stream of the rule that takes
//! fights ([`Rules::command`]): a script's attack, by its first word
//! ([`FIGHT_COMMANDS`]), when the chunk it went out in had fighting in it;
//! a stance or a target, whoever sent it ([`SETUP_COMMANDS`]), while a
//! hostile creature is in the room, and the chunk it went out in with it.
//! The player's own attacks stay where they were typed. A search or a skin,
//! whoever sent it ([`LOOT_COMMANDS`]), goes with its chunk to the rule
//! that takes loot. A command is logged as it was sent, whatever its
//! stream.
//!
//! The log's past lines are sorted again as they are read back
//! ([`Compiled::sort_past`]): a line written before a rule that takes it was
//! made is shown in its stream, though its file says otherwise.

use std::ops::Range;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use hydra_model::state::combat::{ChunkFacts, Fact};
use hydra_model::state::creature::{self, MessageKind};
use serde::{Deserialize, Serialize};

use crate::player_log::{Does, LogLink};

/// The rules' file, in the data folder.
pub const FILE: &str = "stream_rules.toml";

/// The stream the built-in rule sorts fighting into.
pub const COMBAT: &str = "combat";

/// The stream the built-in rule sorts searches and skins into.
pub const LOOT: &str = "loot";

/// One rule: what lines it matches, and the stream it puts them in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each a condition or a choice of its own, as the file writes it"
)]
pub struct Rule {
    /// What the player calls it.
    pub name: String,
    /// Words the line holds, whatever their case; `|` between words any of
    /// which will do.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// A regular expression the line matches, as written: case matters
    /// unless it says `(?i)`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regex: Option<String>,
    /// Only the lines the game sent to this stream: `main`, `thoughts`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// Only the lines of a chunk the combat reader found fighting in.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fighting: bool,
    /// Only the lines of a chunk the loot reader found a creature searched
    /// or skinned in.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub looting: bool,
    /// Only the lines the combat reader marked: a flare, a status landing
    /// on the character, a killing blow.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub marked: bool,
    /// Only a creature's messages of these kinds, as the bestiary has them:
    /// `ambient`, `arrival`, `death`, `flee`, `spell_prep`...
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub creature: Vec<String>,
    /// The stream it puts them in: one the game sends, or one of the
    /// player's own.
    pub to: String,
    /// Kept in the stream the game sent them to as well.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub copy: bool,
    /// Not used.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
    /// For a rule that takes fights: the first words of a script's
    /// commands that go with their fight. For a rule that takes loot: of
    /// the commands, anyone's, that go with their search or skin. `None` is
    /// [`FIGHT_COMMANDS`] or [`LOOT_COMMANDS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commands: Option<Vec<String>>,
    /// For a rule that takes fights: the first words of the commands, the
    /// player's or a script's, that take their chunk with them while a
    /// hostile creature is in the room. `None` is [`SETUP_COMMANDS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<Vec<String>>,
}

/// The first words of a script's commands that go with their fight, as the
/// rule that takes fights has them when it names none: the attacks, the
/// combat skills, the spells cast. A spell number alone is `incant`'s.
pub const FIGHT_COMMANDS: &[&str] = &[
    "aim",
    "ambush",
    "attack",
    "bearhug",
    "cast",
    "channel",
    "cman",
    "curse",
    "evoke",
    "feat",
    "fire",
    "gemstone",
    "hurl",
    "incant",
    "kill",
    "mstrike",
    "prep",
    "prepare",
    "quickstrike",
    "sacrifice",
    "shield",
    "smite",
    "stomp",
    "throw",
    "warcry",
    "wave",
    "weapon",
];

/// The first words of the commands that go with their search or skin, as
/// the rule that takes loot has them when it names none.
pub const LOOT_COMMANDS: &[&str] = &["loot", "search", "skin"];

/// The first words of the commands that take their chunk with them while a
/// hostile creature is in the room, as the rule that takes fights has them
/// when it names none.
pub const SETUP_COMMANDS: &[&str] = &["stance", "target"];

/// Whether `text`, a command, begins with a word of `list`, or of
/// `built_in` when the rule names none; a spell number alone is
/// `incant`'s.
fn begins_with(text: &str, list: Option<&Vec<String>>, built_in: &[&str]) -> bool {
    let Some(word) = text.split_whitespace().next() else {
        return false;
    };
    let word = if word.bytes().all(|byte| byte.is_ascii_digit()) {
        "incant".to_owned()
    } else {
        word.to_ascii_lowercase()
    };
    match list {
        Some(list) => list
            .iter()
            .any(|listed| listed.trim().eq_ignore_ascii_case(&word)),
        None => built_in.contains(&word.as_str()),
    }
}

impl Rule {
    /// The built-in rule: every main line of a chunk with fighting in it to
    /// [`COMBAT`], kept in main too.
    #[must_use]
    pub fn fighting() -> Self {
        Self {
            name: "Combat".to_owned(),
            text: None,
            regex: None,
            from: Some(crate::player_log::MAIN.to_owned()),
            fighting: true,
            looting: false,
            marked: false,
            creature: Vec::new(),
            to: COMBAT.to_owned(),
            copy: true,
            off: false,
            commands: None,
            setup: None,
        }
    }

    /// The built-in rule: every main line of a chunk with a search or a
    /// skin in it to [`LOOT`], kept in main too.
    #[must_use]
    pub fn looting() -> Self {
        Self {
            name: "Loot".to_owned(),
            fighting: false,
            looting: true,
            to: LOOT.to_owned(),
            ..Self::fighting()
        }
    }

    /// The first words its commands go by when it names none:
    /// [`LOOT_COMMANDS`] for a rule that takes loot, [`FIGHT_COMMANDS`]
    /// else.
    #[must_use]
    pub fn commands_built_in(&self) -> &'static [&'static str] {
        if self.looting && !self.fighting {
            LOOT_COMMANDS
        } else {
            FIGHT_COMMANDS
        }
    }

    /// A rule for the lines like `text` that puts them in `to`: matched by
    /// [`like`], from the stream `from` alone when it is known which the
    /// game sent the line to, moved. `names` are where the line names a
    /// creature, a player or a thing, by byte: where the game linked one.
    #[must_use]
    pub fn like(from: Option<&str>, text: &str, names: &[Range<usize>], to: &str) -> Self {
        let said = text.trim();
        let mut name: String = said.chars().take(40).collect();
        if said.chars().count() > 40 {
            name = format!("{}...", name.trim_end());
        }
        Self {
            name: format!("Like \"{name}\""),
            text: None,
            regex: Some(like(text, names)),
            from: from.map(str::to_owned),
            fighting: false,
            looting: false,
            marked: false,
            creature: Vec::new(),
            to: to.to_owned(),
            copy: false,
            off: false,
            commands: None,
            setup: None,
        }
    }

    /// Whether it puts every main line of a fight's chunk in [`COMBAT`]:
    /// in use, asking for fighting and nothing of the line.
    fn takes_fights(&self) -> bool {
        !self.off
            && self.fighting
            && !self.looting
            && self.to == COMBAT
            && self.text.is_none()
            && self.regex.is_none()
            && !self.marked
            && self.creature.is_empty()
    }

    /// Whether it puts every main line of a search's or a skin's chunk
    /// somewhere: in use, asking for that and nothing of the line.
    fn takes_loot(&self) -> bool {
        !self.off
            && self.looting
            && !self.fighting
            && !self.to.trim().is_empty()
            && self.text.is_none()
            && self.regex.is_none()
            && !self.marked
            && self.creature.is_empty()
    }

    /// Whether it can be used.
    ///
    /// # Errors
    ///
    /// Why it cannot: as a rules file read is told why each it leaves out.
    pub fn check(&self) -> Result<(), String> {
        Built::of(self).map(|_| ())
    }

    /// Whether its words or its regex find `text`; true when it gives
    /// neither. What else it asks of a line is known only as lines come.
    ///
    /// # Errors
    ///
    /// Why it cannot be used.
    pub fn finds(&self, text: &str) -> Result<bool, String> {
        found_by(self).map(|find| find.is_none_or(|find| find.is_match(text)))
    }
}

/// A regular expression for the lines like `text`: its words as they are,
/// each of `names` -- where it names a creature, a player or a thing, by
/// byte -- any name, the article before one with it, and each number any
/// number. Anchored at both ends, so it takes whole lines. A line with no
/// words left but names is matched as it is.
#[must_use]
pub fn like(text: &str, names: &[Range<usize>]) -> String {
    let body = text.trim_end();
    let mut names: Vec<&Range<usize>> = names
        .iter()
        .filter(|name| {
            name.start < name.end
                && body.is_char_boundary(name.start)
                && body.get(name.start..name.end).is_some()
        })
        .collect();
    names.sort_by_key(|name| name.start);
    let mut pattern = String::new();
    let mut words = false;
    let mut at = 0;
    for name in names {
        if name.start < at {
            continue;
        }
        let before = without_article(&body[at..name.start]);
        words |= before.chars().any(char::is_alphabetic);
        pattern.push_str(&numbers_loosened(before));
        if !pattern.ends_with(".+?") {
            pattern.push_str(".+?");
        }
        at = name.end;
    }
    let rest = &body[at..];
    words |= rest.chars().any(char::is_alphabetic);
    pattern.push_str(&numbers_loosened(rest));
    if !words {
        pattern = regex::escape(body);
    }
    let end = if body.len() < text.len() {
        r"\s*$"
    } else {
        "$"
    };
    format!("^{pattern}{end}")
}

/// `before`, the words before a name, without the article that ends them:
/// `at a ` is `at `.
fn without_article(before: &str) -> &str {
    let Some(head) = before.strip_suffix(' ') else {
        return before;
    };
    let from = head
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_whitespace())
        .map_or(0, |(at, c)| at + c.len_utf8());
    let word = &head[from..];
    if ["a", "an", "the", "some"]
        .iter()
        .any(|article| word.eq_ignore_ascii_case(article))
    {
        &before[..from]
    } else {
        before
    }
}

/// `words` as a regular expression matches them, each number -- `1,234`
/// too -- any number.
fn numbers_loosened(words: &str) -> String {
    let bytes = words.as_bytes();
    let digit = |at: usize| bytes.get(at).is_some_and(u8::is_ascii_digit);
    let (mut out, mut from, mut at) = (String::new(), 0, 0);
    while at < bytes.len() {
        if !digit(at) {
            at += 1;
            continue;
        }
        out.push_str(&regex::escape(&words[from..at]));
        while digit(at) || (bytes.get(at) == Some(&b',') && digit(at + 1)) {
            at += 1;
        }
        out.push_str(r"[\d,]+");
        from = at;
    }
    out.push_str(&regex::escape(&words[from..]));
    out
}

/// The rules, in the order they are tried.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    /// The loot rule built in ([`Rule::looting`]) was given to the list
    /// once: taken out, it stays out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub loot_given: bool,
    /// Each `[[rule]]`, first tried first.
    #[serde(default, rename = "rule")]
    pub rules: Vec<Rule>,
}

impl Default for Rules {
    /// The two built in ([`Rule::fighting`], [`Rule::looting`]).
    fn default() -> Self {
        Self {
            loot_given: true,
            rules: vec![Rule::fighting(), Rule::looting()],
        }
    }
}

impl Rules {
    /// The rules `text`, a file's, holds: with the loot rule built in after
    /// the rules there when the file was written before it was
    /// ([`Self::loot_given`]).
    ///
    /// # Errors
    ///
    /// Why it is not a rules file, in TOML's words.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut rules: Self = toml::from_str(text).map_err(|why| why.to_string())?;
        if !rules.loot_given {
            rules.loot_given = true;
            if !rules.rules.iter().any(|rule| rule.looting) {
                rules.rules.push(Rule::looting());
            }
        }
        Ok(rules)
    }

    /// The rules as a file holds them.
    ///
    /// # Errors
    ///
    /// A rule TOML cannot write.
    pub fn to_toml(&self) -> Result<String, String> {
        toml::to_string_pretty(self).map_err(|why| why.to_string())
    }

    /// The rules in `dir`, the data folder: [`Rules::default`] when it has
    /// no file.
    ///
    /// # Errors
    ///
    /// The file there cannot be read, or is not a rules file.
    pub fn load(dir: &Path) -> Result<Self, String> {
        let path = dir.join(FILE);
        match std::fs::read_to_string(&path) {
            Ok(text) => Self::parse(&text).map_err(|why| format!("{}: {why}", path.display())),
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(why) => Err(format!("{}: {why}", path.display())),
        }
    }

    /// Whether the rules that put a fight's chunk in [`COMBAT`] keep it
    /// in main too: `None` while none in use does. Those rules ask for
    /// fighting and nothing of the line.
    #[must_use]
    pub fn combat_kept(&self) -> Option<bool> {
        self.rules
            .iter()
            .find(|rule| rule.takes_fights())
            .map(|rule| rule.copy)
    }

    /// Whether the rules that put a search's or a skin's chunk in their
    /// stream keep it in main too: `None` while none in use does. Those
    /// rules ask for looting and nothing of the line.
    #[must_use]
    pub fn loot_kept(&self) -> Option<bool> {
        self.rules
            .iter()
            .find(|rule| rule.takes_loot())
            .map(|rule| rule.copy)
    }

    /// The rules that put a search's or a skin's chunk in their stream made
    /// to keep it in main too (`keep`), or to move it: what was done.
    ///
    /// # Errors
    ///
    /// No rule in use puts searches and skins in a stream.
    pub fn keep_loot(&mut self, keep: bool) -> Result<String, String> {
        let mut found = false;
        for rule in self.rules.iter_mut().filter(|rule| rule.takes_loot()) {
            rule.copy = keep;
            found = true;
        }
        if !found {
            return Err("No stream rule puts searches and skins in a stream.".to_owned());
        }
        Ok(if keep {
            "Searches and skins are kept in the story as well as loot.".to_owned()
        } else {
            "Searches and skins are moved to loot, out of the story while a loot window is open."
                .to_owned()
        })
    }

    /// Whether `text`, a command sent in a chunk while a hostile creature
    /// is in the room, takes that chunk to the rule that takes fights: a
    /// stance, a target ([`SETUP_COMMANDS`]).
    #[must_use]
    pub fn sets_up(&self, text: &str) -> bool {
        self.rules
            .iter()
            .filter(|rule| rule.takes_fights())
            .any(|rule| begins_with(text, rule.setup.as_ref(), SETUP_COMMANDS))
    }

    /// Whether `text`, a command, is an attack a rule that takes fights
    /// lists ([`FIGHT_COMMANDS`]): its answer is a fight's, or a word of
    /// why there was none.
    #[must_use]
    pub fn attacks(&self, text: &str) -> bool {
        self.rules
            .iter()
            .filter(|rule| rule.takes_fights())
            .any(|rule| begins_with(text, rule.commands.as_ref(), FIGHT_COMMANDS))
    }

    /// Whether `text`, a command, is one a rule that takes fights or loot
    /// lists: its answer is a fight's, a search's or a skin's, or one the
    /// readers may not know as one.
    #[must_use]
    pub fn goes_with_chunks(&self, text: &str) -> bool {
        self.rules.iter().any(|rule| {
            if rule.takes_fights() {
                begins_with(text, rule.commands.as_ref(), FIGHT_COMMANDS)
                    || begins_with(text, rule.setup.as_ref(), SETUP_COMMANDS)
            } else {
                rule.takes_loot() && begins_with(text, rule.commands.as_ref(), LOOT_COMMANDS)
            }
        })
    }

    /// Where `command` goes with its chunk: to the stream of the first rule
    /// that takes fights and lists it. A script's attack goes with a chunk
    /// that had fighting in it ([`FIGHT_COMMANDS`]); a command that sets
    /// up ([`Self::sets_up`]) with a chunk it took.
    #[must_use]
    pub fn command(&self, command: &Command<'_>) -> Option<Sorted<'_>> {
        self.rules
            .iter()
            .find(|rule| {
                if rule.takes_fights() {
                    (command.by_script
                        && command.fighting
                        && begins_with(command.text, rule.commands.as_ref(), FIGHT_COMMANDS))
                        || (command.set_up
                            && begins_with(command.text, rule.setup.as_ref(), SETUP_COMMANDS))
                } else {
                    rule.takes_loot()
                        && command.looted
                        && begins_with(command.text, rule.commands.as_ref(), LOOT_COMMANDS)
                }
            })
            .map(|rule| Sorted {
                to: &rule.to,
                copy: rule.copy,
            })
    }

    /// The rules that put a fight's chunk in [`COMBAT`] made to keep it in
    /// main too (`keep`), or to move it: what was done.
    ///
    /// # Errors
    ///
    /// No rule in use puts fights in combat.
    pub fn keep_combat(&mut self, keep: bool) -> Result<String, String> {
        let mut found = false;
        for rule in self.rules.iter_mut().filter(|rule| rule.takes_fights()) {
            rule.copy = keep;
            found = true;
        }
        if !found {
            return Err("No stream rule puts fights in combat.".to_owned());
        }
        Ok(if keep {
            "Fights are kept in the story as well as combat.".to_owned()
        } else {
            "Fights are moved to combat, out of the story while a combat window is open.".to_owned()
        })
    }
}

/// A line to sort, and what is known of it.
#[derive(Clone, Copy, Debug)]
pub struct Line<'a> {
    /// The stream the game sent it to, `main` for the main window.
    pub stream: &'a str,
    /// Its text.
    pub text: &'a str,
    /// Its links: a creature's is its noun, for the bestiary.
    pub links: &'a [LogLink],
    /// It came in a chunk the combat reader found fighting in.
    pub fighting: bool,
    /// It came in a chunk the loot reader found a creature searched or
    /// skinned in.
    pub looted: bool,
    /// The combat reader marked it.
    pub marked: bool,
}

/// A command sent in a chunk, and what is known of the chunk.
#[derive(Clone, Copy, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each a thing known of the command or its chunk"
)]
pub struct Command<'a> {
    /// What was sent.
    pub text: &'a str,
    /// A script sent it, not the player.
    pub by_script: bool,
    /// The combat reader found fighting in its chunk.
    pub fighting: bool,
    /// A command that sets up took its chunk ([`Rules::sets_up`]).
    pub set_up: bool,
    /// The loot reader found a creature searched or skinned in its chunk.
    pub looted: bool,
}

/// A line a rule sorted, as the windows are told it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SortedLine {
    /// The stream the game sent it to, `main` for the main window.
    pub stream: String,
    /// Its text.
    pub text: String,
    /// The stream the rule put it in.
    pub to: String,
    /// Kept in the stream the game sent it to as well.
    pub copy: bool,
    /// Kept there whatever the player chooses for the fights or the loot
    /// it goes with: a room told in a fight's chunk, a line only likely a
    /// fight's ([`crate::chunk_kinds`]).
    pub kept: bool,
}

/// Where a rule put a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sorted<'a> {
    /// The stream.
    pub to: &'a str,
    /// Kept where the game sent it as well.
    pub copy: bool,
}

/// One rule, ready to match.
#[derive(Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each a condition or a choice of the rule's own"
)]
struct Built {
    find: Option<regex::Regex>,
    from: Option<String>,
    fighting: bool,
    looting: bool,
    marked: bool,
    kinds: Vec<MessageKind>,
    to: String,
    copy: bool,
}

impl Built {
    /// `rule`, ready; or why it cannot be used.
    fn of(rule: &Rule) -> Result<Self, String> {
        let to = rule.to.trim();
        if to.is_empty() {
            return Err("it puts lines in no stream".to_owned());
        }
        if to == crate::player_log::MAIN {
            return Err("it puts lines in main, where the game's own lines are".to_owned());
        }
        let find = found_by(rule)?;
        let kinds = rule
            .creature
            .iter()
            .map(|kind| {
                MessageKind::parse(kind.trim())
                    .ok_or_else(|| format!("`{kind}` is no kind of creature message"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let from = rule
            .from
            .as_deref()
            .map(str::trim)
            .filter(|from| !from.is_empty())
            .map(str::to_owned);
        if find.is_none()
            && from.is_none()
            && !rule.fighting
            && !rule.looting
            && !rule.marked
            && kinds.is_empty()
        {
            return Err("it would take every line: it gives nothing to match".to_owned());
        }
        Ok(Self {
            find,
            from,
            fighting: rule.fighting,
            looting: rule.looting,
            marked: rule.marked,
            kinds,
            to: to.to_owned(),
            copy: rule.copy,
        })
    }

    /// Whether it matches `line`: the cheap conditions first, the bestiary
    /// last.
    fn matches(&self, line: &Line<'_>) -> bool {
        self.from.as_deref().is_none_or(|from| from == line.stream)
            && (!self.fighting || line.fighting)
            && (!self.looting || line.looted)
            && (!self.marked || line.marked)
            && self
                .find
                .as_ref()
                .is_none_or(|find| find.is_match(line.text))
            && (self.kinds.is_empty() || self.creatures_say(line))
    }

    /// Whether `line` is one of a creature's messages of the kinds asked,
    /// a creature it links by noun.
    fn creatures_say(&self, line: &Line<'_>) -> bool {
        line.links
            .iter()
            .filter_map(|link| match &link.does {
                Does::Object { noun, .. } => Some(noun.as_str()),
                _ => None,
            })
            .flat_map(creature::by_noun)
            .any(|creature| {
                hydra_model::state::creature_message::classify(creature, line.text, &self.kinds)
                    .is_some()
            })
    }
}

/// What finds the lines `rule` takes by their words: its words, any of
/// them, whatever their case, or its regex; none when it gives neither.
fn found_by(rule: &Rule) -> Result<Option<regex::Regex>, String> {
    Ok(match (rule.text.as_deref(), rule.regex.as_deref()) {
        (Some(_), Some(_)) => return Err("it gives both words and a regex".to_owned()),
        (Some(text), None) => {
            let words: Vec<String> = text
                .split('|')
                .map(str::trim)
                .filter(|word| !word.is_empty())
                .map(regex::escape)
                .collect();
            if words.is_empty() {
                return Err("its words are empty".to_owned());
            }
            Some(
                regex::RegexBuilder::new(&words.join("|"))
                    .case_insensitive(true)
                    .build()
                    .map_err(|why| why.to_string())?,
            )
        }
        (None, Some(expression)) => Some(
            regex::RegexBuilder::new(expression)
                .size_limit(1 << 20)
                .build()
                .map_err(|why| format!("its regex is not one: {why}"))?,
        ),
        (None, None) => None,
    })
}

/// The rules, ready to sort lines: those that cannot be used left out.
#[derive(Debug)]
pub struct Compiled {
    rules: Vec<Built>,
    /// The rules as written, every one: what an editor shows.
    written: Rules,
}

impl Compiled {
    /// `rules` ready, and why each left out cannot be used.
    #[must_use]
    pub fn new(rules: &Rules) -> (Self, Vec<String>) {
        let mut problems = Vec::new();
        let mut built = Vec::new();
        for rule in rules.rules.iter().filter(|rule| !rule.off) {
            match Built::of(rule) {
                Ok(ready) => built.push(ready),
                Err(why) => problems.push(format!("{}: {why}", rule.name)),
            }
        }
        let written = rules.clone();
        (
            Self {
                rules: built,
                written,
            },
            problems,
        )
    }

    /// The rules as written, those that cannot be used and those turned off
    /// among them.
    #[must_use]
    pub fn rules(&self) -> &Rules {
        &self.written
    }

    /// The streams the rules put lines in, each once, in the rules' order:
    /// what a frontend offers a window for beside the game's.
    #[must_use]
    pub fn streams(&self) -> Vec<String> {
        let mut streams: Vec<String> = Vec::new();
        for rule in &self.rules {
            if !streams.contains(&rule.to) {
                streams.push(rule.to.clone());
            }
        }
        streams
    }

    /// Where the first rule that can be tried on a line read back from the
    /// log matches `line` puts it: one asking whether there was fighting,
    /// looting or a mark is passed over, as a past line cannot say. `None`
    /// when none does.
    #[must_use]
    pub fn sort_past(&self, line: &Line<'_>) -> Option<Sorted<'_>> {
        self.rules
            .iter()
            .filter(|rule| !rule.fighting && !rule.looting && !rule.marked)
            .find(|rule| rule.matches(line))
            .map(|rule| Sorted {
                to: &rule.to,
                copy: rule.copy,
            })
    }

    /// Where the first rule that matches `line` puts it; `None` when none
    /// does.
    #[must_use]
    pub fn sort(&self, line: &Line<'_>) -> Option<Sorted<'_>> {
        self.rules
            .iter()
            .find(|rule| rule.matches(line))
            .map(|rule| Sorted {
                to: &rule.to,
                copy: rule.copy,
            })
    }
}

/// The rules every session sorts its lines by, shared by whoever sets them:
/// clones are the same, and each session sees a set at its next prompt.
#[derive(Clone, Debug)]
pub struct StreamRules(Arc<Mutex<Arc<Compiled>>>);

impl Default for StreamRules {
    /// The rules built in.
    fn default() -> Self {
        Self::new(&Rules::default()).0
    }
}

impl StreamRules {
    /// `rules`, shared; and why each left out cannot be used.
    #[must_use]
    pub fn new(rules: &Rules) -> (Self, Vec<String>) {
        let (compiled, problems) = Compiled::new(rules);
        (Self(Arc::new(Mutex::new(Arc::new(compiled)))), problems)
    }

    /// Sort by `rules` from now on: why each left out cannot be used.
    pub fn set(&self, rules: &Rules) -> Vec<String> {
        let (compiled, problems) = Compiled::new(rules);
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Arc::new(compiled);
        problems
    }

    /// The rules as they are now.
    #[must_use]
    pub fn current(&self) -> Arc<Compiled> {
        Arc::clone(&self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// Whether a prompt's chunk had fighting in it: an attack, or a fact of
/// one -- a status, a death, a crit's stun. A spell wearing off is no
/// fighting, nor is a change in what is worn or up.
#[must_use]
pub fn fought(facts: &[ChunkFacts]) -> bool {
    facts.iter().any(|chunk| {
        !chunk.events.is_empty()
            || chunk
                .facts
                .iter()
                .any(|fact| !matches!(fact, Fact::SpellLoss { .. }))
    })
}

/// Whose attacks a prompt's chunk had in it: `Some(true)`, one of the
/// character's own; `Some(false)`, only others' -- a creature's, another
/// player's, a lasting effect's tick no cast owns; `None`, no attack, or
/// none the reader could say whose.
#[must_use]
pub fn ours(facts: &[ChunkFacts]) -> Option<bool> {
    let mut others = false;
    for event in facts.iter().flat_map(|chunk| chunk.events.iter()) {
        if event.is_ours() {
            return Some(true);
        }
        others |=
            event.inbound || event.foreign_caster || event.unowned || event.attacker.is_some();
    }
    others.then_some(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line<'a>(stream: &'a str, text: &'a str) -> Line<'a> {
        Line {
            stream,
            text,
            links: &[],
            fighting: false,
            looted: false,
            marked: false,
        }
    }

    fn rule(name: &str, to: &str) -> Rule {
        Rule {
            name: name.to_owned(),
            text: None,
            regex: None,
            from: None,
            fighting: false,
            looting: false,
            marked: false,
            creature: Vec::new(),
            to: to.to_owned(),
            copy: false,
            off: false,
            commands: None,
            setup: None,
        }
    }

    /// A script's attack goes with its fight, a stance with a hostile
    /// creature by; the player's own attack, a command not listed, and a
    /// chunk with no fighting keep theirs where they are.
    #[test]
    fn a_command_goes_with_its_fight() {
        let mut rules = Rules::default();
        rules.keep_combat(false).expect("the rule built in");
        let fire = |by_script, fighting| Command {
            text: "fire #1160177756",
            by_script,
            fighting,
            set_up: false,
            looted: false,
        };
        let sorted = rules.command(&fire(true, true)).expect("a script's shot");
        assert_eq!((sorted.to, sorted.copy), (COMBAT, false));
        assert!(rules.command(&fire(false, true)).is_none(), "the player's");
        assert!(rules.command(&fire(true, false)).is_none(), "no fighting");
        let spell = Command {
            text: "1030",
            ..fire(true, true)
        };
        assert!(
            rules.command(&spell).is_some(),
            "a spell number is incant's"
        );
        let looked = Command {
            text: "look",
            ..fire(true, true)
        };
        assert!(rules.command(&looked).is_none());
        assert!(rules.sets_up("stance offensive"));
        assert!(!rules.sets_up("gemstone list"));
        let stance = Command {
            text: "stance offensive",
            by_script: false,
            fighting: false,
            set_up: true,
            looted: false,
        };
        assert!(
            rules.command(&stance).is_some(),
            "typed, with a creature by"
        );
        rules.rules[0].commands = Some(vec!["Volley".to_owned()]);
        assert!(
            rules.command(&fire(true, true)).is_none(),
            "the rule's own list"
        );
        let volley = Command {
            text: "volley #1",
            ..fire(true, true)
        };
        assert!(rules.command(&volley).is_some());
    }

    /// The loot rule built in copies a search's or a skin's chunk, and its
    /// command whoever sent it; a file written before it is given it once,
    /// and one that took it out keeps it out.
    #[test]
    fn a_search_and_a_skin_are_copied_to_loot() {
        let (compiled, problems) = Compiled::new(&Rules::default());
        assert!(problems.is_empty(), "{problems:?}");
        let search = Line {
            looted: true,
            ..line("main", "You search the triton psionicist.")
        };
        assert_eq!(
            compiled.sort(&search),
            Some(Sorted {
                to: LOOT,
                copy: true
            })
        );
        assert_eq!(compiled.sort(&line("main", "You search the triton.")), None);
        let skin = Command {
            text: "skin #1160646007",
            by_script: false,
            fighting: false,
            set_up: false,
            looted: true,
        };
        let sorted = compiled.rules().command(&skin).expect("the player's skin");
        assert_eq!((sorted.to, sorted.copy), (LOOT, true));
        let old = Rules::parse("[[rule]]\nname = \"Combat\"\nfighting = true\nto = \"combat\"\n")
            .expect("parsed");
        assert!(old.loot_given);
        assert_eq!(old.rules.last(), Some(&Rule::looting()));
        let without = Rules::parse(
            "loot_given = true\n[[rule]]\nname = \"Combat\"\nfighting = true\nto = \"combat\"\n",
        )
        .expect("parsed");
        assert_eq!(without.rules.len(), 1, "taken out stays out");
        let written = Rules::default().to_toml().expect("written");
        assert_eq!(Rules::parse(&written), Ok(Rules::default()));
    }

    /// The rule that takes fights keeps them in main or moves them as
    /// asked; a rule not in use, or one asking of the line, is not it.
    #[test]
    fn fights_are_kept_or_moved_by_the_rule_that_takes_them() {
        let mut rules = Rules::default();
        assert_eq!(rules.combat_kept(), Some(true));
        assert!(rules.keep_combat(false).is_ok());
        assert_eq!(rules.combat_kept(), Some(false));
        rules.rules[0].off = true;
        assert_eq!(rules.combat_kept(), None, "a rule not in use");
        assert!(rules.keep_combat(true).is_err());
        let mut howls = Rule::fighting();
        howls.text = Some("howls".to_owned());
        let rules = Rules {
            loot_given: true,
            rules: vec![howls],
        };
        assert_eq!(rules.combat_kept(), None, "a rule asking of the line");
    }

    /// With no file, the one rule built in: main lines of a chunk with
    /// fighting in it to combat, kept in main too; other lines, and other
    /// streams', are not sorted.
    #[test]
    fn the_rule_built_in_sorts_fighting_into_combat() {
        let (rules, problems) = Compiled::new(&Rules::default());
        assert!(problems.is_empty(), "{problems:?}");
        let swing = Line {
            fighting: true,
            ..line("main", "You swing a broadsword at a kobold!")
        };
        assert_eq!(
            rules.sort(&swing),
            Some(Sorted {
                to: "combat",
                copy: true
            })
        );
        assert_eq!(rules.sort(&line("main", "You see a rock.")), None);
        let thought = Line {
            fighting: true,
            ..line("thoughts", "[General]: hi")
        };
        assert_eq!(rules.sort(&thought), None, "someone else's words");
    }

    /// The first rule that matches sorts the line; words match whatever
    /// their case, any of them; a regex as written; a stream named looks at
    /// that stream's lines alone.
    #[test]
    fn the_first_rule_that_matches_sorts_the_line() {
        let howl = Rule {
            text: Some("HOWL | shiver".to_owned()),
            from: Some("main".to_owned()),
            ..rule("Howls", "ambients")
        };
        let gold = Rule {
            regex: Some(r"\d+ silvers?".to_owned()),
            ..rule("Silver", "loot")
        };
        let mut rules = Rules::default();
        rules.rules.insert(0, howl);
        rules.rules.push(gold);
        let (compiled, problems) = Compiled::new(&rules);
        assert!(problems.is_empty(), "{problems:?}");
        let fighting_howl = Line {
            fighting: true,
            ..line("main", "A warg lets out a long howl.")
        };
        assert_eq!(
            compiled.sort(&fighting_howl).map(|sorted| sorted.to),
            Some("ambients"),
            "a rule before the built-in beats it"
        );
        assert_eq!(
            compiled.sort(&line("thoughts", "a howl")),
            None,
            "main's alone"
        );
        assert_eq!(
            compiled
                .sort(&line("main", "You gather 25 silvers."))
                .map(|sorted| sorted.to),
            Some("loot")
        );
        assert_eq!(compiled.sort(&line("main", "You gather 25 SILVERS.")), None);
    }

    /// A rule the combat reader's marks or the bestiary decide: a marked
    /// line, and a creature's message of the kinds named, found by the
    /// noun a line links.
    #[test]
    fn marks_and_the_bestiary_sort_lines() {
        let rules = Rules {
            loot_given: true,
            rules: vec![
                Rule {
                    marked: true,
                    ..rule("Marked", "marks")
                },
                Rule {
                    creature: vec!["ambient".to_owned()],
                    ..rule("Creature flavour", "ambients")
                },
            ],
        };
        let (compiled, problems) = Compiled::new(&rules);
        assert!(problems.is_empty(), "{problems:?}");
        let marked = Line {
            marked: true,
            ..line("main", "The kobold falls dead!")
        };
        assert_eq!(
            compiled.sort(&marked).map(|sorted| sorted.to),
            Some("marks")
        );
        let text = "A niveous giant warg sits back on its haunches and unleashes a long, \
                    high-pitched howl that sends a shiver of primal terror down your spine!";
        let links = [LogLink {
            from: 2,
            to: 25,
            does: Does::Object {
                exist: "1".to_owned(),
                noun: "warg".to_owned(),
                coord: None,
            },
        }];
        let howl = Line {
            links: &links,
            ..line("main", text)
        };
        assert_eq!(
            compiled.sort(&howl).map(|sorted| sorted.to),
            Some("ambients")
        );
        assert_eq!(
            compiled.sort(&line("main", text)),
            None,
            "no creature linked: no noun to look up"
        );
    }

    /// A rule that cannot be used is left out and said; one turned off is
    /// left out quietly; the rest still sort.
    #[test]
    fn a_rule_that_cannot_be_used_is_left_out_and_said() {
        let rules = Rules {
            loot_given: true,
            rules: vec![
                Rule {
                    regex: Some("(".to_owned()),
                    ..rule("Broken", "x")
                },
                Rule {
                    text: Some("a".to_owned()),
                    regex: Some("b".to_owned()),
                    ..rule("Both", "x")
                },
                rule("Everything", "x"),
                Rule {
                    creature: vec!["sneeze".to_owned()],
                    ..rule("Sneezes", "x")
                },
                Rule {
                    text: Some("rock".to_owned()),
                    ..rule("Nowhere", " ")
                },
                Rule {
                    text: Some("rock".to_owned()),
                    off: true,
                    ..rule("Off", "x")
                },
                Rule {
                    text: Some("rock".to_owned()),
                    ..rule("Rocks", "rocks")
                },
            ],
        };
        let (compiled, problems) = Compiled::new(&rules);
        assert_eq!(problems.len(), 5, "{problems:?}");
        assert!(problems.iter().all(|why| !why.starts_with("Off")));
        assert_eq!(
            compiled
                .sort(&line("main", "You see a rock."))
                .map(|sorted| sorted.to),
            Some("rocks")
        );
    }

    /// The file: the rules in order, as written and read back, the loot
    /// rule given to one written before it; an unknown key refused; an
    /// empty file the loot rule alone, and no file the two built in.
    #[test]
    fn the_rules_file_reads_back_as_written() {
        let text = r#"
[[rule]]
name = "Howls"
text = "howl"
from = "main"
to = "ambients"

[[rule]]
name = "Combat"
from = "main"
fighting = true
to = "combat"
copy = true
"#;
        let rules = Rules::parse(text).expect("rules");
        assert_eq!(rules.rules.len(), 3);
        assert_eq!(rules.rules[0].name, "Howls");
        assert_eq!(rules.rules[1], Rule::fighting());
        assert_eq!(rules.rules[2], Rule::looting());
        let again = Rules::parse(&rules.to_toml().expect("written")).expect("read back");
        assert_eq!(again, rules);
        assert!(Rules::parse("[[rule]]\nname = \"x\"\nto = \"y\"\ncolour = 1\n").is_err());
        assert_eq!(Rules::parse("").expect("empty").rules, [Rule::looting()]);
        let dir = std::env::temp_dir().join(format!("hydra-stream-rules-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(Rules::load(&dir), Ok(Rules::default()));
    }

    /// Where a line names someone, by byte.
    fn named(from: usize, to: usize) -> Range<usize> {
        from..to
    }

    /// A rule made from a line takes the lines like it: the names in it any
    /// name, the article before one with it, its numbers any number, its
    /// other words as they are, the whole line; from the line's stream, to
    /// the one asked.
    /// The article before a name goes, whatever space comes before it: a
    /// space of more than one byte is no place to cut the line.
    #[test]
    fn an_article_after_a_wide_space_goes_whole() {
        assert_eq!(super::without_article("at\u{a0}a "), "at\u{a0}");
        assert_eq!(super::without_article("at\u{a0}rest "), "at\u{a0}rest ");
    }

    #[test]
    fn a_rule_made_from_a_line_takes_the_lines_like_it() {
        let text = "A grey warg howls at the 3 moons.";
        let rule = Rule::like(Some("main"), text, &[named(2, 11)], "ambients");
        assert_eq!(
            rule.regex.as_deref(),
            Some(r"^.+? howls at the [\d,]+ moons\.$")
        );
        assert_eq!(rule.name, "Like \"A grey warg howls at the 3 moons.\"");
        assert_eq!(
            (rule.from.as_deref(), rule.to.as_str(), rule.copy),
            (Some("main"), "ambients", false)
        );
        let (compiled, problems) = Compiled::new(&Rules {
            loot_given: true,
            rules: vec![rule.clone()],
        });
        assert!(problems.is_empty(), "{problems:?}");
        let sorted = |stream, text| compiled.sort(&line(stream, text)).map(|sorted| sorted.to);
        assert_eq!(sorted("main", text), Some("ambients"));
        assert_eq!(
            sorted("main", "An orc howls at the 1,024 moons."),
            Some("ambients")
        );
        assert_eq!(sorted("main", "A warg howls at the moon."), None);
        assert_eq!(sorted("thoughts", text), None, "the line's stream alone");
        assert_eq!(rule.finds("Ashryn howls at the 2 moons."), Ok(true));
        let unplaced = Rule {
            to: String::new(),
            ..rule.clone()
        };
        assert_eq!(
            unplaced.finds(text),
            Ok(true),
            "its words tried before it has a stream"
        );
        assert_eq!(
            like("You swing at a kobold!", &[named(15, 21)]),
            r"^You swing at .+?!$"
        );
        assert_eq!(
            like("  Two 1,000 gems.  ", &[]),
            r"^  Two [\d,]+ gems\.\s*$"
        );
        assert_eq!(
            like("Nisugi", &[named(0, 6)]),
            "^Nisugi$",
            "nothing but a name"
        );
        assert_eq!(
            like("x", &[named(3, 9)]),
            "^x$",
            "a name past the end left out"
        );
        let long = Rule::like(None, &"word ".repeat(10), &[], "x");
        assert_eq!(long.from, None, "from any stream");
        assert_eq!(
            long.name,
            "Like \"word word word word word word word word...\""
        );
    }

    /// A line read back from the log is sorted by the rules that ask only
    /// what a past line can say: one asking for fighting or a mark is passed
    /// over, and the next that matches sorts it.
    #[test]
    fn a_past_line_is_sorted_by_what_it_can_say() {
        let howl = Rule {
            text: Some("howl".to_owned()),
            ..rule("Howls", "ambients")
        };
        let marked_howl = Rule {
            marked: true,
            ..howl.clone()
        };
        let (compiled, _) = Compiled::new(&Rules {
            loot_given: true,
            rules: vec![Rule::fighting(), marked_howl, howl],
        });
        let past = line("main", "A warg howls.");
        assert_eq!(
            compiled.sort_past(&past),
            Some(Sorted {
                to: "ambients",
                copy: false
            })
        );
        assert_eq!(compiled.sort_past(&line("main", "You see a rock.")), None);
    }

    /// A rule says whether it can be used: one with nothing to match, one
    /// that puts lines in main, cannot.
    #[test]
    fn a_rule_says_whether_it_can_be_used() {
        assert_eq!(Rule::fighting().check(), Ok(()));
        assert!(rule("Everything", "x").check().is_err());
        let to_main = Rule {
            text: Some("rock".to_owned()),
            ..rule("Main", "main")
        };
        assert!(to_main.check().is_err());
        let (compiled, _) = Compiled::new(&Rules {
            loot_given: true,
            rules: vec![to_main.clone()],
        });
        assert_eq!(compiled.rules().rules, [to_main], "kept as written");
    }

    /// A chunk had fighting in it when it had an attack or a fact of one;
    /// a change in what is up or worn, or a spell wearing off, is none.
    #[test]
    fn fighting_is_an_attack_or_a_fact_of_one() {
        use hydra_model::state::combat::Actor;
        assert!(!fought(&[]));
        let effects = ChunkFacts {
            effects: Some(Arc::new(Vec::new())),
            ..ChunkFacts::default()
        };
        assert!(!fought(&[effects]), "only what is up changed");
        let wore_off = ChunkFacts {
            facts: vec![Fact::SpellLoss {
                subject: Actor::unlinked("you"),
                spell: Some(107),
                spell_name: "Spirit Warding I".to_owned(),
                cause: None,
            }],
            ..ChunkFacts::default()
        };
        assert!(!fought(&[wore_off]));
        let died = ChunkFacts {
            facts: vec![Fact::Dead {
                creature: Actor::unlinked("a kobold"),
            }],
            ..ChunkFacts::default()
        };
        assert!(fought(&[died]));
    }
}
