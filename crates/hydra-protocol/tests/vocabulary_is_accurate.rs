//! The frame vocabulary describes itself accurately.
//!
//! A `Frame` doc that says something about the frame that is not so, with
//! nothing checking, is how attributes get dropped and counts drift. This file
//! holds the claims the vocabulary makes about itself; `fixed_defects.rs`
//! holds parsing BEHAVIOUR.

use hydra_protocol::Parser;
use hydra_protocol::frame::Frame;

/// `<app>` carries the INSTANCE, not just the character name.
///
/// `game` is the thing a multi-session client cannot work without: Prime,
/// Platinum, Shattered and Test are separate worlds, and the same character
/// name in two of them is two different characters. A session identified by
/// name alone would collide the moment someone plays the same name in two
/// instances -- which is exactly what the headline feature invites.
#[test]
fn app_info_keeps_the_instance_and_the_title() {
    // The title the game suggests, with the game's own name in it.
    let title = format!("{}{} IV: Alderin [Prime]", "Gem", "Stone");
    let mut parser = Parser::new();
    let frames = parser.parse_line(&format!(
        "<app char=\"Alderin\" game=\"Prime\" title=\"{title}\"/>"
    ));

    let found = frames.iter().find_map(|f| match f {
        Frame::AppInfo {
            character,
            game,
            title,
        } => Some((character.clone(), game.clone(), title.clone())),
        _ => None,
    });

    let Some((character, game, got_title)) = found else {
        panic!("the app tag must produce an AppInfo frame: {frames:?}")
    };
    assert_eq!(character, "Alderin");
    assert_eq!(
        game, "Prime",
        "the instance must survive: without it two characters of the same \
         name in different worlds are indistinguishable"
    );
    assert_eq!(
        got_title, title,
        "the title is what the game says to put in a window title bar, kept \
         verbatim rather than reassembled from the other two"
    );
}

/// `Frame` has the number of variants pinned here.
///
/// # Why a test and not a comment
///
/// A count restated in a comment drifts from the code it counts; a count
/// that is run cannot. Adding or removing a variant is a deliberate act, and
/// this is where it is recorded.
///
/// The parse counts distinct four-space-indented capitalised heads inside the
/// enum body. Distinct is load-bearing, because `ActiveEffect` is both a
/// variant name and the struct it wraps.
#[test]
fn the_frame_enum_has_the_pinned_variant_count() {
    let source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/frame/vocabulary.rs"),
    )
    .unwrap_or_else(|e| panic!("frame/vocabulary.rs must be readable: {e}"));

    let mut names = std::collections::BTreeSet::new();
    let mut in_enum = false;
    for line in source.lines() {
        if line.starts_with("pub enum Frame {") {
            in_enum = true;
            continue;
        }
        if in_enum {
            if line.starts_with('}') {
                break;
            }
            if let Some(rest) = line.strip_prefix("    ")
                && rest.starts_with(|c: char| c.is_ascii_uppercase())
            {
                let name: String = rest
                    .chars()
                    .take_while(char::is_ascii_alphanumeric)
                    .collect();
                if !name.is_empty() {
                    names.insert(name);
                }
            }
        }
    }

    assert!(
        in_enum,
        "the enum body was never found in frame/vocabulary.rs"
    );

    // 59 since `InlineImage`, a picture a Lich script places in the text.
    let claimed = 59;
    assert_eq!(
        names.len(),
        claimed,
        "`claimed` in this test says {claimed} variants; the enum has {}. \
         If a variant was deliberately added or removed, change the number \
         in the same commit. Found: {names:?}",
        names.len()
    );
}

/// Link state does not survive a line boundary.
///
/// `links` is popped by `</a>`/`</d>`; cleared only by a prompt, an unclosed
/// `<a href='x'>` would keep accumulating across lines. Every later `Text`
/// frame would carry the whole prefix and clone it -- O(N²) bytes through the
/// broadcast ring for N prompt-less lines:
///
/// ```text
/// link.text = "unclosed linksecond line here"
/// link.text = "unclosed linksecond line herethird line here"
/// ```
///
/// The input is this crate's own hostile fragment, so it is not hypothetical.
#[test]
fn an_unclosed_link_does_not_accumulate_across_lines() {
    let mut parser = Parser::new();
    let _ = parser.parse_line("<a href='x'>unclosed link");

    for line in ["second line here", "third line here"] {
        let frames = parser.parse_line(line);
        for frame in &frames {
            let Frame::Text(text) = frame else { continue };
            let Some(link) = &text.link else { continue };
            assert!(
                !link.text.contains("unclosed link"),
                "an unclosed link from a PREVIOUS line is still open and \
                 still accumulating: {:?}. Each further line makes every \
                 frame carry -- and clone -- the whole prefix.",
                link.text
            );
        }
    }
}

/// A link that opens and closes on one line still works.
///
/// Link state is cleared at the line boundary, so this is the property that
/// must not break: within a line, nothing changes.
#[test]
fn a_link_closed_on_its_own_line_still_carries_its_text() {
    let mut parser = Parser::new();
    let frames = parser.parse_line("<d cmd='go north'>go north</d> from here");

    let found = frames.iter().find_map(|f| match f {
        Frame::Text(t) => t.link.as_ref().map(|l| l.text.clone()),
        _ => None,
    });
    assert_eq!(
        found.as_deref(),
        Some("go north"),
        "a link opened and closed on one line must still carry its text: \
         {frames:?}"
    );
}

/// A bare `<nav/>` reports an arrival with **no** room id, not an empty one.
///
/// `DragonRealms` emits a plain `<nav/>`, with no `rm` attribute, on arrival
/// in a room that has no UID.
///
/// `unwrap_or_default()` would turn that into `id: ""`, handing a consumer an
/// empty string it cannot distinguish from a real UID -- a room claiming to
/// have been identified when it had not.
#[test]
fn a_bare_nav_has_no_room_id_rather_than_an_empty_one() {
    let mut parser = Parser::new();

    let bare = parser.parse_line("<nav/>");
    let found = bare.iter().find_map(|f| match f {
        Frame::RoomId { id } => Some(id.clone()),
        _ => None,
    });
    assert_eq!(
        found,
        Some(None),
        "a bare <nav/> must still report the ARRIVAL -- it is how a client \
         learns the character moved -- while saying the id is unknown: \
         {bare:?}"
    );

    // The ordinary form is unaffected.
    let with_id = parser.parse_line("<nav rm='7503251'/>");
    assert!(
        with_id
            .iter()
            .any(|f| matches!(f, Frame::RoomId { id } if id.as_deref() == Some("7503251"))),
        "a nav carrying rm= must still produce that id: {with_id:?}"
    );
}

/// An unmodelled tag inside a component body reaches the user.
///
/// # Unknown tags survive on the room path too
///
/// `parse_runs_reporting` walks a component body through `markup_state`,
/// whose `_ => {}` arm swallows anything that is not one of the nine markup
/// names -- and inside a body there is no frame vector for an `UnknownTag` to
/// go into. Nor are the body's raw bytes recoverable from the `Component`
/// frame: `Component { id, body: Runs }` carries parsed runs and no raw
/// bytes. So the body's unknown tags are collected and emitted after it.
///
/// The path matters: `<component id='room objs'>` is where the wire puts
/// creatures and loot, links and all. A tag Simutronics adds there must not
/// be invisible: unknown tags survive to display.
#[test]
fn an_unknown_tag_inside_a_component_body_still_surfaces() {
    // Shaped on a real room-objs line from a combat log, with an unmodelled
    // tag among the links.
    let line = "<component id='room objs'>  You also see \
                <a exist=\"103739\" noun=\"barrel\">old barrel</a> and a \
                <newThing id='1'/>rock.</component>";
    let mut parser = Parser::new();
    let frames = parser.parse_line(line);

    assert!(
        frames.iter().any(|f| matches!(
            f,
            Frame::UnknownTag { name, raw } if name == "newThing" && raw.contains("id='1'")
        )),
        "the unmodelled tag must reach the user as a frame, with its raw form: \
         {frames:?}"
    );

    // The component itself is unaffected: the body still parses, and the link
    // inside it still carries its identity.
    let body = frames.iter().find_map(|f| match f {
        Frame::Component { id, body } if id == "room objs" => Some(body),
        _ => None,
    });
    let Some(body) = body else {
        panic!("the component must still be emitted: {frames:?}")
    };
    assert!(
        body.runs.iter().any(|r| r.text == "old barrel"),
        "the body's runs must be unchanged: {body:?}"
    );
    assert!(
        body.runs.iter().any(|r| r.link.is_some()),
        "and the links inside it must survive -- this is how the room's \
         contents are identified: {body:?}"
    );

    // **Order is part of the contract.** The component comes first, then what
    // its body could not be understood to mean.
    let component_at = frames
        .iter()
        .position(|f| matches!(f, Frame::Component { .. }));
    let unknown_at = frames
        .iter()
        .position(|f| matches!(f, Frame::UnknownTag { .. }));
    assert!(
        matches!((component_at, unknown_at), (Some(c), Some(u)) if c < u),
        "the component must precede the tags found inside it: {frames:?}"
    );
}

/// A KNOWN tag inside a component body is structural, not unknown.
///
/// The same path, with the other verdict: a name the tag table holds is not
/// news, and reporting it as unknown would make the corpus replay's
/// "0 unknown tags" meaningless.
#[test]
fn a_known_tag_inside_a_component_body_is_structural() {
    let line = "<component id='room objs'>a <nav rm='7503251'/>rock.</component>";
    let mut parser = Parser::new();
    let frames = parser.parse_line(line);

    assert!(
        frames
            .iter()
            .any(|f| matches!(f, Frame::Structural { name, .. } if name == "nav")),
        "a known tag is structural: {frames:?}"
    );
    assert!(
        !frames.iter().any(|f| matches!(f, Frame::UnknownTag { .. })),
        "and must NOT be reported as unknown, or `0 unknown tags` over the \
         corpus stops meaning anything: {frames:?}"
    );
}

/// A paired `<dialogData>` says which dialog opened, and its widgets say which
/// dialog they are in.
///
/// # Two halves, both about attribution
///
/// Were only the `clear='t'` branch to emit, `<dialogData id='expr'>` with no
/// `clear=` would produce **no frame at all**: the dialog opens, widgets
/// follow, and nothing tells a consumer which dialog they belong to.
///
/// `DialogWidgets.id` is the **widget's** `id=` (`exprLNK`), not the
/// dialog's (`expr`); the dialog is `DialogWidgets.dialog`, as `Label`,
/// `ProgressBar` and `InjuryImage` carry one.
#[test]
fn dialog_widgets_know_which_dialog_they_are_in() {
    // The real shape, from `tests/fixtures/vitals_secondary.xml`.
    let line = "<dialogData id='expr'><link id='exprLNK' cmd='x'/></dialogData>";
    let mut parser = Parser::new();
    let frames = parser.parse_line(line);

    assert!(
        frames
            .iter()
            .any(|f| matches!(f, Frame::DialogOpen { id, .. } if id == "expr")),
        "a paired dialogData must announce the dialog even with no clear=, or \
         its widgets arrive unattributable: {frames:?}"
    );

    let widgets = frames.iter().find_map(|f| match f {
        Frame::DialogWidgets(w) => Some(w),
        _ => None,
    });
    let Some(widgets) = widgets else {
        panic!("the widget must still be emitted: {frames:?}")
    };
    assert_eq!(
        widgets.id, "exprLNK",
        "`id` is the WIDGET's own id, which is what the wire sent"
    );
    assert_eq!(
        widgets.dialog.as_deref(),
        Some("expr"),
        "and `dialog` is the dialog it arrived inside"
    );
}

/// `dynaStream` feeds a streamBox; it does not declare a window.
///
/// The protocol's own description:
///
/// ```text
/// dynaStream      | Text-content feed for a streamBox control inside a dialog
/// clearDynaStream | Clear a streamBox's content
/// ```
///
/// Falling through to the window-declaration arm would give three wrong
/// answers: a `StreamWindow` nobody declared, a body routed to the MAIN
/// window instead of the streamBox, and a clear reported as a second
/// declaration. `<stream>` is handled the same way, for the same reason.
#[test]
fn a_dyna_stream_routes_its_body_and_its_clear_clears() {
    // The protocol's documented example, verbatim.
    let line = "<dynaStream id='bugStream'>Please describe the problem in \
                detail...</dynaStream><clearDynaStream id='bugStream'/>";
    let mut parser = Parser::new();
    let frames = parser.parse_line(line);

    assert!(
        !frames
            .iter()
            .any(|f| matches!(f, Frame::StreamWindow { .. })),
        "no window was declared, so no StreamWindow may be emitted: {frames:?}"
    );

    let routed = frames.iter().find_map(|f| match f {
        Frame::Text(t) if t.content.contains("Please describe") => Some(t.stream.clone()),
        _ => None,
    });
    assert_eq!(
        routed.as_deref(),
        Some("bugStream"),
        "the body belongs to the streamBox it was fed to, not to main -- a \
         consumer filtering on the id would otherwise see none of it: \
         {frames:?}"
    );

    assert!(
        frames
            .iter()
            .any(|f| matches!(f, Frame::ClearStream { id, .. } if id == "bugStream")),
        "clearDynaStream clears a streamBox, which is what ClearStream means: \
         {frames:?}"
    );
}

/// A self-closing `<dynaStream/>` is reported, not dropped and not a window.
#[test]
fn a_self_closing_dyna_stream_is_structural() {
    let mut parser = Parser::new();
    let frames = parser.parse_line("<dynaStream id='bugStream'/>");
    assert!(
        frames
            .iter()
            .any(|f| matches!(f, Frame::Structural { name, .. } if name == "dynaStream")),
        "it carries no body to route, but the tag still happened -- the floor \
         is that nothing is dropped: {frames:?}"
    );
    assert!(
        !frames
            .iter()
            .any(|f| matches!(f, Frame::StreamWindow { .. })),
        "and it is still not a window declaration: {frames:?}"
    );
}
