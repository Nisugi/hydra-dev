//! The stream rules' editor, the Editors window's *Streams* page: every
//! rule down the left in the order they are tried, each switched on or off
//! where it is listed; the one chosen, or a new one, in a form on the right,
//! with a line to try its words on, and moved sooner or later there. A rule
//! made from a line a play window or a log shows (*Send lines like this
//! to*, [`Brought`]) is brought here to be looked over and saved.
//!
//! Nothing is written here: the editor asks the app ([`Asked`]), which
//! makes it to the rules every session sorts by at once, and to the file
//! with the next batch of saves (`hydra_board::stream_rules::change`).

use hydra_model::state::creature::MessageKind;
use hydra_session::player_log::MAIN;
use hydra_session::stream_rules::{FIGHT_COMMANDS, LOOT_COMMANDS, Rule, Rules, SETUP_COMMANDS};
use hydra_ui::{RunLink, StyledRun};

use crate::theme::T;

/// What the editor asks of the app. A rule is named by its place and its
/// name both, so one the file moved or renamed meanwhile is not changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    /// Keep `rule`: in place of the one at this place, of this name; or
    /// first, a new one, for none.
    Save {
        /// The place and the name of the one it was.
        at: Option<(usize, String)>,
        /// The rule.
        rule: Box<Rule>,
    },
    /// Take the one at this place, of this name, away.
    Remove(usize, String),
    /// Switch it on, `true`, or off.
    Switch(usize, String, bool),
    /// Move it one sooner in the order, `true`, or one later.
    Move(usize, String, bool),
}

impl Asked {
    /// What it asks made to `rules`: what to say of it.
    ///
    /// # Errors
    ///
    /// Why it cannot be made.
    pub(crate) fn made(&self, rules: &mut Rules) -> Result<String, String> {
        match self {
            Self::Save { at, rule } => {
                let name = rule.name.trim();
                if name.is_empty() {
                    return Err("Not saved: it needs a name.".to_owned());
                }
                rule.check().map_err(|why| format!("Not saved: {why}."))?;
                match at {
                    Some((at, was)) => {
                        let at = found(rules, *at, was)?;
                        rules.rules[at] = (**rule).clone();
                    }
                    None => rules.rules.insert(0, (**rule).clone()),
                }
                Ok(format!("{name} saved."))
            }
            Self::Remove(at, name) => {
                let at = found(rules, *at, name)?;
                rules.rules.remove(at);
                Ok(format!("{name} taken away."))
            }
            Self::Switch(at, name, on) => {
                let at = found(rules, *at, name)?;
                rules.rules[at].off = !on;
                Ok(format!("{name} {}.", if *on { "on" } else { "off" }))
            }
            Self::Move(at, name, sooner) => {
                let at = found(rules, *at, name)?;
                let to = moved(at, *sooner, rules.rules.len()).ok_or_else(|| {
                    format!(
                        "{name} is {} already.",
                        if *sooner { "first" } else { "last" }
                    )
                })?;
                rules.rules.swap(at, to);
                Ok(format!("{name} is tried {} now.", place(to)))
            }
        }
    }
}

/// The place of the rule at `at` called `name` among `rules`.
fn found(rules: &Rules, at: usize, name: &str) -> Result<usize, String> {
    rules
        .rules
        .get(at)
        .filter(|rule| rule.name == name)
        .map(|_| at)
        .ok_or_else(|| format!("{name} is not where it was: the rules changed. Choose it again."))
}

/// Where the rule at `at` of `count` goes moved one sooner, or one later;
/// none past either end.
fn moved(at: usize, sooner: bool, count: usize) -> Option<usize> {
    if sooner {
        at.checked_sub(1)
    } else {
        Some(at + 1).filter(|to| *to < count)
    }
}

/// The place `at`, from 0, as said: `first`, `2nd`, `3rd`, `4th`.
fn place(at: usize) -> String {
    let nth = at + 1;
    let suffix = match (nth % 10, nth % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    if nth == 1 {
        "first".to_owned()
    } else {
        format!("{nth}{suffix}")
    }
}

/// A rule made from a line a window shows, brought to the editor to be
/// looked over and saved: the rule, and the line, to try it on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Brought {
    /// The rule.
    pub(crate) rule: Rule,
    /// The line it was made from.
    pub(crate) line: String,
}

impl Brought {
    /// A rule for the lines like `runs` that puts them in `to`: the names
    /// the game linked in it, and its numbers, loosened
    /// (`hydra_session::stream_rules::like`); from the stream `from` alone,
    /// when it is known which the game sent the line to.
    pub(crate) fn of(from: Option<&str>, runs: &[StyledRun], to: &str) -> Self {
        let mut line = String::new();
        let mut names = Vec::new();
        for run in runs {
            let start = line.len();
            line.push_str(&run.text);
            if matches!(run.link, Some(RunLink::Object { .. })) {
                names.push(start..line.len());
            }
        }
        Self {
            rule: Rule::like(from, &line, &names, to),
            line,
        }
    }
}

/// The streams a rule can put lines in, by id and name: the game's, then
/// those of the player's own, `own`, each once; never the story.
fn streams<'a>(own: impl IntoIterator<Item = &'a str>) -> Vec<(String, String)> {
    let mut streams: Vec<(String, String)> = hydra_ui::story::STREAMS
        .iter()
        .map(|(id, name)| ((*id).to_owned(), (*name).to_owned()))
        .collect();
    for id in hydra_ui::story::own_streams(own) {
        streams.push((id.clone(), id));
    }
    streams
}

/// What a stream is called: the story for `main`, a game stream by its
/// name, one of the player's own by its id.
fn called(id: &str) -> String {
    if id == MAIN {
        return "the story".to_owned();
    }
    hydra_ui::story::STREAMS
        .iter()
        .find(|(known, _)| *known == id)
        .map_or_else(|| id.to_owned(), |(_, name)| (*name).to_owned())
}

/// The streams a line from `from` -- when it is known which -- can be sent
/// to, a button each: the game's and the player's own, `own`, but its own;
/// and one of the player's own to name. The stream picked, if one was: an
/// empty one for a stream of the player's own.
pub(crate) fn send_to(ui: &mut egui::Ui, from: Option<&str>, own: &[String]) -> Option<String> {
    let mut picked = None;
    for (id, name) in streams(own.iter().map(String::as_str)) {
        if Some(id.as_str()) == from {
            continue;
        }
        if ui.button(name).clicked() {
            picked = Some(id);
        }
    }
    if ui
        .button("A stream of your own...")
        .on_hover_text("Named in the rule")
        .clicked()
    {
        picked = Some(String::new());
    }
    picked
}

/// The form: a rule as it is edited.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each a condition or a choice of the rule's own, as the form shows it"
)]
struct Draft {
    name: String,
    /// Its words, or its regex when `regex`; nothing, for neither.
    pattern: String,
    regex: bool,
    /// The stream its lines come from; empty for any.
    from: String,
    fighting: bool,
    looting: bool,
    marked: bool,
    /// The kinds of a creature's messages, as the file spells them.
    creature: Vec<String>,
    to: String,
    copy: bool,
    off: bool,
    /// The first words of the commands that go with their chunk, a space
    /// between each: a script's attacks, or anyone's search or skin.
    commands: String,
    /// The first words of the commands that take their chunk while a
    /// hostile creature is by, a space between each.
    setup: String,
}

/// `list` a word at a time, `built_in` when it is `None`.
fn words_of(list: Option<&Vec<String>>, built_in: &[&str]) -> String {
    match list {
        Some(list) => list.join(" "),
        None => built_in.join(" "),
    }
}

/// The words of `text`, `None` when they are `built_in`'s, in any order.
fn list_of(text: &str, built_in: &[&str]) -> Option<Vec<String>> {
    let mut words: Vec<String> = text
        .split([' ', ','])
        .map(str::trim)
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    words.dedup();
    let mut sorted = words.clone();
    sorted.sort();
    let mut built: Vec<&str> = built_in.to_vec();
    built.sort_unstable();
    (sorted != built).then_some(words)
}

impl Default for Draft {
    /// A new rule: for the story's lines, putting them nowhere yet.
    fn default() -> Self {
        Self {
            name: String::new(),
            pattern: String::new(),
            regex: false,
            from: MAIN.to_owned(),
            fighting: false,
            looting: false,
            marked: false,
            creature: Vec::new(),
            to: String::new(),
            copy: false,
            off: false,
            commands: FIGHT_COMMANDS.join(" "),
            setup: SETUP_COMMANDS.join(" "),
        }
    }
}

impl Draft {
    /// `rule` in the form.
    fn of(rule: &Rule) -> Self {
        let (pattern, regex) = match (&rule.regex, &rule.text) {
            (Some(regex), _) => (regex.clone(), true),
            (None, Some(text)) => (text.clone(), false),
            (None, None) => (String::new(), false),
        };
        Self {
            name: rule.name.clone(),
            pattern,
            regex,
            from: rule.from.clone().unwrap_or_default(),
            fighting: rule.fighting,
            looting: rule.looting,
            marked: rule.marked,
            creature: rule.creature.clone(),
            to: rule.to.clone(),
            copy: rule.copy,
            off: rule.off,
            commands: words_of(rule.commands.as_ref(), rule.commands_built_in()),
            setup: words_of(rule.setup.as_ref(), SETUP_COMMANDS),
        }
    }

    /// The rule the form makes.
    fn rule(&self) -> Rule {
        let pattern = if self.regex {
            Some(self.pattern.clone()).filter(|regex| !regex.trim().is_empty())
        } else {
            Some(self.pattern.trim().to_owned()).filter(|words| !words.is_empty())
        };
        let mut rule = Rule {
            name: self.name.trim().to_owned(),
            text: pattern.clone().filter(|_| !self.regex),
            regex: pattern.filter(|_| self.regex),
            from: Some(self.from.trim().to_owned()).filter(|from| !from.is_empty()),
            fighting: self.fighting,
            looting: self.looting,
            marked: self.marked,
            creature: self.creature.clone(),
            to: self.to.trim().to_owned(),
            copy: self.copy,
            off: self.off,
            commands: None,
            setup: list_of(&self.setup, SETUP_COMMANDS),
        };
        // Either list built in, as the form began with it, is no list of the
        // rule's own: a rule ticked for loot keeps the loot words built in.
        let untouched = [FIGHT_COMMANDS, LOOT_COMMANDS]
            .iter()
            .any(|built_in| list_of(&self.commands, built_in).is_none());
        rule.commands = if untouched {
            None
        } else {
            list_of(&self.commands, rule.commands_built_in())
        };
        rule
    }

    /// What the rule does, in a sentence.
    fn sentence(&self) -> String {
        let rule = self.rule();
        let from = rule.from.as_deref().map_or_else(
            || "Lines from any stream".to_owned(),
            |from| format!("Lines from {}", called(from)),
        );
        let mut asks = Vec::new();
        if let Some(words) = &rule.text {
            let words: Vec<String> = words
                .split('|')
                .map(str::trim)
                .filter(|word| !word.is_empty())
                .map(|word| format!("\"{word}\""))
                .collect();
            asks.push(format!("holding {}", words.join(" or ")));
        }
        if let Some(regex) = &rule.regex {
            asks.push(format!("matching {regex}"));
        }
        if rule.fighting {
            asks.push("while there is fighting".to_owned());
        }
        if rule.looting {
            asks.push("while a creature is searched or skinned".to_owned());
        }
        if rule.marked {
            asks.push("that the combat reader marked".to_owned());
        }
        if !rule.creature.is_empty() {
            let kinds: Vec<String> = rule
                .creature
                .iter()
                .map(|kind| kind.replace('_', " "))
                .collect();
            asks.push(format!("that are a creature's {}", kinds.join(" or ")));
        }
        let to = if rule.to.is_empty() {
            "go nowhere yet: name the stream to put them in".to_owned()
        } else if rule.copy {
            format!("go to {} as well", called(&rule.to))
        } else {
            format!("go to {}", called(&rule.to))
        };
        let said = if asks.is_empty() {
            format!("{from} {to}.")
        } else {
            format!("{from}, {}, {to}.", asks.join(", "))
        };
        if rule.off {
            format!("Off. {said}")
        } else {
            said
        }
    }
}

/// The kinds of a creature's messages, `kinds` those ticked, as the file
/// spells them: a box each.
fn creature_kinds(ui: &mut egui::Ui, kinds: &mut Vec<String>) {
    ui.horizontal_wrapped(|ui| {
        for kind in MessageKind::ALL {
            let spelled = kind.as_str();
            let mut on = kinds.iter().any(|kept| kept == spelled);
            if ui.checkbox(&mut on, spelled.replace('_', " ")).changed() {
                kinds.retain(|kept| kept != spelled);
                if on {
                    kinds.push(spelled.to_owned());
                }
            }
        }
    });
    crate::form::hint(
        ui,
        "Its messages of the kinds ticked, as the bestiary has them: the creature known by the \
         noun the game linked.",
    );
}

/// The stream rules' editor.
#[derive(Debug, Default)]
pub(crate) struct Editor {
    /// The rule in the form, by its place and its name as kept; `None` for
    /// a new one.
    chosen: Option<(usize, String)>,
    /// The form.
    draft: Draft,
    /// A line to try its words on.
    trying: String,
    /// What the editor has to say: what a change did, or why it did not.
    notice: Option<String>,
    /// The rules picked in the list, by place and name, to take away.
    picks: crate::picks::Picks<(usize, String)>,
}

impl Editor {
    /// What is said under the form.
    pub(crate) fn said(&mut self, notice: String) {
        self.notice = Some(notice);
    }

    /// A rule made from a line, in the form as a new one, the line to try
    /// it on.
    pub(crate) fn brought(&mut self, brought: Brought) {
        self.chosen = None;
        self.draft = Draft::of(&brought.rule);
        self.trying = brought.line;
        self.notice = Some(if brought.rule.to.is_empty() {
            "Made from the line: name the stream it puts them in, look it over, and save it. \
             It is tried first."
                .to_owned()
        } else {
            "Made from the line: look it over, and save it. It is tried first.".to_owned()
        });
    }

    /// `asked` was done: the form follows the rule it was on, wherever it
    /// went.
    pub(crate) fn done(&mut self, asked: &Asked) {
        match asked {
            Asked::Save { at, rule } => {
                let at = at.as_ref().map_or(0, |(at, _)| *at);
                self.chosen = Some((at, rule.name.trim().to_owned()));
                self.draft = Draft::of(rule);
            }
            Asked::Remove(at, _) => match &mut self.chosen {
                Some((chosen, _)) if chosen == at => {
                    self.chosen = None;
                    self.draft = Draft::default();
                }
                Some((chosen, _)) if *chosen > *at => *chosen -= 1,
                _ => {}
            },
            Asked::Switch(at, _, on) => {
                if self.chosen.as_ref().is_some_and(|(chosen, _)| chosen == at) {
                    self.draft.off = !on;
                }
            }
            Asked::Move(at, _, sooner) => {
                let Some((chosen, _)) = &mut self.chosen else {
                    return;
                };
                let to = if *sooner {
                    at.saturating_sub(1)
                } else {
                    at + 1
                };
                if chosen == at {
                    *chosen = to;
                } else if *chosen == to {
                    *chosen = *at;
                }
            }
        }
    }

    /// Draw the editor into `ui` over `rules`. What it asks of the app.
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, rules: &Rules) -> Vec<Asked> {
        let mut asked = Vec::new();
        egui::Panel::left(egui::Id::new("stream-rules-list"))
            .resizable(true)
            .default_size(300.0)
            .show(ui, |ui| asked.extend(self.list(ui, rules)));
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("stream-rule-form")
                .show(ui, |ui| {
                    asked.extend(self.form(ui, rules));
                    if let Some(notice) = &self.notice {
                        ui.separator();
                        ui.label(notice.as_str());
                    }
                });
        });
        if !asked.is_empty() {
            self.notice = None;
        }
        asked
    }

    /// The list: *New*, and every rule in the order they are tried, each
    /// switched on or off where it is listed, one that cannot be used said.
    fn list(&mut self, ui: &mut egui::Ui, rules: &Rules) -> Vec<Asked> {
        let mut asked = Vec::new();
        ui.horizontal(|ui| {
            if ui
                .button("New")
                .on_hover_text("A new rule, tried first")
                .clicked()
            {
                self.chosen = None;
                self.picks.clear();
                self.draft = Draft::default();
                self.notice = None;
            }
            ui.label(format!("{} rule(s)", rules.rules.len()));
        });
        crate::form::hint(
            ui,
            "Tried in this order: the first that matches a line sorts it.",
        );
        let order: Vec<(usize, String)> = rules
            .rules
            .iter()
            .enumerate()
            .map(|(at, rule)| (at, rule.name.clone()))
            .collect();
        self.picks.keep(&order);
        let mut gone = self.picks.remove_bar(ui, "rules");
        // The latest first, so each place taken away leaves the others' as
        // they were.
        gone.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        asked.extend(gone.into_iter().map(|(at, name)| Asked::Remove(at, name)));
        ui.separator();
        let wrong = crate::theme::color(ui.ctx(), T::Wrong);
        egui::ScrollArea::vertical()
            .id_salt("stream-rules-scroll")
            .auto_shrink(false)
            .show(ui, |ui| {
                for (at, rule) in rules.rules.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let mut on = !rule.off;
                        if ui
                            .checkbox(&mut on, "")
                            .on_hover_text("On or off")
                            .changed()
                        {
                            asked.push(Asked::Switch(at, rule.name.clone(), on));
                        }
                        let chosen = self.chosen.as_ref().is_some_and(|(place, _)| *place == at);
                        let key = (at, rule.name.clone());
                        if ui
                            .selectable_label(chosen || self.picks.has(&key), &rule.name)
                            .clicked()
                            && self.picks.click(ui, &key, &order)
                            && !chosen
                        {
                            self.chosen = Some(key);
                            self.draft = Draft::of(rule);
                            self.notice = None;
                        }
                        let copied = if rule.copy { ", copied" } else { "" };
                        crate::form::hint(ui, format!("to {}{copied}", rule.to));
                        if !rule.off
                            && let Err(why) = rule.check()
                        {
                            ui.colored_label(wrong, "not used")
                                .on_hover_text(format!("It cannot be used: {why}."));
                        }
                    });
                }
            });
        asked
    }

    /// The form: every part of the rule, a line to try its words on, and
    /// *Save*, the moves and *Remove*.
    fn form(&mut self, ui: &mut egui::Ui, rules: &Rules) -> Vec<Asked> {
        let mut asked = Vec::new();
        ui.heading(
            self.chosen
                .as_ref()
                .map_or_else(|| "A new rule".to_owned(), |(_, name)| name.clone()),
        );
        ui.label(egui::RichText::new(self.draft.sentence()).italics());
        ui.add_space(4.0);
        let offered = streams(rules.rules.iter().map(|rule| rule.to.as_str()));
        egui::Grid::new("stream-rule-form")
            .num_columns(2)
            .min_col_width(104.0)
            .spacing([12.0, 6.0])
            .show(ui, |ui| self.fields(ui, &offered));
        crate::form::section(ui, "Try it");
        ui.add(
            egui::TextEdit::singleline(&mut self.trying)
                .hint_text("A line of the game's")
                .desired_width(f32::INFINITY),
        );
        if !self.trying.is_empty() {
            ui.label(self.tried());
        }
        crate::form::hint(
            ui,
            "Only its words are tried here: fighting, a mark and a creature's message are known \
             as the lines come.",
        );
        ui.add_space(8.0);
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Save").clicked() {
                asked.push(Asked::Save {
                    at: self.chosen.clone(),
                    rule: Box::new(self.draft.rule()),
                });
            }
            if let Some((at, name)) = &self.chosen {
                let count = rules.rules.len();
                for (label, sooner, about) in [
                    ("Move up", true, "Tried before the rule above it"),
                    ("Move down", false, "Tried after the rule below it"),
                ] {
                    if ui
                        .add_enabled(
                            moved(*at, sooner, count).is_some(),
                            egui::Button::new(label),
                        )
                        .on_hover_text(about)
                        .clicked()
                    {
                        asked.push(Asked::Move(*at, name.clone(), sooner));
                    }
                }
                if ui.button("Remove").clicked() {
                    asked.push(Asked::Remove(*at, name.clone()));
                }
            }
        });
        asked
    }

    /// The form's fields, a row each, the streams `offered` to choose from.
    fn fields(&mut self, ui: &mut egui::Ui, offered: &[(String, String)]) {
        let draft = &mut self.draft;
        ui.label("Name");
        ui.add(
            egui::TextEdit::singleline(&mut draft.name)
                .hint_text("What you call it")
                .desired_width(280.0),
        );
        ui.end_row();
        ui.label("Lines from");
        let shown = if draft.from.trim().is_empty() {
            "Any stream".to_owned()
        } else {
            called(draft.from.trim())
        };
        egui::ComboBox::from_id_salt("stream-rule-from")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut draft.from, String::new(), "Any stream");
                ui.selectable_value(&mut draft.from, MAIN.to_owned(), "The story");
                for (id, name) in offered {
                    ui.selectable_value(&mut draft.from, id.clone(), name);
                }
            });
        ui.end_row();
        ui.label("Holding");
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.radio_value(&mut draft.regex, false, "Words");
                ui.radio_value(&mut draft.regex, true, "A regex");
            });
            ui.add(
                egui::TextEdit::singleline(&mut draft.pattern)
                    .hint_text(if draft.regex {
                        "^A .+ howls"
                    } else {
                        "howl | shiver"
                    })
                    .desired_width(f32::INFINITY),
            );
            crate::form::hint(
                ui,
                if draft.regex {
                    "A regular expression: capitals count, unless it starts (?i)."
                } else {
                    "Words anywhere in the line, whatever their case; | between words any of \
                     which will do. None, and the rule takes lines by what else it asks."
                },
            );
        });
        ui.end_row();
        ui.label("Only when");
        ui.vertical(|ui| {
            ui.checkbox(&mut draft.fighting, "there is fighting")
                .on_hover_text(
                    "The combat reader found an attack, or what one did -- a status, a death, a \
                     stun -- in the lines up to the game's prompt",
                );
            ui.checkbox(&mut draft.looting, "a creature is searched or skinned")
                .on_hover_text("The lines up to the game's prompt hold a search or a skin");
            ui.checkbox(&mut draft.marked, "the combat reader marked the line")
                .on_hover_text("A flare, a status landing on you, a killing blow");
        });
        ui.end_row();
        if draft.looting && !draft.fighting {
            ui.label("Its commands");
            ui.vertical(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut draft.commands).desired_width(f32::INFINITY),
                );
                crate::form::hint(
                    ui,
                    "Commands starting with these words, yours or a script's, go with their \
                     search or skin, when the rule takes every line of one.",
                );
            });
            ui.end_row();
        }
        if draft.fighting {
            ui.label("Script attacks");
            ui.vertical(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut draft.commands).desired_width(f32::INFINITY),
                );
                crate::form::hint(
                    ui,
                    "A script's commands starting with these words go with their fight, when \
                     the rule takes every line of one. A spell number alone counts as incant. \
                     Your own typing stays where you typed it.",
                );
            });
            ui.end_row();
            ui.label("Setting up");
            ui.vertical(|ui| {
                ui.add(egui::TextEdit::singleline(&mut draft.setup).desired_width(f32::INFINITY));
                crate::form::hint(
                    ui,
                    "Commands starting with these words, yours or a script's, take their \
                     answer with them while a hostile creature is in the room.",
                );
            });
            ui.end_row();
        }
        ui.label("A creature's");
        ui.vertical(|ui| creature_kinds(ui, &mut draft.creature));
        ui.end_row();
        ui.label("Put in");
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut draft.to)
                    .hint_text("ambients, or one of your own: combat, loot")
                    .desired_width(240.0),
            );
            ui.menu_button("Streams", |ui| {
                for (id, name) in offered {
                    if ui.button(name).clicked() {
                        draft.to.clone_from(id);
                        ui.close();
                    }
                }
            });
        });
        ui.end_row();
        ui.label("");
        ui.checkbox(&mut draft.copy, "Keep it where the game sent it too")
            .on_hover_text("Copied, not moved: the line shows in both");
        ui.end_row();
        ui.label("");
        ui.checkbox(&mut draft.off, "Off");
        ui.end_row();
    }

    /// Whether the form's words find the line being tried, as said.
    fn tried(&self) -> String {
        let rule = self.draft.rule();
        if rule.text.is_none() && rule.regex.is_none() {
            return "It looks for no words: what else it asks decides.".to_owned();
        }
        match rule.finds(&self.trying) {
            Ok(true) => "Its words find this line.".to_owned(),
            Ok(false) => "Its words do not find this line.".to_owned(),
            Err(why) => format!("Not tried: {why}."),
        }
    }
}

#[cfg(test)]
mod tests;
