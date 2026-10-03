//! What a frontend shows of one character, with no toolkit in it.
//!
//! Blueprint: Cena's `cena-ui` (`view.rs`, `lines.rs`, `projection.rs`,
//! `theme.rs`) and the toolkit-free half of `cena-gui`'s story and input
//! history.
//!
//! - [`Story`]: the game's lines as the story window shows them, routed by
//!   the game's own stream declarations, with its prompts and what was sent,
//!   and each stream's own lines for a widget of it.
//! - [`History`]: what was typed, for up and down.
//! - [`validate_line`]: one command line, checked before it is sent.
//! - [`HubRequest`]: what a hub asks of whoever runs the sessions.
//! - [`PlayView`]: the room, the vitals, roundtime and cast time, and the
//!   connection, projected from a snapshot.
//! - [`object_menu`]: an object's menu, labelled from the game's dictionary.
//! - [`theme`]: every colour by its meaning, and the palette Hydra draws in.

pub mod highlight;
mod history;
mod hub;
mod input;
mod object_menu;
pub mod perf;
mod run;
pub mod settings;
pub mod story;
pub mod theme;
mod view;
mod wrayth_xml;

pub use history::{History, MAX_HISTORY};
pub use hub::{Account, HubControl, HubRequest, Listing, Login, Password, RosterCard, Saved};
pub use input::{InputError, MAX_COMMAND_BYTES, validate_line};
pub use object_menu::{MenuEntry, MenuGroup, link_command, object_menu};
pub use run::{RunLink, StyledRun, styled};
pub use story::{Shown, Story};
pub use view::{PlayView, RoomView, VitalView, room_description};
