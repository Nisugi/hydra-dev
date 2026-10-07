//! The play window's title bar: Hydra's own in place of the system's, when
//! the player asks, with what it shows chosen on its page.
//!
//! The top bar is the title bar. With the system's frame kept it sits
//! under the system's title bar; as Hydra's own, the system frame goes and
//! the bar is the window's title: dragged to move the window, double-
//! clicked to maximize it, the minimize, maximize and close buttons at its
//! right end, the window's edges dragged to resize it.
//!
//! Each thing the bar can show -- the character, how it is connected, the
//! room's title and number, each of the menus and switches -- has a
//! **place**: hidden, or on the left or the right, and an order among the
//! things on its side. The page shows that for each, so what to pick is in
//! front of the player, never a word to know.

use std::collections::BTreeMap;

use hydra_ui::settings::{Page, Row, RowKind, Value};
use serde::{Deserialize, Serialize};

/// The page's id, among the widgets' pages, which the menu sends to the
/// window.
pub(crate) const PAGE: &str = "widget:titlebar";

/// A thing the bar can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Item {
    /// The character's name.
    Character,
    /// How it is connected.
    Connection,
    /// The room's title.
    Room,
    /// The game's number for the room.
    Number,
    Lock,
    Arrange,
    Drawers,
    Layout,
    Keys,
    Log,
    Settings,
}

impl Item {
    /// Every item, in the order the page lists them.
    pub(crate) const ALL: [Item; 11] = [
        Item::Character,
        Item::Connection,
        Item::Room,
        Item::Number,
        Item::Lock,
        Item::Arrange,
        Item::Drawers,
        Item::Layout,
        Item::Keys,
        Item::Log,
        Item::Settings,
    ];

    /// Its key on the page, and in the file.
    const fn key(self) -> &'static str {
        match self {
            Item::Character => "character",
            Item::Connection => "connection",
            Item::Room => "room",
            Item::Number => "number",
            Item::Lock => "lock",
            Item::Arrange => "arrange",
            Item::Drawers => "drawers",
            Item::Layout => "layout",
            Item::Keys => "keys",
            Item::Log => "log",
            Item::Settings => "settings",
        }
    }

    /// What a player calls it.
    const fn label(self) -> &'static str {
        match self {
            Item::Character => "Character",
            Item::Connection => "Connection",
            Item::Room => "Room title",
            Item::Number => "Room number",
            Item::Lock => "Lock",
            Item::Arrange => "Arrange",
            Item::Drawers => "Drawers menu",
            Item::Layout => "Layout menu",
            Item::Keys => "Keys menu",
            Item::Log => "Log",
            Item::Settings => "Settings",
        }
    }

    /// A line of what it is.
    const fn help(self) -> &'static str {
        match self {
            Item::Character => "The character's name.",
            Item::Connection => "Connected, logging in, or how the connection ended.",
            Item::Room => "The room's title, as the game names it.",
            Item::Number => "The game's number for the room.",
            Item::Lock => "The switch that keeps every window where it is.",
            Item::Arrange => "The switch for moving and resizing widgets.",
            Item::Drawers => "The menu that opens and shuts the drawers.",
            Item::Layout => "The menu of the grid, adding widgets and laying out afresh.",
            Item::Keys => "The menu of the keybinds.",
            Item::Log => "The button that opens the character's log.",
            Item::Settings => "The button that opens this settings menu.",
        }
    }

    /// Where it sits unless the player chose: the words to the left, the
    /// menus and switches to the right, the room's title and number
    /// hidden while the system's title bar names the window.
    const fn default_place(self) -> Place {
        match self {
            Item::Character => Place::new(Side::Left, 1),
            Item::Connection => Place::new(Side::Left, 2),
            Item::Room => Place::new(Side::Hidden, 3),
            Item::Number => Place::new(Side::Hidden, 4),
            Item::Lock => Place::new(Side::Right, 1),
            Item::Arrange => Place::new(Side::Right, 2),
            Item::Drawers => Place::new(Side::Right, 3),
            Item::Layout => Place::new(Side::Right, 4),
            Item::Keys => Place::new(Side::Right, 5),
            Item::Log => Place::new(Side::Right, 6),
            Item::Settings => Place::new(Side::Right, 7),
        }
    }

    fn of_key(key: &str) -> Option<Item> {
        Item::ALL.into_iter().find(|item| item.key() == key)
    }
}

/// Which side of the bar an item is on, or neither.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Side {
    Hidden,
    Left,
    Right,
}

impl Side {
    const fn key(self) -> &'static str {
        match self {
            Side::Hidden => "hidden",
            Side::Left => "left",
            Side::Right => "right",
        }
    }

    fn of_key(key: &str) -> Option<Side> {
        [Side::Hidden, Side::Left, Side::Right]
            .into_iter()
            .find(|side| side.key() == key)
    }
}

/// Where an item sits: its side, and its order among its side's items,
/// read left to right, 1 first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Place {
    pub(crate) side: Side,
    pub(crate) order: u8,
}

impl Place {
    const fn new(side: Side, order: u8) -> Self {
        Self { side, order }
    }
}

/// What the title bar shows, kept with the layout.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TitleBar {
    /// Hydra's own title bar in place of the system's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) own: bool,
    /// Where each item sits, when the player chose; the rest sit where
    /// their kind does.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) places: BTreeMap<Item, Place>,
}

/// The page's key for the switch.
const OWN: &str = "own";
/// What follows an item's key for its order row.
const ORDER: &str = "_order";

impl TitleBar {
    /// Where `item` sits.
    pub(crate) fn place(&self, item: Item) -> Place {
        self.places
            .get(&item)
            .copied()
            .unwrap_or_else(|| item.default_place())
    }

    /// The items on `side`, in their order, left to right. Two at one
    /// order: the one the player placed comes first, then by kind.
    pub(crate) fn on(&self, side: Side) -> Vec<Item> {
        let mut items: Vec<(u8, bool, Item)> = Item::ALL
            .into_iter()
            .map(|item| (self.place(item), item))
            .filter(|(place, _)| place.side == side)
            .map(|(place, item)| (place.order, !self.places.contains_key(&item), item))
            .collect();
        items.sort();
        items.into_iter().map(|(_, _, item)| item).collect()
    }

    fn set_place(&mut self, item: Item, place: Place) {
        if place == item.default_place() {
            self.places.remove(&item);
        } else {
            self.places.insert(item, place);
        }
    }

    /// Its page: the switch, then for each item where it sits and its
    /// order.
    pub(crate) fn page(&self, file: String) -> Page {
        let mut rows = vec![Row {
            key: OWN.to_owned(),
            label: "Hydra's own title bar".to_owned(),
            help: "The top bar in place of the system's title bar: drag it to move the \
                   window, double-click it to maximize, with the window's buttons at its \
                   right end; the window's edges resize it. Off, the system's title bar \
                   stays above the top bar."
                .to_owned(),
            kind: RowKind::Toggle,
            value: Value::On(self.own),
            here: self.own,
            from: None,
        }];
        for item in Item::ALL {
            let place = self.place(item);
            let default = item.default_place();
            rows.push(Row {
                key: item.key().to_owned(),
                label: item.label().to_owned(),
                help: format!("{} Hidden, or on the bar's left or right.", item.help()),
                kind: RowKind::Choice(vec![
                    ("hidden".to_owned(), "Hidden".to_owned()),
                    ("left".to_owned(), "Left".to_owned()),
                    ("right".to_owned(), "Right".to_owned()),
                ]),
                value: Value::Text(place.side.key().to_owned()),
                here: place.side != default.side,
                from: None,
            });
            rows.push(Row {
                key: format!("{}{ORDER}", item.key()),
                label: format!("{} order", item.label()),
                help: format!(
                    "Where {} comes among the things on its side, left to right: 1 first.",
                    item.label().to_lowercase()
                ),
                kind: RowKind::Whole { min: 1, max: 20 },
                value: Value::Text(place.order.to_string()),
                here: place.order != default.order,
                from: None,
            });
        }
        Page {
            id: PAGE.to_owned(),
            title: "Title bar".to_owned(),
            file,
            takes: "at once".to_owned(),
            problem: None,
            rows,
        }
    }

    /// Set `key` to `to`, or back to its own. What was done.
    pub(crate) fn set(&mut self, key: &str, to: Option<&str>) -> Result<String, String> {
        if key == OWN {
            self.own = match to.map(str::trim) {
                None | Some("off") => false,
                Some("on") => true,
                Some(other) => return Err(format!("`{other}` is not on or off.")),
            };
            if self.own {
                // Its own bar is the window's title now: the room and its
                // number join the left, unless the player placed them.
                for item in [Item::Room, Item::Number] {
                    if !self.places.contains_key(&item) {
                        let default = item.default_place();
                        self.set_place(item, Place::new(Side::Left, default.order));
                    }
                }
                return Ok("The window wears Hydra's own title bar.".to_owned());
            }
            return Ok("The window wears the system's title bar.".to_owned());
        }
        if let Some(word) = key.strip_suffix(ORDER) {
            let item =
                Item::of_key(word).ok_or_else(|| format!("The title bar has no setting {key}."))?;
            let mut place = self.place(item);
            place.order = match to.map(str::trim) {
                None => item.default_place().order,
                Some(written) => written
                    .parse::<u8>()
                    .ok()
                    .filter(|order| (1..=20).contains(order))
                    .ok_or_else(|| format!("`{written}` is not an order from 1 to 20."))?,
            };
            self.set_place(item, place);
            return Ok(format!(
                "{} comes {} on its side.",
                item.label(),
                nth(place.order)
            ));
        }
        let item =
            Item::of_key(key).ok_or_else(|| format!("The title bar has no setting {key}."))?;
        let mut place = self.place(item);
        place.side = match to.map(str::trim) {
            None => item.default_place().side,
            Some(written) => Side::of_key(written)
                .ok_or_else(|| format!("`{written}` is not hidden, left or right."))?,
        };
        self.set_place(item, place);
        Ok(match place.side {
            Side::Hidden => format!("{} is hidden.", item.label()),
            Side::Left => format!("{} is on the left.", item.label()),
            Side::Right => format!("{} is on the right.", item.label()),
        })
    }
}

/// `1` as `first`, `2` as `second`, the rest as `3rd`.
fn nth(order: u8) -> String {
    match order {
        1 => "first".to_owned(),
        2 => "second".to_owned(),
        3 => "third".to_owned(),
        n => format!("{n}th"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each item sits where its kind does until placed; placed, it is on
    /// its side in its order; put back, it is its kind's again.
    #[test]
    fn items_are_placed_by_side_and_order() {
        let mut bar = TitleBar::default();
        assert_eq!(bar.on(Side::Left), [Item::Character, Item::Connection]);
        assert_eq!(bar.on(Side::Right).len(), 7);
        bar.set("room", Some("left")).expect("set");
        bar.set("room_order", Some("1")).expect("set");
        assert_eq!(
            bar.on(Side::Left),
            [Item::Room, Item::Character, Item::Connection],
            "first by order, then by kind where orders tie"
        );
        bar.set("settings", Some("left")).expect("set");
        assert_eq!(bar.on(Side::Right).len(), 6);
        assert_eq!(bar.on(Side::Left).last(), Some(&Item::Settings));
        bar.set("lock", Some("hidden")).expect("set");
        assert!(!bar.on(Side::Right).contains(&Item::Lock));
        assert!(bar.set("room", Some("middle")).is_err());
        assert!(bar.set("room_order", Some("0")).is_err());
        assert!(bar.set("weather", Some("left")).is_err());
        for key in ["room", "room_order", "settings", "lock"] {
            bar.set(key, None).expect("back");
        }
        assert_eq!(bar, TitleBar::default(), "all its kind's again");
    }

    /// Switched on, Hydra's own bar names the room too, unless the player
    /// placed the room already; the page says where each thing is.
    #[test]
    fn its_own_bar_shows_the_room() {
        let mut bar = TitleBar::default();
        bar.set("own", Some("on")).expect("on");
        assert!(bar.own);
        assert_eq!(
            bar.on(Side::Left),
            [Item::Character, Item::Connection, Item::Room, Item::Number]
        );
        let page = bar.page(String::new());
        assert_eq!(page.id, PAGE);
        assert_eq!(page.rows[0].value, Value::On(true));
        let room = page
            .rows
            .iter()
            .find(|row| row.key == "room")
            .expect("a row");
        assert_eq!(room.value, Value::Text("left".to_owned()));
        assert!(room.here);
        let mut chosen = TitleBar::default();
        chosen.set("room", Some("right")).expect("set");
        chosen.set("own", Some("on")).expect("on");
        assert_eq!(
            chosen.place(Item::Room).side,
            Side::Right,
            "a choice made is kept"
        );
    }

    /// A layout kept before the title bar had a page reads with the bar
    /// as it was.
    #[test]
    fn an_old_file_reads_as_the_default() {
        let bar: TitleBar = serde_json::from_str("{}").expect("read");
        assert_eq!(bar, TitleBar::default());
        let text = serde_json::to_string(&TitleBar {
            own: true,
            places: BTreeMap::from([(Item::Room, Place::new(Side::Right, 2))]),
        })
        .expect("written");
        let back: TitleBar = serde_json::from_str(&text).expect("read");
        assert_eq!(back.place(Item::Room), Place::new(Side::Right, 2));
    }
}
