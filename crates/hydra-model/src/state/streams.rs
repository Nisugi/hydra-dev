//! Per-stream text buffers.
//!
//! Kept apart from `state.rs` beside `clock`, `idle` and `reconnect` (private
//! siblings, so named rather than linked) -- move code down, do not raise the
//! cap.
//!
//! # What this is not
//!
//! **Not a window manager.** A map of buffers and the routing rule; layout
//! belongs to the UI. Widget subscribers, route maps, discard lists and
//! text-to-speech are all frontend concerns that would make this crate know
//! about windows.
//!
//! # The routing rule: read it off the frame
//!
//! [`TextFrame::stream`](hydra_protocol::frame::TextFrame) is stamped by the
//! parser on every run, so there is no `current_stream` cursor here to keep in
//! sync. A cursor would have to be fixed up on pop, on resume and on prompt --
//! three places that can disagree. Reading it off the frame is the same
//! routing with the state removed.
//!
//! So [`StreamPush`](hydra_protocol::Frame::StreamPush),
//! [`StreamPop`](hydra_protocol::Frame::StreamPop),
//! [`StreamResume`](hydra_protocol::Frame::StreamResume) and the prompt barrier
//! need **no handling here at all**: the parser has already accounted for them by
//! the time a `Frame::Text` carries its stream. They are still published, for a
//! renderer that wants to know a window opened.
//!
//! # What clears a buffer: `clearStream`, and nothing else
//!
//! MEASURED over 16 files across 4 characters: of **2,722** `pushStream` tags,
//! **2,721** are immediately preceded by a `clearStream` of the same id. The
//! single exception is a `thoughts` push -- a live feed, where clearing would
//! discard the session's chatter.
//!
//! Clearing on PUSH instead would need exceptions: a `perception` buffer that
//! must not be cleared on push, a `sprite` component the game sends EMPTY on
//! every room change. Honouring the wire's own clear needs none of that: it
//! gets snapshot semantics for `room` and `inv` because the wire sends the
//! clear, and accumulation for `thoughts` because it does not.
//!
//! Evidence and the full census are in
//! `crates/hydra-model/tests/stream_routing.rs`.

/// How many completed lines one stream retains before the oldest are dropped.
///
/// **A scrollback depth, not a protocol fact.** A chunk caps at 200 lines
/// (`chunks.rs`), but this is display history rather than one command's
/// output, so it is
/// larger: 2,000 lines is roughly what a terminal scrollback holds and well
/// past what any classifier looks back over.
///
/// Fixed rather than configurable: no config option with one value. When a
/// frontend needs a different depth it will say so, and that is
/// the moment to make it a parameter.
pub const MAX_STREAM_LINES: usize = 2_000;

impl GameState {
    /// Keep the text of each stream, up to `lines` of it, from here on:
    /// nothing in Hydra reads the model's copy of the stream text (the
    /// story keeps the text every window draws), so none is kept unless a
    /// consumer asks, and a snapshot of the state copies none. `0` keeps
    /// none, which is the default.
    pub fn retain_streams(&mut self, lines: usize) {
        self.retained = lines;
        if lines == 0 {
            self.streams.clear();
        }
    }
}

/// How many completed lines were routed, and how many the cap discarded.
///
/// **Seen is not retained**, and the difference is why both are counted: *"the
/// model never lags however far behind a subscriber falls"* is a claim about
/// being FED, which a retained-line count cannot express once a cap starts
/// dropping. `event_ring.rs` asserts the first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LineTally {
    /// Completed lines ever routed.
    pub seen: u64,
    /// Lines discarded to [`MAX_STREAM_LINES`].
    pub dropped: u64,
}

use super::GameState;
use hydra_protocol::frame::TextFrame;
use hydra_protocol::runs::Runs;

/// Buffered lines per stream id; `""` is the main window.
///
/// `BTreeMap`, not `HashMap`, for the reason
/// [`Vitals`](super::Vitals) already gives: a replay reads this state, and
/// a `HashMap`'s iteration order varies run to run.
///
/// Each buffer is a `Ring` (`state/ring.rs`), not a `Vec`: at
/// [`MAX_STREAM_LINES`] a `Vec::remove(0)` would shift 1,999 lines to drop
/// one, on every line the main window received. `pub(crate)` because the
/// ring is.
pub(crate) type StreamBuffers = std::collections::BTreeMap<String, super::ring::Ring<Runs>>;

impl GameState {
    /// How many completed lines this session has ever routed.
    ///
    /// **Counts what the model was FED, not what it kept.** The two diverge
    /// once [`MAX_STREAM_LINES`] starts dropping.
    #[must_use]
    pub const fn lines_seen(&self) -> u64 {
        self.tally.seen
    }

    /// How many lines the scrollback cap has discarded.
    ///
    /// Reported rather than silent, the rule `Chunk::dropped` follows: a
    /// consumer may want to know its history is incomplete, and nothing is
    /// dropped without saying so.
    #[must_use]
    pub const fn lines_dropped(&self) -> u64 {
        self.tally.dropped
    }

    /// One stream's buffered lines, oldest first.
    ///
    /// An unseen stream is **empty rather than absent**: there is nothing worth
    /// modelling between "declared and empty" and "never mentioned", because both
    /// render as nothing. That also keeps a caller from unwrapping an `Option` at
    /// every call site to ask a question with one sensible answer.
    #[must_use]
    pub fn stream(&self, id: &str) -> &[Runs] {
        self.streams
            .get(id)
            .map_or(&[], super::ring::Ring::as_slice)
    }

    /// Every stream that has received text, in id order.
    ///
    /// A `streamWindow` declaration does **not** appear here. MEASURED: 16
    /// distinct `streamWindow` ids against 6 ever pushed to, so treating a
    /// declaration as a buffer would invent ten empty ones per login. A
    /// declaration is layout information, and layout is the UI's.
    pub fn streams(&self) -> impl Iterator<Item = (&str, &[Runs])> {
        self.streams
            .iter()
            .map(|(id, lines)| (id.as_str(), lines.as_slice()))
    }

    /// What each stream declared it does when its window is **closed**.
    ///
    /// The other half of the note above: a `streamWindow` declaration is not a
    /// buffer, but it is not nothing either. It says whether a closed window's
    /// text falls through to main, falls through styled, is re-routed, or is a
    /// duplicate to be dropped -- which is what stops `speech` rendering twice.
    ///
    /// See [`stream_windows`](super::stream_windows) for the rule and the
    /// census behind it.
    #[must_use]
    pub const fn stream_windows(&self) -> &super::stream_windows::Windows {
        &self.stream_windows
    }

    /// Route one text run to its stream, completing a line when it ends one.
    ///
    /// **A frame boundary is not a line boundary.** The parser emits one run per
    /// markup boundary, so a single displayed line arrives as several frames;
    /// `ends_line` is what says which frame finishes it. Appending each run as
    /// its own line would print a worn inventory as `  a` / `pebbled grey
    /// leather doublet` down the screen.
    ///
    /// The pending line is keyed by stream because two can be mid-line at once: a
    /// `pushStream` may interrupt an unterminated run, and the enclosing stream
    /// resumes after the pop.
    pub(super) fn route_text(&mut self, text: &TextFrame) {
        if let Some(line) = self.pending.push(text) {
            // An `inv` list the game never popped runs on into the round's
            // prose, which is the main window's (`worn.rs`).
            let past = self.past_list(&text.stream, &line);
            let stream: &str = if past { "" } else { &text.stream };
            // **The chunk sees the line too, and only the main stream's.**
            // A report's output is prose in the main window; a `thoughts` or
            // `bounty` stream carries someone else's words and must not become
            // part of the command's answer.
            if stream.is_empty() {
                // The runs themselves, not a rendering of them: the links are
                // what a combat consumer reads (`chunks.rs`).
                //
                // **The one deep copy on this path, and it is not waste.** The
                // chunk and the scrollback each OWN the line -- one is drained
                // at the prompt, the other outlives it -- and `stream()` hands
                // out `&[Runs]`, so sharing would change a type other crates
                // read. The path's other costs (the line text rebuilt per
                // classifier, a `remove(0)` shift) are not inherent and are
                // avoided.
                let chunk_line = super::lines::ChunkLine { runs: line.clone() };
                // Speech and whispers, which the markup already types -- the
                // preset names the channel and the link names the speaker.
                if let Some(message) = super::message::classify(&chunk_line) {
                    self.messages.push(message);
                }
                // **A line a person said is not the game's, so it is not in
                // the chunk.** Every reader that drives automation takes its
                // lines from the chunk -- the bounty, incidents, a
                // creature's ending, travel's and `;foreach`'s answers -- and
                // their patterns are unanchored prose that `Bob says,
                // "Your sword tears free from your hands..."` matches. One
                // rule here rather than a test in each of them
                // (`ChunkLine::is_spoken` says what counts as said).
                if !chunk_line.is_spoken() {
                    self.read_arrival(chunk_line);
                }
            }
            if text.stream == super::ship::WATCH_STREAM {
                let seen = super::lines::ChunkLine { runs: line.clone() };
                self.ship_line(&seen, true);
            }
            if text.stream == super::known_spells::STREAM {
                self.known_spells.read_line(&line);
            }
            // The game says the task here as it changes, unasked: the words
            // BOUNTY would print.
            if text.stream == super::bounty::STREAM {
                let plain = line.plain();
                self.bounty.stream_said(&plain);
                self.bounty.read_line(&plain);
            }
            if text.stream == super::login::SOCIETY {
                self.society_said.push(line.plain());
            }
            if !past {
                self.list_line(&text.stream, &line);
            }
            self.keep_line(stream, line);
        }
    }

    /// A main-window line the game said, as it arrives: the readers that
    /// must keep wire order, then the chunk.
    fn read_arrival(&mut self, chunk_line: super::lines::ChunkLine) {
        // **Hiding is read HERE, not when the chunk closes**, because
        // it records the room and the room can change first. A `<nav>`
        // arrives on its own frame while the chunk stays open until
        // the prompt, so a creature that hides and is then walked away
        // from would be recorded in the room we walked TO -- found by
        // a test that expected the departure room and got the arrival
        // one.
        //
        // Every other classifier is happy at close_chunk, because none
        // of them reads state that a later frame in the same chunk can
        // move.
        //
        // **And a reveal clears it, here too**, whatever else the reveal
        // does. Handled only at `close_chunk`, a room would stay "has
        // hiders" after the thing hiding in it had come out. It is cleared at
        // ARRIVAL, not at the prompt, for the reason hiding is: in wire
        // order, a reveal then a fresh hide must leave a hider, and
        // the prompt would see both at once and could not tell.
        // A room seen from a ship's deck, and the ship's moves: here so the
        // compass that follows a view is held before the prompt.
        self.ship_line(&chunk_line, false);
        let rendered = chunk_line.text();
        match super::overwatch::classify_text(&chunk_line, &rendered) {
            Some(super::overwatch::Sighting::Hid) => {
                let room = self.room.id.clone();
                self.overwatch.hid_in(room);
            }
            // A creature coming out of hiding goes back on the roster of
            // the room it came out in.
            Some(super::overwatch::Sighting::Revealed { id, noun, name, .. }) => {
                self.overwatch.clear();
                if let Ok(numeric) = id.parse::<i64>() {
                    // The game's time as the last prompt gave it: not the
                    // wall clock, so a session and its replay agree.
                    let at = self.game_time;
                    self.creatures.register(numeric, &name, Some(&noun), at);
                }
            }
            None => {}
        }
        // **Group lines are read here too, for the same reason:
        // order.** `<indicator id='IconJOINED' visible='n'/>` empties
        // the group the moment its frame arrives, and a join line read
        // later, at the prompt, would undo that
        // though the wire sent it FIRST. Found by the test for the
        // indicator, which failed exactly so.
        // With the character's own id, so a link that is you reads as
        // you (`Group::apply`).
        if let Some(event) = super::group::classify_text(&chunk_line, &rendered) {
            let me = self.character.exist_id();
            self.group.apply(&event, me.as_deref());
            self.note_leader();
        }
        // A kill with no corpse, a portal, a boss's phase: here for
        // order, so a later `room objs` still outranks it (`prose.rs`).
        self.creatures.read_prose(&chunk_line, &rendered);
        self.chunk.push_line(chunk_line);
    }

    /// Keep a completed line in its stream's scrollback.
    fn keep_line(&mut self, stream: &str, line: Runs) {
        self.tally.seen = self.tally.seen.saturating_add(1);
        if self.retained == 0 {
            return;
        }
        let buffer = self.streams.entry(stream.to_owned()).or_default();
        // **Bounded.** Unbounded, every completed line would be retained
        // forever, including ordinary main-window output -- `clearStream`
        // empties a NAMED stream on the game's say-so, and the prompt
        // closes the analysis chunk without touching this -- so a session
        // left running would accumulate text, styles and links without
        // limit.
        //
        // Oldest dropped first, which is the same rule and the same
        // reasoning as `chunks.rs`'s cap: the recent lines are the ones a
        // reader or a renderer wants, and a scrollback that forgets its
        // beginning is a scrollback rather than a leak.
        if buffer.push(line, self.retained) {
            self.tally.dropped = self.tally.dropped.saturating_add(1);
        }
    }

    /// `<clearStream id=>`: drop one stream's buffer.
    ///
    /// The **only** thing that empties a buffer. Named streams only: a clear
    /// says nothing about any stream but its own, which is the same per-category
    /// rule `ClearDialogData` follows for effects.
    ///
    /// Removes the entry rather than emptying it, so [`Self::streams`] lists what
    /// has content instead of every id ever cleared.
    pub(super) fn clear_stream(&mut self, id: &str) {
        self.streams.remove(id);
    }

    /// The game cleared stream `id`: what is kept of it begins again.
    pub(super) fn stream_cleared(&mut self, id: &str) {
        self.clear_stream(id);
        self.pending.clear_stream(id);
        if id == super::known_spells::STREAM {
            self.known_spells.begin();
        }
        if id == super::bounty::STREAM {
            self.bounty.stream_cleared();
        }
        if id == super::login::SOCIETY {
            self.society_said.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use hydra_protocol::Parser;

    use super::GameState;

    fn feed(state: &mut GameState, parser: &mut Parser, line: &str) {
        for frame in parser.parse_line(line) {
            state.apply(&frame);
        }
    }

    /// A creature out of hiding is stamped with the game's time, as the
    /// wire gave it, not with how long the machine took to read it: a
    /// session and its replay must agree.
    #[test]
    fn a_reveal_is_stamped_with_the_games_time_not_the_wall_clock() {
        let mut state = GameState::default();
        let mut parser = Parser::new();
        feed(
            &mut state,
            &mut parser,
            "<prompt time=\"1000\">&gt;</prompt>",
        );
        // Read half a minute after the prompt came, as a slow replay would.
        state.game_time_received =
            super::super::Received(Instant::now().checked_sub(Duration::from_secs(30)));
        feed(
            &mut state,
            &mut parser,
            "<pushBold/>a <a exist=\"123456\" noun=\"kobold\">grimy kobold</a><popBold/> comes out of hiding.",
        );
        let seen = state.creatures.get(123_456).and_then(|c| c.last_seen_at);
        assert_eq!(seen, Some(1000));
    }

    /// A status a creature comes into is timed from the game's time now: a
    /// creature calmed half a minute after the last prompt is still calm a
    /// few seconds on, not born expired.
    #[test]
    fn a_status_is_timed_from_now_not_the_last_prompt() {
        let mut state = GameState::default();
        let mut parser = Parser::new();
        feed(
            &mut state,
            &mut parser,
            "<prompt time=\"1000\">&gt;</prompt>",
        );
        feed(
            &mut state,
            &mut parser,
            "<component id='room objs'>  You also see<crtrStatus exist=\"123456\"/>             <b> <pushBold/>a <a exist=\"123456\" noun=\"kobold\">grimy kobold</a><popBold/></b>.             </component>",
        );
        state.game_time_received =
            super::super::Received(Instant::now().checked_sub(Duration::from_secs(30)));
        feed(
            &mut state,
            &mut parser,
            "<crtrStatus exist=\"123456\" calmed=\"1\"/>",
        );
        let calm = state.creatures.get(123_456).is_some_and(|c| {
            c.has_status(crate::state::combat::status::StatusName::Calm, Some(1035))
        });
        assert!(calm, "calmed at 1030, for fifteen seconds");
    }

    /// A creature in the room's things, and its status, are stamped with
    /// the game's time too.
    #[test]
    fn the_rooms_creatures_are_stamped_with_the_games_time() {
        let mut state = GameState::default();
        let mut parser = Parser::new();
        feed(
            &mut state,
            &mut parser,
            "<prompt time=\"1000\">&gt;</prompt>",
        );
        state.game_time_received =
            super::super::Received(Instant::now().checked_sub(Duration::from_secs(30)));
        feed(
            &mut state,
            &mut parser,
            "<component id='room objs'>  You also see<crtrStatus exist=\"123456\" inferior=\"1\"/>             <b> <pushBold/>a <a exist=\"123456\" noun=\"kobold\">grimy kobold</a><popBold/></b>.             </component>",
        );
        let seen = state.creatures.get(123_456).and_then(|c| c.last_seen_at);
        assert_eq!(seen, Some(1000));
    }
}
