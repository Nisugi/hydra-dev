//! The server clock, and what is derived from it.
//!
//! [`GameState::game_time_now`], [`GameState::in_roundtime`] and
//! [`GameState::roundtime_remaining`] -- one `impl` block, kept apart from
//! `state.rs` so that file stays under its size cap: **move code down, do not
//! raise the cap.**
//!
//! # Why these three and not some other three
//!
//! Because they are the only methods on [`GameState`] that answer a question
//! about **now**. Everything else in `state.rs` reports what the wire said;
//! these compare it against a clock that keeps running between frames. That is
//! also why they are the methods a roundtime gate calls, and why their
//! `Option` semantics needed a page of justification apiece.

use std::time::{Duration, Instant};

use super::GameState;

impl GameState {
    /// A prompt: the game's clock, and the end of the worn and reserve
    /// lists and of the chunk. Its own method so `GameState::apply` stays
    /// under clippy's 100 lines.
    pub(super) fn apply_prompt(&mut self, time: &str, text: &str) {
        self.prompt = Some(text.to_owned());
        // The server's clock, and when it reached us. Together these are what
        // make `game_time_now()` keep counting between prompts -- which
        // matters because a prompt is only sent when something happens, so
        // an idle client gets none at all (MEASURED).
        if let Ok(t) = time.parse::<u32>() {
            // A prompt carries a whole second, and lands anywhere inside
            // it. Counting from where it landed would start the second
            // over at each prompt, and a clock read between prompts would
            // skip or repeat a step. So the count keeps its footing while
            // the prompt agrees with it to the second, and moves only when
            // the server's clock has drifted from it. Kept, its start moves
            // on by as many seconds as the base does, or the time since the
            // last prompt would be counted twice.
            let kept = match (self.game_time, self.game_time_received.0) {
                (Some(base), Some(at)) if self.game_time_now() == Some(t) => {
                    at.checked_add(Duration::from_secs(u64::from(t.saturating_sub(base))))
                }
                _ => None,
            };
            self.game_time_received = super::Received(Some(kept.unwrap_or_else(Instant::now)));
            self.game_time = Some(t);
            // Effects that arrived with no clock -- the login burst precedes
            // its first prompt -- get their end time now (`effects.rs`,
            // `Effects::pending`).
            self.effects.anchor(t);
            // A clock set before its first prompt, as the login burst's
            // are, takes its length now.
            if let (Some(ends), None) = (self.roundtime_ends, self.roundtime_length) {
                self.roundtime_length = Some(ends.saturating_sub(t));
            }
            if let (Some(ends), None) = (self.cast_time_ends, self.cast_time_length) {
                self.cast_time_length = Some(ends.saturating_sub(t));
            }
        }
        // The worn and reserve lists end here, popped or not (`worn.rs`).
        self.close_lists();
        // **The chunk closes here**, and this is the only place it does. See
        // `state/chunks.rs`: a command's output has no terminator of its own,
        // so the prompt is the only boundary there is.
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
    /// monotonic clock. The single most important idea in this file.
    ///
    /// # Why extrapolate rather than read a clock
    ///
    /// **Timers must keep flowing between prompts.** A prompt is sent when
    /// something happens; nothing is sent when a roundtime merely ends.
    /// MEASURED: a session with a
    /// behavior firing once a second produced 58 prompts, and an idle one
    /// would produce none -- so anything that waits for a prompt to learn a
    /// roundtime ended waits forever in a quiet room.
    ///
    /// **Both sides stay in server time**, so clock skew cancels instead of
    /// needing correction. This is what made an elaborate skew-calibration
    /// design unnecessary: there is no comparison between two clocks anywhere
    /// in it, only an interval measured on one.
    ///
    /// Returns `None` until the first prompt arrives -- unknown, not a
    /// fabricated zero.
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
    /// `start_paused` -- the usual lever for this in async code -- is not
    /// available here: pulling an async runtime into the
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
    /// exactly this, and running many sessions in one process makes that
    /// likelier, not less.
    ///
    /// # Why a test needs it
    ///
    /// A test that pins a prompt second and asserts the clock equals it,
    /// through the wall clock, holds only while the suite runs inside one
    /// second of wall time: a slow machine crosses a boundary and reads one
    /// second later. **Not a flake** -- a real dependency on how long the
    /// process has been running.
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
    /// MEASURED: across three roundtimes the
    /// first plain `>` prompt landed **precisely** on `<roundTime value=>`, so
    /// `value` is the end instant rather than "somewhere inside that second".
    ///
    /// # `None` means unknown, and unknown is not `false`
    ///
    /// Returns `None` when **the clock** is unobserved -- no prompt has
    /// arrived, so there is nothing to compare against. A caller that treats
    /// that as "not in roundtime" is inventing a belief, and the type makes
    /// them write the decision down.
    ///
    /// # A roundtime that was never reported is OVER, not unknown
    ///
    /// When `roundtime_ends` is `None`, no roundtime has ever been reported,
    /// and that is the normal state at login: a character who has done
    /// nothing has no roundtime, and the first `<roundTime>` may not arrive
    /// for minutes. Reading it as unknown would have every `send_now` refuse
    /// for the whole of that window -- the feature disabled exactly when a
    /// fresh character is most likely to want a sigil. An unreported
    /// roundtime is *in the past*, not unheard-of.
    ///
    /// The asymmetry is the point: the **clock** is a fact about the
    /// connection that must be observed before anything can be compared, and
    /// the **roundtime** is a fact about the character that has a meaningful
    /// default. Concluding "a roundtime nobody has ever mentioned is not
    /// running" invents nothing.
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
    /// A behavior settles both before it acts: a stance change is declined
    /// with *"Cast Roundtime in effect"* while one runs. A cast roundtime
    /// never reported is over, as a roundtime is.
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

    /// How many seconds a clock set to end at the server second `ends`
    /// runs for from now: what a bar counting it down is full at. `None`
    /// when the server clock is not known yet; the next prompt gives it.
    #[must_use]
    pub fn length_to(&self, ends: u32) -> Option<u32> {
        let now = self.game_time_now()?;
        Some(ends.saturating_sub(now))
    }

    /// `<roundTime value=>`: the roundtime ends at the server second `ends`,
    /// and was set for as long as that is from now.
    pub(super) fn set_roundtime(&mut self, ends: u32) {
        self.roundtime_ends = Some(ends);
        self.roundtime_length = self.length_to(ends);
    }

    /// `<castTime value=>`: as [`Self::set_roundtime`], for a cast.
    pub(super) fn set_cast_time(&mut self, ends: u32) {
        self.cast_time_ends = Some(ends);
        self.cast_time_length = self.length_to(ends);
    }

    /// Seconds since the last prompt landed, on the local monotonic clock.
    ///
    /// The **one** place the wall clock is read. Every extrapolating method
    /// goes through here, so a caller driving the model from a timeline has a
    /// single thing to replace -- one home per fact.
    /// How long until the clock's next whole second, for whoever draws it
    /// to draw again then; `None` with no clock yet.
    #[must_use]
    pub fn until_next_second(&self) -> Option<std::time::Duration> {
        let at = self.game_time_received.0?;
        let elapsed = at.elapsed();
        let into = elapsed.as_secs_f64().fract();
        Some(std::time::Duration::from_secs_f64((1.0 - into).max(0.01)))
    }

    /// When the server's clock reaches `second`, on the local monotonic
    /// clock: the tick the prompts place, counted on from the last. A
    /// second already reached gives an instant in the past; `None` with no
    /// clock yet.
    ///
    /// The game lets a command through the instant its clock reaches a
    /// roundtime's end, and keeps no time finer than a second, so this
    /// instant is when a wait for that end is over.
    #[must_use]
    pub fn instant_of(&self, second: u32) -> Option<Instant> {
        let at = self.game_time_received.0?;
        let ahead = i64::from(second) - i64::from(self.game_time?);
        match u64::try_from(ahead) {
            Ok(ahead) => at.checked_add(Duration::from_secs(ahead)),
            Err(_) => at.checked_sub(Duration::from_secs(ahead.unsigned_abs())),
        }
    }

    /// How long until the roundtime and the cast roundtime are both over,
    /// to the tick: zero when neither runs, `None` with no clock yet.
    ///
    /// A wait for a roundtime sleeps this long and is over then, rather
    /// than looking again now and then and sending up to a beat late.
    #[must_use]
    pub fn until_out_of_roundtime(&self) -> Option<Duration> {
        self.until_tick(self.roundtime_ends.max(self.cast_time_ends))
    }

    /// [`Self::until_out_of_roundtime`] for the roundtime alone: what a
    /// move waits for, a cast roundtime not stopping one.
    #[must_use]
    pub fn until_roundtime_over(&self) -> Option<Duration> {
        self.until_tick(self.roundtime_ends)
    }

    /// How long until the clock reaches `end`: zero once it has, or with
    /// no end; `None` with no clock yet.
    fn until_tick(&self, end: Option<u32>) -> Option<Duration> {
        let now = self.game_time_now()?;
        Some(
            end.filter(|end| *end > now)
                .and_then(|end| self.instant_of(end))
                .map_or(Duration::ZERO, |at| {
                    at.saturating_duration_since(Instant::now())
                }),
        )
    }

    pub(super) fn elapsed_since_prompt(&self) -> u32 {
        self.game_time_received.0.map_or(0, |at| {
            u32::try_from(at.elapsed().as_secs()).unwrap_or(u32::MAX)
        })
    }
}
