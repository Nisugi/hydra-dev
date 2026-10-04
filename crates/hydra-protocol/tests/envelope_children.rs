//! An envelope assembled whole -- `<menu>`, `<objectives>`, `<cmdlist>`,
//! `<inventoryManager>` -- types the children it knows, and reports every
//! other tag in its body as any tag is reported: a child the wire grows is
//! seen, not dropped.

use hydra_protocol::{Frame, Parser};

fn frames(line: &str) -> Vec<Frame> {
    Parser::new().parse_line(line)
}

/// Every tag reported beside the envelope, by name.
fn others(frames: &[Frame]) -> Vec<String> {
    frames
        .iter()
        .filter_map(|frame| match frame {
            Frame::UnknownTag { name, .. } => Some(name.clone()),
            Frame::Structural { name, .. } => Some(name.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_group_in_the_objectives_is_reported_not_dropped() {
    let got = frames(
        "<objectives action='update'><objective id='1' type='quest' name='A'/>\
         <group id='g1' name='Hunts'/></objectives>",
    );
    assert!(
        got.iter().any(
            |frame| matches!(frame, Frame::ObjectivesUpdate { entries, .. } if entries.len() == 1)
        ),
        "{got:?}"
    );
    assert_eq!(others(&got), ["group"], "{got:?}");
}

#[test]
fn a_tag_a_menu_does_not_name_is_reported() {
    let got = frames("<menu id='3' path='x'><mi coord='1,2' noun='gem'/><mx kind='new'/></menu>");
    assert!(
        got.iter()
            .any(|frame| matches!(frame, Frame::MenuResponse(_)))
    );
    assert_eq!(others(&got), ["mx"], "{got:?}");
}

#[test]
fn the_named_children_and_their_closes_are_not_reported_again() {
    let got = frames("<menu id='3'><mi coord='1,2' noun='gem'></mi></menu>");
    assert!(others(&got).is_empty(), "{got:?}");
}
