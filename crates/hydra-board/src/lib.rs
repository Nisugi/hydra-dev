//! The board: what Hydra's windows, its web page and its binary share, with
//! no window toolkit in it.
//!
//! Every character seated ([`Sessions`], [`Seat`]): what its feed heard and
//! its last snapshot, and the way to send it a line; the highlights its
//! story looks through; the hotbars and the controller's wheel as their
//! files say, which the window and the page both resolve; and the files
//! Hydra keeps for each character, read and written off the caller's
//! thread. Whatever draws the board wakes through [`Wake`], which it fills
//! in while it is open.
//!
//! What a frontend keeps in files besides: the keybinds ([`keys`]), the hub
//! card's design ([`card`]), what each character typed ([`history`]) and
//! the effects it tracks ([`tracked`]).
//!
//!
pub mod banner;
pub mod binding;
pub mod card;
pub mod chips;
pub mod clip;
pub mod colours;
pub mod containers;
pub mod disk;
pub mod enhancive_timers;
pub mod highlights;
pub mod history;
pub mod hotbars;
pub mod kept;
pub mod keys;
pub mod lookout;
pub mod looks;
pub mod macros;
pub mod merchants;
pub mod own;
pub mod pad;
pub mod perf_log;
pub mod push;
pub mod rows;
pub mod seat;
pub mod sessions;
pub mod store;
pub mod stream_rules;
pub mod targets;
pub mod tracked;
pub mod trainer;
pub mod uberbar;
pub mod upkeep;
pub mod vellum_import;
pub mod wizard_import;

use hydra_session::State;
use hydra_ui::theme::Token;

pub use highlights::{Called, Highlights};
pub use hotbars::{button_lines, hotbar_command, hotbars_for, hotbars_paths};
pub use macros::{
    keep as keep_macro, macro_chain, macros_for, macros_paths, remove as remove_macro,
};
pub use own::{
    RECORD_ENV, keeps_player_log, records_by_default, records_sessions, starts_fresh_after,
    updates, web_page, web_page_port,
};
pub use pad::touch::{TOUCH, TouchSlice, TouchWheel, touch_command, touch_wheel};
pub use seat::{Seat, Wake, Windows};
pub use sessions::{Fetch, Glance, Merged, Open, Opener, Sessions, Update, WebAt};

/// What a card calls a connection, and the colour it says it in.
#[must_use]
pub const fn connection(lifecycle: State) -> (&'static str, Token) {
    match lifecycle {
        State::Connecting => ("Connecting", Token::Accent),
        State::Syncing => ("Logging in", Token::Accent),
        State::Ready => ("Connected", Token::Stamina),
        State::Reconnecting => ("Reconnecting", Token::Warning),
        State::Closed => ("Closed", Token::Wrong),
    }
}
