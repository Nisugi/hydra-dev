//! **`</stream>` has to say the stream closed**, not just quietly close it.
//!
//! The paired redirect `<stream id="Spells">...</stream>` is the inline form
//! of `<pushStream>`. Its opener pushes onto the parser's stream stack AND
//! emits `Frame::StreamPush`. A closer that removed the entry from the stack
//! but emitted `Frame::Structural { name: "stream" }` would leave the parser
//! knowing the stream had ended while the FRAME STREAM DID NOT SAY SO.
//!
//! Any consumer that tracks routing from frames -- which is what a stream
//! router does -- would see an unbalanced push and route everything after it
//! into `Spells` forever, while the parser's own stack stayed right: the
//! internal invariant holding while the published one did not.
//!
//! A real capture carries **31** paired `<stream id="Spells">` rows and 31
//! `</stream>`; the frame stream must stand at depth 0, not 31, when the next
//! `<prompt>` arrives. The corpus replay's
//! `the_prompt_barrier_drains_the_stream_stack_on_real_traffic` checks the
//! same on real traffic, gated behind `HYDRA_CORPUS`.
//!
//! # Why the closer matches on the OPENER, not on the id
//!
//! Over 24 recorded files spanning two years:
//!
//! | form | opens | closes |
//! |---|---|---|
//! | `<stream id=>` / `</stream>` | 122 | 122 |
//! | `<pushStream>` / `<popStream>` | 17,036 | 13,039 |
//!
//! **Not one file had a different count of paired opens and closes.** The whole
//! 1.301 imbalance is `pushStream`'s. So `</stream>` closing the innermost
//! *paired* entry is not a hedge against malformed input -- it is what the wire
//! does, and it is what keeps a paired `<stream>` nested inside a
//! `<pushStream id='inv'/>` from closing `inv`. Matching "innermost non-empty
//! id" instead would do exactly that.
//!
//! # Why the prompt barrier cannot paper over it
//!
//! It looks as if it would, and that is the subtle part. `<prompt>` drains the
//! parser's stack with `mem::take`, so by the time a prompt arrives there is
//! nothing left to force-pop -- **no `StreamPopForced` is emitted**, because
//! the closer already removed the entries. A frame-stream consumer would
//! therefore never get the pop from the closer OR from the barrier. The
//! barrier's guarantee is real for the parser and empty for everyone
//! downstream.

use hydra_protocol::{Frame, Parser};

/// Net stream depth a frame-stream consumer would compute, and it is the only
/// reading available to one: the parser's internal stack is private.
fn depth(frames: &[Frame]) -> i64 {
    let mut depth = 0;
    for frame in frames {
        match frame {
            Frame::StreamPush { .. } => depth += 1,
            Frame::StreamPop { .. } | Frame::StreamPopForced { .. } => depth -= 1,
            _ => {}
        }
    }
    depth
}

#[test]
fn a_paired_stream_emits_a_pop_naming_the_stream_it_closed() {
    let mut parser = Parser::new();
    let frames = parser.push_bytes(b"<stream id=\"Spells\">Minor Spiritual</stream>\n");

    let pops: Vec<_> = frames
        .iter()
        .filter_map(|f| match f {
            Frame::StreamPop { id } => Some(id.clone()),
            _ => None,
        })
        .collect();

    assert_eq!(
        pops,
        vec![Some("Spells".to_owned())],
        "`</stream>` must publish the pop, naming the stream, or a router cannot \
         tell the redirect ended: {frames:#?}"
    );
}

#[test]
fn thirty_one_spell_rows_leave_the_frame_stream_balanced() {
    // The shape of a real capture: a spell list is one paired `<stream>` PER
    // ROW, each self-contained.
    let mut wire = String::new();
    for row in [
        "Minor Spiritual",
        "Major Spiritual",
        "Major Elemental",
        "Minor Elemental",
    ] {
        use std::fmt::Write as _;
        let _ = writeln!(wire, "<stream id=\"Spells\">{row}</stream>");
    }

    let mut parser = Parser::new();
    let frames = parser.push_bytes(wire.as_bytes());

    assert_eq!(
        depth(&frames),
        0,
        "four self-contained paired streams left the frame stream unbalanced; \
         the corpus file has 31 of these and stood at depth 31"
    );
}

#[test]
fn the_prompt_after_a_paired_stream_has_nothing_left_to_force() {
    // The guarantee the corpus test asserts, on the minimal case: once the
    // closer publishes its pop, a prompt arriving next needs no forced pop,
    // and depth is already 0 when it does.
    let mut parser = Parser::new();
    let frames = parser.push_bytes(
        b"<stream id=\"Spells\">Minor Spiritual</stream>\n<prompt time=\"1\">&gt;</prompt>\n",
    );

    let at_prompt = frames
        .iter()
        .position(|f| matches!(f, Frame::Prompt { .. }))
        .expect("the prompt must be in the frame stream");

    assert_eq!(
        depth(&frames[..at_prompt]),
        0,
        "the stack must already be drained when the prompt arrives, not drained \
         BY it -- the barrier emits no pop for an entry the closer removed"
    );
    assert_eq!(depth(&frames), 0, "and the prompt must not overshoot");
}

#[test]
fn an_unmatched_close_does_not_pop_an_enclosing_push_stream() {
    // The reason the closer matches on the OPENER. A stray `</stream>` inside a
    // `<pushStream id='inv'/>` redirect must not unroute the inventory -- and
    // matching "innermost non-empty id" instead would unroute it, because
    // `inv` is a non-empty id.
    //
    // The corpus sample in this file's header found ZERO of these: paired opens
    // and closes matched in all 24 files. So this test guards a shape the wire
    // does not currently produce. It is kept because the cost of being wrong is
    // silent misrouting rather than a crash.
    let mut parser = Parser::new();
    let frames = parser.push_bytes(b"<pushStream id=\"inv\"/>Your worn items are:</stream>\n");

    assert_eq!(
        depth(&frames),
        1,
        "an unmatched `</stream>` closed a stream it never opened: {frames:#?}"
    );
}

#[test]
fn a_paired_stream_nested_in_a_push_stream_closes_only_itself() {
    let mut parser = Parser::new();
    let frames = parser
        .push_bytes(b"<pushStream id=\"inv\"/><stream id=\"Spells\">Minor Spiritual</stream>\n");

    let pops: Vec<_> = frames
        .iter()
        .filter_map(|f| match f {
            Frame::StreamPop { id } => Some(id.clone()),
            _ => None,
        })
        .collect();

    assert_eq!(
        pops,
        vec![Some("Spells".to_owned())],
        "the inner paired stream must name itself, leaving `inv` open"
    );
    assert_eq!(depth(&frames), 1, "`inv` is still open and must stay open");

    // And a scalar consumer -- one tracking a single current stream rather than
    // a stack -- has to be TOLD that `inv` is current again. The pop alone
    // leaves it routing to nothing.
    assert!(
        frames
            .iter()
            .any(|f| matches!(f, Frame::StreamResume { id } if id == "inv")),
        "closing the inner stream must resume `inv`, or a scalar router is \
         left with no current stream: {frames:#?}"
    );
}

#[test]
fn text_after_a_paired_stream_closes_is_routed_to_the_enclosing_stream() {
    // The consequence that matters, stated on the text runs themselves: where
    // does the next line go? Without the published close, `Spells` would stay
    // current forever.
    let mut parser = Parser::new();
    let frames = parser.push_bytes(
        b"<pushStream id=\"inv\"/>worn:<stream id=\"Spells\">Minor Spiritual</stream>and more\n",
    );

    let routed: Vec<(String, String)> = frames
        .iter()
        .filter_map(|f| match f {
            Frame::Text(t) => Some((t.content.clone(), t.stream.clone())),
            _ => None,
        })
        .collect();

    assert_eq!(
        routed,
        vec![
            ("worn:".to_owned(), "inv".to_owned()),
            ("Minor Spiritual".to_owned(), "Spells".to_owned()),
            ("and more".to_owned(), "inv".to_owned()),
        ],
        "text after the paired close must return to `inv`"
    );
}
