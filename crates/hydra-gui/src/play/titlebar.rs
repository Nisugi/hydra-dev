//! The play window's title bar: Hydra's own in place of the system's, when
//! the player asks, with what it shows chosen on its page.
//!
//! The top bar is the title bar. With the system's frame kept it sits
//! under the system's title bar; as Hydra's own, the system frame goes and
//! the bar is the window's title: dragged to move the window, double-
//! clicked to maximize it, the minimize, maximize and close buttons at its
//! right end, the window's edges dragged to resize it.
//!
//! The bar has three sides, left, centre and right, and each holds a row
//! of **items** in order: the character, its profession, how it is
//! connected, the room's title and number, each of the menus and switches,
//! and any **game value** the model can work out by name
//! (`GameState::evaluate`), shown as its name and its number. The page
//! shows each side as a row of pickers, one an item, and one more to add
//! (`crate::titlebar_page`).

use hydra_ui::settings::{Page, Row, RowKind, Value};
use serde::{Deserialize, Serialize};

/// The page's id, among the widgets' pages, which the menu sends to the
/// window.
pub(crate) const PAGE: &str = "widget:titlebar";

/// What a game value's key begins with: `value:Stats.level`.
pub(crate) const VALUE: &str = "value:";

/// A thing the bar can show.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Item {
    /// The character's name.
    Character,
    /// Its profession.
    Profession,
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
    /// The Menu the hub has too: the editors, Settings, the tools.
    Menu,
    Settings,
    /// The − and + buttons that step the zoom.
    Zoom,
    /// An icon opening or shutting the top drawer, lit while it is open.
    TopDrawer,
    /// The bottom drawer's icon.
    BottomDrawer,
    /// The left drawer's icon.
    LeftDrawer,
    /// The right drawer's icon.
    RightDrawer,
    /// A value the model works out by name, shown as the name and its
    /// number: `Stats.level 100`.
    Value(String),
}

impl Item {
    /// Every fixed item, in the order a picker lists them.
    pub(crate) const FIXED: [Item; 18] = [
        Item::Character,
        Item::Profession,
        Item::Connection,
        Item::Room,
        Item::Number,
        Item::Lock,
        Item::Arrange,
        Item::Drawers,
        Item::Layout,
        Item::Keys,
        Item::Log,
        Item::Menu,
        Item::Settings,
        Item::Zoom,
        Item::TopDrawer,
        Item::BottomDrawer,
        Item::LeftDrawer,
        Item::RightDrawer,
    ];

    /// Its key on the page and in a change: a word, or `value:<name>`.
    pub(crate) fn key(&self) -> String {
        match self {
            Item::Character => "character".to_owned(),
            Item::Profession => "profession".to_owned(),
            Item::Connection => "connection".to_owned(),
            Item::Room => "room".to_owned(),
            Item::Number => "number".to_owned(),
            Item::Lock => "lock".to_owned(),
            Item::Arrange => "arrange".to_owned(),
            Item::Drawers => "drawers".to_owned(),
            Item::Layout => "layout".to_owned(),
            Item::Keys => "keys".to_owned(),
            Item::Log => "log".to_owned(),
            Item::Menu => "menu".to_owned(),
            Item::Settings => "settings".to_owned(),
            Item::Zoom => "zoom".to_owned(),
            Item::TopDrawer => "top_drawer".to_owned(),
            Item::BottomDrawer => "bottom_drawer".to_owned(),
            Item::LeftDrawer => "left_drawer".to_owned(),
            Item::RightDrawer => "right_drawer".to_owned(),
            Item::Value(name) => format!("{VALUE}{name}"),
        }
    }

    /// The item `key` names; none for a word that is not one.
    pub(crate) fn of_key(key: &str) -> Option<Item> {
        let key = key.trim();
        if let Some(name) = key.strip_prefix(VALUE) {
            let name = name.trim();
            return (!name.is_empty()).then(|| Item::Value(name.to_owned()));
        }
        Item::FIXED.into_iter().find(|item| item.key() == key)
    }

    /// What a player calls it.
    pub(crate) fn label(&self) -> String {
        match self {
            Item::Character => "Character".to_owned(),
            Item::Profession => "Profession".to_owned(),
            Item::Connection => "Connection".to_owned(),
            Item::Room => "Room title".to_owned(),
            Item::Number => "Room number".to_owned(),
            Item::Lock => "Lock".to_owned(),
            Item::Arrange => "Arrange".to_owned(),
            Item::Drawers => "Drawers menu".to_owned(),
            Item::Layout => "Layout menu".to_owned(),
            Item::Keys => "Keys menu".to_owned(),
            Item::Log => "Log".to_owned(),
            Item::Menu => "Menu".to_owned(),
            Item::Settings => "Settings".to_owned(),
            Item::Zoom => "Zoom − and +".to_owned(),
            Item::TopDrawer => "Top drawer icon".to_owned(),
            Item::BottomDrawer => "Bottom drawer icon".to_owned(),
            Item::LeftDrawer => "Left drawer icon".to_owned(),
            Item::RightDrawer => "Right drawer icon".to_owned(),
            Item::Value(name) => name.clone(),
        }
    }

    /// The drawer it opens and shuts, when it is a drawer's icon.
    pub(crate) fn drawer(&self) -> Option<crate::layout::Zone> {
        use crate::layout::Zone;
        Some(match self {
            Item::TopDrawer => Zone::Top,
            Item::BottomDrawer => Zone::Bottom,
            Item::LeftDrawer => Zone::Left,
            Item::RightDrawer => Zone::Right,
            _ => return None,
        })
    }
}

/// A side of the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Left,
    Center,
    Right,
}

impl Side {
    pub(crate) const ALL: [Side; 3] = [Side::Left, Side::Center, Side::Right];

    /// Its key on the page.
    pub(crate) const fn key(self) -> &'static str {
        match self {
            Side::Left => "left",
            Side::Center => "center",
            Side::Right => "right",
        }
    }

    /// What a player calls it.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Side::Left => "Left",
            Side::Center => "Centre",
            Side::Right => "Right",
        }
    }

    /// The side `key` names.
    pub(crate) fn of_key(key: &str) -> Option<Side> {
        Side::ALL.into_iter().find(|side| side.key() == key)
    }
}

/// What the title bar shows, kept with the layout; read as [`Written`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Written")]
pub(crate) struct TitleBar {
    /// Hydra's own title bar in place of the system's.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(crate) own: bool,
    /// The left side's items, in order.
    pub(crate) left: Vec<Item>,
    /// The centre's items, in order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) center: Vec<Item>,
    /// The right side's items, in order, before the window's own buttons.
    pub(crate) right: Vec<Item>,
    /// The Menu was put on the bar: at first, or once into a bar kept
    /// before the Menu was one of its items. Taken off after, it stays off.
    menu: bool,
}

/// A title bar as a layout file holds it, which may be from before the
/// Menu was one of its items.
#[derive(Deserialize)]
struct Written {
    #[serde(default)]
    own: bool,
    #[serde(default = "left_at_first")]
    left: Vec<Item>,
    #[serde(default)]
    center: Vec<Item>,
    #[serde(default = "right_at_first")]
    right: Vec<Item>,
    #[serde(default)]
    menu: bool,
}

impl From<Written> for TitleBar {
    /// The bar as written; one kept before the Menu was an item gains it,
    /// before *Settings* on the right, unless a side holds it already.
    fn from(written: Written) -> Self {
        let mut bar = TitleBar {
            own: written.own,
            left: written.left,
            center: written.center,
            right: written.right,
            menu: true,
        };
        let shown = Side::ALL
            .into_iter()
            .any(|side| bar.on(side).contains(&Item::Menu));
        if !written.menu && !shown {
            let at = bar
                .right
                .iter()
                .position(|item| *item == Item::Settings)
                .unwrap_or(bar.right.len());
            bar.right.insert(at, Item::Menu);
        }
        bar
    }
}

/// The left side as it starts: the character and its connection. The
/// system's title bar names the room already; Hydra's own adds it.
fn left_at_first() -> Vec<Item> {
    vec![Item::Character, Item::Connection]
}

/// The right side as it starts: the Menu, which holds every menu and
/// switch the bar could, and the zoom, which the Menu does not. Any of the
/// rest is added back on the *Window* page.
fn right_at_first() -> Vec<Item> {
    vec![Item::Menu, Item::Zoom]
}

impl Default for TitleBar {
    fn default() -> Self {
        Self {
            own: false,
            left: left_at_first(),
            center: Vec::new(),
            right: right_at_first(),
            menu: true,
        }
    }
}

/// The page's key for the switch.
pub(crate) const OWN: &str = "own";

/// Whether `key` is one of the title bar's own rows -- the switch, or a
/// side -- which its page draws as pickers, apart from the *Window* page's
/// other rows.
pub(crate) fn is_bar_key(key: &str) -> bool {
    key == OWN || Side::of_key(key).is_some()
}

/// Items as a page's value or a change writes them: one key a line.
pub(crate) fn written(items: &[Item]) -> String {
    items.iter().map(Item::key).collect::<Vec<_>>().join("\n")
}

/// The items `written` names, one key a line; a line naming none is an
/// error.
pub(crate) fn read(written: &str) -> Result<Vec<Item>, String> {
    written
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| {
            Item::of_key(line).ok_or_else(|| format!("`{line}` is not a thing the bar shows."))
        })
        .collect()
}

impl TitleBar {
    /// The items on `side`, in order.
    pub(crate) fn on(&self, side: Side) -> &[Item] {
        match side {
            Side::Left => &self.left,
            Side::Center => &self.center,
            Side::Right => &self.right,
        }
    }

    fn on_mut(&mut self, side: Side) -> &mut Vec<Item> {
        match side {
            Side::Left => &mut self.left,
            Side::Center => &mut self.center,
            Side::Right => &mut self.right,
        }
    }

    /// Its page, the play window's *Window* page: the switch, then each
    /// side's items; the window's arranging rows go under them.
    pub(crate) fn page(&self, file: String) -> Page {
        let default = TitleBar::default();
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
            needs: None,
        }];
        for side in Side::ALL {
            rows.push(Row {
                key: side.key().to_owned(),
                label: side.label().to_owned(),
                help: format!(
                    "What the bar's {} shows, in order.",
                    side.label().to_lowercase()
                ),
                kind: RowKind::Words,
                value: Value::Text(written(self.on(side))),
                here: self.on(side) != default.on(side),
                from: None,
                needs: None,
            });
        }
        Page {
            id: PAGE.to_owned(),
            title: "Window".to_owned(),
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
                // number join the left, unless the player chose the left.
                if self.left == left_at_first() {
                    self.left.extend([Item::Room, Item::Number]);
                }
                return Ok("The window wears Hydra's own title bar.".to_owned());
            }
            return Ok("The window wears the system's title bar.".to_owned());
        }
        let side =
            Side::of_key(key).ok_or_else(|| format!("The title bar has no setting {key}."))?;
        *self.on_mut(side) = match to {
            None => TitleBar::default().on(side).to_vec(),
            Some(written) => read(written)?,
        };
        let items = self.on(side);
        Ok(if items.is_empty() {
            format!("The bar's {} shows nothing.", side.label().to_lowercase())
        } else {
            format!(
                "The bar's {} shows {}.",
                side.label().to_lowercase(),
                items.iter().map(Item::label).collect::<Vec<_>>().join(", ")
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A side is set as its keys, one a line, a game value among them;
    /// put back, it is its own again; a word that is nothing is refused.
    #[test]
    fn a_side_is_its_keys_in_order() {
        let mut bar = TitleBar::default();
        assert_eq!(bar.on(Side::Left), [Item::Character, Item::Connection]);
        assert_eq!(
            bar.on(Side::Right),
            [Item::Menu, Item::Zoom],
            "the Menu and the zoom alone"
        );
        bar.set("center", Some("room\nvalue:Stats.level\nnumber"))
            .expect("set");
        assert_eq!(
            bar.on(Side::Center),
            [
                Item::Room,
                Item::Value("Stats.level".to_owned()),
                Item::Number
            ]
        );
        assert!(bar.set("left", Some("weather")).is_err());
        assert!(bar.set("middle", Some("room")).is_err());
        bar.set("right", Some("")).expect("none");
        assert!(bar.on(Side::Right).is_empty());
        bar.set("right", None).expect("back");
        bar.set("center", None).expect("back");
        assert_eq!(bar, TitleBar::default());
        let page = bar.page(String::new());
        assert_eq!(page.id, PAGE);
        assert_eq!(
            page.rows[1].value,
            Value::Text("character\nconnection".to_owned())
        );
    }

    /// Switched on, Hydra's own bar names the room too, unless the player
    /// chose the left already.
    #[test]
    fn its_own_bar_shows_the_room() {
        let mut bar = TitleBar::default();
        bar.set("own", Some("on")).expect("on");
        assert!(bar.own);
        assert_eq!(
            bar.on(Side::Left),
            [Item::Character, Item::Connection, Item::Room, Item::Number]
        );
        let mut chosen = TitleBar::default();
        chosen.set("left", Some("profession")).expect("set");
        chosen.set("own", Some("on")).expect("on");
        assert_eq!(
            chosen.on(Side::Left),
            [Item::Profession],
            "a choice is kept"
        );
    }

    /// A layout kept before the title bar had a page reads with the bar
    /// as it was; a bar written reads back whole.
    #[test]
    fn an_old_file_reads_as_the_default() {
        let bar: TitleBar = serde_json::from_str("{}").expect("read");
        assert_eq!(bar, TitleBar::default());
        let mut bar = TitleBar::default();
        bar.center.push(Item::Value("Society.rank".to_owned()));
        let text = serde_json::to_string(&bar).expect("written");
        let back: TitleBar = serde_json::from_str(&text).expect("read");
        assert_eq!(back, bar);
    }

    /// A bar kept before the Menu was an item gains it once, before
    /// Settings; taken off and kept, it stays off. One that shows it
    /// already is left as it is.
    #[test]
    fn an_old_bar_gains_the_menu_once() {
        let old = r#"{"left":["character"],"right":["lock","settings","zoom"]}"#;
        let mut bar: TitleBar = serde_json::from_str(old).expect("read");
        assert_eq!(
            bar.on(Side::Right),
            [Item::Lock, Item::Menu, Item::Settings, Item::Zoom]
        );
        bar.set("right", Some("lock\nsettings")).expect("set");
        let text = serde_json::to_string(&bar).expect("written");
        let back: TitleBar = serde_json::from_str(&text).expect("read");
        assert_eq!(back.on(Side::Right), [Item::Lock, Item::Settings]);
        let moved = r#"{"left":["menu"],"right":["log"]}"#;
        let bar: TitleBar = serde_json::from_str(moved).expect("read");
        assert_eq!(bar.on(Side::Right), [Item::Log]);
        assert_eq!(bar.on(Side::Left), [Item::Menu]);
    }
}
