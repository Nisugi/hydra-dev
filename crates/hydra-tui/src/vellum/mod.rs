//! The terminal's widgets for the windows of a Vellum layout: each a
//! struct filled with what it shows and drawn into its area. They are filled
//! from a character's state (`feed.rs`, `lists.rs`, `panels.rs`, `text.rs`),
//! and each window's frame is drawn once (`crate::chrome`), so a widget here
//! draws its content alone.

pub mod betrayer;
pub mod compass;
pub mod container;
pub mod containers;
pub mod countdown;
pub mod dashboard;
pub mod data;
pub mod dialog;
pub mod encumbrance;
pub mod feed;
pub mod gs4_experience;
pub mod hand;
pub mod indicator;
pub mod injury_doll;
pub mod inventory;
pub mod items;
pub mod list_widget;
pub mod lists;
pub mod minivitals;
pub mod missing_spells;
pub mod panels;
pub mod players;
pub mod progress_bar;
pub mod quests;
pub mod quickbar;
pub mod room_window;
pub mod scrollable_container;
pub mod selection;
pub mod spacer;
pub mod spells;
pub mod support;
pub mod tabbed_text_window;
pub mod targets;
pub mod text;
pub mod text_window;
