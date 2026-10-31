//! The pieces a look is made with, the macro editor's: a key caught as it
//! is pressed, a field that may be empty, a look's words, colours, dimming
//! and icon, a colour that may be none, and what a look counts down.

use hydra_ui::condition::{EffectCategory, NameMatch};
use hydra_ui::hotbar::{Countdown, Countdowns, Style, Timer};

use super::icon::{Folder, icon_ui};
use crate::highlight_editor::when::pick_name;
use crate::keys::ChordOf;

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

/// A look's fields: what it reads, its colours, dimmed, and the icon it
/// shows instead; `salt` keeps one look's from another's on a page.
pub(crate) fn style_ui(ui: &mut egui::Ui, style: &mut Style, folder: &Folder, salt: &str) {
    egui::Grid::new(("macro-look", salt))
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
            ui.label("Icon instead");
            ui.vertical(|ui| icon_ui(ui, &mut style.icon, folder, salt))
                .response
                .on_hover_text("Shown when the button's face has an icon");
            ui.end_row();
        });
}

/// A colour that may be none.
pub(crate) fn colour_ui(ui: &mut egui::Ui, colour: &mut Option<String>) {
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
