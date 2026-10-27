//! The editors over a terminal's screen, each an overlay of its own (the
//! main menu opens them): the settings, the highlights, the hotbars, the
//! theme and the keys; and one window of a character's layout
//! (`.editwindow`).

pub mod highlights;
pub mod hotbars;
pub mod keys;
pub mod settings;
pub mod theme;
pub mod window;

use crate::Context;
use crate::overlay::Next;

/// The settings, over seat `seat`'s screen or the hub's.
#[must_use]
pub fn settings(seat: Option<u32>, context: &Context) -> Next {
    settings::open(seat, context)
}

/// The highlights.
#[must_use]
pub fn highlights(seat: Option<u32>, context: &Context) -> Next {
    highlights::open(seat, context)
}

/// The hotbars of seat `seat`'s character, or every character's.
#[must_use]
pub fn hotbars(seat: Option<u32>, context: &Context) -> Next {
    hotbars::open(seat, context)
}

/// The theme.
#[must_use]
pub fn theme(seat: Option<u32>, context: &Context) -> Next {
    theme::open(seat, context)
}

/// The keys of seat `seat`'s character, or every character's.
#[must_use]
pub fn keys(seat: Option<u32>, context: &Context) -> Next {
    keys::open(seat, context)
}
