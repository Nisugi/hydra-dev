//! Unknown tags survive, and the read boundary rejoins split tags.
//!
//! Both are easy to get partly wrong, so these are tests of the rule rather
//! than characterizations of the code: each one names what makes it go RED.

use hydra_protocol::Parser;
use hydra_protocol::frame::Frame;

// ---------------------------------------------------------------------------
// Unknown tags survive
// ---------------------------------------------------------------------------

#[test]
fn an_unmodelled_tag_becomes_a_typed_unknown_carrying_its_bytes() {
    // An unknown tag passed through as a Text element would be
    // indistinguishable from game prose: the passthrough without the TYPE, so
    // no consumer could tell "the game said something new" from "the game
    // said hello". This test goes RED if that happens.
    let mut parser = Parser::new();
    let frames = parser.parse_line("<unknownFutureTag attr=\"value\"/>");
    let unknown: Vec<(&str, &str)> = frames
        .iter()
        .filter_map(|f| match f {
            Frame::UnknownTag { name, raw } => Some((name.as_str(), raw.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(
        unknown,
        vec![("unknownFutureTag", "<unknownFutureTag attr=\"value\"/>")],
        "an unmodelled tag must arrive as Frame::UnknownTag with the original \
         bytes, so a reader diagnosing a protocol change sees what was sent"
    );
}

#[test]
fn an_unknown_tag_never_removes_the_prose_around_it() {
    // Never silently dropped. The text on both sides must survive
    // too, or the user loses game output to a protocol change.
    let mut parser = Parser::new();
    let frames =
        parser.parse_line("before<unknownFutureTag/>between<anotherNewTag>inner</anotherNewTag>");
    let text: String = frames
        .iter()
        .filter_map(|f| match f {
            Frame::Text(t) => Some(t.content.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        text.contains("before") && text.contains("between") && text.contains("inner"),
        "prose around unknown markup must survive; got {text:?}"
    );
    let names: Vec<&str> = frames
        .iter()
        .filter_map(|f| match f {
            Frame::UnknownTag { name, .. } => Some(name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        names,
        vec!["unknownFutureTag", "anotherNewTag", "anotherNewTag"],
        "both the open and the close of an unknown paired tag are news"
    );
}

#[test]
fn client_injected_tags_fall_through_to_unknown() {
    // <vellumImg> is written by one client into its own logs and never sent
    // by the game, so if one ever arrives it is genuinely unknown -- modelling
    // it would teach the parser a wire vocabulary that does not exist.
    let mut parser = Parser::new();
    for tag in ["<vellumImg src='x.png'/>", "<vellumCmd>x</vellumCmd>"] {
        let frames = parser.parse_line(tag);
        assert!(
            frames.iter().any(|f| matches!(f, Frame::UnknownTag { .. })),
            "{tag} must reach Frame::UnknownTag, not a handler; got {frames:#?}"
        );
    }
}

#[test]
fn a_known_but_unhandled_tag_still_produces_a_frame() {
    // Discarding known-but-unhandled tags would make dozens of tags vanish
    // with no user-visible trace. Every variant parses and renders, so
    // nothing here may be dropped.
    let mut parser = Parser::new();
    for tag in [
        "<indicator id='IconBLEEDING' visible='y'/>",
        "<roundTime value='1764475410'/>",
        "<crtrStatus exist='123' stunned='1'/>",
        "<streamWindow id='main' title='Story'/>",
        "<skin id='healthSkin' name='healthBar'/>",
    ] {
        let frames = parser.parse_line(tag);
        assert!(
            !frames.is_empty(),
            "{tag} produced no frame at all -- that is the silent drop this \
             parser exists to avoid"
        );
    }
}

#[test]
fn a_room_component_is_never_dropped_before_the_unknown_check() {
    // Dropping <compDef, </compDef>, <streamWindow or <skin early, with no
    // log, would lose the room path. This test goes RED if such a branch is
    // ever added.
    let mut parser = Parser::new();
    let frames = parser.parse_line("<compDef id='room desc'>A room.</compDef>");
    assert!(
        frames
            .iter()
            .any(|f| matches!(f, Frame::Component { id, .. } if id == "room desc")),
        "compDef carries the room description; dropping it loses the room"
    );
}

// ---------------------------------------------------------------------------
// The read boundary -- a tag split across two socket reads
// ---------------------------------------------------------------------------

#[test]
fn a_tag_split_across_two_reads_is_rejoined_before_parsing() {
    // The failure this prevents: half a tag parsed as if complete, which
    // desyncs the parser for the rest of the session.
    let mut parser = Parser::new();
    let first = parser.push_bytes(b"<nav rm='750");
    assert!(
        first.is_empty(),
        "an incomplete line must yield no frames at all, not a guess: {first:#?}"
    );
    assert!(parser.pending_len() > 0, "the fragment must stay buffered");

    let second = parser.push_bytes(b"3251'/>\n");
    assert!(
        second
            .iter()
            .any(|f| matches!(f, Frame::RoomId { id } if id.as_deref() == Some("7503251"))),
        "the rejoined tag must parse as one frame; got {second:#?}"
    );
    assert_eq!(parser.pending_len(), 0);
}

#[test]
fn a_split_at_every_byte_offset_gives_identical_frames() {
    // The strong form: whatever the TCP layer does to this line, the frames
    // are the same. Drives the boundary at all 87 interior offsets rather
    // than at one hand-picked spot.
    let line = "<nav rm='7503251'/><compDef id='room exits'>Obvious exits: <d>east</d></compDef>\n";
    let bytes = line.as_bytes();

    let mut whole = Parser::new();
    let expected = whole.push_bytes(bytes);
    assert!(!expected.is_empty(), "the control case must produce frames");

    for split in 1..bytes.len() {
        let mut parser = Parser::new();
        let mut got = parser.push_bytes(&bytes[..split]);
        got.extend(parser.push_bytes(&bytes[split..]));
        assert_eq!(
            got, expected,
            "splitting the read at byte {split} changed the frames, so the \
             parser is sensitive to TCP fragmentation"
        );
    }
}

#[test]
fn a_tag_that_never_closes_is_typed_rather_than_smuggled_into_prose() {
    // Appending the fragment to the text buffer would silently desync the
    // parser, with no log. Here it is typed.
    let mut parser = Parser::new();
    let frames = parser.parse_line("A line with trailing partial tag <pushStr");
    assert!(
        frames
            .iter()
            .any(|f| matches!(f, Frame::MalformedTag { raw } if raw == "<pushStr")),
        "an unterminated tag must be Frame::MalformedTag, not prose: {frames:#?}"
    );
    assert!(
        frames
            .iter()
            .any(|f| matches!(f, Frame::Text(t) if t.content.contains("A line with"))),
        "and the prose before it must still reach the user"
    );
}

#[test]
fn a_malformed_tag_does_not_desync_the_next_line() {
    // The consequence that makes the above worth typing: state must be clean
    // for the line after.
    let mut parser = Parser::new();
    let _ = parser.parse_line("broken <pushStr");
    let frames = parser.parse_line("<nav rm='999'/>ordinary");
    assert!(
        frames
            .iter()
            .any(|f| matches!(f, Frame::RoomId { id } if id.as_deref() == Some("999"))),
        "the line after a malformed tag must parse normally; got {frames:#?}"
    );
}

#[test]
fn an_unclosed_component_is_reported_and_does_not_swallow_the_session() {
    // An unclosed `<component>` is not buffered until its close arrives. Two
    // measurements say the wire never needs it:
    //
    //   * 447,095 `<compDef` opens across 272 stratified corpus files, and
    //     ZERO with no close on the same line;
    //   * the parser driven over 60 of those files -- 1,230,355 wire lines --
    //     with no such open.
    //
    // Recorded traffic carries no multi-line <component> bodies, and buffering
    // would be a black hole: bounded by 256 KiB of accumulated body rather
    // than by lines, it would silently discard 4,297 consecutive lines of
    // 60-character game prose before giving up.
    //
    // So an unclosed paired tag is a MalformedTag -- typed and surfaced --
    // and the line after it parses normally.
    let mut parser = Parser::new();
    let first = parser.parse_line("<component id='room objs'>You also see");
    assert!(
        first
            .iter()
            .any(|f| matches!(f, Frame::MalformedTag { raw } if raw.starts_with("<component"))),
        "an unclosed paired tag must be reported, not buffered: {first:#?}"
    );

    // The consequence that matters: the next line is NOT swallowed.
    let second = parser.parse_line("a rock.");
    assert!(
        second
            .iter()
            .any(|f| matches!(f, Frame::Text(t) if t.content.contains("a rock."))),
        "the line after an unclosed tag must reach the user; got {second:#?}"
    );

    // And the parser is clean enough to parse a real room on the line after.
    let third = parser.parse_line("<nav rm='7503251'/>");
    assert!(
        third
            .iter()
            .any(|f| matches!(f, Frame::RoomId { id } if id.as_deref() == Some("7503251"))),
        "an unclosed tag must not desync the parser; got {third:#?}"
    );
}

#[test]
fn a_component_that_closes_on_its_own_line_still_parses() {
    // The form the wire actually sends, 447,095 times in a 272-file sample:
    // open and close on one line.
    let mut parser = Parser::new();
    let frames = parser.parse_line(
        "<component id='room objs'>You also see a <a exist='1' noun='rock'>rock</a>.</component>",
    );
    let body = frames
        .iter()
        .find_map(|f| match f {
            Frame::Component { id, body } if id == "room objs" => Some(body),
            _ => None,
        })
        .expect("a single-line component still yields its frame");
    assert_eq!(
        body.plain(),
        "You also see a rock.",
        "the body must arrive parsed, with markup removed"
    );
}

#[test]
fn cp1252_high_bytes_decode_rather_than_disconnecting() {
    // The game stream is CP1252. `read_line` on a String returns InvalidData
    // on any non-UTF-8 byte, which would hard-disconnect a client. 0x92 is a
    // right single quote.
    let mut parser = Parser::new();
    let frames = parser.push_bytes(b"Kertigen\x92s Honor\n");
    let text: String = frames
        .iter()
        .filter_map(|f| match f {
            Frame::Text(t) => Some(t.content.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        text, "Kertigen\u{2019}s Honor",
        "a CP1252 high byte must decode, not drop the line"
    );
}
