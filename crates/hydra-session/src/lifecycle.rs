//! Where a session is in its life, and which connection it is on.
//!
//! Blueprint: Cena's `cena-session/src/lifecycle.rs`.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

/// Which connection a session is on: `0` for the first, one more for each
/// reconnect. A command stamped with an older generation was meant for a
/// connection that is gone, and is not sent on the new one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Generation(pub u32);

impl Generation {
    /// The first connection's.
    pub const FIRST: Self = Self(0);

    /// The next connection's.
    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0 + 1)
    }
}

/// The current generation, shared by the session and every handle to it.
#[derive(Clone, Debug, Default)]
pub struct GenerationCell(Arc<AtomicU32>);

impl GenerationCell {
    /// The generation now.
    #[must_use]
    pub fn get(&self) -> Generation {
        Generation(self.0.load(Ordering::Relaxed))
    }

    /// Move to the next generation, for a reconnect.
    #[allow(
        clippy::must_use_candidate,
        reason = "the move is the point; the new generation is a convenience"
    )]
    pub fn advance(&self) -> Generation {
        let next = self.get().next();
        self.0.store(next.0, Ordering::Relaxed);
        next
    }
}

/// Where a session is in its life.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// Opening a connection.
    #[default]
    Connecting,
    /// Connected; the game's login burst is arriving.
    Syncing,
    /// The burst is over: the game has set the character up.
    Ready,
    /// The connection dropped; another is coming.
    Reconnecting,
    /// The session has ended.
    Closed,
}
