//! Game-specific data, kept under a game namespace.
//!
//! Hostnames, endpoint tables and anything else that names one game's
//! servers live here, directly under `src/gemstone/`, so shared modules stay
//! free of them. The modules here hold **data**: lookup tables of opaque
//! endpoint strings, with no `if game == ...` branch anywhere in them.
//!
//! # The `DragonRealms` rows, under a `gemstone/` path
//!
//! [`endpoint`]'s fourth row maps `prime.dr.game.play.net:4901` to
//! `dr.simutronics.net:11024`. That is a `DragonRealms` endpoint sitting under
//! `gemstone/`, which is **imprecise and deliberate**:
//!
//! - It is one row of a four-row table. Splitting the table to place one row
//!   correctly would mean two tables and two lookups for no behavioural
//!   difference.
//! - `DragonRealms` support is deferred **all-or-nothing**. A `dragonrealms/`
//!   directory created now to hold a single unreachable row would be the
//!   first piece of exactly the structure that deferral exists to avoid.
//!
//! When `DragonRealms` is genuinely taken on, the row moves with the rest of the
//! DR work. Until then it is inert -- Hydra never launches a DR game code.
//!
//! [`shim`]'s host remap has a `DragonRealms` row (`hydra.play.net`) on the same
//! terms: it is one branch of a two-branch rule that play.net's browser client
//! uses, and it is inert while no DR game code is launched.

pub mod endpoint;
pub mod shim;
pub mod weblogin;
