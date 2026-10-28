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
//! - [`widget`]: the catalog of widgets a player places, each kind's name,
//!   group and size.
//! - [`lines`]: how the story and a stream show their lines: times, the
//!   prompts and echoes left out, Hydra's answers.
//! - [`printed`]: the game state's print as a tree, and a value found in it.
//! - [`complete`]: a line typed finished, by the ghost and by Tab.
//! - [`sheet`]: the character sheet in words: the gauges' words, field
//!   experience, blood points, and the lines the sheet's widgets say.
//! - [`room`]: the room's parts as runs, its targets, its fighters.
//! - [`effects`]: the effect lists' rows, the player's own timers, and the
//!   spell circles' colours.
//! - [`quick`]: the quick bar's pages and the parts of the one shown.
//! - [`settings`]: a settings page, and how a value is shown and typed.

pub mod bounty;
pub mod channel_line;
pub mod combat_line;
pub mod complete;
pub mod condition;
pub mod creature_line;
pub mod dialog_layout;
pub mod effects;
pub mod emoji;
#[doc(hidden)]
pub mod fixture;
pub mod frame;
pub mod highlight;
pub mod history;
pub mod hotbar;
mod hub;
pub mod injuries;
mod input;
pub mod inventory;
pub mod lines;
pub mod lookout_line;
pub mod macros;
pub mod merge;
mod object_menu;
pub mod perf;
pub mod picture;
pub mod printed;
pub mod quick;
pub mod room;
mod run;
pub mod settings;
pub mod sheet;
pub mod sorter;
pub mod story;
pub mod theme;
mod view;
pub mod widget;
mod wrayth_xml;

pub use history::{History, MAX_HISTORY};
pub use hub::{
    Account, HubControl, HubRequest, Listing, Login, Password, RosterCard, Saved, TeamCard,
    TeamMode,
};
pub use input::{InputError, MAX_COMMAND_BYTES, validate_line};
pub use merge::{MergedHistory, MergedLine, Merger};
pub use object_menu::{MenuEntry, MenuGroup, MenuItem, link_command, menu_tree, object_menu};
pub use run::{
    PROMPT, RunLink, StyledRun, TIMESTAMP, game_line, is_web, preset_token, prompt_coloured,
    run_rgb, run_token, styled,
};
pub use story::{Shown, Story};
pub use view::{PlayView, RoomView, VitalView, exit_word, room_description};
