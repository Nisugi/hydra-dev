//! What a trigger does, said in a sentence from the form as it stands: what
//! it looks for and whose it is, then each thing it does, then what its
//! cooldown holds back.

use std::fmt::Write as _;

use super::{Draft, Says};

impl Draft {
    /// What the trigger in the form does, in words a player reads.
    pub(crate) fn sentence(&self) -> String {
        let Some(when) = self.when_said() else {
            return "It looks for nothing yet: give it words or a pattern to look for, or a \
                    condition under When."
                .to_owned();
        };
        let does = self.does_said();
        let mut said = if does.is_empty() {
            format!("{when}: nothing yet.")
        } else {
            format!("{when}: {}.", listed(&does))
        };
        let held = self.held_back();
        if !held.is_empty() {
            let one = matches!(held.as_slice(), [only] if only != "commands");
            let verb = if one { "comes" } else { "come" };
            let _ = write!(
                said,
                " Its {} {verb} at most once every {}.",
                listed(&held),
                seconds(self.cooldown)
            );
        }
        said
    }

    /// When it acts, and on whom: `When the game says "Bob" (whole words),
    /// on Ashryn`. `None` when it looks for nothing and has no condition.
    fn when_said(&self) -> Option<String> {
        let pattern = self.pattern.trim();
        let mut when = if pattern.is_empty() {
            self.when.as_ref()?;
            "Each time its condition comes to hold".to_owned()
        } else if self.regex {
            format!("When a line matches the pattern \"{pattern}\"")
        } else {
            let words: Vec<String> = pattern
                .split('|')
                .map(str::trim)
                .filter(|word| !word.is_empty())
                .map(|word| format!("\"{word}\""))
                .collect();
            format!("When the game says {}", words.join(" or "))
        };
        let mut how = Vec::new();
        if !pattern.is_empty() && !self.regex && self.whole_word {
            how.push("whole words");
        }
        if !pattern.is_empty() && self.case_sensitive {
            how.push("capitals as written");
        }
        if !how.is_empty() {
            let _ = write!(when, " ({})", how.join(", "));
        }
        if !pattern.is_empty() && self.when.is_some() {
            when.push_str(", while its condition holds");
        }
        let characters: Vec<&str> = self
            .characters
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .collect();
        if !characters.is_empty() {
            let _ = write!(when, ", on {}", characters.join(" or "));
        }
        Some(when)
    }

    /// Each thing it does, in the form's order.
    fn does_said(&self) -> Vec<String> {
        let mut does = Vec::new();
        if self.color.is_some() || self.background.is_some() {
            does.push(if self.line {
                "colours the whole line".to_owned()
            } else {
                "colours the words".to_owned()
            });
        }
        if self.squelch {
            does.push("hides the line".to_owned());
        }
        if !self.substitute.is_empty() {
            does.push(format!(
                "writes \"{}\" in place of what it found",
                self.substitute
            ));
        }
        let sound = self.sound.trim();
        if !sound.is_empty() {
            does.push(if self.volume == 100 {
                format!("plays {sound}")
            } else {
                format!("plays {sound} at {}%", self.volume)
            });
        }
        let (says, words) = &self.alert;
        does.extend(said(*says, words, "shows the line in a banner", |words| {
            format!("shows \"{words}\" in a banner")
        }));
        let (says, words) = &self.notify;
        does.extend(said(
            *says,
            words,
            "sends the line as a notification",
            |words| format!("sends the notification \"{words}\""),
        ));
        let (says, words) = &self.push;
        does.extend(said(
            *says,
            words,
            "pushes the line to your phone",
            |words| format!("pushes \"{words}\" to your phone"),
        ));
        let (says, words) = &self.speak;
        does.extend(said(*says, words, "reads the line aloud", |words| {
            format!("says \"{words}\" aloud")
        }));
        let rumble = self.rumble.trim();
        if !rumble.is_empty() {
            does.push(format!("rumbles the controller ({rumble})"));
        }
        if !self.picture.trim().is_empty() {
            does.push("places a picture after the line".to_owned());
        }
        does.extend(self.timer_said());
        for (kind, mark) in [("flag", &self.flag), ("status", &self.status)] {
            let name = mark.name.trim();
            if name.is_empty() {
                continue;
            }
            does.push(if mark.clear {
                format!("clears the {kind} {name}")
            } else if mark.seconds > 0 {
                format!("sets the {kind} {name} for {} s", mark.seconds)
            } else {
                format!("sets the {kind} {name}")
            });
        }
        let commands: Vec<String> = self
            .send
            .lines()
            .map(str::trim)
            .filter(|command| !command.is_empty())
            .map(|command| format!("\"{command}\""))
            .collect();
        match commands.len() {
            0 => {}
            1..=3 => does.push(format!("sends {}", listed(&commands))),
            many => does.push(format!("sends {many} commands")),
        }
        does
    }

    /// The timer it starts, how long for, and what ends it.
    fn timer_said(&self) -> Option<String> {
        let timer = self.timer.trim();
        if timer.is_empty() {
            return None;
        }
        let caught = self.caught.trim();
        let mut said = format!("starts the timer \"{timer}\"");
        if !caught.is_empty() {
            let multiplied = if self.times == 1 {
                String::new()
            } else {
                format!(" \u{d7} {}", self.times)
            };
            let _ = write!(said, " for {caught}{multiplied} s");
            if self.seconds > 0 {
                let _ = write!(said, " ({} s when the line says none)", self.seconds);
            }
        } else if self.seconds > 0 {
            let _ = write!(said, " for {} s", self.seconds);
        }
        let down = self.down.trim();
        if !down.is_empty() {
            let _ = write!(said, ", which \"{down}\" ends");
        }
        Some(said)
    }

    /// What its cooldown holds back, of what it does.
    fn held_back(&self) -> Vec<String> {
        let mut held = Vec::new();
        for (on, name) in [
            (!self.sound.trim().is_empty(), "sound"),
            (self.alert.0 != Says::Nothing, "banner"),
            (self.notify.0 != Says::Nothing, "notification"),
            (self.push.0 != Says::Nothing, "push"),
            (self.speak.0 != Says::Nothing, "speech"),
            (!self.rumble.trim().is_empty(), "rumble"),
            (!self.picture.trim().is_empty(), "picture"),
            (!self.timer.trim().is_empty(), "timer"),
            (self.sends().is_some(), "commands"),
        ] {
            if on {
                held.push(name.to_owned());
            }
        }
        held
    }
}

/// What a banner, a notification or speech says, as `line` for the line or
/// `words` for words of its own; nothing for nothing.
fn said(says: Says, words: &str, line: &str, own: impl Fn(&str) -> String) -> Option<String> {
    match says {
        Says::Nothing => None,
        Says::Words if !words.trim().is_empty() => Some(own(words.trim())),
        Says::Line | Says::Words => Some(line.to_owned()),
    }
}

/// `a`, `a and b`, `a, b and c`.
fn listed(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Seconds as a player reads them: `10 s`, `2.5 s`.
fn seconds(seconds: f64) -> String {
    if seconds.fract() == 0.0 {
        format!("{seconds:.0} s")
    } else {
        format!("{seconds:.1} s")
    }
}
