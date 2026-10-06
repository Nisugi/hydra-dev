//! The pad, read through gilrs: the buttons pressed since the last read,
//! and what is held now, on any pad connected.
//!
//! On Windows gilrs reads through Windows.Gaming.Input, which tells a
//! program of a pad's buttons only while one of its windows has the focus.

use std::collections::BTreeSet;
use std::time::Instant;

use gilrs::{Axis, Button, EventType, Gilrs};

use super::Press;

/// A button's name, as a bind's key writes it; none for one not bound.
fn name(button: Button) -> Option<&'static str> {
    Some(match button {
        Button::South => "south",
        Button::East => "east",
        Button::North => "north",
        Button::West => "west",
        Button::DPadUp => "dpad_up",
        Button::DPadDown => "dpad_down",
        Button::DPadLeft => "dpad_left",
        Button::DPadRight => "dpad_right",
        Button::LeftTrigger => "l1",
        Button::LeftTrigger2 => "l2",
        Button::RightTrigger => "r1",
        Button::RightTrigger2 => "r2",
        Button::LeftThumb => "l3",
        Button::RightThumb => "r3",
        Button::Select => "select",
        Button::Start => "start",
        Button::Mode => "guide",
        _ => return None,
    })
}

/// Every button with a name.
const EVERY: [Button; 17] = [
    Button::South,
    Button::East,
    Button::North,
    Button::West,
    Button::DPadUp,
    Button::DPadDown,
    Button::DPadLeft,
    Button::DPadRight,
    Button::LeftTrigger,
    Button::LeftTrigger2,
    Button::RightTrigger,
    Button::RightTrigger2,
    Button::LeftThumb,
    Button::RightThumb,
    Button::Select,
    Button::Start,
    Button::Mode,
];

/// What one read found.
pub(super) struct Polled {
    /// The buttons pressed, in order, each with what was held then.
    pub(super) pressed: Vec<Press>,
    /// What is held now.
    pub(super) held: BTreeSet<&'static str>,
    /// A pad connected or gone, said.
    pub(super) said: Vec<String>,
    /// Whether any pad is connected.
    pub(super) connected: bool,
    /// The first pad's sticks.
    pub(super) sticks: Option<super::Sticks>,
    /// How far the analog triggers `l2` and `r2` are pulled, 0 to 1, the
    /// furthest of any pad's.
    pub(super) triggers: (f32, f32),
}

/// The pads.
pub(super) struct Reader {
    gilrs: Gilrs,
    /// The rumbles playing, each until it is over: gilrs stops one let go.
    playing: Vec<(gilrs::ff::Effect, Instant)>,
}

impl Reader {
    /// Ready to read.
    ///
    /// # Errors
    ///
    /// Why no pad can be read on this computer.
    pub(super) fn new() -> Result<Self, String> {
        Gilrs::new()
            .map(|gilrs| Self {
                gilrs,
                playing: Vec::new(),
            })
            .map_err(|why| why.to_string())
    }

    /// `pulses` played at `now` on every pad that can rumble.
    pub(super) fn play(&mut self, pulses: super::rumble::Buzz, now: Instant) {
        use gilrs::ff::{BaseEffect, BaseEffectType, EffectBuilder, Replay, Ticks};
        self.playing.retain(|(_, until)| *until > now);
        let pads: Vec<gilrs::GamepadId> = self
            .gilrs
            .gamepads()
            .filter(|(_, pad)| pad.is_ff_supported())
            .map(|(id, _)| id)
            .collect();
        if pads.is_empty() {
            return;
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a strength 0 to 1, of the most a pad gives"
        )]
        let magnitude = (pulses.strength.clamp(0.0, 1.0) * f32::from(u16::MAX)) as u16;
        let mut builder = EffectBuilder::new();
        for pulse in 0..pulses.pulses {
            builder.add_effect(BaseEffect {
                kind: BaseEffectType::Strong { magnitude },
                scheduling: Replay {
                    after: Ticks::from_ms(pulse * (pulses.pulse_ms + pulses.gap_ms)),
                    play_for: Ticks::from_ms(pulses.pulse_ms),
                    with_delay: Ticks::from_ms(0),
                },
                envelope: gilrs::ff::Envelope::default(),
            });
        }
        for pad in &pads {
            builder.add_gamepad(&self.gilrs.gamepad(*pad));
        }
        if let Ok(effect) = builder.finish(&mut self.gilrs)
            && effect.play().is_ok()
        {
            let until = now + pulses.length() + std::time::Duration::from_millis(100);
            self.playing.push((effect, until));
        }
    }

    /// What is held now, on any pad.
    fn held(&self) -> BTreeSet<&'static str> {
        self.gilrs
            .gamepads()
            .flat_map(|(_, pad)| {
                EVERY
                    .into_iter()
                    .filter(move |button| pad.is_pressed(*button))
            })
            .filter_map(name)
            .collect()
    }

    /// The events since the last read.
    pub(super) fn poll(&mut self) -> Polled {
        let mut pressed = Vec::new();
        let mut said = Vec::new();
        while let Some(event) = self.gilrs.next_event() {
            match event.event {
                EventType::ButtonPressed(button, _) => {
                    if let Some(button) = name(button) {
                        pressed.push(button);
                    }
                }
                EventType::Connected => said.push(format!(
                    "Controller connected: {}.",
                    self.gilrs.gamepad(event.id).name()
                )),
                EventType::Disconnected => said.push(format!(
                    "Controller disconnected: {}.",
                    self.gilrs.gamepad(event.id).name()
                )),
                _ => {}
            }
        }
        let held = self.held();
        // Held as each was pressed: what is held now, and the button itself
        // pressed, though let go again before the read.
        let pressed = pressed
            .into_iter()
            .map(|button| Press {
                button,
                held: held.clone(),
            })
            .collect();
        let sticks = self.gilrs.gamepads().next().map(|(_, pad)| {
            (
                (pad.value(Axis::LeftStickX), pad.value(Axis::LeftStickY)),
                (pad.value(Axis::RightStickX), pad.value(Axis::RightStickY)),
            )
        });
        let pulled = |button| {
            self.gilrs
                .gamepads()
                .map(|(_, pad)| {
                    pad.button_data(button).map_or_else(
                        || if pad.is_pressed(button) { 1.0 } else { 0.0 },
                        gilrs::ev::state::ButtonData::value,
                    )
                })
                .fold(0.0_f32, f32::max)
        };
        let triggers = (pulled(Button::LeftTrigger2), pulled(Button::RightTrigger2));
        Polled {
            pressed,
            held,
            said,
            connected: sticks.is_some(),
            sticks,
            triggers,
        }
    }
}
