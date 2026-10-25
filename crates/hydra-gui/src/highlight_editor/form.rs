//! The form: one highlight, every part of it, and a line to try it on.

use hydra_model::state::custom_timers::List;
use hydra_ui::StyledRun;
use hydra_ui::highlight::{HighlightFile, Mark, Matcher, Rule, Say};
use hydra_ui::theme::{Rgb, hex, parse_hex};

use super::Asked;

mod kind;
mod sentence;

pub(crate) use kind::Kind;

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

/// A part of the form, folded with a line saying what is in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    /// What it looks for, whose it is, and when it acts.
    Find,
    /// What it does to the line.
    Show,
    /// How it tells the player.
    Tell,
    /// What it does beyond the line.
    Act,
}

impl Section {
    /// Every one, in the form's order.
    const ALL: [Self; 4] = [Self::Find, Self::Show, Self::Tell, Self::Act];

    /// Its header's name.
    const fn name(self) -> &'static str {
        match self {
            Self::Find => "Find it",
            Self::Show => "Show it",
            Self::Tell => "Tell me",
            Self::Act => "Do something",
        }
    }
}

/// The width of a section's first column, its labels, so the sections'
/// fields line up one under another.
const LABELS: f32 = 104.0;

/// A grid of the form's labels and fields, `id` its own. One outside the
/// sections, `outside`, has its labels' column wider by a section's
/// indent, so its fields line up with theirs.
fn grid(ui: &mut egui::Ui, (id, outside): (&str, bool), rows: impl FnOnce(&mut egui::Ui)) {
    let indent = if outside { ui.spacing().indent } else { 0.0 };
    egui::Grid::new(("highlight-form", id))
        .num_columns(2)
        .min_col_width(LABELS + indent)
        .spacing([12.0, 6.0])
        .show(ui, rows);
}

/// `words` cut to `most` characters, `...` after one cut.
fn clipped(words: &str, most: usize) -> String {
    if words.chars().count() <= most {
        return words.to_owned();
    }
    let cut: String = words.chars().take(most).collect();
    format!("{}...", cut.trim_end())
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
    /// The banner on each phone paired for push.
    push: (Says, String),
    /// What is spoken aloud.
    speak: (Says, String),
    cooldown: f64,
    characters: String,
    /// The stream whose lines alone it looks at, as they reach it; empty,
    /// every line as it is shown.
    stream: String,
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
    /// The kind *New* made it as, which hints what to look for.
    kind: Kind,
    /// New: its sections are opened as its kind needs when it is next
    /// drawn, not as the last new trigger's were left.
    fresh: bool,
}

impl Default for Draft {
    fn default() -> Self {
        Self::new(Kind::Anything)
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
            push: Says::of(rule.push.as_ref()),
            speak: Says::of(rule.speak.as_ref()),
            cooldown: rule.cooldown.unwrap_or(COOLDOWN),
            characters: rule.characters.join(", "),
            stream: rule.stream.clone().unwrap_or_default(),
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
            kind: Kind::Anything,
            fresh: false,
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
            push: self.push.0.say(&self.push.1),
            speak: self.speak.0.say(&self.speak.1),
            cooldown: ((self.cooldown - COOLDOWN).abs() > f64::EPSILON).then_some(self.cooldown),
            characters: self
                .characters
                .split(',')
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
                .collect(),
            stream: written(&self.stream),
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
            // A line is moved by a stream rule alone.
            redirect: None,
            copy: false,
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
    ///
    /// Its name and category, then its parts in four [`Section`]s, each
    /// folded with a line saying what is in it. A section opens as a
    /// trigger is chosen when the trigger uses it, Find it always; each
    /// trigger keeps its own open or folded, so another chosen opens as
    /// its own parts say.
    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        chosen: Option<&str>,
        categories: &[String],
    ) -> Vec<Asked> {
        let mut asked = Vec::new();
        ui.heading(chosen.map_or_else(|| "A new trigger".to_owned(), str::to_owned));
        if let Some(origin) = &self.origin {
            crate::form::hint(ui, format!("Brought by an import: {origin}"));
        }
        ui.label(egui::RichText::new(self.sentence()).italics());
        ui.add_space(4.0);
        grid(ui, ("what", true), |ui| self.what(ui, categories));
        let whose = chosen.unwrap_or_default();
        for section in Section::ALL {
            let header = self.header(ui, section);
            let open = section == Section::Find
                || self.uses(section)
                || self.kind.section() == Some(section);
            egui::CollapsingHeader::new(header)
                .id_salt(("trigger-section", section.name(), whose))
                .default_open(open)
                .open(self.fresh.then_some(open))
                .show(ui, |ui| {
                    grid(ui, (section.name(), false), |ui| match section {
                        Section::Find => self.find(ui),
                        Section::Show => self.show_it(ui),
                        Section::Tell => self.tell(ui),
                        Section::Act => self.act(ui),
                    });
                    if section == Section::Find {
                        self.when_ui(ui, whose);
                    }
                });
        }
        if self.limited() {
            grid(ui, ("cooldown", true), |ui| {
                ui.label("Cooldown");
                ui.add(
                    egui::DragValue::new(&mut self.cooldown)
                        .range(0.0..=3600.0)
                        .speed(0.5)
                        .suffix(" s"),
                )
                .on_hover_text(
                    "How long before its sound, banner, notification, speech, rumble, \
                     picture, timer and sends come again",
                );
                ui.end_row();
            });
        }
        ui.add_space(8.0);
        ui.separator();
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
        self.fresh = false;
        asked
    }

    /// A section's header: its name, then what is in it, the colours worn
    /// shown in them. Read aloud, the same words with a space between.
    fn header(&self, ui: &egui::Ui, section: Section) -> egui::text::LayoutJob {
        let font = egui::TextStyle::Body.resolve(ui.style());
        let small = egui::TextStyle::Small.resolve(ui.style());
        let strong = egui::TextFormat::simple(font.clone(), ui.visuals().strong_text_color());
        // The summary beside the name in the small print, so the name
        // stands and the summary is read as a note.
        let plain = |color| egui::TextFormat::simple(small.clone(), color);
        let weak = ui.visuals().weak_text_color();
        let mut job = egui::text::LayoutJob::default();
        job.append(section.name(), 0.0, strong);
        job.append(" ", 12.0, plain(weak));
        let parts = self.parts(section);
        if parts.is_empty() {
            job.append("nothing", 0.0, plain(weak));
            return job;
        }
        if section == Section::Show && (self.color.is_some() || self.background.is_some()) {
            let sample = if self.regex || self.pattern.trim().is_empty() {
                "Aa".to_owned()
            } else {
                clipped(
                    self.pattern.split('|').next().unwrap_or_default().trim(),
                    16,
                )
            };
            let rgb = |rgb: Option<Rgb>| rgb.map(|[r, g, b]| egui::Color32::from_rgb(r, g, b));
            job.append(
                &sample,
                0.0,
                egui::TextFormat {
                    color: rgb(self.color).unwrap_or_else(|| ui.visuals().text_color()),
                    background: rgb(self.background).unwrap_or_default(),
                    ..plain(weak)
                },
            );
            job.append(" ", 0.0, plain(weak));
        }
        job.append(&parts.join(" · "), 0.0, plain(weak));
        job
    }

    /// What `section` holds, in a few words each; none for nothing.
    fn parts(&self, section: Section) -> Vec<String> {
        let mut parts = Vec::new();
        let mut put = |on: bool, words: String| {
            if on {
                parts.push(words);
            }
        };
        let pattern = self.pattern.trim();
        match section {
            Section::Find => {
                let kind = if self.regex { "pattern" } else { "words" };
                put(
                    !pattern.is_empty(),
                    format!("{kind} {}", clipped(pattern, 40)),
                );
                put(
                    !pattern.is_empty() && self.case_sensitive,
                    "capitals count".to_owned(),
                );
                put(
                    !pattern.is_empty() && self.whole_word && !self.regex,
                    "whole words".to_owned(),
                );
                put(
                    pattern.is_empty() && self.when.is_some(),
                    "its condition alone".to_owned(),
                );
                put(
                    !pattern.is_empty() && self.when.is_some(),
                    "while its condition holds".to_owned(),
                );
                let characters = self.characters.trim();
                put(!characters.is_empty(), format!("for {characters}"));
                let stream = self.stream.trim();
                put(!stream.is_empty(), format!("in the {stream} stream"));
            }
            Section::Show => {
                let coloured = self.color.is_some() || self.background.is_some();
                let what = if self.line {
                    "whole line coloured"
                } else {
                    "coloured"
                };
                put(coloured, what.to_owned());
                put(self.squelch, "hidden".to_owned());
                put(
                    !self.substitute.is_empty(),
                    format!("written as {}", clipped(&self.substitute, 30)),
                );
            }
            Section::Tell => {
                let sound = self.sound.trim();
                let volume = if self.volume == 100 {
                    String::new()
                } else {
                    format!(" at {}%", self.volume)
                };
                put(!sound.is_empty(), format!("{sound}{volume}"));
                put(self.alert.0 != Says::Nothing, "banner".to_owned());
                put(self.notify.0 != Says::Nothing, "notification".to_owned());
                put(self.push.0 != Says::Nothing, "push to phone".to_owned());
                put(self.speak.0 != Says::Nothing, "speech".to_owned());
                let rumble = self.rumble.trim();
                put(!rumble.is_empty(), format!("rumble {rumble}"));
                put(!self.picture.trim().is_empty(), "picture".to_owned());
            }
            Section::Act => {
                let commands: Vec<&str> = self
                    .send
                    .lines()
                    .map(str::trim)
                    .filter(|command| !command.is_empty())
                    .collect();
                match commands.as_slice() {
                    [] => {}
                    [one] => put(true, format!("sends {}", clipped(one, 30))),
                    many => put(true, format!("sends {} commands", many.len())),
                }
                let timer = self.timer.trim();
                put(!timer.is_empty(), format!("timer {timer}"));
                for (kind, mark) in [("flag", &self.flag), ("status", &self.status)] {
                    let name = mark.name.trim();
                    let verb = if mark.clear { "clears " } else { "" };
                    put(!name.is_empty(), format!("{verb}{kind} {name}"));
                }
            }
        }
        parts
    }

    /// Whether the trigger uses `section`.
    fn uses(&self, section: Section) -> bool {
        !self.parts(section).is_empty()
    }

    /// Whether it does anything its cooldown holds back: a sound, a banner,
    /// a notification, speech, a rumble, a picture, a timer, a send.
    fn limited(&self) -> bool {
        self.uses(Section::Tell) || self.sends().is_some() || !self.timer.trim().is_empty()
    }

    /// Its name and category.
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
    }

    /// What it looks for, a line to try it on, and whose it is.
    fn find(&mut self, ui: &mut egui::Ui) {
        ui.label("Look for");
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.regex, false, "Words")
                .on_hover_text("As written; several with | between them: Nisugi | Ashryn");
            ui.radio_value(&mut self.regex, true, "A pattern")
                .on_hover_text("A regular expression, as Rust's regex reads it");
        });
        ui.end_row();
        ui.label("");
        ui.add(
            egui::TextEdit::singleline(&mut self.pattern)
                .hint_text(self.kind.hint(self.regex))
                .desired_width(f32::INFINITY),
        );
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
        // Level with its field, not halfway down what it says.
        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.label("Try it");
        });
        ui.vertical(|ui| self.try_it(ui));
        ui.end_row();
        ui.label("Characters");
        ui.add(
            egui::TextEdit::singleline(&mut self.characters)
                .hint_text("everyone's; or names, with commas"),
        );
        ui.end_row();
        ui.label("Stream");
        ui.add(
            egui::TextEdit::singleline(&mut self.stream)
                .hint_text("every line shown; or a stream's alone: lookout, combat"),
        )
        .on_hover_text(
            "Only the lines that reach this stream, as they reach it: those the game \
             sends there, those a stream rule puts there, and the lookout's new lines \
             (lookout). With no words to look for, every line there.",
        );
        ui.end_row();
    }

    /// What must hold for it to act, folded until it has something;
    /// `whose` the trigger's name, which keeps it open or folded.
    fn when_ui(&mut self, ui: &mut egui::Ui, whose: &str) {
        egui::CollapsingHeader::new("When")
            .id_salt(("highlight-when", whose))
            .default_open(self.when.is_some())
            .open(self.fresh.then_some(self.when.is_some()))
            .show(ui, |ui| {
                crate::form::hint(ui, "It acts only while this holds. With no words to look for, it acts each time this comes to hold.");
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
    }

    /// What it does to the line: its colours, the whole line, hiding it,
    /// writing it otherwise, moving it.
    fn show_it(&mut self, ui: &mut egui::Ui) {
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
        ui.label("Write instead");
        ui.add(
            egui::TextEdit::singleline(&mut self.substitute)
                .hint_text("nothing; or words: $1 a group"),
        );
        ui.end_row();
        // A line goes to another window by a stream rule, so the log and
        // every window agree where it went.
        ui.label("Move to");
        if ui
            .link("another window: a stream rule, on the Streams page")
            .on_hover_text(
                "A stream rule sends the lines it finds to a stream of their own; a right-click \
                 on a line makes one",
            )
            .clicked()
        {
            crate::editors_menu::ask_editor(ui.ctx(), crate::editors_menu::Editor::Streams);
        }
        ui.end_row();
    }

    /// How it tells the player: a sound, a banner, a notification, speech,
    /// a rumble, a picture.
    fn tell(&mut self, ui: &mut egui::Ui) {
        ui.label("Sound");
        ui.add(
            egui::TextEdit::singleline(&mut self.sound)
                .hint_text("a file name in the data folder's sounds folder"),
        );
        ui.end_row();
        if !self.sound.trim().is_empty() {
            ui.label("Volume");
            ui.add(egui::Slider::new(&mut self.volume, 0..=100).suffix("%"))
                .on_hover_text("How loud its sound plays, a percent of the window's volume");
            ui.end_row();
        }
        for (label, id, (says, words)) in [
            ("Banner", "highlight-alert", &mut self.alert),
            ("Notification", "highlight-notify", &mut self.notify),
            ("Push to phone", "highlight-push", &mut self.push),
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
    }

    /// What it does beyond the line: sends commands, starts a timer, sets a
    /// flag, lights a status.
    fn act(&mut self, ui: &mut egui::Ui) {
        ui.label("Send");
        ui.vertical(|ui| {
            ui.add(
                egui::TextEdit::multiline(&mut self.send)
                    .hint_text("game commands, one a line; $1 may fill a command's words")
                    .desired_rows(2),
            )
            .on_hover_text(
                "Never Hydra's or Lich's, and only while the character is ready to play: the cooldown below is the pace of its sends",
            );
            if self.origin.is_some() && let Some(send) = self.sends() {
                if self.approved.as_deref() == Some(send.as_str()) {
                    crate::form::hint(ui, "This send is approved.");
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
        self.timed(ui);
        ui.label("Flag");
        self.flag.show(ui, "a flag's name");
        ui.end_row();
        ui.label("Status");
        self.status.show(ui, "a status's name");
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

    /// A line to try the trigger on, and what it makes of it as it is
    /// typed: the line as it would show, what its pattern caught, and what
    /// it would do.
    fn try_it(&mut self, ui: &mut egui::Ui) {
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
        // Tried on the line as if it reached its stream.
        rule.stream = None;
        rule.off = false;
        if let Err(why) = Matcher::check_rule("this", &rule) {
            ui.colored_label(ui.visuals().warn_fg_color, why);
            return;
        }
        if self.pattern.trim().is_empty() {
            crate::form::hint(
                ui,
                "A condition alone acts as its condition comes to hold, not on a line.",
            );
            return;
        }
        // Tried as if its condition held: the window has no character here.
        if rule.when.take().is_some() {
            crate::form::hint(
                ui,
                "It acts only while its condition holds; tried here as if it did.",
            );
        }
        let caught = hydra_ui::highlight::caught(&rule, &self.test)
            .ok()
            .flatten();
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
        match &caught {
            None => said.push("It does not match this line.".to_owned()),
            Some(groups) if !groups.is_empty() => said.push(format!(
                "Caught: {}",
                groups
                    .iter()
                    .enumerate()
                    .map(|(at, group)| match group {
                        Some(words) => format!("${} \"{words}\"", at + 1),
                        None => format!("${} nothing", at + 1),
                    })
                    .collect::<Vec<_>>()
                    .join(" \u{b7} ")
            )),
            Some(_) => {}
        }
        said.extend(done(&response));
        for line in said {
            ui.label(line);
        }
    }
}

/// What `response` says a trigger does to a line and beyond, a line each:
/// hidden, its alerts, its timer, flag and status, its sends, where the
/// line goes.
fn done(response: &hydra_ui::highlight::Response) -> Vec<String> {
    let mut said = Vec::new();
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
        if let Some(push) = &fired.push {
            said.push(format!("Push to phone: {push}"));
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
    said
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
