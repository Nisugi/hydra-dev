//! **A `<settings>` blob over twice the line cap must not eat the login burst.**
//!
//! The login blob is legitimately bigger than `MAX_LINE_BYTES` -- over
//! **500 KB on one line** -- so `push_bytes` recognises it and scans it as a
//! region instead of truncating it. Fed through the line cap instead, a branch
//! that tested only what the **first** capped chunk started with:
//!
//! ```text
//! if raw.trim_start().starts_with("<settings") { ... }
//! ```
//!
//! would lose everything after the second cap of a blob longer than **two**
//! caps:
//!
//! 1. first cap -> `ClientSettings`, region open. Correct.
//! 2. second cap -> the chunk does not start with `<settings`, so it becomes a
//!    `MalformedTag` of 262,144 bytes and the rest of the line is dropped.
//! 3. the rest of the line, **including `</settings>`**, is discarded.
//! 4. the region is still open, so every following line is swallowed by a
//!    region that will never close -- until one happens to contain `<prompt`.
//!
//! The threshold is `2 * 262,144 + 2` = **524,290 bytes**, and a real blob
//! can come within a few percent of it. A test sized to the measured blob
//! would never reach a second cap, so these tests are sized at **3x the cap**:
//! a guard sized to the measurement rather than to the failure proves
//! nothing.
//!
//! # Two smaller traps
//!
//! * **The byte that trips the cap must be stored**, or one byte of the line
//!   is silently lost at every cap boundary.
//! * **A `</settings>` straddling a chunk boundary must still match**, which
//!   a search of each capped chunk in isolation would miss.
//!
//! Either would leave the region stuck open, which is the same swallow by
//! another route.

use hydra_protocol::{Frame, Parser};

/// `MAX_LINE_BYTES`, mirrored: the constant is private, and a test that read it
/// through a back door would stop testing the number the parser actually uses.
const CAP: usize = 256 * 1024;

/// A settings blob of at least `bytes`, followed by an ordinary login burst.
fn blob_then_burst(bytes: usize) -> Vec<u8> {
    let mut wire = String::from("<settings client='1' major='1'>");
    while wire.len() < bytes {
        wire.push_str("<h id='1' text='highlight string number one'/>");
    }
    wire.push_str("</settings>\n");
    // What the wire really sends next, and what must not be lost.
    wire.push_str("<nav rm='7503251'/>\n");
    wire.push_str("<streamWindow id='room' title='Room'/>\n");
    wire.push_str("You see a room.\n");
    wire.push_str("<prompt time='1'>&gt;</prompt>\n");
    wire.into_bytes()
}

fn frames(wire: &[u8]) -> Vec<Frame> {
    Parser::new().push_bytes(wire)
}

#[test]
fn a_blob_three_times_the_cap_does_not_swallow_the_login_burst() {
    // THE DEFECT. Sized at 3x rather than 2x: a fix that handled only the second
    // chunk would pass at 2x and fail here, and a guard that cannot fail on the
    // next chunk is the same pattern that let this ship.
    let found = frames(&blob_then_burst(CAP * 3));

    assert!(
        found
            .iter()
            .any(|f| matches!(f, Frame::RoomId { id } if id.as_deref() == Some("7503251"))),
        "the `<nav>` after the blob was swallowed: a login burst is lost after \
         any settings blob over twice the line cap"
    );
    assert!(
        found
            .iter()
            .any(|f| matches!(f, Frame::StreamWindow { id, .. } if id == "room")),
        "the room window declaration was swallowed"
    );
    assert!(
        found
            .iter()
            .any(|f| matches!(f, Frame::Text(t) if t.content.contains("You see a room"))),
        "the room text was swallowed"
    );
}

#[test]
fn a_blob_three_times_the_cap_is_still_reported_once_as_settings() {
    // The branch exists so a legitimate blob is a region rather than a cry-wolf
    // `MalformedTag`. Fixing the swallow must not lose that.
    let found = frames(&blob_then_burst(CAP * 3));

    assert_eq!(
        found
            .iter()
            .filter(|f| matches!(f, Frame::ClientSettings))
            .count(),
        1,
        "the blob should be announced exactly once"
    );
    assert!(
        !found
            .iter()
            .any(|f| matches!(f, Frame::MalformedTag { .. })),
        "a legitimate settings blob was reported as malformed -- the cry-wolf \
         failure the region branch exists to prevent"
    );
}

#[test]
fn the_blobs_contents_do_not_reach_the_user_as_prose() {
    // The other half of the region's job. 26 private element names inside the
    // blob must not become `UnknownTag`s, and its text must not render.
    let found = frames(&blob_then_burst(CAP * 3));

    assert!(
        !found
            .iter()
            .any(|f| matches!(f, Frame::Text(t) if t.content.contains("highlight string"))),
        "the blob's contents rendered as display text"
    );
    assert!(
        !found
            .iter()
            .any(|f| matches!(f, Frame::UnknownTag { name, .. } if name == "h")),
        "the blob's private elements leaked as UnknownTag"
    );
}

#[test]
fn a_blob_split_across_reads_is_handled_the_same_way() {
    // The real delivery. `push_bytes` is fed whatever one `read` returned, and a
    // 786 KB blob never arrives in one chunk -- so the chunk boundaries fall in
    // arbitrary places inside it, including inside `</settings>`.
    let wire = blob_then_burst(CAP * 3);
    let mut parser = Parser::new();
    let mut found = Vec::new();
    // A deliberately awkward chunk size: not a factor of the cap, so boundaries
    // land mid-tag and mid-close.
    for chunk in wire.chunks(9_973) {
        found.extend(parser.push_bytes(chunk));
    }

    assert!(
        found
            .iter()
            .any(|f| matches!(f, Frame::RoomId { id } if id.as_deref() == Some("7503251"))),
        "the burst was swallowed when the blob arrived in realistic chunks"
    );
}

#[test]
fn a_close_tag_straddling_a_chunk_boundary_still_closes_the_region() {
    // `</settings>` is 11 bytes. A chunk boundary inside it would leave the
    // region open forever, were each capped chunk searched in isolation.
    let mut wire = String::from("<settings client='1'>");
    while wire.len() < CAP * 2 + 5 {
        wire.push_str("<h id='1' text='padding padding padding'/>");
    }
    wire.push_str("</settings>\n<nav rm='999'/>\n");
    let bytes = wire.into_bytes();

    // Split so the boundary falls INSIDE the closing tag.
    let close_at = bytes.len() - "</settings>\n<nav rm='999'/>\n".len();
    let split = close_at + 5;
    let mut parser = Parser::new();
    let mut found = parser.push_bytes(&bytes[..split]);
    found.extend(parser.push_bytes(&bytes[split..]));

    assert!(
        found
            .iter()
            .any(|f| matches!(f, Frame::RoomId { id } if id.as_deref() == Some("999"))),
        "a `</settings>` split across two reads left the region open forever"
    );
}

#[test]
fn an_ordinary_runaway_line_is_still_truncated_and_reported() {
    // The falsifying pair. Without it, "never truncate anything" would satisfy
    // every test above while removing the bound the cap exists to enforce.
    let mut wire = "x".repeat(CAP * 2);
    wire.push_str("\n<nav rm='42'/>\n");
    let found = frames(wire.as_bytes());

    assert!(
        found
            .iter()
            .any(|f| matches!(f, Frame::MalformedTag { .. })),
        "a genuine runaway line was not reported"
    );
    assert!(
        found
            .iter()
            .any(|f| matches!(f, Frame::RoomId { id } if id.as_deref() == Some("42"))),
        "...and the parser must still resume on the next line"
    );
}

/// The byte that trips the cap is kept: a runaway line is reported as one
/// `MalformedTag` holding every byte up to and with that one. Seen on a
/// plain line, since a settings blob's bytes are consumed unseen.
#[test]
fn the_byte_that_trips_the_cap_is_not_lost() {
    let mut wire = "y".repeat(CAP);
    // The byte past the cap: the one that trips it.
    wire.push('Z');
    wire.push_str(
        "the rest of the runaway line
<nav rm='7'/>
",
    );
    let found = frames(wire.as_bytes());
    let raw = found
        .iter()
        .find_map(|f| match f {
            Frame::MalformedTag { raw } => Some(raw.as_str()),
            _ => None,
        })
        .unwrap_or_default();
    assert_eq!(
        raw.len(),
        CAP + 1,
        "every byte up to the cap, and the one past it"
    );
    assert!(raw.ends_with('Z'), "the byte that tripped the cap is kept");
    assert!(
        found
            .iter()
            .any(|f| matches!(f, Frame::RoomId { id } if id.as_deref() == Some("7"))),
        "the parser resumes on the next line"
    );
}

/// `<settingsInfo` begins as `<settings` does and is no blob: a runaway line
/// of it is cut and reported as any other, not handed on from the cut to be
/// read as a line of its own.
#[test]
fn a_runaway_settings_info_line_is_not_taken_for_the_blob() {
    let mut wire = String::from("<settingsInfo client='1'/>");
    wire.push_str(&"y".repeat(CAP));
    wire.push_str("TAIL\n<nav rm='7'/>\n");
    let found = frames(wire.as_bytes());

    assert_eq!(
        found
            .iter()
            .filter(|f| matches!(f, Frame::MalformedTag { raw } if raw.len() == CAP + 1))
            .count(),
        1,
        "the runaway line is reported once, whole to the cap"
    );
    assert!(
        !found
            .iter()
            .any(|f| matches!(f, Frame::Text(t) if t.content.contains("TAIL"))),
        "what followed the cut was read as a line of its own"
    );
    assert!(
        found
            .iter()
            .any(|f| matches!(f, Frame::RoomId { id } if id.as_deref() == Some("7"))),
        "the parser resumes on the next line"
    );
}

/// The game ends its lines `\r\n`. The blob's own line is not a blank line
/// for ending that way, as it is not for ending `\n`.
#[test]
fn a_blob_whose_line_ends_crlf_leaves_no_blank_line() {
    let wire = blob_then_burst(CAP * 3);
    let text = String::from_utf8_lossy(&wire).replace('\n', "\r\n");
    let found = frames(text.as_bytes());

    assert!(
        !found
            .iter()
            .any(|f| matches!(f, Frame::Text(t) if t.content.is_empty())),
        "the blob's line was read as a blank line: {:?}",
        found.iter().take(4).collect::<Vec<_>>()
    );
    assert!(
        found
            .iter()
            .any(|f| matches!(f, Frame::RoomId { id } if id.as_deref() == Some("7503251"))),
        "and the burst after it is read"
    );
}

/// A blob whose `</settings>` never arrives, then a prompt and the burst.
const UNCLOSED: &str = concat!(
    "<settings client='1'><h id='1' text='a highlight'/>\n",
    "<prompt time='1'>&gt;</prompt>\n",
    "<nav rm='42'/>\n",
    "You see a room.\n",
);

#[test]
fn a_prompt_ends_an_unclosed_blob_on_the_production_path() {
    // `parse_line` has always ended an unclosed blob at a `<prompt`. The
    // session feeds `push_bytes`, whose settings arm discarded every byte
    // before `parse_line` saw it -- so on the path production actually uses,
    // the barrier never fired and the blob swallowed the rest of the session.
    let found = frames(UNCLOSED.as_bytes());

    assert!(
        found.iter().any(|f| matches!(f, Frame::Prompt { .. })),
        "the prompt that ends the region was swallowed: {found:?}"
    );
    assert!(
        found
            .iter()
            .any(|f| matches!(f, Frame::RoomId { id } if id.as_deref() == Some("42"))),
        "the burst after an unclosed blob was swallowed: {found:?}"
    );
}

#[test]
fn both_entry_points_agree_about_an_unclosed_blob() {
    // The falsifying pair: the two entry points diverging is the defect.
    let mut by_line = Parser::new();
    let lines: Vec<Frame> = UNCLOSED
        .lines()
        .flat_map(|line| by_line.parse_line(line))
        .collect();

    assert_eq!(frames(UNCLOSED.as_bytes()), lines);
}
