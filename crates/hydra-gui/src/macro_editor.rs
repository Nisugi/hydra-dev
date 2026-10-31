//! The macro editor, on the *Macros* page in Settings: every macro on the
//! left, marked as every character's or this character's own; the one
//! chosen on the right, in a form -- its name, where it is kept, its key
//! and set, its alias word, its commands with the syntax under them and
//! read back as a sentence, the condition it runs under, and, folded,
//! its tooltip, its countdown and its states.
//!
//! Nothing is written here: the editor asks the app ([`Asked`]), which
//! writes through the character's macros files, the rest of each kept.

use std::collections::BTreeSet;

use hydra_ui::condition::{Condition, World};
use hydra_ui::hotbar::Countdowns;
use hydra_ui::hotbar::{ButtonState, IconMode, Style};
use hydra_ui::macros::{MacroDef, MacroState};

use crate::highlight_editor::when::{Live, when_live};
use crate::hotbar_editor::{Caught, caught, countdown_ui, optional, said, style_ui};
use crate::picks::Picks;

/// What the editor asks of the app.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Asked {
    /// Keep `made` in the character's own file (`own`) or every
    /// character's, in place of the macro `was`: its name, and whether it
    /// was the character's own.
    Save {
        made: Box<MacroDef>,
        own: bool,
        was: Option<(String, bool)>,
    },
    /// Take the macro called this out of the character's own file or every
    /// character's.
    Remove { name: String, own: bool },
    /// Run these commands on the character now, as the form has them.
    Try(String),
}

/// What the editor is drawn over: the character's macros, each with
/// whether it is the character's own; the character, and its state now.
pub(crate) struct View<'a, 'w> {
    pub(crate) macros: Vec<(MacroDef, bool)>,
    /// The character, by name; none while no character is in Hydra.
    pub(crate) character: Option<&'a str>,
    pub(crate) world: Option<&'a World<'w>>,
    /// The icons folder: its sheets and images, for a button's icon.
    pub(crate) folder: crate::hotbar_editor::Folder,
}

/// Whether the form holds a new macro, not yet saved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Begun {
    /// No new macro: the form shows one chosen, or asks for one.
    #[default]
    Nothing,
    /// A new macro, kept in the form whatever its name holds.
    New,
}

/// The macro editor.
#[derive(Debug, Default)]
pub(crate) struct Editor {
    /// Whether it is showing.
    pub(crate) open: bool,
    /// The macro in the form as it is kept: its name, and whether it is
    /// the character's own; none for a new one.
    chosen: Option<(String, bool)>,
    /// The macro as the form has it.
    draft: MacroDef,
    /// The macro as it was when chosen or last kept: the form's changes
    /// are what differs.
    kept: MacroDef,
    /// Where the form's macro is kept: the character's own file.
    own: bool,
    /// Whether a new macro is in the form: it stays there with its name
    /// cleared, until it is saved or another is chosen.
    begun: Begun,
    /// Waiting for a key to be pressed, for the macro's key.
    capturing: bool,
    /// The effects' names the character has had while the editor was open.
    names: BTreeSet<String>,
    /// What the editor has to say: why a save did nothing, or that it did.
    notice: Option<String>,
    /// The macros picked in the list, as name and whether own, to take away.
    picks: Picks<(String, bool)>,
}

/// What goes under the commands: a sentence, each key in the code face.
/// Each pair is words, then a key; an empty key is words alone.
const SYNTAX: [(&str, &str); 6] = [
    (
        "One command per line, or commas between. Besides commands:",
        "",
    ),
    ("waits 2 seconds,", "s2"),
    ("waits out roundtime,", "rt"),
    ("waits out cast time,", "ct"),
    ("changes stance with care.", "stance def"),
    ("Hover for the whole of it.", ""),
];

/// The syntax, at length, on a hover over that line.
const SYNTAX_HELP: &str = "Each piece is one of:\n\
    \u{2022} a command, sent to the game as if you typed it: weapon barrage\n\
    \u{2022} s<seconds>, a wait: s1.5 sleeps a second and a half (at most a minute)\n\
    \u{2022} rt, wait until your roundtime is over, on the game's own clock\n\
    \u{2022} ct, wait until your cast roundtime is over\n\
    \u{2022} a behaviour word, which Hydra carries out with care: stance off sends \
    nothing when you already stand there, waits out roundtime, and goes guarded \
    first through a cast roundtime\n\n\
    A comma or a new line ends a piece. A comma inside double quotes or brackets \
    is kept, so a Lich command keeps its Ruby. Write \\, to keep a comma in speech: \
    'Hello\\, friend. A piece that fails stops the chain and the story says why; \
    .stop stops a chain wherever it is.";

impl Editor {
    /// What is said under the form.
    pub(crate) fn said(&mut self, notice: String) {
        self.notice = Some(notice);
    }

    /// The form's macro was kept, where the form said.
    pub(crate) fn kept(&mut self) {
        self.chosen = Some((self.draft.name.clone(), self.own));
        self.kept = self.draft.clone();
    }

    /// The macro in the form was taken away: the form starts a new one.
    pub(crate) fn removed(&mut self) {
        *self = Self {
            open: self.open,
            names: std::mem::take(&mut self.names),
            notice: self.notice.take(),
            ..Self::default()
        };
    }

    /// The macro `made` in the form, kept in the character's own file when
    /// `own`.
    fn choose(&mut self, made: &MacroDef, own: bool) {
        self.chosen = Some((made.name.clone(), own));
        self.picks.only(&(made.name.clone(), own));
        self.draft = made.clone();
        self.kept = made.clone();
        self.own = own;
        self.capturing = false;
        self.notice = None;
    }

    /// Whether the form holds changes not kept.
    fn changed(&self) -> bool {
        self.draft != self.kept
            || self
                .chosen
                .as_ref()
                .is_some_and(|(_, own)| *own != self.own)
    }

    /// Draw the editor into `ui` over `view`. What it asks of the app.
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, view: &View<'_, '_>) -> Vec<Asked> {
        if let Some(world) = view.world {
            self.names.extend(
                world
                    .state
                    .effects
                    .iter()
                    .map(|(_, effect)| effect.text.trim().to_owned())
                    .filter(|name| !name.is_empty()),
            );
        }
        let mut asked = Vec::new();
        egui::Panel::left(egui::Id::new("macros-list"))
            .resizable(true)
            .default_size(200.0)
            .show(ui, |ui| asked.extend(self.list(ui, view)));
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("macro-form")
                .show(ui, |ui| asked.extend(self.form(ui, view)));
        });
        asked
    }

    /// The macros, each chosen by a click, several picked to take away; a
    /// new one begun.
    fn list(&mut self, ui: &mut egui::Ui, view: &View<'_, '_>) -> Vec<Asked> {
        ui.heading("Macros");
        let order: Vec<(String, bool)> = view
            .macros
            .iter()
            .map(|(made, own)| (made.name.clone(), *own))
            .collect();
        self.picks.keep(&order);
        let asked: Vec<Asked> = self
            .picks
            .remove_bar(ui, "macros")
            .into_iter()
            .map(|(name, own)| Asked::Remove { name, own })
            .collect();
        if view.macros.is_empty() {
            ui.weak("None yet.");
        }
        for (made, own) in &view.macros {
            let key = (made.name.clone(), *own);
            let chosen = self.chosen.as_ref() == Some(&key);
            let badge = if *own { "own" } else { "every" };
            let response = ui
                .selectable_label(
                    chosen || self.picks.has(&key),
                    format!("{}  [{badge}]", made.name),
                )
                .on_hover_text(if *own {
                    "This character's own: it replaces every character's macro of its name"
                } else {
                    "Every character's"
                });
            if response.clicked() && self.picks.click(ui, &key, &order) {
                self.choose(made, *own);
            }
        }
        ui.separator();
        if ui
            .button("+ New macro")
            .on_hover_text("Begin a macro: name it, give it commands, save it")
            .clicked()
        {
            let mut name = "macro".to_owned();
            let mut n = 1;
            while view.macros.iter().any(|(made, _)| made.name == name) {
                n += 1;
                name = format!("macro{n}");
            }
            *self = Self {
                open: true,
                draft: MacroDef {
                    name,
                    ..MacroDef::default()
                },
                own: view.character.is_some(),
                begun: Begun::New,
                names: std::mem::take(&mut self.names),
                ..Self::default()
            };
            self.kept = MacroDef::default();
        }
        asked
    }

    /// The macro's form, and saving.
    fn form(&mut self, ui: &mut egui::Ui, view: &View<'_, '_>) -> Vec<Asked> {
        let mut asked = Vec::new();
        if self.chosen.is_none() && self.begun == Begun::Nothing {
            ui.weak("Choose a macro on the left, or begin a new one.");
            return asked;
        }
        self.fields(ui, view);
        ui.add_space(8.0);
        ui.separator();
        self.commands(ui);
        ui.add_space(8.0);
        ui.separator();
        self.condition(ui, view);
        ui.add_space(8.0);
        ui.separator();
        self.on_a_hotbar(ui, view);
        ui.separator();
        self.advanced(ui, view);
        ui.separator();
        ui.horizontal(|ui| {
            let changed = self.changed();
            if ui
                .add_enabled(changed, egui::Button::new("Save macro"))
                .on_hover_text(
                    "Keep it where Kept for says; its key, word and button run the new one",
                )
                .clicked()
            {
                asked.push(Asked::Save {
                    made: Box::new(self.draft.clone()),
                    own: self.own,
                    was: self.chosen.clone(),
                });
            }
            if changed {
                crate::form::hint(ui, "unsaved changes");
            }
            if ui
                .add_enabled(
                    view.world.is_some() && !self.draft.chain.trim().is_empty(),
                    egui::Button::new("Try"),
                )
                .on_hover_text("Run the commands on the character now, as the form has them")
                .clicked()
            {
                asked.push(Asked::Try(self.draft.chain.clone()));
            }
            if let Some((name, own)) = &self.chosen
                && ui
                    .button("Remove macro")
                    .on_hover_text(
                        "Take it out of its file; a key or a button that names it runs nothing",
                    )
                    .clicked()
            {
                asked.push(Asked::Remove {
                    name: name.clone(),
                    own: *own,
                });
            }
        });
        if let Some(notice) = &self.notice {
            ui.label(notice);
        }
        asked
    }

    /// The macro's name, where it is kept, its key and set, its alias word.
    fn fields(&mut self, ui: &mut egui::Ui, view: &View<'_, '_>) {
        egui::Grid::new("macro-fields")
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                ui.label("Name").on_hover_text("One word: what a key, a button, .macro and the alias run it by");
                ui.add(egui::TextEdit::singleline(&mut self.draft.name).desired_width(160.0))
                    .on_hover_text("One word: what a key, a button, .macro and the alias run it by");
                ui.end_row();
                ui.label("Kept for")
                    .on_hover_text("Every character's macros are in macros.toml in the data folder; a character's own are beside its layout, and its own macro replaces everyone's of the name");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.own, false, "every character");
                    match view.character {
                        Some(name) => {
                            ui.radio_value(&mut self.own, true, format!("{name} only"));
                        }
                        None => {
                            ui.add_enabled(false, egui::RadioButton::new(false, "one character"));
                        }
                    }
                });
                ui.end_row();
                ui.label("Key")
                    .on_hover_text("A key that runs it, written as the Keybinds page writes one: F5, Ctrl+Numpad8. A keybind on the same key wins over it.");
                self.key(ui);
                ui.end_row();
                ui.label("Set")
                    .on_hover_text("The macro set the key is in, 0 to 9, as the Keybinds page switches them; every set, the key runs it whichever is in use");
                let set = self.draft.set;
                egui::ComboBox::from_id_salt("macro-set")
                    .selected_text(set.map_or_else(|| "every set".to_owned(), |set| set.to_string()))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.draft.set, None, "every set");
                        for one in 0..=9u8 {
                            ui.selectable_value(&mut self.draft.set, Some(one), one.to_string());
                        }
                    });
                ui.end_row();
                ui.label("Alias")
                    .on_hover_text("A word that runs it from the command line, and from a Lich script: kept as one of the character's aliases. A word already an alias for something else is said when the macro is saved.");
                optional(ui, &mut self.draft.alias, "none; or wb");
                ui.end_row();
            });
    }

    /// The macro's key: written, or caught from the next key pressed.
    fn key(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if self.capturing {
                ui.label("Press a key... (Escape: none)");
                if let Some(caught) = caught(ui) {
                    self.draft.key = match caught {
                        Caught::Key(key) => Some(key),
                        Caught::Escape => None,
                    };
                    self.capturing = false;
                }
                if ui.button("Stop").clicked() {
                    self.capturing = false;
                }
                return;
            }
            optional(ui, &mut self.draft.key, "none; or F5, Ctrl+Numpad8");
            if ui
                .button("Capture")
                .on_hover_text("The next key pressed becomes the macro's key")
                .clicked()
            {
                self.capturing = true;
            }
            if let Some(written) = &self.draft.key
                && let Err(why) = crate::hotbars::hotkey(written)
            {
                ui.colored_label(ui.visuals().warn_fg_color, why);
            }
        });
    }

    /// The commands, several lines tall, the syntax under them, and what
    /// they read as.
    fn commands(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("Commands").strong())
            .on_hover_text("What the macro does, a piece per line or with commas between: commands, waits, and the behaviour words");
        ui.add(
            egui::TextEdit::multiline(&mut self.draft.chain)
                .desired_rows(4)
                .desired_width(f32::INFINITY)
                .hint_text("stance off\nrt\nweapon barrage"),
        );
        // Small and faint under the box, so it is not read as part of what
        // was typed; the keys in the code face, so they stand apart.
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let small = egui::TextStyle::Small.resolve(ui.style()).size;
            for (words, key) in SYNTAX {
                if !key.is_empty() {
                    ui.label(egui::RichText::new(key).monospace().size(small));
                }
                ui.label(egui::RichText::new(words).small().weak());
            }
        })
        .response
        .on_hover_text(SYNTAX_HELP);
        if self.draft.chain.trim().is_empty() {
            return;
        }
        ui.add_space(4.0);
        match hydra_session::steps::steps(&self.draft.chain) {
            Ok(steps) => {
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new("Reads as:").weak());
                    ui.label(
                        egui::RichText::new(format!("{}.", hydra_session::steps::said(&steps)))
                            .italics(),
                    );
                });
            }
            Err(why) => {
                ui.colored_label(ui.visuals().warn_fg_color, format!("Not run: {why}."));
            }
        }
    }

    /// The condition the macro runs under, built as a trigger's *When* is.
    fn condition(&mut self, ui: &mut egui::Ui, view: &View<'_, '_>) {
        ui.label(egui::RichText::new("Runs only when").strong())
            .on_hover_text("The macro's condition. With none, it always runs. Not holding, the macro is unavailable: its button greys, and a press, its key or its word sends nothing and the story says why. A reserve is one of these: stamina at least 60. Each test is marked as it holds on the character now.");
        let names: Vec<String> = self.names.iter().cloned().collect();
        let live = Live {
            world: view.world,
            names: &names,
        };
        ui.push_id("macro-when", |ui| {
            let mut when = self.draft.when.clone().map(wrapped);
            when_live(ui, &mut when, live);
            self.draft.when = when.and_then(unwrapped);
        });
    }

    /// How a button that runs it looks: its label, its face, its icon, and
    /// its look while no state holds.
    fn on_a_hotbar(&mut self, ui: &mut egui::Ui, view: &View<'_, '_>) {
        ui.label(egui::RichText::new("On a hotbar").strong())
            .on_hover_text("A hotbar's slot holds a macro: the button shows and sends what the macro says, the same on every bar it is on");
        egui::Grid::new("macro-hotbar-fields")
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                ui.label("Label");
                optional(ui, &mut self.draft.label, "its name");
                ui.end_row();
                ui.label("Face");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.draft.icon_mode, IconMode::Text, "its label");
                    ui.radio_value(&mut self.draft.icon_mode, IconMode::Icon, "its icon")
                        .on_hover_text("Its label is said on hover");
                    ui.radio_value(&mut self.draft.icon_mode, IconMode::IconAndLabel, "both");
                });
                ui.end_row();
                if self.draft.icon_mode != IconMode::Text {
                    ui.label("Icon");
                    ui.vertical(|ui| {
                        crate::hotbar_editor::icon::icon_ui(
                            ui,
                            &mut self.draft.icon,
                            &view.folder,
                            "macro",
                        );
                    });
                    ui.end_row();
                }
            });
        egui::CollapsingHeader::new("Its look while no state holds")
            .id_salt("macro-look")
            .show(ui, |ui| {
                let mut style = self.draft.default_style.clone().unwrap_or_default();
                style_ui(ui, &mut style, &view.folder, "macro-otherwise");
                self.draft.default_style = (!style.is_plain()).then_some(style);
            });
    }

    /// Folded: the tooltip, the countdown, and the states.
    fn advanced(&mut self, ui: &mut egui::Ui, view: &View<'_, '_>) {
        let names: Vec<String> = self.names.iter().cloned().collect();
        egui::CollapsingHeader::new("Advanced")
            .id_salt("macro-advanced")
            .show(ui, |ui| {
                egui::Grid::new("macro-advanced-fields")
                    .num_columns(2)
                    .spacing([12.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("Tooltip")
                            .on_hover_text("What a hover over a button that runs it says");
                        optional(ui, &mut self.draft.tooltip, "none");
                        ui.end_row();
                        ui.label("Counts down")
                            .on_hover_text("What a button that runs it counts down on its face: the roundtime, the cast roundtime, or an effect's time left, each in its colour; with + then, the first running is shown");
                        countdown_ui(ui, &mut self.draft.countdown, &names);
                        ui.end_row();
                        ui.label("Again after")
                            .on_hover_text("Seconds that must pass after it ran before it runs again; pressed sooner, it runs nothing and the story says so. Nothing: as often as pressed.");
                        ui.horizontal(|ui| {
                            let mut spaced = self.draft.repeat_after.is_some();
                            ui.checkbox(&mut spaced, "");
                            if spaced {
                                let mut after = self.draft.repeat_after.unwrap_or(10.0);
                                ui.add(
                                    egui::DragValue::new(&mut after)
                                        .range(1.0..=3600.0)
                                        .suffix(" s"),
                                );
                                self.draft.repeat_after = Some(after);
                            } else {
                                self.draft.repeat_after = None;
                                ui.weak("as often as pressed");
                            }
                        });
                        ui.end_row();
                        ui.label("Once per room")
                            .on_hover_text("Runs once in a room: pressed again there, it runs nothing until the character has moved");
                        ui.checkbox(&mut self.draft.once_per_room, "");
                        ui.end_row();
                    });
                ui.add_space(4.0);
                self.states(ui, view, &names);
            });
    }

    /// The states: each a card said as a sentence, starred while it
    /// decides now, warned when one above always wins over it, opened to
    /// change; then those its commands suggest, and one of the
    /// player's own.
    fn states(&mut self, ui: &mut egui::Ui, view: &View<'_, '_>, names: &[String]) {
        ui.label("States")
            .on_hover_text("More logic, the first whose condition holds deciding: the macro is unavailable, or runs these commands instead of its own, and looks its own way on a hotbar. The condition above is enough for most macros.");
        let live = Live {
            world: view.world,
            names,
        };
        let as_buttons: Vec<ButtonState> = self.draft.states.iter().map(as_button).collect();
        let shadowed = said::shadowed(&as_buttons);
        let winning = view.world.and_then(|world| {
            self.draft
                .states
                .iter()
                .position(|state| state.when.holds(world))
        });
        let mut gone = None;
        for (at, state) in self.draft.states.iter_mut().enumerate() {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.push_id(("macro-state", at), |ui| {
                    ui.horizontal(|ui| {
                        if winning == Some(at) {
                            ui.colored_label(egui::Color32::from_rgb(240, 200, 60), "\u{2605}")
                                .on_hover_text("This state decides now");
                        }
                        ui.label(sentence(state));
                        if ui.button("Remove").clicked() {
                            gone = Some(at);
                        }
                    });
                    if let Some(above) = shadowed[at] {
                        ui.colored_label(
                            ui.visuals().warn_fg_color,
                            format!(
                                "Never decides: the state {} above holds whenever this does.",
                                above + 1
                            ),
                        );
                    }
                    let mut when = Some(wrapped(state.when.clone()));
                    when_live(ui, &mut when, live);
                    state.when = when
                        .and_then(unwrapped)
                        .unwrap_or(Condition::All {
                            conditions: Vec::new(),
                        });
                    ui.checkbox(&mut state.unavailable, "the macro is unavailable")
                        .on_hover_text("A press runs nothing, and the story says why");
                    let mut instead = state.chain.clone().unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.label("Instead, run").on_hover_text("Commands run in place of the macro's own, in the same language; none, the macro's own");
                        ui.add(egui::TextEdit::singleline(&mut instead).hint_text("none; or stance def"));
                    });
                    state.chain = (!instead.trim().is_empty()).then_some(instead);
                    ui.horizontal(|ui| {
                        ui.label("Counts down instead").on_hover_text("What a button that runs it counts down while this state holds; nothing, the macro's own");
                        countdown_ui(ui, &mut state.countdown, names);
                    });
                    egui::CollapsingHeader::new("Looks on a hotbar")
                        .id_salt(("macro-state-look", at))
                        .show(ui, |ui| {
                            style_ui(ui, &mut state.style, &view.folder, &format!("macro-state-{at}"));
                        });
                });
            });
        }
        if let Some(at) = gone {
            self.draft.states.remove(at);
        }
        self.add_states(ui, &as_buttons);
    }

    /// *+ State*: the states the commands suggest and one of the player's
    /// own; beside it, those suggested that `has` lacks, a click each.
    fn add_states(&mut self, ui: &mut egui::Ui, has: &[ButtonState]) {
        ui.horizontal_wrapped(|ui| {
            ui.menu_button("+ State", |ui| {
                // States its commands suggest: a spell's mana, a stance's
                // hold, roundtime.
                for offered in said::offered(&self.draft.chain) {
                    if ui.button(&offered.name).clicked() {
                        self.draft.states.push(of_button(offered.state));
                        ui.close();
                    }
                }
                ui.separator();
                if ui.button("One of your own...").clicked() {
                    self.draft.states.push(MacroState {
                        when: Condition::RtActive,
                        unavailable: true,
                        chain: None,
                        countdown: Countdowns::default(),
                        style: Style::default(),
                    });
                    ui.close();
                }
            });
            let suggested = said::suggested(&self.draft.chain, has);
            if !suggested.is_empty() {
                crate::form::hint(ui, "Suggested:");
            }
            for offered in suggested {
                if ui
                    .small_button(format!("+ {}", offered.name))
                    .on_hover_text(said::state(&offered.state))
                    .clicked()
                {
                    self.draft.states.push(of_button(offered.state));
                }
            }
        });
    }
}

/// A state as a sentence: when it holds, how it looks and what it runs,
/// and that the macro is unavailable then, when it is.
fn sentence(state: &MacroState) -> String {
    let said = said::state(&as_button(state));
    if state.unavailable {
        format!("{said} The macro is unavailable.")
    } else {
        said
    }
}

/// `state` as a button's, for what is said of it: what the macro runs
/// instead is what the button would send.
fn as_button(state: &MacroState) -> ButtonState {
    ButtonState {
        when: state.when.clone(),
        style: state.style.clone(),
        countdown: state.countdown.clone(),
        command: state.chain.clone(),
    }
}

/// A state a button's commands suggest, as a macro's: what it would send
/// instead becomes what the macro runs instead.
fn of_button(state: ButtonState) -> MacroState {
    MacroState {
        when: state.when,
        unavailable: false,
        chain: state.command,
        countdown: state.countdown,
        style: state.style,
    }
}

/// `when` as the builder takes it: a list of tests, the one test alone
/// in it.
fn wrapped(when: Condition) -> Condition {
    match when {
        all @ Condition::All { .. } => all,
        one => Condition::All {
            conditions: vec![one],
        },
    }
}

/// What the builder built, as the file keeps it: one test alone is that
/// test; none, no condition.
fn unwrapped(when: Condition) -> Option<Condition> {
    match when {
        Condition::All { conditions } if conditions.is_empty() => None,
        Condition::All { mut conditions } if conditions.len() == 1 => Some(conditions.remove(0)),
        when => Some(when),
    }
}

#[cfg(test)]
mod tests;
