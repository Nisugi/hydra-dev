//! The push relay: what lets a trigger on the desktop Hydra put a banner on
//! a phone running HydraFE.
//!
//! Apple takes pushes for an app only from whoever signs it, with that
//! team's key. The key cannot go inside Hydra, where anyone could take it,
//! so it lives on a server of the author's, and this relay hands each
//! desktop's alerts on:
//!
//! ```text
//! desktop Hydra --HTTPS, sealed--> nginx --> hydra-push --HTTP/2, JWT--> Apple --> phone
//! ```
//!
//! - `POST /register` gives a desktop its own token ([`desktops`]), asked for
//!   once, as the phone is paired.
//! - `POST /push`, with that token, takes a phone's device token and the
//!   alert, sealed by the desktop with a key only it and the phone hold. The
//!   relay never reads it: Apple is handed "Hydra" and the sealed bytes, and
//!   the app opens them on the phone ([`apns`]).
//! - `DELETE /register`, with the token, forgets it.
//!
//! Each desktop token and each phone is held to a rate ([`limit`]). Nothing
//! but the hashes of the desktop tokens is kept.

pub mod apns;
pub mod config;
pub mod desktops;
pub mod jwt;
pub mod limit;
pub mod serve;
