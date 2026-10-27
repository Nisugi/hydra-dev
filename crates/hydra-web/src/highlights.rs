//! The highlights on the page: each listed with what the page edits of it,
//! and the page's changes made as the window's editor makes them, at once
//! to every story and to the file with the next batch of saves.
//!
//! The page edits all of a highlight: its words, looks, hiding, sound,
//! banner and notification, and its trigger parts -- what it sends, the
//! condition it acts under, its timer, flag and status, and the rest. A line
//! is moved to another stream by a stream rule, never a highlight.
//! A send written on the page is the one approved, as the player wrote it.

use std::path::Path;

use hydra_ui::condition::Condition;
use hydra_ui::highlight::{HighlightFile, Mark, Matcher, Rule, Say};
use serde::{Deserialize, Serialize};

/// The extensions a sound in the sounds folder has.
const SOUNDS: [&str; 4] = ["wav", "mp3", "ogg", "flac"];

/// What the page edits of a highlight.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each switch is one of the highlight's own"
)]
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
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
    /// A sound's file name; empty, none.
    pub sound: String,
    /// A banner: `None`, none; empty, the line; else its own words.
    pub alert: Option<String>,
    /// A notification, as `alert`.
    pub notify: Option<String>,
    /// A banner on each phone paired for push, as `alert`.
    #[serde(default)]
    pub push: Option<String>,
    /// Game commands sent, lines apart by `\r`; empty, none.
    pub send: String,
    /// What must hold of the character for it to act; none, nothing.
    pub when: Option<Condition>,
    /// Seconds a condition alone waits before acting again; none, 3.
    pub rearm: Option<f64>,
    /// A timer's name its words start; empty, none.
    pub timer: String,
    /// The timer's seconds unless the words say; none, none.
    pub seconds: Option<u32>,
    /// `$1`, the group the seconds are caught from; empty, none.
    pub caught: String,
    /// What a number caught is multiplied by; none, 1.
    pub times: Option<u32>,
    /// The timer's down words; empty, none.
    pub down: String,
    /// The list the timer shows in; empty, the player's own.
    pub list: String,
    /// A flag set or cleared; none, none.
    pub flag: Option<MarkForm>,
    /// A custom status lit or put out; none, none.
    pub status: Option<MarkForm>,
    /// A rumble pattern's name; empty, none.
    pub rumble: String,
    /// The picture placed in the story after the line found: an https
    /// address, a data URI, or a file in the pictures folder; empty, none.
    pub picture: String,
    /// Seconds before its sound, banner or notification comes again; none, 3.
    pub cooldown: Option<f64>,
    /// How loud the sound plays, a percent; none, 100.
    pub volume: Option<u8>,
    /// Words spoken aloud: `None`, none; empty, the line; else its own words.
    pub speak: Option<String>,
    /// Whose it is, names apart by commas; empty, everyone's.
    pub characters: String,
    /// The stream whose lines alone it looks at, as they reach it; empty,
    /// every line as it is shown.
    pub stream: String,
    /// Switched off.
    pub off: bool,
}

/// A flag or a status as the page edits it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MarkForm {
    /// The flag's or status's name.
    pub name: String,
    /// Set for this long; none, until cleared.
    pub seconds: Option<u32>,
    /// Cleared rather than set.
    pub clear: bool,
}

impl MarkForm {
    fn of(mark: &Mark) -> Self {
        match mark {
            Mark::Named(name) => Self {
                name: name.clone(),
                ..Self::default()
            },
            Mark::Full {
                name,
                seconds,
                clear,
            } => Self {
                name: name.clone(),
                seconds: *seconds,
                clear: *clear,
            },
        }
    }

    /// The mark as the file keeps it; `None` with no name.
    fn mark(&self) -> Option<Mark> {
        let name = self.name.trim();
        if name.is_empty() {
            return None;
        }
        Some(if self.seconds.is_none() && !self.clear {
            Mark::Named(name.to_owned())
        } else {
            Mark::Full {
                name: name.to_owned(),
                seconds: self.seconds,
                clear: self.clear,
            }
        })
    }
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
            sound: rule.sound.clone().unwrap_or_default(),
            alert: said(rule.alert.as_ref()),
            notify: said(rule.notify.as_ref()),
            push: said(rule.push.as_ref()),
            send: rule.send.clone().unwrap_or_default(),
            when: rule.when.clone(),
            rearm: rule.rearm,
            timer: rule.timer.clone().unwrap_or_default(),
            seconds: rule.seconds,
            caught: rule.caught.clone().unwrap_or_default(),
            times: rule.times,
            down: rule.down.clone().unwrap_or_default(),
            list: rule.list.clone().unwrap_or_default(),
            flag: rule.flag.as_ref().map(MarkForm::of),
            status: rule.status.as_ref().map(MarkForm::of),
            rumble: rule.rumble.clone().unwrap_or_default(),
            picture: rule.picture.clone().unwrap_or_default(),
            cooldown: rule.cooldown,
            volume: rule.volume,
            speak: said(rule.speak.as_ref()),
            characters: rule.characters.join(", "),
            stream: rule.stream.clone().unwrap_or_default(),
            off: rule.off,
        }
    }

    /// `rule` with what the page edits of it as this says; what an import
    /// brought stays known by its origin.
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
        rule.sound = given(&self.sound);
        rule.alert = say(self.alert.as_deref());
        rule.notify = say(self.notify.as_deref());
        rule.push = say(self.push.as_deref());
        // A send written here is the one approved: the player wrote it.
        let send = (!self.send.trim().is_empty()).then(|| self.send.clone());
        if send != rule.send {
            rule.approved.clone_from(&send);
        }
        rule.send = send;
        rule.when.clone_from(&self.when);
        rule.rearm = self
            .rearm
            .filter(|seconds| seconds.is_finite() && *seconds >= 0.0);
        rule.timer = given(&self.timer);
        rule.seconds = self.seconds;
        rule.caught = given(&self.caught);
        rule.times = self.times.filter(|times| *times > 0);
        rule.down = given(&self.down);
        rule.list = given(&self.list);
        rule.flag = self.flag.as_ref().and_then(MarkForm::mark);
        rule.status = self.status.as_ref().and_then(MarkForm::mark);
        rule.rumble = given(&self.rumble);
        rule.picture = given(&self.picture);
        rule.cooldown = self
            .cooldown
            .filter(|seconds| seconds.is_finite() && *seconds >= 0.0);
        rule.volume = self.volume.map(|volume| volume.min(100));
        rule.speak = say(self.speak.as_deref());
        rule.characters = self
            .characters
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect();
        rule.stream = given(&self.stream);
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
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RuleOut {
    /// Its name.
    pub name: String,
    /// The page's form of it.
    pub form: Form,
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

/// `text`, a highlights file from a phone, merged into `file`: each of its
/// highlights kept by name in place of one of that name, or added; each of
/// its categories' switches kept; nothing of `file` taken away. What was
/// done, or why not: a highlight that cannot be built stops the whole.
///
/// # Errors
///
/// The text does not read as a highlights file, or a highlight in it
/// cannot be built.
pub fn merge(file: &mut HighlightFile, text: &str) -> Result<String, String> {
    let from =
        HighlightFile::parse(text).map_err(|why| format!("The copy does not read: {why}"))?;
    let (mut replaced, mut added) = (0, 0);
    for (name, rule) in from.rules {
        let was = file.named(&name).map(str::to_owned);
        if was.is_some() {
            replaced += 1;
        } else {
            added += 1;
        }
        file.put(was.as_deref(), &name, rule)?;
    }
    for (category, on) in from.categories {
        file.categories.insert(category, on);
    }
    Ok(format!(
        "{added} trigger{} added, {replaced} replaced; none taken away.",
        if added == 1 { "" } else { "s" }
    ))
}

/// When the highlights file in `data` last changed, seconds since the
/// epoch; `None` with no file.
#[must_use]
pub fn changed(data: &Path) -> Option<u64> {
    std::fs::metadata(data.join(hydra_ui::highlight::FILE))
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|since| since.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A phone's copy merged in replaces what it names, adds the rest, and
    /// takes nothing away; a copy that does not read changes nothing.
    #[test]
    fn a_copy_merged_in_replaces_by_name_and_takes_nothing_away() {
        let mut file = HighlightFile::parse(
            "[categories]\nFriends = false\n[highlight.Bob]\ntext = 'Bob'\ncolor = '#ff0000'\n\
             [highlight.Kobold]\ntext = 'kobold'\n",
        )
        .unwrap();
        let said = merge(
            &mut file,
            "[categories]\nFriends = true\n[highlight.bob]\ntext = 'Bob'\ncolor = '#00ff00'\n\
             [highlight.Rat]\ntext = 'rat'\n",
        )
        .unwrap();
        assert_eq!(said, "1 trigger added, 1 replaced; none taken away.");
        assert_eq!(
            file.rules["bob"].color.as_deref(),
            Some("#00ff00"),
            "replaced, by its new spelling"
        );
        assert!(!file.rules.contains_key("Bob"));
        assert!(file.rules.contains_key("Kobold"), "kept");
        assert!(file.rules.contains_key("Rat"), "added");
        assert!(file.category_on("Friends"), "the switch copied");
        assert!(merge(&mut file, "not = [toml").is_err());
        assert_eq!(
            file.rules.len(),
            3,
            "nothing changed by a copy that does not read"
        );
    }

    /// A highlight's trigger parts come to the page in its form, and go
    /// back as the file keeps them: a send kept is still approved, one
    /// changed is approved as written.
    #[test]
    fn the_trigger_parts_round_trip_through_the_form() {
        let mut file = HighlightFile::parse(
            "[highlight.stun]\nregex = 'stunned for ([0-9]+)'\nsend = 'stand'\napproved = 'stand'\n\
             origin = 'friend.toml'\ntimer = 'stun'\nseconds = 10\ncaught = '$1'\n\
             flag = 'down'\nstatus = { name = 'hurt', seconds = 30 }\nrumble = 'short'\n\
             picture = 'ebon/pumpkin.png'\n\
             cooldown = 5.0\nvolume = 50\ncharacters = ['Nisugi']\n\
             [highlight.stun.when]\ntype = 'indicator'\nid = 'stunned'\n",
        )
        .unwrap();
        let (_, rules) = listed(&file);
        let form = rules[0].form.clone();
        assert_eq!(form.send, "stand");
        assert_eq!(
            form.when,
            Some(Condition::Indicator {
                id: "stunned".to_owned(),
                active: true
            })
        );
        assert_eq!(form.timer, "stun");
        assert_eq!(form.seconds, Some(10));
        assert_eq!(form.caught, "$1");
        assert_eq!(
            form.flag.as_ref().map(|flag| flag.name.as_str()),
            Some("down")
        );
        assert_eq!(
            form.status.as_ref().and_then(|status| status.seconds),
            Some(30)
        );
        assert_eq!(form.rumble, "short");
        assert_eq!(form.picture, "ebon/pumpkin.png");
        assert_eq!(form.cooldown, Some(5.0));
        assert_eq!(form.volume, Some(50));
        assert_eq!(form.characters, "Nisugi");
        // Saved as it came: kept as it was, the send still approved.
        save(&mut file, (Some("stun"), "stun"), &form).unwrap();
        let rule = &file.rules["stun"];
        assert_eq!(rule.approved.as_deref(), Some("stand"));
        assert_eq!(rule.flag, Some(Mark::Named("down".to_owned())));
        assert_eq!(
            rule.status,
            Some(Mark::Full {
                name: "hurt".to_owned(),
                seconds: Some(30),
                clear: false
            })
        );
        assert_eq!(rule.characters, ["Nisugi"]);
        assert_eq!(rule.picture.as_deref(), Some("ebon/pumpkin.png"));
        // A send changed on the page is the one approved.
        let mut changed = form.clone();
        changed.send = "stand\rlook".to_owned();
        changed.when = Some(Condition::All {
            conditions: vec![
                Condition::RtActive,
                Condition::Flag {
                    name: "down".to_owned(),
                    active: false,
                },
            ],
        });
        changed.flag = None;
        changed.characters = "Nisugi, Ashryn".to_owned();
        save(&mut file, (Some("stun"), "stun"), &changed).unwrap();
        let rule = &file.rules["stun"];
        assert_eq!(rule.send.as_deref(), Some("stand\rlook"));
        assert_eq!(rule.approved.as_deref(), Some("stand\rlook"));
        assert!(matches!(rule.when, Some(Condition::All { .. })));
        assert_eq!(rule.flag, None);
        assert_eq!(rule.characters, ["Nisugi", "Ashryn"]);
    }

    /// The page's condition reads as the file's: the page sends the same
    /// JSON the file keeps.
    #[test]
    fn a_condition_from_the_page_reads() {
        let form: Form = serde_json::from_str(
            r#"{"when":{"type":"any","conditions":[{"type":"hand_empty","hand":"right"},{"type":"not","condition":{"type":"vital","vital":"mana","cmp":"<","value":20,"unit":"percent"}}]}}"#,
        )
        .expect("reads");
        assert!(matches!(form.when, Some(Condition::Any { .. })));
    }

    /// What the page edits of a highlight is kept when the page saves it,
    /// its other parts as they were.
    #[test]
    fn a_save_keeps_what_the_page_does_not_edit() {
        let mut file = HighlightFile::parse(
            "[highlight.stun]\nregex = 'stunned'\nsend = 'stand'\napproved = 'stand'\n\
             color = '#ff0000'\nalert = true\n",
        )
        .unwrap();
        let (_, rules) = listed(&file);
        let mut form = rules[0].form.clone();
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
