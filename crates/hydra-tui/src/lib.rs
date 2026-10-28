//! Hydra in a terminal.
//!
//! The screen is drawn inside Hydra's own process, from the same board the
//! windows and the web page draw from, and sent to whichever terminal
//! attached: `hydra-tui` in any terminal on this computer, or over SSH to
//! it. Several terminals can attach at once, each its own screen; closing
//! one leaves its characters playing.
//!
//! [`relay`] is Hydra's side: a screen kept for each terminal. [`client`]
//! is the terminal's: its keys and mouse sent, the frames drawn written.
//! [`wire`] is what they say to each other.

pub mod app;
pub mod arrange;
pub mod ask;
pub mod backend;
pub mod card;
pub mod chrome;
pub mod client;
pub mod client_keys;
pub mod edit;
pub mod editors;
pub mod find;
pub mod form;
pub mod hits;
pub mod hub;
pub mod keys;
pub mod layout;
pub mod logs;
pub mod menu;
pub mod opens;
pub mod overlay;
pub mod relay;
pub mod seat;
pub mod select;
pub mod story;
pub mod text;
pub mod theme;
pub mod vellum;
pub mod widgets;
pub mod wire;
pub mod work;

use std::path::PathBuf;

use hydra_board::Sessions;

/// What every screen draws from: the board, the runtime its requests run
/// on, and the data folder.
#[derive(Clone, Debug)]
pub struct Context {
    /// The board.
    pub sessions: Sessions,
    /// The runtime the hub's requests run on.
    pub runtime: tokio::runtime::Handle,
    /// The data folder.
    pub data: PathBuf,
}
