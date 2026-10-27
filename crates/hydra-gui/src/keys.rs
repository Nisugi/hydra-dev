//! Keybinds as the window takes them: a key, and the macro it does on the
//! character whose play window has the keyboard. The keybinds themselves --
//! the files, Hydra's defaults, the macro sets, the writer -- are
//! `hydra_board::keys`'s; here, each press is named and taken.
//!
//! **A key is named by its winit code** -- `Numpad8`, `F13`, `KeyA`,
//! `ArrowUp` -- the physical key, not the character it types, so a numpad
//! key is never its digit: egui folds `Numpad8` into `8`, which is why the
//! numpad comes through Hydra's eframe fork instead
//! (`eframe::Frame::numpad_keys`), with `NumLock` read from each press.
//!
//! The keys come three ways. The numpad's through the fork's numpad channel,
//! which catches only the numpad keys that are bound, so an unbound one
//! still types. The keys egui has no name for -- Pause, Scroll Lock, Print
//! Screen, Caps Lock, the context-menu key -- through the fork's key capture
//! (`eframe::Frame::set_key_capture`), which catches only those
//! bound, so an unbound Caps Lock is left to egui. Every other key through
//! egui, which names F1-F35, the arrows and the rest; a bound key's press is
//! taken before anything else sees it. A key that types -- a letter, a digit,
//! a mark, with no Ctrl, Alt or Cmd -- never fires a binding, or nobody could
//! type it.
//!
//! **`NumLock` is nobody's.** On Windows and Linux it is the operating
//! system's switch for the numpad; on macOS, which has none, winit calls the
//! Clear key `NumLock`, and Clear is Hydra's switch there, the numpad typing
//! or sending its keys (`app.rs`, `numpad_mode`).

use std::collections::HashSet;

use egui::Modifiers;

pub use binding::{Action, Macro};
pub(crate) use hydra_board::binding;
#[cfg(test)]
pub(crate) use hydra_board::keys::FILE;
pub(crate) use hydra_board::keys::{
    ALT, CMD, CTRL, Chord, Imported, KeyFile, KeyRow, Keybinds, Keys, SETS, SHIFT, Whose,
    character_path, path, repeats, types, vellum, wrayth, write,
};
use names::CAPTURED;
pub(crate) use names::{
    NUM_LOCK, capturable, captured_chord, numpad_caught, numpad_chord, winit_name,
};

/// A chord as the window names a press: its key, and egui's modifiers.
pub(crate) trait ChordOf {
    /// `key` held with `modifiers`.
    fn of(key: &str, modifiers: Modifiers) -> Self;
}

impl ChordOf for Chord {
    fn of(key: &str, modifiers: Modifiers) -> Self {
        let bit = |on: bool, bit: u8| if on { bit } else { 0 };
        Chord::new(
            key,
            bit(modifiers.ctrl, CTRL)
                | bit(modifiers.shift, SHIFT)
                | bit(modifiers.alt, ALT)
                | bit(modifiers.mac_cmd, CMD),
        )
    }
}

/// The keys in effect, as egui and the fork take them.
pub(crate) trait EguiKeys {
    /// The keys egui has no name for that are bound, whatever the
    /// modifiers: what the fork is told to catch (`eframe::Frame::
    /// set_key_capture`), so one unbound is left to egui.
    fn key_capture(self) -> HashSet<winit::keyboard::KeyCode>;

    /// Take from `input` every key press this binds, and the macros they
    /// do, in order: taken, so no widget sees a bound key. A key whose macro
    /// `leaves` is not taken, and does nothing here; what it typed goes too.
    /// A held key's repeats do a send again ([`repeats`]); any other macro
    /// once a press, its repeats taken and done nothing with.
    fn take(self, input: &mut egui::InputState, leaves: impl Fn(&Macro) -> bool) -> Vec<Macro>;
}

impl EguiKeys for Keys<'_> {
    fn key_capture(self) -> HashSet<winit::keyboard::KeyCode> {
        self.bound()
            .filter_map(|(chord, _)| CAPTURED.iter().find(|(name, _)| *name == chord.key))
            .map(|(_, code)| *code)
            .collect()
    }

    fn take(self, input: &mut egui::InputState, leaves: impl Fn(&Macro) -> bool) -> Vec<Macro> {
        let (mut lines, mut typed) = (Vec::new(), false);
        input.events.retain(|event| {
            let egui::Event::Key {
                key,
                physical_key,
                pressed: true,
                repeat,
                modifiers,
            } = event
            else {
                return true;
            };
            let Some(name) = winit_name(physical_key.unwrap_or(*key)) else {
                return true;
            };
            match self.does(&Chord::of(&name, *modifiers)) {
                Some(made) if !leaves(made) => {
                    if !*repeat || repeats(made) {
                        lines.push(made.clone());
                    }
                    typed |= types(&name);
                    false
                }
                _ => true,
            }
        });
        if typed {
            input
                .events
                .retain(|event| !matches!(event, egui::Event::Text(_)));
        }
        lines
    }
}

mod names;
pub(crate) mod page;
#[cfg(test)]
mod tests;
