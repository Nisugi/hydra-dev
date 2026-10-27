//! Tests for parser decisions whose justification lives in the source.
//!
//! A justification with **nothing asserting it** is decoration: a change
//! reverting the decision would leave the suite green. Every test here names
//! the measurement that makes the decision worth making, and goes RED when it
//! is reverted.

use hydra_protocol::Parser;
use hydra_protocol::frame::Frame;

#[test]
fn a_paired_dialog_data_with_clear_t_still_clears_the_dialog() {
    // `clear='t'` is read on the OPEN tag, and the open tag is PAIRED. Reading
    // only `ends_with("/>")` would leave the form the wire actually sends with
    // no frame at all, so a stale buff or cooldown list would never be
    // cleared.
    //
    // Measured over 40 corpus files: 26,745 `clear='t'` opens, of which
    // **zero** are self-closing.
    let mut parser = Parser::new();
    let frames = parser.parse_line("<dialogData id='Buffs' clear='t'></dialogData>");
    assert!(
        frames
            .iter()
            .any(|f| matches!(f, Frame::ClearDialogData { id } if id == "Buffs")),
        "the paired clear='t' form is the only one the wire sends: {frames:#?}"
    );

    // The self-closing form keeps working.
    let selfclose = parser.parse_line("<dialogData id='Cooldowns'/>");
    assert!(
        selfclose
            .iter()
            .any(|f| matches!(f, Frame::ClearDialogData { id } if id == "Cooldowns")),
        "a self-closing dialogData still clears: {selfclose:#?}"
    );

    // A paired dialogData WITHOUT clear must not clear -- it opens the dialog
    // context that gives vitals their enclosing id.
    let opened = parser.parse_line(
        "<dialogData id='minivitals'><progressBar id='health' value='95' text='health 213/223'/>",
    );
    assert!(
        !opened
            .iter()
            .any(|f| matches!(f, Frame::ClearDialogData { .. })),
        "a paired dialogData with no clear= must not clear: {opened:#?}"
    );
    assert!(
        opened.iter().any(|f| matches!(
            f,
            Frame::ProgressBar(b) if b.dialog.as_deref() == Some("minivitals")
        )),
        "and it must still supply the enclosing dialog id: {opened:#?}"
    );
}

#[test]
fn a_cooldown_bar_carries_its_countdown() {
    // Without `time='00:00:37'`, nothing could tell when a cooldown expires.
    // 154,313 progress bars carry `time=` in a 40-file sample.
    let mut parser = Parser::new();
    let frames = parser.parse_line(
        "<dialogData id='Cooldowns'><progressBar id='110572' value='100' \
         text=\"Multi-Strike\" time='00:00:37'/>",
    );
    let bar = frames
        .iter()
        .find_map(|f| match f {
            Frame::ProgressBar(b) => Some(b),
            _ => None,
        })
        .expect("the cooldown bar parses");
    assert_eq!(
        bar.time_remaining_secs,
        Some(37),
        "the countdown must reach the caller as a duration: {bar:#?}"
    );

    // A vitals bar has no countdown and must not invent one.
    let vitals = parser.parse_line("<progressBar id='health' value='95' text='health 213/223'/>");
    let bar = vitals
        .iter()
        .find_map(|f| match f {
            Frame::ProgressBar(b) => Some(b),
            _ => None,
        })
        .expect("the vitals bar parses");
    assert_eq!(bar.time_remaining_secs, None);
}

#[test]
fn a_pulse_reports_the_mana_flag_the_wire_sent() {
    // `is_some()` on the attribute would make every pulse read `true`,
    // because the wire always sends the attribute. Measured over 272 corpus
    // files the split is almost exactly even -- 710 `mana="1"` against 709
    // `mana="0"` -- so half of all pulses would be reported wrongly.
    let mut parser = Parser::new();
    for (tag, expected) in [
        ("<pulse mana=\"1\"/>", true),
        ("<pulse mana=\"0\"/>", false),
    ] {
        let frames = parser.parse_line(tag);
        assert!(
            frames
                .iter()
                .any(|f| matches!(f, Frame::Pulse { mana, .. } if *mana == expected)),
            "{tag} must report mana={expected}: {frames:#?}"
        );
    }

    // The wire sends `<pulse mana="1"/>` bare -- 1,419 of 1,419 occurrences in
    // that sample -- so the interval defaults are load bearing.
    let frames = parser.parse_line("<pulse mana=\"1\"/>");
    assert!(
        frames.iter().any(|f| matches!(
            f,
            Frame::Pulse {
                min: 45,
                max: 75,
                ..
            }
        )),
        "a bare pulse implies the 45/75 interval: {frames:#?}"
    );
}

#[test]
fn a_named_pop_stream_closes_the_stream_it_names() {
    // Popping the innermost entry regardless would route every later line to
    // the wrong window. Nesting is real -- 151 lines in a 272-file sample carry
    // two pushes -- and pushStream is not stack-disciplined (19,142 pushes to
    // 14,714 pops), so a mismatch is the expected case.
    let mut parser = Parser::new();
    let _ = parser.parse_line("<pushStream id='a'/>");
    let _ = parser.parse_line("<pushStream id='b'/>");
    let popped = parser.parse_line("<popStream id='a'/>");
    assert!(
        popped
            .iter()
            .any(|f| matches!(f, Frame::StreamResume { id } if id == "b")),
        "popping `a` must leave `b` current, not resume `a`: {popped:#?}"
    );
    let text = parser.parse_line("text");
    assert!(
        text.iter()
            .any(|f| matches!(f, Frame::Text(t) if t.stream == "b")),
        "and text must route to `b`: {text:#?}"
    );

    // A bare `<popStream/>` still means "the current one" -- 625 of the pops
    // in that sample.
    let bare = parser.parse_line("<popStream/>");
    assert!(
        bare.iter()
            .any(|f| matches!(f, Frame::StreamPop { id } if id.is_none())),
        "a bare pop names no stream: {bare:#?}"
    );
}

/// The game's help text writes its placeholders in angle brackets. They are
/// words the player must read, not tags: a line of them is one line of text,
/// nothing unknown or malformed about it.
#[test]
fn help_text_in_angle_brackets_reaches_the_player_as_text() {
    let mut parser = Parser::new();
    let line =
        "To change a skill, enter this command:  <skill#> +/- <#ranks> or <stat name> +/- <#>";
    let frames = parser.parse_line(line);
    let text: String = frames
        .iter()
        .filter_map(|f| match f {
            Frame::Text(t) => Some(t.content.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(text, line);
    assert!(
        !frames
            .iter()
            .any(|f| matches!(f, Frame::UnknownTag { .. } | Frame::MalformedTag { .. })),
        "{frames:#?}"
    );
}

#[test]
fn prose_containing_an_angle_bracket_is_not_eaten_as_markup() {
    // If any `<` started a tag that ran to the next `>`, this line would reach
    // a consumer as Text("5 ") + UnknownTag + Text(" 5") and render to the
    // player as "5   5". Absent from live traffic, but surviving input the
    // corpus has not seen is the point.
    let mut parser = Parser::new();
    let frames = parser.parse_line("5 < 10 and 10 > 5");
    let text: String = frames
        .iter()
        .filter_map(|f| match f {
            Frame::Text(t) => Some(t.content.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(text, "5 < 10 and 10 > 5", "prose must survive intact");
    assert!(
        !frames.iter().any(|f| matches!(f, Frame::UnknownTag { .. })),
        "and none of it is markup: {frames:#?}"
    );

    // Real markup on the same line still parses.
    let mixed = parser.parse_line("5 < 10 <nav rm='7503251'/>done");
    assert!(
        mixed
            .iter()
            .any(|f| matches!(f, Frame::RoomId { id } if id.as_deref() == Some("7503251"))),
        "a real tag beside prose angle brackets must still parse: {mixed:#?}"
    );

    // A genuinely unknown tag is still news: the guard must not swallow it.
    let unknown = parser.parse_line("<someNewTag id='1'/>");
    assert!(
        unknown
            .iter()
            .any(|f| matches!(f, Frame::UnknownTag { name, .. } if name == "someNewTag")),
        "the name-start guard must not swallow an unknown tag: {unknown:#?}"
    );
}

#[test]
fn a_malformed_attribute_does_not_drop_the_attributes_after_it() {
    // Returning early on anything it could not parse, `attributes` would lose
    // `bleeding` and `dead` with no trace. For anything reading creature
    // status that is a wrong decision, not a cosmetic one -- the same
    // severity class as a lost negative-health sign.
    let mut parser = Parser::new();
    let frames =
        parser.parse_line("<crtrStatus exist='1' stunned='1' bad=unquoted bleeding='1' dead='1'/>");
    let attrs = frames
        .iter()
        .find_map(|f| match f {
            Frame::CreatureStatus { attrs, .. } => Some(attrs),
            _ => None,
        })
        .expect("crtrStatus parses");
    let keys: Vec<&str> = attrs.iter().map(|(k, _)| k.as_str()).collect();
    assert!(
        keys.contains(&"bleeding") && keys.contains(&"dead"),
        "attributes after a malformed pair must survive: {keys:?}"
    );

    // A valueless attribute is dropped, not merged into the next key.
    // `("bonfire inside", "1")` is a name no consumer can match, and it would
    // take `inside` down with it: with `<roommeta>` typed, the compound key
    // would mean `inside` parses as `None`.
    let meta = parser.parse_line("<roommeta weather='0' bonfire inside='1' sanctuary='1'/>");
    let room_meta = meta
        .iter()
        .find_map(|f| match f {
            Frame::RoomMeta(meta) => Some(meta.clone()),
            _ => None,
        })
        .expect("roommeta parses");
    assert_eq!(
        (room_meta.weather, room_meta.inside, room_meta.sanctuary),
        (Some(0), Some(1), Some(1)),
        "a valueless attribute must not fabricate a compound key and take          the attribute after it down too"
    );
    assert_eq!(
        room_meta.bonfire, None,
        "the valueless attribute itself said nothing, and None is that"
    );
}

#[test]
fn hand_and_world_event_text_arrives_decoded_and_without_markup() {
    // No markup crosses the vocabulary boundary, in the thin tier too: five
    // fields would otherwise hand back the raw inner slice, so `<worldEvent>`
    // would reach the caller with `<b>` and `&amp;` intact.
    let mut parser = Parser::new();
    let frames = parser.parse_line(
        "<worldEvent realm='Elanthia' expires='30'>A <b>great</b> storm &amp; flood!</worldEvent>",
    );
    let text = frames
        .iter()
        .find_map(|f| match f {
            Frame::WorldEvent { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .expect("worldEvent parses");
    assert_eq!(
        text, "A great storm & flood!",
        "nested markup is flattened and entities decoded"
    );

    let hand = parser.parse_line("<left exist=\"2\" noun=\"pack\">a knight&apos;s pack</left>");
    let item = hand
        .iter()
        .find_map(|f| match f {
            Frame::LeftHand { item, .. } => Some(item.as_str()),
            _ => None,
        })
        .expect("left hand parses");
    assert_eq!(item, "a knight's pack");
}

#[test]
fn an_inventory_manager_token_comes_from_the_id_attribute() {
    // The wire sends no attribute called `token`; read from one, the field
    // would always be empty and no response could be matched to its request.
    let mut parser = Parser::new();
    let frames = parser.parse_line("<inventoryManager id='tok99' room='1'/>");
    assert!(
        frames
            .iter()
            .any(|f| matches!(f, Frame::InventoryManager(s) if s.token == "tok99")),
        "the correlation token lives in id=: {frames:#?}"
    );
}

#[test]
fn a_reward_keeps_its_type_and_amount_instead_of_becoming_an_empty_husk() {
    // `celebration`'s arm builds an `ActiveEffect { category, id, text, time }`.
    // The wire sends `<reward type='fame' amount='20000'/>`: self-closing, no
    // `id`, no `time`, no body text. In that arm every field would be absent
    // and every reward would become
    // `ActiveEffect { category: "reward", id: "", text: "", time: None }`,
    // with `type` and `amount` -- the entire payload -- dropped. A handler
    // that looks like it is handling something while destroying it is worse
    // than not handling it at all.
    //
    // Over a 1,547-file corpus sample (stride-7 of 10,824 files):
    // 624 `<reward>`, all 624 of the shape `<reward type='X' amount='X'/>`,
    // 0 with `id`, 0 with `time`. `type` is `fame` (312) or `experience`
    // (312).
    //
    // Goes RED on putting `reward` in the ActiveEffect arm.
    let mut parser = Parser::new();
    let frames = parser.parse_line("<reward type='fame' amount='20000'/>");
    let attrs = frames
        .iter()
        .find_map(|f| match f {
            Frame::WindowHints { attrs, .. } => Some(attrs),
            _ => None,
        })
        .unwrap_or_else(|| panic!("a reward must carry its attributes: {frames:#?}"));
    let value = |key: &str| {
        attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    };
    assert_eq!(
        value("type"),
        Some("fame"),
        "the reward kind is the payload"
    );
    assert_eq!(
        value("amount"),
        Some("20000"),
        "the reward size is the payload"
    );
}

#[test]
fn a_stream_window_keeps_the_attributes_beyond_id_title_and_subtitle() {
    // The handler lifts `id`, `title` and `subtitle`, and the rest of the tag
    // must not be discarded. A census of a 1,547-file corpus sample (stride-7
    // of 10,824) found 1,176,686 `<streamWindow>` carrying 15 distinct
    // attribute names -- including `location` (1,169,402 occurrences) and
    // `target` (1,163,813), which ride ~99% of them, plus `resident`
    // (605,219), `ifClosed` (602,513) and `styleIfClosed` (1,353).
    //
    // Goes RED on removing the `attrs` field from the handler.
    let mut parser = Parser::new();
    let frames = parser.parse_line(
        "<streamWindow id='percWindow' title='Spells' subtitle=' - [Active]' \
         location='center' target='drop' ifClosed='' resident='true' \
         styleIfClosed='watching'/>",
    );
    let attrs = frames
        .iter()
        .find_map(|f| match f {
            Frame::StreamWindow { attrs, .. } => Some(attrs),
            _ => None,
        })
        .unwrap_or_else(|| panic!("a streamWindow must parse: {frames:#?}"));
    let value = |key: &str| {
        attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    };
    assert_eq!(value("location"), Some("center"), "on ~99% of the tags");
    assert_eq!(value("target"), Some("drop"), "on ~99% of the tags");
    assert_eq!(value("resident"), Some("true"));
    assert_eq!(
        value("styleIfClosed"),
        Some("watching"),
        "documented, and live on the wire"
    );
}

#[test]
fn an_object_nested_inside_a_clickable_command_survives() {
    // **One clickable region can carry two facts, and the parser keeps
    // both.** `ready list` sends its items wrapped in the command that would
    // clear them:
    //
    // ```text
    // weapon: <d cmd="store WEAPON clear">a <a exist="208924336" noun="katar">...</a></d>
    // ```
    //
    // Clicking the katar's own text sends `store WEAPON clear` -- there is
    // ONE clickable region, and the `<d>` is the command attached to that
    // object's link rather than a separate widget around it. The markup
    // states two facts about the same span: what the text NAMES, and what
    // clicking it SENDS.
    //
    // The parser keeps a stack of open links and surfaces `first()` -- the
    // outermost, which is right for what a click sends. Surfacing only that,
    // the `<a exist=>` inside would reach NO consumer at all, and the
    // object's id and noun would be dropped.
    //
    // Over 208 recorded sessions: **322 nested `<d>...<a exist>`
    // occurrences across 62 files.** This is a shape the wire uses
    // routinely.
    let mut parser = Parser::new();
    let frames = parser.parse_line(concat!(
        r#"  weapon: <d cmd="store WEAPON clear">a "#,
        r#"<a exist="208924336" noun="katar">mithril katar</a></d>"#,
    ));

    let object = frames
        .iter()
        .find_map(|f| match f {
            Frame::Text(t) => t.object(),
            _ => None,
        })
        .expect("the nested object must survive");
    assert_eq!(
        object.kind,
        hydra_protocol::frame::LinkKind::Exist {
            id: "208924336".to_owned(),
            noun: "katar".to_owned(),
        },
    );

    // And what a click SENDS is kept -- the second fact is ADDED rather than
    // replacing the first.
    let clickable = frames.iter().find_map(|f| match f {
        Frame::Text(t) => t.link.as_ref().map(|l| l.kind.clone()),
        _ => None,
    });
    assert_eq!(
        clickable,
        Some(hydra_protocol::frame::LinkKind::Direct {
            cmd: "store WEAPON clear".to_owned()
        }),
        "the outermost link still surfaces as the link"
    );
}

#[test]
fn an_unnested_object_is_not_duplicated() {
    // `inner_link` is `None` when the outermost link IS the `exist`, which is
    // the common case -- a room's objects and players. Carrying a duplicate
    // would make every consumer test both fields.
    let mut parser = Parser::new();
    let frames = parser.parse_line(r#"<a exist="-1" noun="disk">Ryeka's disk</a>"#);
    let text = frames
        .iter()
        .find_map(|f| match f {
            Frame::Text(t) => Some(t),
            _ => None,
        })
        .expect("a text frame");
    assert!(text.inner_link.is_none(), "nothing is nested");
    assert!(text.object().is_some(), "and the object still reads");
}

#[test]
fn a_command_nested_inside_an_object_keeps_both_facts_too() {
    // **The mirror of the case above, which the corpus does NOT contain.**
    //
    // Walking a tag stack over every `<a>`/`<d>` in 208 recorded sessions:
    // the only nesting the wire uses is `cmd` -> `exist`, 322 times. No
    // `exist` inside `cmd`, no `<a>` in `<a>`, no `<d>` in `<d>`.
    //
    // So this test is not evidence about the wire. It pins that the RESOLVER
    // does not depend on the order -- `object()` answers the object and
    // `link` answers the click whichever way round they nest -- so if the
    // game ever does send this, the failure is a missing measurement rather
    // than a silently dropped fact.
    let mut parser = Parser::new();
    let frames = parser.parse_line(concat!(
        r#"<a exist="123" noun="katar">a katar "#,
        r#"<d cmd="store WEAPON clear">(clear)</d></a>"#,
    ));

    let object = frames
        .iter()
        .find_map(|f| match f {
            Frame::Text(t) => t.object(),
            _ => None,
        })
        .expect("the object is found whichever way the nesting runs");
    assert_eq!(
        object.kind,
        hydra_protocol::frame::LinkKind::Exist {
            id: "123".to_owned(),
            noun: "katar".to_owned(),
        },
    );
}

#[test]
fn a_nested_object_carries_its_own_text_not_an_empty_string() {
    // **The other half of the nesting.**
    //
    // Surfacing the inner `<a exist=>` gives a consumer the id and noun, but
    // its `text` would be empty if display text accumulated only onto
    // `links.first_mut()`, the outermost.
    //
    // An id with no name is useless for the case this exists for. `ready
    // list` would resolve to `ItemRef { id: "333", text: "" }`, so a caller
    // could not tell two katars apart -- which is the whole reason for
    // reading the object rather than the command. Checking the id alone
    // would not catch it.
    let mut parser = Parser::new();
    let frames = parser.parse_line(concat!(
        r#"<d cmd="store WEAPON clear">a "#,
        r#"<a exist="333" noun="katar">mithril katar</a></d>"#,
    ));
    let object = frames
        .iter()
        .find_map(|f| match f {
            Frame::Text(t) => t.object(),
            _ => None,
        })
        .expect("the object survives");
    assert_eq!(
        object.text, "mithril katar",
        "the inner link's own text, not the whole run and not empty"
    );

    // The outermost still accumulates everything, so nothing that reads
    // `link` is affected.
    let outer = frames
        .iter()
        .filter_map(|f| match f {
            Frame::Text(t) => t.link.as_ref(),
            _ => None,
        })
        .next_back()
        .expect("the command link");
    assert_eq!(outer.text, "a mithril katar", "the whole run");
}

#[test]
fn end_setup_is_its_own_frame_as_the_login_burst_sends_it() {
    // The session keys `Ready` on the first prompt after `<endSetup/>`. As a
    // `WindowHints` bag it could be recognised only by its id string. Read
    // from the committed login
    // fixture, where it shares a line with `<app>` exactly as the wire sends
    // it, so the test cannot pass on a shape the game never produces.
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/login_setup.xml");
    let bytes = std::fs::read(&path).expect("the login fixture is committed");
    let frames = Parser::new().push_bytes(&bytes);
    let ended = frames.iter().position(|f| matches!(f, Frame::EndSetup));
    let app = frames
        .iter()
        .position(|f| matches!(f, Frame::AppInfo { .. }));
    assert!(
        ended.is_some(),
        "no EndSetup in the login burst: {frames:#?}"
    );
    assert!(ended < app, "<endSetup/> precedes <app> on the wire");
    assert!(
        !frames
            .iter()
            .any(|f| matches!(f, Frame::WindowHints { id, .. } if id == "endSetup")),
        "endSetup is ALSO emitted as a WindowHints bag"
    );
}

#[test]
fn a_scripts_clear_true_clears_its_dialog() {
    // The game writes `clear='t'`; a Lich script building its dialog with
    // REXML writes `clear="true"` (foreach.lic's quick bar, every update),
    // and means the same.
    let mut parser = Parser::new();
    let frames = parser.parse_line(
        "<dialogData id=\"quick-foreach-1\" clear=\"true\"><label id=\"a\" value=\"Running\"/></dialogData>",
    );
    assert!(
        frames
            .iter()
            .any(|f| matches!(f, Frame::ClearDialogData { id } if id == "quick-foreach-1")),
        "{frames:#?}"
    );
}
