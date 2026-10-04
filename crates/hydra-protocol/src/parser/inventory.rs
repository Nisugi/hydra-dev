//! `<inventoryManager>`: a whole-inventory snapshot and its `<i>` item rows.
//!
//! # Why this is worth building
//!
//! The response carries the player's ENTIRE nested item tree -- every
//! container's contents, each item's weight and capacity, and its
//! closed/locked state -- none of which the passive stream provides. A
//! snapshot is ~150 items.
//!
//! `<i>` here is an item row, not italics: see `super::markup::is_markup`.

use super::text;
use crate::frame::Frame;
use crate::parser::inner::{children, open_tag};

/// Assemble an `<inventoryManager>` and the `<i>` rows in its body.
///
/// `<continuation>` rows are separated out: they are cursors saying the
/// snapshot is truncated, not items. None have been seen yet, but treating
/// one as an item would put a cursor in the inventory tree.
///
/// With it, each `<i>` row that cannot be placed in the tree, as it came.
pub(super) fn inventory_manager(tag: &str) -> (Frame, Vec<String>) {
    let mut items = Vec::new();
    let mut unplaced = Vec::new();
    for child in children(tag, "i") {
        match inventory_item(&child) {
            Some(item) => items.push(item),
            None => unplaced.push(child),
        }
    }
    let continuations = children(tag, "continuation")
        .iter()
        .map(|child| crate::frame::Continuation {
            root: text::attribute(child, "root").unwrap_or_default(),
            last: text::attribute(child, "last").unwrap_or_default(),
        })
        .collect();
    // The envelope's OWN attributes, read from its open tag only. Read from
    // the whole string, a `<continuation root='777'/>` child would supply
    // `root` to an envelope that sent none. See `open_tag`.
    let envelope = open_tag(tag);
    let manager = Frame::InventoryManager(crate::frame::InventoryResponse {
        token: text::attribute(envelope, "id").unwrap_or_default(),
        room: text::attribute(envelope, "room").unwrap_or_default(),
        root: text::attribute(envelope, "root"),
        after: text::attribute(envelope, "after"),
        state: text::attribute(envelope, "state"),
        items,
        continuations,
    });
    (manager, unplaced)
}

/// One `<i>` item row.
///
/// `None` only when `id` or `loc` is missing: an item that cannot be anchored
/// in the tree. Lenient everywhere else -- a malformed field degrades to a
/// default rather than losing the item.
fn inventory_item(tag: &str) -> Option<crate::frame::InventoryItem> {
    let id = text::attribute(tag, "id")?;
    let loc = text::attribute(tag, "loc")?;
    // The bare `room` has no parent to split from; everything else is
    // `relation,parent`.
    let (relation, parent) = if loc == "room" {
        ("room".to_owned(), "room".to_owned())
    } else {
        let (rel, parent) = loc.split_once(',')?;
        (rel.trim().to_owned(), parent.trim().to_owned())
    };
    let (article, adjective, noun) = split_name(&text::attribute(tag, "name").unwrap_or_default());
    let name = [article.as_str(), adjective.as_str(), noun.as_str()]
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ");
    Some(crate::frame::InventoryItem {
        id,
        relation,
        parent,
        name,
        article,
        adjective,
        noun,
        // `$_` brackets the emphasised span in a long description; the
        // markers are display syntax, not part of the text.
        long: text::attribute(tag, "long")
            .map(|l| l.replace("$_", "").trim().to_owned())
            .filter(|l| !l.is_empty()),
        weight: num(tag, "weight"),
        encum: num(tag, "encum"),
        in_max: num(tag, "in_max"),
        on_max: num(tag, "on_max"),
        in_encum: num(tag, "in_encum"),
        in_selector: text::attribute(tag, "in_selector").filter(|s| !s.is_empty()),
        locker: text::attribute(tag, "locker").as_deref() == Some("1"),
        familyvault: text::attribute(tag, "familyvault").as_deref() == Some("1"),
        flags: text::attribute(tag, "flags")
            .map(|f| {
                f.split(',')
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default(),
        other: super::inner::unread(
            tag,
            &[
                "id",
                "loc",
                "name",
                "long",
                "weight",
                "encum",
                "in_max",
                "on_max",
                "in_encum",
                "in_selector",
                "locker",
                "familyvault",
                "flags",
            ],
        ),
    })
}

/// One numeric attribute, absent or unparsable becoming `None`.
fn num<T: std::str::FromStr>(tag: &str, attr: &str) -> Option<T> {
    text::attribute(tag, attr).and_then(|v| v.trim().parse().ok())
}

/// Split `name="article,adjective,noun"`, any of which may be empty.
///
/// A value that does not split into three keeps the whole string as the noun.
/// Losing the item would be worse than an odd noun.
fn split_name(raw: &str) -> (String, String, String) {
    match raw.splitn(3, ',').collect::<Vec<_>>()[..] {
        [a, adj, n] => (
            a.trim().to_owned(),
            adj.trim().to_owned(),
            n.trim().to_owned(),
        ),
        _ => (String::new(), String::new(), raw.trim().to_owned()),
    }
}
