//! **Whitespace inside a game panel's markup is the panel's, not text.**
//!
//! The Blood Points panel's every update ends `/> </dialogData>`, and the
//! panels the game opens at login hold a space, `<openDialog ...>
//! </openDialog>`. Read as text, each space was a line holding one space,
//! drawn in the story as a blank row between two of the game's lines.

use hydra_protocol::{Frame, Parser};

/// The display lines `wire` makes, rebuilt from `ends_line`, each with the
/// stream it was written to.
fn display_lines(wire: &[u8]) -> Vec<(String, String)> {
    let mut parser = Parser::new();
    let mut lines = Vec::new();
    let mut pending = String::new();
    for frame in parser.push_bytes(wire) {
        if let Frame::Text(text) = frame {
            pending.push_str(&text.content);
            if text.ends_line {
                lines.push((text.stream.clone(), std::mem::take(&mut pending)));
            }
        }
    }
    lines
}

/// Recorded wire: two panels opened at login, a Blood Points update, and
/// the story line after it. The story line is the only line of text.
#[test]
fn whitespace_inside_a_panel_is_not_text() {
    let lines = display_lines(include_bytes!("fixtures/panel_whitespace.xml"));
    let blank: Vec<&(String, String)> = lines
        .iter()
        .filter(|(_, line)| line.trim().is_empty())
        .collect();
    assert!(blank.is_empty(), "no line of whitespace alone: {blank:?}");
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0]
            .1
            .starts_with("As you begin to raise your ruic longbow"),
        "{lines:?}"
    );
}

/// Whitespace outside a panel is text as it was: a line's leading space, the
/// space between two links, and a blank line the game sends.
#[test]
fn whitespace_outside_a_panel_is_kept() {
    let wire = b"<pushStream id=\"logons\"/> * <a exist=\"-1\" noun=\"Ashryn\">Ashryn</a> has disconnected.\n\
<popStream/><prompt time=\"1\">&gt;</prompt>\n\
You see <a exist=\"1\" noun=\"box\">a box</a> <a exist=\"2\" noun=\"bag\">a bag</a>.\n\
\n\
Done.\n";
    let lines: Vec<String> = display_lines(wire)
        .into_iter()
        .map(|(_, line)| line)
        .collect();
    assert_eq!(
        lines,
        [
            " * Ashryn has disconnected.",
            "You see a box a bag.",
            "",
            "Done."
        ]
    );
}
