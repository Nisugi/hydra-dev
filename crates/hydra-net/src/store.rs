//! The play.net store: the month's Simucoins, claimed without a browser.
//!
//! The store's pages are read ([`page`]) and its sign-in and claim are made
//! ([`http`]). What can be tested without a network -- the pages -- is pure
//! and kept apart from what fetches them.

pub mod http;
pub mod page;

pub use http::{Failure, Family, Visit, visit};
