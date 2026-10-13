//! `<egMerchant>`: an Ebon Gate merchant opening, posting rules, or
//! closing, as ONE frame carrying its attributes and its body as runs.

use hydra_protocol::{EbonGateMerchant, Frame, MerchantStatus, Parser};

/// The one merchant frame a line makes, and every other frame beside it.
fn merchant(line: &str) -> (EbonGateMerchant, Vec<Frame>) {
    let frames = Parser::new().parse_line(line);
    let mut merchants = Vec::new();
    let mut others = Vec::new();
    for frame in frames {
        match frame {
            Frame::EbonGateMerchant(merchant) => merchants.push(merchant),
            other => others.push(other),
        }
    }
    assert_eq!(merchants.len(), 1, "one merchant from {line:?}");
    (merchants.remove(0), others)
}

/// A start carries who, where, how long, when, and the announcement, its
/// link a link still; every attribute is kept, the five read included.
#[test]
fn a_start_is_read_whole() {
    let (merchant, others) = merchant(concat!(
        r#"<egMerchant name=" Gnomish Tinker " room="Moorlyn, Hotel Lawn" status="Start" "#,
        r#"expires="45" time="1791000000" extra="kept">"#,
        r#"The tinker sets out <a exist="123" noun="trinkets">some trinkets</a> &amp; wares."#,
        r#"</egMerchant>"#,
    ));
    assert_eq!(merchant.name, "Gnomish Tinker", "trimmed");
    assert_eq!(merchant.room, "Moorlyn, Hotel Lawn");
    assert_eq!(merchant.status, MerchantStatus::Start, "read without case");
    assert_eq!(merchant.expires_min, Some(45));
    assert_eq!(merchant.time, Some(1_791_000_000));
    assert_eq!(
        merchant.text.plain(),
        "The tinker sets out some trinkets & wares."
    );
    let links: Vec<&str> = merchant
        .text
        .links()
        .map(|link| link.text.as_str())
        .collect();
    assert_eq!(links, ["some trinkets"], "the announcement's link is kept");
    assert!(
        merchant
            .attrs
            .iter()
            .any(|(name, value)| name == "extra" && value == "kept"),
        "{:?}",
        merchant.attrs
    );
    assert_eq!(merchant.attrs.len(), 6, "{:?}", merchant.attrs);
    assert!(others.is_empty(), "{others:?}");
}

/// Rules and stop are read; a word not seen before is kept as it was
/// spelled; a missing status is an empty one.
#[test]
fn each_status_is_read() {
    let status = |line: &str| merchant(line).0.status;
    assert_eq!(
        status(r#"<egMerchant name="A" status="rules">No haggling.</egMerchant>"#),
        MerchantStatus::Rules
    );
    assert_eq!(
        status(r#"<egMerchant name="A" status=" STOP "/>"#),
        MerchantStatus::Stop
    );
    assert_eq!(
        status(r#"<egMerchant name="A" status="Pause"/>"#),
        MerchantStatus::Other("Pause".to_owned())
    );
    assert_eq!(
        status(r#"<egMerchant name="A"/>"#),
        MerchantStatus::Other(String::new())
    );
}

/// The self-closing form has no body; zero, missing or wordy numbers are
/// none.
#[test]
fn a_bare_tag_has_no_body_and_no_numbers_it_did_not_give() {
    let (merchant, _) = merchant(r#"<egMerchant name="A" status="stop" expires="0" time="soon"/>"#);
    assert!(merchant.text.is_empty());
    assert_eq!(merchant.expires_min, None, "zero");
    assert_eq!(merchant.time, None, "not a number");
    assert_eq!(merchant.room, "", "not said");
}

/// What the body carries that the frame does not model comes after it, as
/// any body's does.
#[test]
fn a_tag_in_the_body_the_frame_does_not_model_follows_it() {
    let frames = Parser::new().parse_line(
        r#"<egMerchant name="A" status="start">Open <newThing id="1"/>now.</egMerchant>"#,
    );
    assert!(
        matches!(frames.first(), Some(Frame::EbonGateMerchant(_))),
        "{frames:?}"
    );
    assert!(
        frames[1..]
            .iter()
            .any(|frame| matches!(frame, Frame::UnknownTag { name, .. } if name == "newThing")),
        "{frames:?}"
    );
}

/// Text around the tag stays text, on either side of it.
#[test]
fn the_text_around_it_is_its_own() {
    let frames = Parser::new()
        .parse_line(r#"Before <egMerchant name="A" status="start">open</egMerchant> after"#);
    let texts: Vec<&str> = frames
        .iter()
        .filter_map(|frame| match frame {
            Frame::Text(text) => Some(text.content.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(texts.concat(), "Before  after", "{frames:?}");
}
