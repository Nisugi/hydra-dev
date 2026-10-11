//! Typed spell casting: with a character's caster on, a spell number or one
//! of its spell aliases typed, with a target and a count if wanted, becomes a
//! cast.
//!
//! ```text
//! 901                  incant 901
//! 901 kobold           prepare 901, then cast kobold
//! 901 second kobold 3  prepare 901, then cast second kobold 3
//! zap kobold           the same, with `zap` an alias of 901
//! ```
//!
//! What a cast does is worked out here, from the line, the character's
//! settings ([`settings`]), the spell table and what the character is and
//! has ([`mod@plan`]); the game's answers are read by [`answers`].
//!
//! - [`mod@request`]: a typed line as a cast asked for, or not.
//! - [`mod@plan`]: the checks a cast passes or is refused by, its stance, its
//!   verb, and the commands it sends.
//! - [`answers`]: what the game says to a prepare, a cast, a release and a
//!   stance, as each needs to know.

pub mod answers;
pub mod driver;
pub mod plan;
pub mod request;
pub mod settings;

pub use driver::start;
pub use plan::{Cast, Commands, Verb, plan};
pub use request::{Request, request};
pub use settings::{CasterSettings, Options};
