//! Hydra's windows: egui, drawing each character from its session.
//!
//! Each character has a play window: one command input,
//! and its widgets -- the story, the streams, the room, the vitals, the
//! clocks, the injuries, the effects and the rest -- held by windows inside
//! it that drag, resize, snap to a grid and sit in drawers, the layout kept
//! by the character's name, and keys bound to what they do (`keys`). The hub
//! lists every character, brings each one's window up, and launches the
//! roster's characters and new logins. What a window shows is `hydra-ui`'s,
//! projected without a toolkit; this draws it.

mod app;
mod attention;
pub mod bar;
mod calibration;
mod carry;
mod disk;
mod doll_art;
mod doll_import;
mod explorer;
#[cfg(test)]
mod fixture;
mod fonts;
mod highlight_editor;
mod highlights;
mod hotbar_editor;
mod hotbars;
mod hub;
mod keys;
mod launch;
mod layout;
mod logs;
mod menu;
mod own;
mod pad;
mod perf_log;
mod pictures;
mod placement;
mod play;
mod seat;
mod sessions;
mod settings_menu;
mod snap;
mod store;
mod surveyor;
mod teams;
mod text;
mod theme;
mod theme_editor;
mod titlebar_page;
mod tracked;
mod trainer;
mod widget;

pub use app::{TITLE, run};
pub use highlights::Highlights;
pub use hotbars::{hotbar_command, hotbars_for, hotbars_paths};
pub use hub::connection;
pub use own::{RECORD_ENV, keeps_player_log, records_sessions, web_page, web_page_port};
pub use pad::touch::{TOUCH, TouchSlice, TouchWheel, touch_command, touch_wheel};
pub use seat::{Seat, Wake};
pub use sessions::{Glance, Open, Opener, Sessions, WebAt};
