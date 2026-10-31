//! The highlights file, `highlights.toml` in the data folder.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// The file's name in the data folder.
pub const FILE: &str = "highlights.toml";

/// What an alert or a notification says: the line itself, or words of its
/// own. `false` says nothing, as if it were not there.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Say {
    /// `true`: the line.
    Line(bool),
    /// Its own words.
    Words(String),
}

impl Say {
    /// What it says of `line`; `None` for `false`.
    #[must_use]
    pub fn of(&self, line: &str) -> Option<String> {
        match self {
            Self::Line(true) => Some(line.trim().to_owned()),
            Self::Line(false) => None,
            Self::Words(words) => Some(words.clone()),
        }
    }
}

/// A flag or a custom status a highlight sets: by its name alone, set
/// until cleared; or `{ name = "ready", seconds = 30 }`, set for that long;
/// or `{ name = "ready", clear = true }`, cleared.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Mark {
    /// By its name alone: set until cleared.
    Named(String),
    /// With how long, or that it is cleared.
    Full {
        /// Its name.
        name: String,
        /// Set for this long; none, until cleared.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seconds: Option<u32>,
        /// Cleared rather than set.
        #[serde(default, skip_serializing_if = "is_false")]
        clear: bool,
    },
}

impl Mark {
    /// Its name.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Named(name) | Self::Full { name, .. } => name.trim(),
        }
    }

    /// How long it is set for; `None` until cleared.
    #[must_use]
    pub const fn seconds(&self) -> Option<u32> {
        match self {
            Self::Named(_) => None,
            Self::Full { seconds, .. } => *seconds,
        }
    }

    /// It clears, rather than sets.
    #[must_use]
    pub const fn clears(&self) -> bool {
        matches!(self, Self::Full { clear: true, .. })
    }
}

/// One highlight.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each switch is one key of the file, as the player writes it"
)]
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    /// The group it is listed in, and switched off with.
    #[serde(default = "general", skip_serializing_if = "is_general")]
    pub category: String,
    /// The words it looks for: several with `|` between them, each
    /// trimmed (`Nisugi | Ashryn`); one alone, as written. A `|` to look
    /// for takes a pattern, `\|`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// A pattern it looks for instead (Rust's `regex`: no look-around).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regex: Option<String>,
    /// Capitals count.
    #[serde(default, skip_serializing_if = "is_false")]
    pub case_sensitive: bool,
    /// The words only where they stand alone, not inside another word.
    #[serde(default, skip_serializing_if = "is_false")]
    pub whole_word: bool,
    /// The colour it paints, `#rrggbb`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// The ground it paints under, `#rrggbb`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    /// It paints the whole line, not only what it found.
    #[serde(default, skip_serializing_if = "is_false")]
    pub line: bool,
    /// The line is hidden.
    #[serde(default, skip_serializing_if = "is_false")]
    pub squelch: bool,
    /// The words found written instead as this: `$1`, `$2` the pattern's
    /// groups.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub substitute: Option<String>,
    /// The line sent to this stream's windows: made a stream rule when Hydra
    /// reads the file ([`HighlightFile::redirects`]), and taken off. It does
    /// nothing here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redirect: Option<String>,
    /// The line sent is kept where it was as well: made a stream rule's
    /// with [`Self::redirect`].
    #[serde(default, skip_serializing_if = "is_false")]
    pub copy: bool,
    /// A flag set or cleared: what a condition's `flag` reads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flag: Option<Mark>,
    /// Game commands sent: `\r` between two, `$1` and `$2` the pattern's
    /// groups, which may fill a command's words but never choose the
    /// command. Never Hydra's or Lich's commands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub send: Option<String>,
    /// For one an import brought: the send the player approved. A send is
    /// sent only when it is the one approved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved: Option<String>,
    /// A custom status lit or put out: shown in the Custom statuses widget,
    /// and read by a condition's `indicator` as the game's own are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Mark>,
    /// A sound to play: a file name in the sounds folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<String>,
    /// How loud the sound plays, a percent of the window's volume: 100
    /// unless said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<u8>,
    /// A banner over the story.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alert: Option<Say>,
    /// A notification from the computer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notify: Option<Say>,
    /// A banner on each phone paired for push (HydraFE).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub push: Option<Say>,
    /// Words spoken aloud by the computer's voice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speak: Option<Say>,
    /// A rumble of the game controller, by its pattern's name: `short`,
    /// `long`, `double`, or one of the controller file's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rumble: Option<String>,
    /// A picture placed in the story after the line it found: an `https://`
    /// address, a data URI, or a file in the pictures folder, as a script's
    /// is (`crate::picture`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    /// Seconds before its sound, banner or notification comes again; 3
    /// unless said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cooldown: Option<f64>,
    /// A timer of the player's own, by name, that its words -- the timer's
    /// up message -- start: the Timers widget counts it down. `.timer
    /// <name>` starts it too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timer: Option<String>,
    /// How long its timer runs unless the up message says: its default
    /// duration, in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u32>,
    /// `"$1"`: the up message says how long, the number its pattern's first
    /// group caught (`"$2"` the second's), in place of the default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caught: Option<String>,
    /// What a number caught is multiplied by: 5 for rounds of five seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub times: Option<u32>,
    /// The timer's down message: words that end it, as `text` finds them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub down: Option<String>,
    /// The list its timer shows in: `active spell`, `buff`, `debuff`,
    /// `cooldown`, or `custom`, the player's own, unless said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list: Option<String>,
    /// What must hold of the character for it to act: a line found while
    /// it does not hold is left as it is. With no words to look for, it is
    /// a condition alone, acting each time it comes to hold.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<crate::condition::Condition>,
    /// A condition alone acts again only once it has not held this many
    /// seconds; 3 unless said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rearm: Option<f64>,
    /// Whose it is, by name or `GAME:Name`; none, everyone's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub characters: Vec<String>,
    /// Only the lines in this stream, as they reach it: those the game
    /// sends there, those a stream rule puts there, and the lookout's
    /// (`lookout`); never the main window's. With no words to look for, it
    /// takes every line there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream: Option<String>,
    /// Where it came from, when an import brought it: importing that file
    /// again replaces what it brought.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    /// Switched off.
    #[serde(default, skip_serializing_if = "is_false")]
    pub off: bool,
}

impl Default for Rule {
    fn default() -> Self {
        Self {
            category: general(),
            text: None,
            regex: None,
            case_sensitive: false,
            whole_word: false,
            color: None,
            background: None,
            line: false,
            squelch: false,
            substitute: None,
            redirect: None,
            copy: false,
            flag: None,
            status: None,
            send: None,
            approved: None,
            sound: None,
            volume: None,
            alert: None,
            notify: None,
            push: None,
            speak: None,
            rumble: None,
            picture: None,
            when: None,
            rearm: None,
            cooldown: None,
            timer: None,
            seconds: None,
            caught: None,
            times: None,
            down: None,
            list: None,
            characters: Vec::new(),
            stream: None,
            origin: None,
            off: false,
        }
    }
}

fn general() -> String {
    "General".to_owned()
}

fn is_general(category: &String) -> bool {
    *category == general()
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference"
)]
fn is_false(value: &bool) -> bool {
    !*value
}

/// Every highlight, by name, and the categories switched.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HighlightFile {
    /// A category switched off is `false`; one not here is on.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub categories: BTreeMap<String, bool>,
    /// Each highlight, by its name.
    #[serde(
        default,
        rename = "highlight",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub rules: BTreeMap<String, Rule>,
}

impl HighlightFile {
    /// Read from `text`.
    ///
    /// # Errors
    ///
    /// Why it does not read.
    pub fn parse(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|why| why.to_string())
    }

    /// As the file writes it.
    #[must_use]
    pub fn to_toml(&self) -> String {
        toml::to_string(self).unwrap_or_default()
    }

    /// The file in the data folder `dir`; none there, no highlights.
    ///
    /// # Errors
    ///
    /// It is there and does not read.
    pub fn load(dir: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(dir.join(FILE)) {
            Ok(text) => Self::parse(&text).map_err(|why| format!("{FILE}: {why}")),
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(why) => Err(format!("{FILE} cannot be read: {why}")),
        }
    }

    /// Write it to the data folder `dir`, whole.
    ///
    /// # Errors
    ///
    /// Why it was not written.
    pub fn save(&self, dir: &Path) -> Result<(), String> {
        hydra_session::store::save_bytes(dir, &dir.join(FILE), self.to_toml().as_bytes())
            .map_err(|why| format!("{FILE} was not written: {why}"))
    }

    /// Whether `category` is switched on.
    #[must_use]
    pub fn category_on(&self, category: &str) -> bool {
        self.categories.get(category).copied().unwrap_or(true)
    }

    /// The stream rules its highlights that send their line to another
    /// stream ([`Rule::redirect`]) are, in their names' order: each finds
    /// what its highlight finds, capitals counting as it says, in every
    /// stream, for every character; off while the highlight or its category
    /// is.
    #[must_use]
    pub fn redirects(&self) -> Vec<hydra_session::stream_rules::Rule> {
        self.rules
            .iter()
            .filter_map(|(name, rule)| {
                let to = rule
                    .redirect
                    .as_deref()
                    .map(str::trim)
                    .filter(|to| !to.is_empty())?;
                Some(hydra_session::stream_rules::Rule {
                    name: name.clone(),
                    text: None,
                    regex: Some(super::matcher::pattern_of(rule)?),
                    from: None,
                    fighting: false,
                    looting: false,
                    marked: false,
                    creature: Vec::new(),
                    to: to.to_owned(),
                    copy: rule.copy,
                    off: rule.off || !self.category_on(&rule.category),
                    commands: None,
                    setup: None,
                })
            })
            .collect()
    }

    /// Every highlight's [`Rule::redirect`] taken off, once
    /// [`Self::redirects`] has made the stream rules of them: a highlight
    /// that did nothing else goes. Whether any was taken.
    pub fn take_redirects(&mut self) -> bool {
        let mut taken = false;
        self.rules.retain(|_, rule| {
            if rule.redirect.is_none() && !rule.copy {
                return true;
            }
            taken = true;
            rule.redirect = None;
            rule.copy = false;
            does_more(rule)
        });
        taken
    }
}

/// Whether `rule` does anything to its line or for the player but send it
/// to another stream.
fn does_more(rule: &Rule) -> bool {
    rule.color.is_some()
        || rule.background.is_some()
        || rule.squelch
        || rule.substitute.is_some()
        || rule.flag.is_some()
        || rule.status.is_some()
        || rule.send.is_some()
        || rule.sound.is_some()
        || rule.alert.is_some()
        || rule.notify.is_some()
        || rule.push.is_some()
        || rule.speak.is_some()
        || rule.rumble.is_some()
        || rule.picture.is_some()
        || rule.timer.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A highlight that sends its line to another stream is a stream rule:
    /// its words found as it finds them, capitals and whole words as it
    /// says, off with its category; taken off, a highlight that did nothing
    /// else goes, and one that colours stays, coloured.
    #[test]
    fn a_redirect_is_a_stream_rule() {
        let mut file = HighlightFile::default();
        file.rules.insert(
            "lnet".to_owned(),
            Rule {
                category: "Chat".to_owned(),
                text: Some("[LNet] | [Merchant]".to_owned()),
                whole_word: true,
                redirect: Some(" lnet ".to_owned()),
                copy: true,
                ..Rule::default()
            },
        );
        file.rules.insert(
            "loot".to_owned(),
            Rule {
                regex: Some(r"\d+ silvers?".to_owned()),
                case_sensitive: true,
                color: Some("#ecc013".to_owned()),
                redirect: Some("loot".to_owned()),
                ..Rule::default()
            },
        );
        file.rules.insert(
            "plain".to_owned(),
            Rule {
                text: Some("Bob".to_owned()),
                color: Some("#ffffff".to_owned()),
                ..Rule::default()
            },
        );
        file.categories.insert("Chat".to_owned(), false);
        let made = file.redirects();
        let regexes: Vec<(&str, Option<&str>, &str, bool, bool)> = made
            .iter()
            .map(|rule| {
                (
                    rule.name.as_str(),
                    rule.regex.as_deref(),
                    rule.to.as_str(),
                    rule.copy,
                    rule.off,
                )
            })
            .collect();
        assert_eq!(
            regexes,
            [
                (
                    "lnet",
                    Some(r"(?i)\[LNet\]|\[Merchant\]"),
                    "lnet",
                    true,
                    true
                ),
                ("loot", Some(r"\d+ silvers?"), "loot", false, false),
            ]
        );
        assert!(made.iter().all(|rule| rule.check().is_ok()));
        assert!(file.take_redirects());
        assert!(!file.rules.contains_key("lnet"), "it did nothing else");
        let loot = &file.rules["loot"];
        assert_eq!((loot.redirect.as_deref(), loot.copy), (None, false));
        assert_eq!(loot.color.as_deref(), Some("#ecc013"));
        assert!(file.rules.contains_key("plain"));
        assert!(!file.take_redirects(), "none left");
        assert!(file.redirects().is_empty());
    }

    #[test]
    fn a_file_reads_and_writes_back_what_it_says() {
        let text = "[categories]\n\"Wrayth ignores\" = false\n\n\
                    [highlight.Nisugi]\ncategory = \"Friends\"\ntext = \"Nisugi\"\n\
                    color = \"#ecc013\"\ncase_sensitive = true\nalert = true\nnotify = \"Nisugi!\"\n\n\
                    [highlight.lnet]\nregex = '^\\[LNet\\]'\nline = true\n";
        let file = HighlightFile::parse(text).unwrap();
        let nisugi = &file.rules["Nisugi"];
        assert_eq!(nisugi.category, "Friends");
        assert_eq!(nisugi.alert, Some(Say::Line(true)));
        assert_eq!(nisugi.notify, Some(Say::Words("Nisugi!".to_owned())));
        assert!(!nisugi.whole_word && nisugi.case_sensitive);
        assert_eq!(file.rules["lnet"].category, "General");
        assert!(!file.category_on("Wrayth ignores") && file.category_on("Friends"));
        assert_eq!(HighlightFile::parse(&file.to_toml()).unwrap(), file);
        assert!(HighlightFile::parse("[highlight.x]\nlook = 3\n").is_err());
        assert_eq!(Say::Line(true).of("  a line "), Some("a line".to_owned()));
        assert_eq!(Say::Line(false).of("a line"), None);
    }
}
