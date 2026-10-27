//! Vellum's highlights read into Hydra's: a `highlights.toml` of Vellum's,
//! its global one or a character's, or several at once, as Vellum's folder
//! holds them.
//!
//! | Vellum | Hydra |
//! |---|---|
//! | `[name]`, its `pattern` | a highlight of that name, the pattern its `regex` |
//! | `fast_parse` | the pattern's words, `\|` between them, each trimmed and found as written, standing alone |
//! | `case_insensitive` | capitals count unless it is set: Vellum's default is the other way round from Hydra's |
//! | `fg`, `bg` | `color`, `background`, when `#rrggbb` |
//! | `color_entire_line` | `line` |
//! | `squelch`, `replace` | `squelch`, `substitute` |
//! | `redirect_to`, `redirect_mode` | `redirect`, and `copy` for `redirect_copy` |
//! | `sound`, `sound_volume` | `sound`, its file name alone; `volume`, as a percent |
//! | `rumble`, `category` | the same; with no category, "Vellum" |
//! | `set_status`, `status_duration`, `clear_status` | `status` |
//! | `alert` | `alert`: its banner's words, or the line; its `cooldown`; its `when`, on a highlight that does nothing else |
//! | a character's file | `characters`: that character's alone |
//!
//! Not carried, each said: `bold`, which Hydra's highlights do not have;
//! `stream`, since Hydra's apply in every stream; `window`;
//! `silent_prompt`; an alert's art, flash and placing.
//!
//! Each keeps its Vellum name, `(2)` after a name already taken. One that
//! several characters' files hold alike, as Vellum copies its defaults into
//! every character's, is one highlight, theirs together. Each carries its
//! `origin`, so importing the same again replaces what it brought rather
//! than doubling it.

use serde::Deserialize;

use super::file::{HighlightFile, Mark, Rule, Say};
use super::sound;
use crate::condition::Condition;
use crate::theme::{hex, parse_hex};

/// The category a highlight with none of its own is listed in.
const CATEGORY: &str = "Vellum";

/// One of Vellum's highlights files: its text, whose its highlights are,
/// and how it is named in what is said of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VellumFile {
    /// The file's text.
    pub text: String,
    /// The character whose file it is; none for Vellum's global file,
    /// every character's.
    pub character: Option<String>,
    /// How it is named in what is said: `Abem`, `global`.
    pub shown: String,
}

/// What an import of Vellum's highlights brought.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FromVellum {
    /// How many highlights it brought, those several characters share
    /// counted once.
    pub count: usize,
    /// How many play a sound.
    pub sounds: usize,
    /// How many an earlier import of the same had brought, replaced.
    pub replaced: usize,
    /// What was left out, each a phrase: the highlight, then what of it.
    pub notes: Vec<String>,
}

/// One of Vellum's highlights, as its file writes it. Every key is
/// optional but the pattern; one Hydra does not know is passed over.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Vellum's file writes each of these as a switch of its own"
)]
struct Entry {
    pattern: String,
    fg: Option<String>,
    bg: Option<String>,
    bold: bool,
    color_entire_line: bool,
    fast_parse: bool,
    case_insensitive: bool,
    sound: Option<String>,
    sound_volume: Option<f64>,
    rumble: Option<String>,
    category: Option<String>,
    squelch: bool,
    silent_prompt: bool,
    redirect_to: Option<String>,
    redirect_mode: Option<String>,
    replace: Option<String>,
    stream: Option<String>,
    window: Option<String>,
    set_status: Option<String>,
    status_duration: Option<f64>,
    clear_status: Option<String>,
    alert: Option<toml::Table>,
}

/// The keys of a Vellum alert Hydra's banner has no place for.
const ALERT_LEFT: [&str; 9] = [
    "art",
    "flash",
    "anchor",
    "offset",
    "duration",
    "banner_fg",
    "banner_bg",
    "color",
    "priority",
];

/// Read Vellum's highlights `files` into `file`, each highlight marked with
/// `origin`; what an earlier import from `origin` brought is replaced.
///
/// # Errors
///
/// A file is not TOML, or none holds a highlight; `file` is unchanged.
pub fn import_vellum(
    file: &mut HighlightFile,
    files: &[VellumFile],
    origin: &str,
) -> Result<FromVellum, String> {
    let mut read = Vec::new();
    for vellum in files {
        let table: toml::Table = toml::from_str(&vellum.text)
            .map_err(|why| format!("{} does not read: {}", vellum.shown, why.message()))?;
        read.push((vellum, table));
    }
    let highlights = read
        .iter()
        .flat_map(|(_, table)| table.values())
        .filter(|value| value.get("pattern").is_some())
        .count();
    if highlights == 0 {
        return Err("it holds no highlight with a pattern: not Vellum's highlights".to_owned());
    }
    let mut imported = FromVellum::default();
    let before = file.rules.len();
    file.rules
        .retain(|_, rule| rule.origin.as_deref() != Some(origin));
    imported.replaced = before - file.rules.len();
    let mut tally = Tally::default();
    // Each highlight placed by this import, by its Vellum name, under the
    // name it has here.
    let mut placed: Vec<(String, String)> = Vec::new();
    for (vellum, table) in read {
        for (name, value) in table {
            let entry = match value.try_into::<Entry>() {
                Ok(entry) if !entry.pattern.is_empty() => entry,
                Ok(_) => {
                    imported
                        .notes
                        .push(format!("{}: `{name}` has no pattern", vellum.shown));
                    continue;
                }
                Err(why) => {
                    imported.notes.push(format!(
                        "{}: `{name}` does not read: {}",
                        vellum.shown,
                        why.message()
                    ));
                    continue;
                }
            };
            let (bold, stream) = (entry.bold, entry.stream.is_some());
            let Some(mut rule) = imported.rule(&name, &entry) else {
                continue;
            };
            rule.characters = vellum.character.iter().cloned().collect();
            rule.origin = Some(origin.to_owned());
            let sounds = rule.sound.is_some();
            if imported.place(file, &mut placed, &name, rule) {
                tally.bold += usize::from(bold);
                tally.stream += usize::from(stream);
                imported.sounds += usize::from(sounds);
            }
        }
    }
    imported.notes.extend(tally.said());
    // Several characters' copies of one highlight say the same: once.
    let mut said = std::collections::BTreeSet::new();
    imported.notes.retain(|note| said.insert(note.clone()));
    Ok(imported)
}

/// What many of Vellum's highlights may carry that Hydra's cannot, counted
/// to be said once each rather than for every highlight.
#[derive(Default)]
struct Tally {
    /// Highlights that were bold.
    bold: usize,
    /// Highlights that applied in one stream alone.
    stream: usize,
}

impl Tally {
    /// A sentence for each thing counted.
    fn said(&self) -> Vec<String> {
        let mut said = Vec::new();
        if self.bold > 0 {
            said.push(format!(
                "bold, on {} highlight(s): Hydra's are never bold",
                self.bold
            ));
        }
        if self.stream > 0 {
            said.push(format!(
                "one stream alone, on {} highlight(s): they apply in every stream here",
                self.stream
            ));
        }
        said
    }
}

impl FromVellum {
    /// The highlight `entry`, named `name`, becomes; `None`, said, when it
    /// cannot be one.
    fn rule(&mut self, name: &str, entry: &Entry) -> Option<Rule> {
        // Vellum finds each of a fast highlight's words trimmed, and only
        // standing alone.
        let regex = if entry.fast_parse {
            entry
                .pattern
                .split('|')
                .map(str::trim)
                .filter(|words| !words.is_empty())
                .map(super::matcher::whole)
                .collect::<Vec<_>>()
                .join("|")
        } else {
            entry.pattern.clone()
        };
        if let Err(why) = regex::RegexBuilder::new(&regex)
            .case_insensitive(entry.case_insensitive)
            .build()
        {
            self.notes.push(format!(
                "`{name}`: the whole of it, since its pattern does not read here: {why}"
            ));
            return None;
        }
        let mut rule = Rule {
            category: entry
                .category
                .clone()
                .unwrap_or_else(|| CATEGORY.to_owned()),
            regex: Some(regex),
            case_sensitive: !entry.case_insensitive,
            line: entry.color_entire_line,
            squelch: entry.squelch,
            substitute: entry.replace.clone(),
            redirect: entry.redirect_to.clone(),
            copy: entry.redirect_mode.as_deref() == Some("redirect_copy"),
            rumble: entry.rumble.clone(),
            ..Rule::default()
        };
        rule.color = self.colour(name, entry.fg.as_deref());
        rule.background = self.colour(name, entry.bg.as_deref());
        if let Some(written) = entry
            .sound
            .as_deref()
            .filter(|sound| !sound.trim().is_empty())
        {
            match sound::imported(written) {
                Ok(file) => {
                    rule.sound = Some(file);
                    rule.volume = entry.sound_volume.map(percent);
                }
                Err(why) => self
                    .notes
                    .push(format!("`{name}`: its sound `{written}`, which {why}")),
            }
        }
        rule.status = self.status(name, entry);
        if let Some(alert) = &entry.alert {
            self.alert(name, alert, &mut rule);
        }
        if entry.window.is_some() {
            self.notes.push(format!(
                "`{name}`: its one window; its change applies everywhere here"
            ));
        }
        if entry.silent_prompt {
            self.notes.push(format!(
                "`{name}`: its quiet prompt, which Hydra has no way to keep"
            ));
        }
        if !does_something(&rule) {
            self.notes.push(format!(
                "`{name}`: the whole of it, since it does nothing Hydra can do"
            ));
            return None;
        }
        Some(rule)
    }

    /// A Vellum colour as `#rrggbb`; `None` for none, and, said, for one
    /// Hydra does not read, a colour's name among them.
    fn colour(&mut self, name: &str, written: Option<&str>) -> Option<String> {
        let written = written?.trim();
        if written.is_empty() {
            return None;
        }
        let read = parse_hex(written).map(hex);
        if read.is_none() {
            self.notes.push(format!(
                "`{name}`: its colour `{written}`, which is not #rrggbb"
            ));
        }
        read
    }

    /// The custom status `entry` lights or puts out.
    fn status(&mut self, name: &str, entry: &Entry) -> Option<Mark> {
        let set =
            entry
                .set_status
                .as_ref()
                .map(|status| match entry.status_duration.and_then(seconds) {
                    Some(seconds) => Mark::Full {
                        name: status.clone(),
                        seconds: Some(seconds),
                        clear: false,
                    },
                    None => Mark::Named(status.clone()),
                });
        let clear = entry.clear_status.as_ref().map(|status| Mark::Full {
            name: status.clone(),
            seconds: None,
            clear: true,
        });
        if set.is_some() && clear.is_some() {
            self.notes.push(format!(
                "`{name}`: the status it put out, since a trigger here lights one or puts one out"
            ));
        }
        set.or(clear)
    }

    /// `alert`, a Vellum alert, as `rule`'s banner: its words, or the line;
    /// its cooldown; and its condition, when the banner is all it does.
    fn alert(&mut self, name: &str, alert: &toml::Table, rule: &mut Rule) {
        let banner = alert
            .get("banner")
            .and_then(toml::Value::as_str)
            .filter(|words| !words.trim().is_empty());
        let left: Vec<&str> = ALERT_LEFT
            .into_iter()
            .filter(|key| alert.contains_key(*key))
            .collect();
        if !left.is_empty() {
            self.notes
                .push(format!("`{name}`: its alert's {}", left.join(", ")));
        }
        if let Some(when) = alert.get("when") {
            if does_something(rule) {
                self.notes.push(format!(
                    "`{name}`: its alert, which came only under a condition that would hold back the rest of it here"
                ));
                return;
            }
            match when.clone().try_into::<Condition>() {
                Ok(when) => rule.when = Some(when),
                Err(why) => {
                    self.notes.push(format!(
                        "`{name}`: its alert, whose condition does not read here ({})",
                        why.message()
                    ));
                    return;
                }
            }
        }
        rule.alert = Some(banner.map_or(Say::Line(true), |words| Say::Words(words.to_owned())));
        rule.cooldown = alert.get("cooldown").and_then(|cooldown| {
            cooldown
                .as_float()
                .or_else(|| cooldown.as_integer().map(seconds_of))
        });
    }

    /// `rule`, Vellum's `name`, put in `file`: joined to one this import
    /// placed under the same Vellum name and alike but for whose it is, as
    /// several characters' copies of one highlight are; or under its name,
    /// `(2)` after it when that is taken. Whether it is a highlight of its
    /// own.
    fn place(
        &mut self,
        file: &mut HighlightFile,
        placed: &mut Vec<(String, String)>,
        name: &str,
        rule: Rule,
    ) -> bool {
        let alike = placed
            .iter()
            .filter(|(vellum, _)| vellum == name)
            .find_map(|(_, here)| {
                file.rules
                    .get(here)
                    .is_some_and(|kept| same_but_whose(kept, &rule))
                    .then(|| here.clone())
            });
        if let Some(kept) = alike.and_then(|here| file.rules.get_mut(&here)) {
            if kept.characters.is_empty() || rule.characters.is_empty() {
                kept.characters.clear();
            } else {
                for character in rule.characters {
                    if !kept.characters.contains(&character) {
                        kept.characters.push(character);
                    }
                }
            }
            return false;
        }
        let mut named = name.to_owned();
        let mut count = 1;
        while file.rules.contains_key(&named) {
            count += 1;
            named = format!("{name} ({count})");
        }
        placed.push((name.to_owned(), named.clone()));
        file.rules.insert(named, rule);
        self.count += 1;
        true
    }
}

/// Whether `rule` does anything when it finds its words.
fn does_something(rule: &Rule) -> bool {
    rule.color.is_some()
        || rule.background.is_some()
        || rule.squelch
        || rule.substitute.is_some()
        || rule.redirect.is_some()
        || rule.sound.is_some()
        || rule.rumble.is_some()
        || rule.status.is_some()
        || rule.alert.is_some()
}

/// Whether `one` and `other` are the same highlight but for whose they are.
fn same_but_whose(one: &Rule, other: &Rule) -> bool {
    let whose = |rule: &Rule| Rule {
        characters: Vec::new(),
        ..rule.clone()
    };
    whose(one) == whose(other)
}

/// Vellum's volume, 0 to 1, as Hydra's percent.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "held to 0..=100 before it is cast"
)]
fn percent(volume: f64) -> u8 {
    (volume * 100.0).round().clamp(0.0, 100.0) as u8
}

/// Vellum's seconds as whole seconds, at least one; `None` for none.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "held to 1..=u32::MAX before it is cast"
)]
fn seconds(written: f64) -> Option<u32> {
    (written > 0.0).then(|| written.round().clamp(1.0, f64::from(u32::MAX)) as u32)
}

/// A whole number of seconds as Hydra's.
#[expect(clippy::cast_precision_loss, reason = "a cooldown's seconds")]
fn seconds_of(whole: i64) -> f64 {
    whole as f64
}

#[cfg(test)]
mod tests;
