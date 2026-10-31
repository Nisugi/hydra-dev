//! The editor's button form: the bar's buttons to choose from, and the one
//! chosen -- what it shows and sends, its key (pressed to be caught), its
//! slot -- and its states.
//!
//! **Its states** are cards, in order, each said as a sentence (`While in
//! roundtime: dimmed, counts down roundtime.`) and opened to change its
//! condition (the highlight editor's builder, each test marked as it holds
//! now) and its look. The state that styles the button now is starred; one
//! that can never win, below one that holds whenever it does, says so.
//! Below them, *Otherwise*: the look when none holds, and the countdown
//! when the state that does has none. States come in one click from the
//! Add menu, or as the button's command suggests.

use std::collections::BTreeSet;

use hydra_ui::condition::{Condition, EffectCategory, NameMatch, World};
use hydra_ui::hotbar::{Bar, Button, ButtonState, Countdown, Countdowns, IconMode, Style, Timer};

use super::icon::{Folder, icon_ui};
use super::said;

/// What the form picks from: the effects' names the character has had, and
/// the icons folder.
#[derive(Clone, Copy)]
struct Seen<'a> {
    names: &'a [String],
    folder: &'a Folder,
}
use crate::highlight_editor::when::{Live, pick_name, when_live};
use crate::keys::ChordOf;

/// The card *Otherwise* is, among the states.
const OTHERWISE: usize = usize::MAX;

/// The button form's state, which outlives a frame.
#[derive(Debug, Default)]
pub(super) struct Form {
    /// The button chosen, by its place in the bar's list.
    chosen: Option<usize>,
    /// The state card open, by its place; [`OTHERWISE`] for that one.
    open: Option<usize>,
    /// Waiting for a key to be pressed, for the button's hotkey.
    capturing: bool,
}

/// An id for a button labelled `label`, none of `bar`'s already.
pub(super) fn unique_id(bar: &Bar, label: &str) -> String {
    let base: String = label
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_owned();
    let base = if base.is_empty() {
        "button".to_owned()
    } else {
        base
    };
    let mut id = base.clone();
    let mut n = 1;
    while bar.buttons.iter().any(|button| button.id == id) {
        n += 1;
        id = format!("{base}-{n}");
    }
    id
}

/// The Macro row of the form: the macro the button runs, chosen from
/// `macros`, and *Lift into a macro* for a button with a chain of its own,
/// which puts the chain in `lifted`.
fn macro_row(
    ui: &mut egui::Ui,
    button: &mut Button,
    macros: &[String],
    lifted: &mut Option<(String, String)>,
) {
    ui.label("Macro");
    ui.horizontal(|ui| {
        let chosen = button.macro_name.clone().unwrap_or_default();
        let shown = if chosen.is_empty() {
            "none: it sends its own chain"
        } else {
            chosen.as_str()
        };
        egui::ComboBox::from_id_salt("hotbar-button-macro")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                if ui.selectable_label(chosen.is_empty(), "none").clicked() {
                    button.macro_name = None;
                }
                for name in macros {
                    if ui.selectable_label(chosen == *name, name).clicked() {
                        button.macro_name = Some(name.clone());
                    }
                }
            })
            .response
            .on_hover_text(
                "The macro this button runs: its chain and its states, kept on \
                 the Macros page. None, and the button sends what is below.",
            );
        if button.macro_name.is_none()
            && !button.command.trim().is_empty()
            && ui
                .small_button("Lift into a macro")
                .on_hover_text(
                    "Make a macro of this button's chain, named by its id, and \
                     have the button run it",
                )
                .clicked()
        {
            *lifted = Some((button.id.clone(), button.command.clone()));
            button.macro_name = Some(button.id.clone());
        }
    });
    ui.end_row();
}

impl Form {
    /// The buttons, the one chosen, and its states, in `ui`, changing
    /// `bar`; tried on `world`, effects' names picked from `names`.
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        bar: &mut Bar,
        world: Option<&World<'_>>,
        (names, folder): (&BTreeSet<String>, &Folder),
        macros: &[String],
    ) -> Option<(String, String)> {
        self.chooser(ui, bar);
        let at = self.chosen.filter(|at| *at < bar.buttons.len())?;
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button("Duplicate").clicked() {
                let mut copy = bar.buttons[at].clone();
                copy.id = unique_id(bar, &copy.label);
                // Two buttons on one key: the copy goes without.
                copy.hotkey = None;
                copy.nickname = None;
                copy.slot = None;
                bar.buttons.push(copy);
                self.chosen = Some(bar.buttons.len() - 1);
            }
            if ui.button("Remove button").clicked() {
                bar.buttons.remove(at);
                self.chosen = None;
                self.open = None;
            }
        });
        let button = self.chosen.and_then(|at| bar.buttons.get_mut(at))?;
        let lifted = self.fields(ui, button, folder, macros);
        ui.add_space(6.0);
        let names: Vec<String> = names.iter().cloned().collect();
        let seen = Seen {
            names: &names,
            folder,
        };
        self.states(ui, button, world, seen);
        lifted
    }

    /// The bar's buttons, one chosen by a click; one added.
    fn chooser(&mut self, ui: &mut egui::Ui, bar: &mut Bar) {
        ui.horizontal_wrapped(|ui| {
            for (at, button) in bar.buttons.iter().enumerate() {
                let shown = if button.label.trim().is_empty() {
                    button.id.as_str()
                } else {
                    button.label.as_str()
                };
                if ui
                    .selectable_label(self.chosen == Some(at), shown)
                    .clicked()
                {
                    self.chosen = Some(at);
                    self.open = None;
                    self.capturing = false;
                }
            }
            if ui.button("+ button").clicked() {
                let id = unique_id(bar, "button");
                bar.buttons.push(Button {
                    id,
                    label: "New".to_owned(),
                    ..Button::default()
                });
                self.chosen = Some(bar.buttons.len() - 1);
                self.open = None;
            }
        });
    }

    /// What the button shows and sends, its key and its slot.
    fn fields(
        &mut self,
        ui: &mut egui::Ui,
        button: &mut Button,
        folder: &Folder,
        macros: &[String],
    ) -> Option<(String, String)> {
        let mut lifted = None;
        egui::Grid::new("hotbar-button-fields")
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                ui.label("Label");
                ui.text_edit_singleline(&mut button.label)
                    .on_hover_text("What it shows, unless a state says otherwise");
                ui.end_row();
                macro_row(ui, button, macros, &mut lifted);
                ui.label("Sends");
                ui.add_enabled(
                    button.macro_name.is_none(),
                    egui::TextEdit::multiline(&mut button.command)
                        .desired_rows(2)
                        .hint_text(
                            "a chain: commands with a comma between them, s1.5 a wait, rt and \
                             ct the clock's, stance and the other behaviour words",
                        ),
                );
                ui.end_row();
                ui.label("Nickname");
                optional(ui, &mut button.nickname, "your own name for it");
                ui.end_row();
                ui.label("Id");
                ui.add(egui::TextEdit::singleline(&mut button.id).desired_width(120.0))
                    .on_hover_text(
                        "Its name in the file; .hotbar presses it by this or its nickname",
                    );
                ui.end_row();
                ui.label("Tooltip");
                optional(
                    ui,
                    &mut button.tooltip,
                    "said on hover; its label unless given",
                );
                ui.end_row();
                ui.label("Key");
                self.hotkey(ui, button);
                ui.end_row();
                ui.label("Face");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut button.icon_mode, IconMode::Text, "its label");
                    ui.radio_value(&mut button.icon_mode, IconMode::Icon, "its icon")
                        .on_hover_text("Its label is said on hover");
                    ui.radio_value(&mut button.icon_mode, IconMode::IconAndLabel, "both");
                });
                ui.end_row();
                if button.icon_mode != IconMode::Text {
                    ui.label("Icon");
                    ui.vertical(|ui| icon_ui(ui, &mut button.icon, folder, "button"));
                    ui.end_row();
                }
                ui.label("Slot");
                ui.horizontal(|ui| {
                    let mut placed = button.slot.is_some();
                    ui.checkbox(&mut placed, "its own").on_hover_text(
                        "Unticked, it takes the first free slot; Ctrl and drag on the bar moves it",
                    );
                    if placed {
                        let mut slot = button.slot.unwrap_or(0);
                        ui.add(egui::DragValue::new(&mut slot).range(0..=799));
                        button.slot = Some(slot);
                    } else {
                        button.slot = None;
                    }
                });
                ui.end_row();
            });
        lifted
    }

    /// The button's hotkey: written, or caught from the next key pressed.
    fn hotkey(&mut self, ui: &mut egui::Ui, button: &mut Button) {
        ui.horizontal(|ui| {
            if self.capturing {
                ui.label("Press a key... (Escape: none)");
                if let Some(caught) = caught(ui) {
                    button.hotkey = match caught {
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
            optional(ui, &mut button.hotkey, "none; or alt+h, f5");
            if ui.button("Capture").clicked() {
                self.capturing = true;
            }
            if let Some(written) = &button.hotkey
                && let Err(why) = crate::hotbars::hotkey(written)
            {
                ui.colored_label(ui.visuals().warn_fg_color, why);
            }
        });
    }

    /// The button's states, in order, and *Otherwise*.
    fn states(
        &mut self,
        ui: &mut egui::Ui,
        button: &mut Button,
        world: Option<&World<'_>>,
        seen: Seen<'_>,
    ) {
        let names = seen.names;
        crate::form::section_with(ui, "States", "the first that holds styles it");
        self.offers(ui, button);
        let winning = world.and_then(|world| button.look(world).state);
        let shadowed = said::shadowed(&button.states);
        let live = Live { world, names };
        let (mut gone, mut up) = (None, None);
        for (at, state) in button.states.iter_mut().enumerate() {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if winning == Some(at) {
                        ui.colored_label(egui::Color32::from_rgb(240, 200, 60), "\u{2605}")
                            .on_hover_text("This state styles it now");
                    } else {
                        live.mark(ui, &state.when);
                    }
                    ui.label(said::state(state));
                });
                ui.horizontal(|ui| {
                    let opened = self.open == Some(at);
                    if ui
                        .small_button(if opened { "Close" } else { "Change" })
                        .clicked()
                    {
                        self.open = (!opened).then_some(at);
                    }
                    if at > 0
                        && ui
                            .small_button("Up")
                            .on_hover_text("Checked sooner")
                            .clicked()
                    {
                        up = Some(at);
                    }
                    if at + 1 < shadowed.len()
                        && ui
                            .small_button("Down")
                            .on_hover_text("Checked later")
                            .clicked()
                    {
                        up = Some(at + 1);
                    }
                    if ui.small_button("x").on_hover_text("Take it out").clicked() {
                        gone = Some(at);
                    }
                    if let Some(above) = shadowed[at] {
                        ui.colored_label(
                            ui.visuals().warn_fg_color,
                            format!(
                                "Never wins: the state {} above holds whenever this does.",
                                above + 1
                            ),
                        );
                    }
                });
                if self.open == Some(at) {
                    ui.push_id(("hotbar-state", at), |ui| {
                        let mut when = Some(state.when.clone());
                        when_live(ui, &mut when, live);
                        state.when = match when {
                            // One test alone is that test, as the file had it.
                            Some(Condition::All { mut conditions }) if conditions.len() == 1 => {
                                conditions.remove(0)
                            }
                            Some(when) => when,
                            None => Condition::All {
                                conditions: Vec::new(),
                            },
                        };
                        look_ui(
                            ui,
                            (&mut state.style, &mut state.countdown),
                            Some(&mut state.command),
                            seen,
                        );
                    });
                }
            });
        }
        if let Some(at) = up {
            button.states.swap(at - 1, at);
            self.open = None;
        }
        if let Some(at) = gone {
            button.states.remove(at);
            self.open = None;
        }
        self.otherwise(ui, button, winning.is_none() && world.is_some(), seen);
    }

    /// The states the command suggests, and the Add menu's.
    fn offers(&mut self, ui: &mut egui::Ui, button: &mut Button) {
        let suggested = said::suggested(&button.command, &button.states);
        ui.horizontal_wrapped(|ui| {
            ui.menu_button("+ Add a state", |ui| {
                for offered in said::offered(&button.command) {
                    if ui.button(&offered.name).clicked() {
                        button.states.push(offered.state);
                        self.open = Some(button.states.len() - 1);
                        ui.close();
                    }
                }
                ui.separator();
                if ui.button("One of your own...").clicked() {
                    button.states.push(ButtonState {
                        when: Condition::RtActive,
                        style: Style::default(),
                        countdown: Countdowns::default(),
                        command: None,
                    });
                    self.open = Some(button.states.len() - 1);
                    ui.close();
                }
            });
            if !suggested.is_empty() {
                crate::form::hint(ui, "Suggested:");
            }
            for offered in suggested {
                if ui
                    .small_button(format!("+ {}", offered.name))
                    .on_hover_text(said::state(&offered.state))
                    .clicked()
                {
                    button.states.push(offered.state);
                }
            }
        });
    }

    /// *Otherwise*: the look when no state holds, and the countdown when
    /// the one that does has none.
    fn otherwise(&mut self, ui: &mut egui::Ui, button: &mut Button, now: bool, seen: Seen<'_>) {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            let base = button.default_style.clone().unwrap_or_default();
            ui.horizontal(|ui| {
                if now {
                    ui.colored_label(egui::Color32::from_rgb(240, 200, 60), "\u{2605}")
                        .on_hover_text("No state holds now");
                }
                ui.label(format!(
                    "Otherwise: {}.",
                    said::look(&base, &button.countdown, None)
                ));
            });
            let opened = self.open == Some(OTHERWISE);
            if ui
                .small_button(if opened { "Close" } else { "Change" })
                .clicked()
            {
                self.open = (!opened).then_some(OTHERWISE);
            }
            if opened {
                ui.push_id("hotbar-otherwise", |ui| {
                    let mut style = base;
                    look_ui(ui, (&mut style, &mut button.countdown), None, seen);
                    button.default_style = (style != Style::default()).then_some(style);
                });
            }
        });
    }
}

/// A key caught for a button.
pub(crate) enum Caught {
    /// A key, as a hotbar file writes it.
    Key(String),
    /// Escape: no key.
    Escape,
}

/// The key pressed this frame, if one was.
pub(crate) fn caught(ui: &egui::Ui) -> Option<Caught> {
    ui.input(|input| {
        input.events.iter().find_map(|event| {
            let egui::Event::Key {
                key,
                physical_key,
                pressed: true,
                modifiers,
                ..
            } = event
            else {
                return None;
            };
            if *key == egui::Key::Escape && modifiers.is_none() {
                return Some(Caught::Escape);
            }
            let name = crate::keys::winit_name(physical_key.unwrap_or(*key))?;
            Some(Caught::Key(
                crate::keys::Chord::of(&name, *modifiers).written(),
            ))
        })
    })
}

/// A field that may be empty, which is none.
pub(crate) fn optional(ui: &mut egui::Ui, value: &mut Option<String>, hint: &str) {
    let mut text = value.clone().unwrap_or_default();
    ui.add(egui::TextEdit::singleline(&mut text).hint_text(hint));
    *value = (!text.trim().is_empty()).then_some(text);
}

/// A look's fields: what it reads, its colours, dimmed, what it counts
/// down, and what it sends instead when it may.
fn look_ui(
    ui: &mut egui::Ui,
    (style, countdown): (&mut Style, &mut Countdowns),
    command: Option<&mut Option<String>>,
    seen: Seen<'_>,
) {
    egui::Grid::new("hotbar-look")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            ui.label("Reads");
            optional(ui, &mut style.label, "its label");
            ui.end_row();
            ui.label("Text colour");
            colour_ui(ui, &mut style.fg);
            ui.end_row();
            ui.label("Ground colour");
            colour_ui(ui, &mut style.bg);
            ui.end_row();
            ui.label("Dimmed");
            ui.checkbox(&mut style.dim, "");
            ui.end_row();
            ui.label("Counts down");
            countdown_ui(ui, countdown, seen.names);
            ui.end_row();
            ui.label("Icon instead");
            ui.vertical(|ui| icon_ui(ui, &mut style.icon, seen.folder, "look"))
                .response
                .on_hover_text("Shown when the button's face has an icon");
            ui.end_row();
            if let Some(command) = command {
                ui.label("Sends instead");
                optional(ui, command, "the button's command");
                ui.end_row();
            }
        });
}

/// A colour that may be none.
pub(super) fn colour_ui(ui: &mut egui::Ui, colour: &mut Option<String>) {
    ui.horizontal(|ui| {
        let mut on = colour.is_some();
        ui.checkbox(&mut on, "");
        if !on {
            *colour = None;
            crate::form::hint(ui, "as it is otherwise");
            return;
        }
        let mut rgb = colour
            .as_deref()
            .and_then(hydra_ui::theme::parse_hex)
            .unwrap_or([128, 255, 128]);
        ui.color_edit_button_srgb(&mut rgb);
        *colour = Some(hydra_ui::theme::hex(rgb));
    });
}

/// What a look counts down: timers in order, the first running shown, each
/// with the colour its seconds are drawn in. "nothing" on a timer takes it
/// away.
pub(crate) fn countdown_ui(ui: &mut egui::Ui, countdowns: &mut Countdowns, names: &[String]) {
    ui.vertical(|ui| {
        let mut gone = None;
        for (at, timer) in countdowns.0.iter_mut().enumerate() {
            ui.push_id(at, |ui| {
                ui.horizontal(|ui| {
                    if at > 0 {
                        ui.label("then");
                    }
                    let mut one = Some(timer.countdown.clone());
                    timer_ui(ui, &mut one, names);
                    match one {
                        Some(countdown) => timer.countdown = countdown,
                        None => gone = Some(at),
                    }
                    colour_ui(ui, &mut timer.colour);
                });
            });
        }
        if let Some(at) = gone {
            countdowns.0.remove(at);
        }
        if countdowns.is_empty() {
            let mut one = None;
            timer_ui(ui, &mut one, names);
            countdowns.0.extend(one.map(Timer::from));
        } else if ui
            .small_button("+ then")
            .on_hover_text("Another timer, counted down when those before it are not running")
            .clicked()
        {
            countdowns.0.push(Timer::from(Countdown::Roundtime));
        }
    });
}

/// One timer: nothing, roundtime, casttime, an effect's time, its name
/// picked from those the character has had, or the time left of a spell
/// the character laid on the room.
fn timer_ui(ui: &mut egui::Ui, countdown: &mut Option<Countdown>, names: &[String]) {
    ui.horizontal(|ui| {
        let kind = match countdown {
            None => "nothing",
            Some(Countdown::Roundtime) => "roundtime",
            Some(Countdown::Casttime) => "casttime",
            Some(Countdown::Effect { .. }) => "an effect's time",
            Some(Countdown::RoomSpell { .. }) => "a room spell's time",
        };
        let mut chose = kind;
        egui::ComboBox::from_id_salt("hotbar-countdown")
            .selected_text(kind)
            .show_ui(ui, |ui| {
                for one in [
                    "nothing",
                    "roundtime",
                    "casttime",
                    "an effect's time",
                    "a room spell's time",
                ] {
                    ui.selectable_value(&mut chose, one, one);
                }
            });
        if chose != kind {
            *countdown = match chose {
                "roundtime" => Some(Countdown::Roundtime),
                "casttime" => Some(Countdown::Casttime),
                "an effect's time" => Some(Countdown::Effect {
                    category: EffectCategory::ActiveSpells,
                    name: String::new(),
                    name_match: NameMatch::Contains,
                }),
                "a room spell's time" => Some(Countdown::RoomSpell {
                    spell: crate::highlight_editor::when::first_room_spell(),
                }),
                _ => None,
            };
        }
        if let Some(Countdown::RoomSpell { spell }) = countdown {
            crate::highlight_editor::when::room_spell_ui(
                ui,
                spell,
                egui::Id::new("hotbar-countdown-room-spell"),
            );
        }
        if let Some(Countdown::Effect { category, name, .. }) = countdown {
            egui::ComboBox::from_id_salt("hotbar-countdown-list")
                .selected_text(category.dialog())
                .show_ui(ui, |ui| {
                    for one in [
                        EffectCategory::ActiveSpells,
                        EffectCategory::Buffs,
                        EffectCategory::Debuffs,
                        EffectCategory::Cooldowns,
                    ] {
                        ui.selectable_value(category, one, one.dialog());
                    }
                });
            ui.add(
                egui::TextEdit::singleline(name)
                    .hint_text("its name, or part of it")
                    .desired_width(140.0),
            );
            pick_name(ui, name, names);
        }
    });
}

#[cfg(test)]
mod caught_tests {
    use egui_kittest::Harness;

    use super::{Caught, caught};

    /// A hotkey caught with a modifier is taken with it held: the
    /// modifier's own press, which comes first, is passed over.
    #[test]
    fn a_hotkey_is_caught_with_its_modifier() {
        let mut harness = Harness::builder().build_ui_state(
            |ui, keys: &mut Vec<String>| {
                if let Some(Caught::Key(key)) = caught(ui) {
                    keys.push(key);
                }
            },
            Vec::new(),
        );
        let press = |key| egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::ALT,
        };
        harness.event(press(egui::Key::AltLeft));
        harness.run();
        assert!(harness.state().is_empty(), "Alt alone is no key");
        harness.event(press(egui::Key::H));
        harness.run();
        assert_eq!(
            harness.state().first().map(String::as_str),
            Some("Alt+KeyH")
        );
    }
}
