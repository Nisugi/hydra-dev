//! Items as things, not as ids.
//!
//! The game names an item by an id that lasts one session: a relog gives
//! everything carried a new id, and a box comes back from the locksmith
//! pool as a new object. What was found, appraised, carried and sold is one
//! thing throughout, so the ledger keeps an item as one row and the ids it
//! has worn as its `item_ids`, each with when it was first and last seen.
//!
//! - [`identity`]: the keeper, one a character: an id in, the item row out,
//!   made on first sight.
//! - [`relog`]: the inventory before a logout and after the login walked
//!   together, so each item's old id becomes its new one.
//! - [`pool`]: a box dropped at the locksmith pool and the box handed back,
//!   linked by name and order.

pub mod identity;
pub mod pool;
pub mod relog;

pub use identity::{Identity, ItemId};
pub use pool::{Pool, Returned};
pub use relog::{Carried, walk};
