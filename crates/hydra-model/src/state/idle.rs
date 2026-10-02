//! The server's idle warning: reading it, and clearing it.
//!
//! Split out of `state.rs` beside [`clock`](super::clock) and
//! [`reconnect`](super::reconnect), under Rule 4.1 (`plan/05:352-353`) -- move
//! code down, do not raise the cap.
//!
//! # What this is for
//!
//! `MAX_UNATTENDED_LOSSES = 2` exists because the game idle-kicks after ~30
//! minutes, and an idle kick is the one disconnect where **the connection worked
//! perfectly** -- so the supervisor's `worked` test resets the backoff ladder and
//! it reconnects at the one-second rung, idles for another 30 minutes, and is
//! kicked again. The cap stops that only after two full cycles.
//!
//! The server announces it in advance, in plain text. Lich strips the bells and
//! discards the line; `VellumFE` never mentions it. Full evidence and rationale
//! in `crates/hydra-model/tests/idle_warning.rs`.
//!
//! # The three states, and why the field is private
//!
//! | [`GameState::idle_warned`] | [`GameState::idle_warned_at`] | Means |
//! |---|---|---|
//! | `false` | `None` | never warned, or answered since |
//! | `true` | `None` | warned before any prompt, so no server clock yet |
//! | `true` | `Some(t)` | warned at server second `t` |
//!
//! Three states, held in a named `IdleWarning` enum rather than an
//! `Option<Option<u32>>` -- that was the first shape and clippy's `option_option`
//! objected, correctly. Review pattern (A) in `plan/19` is an `Option` read as
//! two states where three exist, and a nested one makes a reader decode the
//! nesting to find the third. The field stays private and these methods are the
//! contract.

use super::GameState;

/// Whether the server has warned about idling, and when.
///
/// **Three states, so a named enum rather than `Option<Option<u32>>`.** That was
/// the first shape here and clippy's `option_option` objected, correctly: the
/// review pattern `plan/19` (A) records is an `Option` read as two states where
/// three exist, and a nested one makes a reader decode the nesting to find the
/// third. Naming them costs nine lines and removes the decoding.
///
/// Moved here from `state.rs` on 2026-09-20 under Rule 4.1, when `pub mod
/// combat;` took that file to 551 of its 550-line cap: the type lives with the
/// three methods that read it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum IdleWarning {
    /// Never warned, or warned and since answered by an outbound command.
    #[default]
    None,
    /// Warned before any `<prompt>` arrived, so there was no server clock to
    /// stamp. Real, and not the same as never warned -- the login burst carries
    /// no prompt until its end.
    Unstamped,
    /// Warned at this server epoch second.
    At(u32),
}

impl GameState {
    /// Has the server warned that this character is idle, without an answer
    /// since?
    ///
    /// The supervisor's question. `true` means the next disconnect is most likely
    /// an idle kick rather than a lost network, which is the difference between
    /// "back off and retry" and "stop, nobody is here".
    #[must_use]
    pub const fn idle_warned(&self) -> bool {
        !matches!(self.idle_warning, IdleWarning::None)
    }

    /// The server clock when the warning arrived, if there was one.
    ///
    /// `None` when not warned **or** when warned with no clock yet, which is why
    /// [`Self::idle_warned`] is the liveness test and this is only the timestamp.
    /// Conflating them would make a warning during the login burst -- before the
    /// first prompt -- read as no warning at all.
    #[must_use]
    pub const fn idle_warned_at(&self) -> Option<u32> {
        match self.idle_warning {
            IdleWarning::At(at) => Some(at),
            IdleWarning::None | IdleWarning::Unstamped => None,
        }
    }

    /// The character acted, so the warning is answered.
    ///
    /// Called by the session actor on every outbound write, because **only an
    /// outbound command answers an idle warning** and this model is inbound-only.
    ///
    /// The obvious alternative -- clear it on the next `<prompt>` -- is wrong, and
    /// measurably so: on `GSIV-Dicate` (2024-10-12) the session idled on for
    /// minutes after the warning while prompts arrived every few seconds, driven
    /// by `dialogData id='Buffs'` refreshes and a bystander's emote. A prompt
    /// means something happened, not that the player did something.
    ///
    /// Idempotent, and cheap enough to call unconditionally: it is one enum store
    /// on a path that is already doing a socket write.
    pub const fn answer_idle_warning(&mut self) {
        self.idle_warning = IdleWarning::None;
    }
}

/// The server's idle warning, exactly as it arrives once the parser has stripped
/// the bell characters that wrap it on the wire.
///
/// MEASURED 2026-09-19: 6 occurrences across 6 characters in the log archive,
/// byte-identical every time. Matched whole, never as a substring -- see
/// `GameState::apply`.
///
/// # Nothing inbound clears it
///
/// A measurement rather than an omission. The obvious guess -- "the next
/// prompt means the player answered" -- is false: MEASURED on `GSIV-Dicate`
/// (2024-10-12), the session idled on for minutes after the warning with
/// prompts arriving every few seconds, driven by `dialogData id='Buffs'`
/// refreshes and by a bystander emoting. **A prompt is sent when ANYTHING
/// happens, not when the player acts.**
///
/// Only an OUTBOUND command answers an idle warning, and this model is
/// inbound-only by design. So the actor clears it on write --
/// `cena-session/src/actor/io.rs`, in `write_bounded`, which is the one
/// chokepoint all three send paths pass through.
///
/// # Why this one line is text-derived
///
/// For the reasons `tests/idle_warning.rs` records: it is an exact string with
/// nothing to extract, and the supervisor cannot otherwise tell an idle kick
/// from a network drop.
///
/// Matched with `trim() ==`, not `contains`: a player can say anything, and a
/// `contains` would let one make the supervisor stop reconnecting by typing
/// it.
pub(crate) const IDLE_WARNING: &str = "YOU HAVE BEEN IDLE TOO LONG. PLEASE RESPOND.";
