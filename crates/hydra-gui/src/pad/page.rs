//! The settings menu's *Controller* page: the controller file's binds,
//! rumble and feel, in three tabs. On Hydra's own settings it changes every
//! character's file; on a character's, that character's own, whose binds
//! are taken over everyone's.
//!
//! **Bindings** lists every bind in effect, whose it is, what it does, and
//! whether the legend lists it. A bind is added or changed in a form: its
//! button, picked or captured by pressing it on the pad, up to two
//! modifier buttons held with it, and what it does -- commands, an action,
//! a wheel, or being a modifier itself. **Rumble** picks the pattern of each
//! moment and keeps the file's own patterns, each tried on the pad by
//! *Test*. **Tuning** is `[controller_tuning]`'s every field, written as it
//! is let go.

use super::ControllerFile;
use super::file::Bound;
use super::names::{BUTTONS, BindKey};
use super::rumble::{Buzz, Pattern, Rumble};
use super::tuning::Tuning;
use super::wheel::FireMode;
use super::write::{BindTo, ControllerChange, Tuned};
use crate::keys::{Action, Macro};

/// What the page draws from.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ControllerView<'a> {
    /// The file the page changes, as it reads.
    pub(crate) file: &'a ControllerFile,
    /// On a character's page, every character's file, beneath it.
    pub(crate) beneath: Option<&'a ControllerFile>,
    /// Where the file is, or that it is Hydra's own.
    pub(crate) from: &'a str,
    /// A pad is connected.
    pub(crate) connected: bool,
    /// The button pressed on the pad while the page waited for one.
    pub(crate) captured: Option<&'a str>,
    /// The pad's sticks, for the designer to show where one points.
    pub(crate) sticks: Option<super::Sticks>,
}

/// What the page asks.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PageAsked {
    /// A change to the file.
    Change(ControllerChange),
    /// This rumble played on the pad, to try it.
    Test(Buzz),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Bindings,
    Rumble,
    Tuning,
    Wheels,
}

/// What a bind does, as the form picks it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Kind {
    #[default]
    Commands,
    Action,
    Wheel,
    Modifier,
}

/// The form a bind is added or changed in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Form {
    button: String,
    first: String,
    second: String,
    kind: Kind,
    commands: String,
    action: String,
    wheel: String,
    /// The key it was opened on, which a change of key takes out.
    was: Option<String>,
    said: Option<String>,
}

/// The actions a bind may do: the controller's own, then Hydra's.
fn actions() -> Vec<&'static str> {
    let own = [
        "controller_overlay",
        "interact_mode",
        "interact_select",
        "menu_up",
        "menu_down",
        "menu_left",
        "menu_right",
        "menu_cancel",
    ];
    own.into_iter()
        .chain(Action::ALL.into_iter().map(Action::name))
        .collect()
}

impl Form {
    /// The form for `key`, bound to `bound`; a new one for none.
    fn of(key: Option<&str>, bound: Option<&Bound>) -> Self {
        let mut form = Self::default();
        if let Some(key) = key.and_then(BindKey::parse) {
            form.button.clone_from(&key.button);
            form.first = key.mods.first().cloned().unwrap_or_default();
            form.second = key.mods.get(1).cloned().unwrap_or_default();
            form.was = Some(key.canonical());
        }
        match bound {
            Some(Bound::Does(Macro::Send(text) | Macro::Fill(text))) => {
                form.commands.clone_from(text);
            }
            Some(Bound::Modifier) => form.kind = Kind::Modifier,
            Some(Bound::Wheel(name)) => {
                form.kind = Kind::Wheel;
                form.wheel = name.clone().unwrap_or_default();
            }
            Some(bound) => {
                form.kind = Kind::Action;
                form.action = bound.said();
            }
            None => {}
        }
        form
    }

    /// The change the form asks, or why it cannot be made.
    fn change(&self) -> Result<ControllerChange, String> {
        if self.button.is_empty() {
            return Err("Pick a button.".to_owned());
        }
        if self.first.is_empty() && !self.second.is_empty() {
            return Err("The second modifier needs a first.".to_owned());
        }
        let mods: Vec<String> = [&self.first, &self.second]
            .into_iter()
            .filter(|held| !held.is_empty())
            .cloned()
            .collect();
        if mods.contains(&self.button) {
            return Err("A button is not its own modifier.".to_owned());
        }
        if !mods.is_empty() && matches!(self.kind, Kind::Modifier | Kind::Wheel) {
            return Err("A modifier, and a wheel's button, are a button alone.".to_owned());
        }
        let key = BindKey::new(&self.button, mods).canonical();
        let to = match self.kind {
            Kind::Commands if self.commands.trim().is_empty() => {
                return Err("Write the commands it sends.".to_owned());
            }
            Kind::Commands => BindTo::Macro(self.commands.clone()),
            Kind::Action if self.action.is_empty() => return Err("Pick an action.".to_owned()),
            Kind::Action => BindTo::Action(self.action.clone()),
            Kind::Modifier => BindTo::Action("controller_modifier".to_owned()),
            Kind::Wheel => BindTo::Action(match self.wheel.trim() {
                "" => "controller_wheel".to_owned(),
                name => format!("controller_wheel:{name}"),
            }),
        };
        // A key changed takes the old one out, where it was this file's.
        Ok(ControllerChange::Bind {
            key,
            to: Some(to),
            was: self.was.clone(),
        })
    }
}

/// The page's state, which outlives a frame.
#[derive(Debug, Default)]
pub(crate) struct ControllerPage {
    tab: Tab,
    form: Option<Form>,
    /// The form waits for a button pressed on the pad.
    capturing: bool,
    /// The patterns as they are being changed, and the file's they began
    /// from: the file's changing starts them again.
    drafts: Vec<Pattern>,
    read: Vec<Pattern>,
    /// The *Wheels* tab.
    wheels: super::wheel_page::WheelEditor,
}

impl ControllerPage {
    /// Whether the page waits for a button pressed on the pad.
    pub(crate) fn waiting(&self) -> bool {
        self.capturing && self.form.is_some()
    }

    /// Draw the page over `view`: what it asks, when anything.
    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        view: &ControllerView<'_>,
    ) -> Option<PageAsked> {
        crate::form::head(ui, "Controller", Some(view.from));
        crate::form::hint(
            ui,
            if view.connected {
                "A controller is connected."
            } else {
                "No controller is connected."
            },
        );
        ui.horizontal(|ui| {
            for (tab, name) in [
                (Tab::Bindings, "Bindings"),
                (Tab::Rumble, "Rumble"),
                (Tab::Tuning, "Tuning"),
                (Tab::Wheels, "Wheels"),
            ] {
                ui.selectable_value(&mut self.tab, tab, name);
            }
        });
        ui.separator();
        let mut asked = None;
        egui::ScrollArea::vertical()
            .id_salt("controller-page")
            .show(ui, |ui| {
                asked = match self.tab {
                    Tab::Bindings => self.bindings(ui, view),
                    Tab::Rumble => self.rumble(ui, view),
                    Tab::Tuning => tuning(ui, view),
                    Tab::Wheels => self.wheels.show(ui, view),
                };
            });
        asked
    }

    /// The binds in effect, and the form.
    fn bindings(&mut self, ui: &mut egui::Ui, view: &ControllerView<'_>) -> Option<PageAsked> {
        let mut asked = None;
        if let Some(form) = &mut self.form {
            if let Some(button) = view.captured.filter(|_| self.capturing) {
                button.clone_into(&mut form.button);
                self.capturing = false;
            }
            match form_ui(ui, form, &mut self.capturing, view) {
                Some(Ok(change)) => {
                    self.form = None;
                    self.capturing = false;
                    return Some(PageAsked::Change(change));
                }
                Some(Err(why)) if why.is_empty() => {
                    self.form = None;
                    self.capturing = false;
                }
                Some(Err(why)) => form.said = Some(why),
                None => {}
            }
            ui.separator();
        } else if ui
            .button("Add a bind")
            .on_hover_text(
                "A controller button, alone or held with a modifier, and what it does: \
                 commands, an action, a wheel, or being a modifier itself",
            )
            .clicked()
        {
            self.form = Some(Form::default());
        }
        let legend = legend_of(view);
        let mut rows: Vec<(String, &Bound, bool)> = view
            .beneath
            .iter()
            .flat_map(|beneath| &beneath.binds)
            .filter(|(key, _)| !view.file.binds.contains_key(*key))
            .map(|(key, bound)| (key.clone(), bound, false))
            .chain(
                view.file
                    .binds
                    .iter()
                    .map(|(key, bound)| (key.clone(), bound, true)),
            )
            .collect();
        rows.sort_by_key(|(key, ..)| order(key));
        if let Some(now) = self.binds_grid(ui, view, rows, &legend) {
            asked = Some(now);
        }
        asked
    }

    /// The binds, a row each: whose, the bind, what it does, whether the
    /// legend lists it, and Edit and Remove. What a row asked.
    fn binds_grid(
        &mut self,
        ui: &mut egui::Ui,
        view: &ControllerView<'_>,
        rows: Vec<(String, &Bound, bool)>,
        legend: &[String],
    ) -> Option<PageAsked> {
        let mut asked = None;
        egui::Grid::new("controller-binds")
            .num_columns(5)
            .striped(true)
            .show(ui, |ui| {
                for heading in ["Whose", "Bind", "Does", "Legend", ""] {
                    crate::form::column(ui, heading);
                }
                ui.end_row();
                for (key, bound, here) in rows {
                    ui.weak(match (here, view.beneath.is_some()) {
                        (true, true) => "this character",
                        (true, false) => "everyone",
                        (false, _) => "everyone's",
                    });
                    ui.monospace(&key);
                    ui.label(match bound {
                        Bound::Does(Macro::Send(text)) => {
                            format!("sends {}", text.replace(['\r', '\n'], " ").trim())
                        }
                        other => other.said(),
                    });
                    let mut listed = legend.contains(&key);
                    if ui
                        .checkbox(&mut listed, "")
                        .on_hover_text("Listed in the legend the screen shows")
                        .changed()
                    {
                        let mut keys: Vec<String> = legend
                            .iter()
                            .filter(|listed| **listed != key)
                            .cloned()
                            .collect();
                        if listed {
                            keys.push(key.clone());
                        }
                        asked = Some(PageAsked::Change(ControllerChange::Legend(keys)));
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .small_button("Edit")
                            .on_hover_text("Change this bind")
                            .clicked()
                        {
                            self.form = Some(Form::of(Some(&key), Some(bound)));
                        }
                        if here
                            && ui
                                .small_button("Remove")
                                .on_hover_text("Take this bind out of the file")
                                .clicked()
                        {
                            asked = Some(PageAsked::Change(ControllerChange::Bind {
                                key: key.clone(),
                                to: None,
                                was: None,
                            }));
                        }
                    });
                    ui.end_row();
                }
            });
        asked
    }

    /// The moments' patterns, and the file's own.
    fn rumble(&mut self, ui: &mut egui::Ui, view: &ControllerView<'_>) -> Option<PageAsked> {
        let rumble = view
            .file
            .rumble
            .clone()
            .or_else(|| view.beneath.and_then(|beneath| beneath.rumble.clone()))
            .unwrap_or_default();
        if self.read != rumble.patterns {
            self.read.clone_from(&rumble.patterns);
            self.drafts.clone_from(&rumble.patterns);
        }
        let mut asked = None;
        let mut on = rumble.enabled;
        if ui
            .checkbox(&mut on, "Rumble")
            .on_hover_text("The controller shakes at the moments below")
            .changed()
        {
            asked = Some(PageAsked::Change(ControllerChange::RumbleOn(on)));
        }
        let names: Vec<String> = ["off", "short", "long", "double"]
            .into_iter()
            .map(str::to_owned)
            .chain(rumble.patterns.iter().map(|pattern| pattern.name.clone()))
            .collect();
        egui::Grid::new("controller-moments").show(ui, |ui| {
            for (moment, label, now) in [
                ("roundtime_end", "Roundtime ends", &rumble.roundtime_end),
                ("stunned", "Stunned", &rumble.stunned),
                ("death", "Death", &rumble.death),
            ] {
                ui.label(label);
                let mut picked = now.clone();
                // Nothing is felt with rumble off: the pattern waits for it.
                ui.add_enabled_ui(rumble.enabled, |ui| {
                    egui::ComboBox::from_id_salt(("controller-moment", moment))
                        .selected_text(picked.clone())
                        .show_ui(ui, |ui| {
                            for name in &names {
                                ui.selectable_value(&mut picked, name.clone(), name);
                            }
                        })
                        .response
                        .on_hover_text("The pattern felt at this moment; off, nothing")
                        .on_disabled_hover_text("Turn on Rumble first.");
                });
                if picked != *now {
                    asked = Some(PageAsked::Change(ControllerChange::Moment {
                        moment: moment.to_owned(),
                        pattern: picked,
                    }));
                }
                if ui
                    .small_button("Test")
                    .on_hover_text("Feel it now")
                    .clicked()
                    && let Some(buzz) = rumble.pattern(now)
                {
                    asked = Some(PageAsked::Test(buzz));
                }
                ui.end_row();
            }
        });
        crate::form::section(ui, "Patterns of your own");
        if let Some(now) = self.patterns(ui, &rumble) {
            asked = Some(now);
        }
        if ui
            .button("Add a pattern")
            .on_hover_text(
                "A pattern of your own: how hard, how long a pulse, how many, and the gap between",
            )
            .clicked()
        {
            let name = (1..=rumble.patterns.len() + 1)
                .map(|at| format!("pattern {at}"))
                .find(|name| rumble.patterns.iter().all(|pattern| pattern.name != *name))
                .unwrap_or_default();
            asked = Some(PageAsked::Change(ControllerChange::Pattern {
                at: None,
                to: Some(Pattern {
                    name,
                    strength: 0.7,
                    pulse_ms: 200,
                    pulses: 1,
                    gap_ms: 120,
                }),
            }));
        }
        asked
    }

    /// Each pattern of the file's, changed in its draft and saved.
    fn patterns(&mut self, ui: &mut egui::Ui, rumble: &Rumble) -> Option<PageAsked> {
        let mut asked = None;
        egui::Grid::new("controller-patterns").show(ui, |ui| {
            for heading in ["Name", "Strength", "Pulse", "Pulses", "Gap", ""] {
                crate::form::column(ui, heading);
            }
            ui.end_row();
            for (at, draft) in self.drafts.iter_mut().enumerate() {
                ui.add(egui::TextEdit::singleline(&mut draft.name).desired_width(100.0))
                    .on_hover_text("Its name, to choose at a moment above");
                ui.add(egui::Slider::new(&mut draft.strength, 0.05..=1.0).fixed_decimals(2))
                    .on_hover_text("How hard it shakes, 0.05 to 1");
                ui.add(
                    egui::DragValue::new(&mut draft.pulse_ms)
                        .range(20..=2000)
                        .suffix(" ms"),
                )
                .on_hover_text("How long each pulse lasts");
                ui.add(egui::DragValue::new(&mut draft.pulses).range(1..=8))
                    .on_hover_text("How many pulses");
                ui.add(
                    egui::DragValue::new(&mut draft.gap_ms)
                        .range(0..=2000)
                        .suffix(" ms"),
                )
                .on_hover_text("The quiet between pulses");
                ui.horizontal(|ui| {
                    let changed = rumble.patterns.get(at) != Some(&*draft);
                    if ui
                        .add_enabled(
                            changed && !draft.name.trim().is_empty(),
                            egui::Button::new("Save"),
                        )
                        .on_hover_text("Keep the pattern as changed")
                        .clicked()
                    {
                        asked = Some(PageAsked::Change(ControllerChange::Pattern {
                            at: Some(at),
                            to: Some(draft.clone()),
                        }));
                    }
                    if ui
                        .small_button("Test")
                        .on_hover_text("Feel it as it is in the row")
                        .clicked()
                    {
                        let tried = Rumble {
                            patterns: vec![draft.clone()],
                            ..Rumble::default()
                        };
                        if let Some(buzz) = tried.pattern(&draft.name) {
                            asked = Some(PageAsked::Test(buzz));
                        }
                    }
                    if ui
                        .small_button("Remove")
                        .on_hover_text("Take the pattern out")
                        .clicked()
                    {
                        asked = Some(PageAsked::Change(ControllerChange::Pattern {
                            at: Some(at),
                            to: None,
                        }));
                    }
                });
                ui.end_row();
            }
        });
        asked
    }
}

/// The legend in effect: the file's, else everyone's beneath it.
fn legend_of(view: &ControllerView<'_>) -> Vec<String> {
    view.file
        .overlay
        .clone()
        .or_else(|| view.beneath.and_then(|beneath| beneath.overlay.clone()))
        .unwrap_or_default()
}

/// Where a bind's key comes in the list: buttons alone first, then chords,
/// each in the buttons' order.
fn order(key: &str) -> (usize, Vec<usize>) {
    let key = BindKey::parse(key);
    let rank = |name: &str| {
        BUTTONS
            .iter()
            .position(|button| *button == name)
            .unwrap_or(BUTTONS.len())
    };
    key.map_or((usize::MAX, Vec::new()), |key| {
        (
            key.mods.len(),
            std::iter::once(&key.button)
                .chain(&key.mods)
                .map(|name| rank(name))
                .collect(),
        )
    })
}

/// The form: what it asks -- a change, why one cannot be made, or an empty
/// why for one put away.
fn form_ui(
    ui: &mut egui::Ui,
    form: &mut Form,
    capturing: &mut bool,
    view: &ControllerView<'_>,
) -> Option<Result<ControllerChange, String>> {
    let modifiers: Vec<&str> = view
        .beneath
        .iter()
        .flat_map(|beneath| &beneath.binds)
        .chain(&view.file.binds)
        .filter(|(_, bound)| **bound == Bound::Modifier)
        .map(|(key, _)| key.as_str())
        .collect();
    let mut asked = None;
    egui::Grid::new("controller-form")
        .num_columns(2)
        .show(ui, |ui| {
            ui.label("Button");
            ui.horizontal(|ui| {
                pick(
                    ui,
                    ("controller-button", "The controller button the bind is on"),
                    &mut form.button,
                    &BUTTONS,
                    false,
                );
                let label = if *capturing {
                    "Press a button…"
                } else {
                    "Capture"
                };
                if ui
                    .add_enabled(
                        view.connected,
                        egui::Button::new(label).selected(*capturing),
                    )
                    .on_hover_text("Press the button on the controller")
                    .clicked()
                {
                    *capturing = !*capturing;
                }
            });
            ui.end_row();
            held_with(ui, form, &modifiers);
            ui.label("Does");
            ui.horizontal(|ui| {
                for (kind, name, hover) in [
                    (
                        Kind::Commands,
                        "Commands",
                        "Sends commands to the game, as typed",
                    ),
                    (Kind::Action, "An action", "Runs one of Hydra's own actions"),
                    (Kind::Wheel, "A wheel", "Opens a wheel of slices to aim at"),
                    (
                        Kind::Modifier,
                        "Is a modifier",
                        "Held, it changes what other buttons do; it does nothing alone",
                    ),
                ] {
                    ui.radio_value(&mut form.kind, kind, name)
                        .on_hover_text(hover);
                }
            });
            ui.end_row();
            does(ui, form);
        });
    if let Some(said) = &form.said {
        ui.colored_label(ui.visuals().error_fg_color, said);
    }
    ui.horizontal(|ui| {
        if ui.button("Save").on_hover_text("Keep this bind").clicked() {
            asked = Some(form.change());
        }
        if ui
            .button("Cancel")
            .on_hover_text("Forget it: the binds stay as they were")
            .clicked()
        {
            asked = Some(Err(String::new()));
        }
    });
    asked
}

/// The form's Held-with row: a modifier held with the button, and a
/// second with that.
fn held_with(ui: &mut egui::Ui, form: &mut Form, modifiers: &[&str]) {
    ui.label("Held with");
    ui.horizontal(|ui| {
        let first: Vec<&str> = modifiers
            .iter()
            .copied()
            .filter(|held| *held != form.button && *held != form.second)
            .collect();
        pick(
            ui,
            (
                "controller-first",
                "A modifier button held with it; none, the button alone",
            ),
            &mut form.first,
            &first,
            true,
        );
        if form.first.is_empty() {
            form.second.clear();
        } else {
            let second: Vec<&str> = modifiers
                .iter()
                .copied()
                .filter(|held| *held != form.button && *held != form.first)
                .collect();
            pick(
                ui,
                ("controller-second", "A second modifier held with it too"),
                &mut form.second,
                &second,
                true,
            );
        }
    });
    ui.end_row();
}

/// The form's rows for what the bind does: its commands, its action, or
/// its wheel.
fn does(ui: &mut egui::Ui, form: &mut Form) {
    match form.kind {
        Kind::Commands => {
            ui.label("Sends");
            ui.add(
                egui::TextEdit::singleline(&mut form.commands)
                    .hint_text("commands; \\r between two")
                    .desired_width(280.0),
            )
            .on_hover_text("The commands sent, as typed; \\r between two");
            ui.end_row();
        }
        Kind::Action => {
            ui.label("Action");
            pick(
                ui,
                ("controller-action", "Which of Hydra's own actions it runs"),
                &mut form.action,
                &actions(),
                false,
            );
            ui.end_row();
        }
        Kind::Wheel => {
            ui.label("Wheel");
            ui.add(
                egui::TextEdit::singleline(&mut form.wheel)
                    .hint_text("a wheel's name; none, the default")
                    .desired_width(200.0),
            )
            .on_hover_text("The wheel it opens, by name; none, the default wheel");
            ui.end_row();
        }
        Kind::Modifier => {}
    }
}

/// A drop-down of `choices` into `picked`, `hover` what it is for; `none`
/// offers an empty choice.
fn pick(
    ui: &mut egui::Ui,
    (id, hover): (&str, &str),
    picked: &mut String,
    choices: &[&str],
    none: bool,
) {
    let shown = if picked.is_empty() {
        "(none)"
    } else {
        picked.as_str()
    };
    egui::ComboBox::from_id_salt(id)
        .selected_text(shown.to_owned())
        .show_ui(ui, |ui| {
            if none {
                ui.selectable_value(picked, String::new(), "(none)");
            }
            for choice in choices {
                ui.selectable_value(picked, (*choice).to_owned(), *choice);
            }
        })
        .response
        .on_hover_text(hover);
}

/// `[controller_tuning]`'s fields, each written as it is let go.
fn tuning(ui: &mut egui::Ui, view: &ControllerView<'_>) -> Option<PageAsked> {
    let tuning: Tuning = view
        .file
        .tuning
        .clone()
        .or_else(|| view.beneath.and_then(|beneath| beneath.tuning.clone()))
        .unwrap_or_default();
    let mut asked = None;
    egui::Grid::new("controller-tuning")
        .num_columns(2)
        .show(ui, |ui| {
            let worded = words(ui, &tuning);
            let numbered = numbers(ui, &tuning);
            asked = worded.or(numbered);
        });
    asked
}

/// The tuning's fields that are words, each a drop-down.
fn words(ui: &mut egui::Ui, tuning: &Tuning) -> Option<PageAsked> {
    const SIDES: [&str; 9] = [
        "up",
        "up-right",
        "right",
        "down-right",
        "down",
        "down-left",
        "left",
        "up-left",
        "none",
    ];
    let walk = if tuning.walk_right { "right" } else { "left" };
    let other = if tuning.other_scrolls {
        "scroll"
    } else {
        "none"
    };
    let fields: [(&str, &str, &str, &[&str], &str); 4] = [
        (
            "movement_stick",
            "Walking stick",
            walk,
            &["left", "right"],
            "The stick that walks the character",
        ),
        (
            "opposing_stick",
            "The other stick",
            other,
            &["scroll", "none"],
            "What the other stick does: scroll the story, or nothing",
        ),
        (
            "back_slice",
            "Back in a folder",
            tuning.back_slice.as_str(),
            &SIDES,
            "Where a folder's Back slice sits",
        ),
        (
            "fire_mode",
            "A slice fires",
            fire_mode_name(tuning.fire_mode),
            &["release", "edge", "retract"],
            "When a slice fires, unless it says otherwise: as the stick is let go, as it \
             reaches the edge, or as it comes back",
        ),
    ];
    let mut asked = None;
    for (key, label, now, choices, hover) in fields {
        ui.label(label);
        let mut picked = now.to_owned();
        pick(ui, (key, hover), &mut picked, choices, false);
        if picked != now {
            asked = Some(PageAsked::Change(ControllerChange::Tune {
                key: key.to_owned(),
                to: Tuned::Word(picked),
            }));
        }
        ui.end_row();
    }
    asked
}

/// The tuning's fields that are numbers, each written as it is let go.
fn numbers(ui: &mut egui::Ui, tuning: &Tuning) -> Option<PageAsked> {
    let percent = u32::from;
    let fields: [(&str, &str, u32, u32, &str); 10] = [
        ("deadzone", "Dead zone", percent(tuning.deadzone), 99, " %"),
        (
            "aim_dwell_ms",
            "Hold to commit",
            tuning.aim_dwell_ms,
            2000,
            " ms",
        ),
        (
            "nav_dwell_ms",
            "Hold to open a folder",
            tuning.nav_dwell_ms,
            2000,
            " ms",
        ),
        (
            "fire_debounce_ms",
            "Least between fires",
            tuning.fire_debounce_ms,
            2000,
            " ms",
        ),
        (
            "release_grace_ms",
            "Walking stilled after",
            tuning.release_grace_ms,
            1000,
            " ms",
        ),
        (
            "wheel_min_open_ms",
            "A wheel stays open",
            tuning.wheel_min_open_ms,
            1000,
            " ms",
        ),
        (
            "trigger_open_pct",
            "A trigger opens at",
            percent(tuning.trigger_open_pct),
            100,
            " %",
        ),
        (
            "trigger_close_pct",
            "A trigger lets go under",
            percent(tuning.trigger_close_pct),
            100,
            " %",
        ),
        (
            "edge_threshold",
            "An edge slice fires at",
            percent(tuning.edge_threshold),
            100,
            " %",
        ),
        (
            "retract_delta",
            "A retract slice fires back",
            percent(tuning.retract_delta),
            100,
            " %",
        ),
    ];
    let mut asked = None;
    for (key, label, now, most, suffix) in fields {
        ui.label(label);
        let id = ui.id().with(("controller-tune", key));
        let mut shown: u32 = ui.data_mut(|data| data.get_temp(id)).unwrap_or(now);
        let response = ui.add(
            egui::DragValue::new(&mut shown)
                .range(0..=most)
                .suffix(suffix),
        );
        if response.dragged() || response.has_focus() {
            ui.data_mut(|data| data.insert_temp(id, shown));
        } else {
            ui.data_mut(|data| data.remove::<u32>(id));
        }
        let let_go = response.drag_stopped() || response.lost_focus();
        if let_go && shown != now {
            asked = Some(PageAsked::Change(ControllerChange::Tune {
                key: key.to_owned(),
                to: Tuned::Number(i64::from(shown)),
            }));
        }
        ui.end_row();
    }
    asked
}

/// A fire mode as the file writes it.
const fn fire_mode_name(mode: FireMode) -> &'static str {
    match mode {
        FireMode::Release => "release",
        FireMode::Edge => "edge",
        FireMode::Retract => "retract",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The form makes a chord's bind, a wheel's, a modifier; and refuses
    /// what the file would not take.
    #[test]
    fn the_form_makes_a_bind_and_refuses_a_bad_one() {
        let form = Form {
            button: "south".into(),
            first: "r1".into(),
            second: "l2".into(),
            commands: "stand".into(),
            ..Form::default()
        };
        assert_eq!(
            form.change(),
            Ok(ControllerChange::Bind {
                key: "r1+l2+south".into(),
                to: Some(BindTo::Macro("stand".into())),
                was: None,
            })
        );
        let wheel = Form {
            button: "r2".into(),
            kind: Kind::Wheel,
            wheel: "combat".into(),
            ..Form::default()
        };
        assert_eq!(
            wheel.change(),
            Ok(ControllerChange::Bind {
                key: "r2".into(),
                to: Some(BindTo::Action("controller_wheel:combat".into())),
                was: None,
            })
        );
        for bad in [
            Form::default(),
            Form {
                button: "south".into(),
                ..Form::default()
            },
            Form {
                button: "south".into(),
                second: "l2".into(),
                commands: "x".into(),
                ..Form::default()
            },
            Form {
                button: "l2".into(),
                first: "l2".into(),
                commands: "x".into(),
                ..Form::default()
            },
            Form {
                button: "l1".into(),
                first: "l2".into(),
                kind: Kind::Modifier,
                ..Form::default()
            },
        ] {
            assert!(bad.change().is_err(), "{bad:?}");
        }
    }

    /// A bind read back into the form is the form it was made from.
    #[test]
    fn a_bind_opens_in_the_form_as_it_is() {
        let bound = Bound::Does(Macro::Send("stand".into()));
        let form = Form::of(Some("l2+south"), Some(&bound));
        assert_eq!((form.button.as_str(), form.first.as_str()), ("south", "l2"));
        assert_eq!(form.commands, "stand");
        let form = Form::of(Some("r3"), Some(&Bound::Wheel(Some("portals".into()))));
        assert_eq!((form.kind, form.wheel.as_str()), (Kind::Wheel, "portals"));
        let form = Form::of(
            Some("l2+dpad_up"),
            Some(&Bound::Does(Macro::Act(Action::ScrollPageUp))),
        );
        assert_eq!(
            (form.kind, form.action.as_str()),
            (Kind::Action, "scroll_page_up")
        );
    }

    /// Buttons alone first, then chords, each in the buttons' order.
    #[test]
    fn binds_list_alone_first() {
        let mut keys = vec!["l2+south", "east", "south", "l2"];
        keys.sort_by_key(|key| order(key));
        assert_eq!(keys, ["south", "east", "l2", "l2+south"]);
    }

    /// The page as drawn on Hydra's own binds, the form open on a chord.
    #[test]
    fn the_page_as_drawn() {
        use egui_kittest::Harness;
        let (file, _) = ControllerFile::hydras();
        let mut page = ControllerPage {
            form: Some(Form::of(
                Some("l2+south"),
                Some(&Bound::Does(Macro::Send("stand".into()))),
            )),
            ..ControllerPage::default()
        };
        let mut harness = Harness::builder().with_size((760.0, 620.0)).build_ui(|ui| {
            let view = ControllerView {
                file: &file,
                beneath: None,
                from: "Hydra's own, until a change writes controller.toml",
                connected: true,
                captured: None,
                sticks: None,
            };
            let _ = page.show(ui, &view);
        });
        harness.run();
        crate::fixture::picture(&mut harness, "controller_page");
    }

    /// Capture armed, the button pressed on the pad is the form's.
    #[test]
    fn a_button_pressed_is_captured() {
        let file = ControllerFile::default();
        let mut page = ControllerPage {
            form: Some(Form::default()),
            capturing: true,
            ..ControllerPage::default()
        };
        assert!(page.waiting());
        let context = egui::Context::default();
        let _ = context.run_ui(egui::RawInput::default(), |ui| {
            let view = ControllerView {
                file: &file,
                beneath: None,
                from: "",
                connected: true,
                captured: Some("west"),
                sticks: None,
            };
            let _ = page.show(ui, &view);
        });
        assert_eq!(
            page.form.as_ref().map(|form| form.button.as_str()),
            Some("west")
        );
        assert!(!page.waiting(), "captured once");
    }

    /// `tab` as drawn, with a pattern of the file's, as the picture `name`.
    fn tab_picture(tab: Tab, name: &str) {
        use egui_kittest::Harness;
        let (file, _) = ControllerFile::read(
            "[[controller_rumble.patterns]]
name = \"knock\"
pulses = 3
",
        );
        let mut page = ControllerPage {
            tab,
            ..ControllerPage::default()
        };
        let mut harness = Harness::builder().with_size((760.0, 520.0)).build_ui(|ui| {
            let view = ControllerView {
                file: &file,
                beneath: None,
                from: "Every character's: controller.toml",
                connected: false,
                captured: None,
                sticks: None,
            };
            let _ = page.show(ui, &view);
        });
        harness.run();
        crate::fixture::picture(&mut harness, name);
    }

    #[test]
    fn the_rumble_tab_as_drawn() {
        tab_picture(Tab::Rumble, "controller_rumble");
    }

    #[test]
    fn the_tuning_tab_as_drawn() {
        tab_picture(Tab::Tuning, "controller_tuning");
    }
}
