//! Items as things, not as ids.
//!
//! The game names an item by an id that lasts one session: a relog gives
//! everything carried a new id, and a box comes back from the locksmith
//! pool as a new object. What was found, appraised, carried and sold is one
//! thing throughout, so the ledger keeps an item as one row and the ids it
//! has worn as its `item_ids`, each with when it was first and last seen.
//!
//! - [`ascension`]: the creatures whose searches count toward ascension
//!   gemstones and dust, from the list the crate carries.
//! - [`finds`]: the rare finds reported: gemstones, dust, keys and locks,
//!   legendary treasures, each against the searches it took.
//! - [`identity`]: the keeper, one a character: an id in, the item row out,
//!   made on first sight.
//! - [`relog`]: the inventory before a logout and after the login walked
//!   together, so each item's old id becomes its new one.
//! - [`pool`]: a box dropped at the locksmith pool and the box handed back,
//!   linked by name and order.
//! - [`recorder`]: each loot event the model read, written as rows against
//!   its items.
//! - [`task`]: the recorder on a session, and the inventory asked of the
//!   game at login and before a quit.
//! - [`catalog`]: the reports named, for a window that lists them.
//! - [`report`]: lines from rows, and `.loot`.

pub mod ascension;
pub mod catalog;
pub mod finds;
pub mod identity;
pub mod pool;
pub mod recorder;
pub mod relog;
pub mod report;
pub mod task;

pub use ascension::{Listing, listed};
pub use catalog::{CATALOG, Entry};
pub use identity::{Identity, ItemId};
pub use pool::{Pool, Returned};
pub use recorder::Recorder;
pub use relog::{Carried, carried, walk};
pub use report::{HELP, answer, run};
pub use task::{ANSWER_WITHIN, ask_inventory, start};
