//! The form: one highlight, every part of it, and a line to try it on.

use hydra_model::state::custom_timers::List;
use hydra_ui::StyledRun;
use hydra_ui::highlight::{HighlightFile, Mark, Matcher, Rule, Say};
use hydra_ui::theme::{Rgb, hex, parse_hex};

use super::Asked;

/// What a banner or a notification says, as the form chooses it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Says {
    #[default]
    Nothing,
    Line,
    Words,
}

impl Says {
    const ALL: [Self; 3] = [Self::Nothing, Self::Line, Self::Words];

    fn name(self) -> &'static str {
        match self {
            Self::Nothing => "Nothing",
            Self::Line => "The line",
            Self::Words => "These words:",
        }
    }

    /// `say` as the form shows it, and its words.
    fn of(say: Option<&Say>) -> (Self, String) {
        match say {
            None | Some(Say::Line(false)) => (Self::Nothing, String::new()),
            Some(Say::Line(true)) => (Self::Line, String::new()),
            Some(Say::Words(words)) => (Self::Words, words.clone()),
        }
    }

    /// As the file writes it, with `words`.
    fn say(self, words: &str) -> Option<Say> {
        match self {
            Self::Nothing => None,
            Self::Line => Some(Say::Line(true)),
            Self::Words if words.trim().is_empty() => Some(Say::Line(true)),
            Self::Words => Some(Say::Words(words.trim().to_owned())),
        }
    }
}

/// The cooldown a highlight has unless it says.
const COOLDOWN: f64 = 3.0;

/// The rearm a condition alone has unless it says.
const REARM: f64 = 3.0;

/// A flag or a status as the form edits it: its name, its seconds (none
/// until cleared), or that it clears.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct MarkDraft {
    name: String,
    seconds: u32,
    clear: bool,
}

impl MarkDraft {
    fn of(mark: Option<&Mark>) -> Self {
        mark.map_or_else(Self::default, |mark| Self {
            name: mark.name().to_owned(),
            seconds: mark.seconds().unwrap_or(0),
            clear: mark.clears(),
        })
    }

    fn mark(&self) -> Option<Mark> {
        let name = self.name.trim();
        if name.is_empty() {
            return None;
        }
        Some(if self.clear {
            Mark::Full {
                name: name.to_owned(),
                seconds: None,
                clear: true,
            }
        } else if self.seconds > 0 {
            Mark::Full {
                name: name.to_owned(),
                seconds: Some(self.seconds),
                clear: false,
            }
        } else {
            Mark::Named(name.to_owned())
        })
    }

    /// Its row: the name, then set for so long or until cleared, or cleared.
    fn show(&mut self, ui: &mut egui::Ui, hint: &str) {
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.name)
                    .hint_text(hint)
                    .desired_width(140.0),
            );
            if self.name.trim().is_empty() {
                return;
            }
            ui.checkbox(&mut self.clear, "clears it");
            if !self.clear {
                ui.label("for");
                ui.add(
                    egui::DragValue::new(&mut self.seconds)
                        .range(0..=86_400)
                        .suffix(" s"),
                )
                .on_hover_text("0: until cleared");
            }
        });
    }
}

/// One highlight as the form edits it.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each switch is one of the highlight's, as the file keeps it"
)]
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Draft {
    pub(crate) name: String,
    category: String,
    /// A pattern, not words.
    regex: bool,
    pattern: String,
    case_sensitive: bool,
    whole_word: bool,
    color: Option<Rgb>,
    background: Option<Rgb>,
    line: bool,
    squelch: bool,
    sound: String,
    /// How loud the sound plays, a percent of the window's volume.
    volume: u8,
    /// The controller's rumble, by its pattern's name.
    rumble: String,
    /// The picture placed after the line found: where from.
    picture: String,
    alert: (Says, String),
    notify: (Says, String),
    /// What is spoken aloud.
    speak: (Says, String),
    cooldown: f64,
    characters: String,
    /// The timer it starts: its name, none when it starts none.
    timer: String,
    /// Its default duration, in seconds.
    seconds: u32,
    /// `$1`: the up message's number, in place of the default.
    caught: String,
    /// What that number is multiplied by.
    times: u32,
    /// Its down message.
    down: String,
    /// The list it shows in.
    list: List,
    /// Kept as it was: where an import brought it from.
    origin: Option<String>,
    /// What must hold for it to act, and a condition alone's rearm.
    when: Option<hydra_ui::condition::Condition>,
    rearm: f64,
    /// What the words found are written as instead.
    substitute: String,
    /// The stream the line goes to, and whether it stays too.
    redirect: String,
    copy: bool,
    flag: MarkDraft,
    status: MarkDraft,
    /// The game commands it sends, one a line.
    send: String,
    /// For an import's: the send approved.
    approved: Option<String>,
    /// Kept as it was: the list switches it.
    off: bool,
    /// The line to try it on.
    pub(crate) test: String,
}

impl Default for Draft {
    fn default() -> Self {
        Self::of("", &Rule::default())
    }
}

impl Draft {
    /// The highlight `rule`, called `name`, in the form.
    /// Switch the highlight in the form off, or on.
    pub(crate) fn set_off(&mut self, off: bool) {
        self.off = off;
    }

    pub(crate) fn of(name: &str, rule: &Rule) -> Self {
        Self {
            name: name.to_owned(),
            category: rule.category.clone(),
            regex: rule.regex.is_some(),
            pattern: rule
                .regex
                .clone()
                .or_else(|| rule.text.clone())
                .unwrap_or_default(),
            case_sensitive: rule.case_sensitive,
            whole_word: rule.whole_word,
            color: rule.color.as_deref().and_then(parse_hex),
            background: rule.background.as_deref().and_then(parse_hex),
            line: rule.line,
            squelch: rule.squelch,
            sound: rule.sound.clone().unwrap_or_default(),
            volume: rule.volume.unwrap_or(100).min(100),
            rumble: rule.rumble.clone().unwrap_or_default(),
            picture: rule.picture.clone().unwrap_or_default(),
            alert: Says::of(rule.alert.as_ref()),
            notify: Says::of(rule.notify.as_ref()),
            speak: Says::of(rule.speak.as_ref()),
            cooldown: rule.cooldown.unwrap_or(COOLDOWN),
            characters: rule.characters.join(", "),
            timer: rule.timer.clone().unwrap_or_default(),
            seconds: rule.seconds.unwrap_or(0),
            caught: rule.caught.clone().unwrap_or_default(),
            times: rule.times.unwrap_or(1),
            down: rule.down.clone().unwrap_or_default(),
            list: rule
                .list
                .as_deref()
                .and_then(List::named)
                .unwrap_or_default(),
            origin: rule.origin.clone(),
            when: rule.when.clone(),
            rearm: rule.rearm.unwrap_or(REARM),
            substitute: rule.substitute.clone().unwrap_or_default(),
            redirect: rule.redirect.clone().unwrap_or_default(),
            copy: rule.copy,
            flag: MarkDraft::of(rule.flag.as_ref()),
            status: MarkDraft::of(rule.status.as_ref()),
            send: rule
                .send
                .as_deref()
                .unwrap_or_default()
                .replace("\r\n", "\n")
                .replace('\r', "\n"),
            approved: rule.approved.clone(),
            off: rule.off,
            test: String::new(),
        }
    }

    /// The form as a highlight.
    pub(crate) fn rule(&self) -> Rule {
        let pattern = (!self.pattern.is_empty()).then(|| self.pattern.clone());
        let category = self.category.trim();
        Rule {
            category: if category.is_empty() {
                "General"
            } else {
                category
            }
            .to_owned(),
            text: if self.regex { None } else { pattern.clone() },
            regex: if self.regex { pattern } else { None },
            case_sensitive: self.case_sensitive,
            whole_word: self.whole_word && !self.regex,
            color: self.color.map(hex),
            background: self.background.map(hex),
            line: self.line,
            squelch: self.squelch,
            sound: (!self.sound.trim().is_empty()).then(|| self.sound.trim().to_owned()),
            volume: (self.volume != 100).then_some(self.volume),
            rumble: (!self.rumble.trim().is_empty()).then(|| self.rumble.trim().to_owned()),
            picture: written(&self.picture),
            alert: self.alert.0.say(&self.alert.1),
            notify: self.notify.0.say(&self.notify.1),
            speak: self.speak.0.say(&self.speak.1),
            cooldown: ((self.cooldown - COOLDOWN).abs() > f64::EPSILON).then_some(self.cooldown),
            characters: self
                .characters
                .split(',')
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
                .collect(),
            timer: written(&self.timer),
            seconds: (self.seconds > 0).then_some(self.seconds),
            caught: written(&self.caught),
            times: (self.times != 1).then_some(self.times),
            down: written(&self.down),
            list: (self.list != List::Custom).then(|| self.list.name().to_owned()),
            origin: self.origin.clone(),
            when: self.when.clone(),
            rearm: ((self.rearm - REARM).abs() > f64::EPSILON).then_some(self.rearm),
            substitute: (!self.substitute.is_empty()).then(|| self.substitute.clone()),
            redirect: written(&self.redirect),
            copy: self.copy && !self.redirect.trim().is_empty(),
            flag: self.flag.mark(),
            status: self.status.mark(),
            send: self.sends(),
            approved: self.approved.clone(),
            off: self.off,
        }
    }

    /// Draw the form into `ui`; `chosen` is the name the highlight is kept
    /// by, `None` for a new one, and `categories` those there are. What it
    /// asks.
    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        chosen: Option<&str>,
        categories: &[String],
    ) -> Vec<Asked> {
        let mut asked = Vec::new();
        ui.heading(chosen.map_or_else(|| "A new trigger".to_owned(), str::to_owned));
        if let Some(origin) = &self.origin {
            ui.weak(format!("Brought by an import: {origin}"));
        }
        egui::Grid::new("highlight-form")
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                self.what(ui, categories);
                self.look(ui);
                self.attention(ui);
                self.timed(ui);
                self.does(ui);
            });
        ui.add_space(6.0);
        egui::CollapsingHeader::new("When")
            .id_salt("highlight-when")
            .default_open(self.when.is_some())
            .show(ui, |ui| {
                ui.weak("It acts only while this holds. With no words to look for, it acts each time this comes to hold.");
                super::when::when_ui(ui, &mut self.when);
                if self.when.is_some() && self.pattern.trim().is_empty() {
                    ui.horizontal(|ui| {
                        ui.label("Again only once it has not held for");
                        ui.add(
                            egui::DragValue::new(&mut self.rearm)
                                .range(0.0..=3600.0)
                                .speed(0.5)
                                .suffix(" s"),
                        );
                    });
                }
            });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button("Save").clicked() {
                asked.push(Asked::Save {
                    was: chosen.map(str::to_owned),
                    name: self.name.trim().to_owned(),
                    rule: Box::new(self.rule()),
                });
            }
            if let Some(chosen) = chosen
                && ui.button("Remove").clicked()
            {
                asked.push(Asked::Remove(chosen.to_owned()));
            }
        });
        ui.separator();
        self.try_it(ui);
        asked
    }

    /// The name, the category, and what it looks for.
    fn what(&mut self, ui: &mut egui::Ui, categories: &[String]) {
        ui.label("Name");
        ui.text_edit_singleline(&mut self.name);
        ui.end_row();
        ui.label("Category");
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.category).desired_width(160.0));
            egui::ComboBox::from_id_salt("highlight-categories")
                .selected_text("")
                .width(20.0)
                .show_ui(ui, |ui| {
                    for category in categories {
                        ui.selectable_value(&mut self.category, category.clone(), category);
                    }
                });
        });
        ui.end_row();
        ui.label("Look for");
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.regex, false, "Words")
                .on_hover_text("As written; several with | between them: Nisugi | Ashryn");
            ui.radio_value(&mut self.regex, true, "A pattern")
                .on_hover_text("A regular expression, as Rust's regex reads it");
        });
        ui.end_row();
        ui.label("");
        ui.add(egui::TextEdit::singleline(&mut self.pattern).desired_width(f32::INFINITY));
        ui.end_row();
        ui.label("");
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.case_sensitive, "Capitals count");
            ui.add_enabled(
                !self.regex,
                egui::Checkbox::new(&mut self.whole_word, "Whole words only"),
            );
        });
        ui.end_row();
    }

    /// Its colours, the whole line, and hiding.
    fn look(&mut self, ui: &mut egui::Ui) {
        for (label, colour) in [
            ("Colour", &mut self.color),
            ("Background", &mut self.background),
        ] {
            ui.label(label);
            ui.horizontal(|ui| {
                let mut on = colour.is_some();
                if ui.checkbox(&mut on, "").changed() {
                    *colour = on.then_some([0xff, 0xff, 0xff]);
                }
                if let Some(rgb) = colour {
                    ui.color_edit_button_srgb(rgb);
                    ui.monospace(hex(*rgb));
                }
            });
            ui.end_row();
        }
        ui.label("");
        ui.checkbox(&mut self.line, "Colour the whole line, not only the words");
        ui.end_row();
        ui.label("");
        ui.checkbox(&mut self.squelch, "Hide the line")
            .on_hover_text("Its sound, banner and notification still come");
        ui.end_row();
    }

    /// Its sound, banner, notification, cooldown and whose it is.
    fn attention(&mut self, ui: &mut egui::Ui) {
        ui.label("Sound");
        ui.add(
            egui::TextEdit::singleline(&mut self.sound)
                .hint_text("a file name in the data folder's sounds folder"),
        );
        ui.end_row();
        ui.label("Volume");
        ui.add(egui::Slider::new(&mut self.volume, 0..=100).suffix("%"))
            .on_hover_text("How loud its sound plays, a percent of the window's volume");
        ui.end_row();
        ui.label("Rumble");
        ui.add(
            egui::TextEdit::singleline(&mut self.rumble)
                .hint_text("short, long, double, or a pattern's name"),
        )
        .on_hover_text("The game controller rumbles so");
        ui.end_row();
        ui.label("Picture");
        ui.add(
            egui::TextEdit::singleline(&mut self.picture)
                .hint_text("https address, data URI, or a file in the pictures folder"),
        )
        .on_hover_text("A picture placed in the story after the line it finds");
        ui.end_row();
        for (label, id, (says, words)) in [
            ("Banner", "highlight-alert", &mut self.alert),
            ("Notification", "highlight-notify", &mut self.notify),
            ("Speech", "highlight-speak", &mut self.speak),
        ] {
            ui.label(label);
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt(id)
                    .selected_text(says.name())
                    .show_ui(ui, |ui| {
                        for choice in Says::ALL {
                            ui.selectable_value(says, choice, choice.name());
                        }
                    });
                if *says == Says::Words {
                    ui.text_edit_singleline(words);
                }
            });
            ui.end_row();
        }
        ui.label("Cooldown");
        ui.add(
            egui::DragValue::new(&mut self.cooldown)
                .range(0.0..=3600.0)
                .speed(0.5)
                .suffix(" s"),
        )
        .on_hover_text("How long before its sound, banner or notification comes again");
        ui.end_row();
        ui.label("Characters");
        ui.add(
            egui::TextEdit::singleline(&mut self.characters)
                .hint_text("everyone's; or names, with commas"),
        );
        ui.end_row();
    }

    /// The timer it starts: its name, its default duration, the number its
    /// up message may say instead, and its down message.
    fn timed(&mut self, ui: &mut egui::Ui) {
        ui.label("Timer");
        ui.add(
            egui::TextEdit::singleline(&mut self.timer)
                .hint_text("none; or a name, which these words start"),
        )
        .on_hover_text(
            "A countdown of your own, shown by the Timers widget: .timer <name> starts it too",
        );
        ui.end_row();
        if self.timer.trim().is_empty() {
            return;
        }
        ui.label("Default duration");
        ui.add(
            egui::DragValue::new(&mut self.seconds)
                .range(0..=86_400)
                .suffix(" s"),
        );
        ui.end_row();
        ui.label("Up message says");
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.caught)
                    .desired_width(48.0)
                    .hint_text("$1"),
            )
            .on_hover_text(
                "The number a group of the pattern caught, in place of the default: $1 the first",
            );
            ui.label("times");
            ui.add(egui::DragValue::new(&mut self.times).range(1..=3600));
        });
        ui.end_row();
        ui.label("Down message");
        ui.add(egui::TextEdit::singleline(&mut self.down).hint_text("words that end it"));
        ui.end_row();
        ui.label("Shows in");
        egui::ComboBox::from_id_salt("highlight-timer-list")
            .selected_text(list_name(self.list))
            .show_ui(ui, |ui| {
                for list in List::ALL {
                    ui.selectable_value(&mut self.list, list, list_name(list));
                }
            });
        ui.end_row();
    }

    /// Its send as the file writes it: a command a line, `\r` between.
    fn sends(&self) -> Option<String> {
        let commands: Vec<&str> = self
            .send
            .lines()
            .map(str::trim)
            .filter(|command| !command.is_empty())
            .collect();
        (!commands.is_empty()).then(|| commands.join("\r"))
    }

    /// What it does to the line and beyond: rewrites it, moves it, sets a
    /// flag, lights a status, sends commands.
    fn does(&mut self, ui: &mut egui::Ui) {
        ui.label("Write instead");
        ui.add(
            egui::TextEdit::singleline(&mut self.substitute)
                .hint_text("nothing; or words: $1 a group"),
        );
        ui.end_row();
        ui.label("Move to");
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.redirect)
                    .hint_text("a stream's name")
                    .desired_width(140.0),
            )
            .on_hover_text("The line goes to that stream's windows: add a Stream widget of it");
            if !self.redirect.trim().is_empty() {
                ui.checkbox(&mut self.copy, "and keep it here");
            }
        });
        ui.end_row();
        ui.label("Flag");
        self.flag.show(ui, "a flag's name");
        ui.end_row();
        ui.label("Status");
        self.status.show(ui, "a status's name");
        ui.end_row();
        ui.label("Send");
        ui.vertical(|ui| {
            ui.add(
                egui::TextEdit::multiline(&mut self.send)
                    .hint_text("game commands, one a line; $1 may fill a command's words")
                    .desired_rows(2),
            )
            .on_hover_text(
                "Never Hydra's or Lich's: at most five commands in ten seconds, and only while the character is ready to play",
            );
            if self.origin.is_some() && let Some(send) = self.sends() {
                if self.approved.as_deref() == Some(send.as_str()) {
                    ui.weak("This send is approved.");
                } else {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        "An import brought this: its send waits for you to approve it.",
                    );
                    if ui.button("Approve this send").clicked() {
                        self.approved = Some(send);
                    }
                }
            }
        });
        ui.end_row();
    }

    /// A line to try the highlight on, and what it makes of it.
    fn try_it(&mut self, ui: &mut egui::Ui) {
        ui.strong("Try it");
        ui.add(
            egui::TextEdit::singleline(&mut self.test)
                .hint_text("Paste a line from the game")
                .desired_width(f32::INFINITY),
        );
        if self.test.is_empty() {
            return;
        }
        let mut rule = self.rule();
        rule.characters.clear();
        rule.off = false;
        if let Err(why) = Matcher::check_rule("this", &rule) {
            ui.colored_label(ui.visuals().warn_fg_color, why);
            return;
        }
        if self.pattern.trim().is_empty() {
            ui.weak("A condition alone acts as its condition comes to hold, not on a line.");
            return;
        }
        // Tried as if its condition held: the window has no character here.
        if rule.when.take().is_some() {
            ui.weak("It acts only while its condition holds; tried here as if it did.");
        }
        // Tried as if approved, so what it would send shows.
        rule.approved.clone_from(&rule.send);
        let mut file = HighlightFile::default();
        file.rules.insert("this".to_owned(), rule);
        let (matcher, _) = Matcher::new(&file, "");
        let line = [StyledRun::plain(&self.test)];
        let response = matcher.respond(&line);
        let job = crate::text::job(&response.runs, ui.style(), &crate::theme::palette(ui.ctx()));
        ui.label(job);
        let mut said = Vec::new();
        if response.runs == line && !response.squelched && response.fired.is_empty() {
            said.push("It does not match this line.".to_owned());
        }
        if response.squelched {
            said.push("The line is hidden.".to_owned());
        }
        for fired in &response.fired {
            if let Some(alert) = &fired.alert {
                said.push(format!("Banner: {alert}"));
            }
            if let Some(sound) = &fired.sound {
                said.push(format!("Sound: {sound}"));
            }
            if let Some(notify) = &fired.notify {
                said.push(format!("Notification: {notify}"));
            }
            if let Some(speak) = &fired.speak {
                said.push(format!("Speech: {speak}"));
            }
            if let Some(rumble) = &fired.rumble {
                said.push(format!("Rumble: {rumble}"));
            }
            if let Some(picture) = &fired.picture {
                said.push(format!("Picture: {picture}"));
            }
            if let Some(timing) = &fired.timer {
                said.push(match timing.seconds {
                    Some(seconds) => format!("Timer {}: {seconds} s", timing.name),
                    None => format!("Timer {}: ended", timing.name),
                });
            }
            for (what, mark) in [("Flag", &fired.flag), ("Status", &fired.status)] {
                let Some(mark) = mark else {
                    continue;
                };
                said.push(match (mark.clears(), mark.seconds()) {
                    (true, _) => format!("{what} {}: cleared", mark.name()),
                    (false, Some(seconds)) => {
                        format!("{what} {}: set for {seconds} s", mark.name())
                    }
                    (false, None) => format!("{what} {}: set", mark.name()),
                });
            }
            for command in &fired.send {
                said.push(format!("Sends: {command}"));
            }
        }
        if let Some((stream, copy)) = &response.redirect {
            said.push(if *copy {
                format!("The line goes to the {stream} stream too.")
            } else {
                format!("The line goes to the {stream} stream instead.")
            });
        }
        for line in said {
            ui.label(line);
        }
    }
}

/// `words`, trimmed, unless there are none.
fn written(words: &str) -> Option<String> {
    let words = words.trim();
    (!words.is_empty()).then(|| words.to_owned())
}

/// A timer's list as the form names it.
fn list_name(list: List) -> &'static str {
    match list {
        List::ActiveSpells => "Active spells",
        List::Buffs => "Buffs",
        List::Debuffs => "Debuffs",
        List::Cooldowns => "Cooldowns",
        List::Custom => "Custom",
    }
}
