//! The inventory before a logout and after the login, walked together.
//!
//! A relog gives everything carried a new id, but nothing moves: each
//! container still holds the same things in the same order. So the two
//! inventories are walked side by side, container by container, and an item
//! with the same name in the same place in both is the same item, its old
//! id now its new one. Two identical gems in one bag map to each other in
//! order, which is right because they are the same to every report. An item
//! in one inventory and not the other, dropped or picked up between the two,
//! is left unmatched.
//!
//! The inventory is the game's whole-inventory answer (`_inventory
//! manager`), asked quietly at login and again before a quit, each item
//! with its container; the model folds the answer in, and this crate keeps
//! what was carried in the ledger until the next login.

use hydra_protocol::InventoryItem;

/// One item as an inventory lists it: where it is and what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Carried {
    /// The game's id for it, this session.
    pub exist: String,
    /// What holds it: a container's name, or the character's own hands or
    /// body. Compared as given, so both inventories must name places the
    /// same way.
    pub place: String,
    /// Its name, as the game shows it.
    pub name: String,
}

/// The game's inventory answer as carried things, in the game's order: an
/// item's place is its container's name, or how it sits on the body
/// (`worn`) when the body holds it.
#[must_use]
pub fn carried(items: &[InventoryItem]) -> Vec<Carried> {
    items
        .iter()
        .map(|item| Carried {
            exist: item.id.clone(),
            place: if item.parent == "player" {
                item.relation.clone()
            } else {
                items
                    .iter()
                    .find(|holder| holder.id == item.parent)
                    .map_or_else(|| item.parent.clone(), |holder| holder.name.clone())
            },
            name: item.name.clone(),
        })
        .collect()
}

/// Each item of `before` matched to one of `after`, as `(old id, new id)`,
/// in `before`'s order. Within a place, items of one name are matched in
/// the order given; one left over on either side is unmatched.
#[must_use]
pub fn walk(before: &[Carried], after: &[Carried]) -> Vec<(String, String)> {
    let mut taken = vec![false; after.len()];
    let mut pairs = Vec::new();
    for old in before {
        let found = after
            .iter()
            .enumerate()
            .position(|(at, new)| !taken[at] && new.place == old.place && new.name == old.name);
        if let Some(at) = found {
            taken[at] = true;
            pairs.push((old.exist.clone(), after[at].exist.clone()));
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_s_items_take_their_container_s_name_as_their_place() {
        let answer = [
            InventoryItem {
                id: "706".to_owned(),
                relation: "worn".to_owned(),
                parent: "player".to_owned(),
                name: "a nacreous plumille cloak".to_owned(),
                ..InventoryItem::default()
            },
            InventoryItem {
                id: "758".to_owned(),
                relation: "in".to_owned(),
                parent: "706".to_owned(),
                name: "a sapphire-set platinum crown".to_owned(),
                ..InventoryItem::default()
            },
        ];
        assert_eq!(
            super::carried(&answer),
            vec![
                carried("706", "worn", "a nacreous plumille cloak"),
                carried(
                    "758",
                    "a nacreous plumille cloak",
                    "a sapphire-set platinum crown"
                ),
            ]
        );
    }

    fn carried(exist: &str, place: &str, name: &str) -> Carried {
        Carried {
            exist: exist.to_owned(),
            place: place.to_owned(),
            name: name.to_owned(),
        }
    }

    #[test]
    fn the_same_things_in_the_same_places_pair_up_in_order() {
        let before = [
            carried("1", "cloak", "white starstone wand"),
            carried("2", "cloak", "uncut diamond"),
            carried("3", "cloak", "uncut diamond"),
            carried("4", "right hand", "glowbark long bow"),
            carried("5", "cloak", "dropped later"),
        ];
        let after = [
            carried("11", "cloak", "white starstone wand"),
            carried("12", "cloak", "uncut diamond"),
            carried("13", "cloak", "uncut diamond"),
            carried("14", "right hand", "glowbark long bow"),
            carried("15", "cloak", "picked up later"),
        ];
        assert_eq!(
            walk(&before, &after),
            vec![
                ("1".to_owned(), "11".to_owned()),
                ("2".to_owned(), "12".to_owned()),
                ("3".to_owned(), "13".to_owned()),
                ("4".to_owned(), "14".to_owned()),
            ]
        );
    }

    #[test]
    fn a_name_in_another_place_is_not_the_same_item() {
        let before = [carried("1", "cloak", "uncut diamond")];
        let after = [carried("11", "sack", "uncut diamond")];
        assert!(walk(&before, &after).is_empty());
    }
}
