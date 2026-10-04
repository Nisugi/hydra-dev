//! What a `<prompt>` must be, for the consumer that treats it as a boundary.
//!
//! `dispatch.rs`'s `prompt()` is the round boundary: every prompt force-closes
//! whatever streams were left open, which is what makes the measured
//! `pushStream`:`popStream` imbalance of 1.301 harmless and bounds state
//! corruption to one round.
//!
//! Two properties make that work, and both are pinned here.

use hydra_protocol::Parser;
use hydra_protocol::frame::Frame;

/// The forced pops arrive BEFORE the prompt that forces them.
///
/// A consumer snapshotting on `Frame::Prompt` -- the documented round boundary
/// -- otherwise snapshots with streams still open and sees them close *after*
/// the boundary they define.
#[test]
fn forced_stream_pops_precede_the_prompt_that_forces_them() {
    let mut parser = Parser::new();
    parser.parse_line("<pushStream id='room'/>You have entered a room.");
    let frames = parser.parse_line("<prompt time='1789775821'>&gt;</prompt>");

    let prompt_at = frames
        .iter()
        .position(|f| matches!(f, Frame::Prompt { .. }));
    let pop_at = frames
        .iter()
        .position(|f| matches!(f, Frame::StreamPopForced { .. }));

    let Some(prompt_at) = prompt_at else {
        panic!("the prompt must be emitted: {frames:?}")
    };
    let Some(pop_at) = pop_at else {
        panic!("the open `room` stream must be force-closed: {frames:?}")
    };
    assert!(
        pop_at < prompt_at,
        "the forced pop must come BEFORE the prompt. A consumer that \
         snapshots on `Prompt` -- the round boundary -- would otherwise \
         snapshot with `room` still open and see it close after the boundary \
         that closed it. Frames were: {frames:?}"
    );
}

/// The prompt's text is stripped of control characters, like every other text
/// this parser produces.
///
/// # Why this is a security property and not a tidiness one
///
/// The game socket is **plain TCP**, and a prompt can be printed straight to
/// a terminal. Entities are decoded inside `prompt()`,
/// so `&#27;` becomes a real ESC *here* -- it does not exist as a control
/// character anywhere upstream for something else to have caught.
///
/// `&#27;]52;c;<base64>&#7;` is OSC-52: a clipboard write into whoever is
/// running the client. The other text paths (`emit.rs`, `inner.rs`) all pair
/// `decode_entities` with `strip_control_chars`, and so must this one.
#[test]
fn the_prompt_text_cannot_carry_a_terminal_escape() {
    let mut parser = Parser::new();
    // OSC-52 as the wire would have to encode it to survive XML.
    let frames = parser.parse_line("<prompt time='1'>&#27;]52;c;QUFB&#7;&gt;</prompt>");

    let text = frames
        .iter()
        .find_map(|f| match f {
            Frame::Prompt { text, .. } => Some(text.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("the prompt must be emitted: {frames:?}"));

    assert!(
        !text.contains('\u{1b}'),
        "ESC survived into the prompt text, which `run.rs` prints to the \
         terminal unescaped. `&#27;]52;c;...&#7;` is an OSC-52 clipboard \
         write, and the socket carrying it is plain TCP. Got: {text:?}"
    );
    assert!(
        !text.contains('\u{7}'),
        "BEL survived into the prompt text: {text:?}"
    );
    assert!(
        text.contains('>'),
        "the ordinary prompt character must still be there -- stripping \
         control characters must not eat the content: {text:?}"
    );
}

/// Stripping does not disturb the ordinary case.
///
/// The guard above could be satisfied by a prompt that lost its text
/// entirely, so the common shape is pinned beside it.
#[test]
fn an_ordinary_prompt_is_unchanged() {
    let mut parser = Parser::new();
    let frames = parser.parse_line("<prompt time='1789775821'>&gt;</prompt>");
    assert!(
        frames.iter().any(|f| matches!(
            f,
            Frame::Prompt { time, text } if time == "1789775821" && text == ">"
        )),
        "the live shape from a real capture must round-trip: {frames:?}"
    );
}
