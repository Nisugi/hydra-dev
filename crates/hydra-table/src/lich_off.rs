//! `.lich` in a Hydra built without Lich: no Lich runs behind a character,
//! and `.lich` says so rather than going to the game.

use std::sync::Arc;

use hydra_session::claimant::Claimed;
use hydra_session::{Notice, NoticeKind, Origin, SessionHandle};

/// Every character's Lich that runs: none, in this build.
#[derive(Clone, Default)]
pub struct Lichs(());

impl Lichs {
    /// A character's Lich started as its session starts: none here.
    pub fn at_start(&self, _handle: &SessionHandle, _character: &str) {}

    /// A character's Lich stopped: none runs here.
    #[expect(clippy::unused_async, reason = "the Lich build's call")]
    pub async fn close(&self, _character: &str) {}

    /// Every Lich stopped: none runs here.
    #[expect(clippy::unused_async, reason = "the Lich build's call")]
    pub async fn shutdown(&self) {}
}

/// `.lich` on the character's command line, typed by the player: answered
/// that this Hydra runs no Lich.
#[must_use]
pub fn family(
    handle: SessionHandle,
    _roster_name: String,
    _lichs: Lichs,
) -> crate::commands::Handler {
    Arc::new(move |line: &str, origin: Origin| {
        let mut words = line.split_whitespace();
        if !words.next()?.eq_ignore_ascii_case("lich") || origin != Origin::Player {
            return None;
        }
        handle.say_unlogged(Notice::line(NoticeKind::Info, "This Hydra runs no Lich.").answering());
        Some(Claimed::Done)
    })
}
