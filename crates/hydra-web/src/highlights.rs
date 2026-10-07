//! The highlights on the page: each listed with what the page edits of it,
//! and the page's changes made as the window's editor makes them, at once
//! to every story and to the file with the next batch of saves.
//!
//! The page edits a highlight's words, looks, hiding, redirect, sound,
//! banner and notification. What else a highlight says (a send, a
//! condition, a timer, a flag) the page leaves as it is, and names, so the
//! player knows to change it in the window.

use std::path::Path;

use hydra_ui::highlight::{HighlightFile, Matcher, Rule, Say};
use serde::{Deserialize, Serialize};

/// The extensions a sound in the sounds folder has.
const SOUNDS: [&str; 4] = ["wav", "mp3", "ogg", "flac"];

/// What the page edits of a highlight.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each switch is one of the highlight's own"
)]
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Form {
    /// Its category.
    pub category: String,
    /// What it looks for: its words, or its pattern when `pattern`.
    pub find: String,
    /// `find` is a pattern, not words.
    pub pattern: bool,
    /// Capitals count.
    pub case_sensitive: bool,
    /// The words only where they stand alone.
    pub whole_word: bool,
    /// Its colour, `#rrggbb`; empty, none.
    pub color: String,
    /// Its ground; empty, none.
    pub background: String,
    /// It paints the whole line.
    pub line: bool,
    /// The line is hidden.
    pub squelch: bool,
    /// What is written instead of what it found; empty, nothing.
    pub substitute: String,
    /// The stream the line goes to; empty, none.
    pub redirect: String,
    /// The line redirected is kept where it was as well.
    pub copy: bool,
    /// A sound's file name; empty, none.
    pub sound: String,
    /// A banner: `None`, none; empty, the line; else its own words.
    pub alert: Option<String>,
    /// A notification, as `alert`.
    pub notify: Option<String>,
    /// Switched off.
    pub off: bool,
}

impl Form {
    /// What the page edits of `rule`.
    #[must_use]
    pub fn of(rule: &Rule) -> Self {
        let (find, pattern) = match (&rule.regex, &rule.text) {
            (Some(regex), _) => (regex.clone(), true),
            (None, text) => (text.clone().unwrap_or_default(), false),
        };
        Self {
            category: rule.category.clone(),
            find,
            pattern,
            case_sensitive: rule.case_sensitive,
            whole_word: rule.whole_word,
            color: rule.color.clone().unwrap_or_default(),
            background: rule.background.clone().unwrap_or_default(),
            line: rule.line,
            squelch: rule.squelch,
            substitute: rule.substitute.clone().unwrap_or_default(),
            redirect: rule.redirect.clone().unwrap_or_default(),
            copy: rule.copy,
            sound: rule.sound.clone().unwrap_or_default(),
            alert: said(rule.alert.as_ref()),
            notify: said(rule.notify.as_ref()),
            off: rule.off,
        }
    }

    /// `rule` with what the page edits of it as this says, the rest as it
    /// was.
    #[must_use]
    pub fn worn(&self, mut rule: Rule) -> Rule {
        let given = |said: &str| {
            let said = said.trim();
            (!said.is_empty()).then(|| said.to_owned())
        };
        let category = self.category.trim();
        rule.category = if category.is_empty() {
            "General".to_owned()
        } else {
            category.to_owned()
        };
        // A pattern is kept as written: a space at either end may be what
        // it looks for.
        let find = (!self.find.is_empty()).then(|| self.find.clone());
        (rule.text, rule.regex) = if self.pattern {
            (None, find)
        } else {
            (find, None)
        };
        rule.case_sensitive = self.case_sensitive;
        rule.whole_word = self.whole_word;
        rule.color = given(&self.color);
        rule.background = given(&self.background);
        rule.line = self.line;
        rule.squelch = self.squelch;
        rule.substitute = (!self.substitute.is_empty()).then(|| self.substitute.clone());
        rule.redirect = given(&self.redirect);
        rule.copy = self.copy;
        rule.sound = given(&self.sound);
        rule.alert = say(self.alert.as_deref());
        rule.notify = say(self.notify.as_deref());
        rule.off = self.off;
        rule
    }
}

/// A banner or notification as the form has it.
fn said(say: Option<&Say>) -> Option<String> {
    match say? {
        Say::Line(true) => Some(String::new()),
        Say::Line(false) => None,
        Say::Words(words) => Some(words.clone()),
    }
}

/// The form's banner or notification as the file has it.
fn say(said: Option<&str>) -> Option<Say> {
    let said = said?.trim();
    Some(if said.is_empty() {
        Say::Line(true)
    } else {
        Say::Words(said.to_owned())
    })
}

/// A highlight as the page lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RuleOut {
    /// Its name.
    pub name: String,
    /// What the page edits of it.
    pub form: Form,
    /// What else it says, which the page leaves as it is: `send`, `when`.
    pub more: Vec<&'static str>,
    /// Why it cannot be used, when it cannot.
    pub problem: Option<String>,
}

/// A category and whether it is switched on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CategoryOut {
    /// Its name.
    pub name: String,
    /// Switched on.
    pub on: bool,
}

/// What else `rule` says than the page edits.
fn more(rule: &Rule) -> Vec<&'static str> {
    [
        ("send", rule.send.is_some()),
        ("when", rule.when.is_some()),
        ("timer", rule.timer.is_some()),
        ("flag", rule.flag.is_some()),
        ("status", rule.status.is_some()),
        ("rumble", rule.rumble.is_some()),
        ("cooldown", rule.cooldown.is_some()),
        ("characters", !rule.characters.is_empty()),
    ]
    .into_iter()
    .filter_map(|(key, set)| set.then_some(key))
    .collect()
}

/// `file`'s categories and highlights, as the page lists them.
#[must_use]
pub fn listed(file: &HighlightFile) -> (Vec<CategoryOut>, Vec<RuleOut>) {
    let categories = file
        .category_names()
        .into_iter()
        .map(|name| CategoryOut {
            on: file.category_on(&name),
            name,
        })
        .collect();
    let rules = file
        .rules
        .iter()
        .map(|(name, rule)| RuleOut {
            name: name.clone(),
            form: Form::of(rule),
            more: more(rule),
            problem: Matcher::check_rule(name, rule).err(),
        })
        .collect();
    (categories, rules)
}

/// The sounds in the sounds folder of the data folder `data`, by file name.
#[must_use]
pub fn sounds(data: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(data.join("sounds")) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| {
            Path::new(name)
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| {
                    SOUNDS
                        .iter()
                        .any(|sound| sound.eq_ignore_ascii_case(extension))
                })
        })
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names
}

/// Keep the page's `form` as `name`, in place of the highlight called
/// `was` when it was one, everything the page does not edit of that one
/// kept. What to say of it.
///
/// # Errors
///
/// Why it was not kept.
pub fn save(
    file: &mut HighlightFile,
    (was, name): (Option<&str>, &str),
    form: &Form,
) -> Result<String, String> {
    let rule = was
        .and_then(|was| file.named(was))
        .and_then(|was| file.rules.get(was))
        .cloned()
        .unwrap_or_default();
    file.put(was, name, form.worn(rule))?;
    Ok(format!("{} saved.", name.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the page does not edit of a highlight -- its send, its
    /// condition -- is kept when the page saves it.
    #[test]
    fn a_save_keeps_what_the_page_does_not_edit() {
        let mut file = HighlightFile::parse(
            "[highlight.stun]\nregex = 'stunned'\nsend = 'stand'\napproved = 'stand'\n\
             color = '#ff0000'\nalert = true\n",
        )
        .unwrap();
        let (_, rules) = listed(&file);
        let mut form = rules[0].form.clone();
        assert_eq!(rules[0].more, ["send"]);
        assert!(form.pattern && form.find == "stunned");
        assert_eq!(form.alert.as_deref(), Some(""));
        form.color = "#00ff00".to_owned();
        form.notify = Some("Stunned!".to_owned());
        save(&mut file, (Some("stun"), "Stun"), &form).unwrap();
        let rule = &file.rules["Stun"];
        assert_eq!(rule.send.as_deref(), Some("stand"));
        assert_eq!(rule.approved.as_deref(), Some("stand"));
        assert_eq!(rule.color.as_deref(), Some("#00ff00"));
        assert_eq!(rule.alert, Some(Say::Line(true)));
        assert_eq!(rule.notify, Some(Say::Words("Stunned!".to_owned())));
        assert!(!file.rules.contains_key("stun"), "renamed");
    }

    /// A new highlight from the page is the form alone; one that cannot be
    /// built is refused.
    #[test]
    fn a_new_highlight_is_the_form_and_a_bad_one_is_refused() {
        let mut file = HighlightFile::default();
        let form = Form {
            find: "Bob".to_owned(),
            whole_word: true,
            color: "#ecc013".to_owned(),
            ..Form::default()
        };
        assert_eq!(
            save(&mut file, (None, " Bob "), &form).unwrap(),
            "Bob saved."
        );
        let rule = &file.rules["Bob"];
        assert_eq!(rule.text.as_deref(), Some("Bob"));
        assert_eq!(rule.category, "General");
        assert!(rule.regex.is_none() && rule.whole_word);
        let bad = Form {
            find: "(".to_owned(),
            pattern: true,
            ..Form::default()
        };
        assert!(save(&mut file, (None, "bad"), &bad).is_err());
        let bad = Form {
            find: "x".to_owned(),
            color: "red".to_owned(),
            ..Form::default()
        };
        assert!(save(&mut file, (None, "bad"), &bad).is_err());
        assert_eq!(file.rules.len(), 1);
    }
}
