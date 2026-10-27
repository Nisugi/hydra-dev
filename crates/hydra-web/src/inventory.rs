//! The inventory on the page: the whole tree the game's inventory manager
//! gave (`.inventory`), as the window's Inventory panel shows it, each
//! item with what can be done with it. What an act sends is made here
//! ([`hydra_ui::inventory::Act`]), never by the page.

use hydra_model::GameState;
use hydra_model::state::inventory_snapshot::InventorySnapshot;
use hydra_protocol::InventoryItem;
use hydra_ui::RunLink;
use hydra_ui::inventory::{
    Act, FILLING, Group, NEARLY_FULL, Tab, container, filled, left_room, locked, pounds, roots,
    shut, summary, weight_within,
};
use hydra_ui::theme::Token;
use serde::Serialize;

use crate::wire::Run;

/// The inventory as the page shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct InventoryOut {
    /// How many items and pounds, or why the tree is not whole.
    pub summary: String,
    /// The tree was ever given.
    pub known: bool,
    /// The character has left the room the tree was taken in: its room's
    /// items are not shown.
    pub room_left: bool,
    /// The roots, by group, in the order shown.
    pub groups: Vec<GroupOut>,
    /// Every item, each after what holds it.
    pub items: Vec<ItemOut>,
    /// The item inspected, when one was.
    pub item: Option<DetailOut>,
}

/// A group of roots.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct GroupOut {
    /// Its heading.
    pub heading: &'static str,
    /// Its tab: `containers`, `worn` or `room`.
    pub tab: &'static str,
    /// Its roots' ids.
    pub ids: Vec<String>,
}

/// An item.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ItemOut {
    /// Its id.
    pub id: String,
    /// What holds it: an item's id, `player` or `room`.
    pub parent: String,
    /// Its noun, which the focused list sorts by.
    pub noun: String,
    /// Its name, a link to it, coloured as a container or one shut.
    pub name: Run,
    /// It holds things, or can.
    pub container: bool,
    /// The game says it is locked.
    pub locked: bool,
    /// A container's count, `[3 of 10]`.
    pub count: Option<String>,
    /// A container's pounds against its capacity, or an item's own.
    pub pounds: String,
    /// How full a container is: `filling` or `full`, when it is.
    pub fill: Option<&'static str>,
    /// Everything within a container, all the way down: how many, and
    /// their pounds.
    pub within: Option<(usize, i32)>,
    /// What its menu offers.
    pub acts: Vec<ActOut>,
}

/// A menu entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ActOut {
    /// The act's name, which the page asks it by.
    pub act: &'static str,
    /// What the entry says.
    pub label: &'static str,
}

/// An item's detail, each section under its command.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DetailOut {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Each section, `(command, text)`; none until the game answers.
    pub sections: Option<Vec<(String, String)>>,
}

/// The tab's name on the wire.
const fn tab_name(tab: Tab) -> &'static str {
    match tab {
        Tab::Containers => "containers",
        Tab::Worn => "worn",
        Tab::Room => "room",
        Tab::Item => "item",
    }
}

/// `state`'s inventory as the page shows it; `own`, its menus offered;
/// `inspected`, the item whose detail is shown.
#[must_use]
pub fn inventory(state: &GameState, own: bool, inspected: Option<&str>) -> InventoryOut {
    let snapshot = &state.inventory_snapshot;
    let roots = roots(snapshot);
    let groups = Group::ALL
        .into_iter()
        .filter_map(|group| {
            let ids: Vec<String> = roots
                .iter()
                .filter(|(of, _)| *of == group)
                .map(|(_, item)| item.id.clone())
                .collect();
            (!ids.is_empty()).then(|| GroupOut {
                heading: group.heading(),
                tab: tab_name(group.tab()),
                ids,
            })
        })
        .collect();
    let mut items = Vec::new();
    for (_, root) in &roots {
        add(snapshot, root, own, &mut items);
    }
    let item = inspected.map(|id| DetailOut {
        id: id.to_owned(),
        name: snapshot
            .get(id)
            .map_or_else(|| id.to_owned(), |item| item.name.clone()),
        sections: snapshot.details(id).map(|sections| {
            sections
                .iter()
                .filter(|section| !section.text.trim().is_empty())
                .map(|section| (section.command.clone(), section.text.trim().to_owned()))
                .collect()
        }),
    });
    InventoryOut {
        summary: summary(snapshot),
        known: snapshot.is_known(),
        room_left: left_room(state),
        groups,
        items,
        item,
    }
}

/// `item`, then all it holds, onto `items`.
fn add(snapshot: &InventorySnapshot, item: &InventoryItem, own: bool, items: &mut Vec<ItemOut>) {
    let holds: Vec<&InventoryItem> = snapshot.contents_of(&item.id).collect();
    let is_container = container(snapshot, item);
    let is_shut = shut(snapshot, item);
    let token = match (is_container, is_shut) {
        (true, true) => Token::Shut,
        (true, false) => Token::Container,
        _ => Token::Object,
    };
    let name = Run {
        text: item.name.clone(),
        token: Some(token.name()),
        color: None,
        named: None,
        background: None,
        bold: false,
        mono: false,
        prompt: false,
        link: Some(RunLink::Object {
            exist: item.id.clone(),
            noun: item.noun.clone(),
            coord: None,
        }),
    };
    let (count, pounds, fill, within) = if is_container {
        let (count, pounds, share) = filled(snapshot, item, &holds);
        let count = if locked(item) {
            "locked".to_owned()
        } else {
            count
        };
        let fill = match share {
            Some(share) if share >= NEARLY_FULL => Some("full"),
            Some(share) if share >= FILLING => Some("filling"),
            _ => None,
        };
        let mut all = Vec::new();
        hydra_ui::inventory::gather(snapshot, &item.id, &mut all);
        let within = (all.len(), weight_within(snapshot, &item.id));
        (Some(count), pounds, fill, Some(within))
    } else {
        (None, self::pounds(item), None, None)
    };
    let acts = if own {
        Act::offered(item, (is_container, is_shut))
            .into_iter()
            .map(|act| ActOut {
                act: act.name(),
                label: act.label(),
            })
            .collect()
    } else {
        Vec::new()
    };
    items.push(ItemOut {
        id: item.id.clone(),
        parent: item.parent.clone(),
        noun: item.noun.clone(),
        name,
        container: is_container,
        locked: locked(item),
        count,
        pounds,
        fill,
        within,
        acts,
    });
    for inside in holds {
        add(snapshot, inside, own, items);
    }
}

/// The act called `act` on the item `id` of `snapshot`, when its menu
/// offers it.
#[must_use]
pub fn offered(snapshot: &InventorySnapshot, id: &str, act: &str) -> Option<Act> {
    let item = snapshot.get(id)?;
    let act = Act::named(act)?;
    Act::offered(item, (container(snapshot, item), shut(snapshot, item)))
        .contains(&act)
        .then_some(act)
}

#[cfg(test)]
mod tests {
    use hydra_protocol::Parser;

    use super::*;

    const TREE: &str = concat!(
        r"<inventoryManager id='hy1' room='7'>",
        r#"<i id='706' loc='worn,player' name="a nacreous,plumille,cloak" weight='4' in_max='200'/>"#,
        r#"<i id='760' loc='in,706' name="a,leather,pouch" weight='1'/>"#,
        r#"<i id='759' loc='in,760' name="a,gold,ring" weight='5'/>"#,
        r#"<i id='800' loc='righthand,player' name="a,steel,broadsword" weight='8'/>"#,
        r"</inventoryManager>",
    );

    /// Each item comes after what holds it, a container saying how full it
    /// is and what is within it; only an act its menu offers is done.
    #[test]
    fn the_tree_comes_in_order_with_its_acts() {
        let mut state = GameState::default();
        for frame in Parser::new().parse_line(TREE) {
            state.apply(&frame);
        }
        let out = inventory(&state, true, Some("800"));
        let ids: Vec<&str> = out.items.iter().map(|item| item.id.as_str()).collect();
        let at = |id| ids.iter().position(|have| *have == id).expect(id);
        assert!(at("706") < at("760") && at("760") < at("759"), "{ids:?}");
        let cloak = &out.items[at("706")];
        assert_eq!(cloak.count.as_deref(), Some("[1]"));
        assert_eq!(cloak.within, Some((2, 6)));
        assert_eq!(cloak.name.token, Some("container"));
        assert_eq!(out.groups[0].heading, "Hands");
        assert_eq!(
            out.item.as_ref().map(|item| item.name.as_str()),
            Some("a steel broadsword")
        );
        assert!(out.item.is_some_and(|item| item.sections.is_none()));
        let snapshot = &state.inventory_snapshot;
        assert_eq!(offered(snapshot, "800", "right"), Some(Act::ToRight));
        assert_eq!(offered(snapshot, "800", "open"), None, "not a container");
        assert_eq!(offered(snapshot, "999", "look"), None, "no such item");
        assert!(inventory(&state, false, None).items[0].acts.is_empty());
    }
}
