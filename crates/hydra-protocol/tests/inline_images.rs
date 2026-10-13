//! `<sagaImage>`: a picture a Lich script places in the text, read as one
//! frame in the stream it came in.

use hydra_protocol::frame::IMAGE_MOST;
use hydra_protocol::{Frame, Parser};

fn images(frames: &[Frame]) -> Vec<&hydra_protocol::frame::InlineImage> {
    frames
        .iter()
        .filter_map(|frame| match frame {
            Frame::InlineImage(image) => Some(image),
            _ => None,
        })
        .collect()
}

/// Where, what and how large, every attribute kept; a size past the most
/// is the most, and a size of zero none.
#[test]
fn a_picture_is_read_whole() {
    let frames = Parser::new().parse_line(
        r#"<sagaImage src=" https://example.com/pumpkin.png " alt=" A pumpkin " width="2000" height="0" class="x"/>"#,
    );
    let found = images(&frames);
    assert_eq!(found.len(), 1, "{frames:?}");
    let image = found[0];
    assert_eq!(image.stream, "", "the main window");
    assert_eq!(image.src, "https://example.com/pumpkin.png", "trimmed");
    assert_eq!(image.alt.as_deref(), Some("A pumpkin"));
    assert_eq!(image.width, Some(IMAGE_MOST));
    assert_eq!(image.height, None, "zero is none");
    assert_eq!(image.attrs.len(), 5, "{:?}", image.attrs);
}

/// Both spellings are read; an empty `alt` is none.
#[test]
fn either_spelling_is_a_picture() {
    let frames = Parser::new().parse_line(r#"<sagaimage src="a.png" alt="" width="64"/>"#);
    let found = images(&frames);
    assert_eq!(found.len(), 1, "{frames:?}");
    assert_eq!(found[0].alt, None);
    assert_eq!(found[0].width, Some(64));
}

/// A picture inside a pushed stream is placed in that stream.
#[test]
fn a_picture_is_placed_in_its_stream() {
    let frames = Parser::new()
        .parse_line(r#"<pushStream id="familiar"/><sagaImage src="a.png"/><popStream/>"#);
    assert_eq!(images(&frames)[0].stream, "familiar", "{frames:?}");
}

/// The text around a picture stays text, on either side of it, and a
/// line of the picture alone carries no text of its own.
#[test]
fn the_text_around_it_is_its_own() {
    let frames = Parser::new().parse_line(r#"Before <sagaImage src="a.png"/> after"#);
    let texts: Vec<&str> = frames
        .iter()
        .filter_map(|frame| match frame {
            Frame::Text(text) => Some(text.content.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(texts.concat(), "Before  after", "{frames:?}");

    let alone = Parser::new().parse_line(r#"<sagaImage src="a.png"/>"#);
    assert!(
        alone
            .iter()
            .all(|frame| !matches!(frame, Frame::Text(text) if !text.content.is_empty())),
        "{alone:?}"
    );
}
