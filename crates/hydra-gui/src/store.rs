//! Writing a file the windows keep -- a layout, the tracked effects, a
//! doll's calibrated picture -- so it is never left half written: the
//! session's own write ([`hydra_session::store`]), which keeps a
//! character's facts the same way.

pub(crate) use hydra_session::store::{save_bytes, save_json};
