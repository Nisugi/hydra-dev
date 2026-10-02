//! The server clock, and what is derived from it.
//!
//! [`GameState::game_time_now`], [`GameState::in_roundtime`] and
//! [`GameState::roundtime_remaining`] -- one `impl` block, split out of
//! `state.rs` under Rule 4.1 (`plan/05:352-353`): **move code down, do not
//! raise the cap.** That file reached 402 lines against the 400 default when
//! `in_roundtime`'s correction was written down.
//!
//! # Why these three and not some other three
//!
//! Because they are the only methods on [`GameState`] that answer a question
//! about **now**. Everything else in `state.rs` reports what the wire said;
//! these compare it against a clock that keeps running between frames. That is
//! also why they are the methods a roundtime gate calls, and why their
//! `Option` semantics needed a page of justification apiece.

use std::time::Instant;

use super::GameState;

impl GameState {
    /// A prompt: the game's clock, and the end of the worn and reserve
    /// lists and of the chunk. Moved out of `GameState::apply` when the M7
    /// and GUI lines met there and took it past clippy's 100 lines.
    pub(super) fn apply_prompt(&mut self, time: &str, text: &str) {
        self.prompt = Some(text.to_owned());
        // The server's clock, and when it reached us. Together these are what
        // make `game_time_now()` keep counting between prompts -- which
        // matters because a prompt is only sent when something happens, so
        // an idle client gets none at all (`plan/15` §2a.1, MEASURED §2a.4a).
        if let Ok(t) = time.parse::<u32>() {
            self.game_time = Some(t);
            self.game_time_received = super::Received(Some(Instant::now()));
            // Effects that arrived with no clock -- the login burst precedes
            // its first prompt -- get their end time now (`effects.rs`,
            // `Effects::pending`).
            self.effects.anchor(t);
        }
        // The worn and reserve lists end here, popped or not (`worn.rs`).
        self.close_lists();
        // **The chunk closes here**, and this is the only place it does. See
        // `state/chunks.rs`: Lich closes container fills, combat chunks and
        // its own parser FSM on the prompt, for the same reason -- a
        // command's output has no terminator of its own.
        self.close_chunk();
    }

    /// The last prompt's own server time, unextrapolated.
    ///
    /// What a RECORD of the past wants: it is a fact of the stream, so a
    /// replay reads the same value. [`Self::game_time_now`] moves with the
    /// wall clock between prompts, which is what "is my roundtime over"
    /// wants and what a recorder must not use.
    #[must_use]
    pub const fn game_time(&self) -> Option<u32> {
        self.game_time
    }

    /// The server's clock **now**, extrapolated.
    ///
    /// The last prompt's timestamp plus how long ago it arrived on the local
    /// monotonic clock. Ported from Vellum
    /// (`core/state.rs`, `game_time_now`), and the single most important
    /// borrowed idea in this file.
    ///
    /// # Why extrapolate rather than read a clock
    ///
    /// **Timers must keep flowing between prompts.** A prompt is sent when
    /// something happens; nothing is sent when a roundtime merely ends
    /// (`plan/15` §2a.1, the author). MEASURED (§2a.4a): a session with a
    /// behavior firing once a second produced 58 prompts, and an idle one
    /// would produce none -- so anything that waits for a prompt to learn a
    /// roundtime ended waits forever in a quiet room.
    ///
    /// **Both sides stay in server time**, so clock skew cancels instead of
    /// needing correction. This is what made an elaborate skew-calibration
    /// design unnecessary: there is no comparison between two clocks anywhere
    /// in it, only an interval measured on one.
    ///
    /// Returns `None` until the first prompt arrives -- `plan/12` §5.2's
    /// `Unknown`, not a fabricated zero.
    #[must_use]
    pub fn game_time_now(&self) -> Option<u32> {
        self.game_time_after(self.elapsed_since_prompt())
    }

    /// [`Self::game_time_now`] with the elapsed interval **supplied** rather
    /// than read from the local clock.
    ///
    /// # Why this exists
    ///
    /// `game_time_now` reads `Instant::elapsed`, and **a test cannot control
    /// it.** `hydra-model` deliberately has no tokio dependency, so
    /// `start_paused` -- the lever that fixed the same defect in
    /// `send_now` -- is not available here: pulling an async runtime into the
    /// model crate to make one assertion deterministic buys determinism with
    /// the layering the workspace exists to enforce.
    ///
    /// So the interval becomes a parameter. Production still measures it;
    /// a test states it, and states `0` when it means "at the instant the
    /// prompt arrived".
    ///
    /// **This is not a test-only method.** A caller that already knows how
    /// much time has passed -- a replay, a recorded session, anything driving
    /// the model from a timeline rather than from the wall clock -- wants
    /// exactly this, and M5's N-sessions-one-process makes that likelier, not
    /// less.
    ///
    /// # The defect it closes
    ///
    /// `status_and_clock.rs`'s roundtime test pinned a prompt second and
    /// asserted the clock equalled it. That held only while the suite ran
    /// inside one second of wall time: CI's Windows runner crossed a boundary
    /// and read one second later, so the test failed on the slow machine and
    /// passed on the fast one. **Not a flake** -- a real dependency on how
    /// long the process had been running.
    #[must_use]
    pub fn game_time_after(&self, elapsed: u32) -> Option<u32> {
        Some(self.game_time?.saturating_add(elapsed))
    }

    /// Whether the character is in roundtime.
    ///
    /// Compares the extrapolated server clock against
    /// [`Self::roundtime_ends`], both in server epoch seconds.
    ///
    /// # This test is EXACT, not approximate
    ///
    /// MEASURED 2026-09-18 (`plan/15` §2a.4a): across three roundtimes the
    /// first plain `>` prompt landed **precisely** on `<roundTime value=>`, so
    /// `value` is the end instant rather than "somewhere inside that second".
    ///
    /// # `None` means unknown, and unknown is not `false`
    ///
    /// Returns `None` when **the clock** is unobserved -- no prompt has
    /// arrived, so there is nothing to compare against. A caller that treats
    /// that as "not in roundtime" is making exactly the assumption `plan/12`
    /// §5.2 forbids, and the type makes them write the decision down.
    ///
    /// # A roundtime that was never reported is OVER, not unknown
    ///
    /// **CORRECTED 2026-09-18.** This returned `None` when `roundtime_ends`
    /// was `None`, treating "no roundtime has ever been reported" as an
    /// unknown. That is wrong, and it is the normal state at login: a
    /// character who has done nothing has no roundtime, and the first
    /// `<roundTime>` may not arrive for minutes. Under the old reading every
    /// `send_now` refused for the whole of that window -- the feature disabled
    /// exactly when a fresh character is most likely to want a sigil.
    ///
    /// VERIFIED against Lich, which is the reference for what the wire means:
    /// `@roundtime_end = 0` at
    /// `reference/lich-5/lib/common/xmlparser.rb:62`, and `waitrt?` compares
    /// `roundtime_end - now > 0` (`lib/global_defs.rb:283`). An unreported
    /// roundtime is therefore *in the past*, not unheard-of. The same holds
    /// for Vellum's `expires_at` model.
    ///
    /// The asymmetry is the point: the **clock** is a fact about the
    /// connection that must be observed before anything can be compared, and
    /// the **roundtime** is a fact about the character that has a meaningful
    /// default. `plan/12` §5.2 is about not inventing beliefs; concluding "a
    /// roundtime nobody has ever mentioned is not running" invents nothing.
    #[must_use]
    pub fn in_roundtime(&self) -> Option<bool> {
        self.in_roundtime_after(self.elapsed_since_prompt())
    }

    /// [`Self::in_roundtime`] against a supplied interval. See
    /// [`Self::game_time_after`] for why the seam exists.
    #[must_use]
    pub fn in_roundtime_after(&self, elapsed: u32) -> Option<bool> {
        let now = self.game_time_after(elapsed)?;
        Some(self.roundtime_ends.is_some_and(|ends| now < ends))
    }

    /// How many seconds of roundtime remain, or `None` if the clock is
    /// unknown.
    ///
    /// Saturates at zero rather than going negative: a roundtime that has
    /// passed has no remainder. A roundtime that was **never reported** also
    /// has none -- `Some(0)`, for the reason [`Self::in_roundtime`] gives at
    /// length. The two methods must agree, or a caller could be told it is not
    /// in roundtime and then handed a remainder.
    #[must_use]
    pub fn roundtime_remaining(&self) -> Option<u32> {
        self.roundtime_remaining_after(self.elapsed_since_prompt())
    }

    /// [`Self::roundtime_remaining`] against a supplied interval. See
    /// [`Self::game_time_after`] for why the seam exists.
    #[must_use]
    pub fn roundtime_remaining_after(&self, elapsed: u32) -> Option<u32> {
        let now = self.game_time_after(elapsed)?;
        Some(
            self.roundtime_ends
                .map_or(0, |ends| ends.saturating_sub(now)),
        )
    }

    /// Whether a **cast** roundtime is running: [`Self::in_roundtime`]'s
    /// answer for `<castTime value=>`, with its rules.
    ///
    /// A behavior settles both before it acts (`plan/30` §3): Lich's stance
    /// change is declined with *"Cast Roundtime in effect"* (`stance.rb`), and
    /// its `safest` stance is `guarded` rather than `defensive` while one runs.
    /// A cast roundtime never reported is over, as a roundtime is -- Lich
    /// starts `@cast_roundtime_end` at 0 (`reference/lich-5/lib/common/xmlparser.rb:63`)
    /// and `waitcastrt?` compares `cast_roundtime_end - now > 0`
    /// (`lib/global_defs.rb:288`).
    #[must_use]
    pub fn in_casttime(&self) -> Option<bool> {
        self.in_casttime_after(self.elapsed_since_prompt())
    }

    /// [`Self::in_casttime`] against a supplied interval. See
    /// [`Self::game_time_after`] for why the seam exists.
    #[must_use]
    pub fn in_casttime_after(&self, elapsed: u32) -> Option<bool> {
        let now = self.game_time_after(elapsed)?;
        Some(self.cast_time_ends.is_some_and(|ends| now < ends))
    }

    /// How many seconds of cast roundtime remain; [`Self::roundtime_remaining`]
    /// for `<castTime>`.
    #[must_use]
    pub fn casttime_remaining(&self) -> Option<u32> {
        self.casttime_remaining_after(self.elapsed_since_prompt())
    }

    /// [`Self::casttime_remaining`] against a supplied interval.
    #[must_use]
    pub fn casttime_remaining_after(&self, elapsed: u32) -> Option<u32> {
        let now = self.game_time_after(elapsed)?;
        Some(
            self.cast_time_ends
                .map_or(0, |ends| ends.saturating_sub(now)),
        )
    }

    /// Seconds since the last prompt landed, on the local monotonic clock.
    ///
    /// The **one** place the wall clock is read. Every extrapolating method
    /// goes through here, so a caller driving the model from a timeline has a
    /// single thing to replace -- Rule 2.2a, one home per fact.
    pub(super) fn elapsed_since_prompt(&self) -> u32 {
        self.game_time_received.0.map_or(0, |at| {
            u32::try_from(at.elapsed().as_secs()).unwrap_or(u32::MAX)
        })
    }
}
