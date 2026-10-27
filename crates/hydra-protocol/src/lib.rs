//! hydra-protocol
//!
//! The wire layer. Bytes arrive; [`frame::Frame`]s leave. This crate is the
//! vocabulary boundary: nothing above it ever sees a raw byte or an unparsed
//! string. The one deliberate exception is [`frame::Frame::UnknownTag`],
//! which carries a tag nothing models so that it is never lost.
//!
//! Read [`frame`] for what the wire can say, [`parser`] for how a line becomes
//! frames and why the parser is hand-rolled, and [`scrub`] for the redaction
//! the committed fixtures pass through.

pub mod frame;
pub mod numbers;
pub mod parser;
pub mod runs;
pub mod scrub;
pub mod tags;
pub mod text;
pub mod write;

pub use frame::{
    Capacity, CmdListEntry, CmdListUpdate, Continuation, EbonGateMerchant, Frame, InventoryItem,
    InventoryResponse, ItemDetail, ItemView, Menu, MenuItem, MerchantStatus, Objective,
    ObjectivesAction, RoomMeta,
};
pub use parser::Parser;
