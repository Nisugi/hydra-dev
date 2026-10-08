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
            Frame::UnknownTag { name, .. } | Frame::Structural { name, .. } => Some(name.clone()),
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

/// An item row the tree cannot place -- no `id`, or no `loc` -- is reported
/// as it came, not dropped.
#[test]
fn an_item_row_that_cannot_be_placed_is_reported() {
    let got = frames(
        "<inventoryManager id='7' room='1'><i id='10' loc='in,9' name='a gem'/>\
         <i loc='in,9' name='a stone'/><i id='12' name='a rock'/></inventoryManager>",
    );
    assert!(
        got.iter().any(
            |frame| matches!(frame, Frame::InventoryManager(response) if response.items.len() == 1)
        ),
        "{got:?}"
    );
    let reported: Vec<&str> = got
        .iter()
        .filter_map(|frame| match frame {
            Frame::Structural { name, raw } if name == "i" => Some(raw.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(reported.len(), 2, "{got:?}");
    assert!(reported[0].contains("a stone") && reported[1].contains("a rock"));
}

/// A tag inside an `<objective>` stays with that objective: kept on it, not
/// reported loose beside the envelope where nothing says whose it was.
#[test]
fn a_tag_inside_an_objective_stays_with_it() {
    let got = frames(
        "<objectives action='update'><objective id='1' type='quest' name='A'>\
         <step n='2'/></objective><objective id='2' type='quest' name='B'/>\
         <group id='g1'/></objectives>",
    );
    let entries = got
        .iter()
        .find_map(|frame| match frame {
            Frame::ObjectivesUpdate { entries, .. } => Some(entries.clone()),
            _ => None,
        })
        .unwrap_or_default();
    assert_eq!(entries.len(), 2, "{got:?}");
    assert_eq!(entries[0].children, ["<step n='2'/>"]);
    assert!(entries[1].children.is_empty());
    assert_eq!(others(&got), ["group"], "only what no objective holds");
}

/// An attribute no field reads is kept on its row, on every kind of row.
#[test]
fn an_attribute_no_field_reads_is_kept_on_its_row() {
    let kept = || vec![("sparkle".to_owned(), "yes".to_owned())];
    let mut rows = 0;
    for frame in frames(
        "<objectives><objective id='1' type='quest' sparkle='yes'/></objectives>\
         <cmdlist><cli coord='1,2' menu='m' command='c' menu_cat='x' sparkle='yes'/></cmdlist>\
         <inventoryManager id='7'><i id='10' loc='in,9' name='a,,gem' sparkle='yes'/></inventoryManager>",
    ) {
        match frame {
            Frame::ObjectivesUpdate { entries, .. } => assert_eq!(entries[0].other, kept()),
            Frame::CmdListUpdate(update) => assert_eq!(update.entries[0].other, kept()),
            Frame::InventoryManager(response) => assert_eq!(response.items[0].other, kept()),
            _ => continue,
        }
        rows += 1;
    }
    assert_eq!(rows, 3, "each envelope was read");
}

/// An objective's rewards and the command that accepts it, as the game
/// sends them in its body.
#[test]
fn an_objectives_rewards_and_accept_command_are_read() {
    let got = frames(concat!(
        r#"<objectives action='update'><objective id='24352' type='QUEST' state='available' "#,
        r#"name="Into the Rift" description="A mysterious adventurer requests assistance in the Rift." "#,
        r#"location="The Rift" cadence='monthly'><reward type='experience' amount='5000'/>"#,
        r#"<reward type='fame' amount='10000'/><action type='accept' cmd='QUEST ACCEPT s24352'/>"#,
        r#"</objective></objectives>"#,
    ));
    let entries = got
        .iter()
        .find_map(|frame| match frame {
            Frame::ObjectivesUpdate { entries, .. } => Some(entries.clone()),
            _ => None,
        })
        .unwrap_or_default();
    let objective = &entries[0];
    let rewards: Vec<(&str, Option<u64>)> = objective
        .rewards
        .iter()
        .map(|reward| (reward.kind.as_str(), reward.amount))
        .collect();
    assert_eq!(rewards, [("experience", Some(5000)), ("fame", Some(10000))]);
    assert_eq!(objective.actions.len(), 1);
    assert_eq!(objective.actions[0].kind, "accept");
    assert_eq!(objective.actions[0].command, "QUEST ACCEPT s24352");
    assert!(objective.children.is_empty(), "nothing left untyped");
    assert!(others(&got).is_empty(), "{got:?}");
}

/// Every attribute of a `<roommeta>` is kept raw beside the codes: one the
/// typed fields do not name, and one whose value is not a number, both
/// survive in wire order.
#[test]
fn a_roommetas_attributes_are_all_kept_raw() {
    let got = frames(r#"<roommeta weather="0" terrain='forest' nearby="1" inside="1"/>"#);
    let meta = got
        .iter()
        .find_map(|frame| match frame {
            Frame::RoomMeta(meta) => Some(meta.clone()),
            _ => None,
        })
        .expect("roommeta parses");
    let attrs: Vec<(&str, &str)> = meta
        .attrs
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    assert_eq!(
        attrs,
        [
            ("weather", "0"),
            ("terrain", "forest"),
            ("nearby", "1"),
            ("inside", "1")
        ]
    );
    assert_eq!(
        (meta.weather, meta.terrain, meta.inside),
        (Some(0), None, Some(1))
    );
}

/// A room with a locker says so on its `<roommeta>`: kept. The line is the
/// game's.
#[test]
fn a_rooms_locker_is_kept() {
    let got = frames(
        r#"<roommeta weather="0" bonfire="0" inside="1" water="0" sanctuary="1" locker="1" realm="19" climate="10" terrain="1"/>"#,
    );
    let locker = got.iter().find_map(|frame| match frame {
        Frame::RoomMeta(meta) => Some(meta.locker),
        _ => None,
    });
    assert_eq!(locker, Some(Some(1)), "{got:?}");
}
