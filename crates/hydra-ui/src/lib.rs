//! What a frontend shows of one character, with no toolkit in it.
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
//! - [`bounty`]: a bounty in brief, for a bounty window kept small.

pub mod bounty;
pub mod channel_line;
pub mod combat_line;
pub mod condition;
pub mod creature_line;
pub mod emoji;
pub mod frame;
pub mod highlight;
pub mod history;
pub mod hotbar;
mod hub;
pub mod injuries;
mod input;
pub mod inventory;
pub mod lookout_line;
pub mod macros;
pub mod merge;
mod object_menu;
pub mod perf;
pub mod picture;
mod run;
pub mod settings;
pub mod sorter;
pub mod story;
pub mod theme;
mod view;
mod wrayth_xml;

pub use history::{History, MAX_HISTORY};
pub use hub::{
    Account, HubControl, HubRequest, Listing, Login, Password, RosterCard, Saved, TeamCard,
    TeamMode,
};
pub use input::{InputError, MAX_COMMAND_BYTES, validate_line};
pub use merge::{MergedHistory, MergedLine, Merger};
pub use object_menu::{MenuEntry, MenuGroup, link_command, object_menu};
pub use run::{
    PROMPT, RunLink, StyledRun, TIMESTAMP, game_line, is_web, preset_token, prompt_coloured,
    run_rgb, run_token, styled,
};
pub use story::{Shown, Story};
pub use view::{PlayView, RoomView, VitalView, exit_word, room_description};
