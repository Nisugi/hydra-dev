//! The inventory as a panel shows it, whatever draws it: where each item
//! the game's inventory manager gave (`.inventory`) falls, how full a
//! container is, and what can be done with an item.

use hydra_model::state::inventory_snapshot::InventorySnapshot;
use hydra_model::{GameState, RoomItem};
use hydra_protocol::InventoryItem;

/// How full a container is, of its weight or its count, to be filling.
pub const FILLING: f32 = 0.7;

/// How full a container is to be nearly full.
pub const NEARLY_FULL: f32 = 0.9;

/// A tab of an inventory panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    /// What is in the hands, the containers worn, what is at the feet and
    /// what is reserved.
    Containers,
    /// What is worn that holds nothing.
    Worn,
    /// The room's containers and what is on the ground.
    Room,
    /// An item's detail.
    Item,
}

/// The groups the roots fall in, by where they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// In the hands.
    Hands,
    /// Worn, and holding things.
    WornContainers,
    /// Worn, holding nothing.
    Worn,
    /// At the character's feet.
    Feet,
    /// In the reserve: what the game keeps aside for the character.
    Reserved,
    /// The room's containers.
    RoomContainers,
    /// On the ground.
    Ground,
}

impl Group {
    /// Every group, in the order they are shown.
    pub const ALL: [Self; 7] = [
        Self::Hands,
        Self::WornContainers,
        Self::Worn,
        Self::Feet,
        Self::Reserved,
        Self::RoomContainers,
        Self::Ground,
    ];

    /// Its heading.
    #[must_use]
    pub const fn heading(self) -> &'static str {
        match self {
            Self::Hands => "Hands",
            Self::WornContainers => "Worn containers",
            Self::Worn => "Worn",
            Self::Feet => "At your feet",
            Self::Reserved => "Reserved",
            Self::RoomContainers => "Room containers",
            Self::Ground => "On the ground",
        }
    }

    /// The tab it is on.
    #[must_use]
    pub const fn tab(self) -> Tab {
        match self {
            Self::Hands | Self::WornContainers | Self::Feet | Self::Reserved => Tab::Containers,
            Self::Worn => Tab::Worn,
            Self::RoomContainers | Self::Ground => Tab::Room,
        }
    }

    /// The group of `item`, a root, a container or not.
    #[must_use]
    pub fn of(item: &InventoryItem, container: bool) -> Self {
        match item.relation.as_str() {
            "righthand" | "lefthand" => Self::Hands,
            "worn" if container => Self::WornContainers,
            "worn" => Self::Worn,
            "atfeet" => Self::Feet,
            "reserved" => Self::Reserved,
            _ if container => Self::RoomContainers,
            _ => Self::Ground,
        }
    }
}

/// The roots of the tree, the character's then the room's, each with its
/// group.
#[must_use]
pub fn roots(snapshot: &InventorySnapshot) -> Vec<(Group, &InventoryItem)> {
    ["player", "room"]
        .into_iter()
        .flat_map(|parent| snapshot.contents_of(parent))
        .map(|item| (Group::of(item, container(snapshot, item)), item))
        .collect()
}

/// Whether the character has left the room the tree was taken in: its
/// room's items are not here.
#[must_use]
pub fn left_room(state: &GameState) -> bool {
    state
        .inventory_snapshot
        .room()
        .is_some_and(|taken| state.room.id.as_deref().is_some_and(|here| here != taken))
}

/// Whether `item` holds things, or can.
#[must_use]
pub fn container(snapshot: &InventorySnapshot, item: &InventoryItem) -> bool {
    item.in_capacity().is_some() || snapshot.contents_of(&item.id).next().is_some()
}

/// Whether `item` is shut: closed or locked.
#[must_use]
pub fn shut(snapshot: &InventorySnapshot, item: &InventoryItem) -> bool {
    locked(item) || snapshot.is_closed(&item.id) == Some(true)
}

/// Whether the game says `item` is locked.
#[must_use]
pub fn locked(item: &InventoryItem) -> bool {
    item.flags.iter().any(|flag| flag == "locked")
}

/// Everything within the container `id`, all the way down.
pub fn gather<'a>(snapshot: &'a InventorySnapshot, id: &'a str, into: &mut Vec<&'a InventoryItem>) {
    for inside in snapshot.contents_of(id) {
        into.push(inside);
        gather(snapshot, &inside.id, into);
    }
}

/// What an item is sorted by: its noun, then its name, the case aside.
#[must_use]
pub fn sort_name(item: &InventoryItem) -> (String, String) {
    (item.noun.to_lowercase(), item.name.to_lowercase())
}

/// What a panel says of the tree: how many items and pounds, or why it is
/// not whole, or that it was never asked for.
#[must_use]
pub fn summary(snapshot: &InventorySnapshot) -> String {
    if !snapshot.is_known() {
        return "Not loaded: Refresh asks the game.".to_owned();
    }
    if let Some(state) = snapshot.state() {
        return format!("The game said the last load was {state}: Refresh again.");
    }
    let said = format!("{} items, {} lb", snapshot.len(), snapshot.total_weight());
    if snapshot.is_complete() {
        said
    } else {
        format!("{said}; {} pages still to come", snapshot.pending().len())
    }
}

/// How long ago the whole tree was taken, by the game's clock `now`:
/// `taken just now`, `taken 4 min ago`, `taken 2 h ago`; none when either
/// time is not known.
#[must_use]
pub fn taken(snapshot: &InventorySnapshot, now: Option<u32>) -> Option<String> {
    let ago = now?.saturating_sub(snapshot.taken()?);
    Some(match ago {
        0..60 => "taken just now".to_owned(),
        60..3600 => format!("taken {} min ago", ago / 60),
        _ => format!("taken {} h ago", ago / 3600),
    })
}

/// A container's count -- `[3]`, `[3 of 10]` -- and its pounds inside
/// against its capacity -- `12 / 50 lb` -- and how full it is of the
/// fuller of the two, when it says its capacity.
#[must_use]
pub fn filled(
    snapshot: &InventorySnapshot,
    item: &InventoryItem,
    holds: &[&InventoryItem],
) -> (String, String, Option<f32>) {
    let inside = item
        .in_encum
        .unwrap_or_else(|| u32::try_from(weight_within(snapshot, &item.id)).unwrap_or_default());
    let count = u32::try_from(holds.len()).unwrap_or(u32::MAX);
    let Some(capacity) = item.in_capacity() else {
        return (format!("[{count}]"), format!("{inside} lb"), None);
    };
    #[expect(
        clippy::cast_precision_loss,
        reason = "pounds and counts are small whole numbers"
    )]
    let share = |of: u32, most: u32| (most > 0).then(|| of as f32 / most as f32);
    let fullest = [
        share(inside, capacity.pounds),
        capacity.max_items.and_then(|most| share(count, most)),
    ]
    .into_iter()
    .flatten()
    .reduce(f32::max);
    let most = capacity
        .max_items
        .map_or_else(String::new, |most| format!(" of {most}"));
    (
        format!("[{count}{most}]"),
        format!("{inside} / {} lb", capacity.pounds),
        fullest,
    )
}

/// An item's own pounds, as a panel says them; none for nothing.
#[must_use]
pub fn pounds(item: &InventoryItem) -> String {
    item.weight
        .filter(|weight| *weight > 0)
        .map_or_else(String::new, |weight| format!("{weight} lb"))
}

/// The pounds of everything within the container `id`, all the way down.
#[must_use]
pub fn weight_within(snapshot: &InventorySnapshot, id: &str) -> i32 {
    snapshot
        .contents_of(id)
        .map(|inside| {
            let own = inside
                .weight
                .filter(|_| inside.can_pick_up())
                .unwrap_or_default();
            own + weight_within(snapshot, &inside.id)
        })
        .sum()
}

/// What can be done with an item from a panel's menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Its detail asked for, shown on the Item tab.
    Inspect,
    /// `look` at it.
    Look,
    /// Into the right hand.
    ToRight,
    /// Into the left hand.
    ToLeft,
    /// Dropped.
    Drop,
    /// Worn.
    Wear,
    /// Opened.
    Open,
    /// Closed.
    Close,
}

/// What an act sends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sent {
    /// A line to the game, as typed: `look #12`.
    Game(String),
    /// A line to send without an echo: `_drag #12 RIGHT`.
    Quietly(String),
    /// One of Hydra's own commands, its command symbol put before it.
    Hydra(String),
}

impl Act {
    /// The acts a menu offers for `item`, in its order, the container ones
    /// last, when `container`; `shut`, it offers Open rather than Close.
    #[must_use]
    pub fn offered(item: &InventoryItem, (container, shut): (bool, bool)) -> Vec<Self> {
        let mut acts = vec![Self::Inspect, Self::Look];
        if item.can_pick_up() {
            acts.extend([Self::ToRight, Self::ToLeft, Self::Drop, Self::Wear]);
        }
        if container {
            acts.push(if shut { Self::Open } else { Self::Close });
        }
        acts
    }

    /// What its menu entry says.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Inspect => "Inspect",
            Self::Look => "Look",
            Self::ToRight => "To right hand",
            Self::ToLeft => "To left hand",
            Self::Drop => "Drop",
            Self::Wear => "Wear",
            Self::Open => "Open",
            Self::Close => "Close",
        }
    }

    /// Its name on the page's wire.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Inspect => "inspect",
            Self::Look => "look",
            Self::ToRight => "right",
            Self::ToLeft => "left",
            Self::Drop => "drop",
            Self::Wear => "wear",
            Self::Open => "open",
            Self::Close => "close",
        }
    }

    /// The act called `name` on the page's wire.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        [
            Self::Inspect,
            Self::Look,
            Self::ToRight,
            Self::ToLeft,
            Self::Drop,
            Self::Wear,
            Self::Open,
            Self::Close,
        ]
        .into_iter()
        .find(|act| act.name() == name)
    }

    /// What it sends for the item `id`.
    #[must_use]
    pub fn sent(self, id: &str) -> Sent {
        let at = format!("#{id}");
        match self {
            Self::Inspect => Sent::Hydra(format!("inventory {id}")),
            Self::Look => Sent::Game(format!("look {at}")),
            Self::ToRight => Sent::Quietly(format!("_drag {at} RIGHT")),
            Self::ToLeft => Sent::Quietly(format!("_drag {at} LEFT")),
            Self::Drop => Sent::Quietly(format!("_drag {at} DROP")),
            Self::Wear => Sent::Game(format!("wear {at}")),
            Self::Open => Sent::Game(format!("open {at}")),
            Self::Close => Sent::Game(format!("close {at}")),
        }
    }
}

/// A container the game has shown (`<container>`), as a list names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContainerShown<'a> {
    /// Its name: in full as the worn list names it, `a shaggy dark grey
    /// wolf fur satchel`, where that list has it; by its window's title,
    /// `Satchel`, otherwise.
    pub name: String,
    /// The container object's id, which the window's is not always:
    /// `stow`'s is a name (`Container::target`). Its link is to it, and
    /// what is put into it goes into it.
    pub target: String,
    /// Its noun: the worn list's, else the last word of its title.
    pub noun: String,
    /// What it holds, in the game's order.
    pub items: &'a [RoomItem],
}

/// Every container the game has shown, each named as a list names it, in
/// the model's order.
#[must_use]
pub fn containers_shown(state: &GameState) -> Vec<ContainerShown<'_>> {
    let worn = state.worn.items().unwrap_or_default();
    state
        .inventory
        .containers()
        .map(|(id, container)| {
            let target = container.target.clone().unwrap_or_else(|| id.to_owned());
            let worn_as = worn.iter().find(|item| item.id == target);
            let title = container.title.clone().unwrap_or_else(|| id.to_owned());
            let name = worn_as.map_or_else(|| title.clone(), |item| item.text.clone());
            let noun = worn_as.map_or_else(
                || title.rsplit(' ').next().unwrap_or_default().to_lowercase(),
                |item| item.noun.clone(),
            );
            ContainerShown {
                name,
                target,
                noun,
                items: &container.items,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use hydra_protocol::Parser;

    use super::*;

    fn holding(markup: &str) -> GameState {
        let mut state = GameState::default();
        for frame in Parser::new().parse_line(markup) {
            state.apply(&frame);
        }
        state
    }

    /// A container the worn list does not name is named by its window's
    /// title, its noun the title's last word, its link to its target.
    #[test]
    fn a_container_is_named_by_its_title_or_the_worn_list() {
        let mut state = GameState::default();
        for frame in Parser::new().push_bytes(
            concat!(
                "<container id='stow' title='My Backpack' target='#9'/>\n",
                "<clearContainer id='stow'/>\n",
                "<inv id='stow'>In the <a exist='9' noun='backpack'>backpack</a>:</inv>\n",
                "<inv id='stow'> <a exist='12' noun='gem'>a blue gem</a></inv>\n",
            )
            .as_bytes(),
        ) {
            state.apply(&frame);
        }
        let shown = containers_shown(&state);
        let [backpack] = shown.as_slice() else {
            panic!("one container: {shown:?}");
        };
        assert_eq!(
            (
                backpack.name.as_str(),
                backpack.target.as_str(),
                backpack.noun.as_str()
            ),
            ("My Backpack", "9", "backpack")
        );
        assert!(backpack.items.iter().any(|item| item.text == "a blue gem"));
    }

    /// Each root falls in its group, a worn container apart from what is
    /// worn and holds nothing; a container offers Close, open or not said.
    #[test]
    fn roots_fall_in_their_groups_and_offer_their_acts() {
        let state = holding(concat!(
            r"<inventoryManager id='hy1' room='7'>",
            r#"<i id='706' loc='worn,player' name="a,leather,cloak" weight='4' in_max='200'/>"#,
            r#"<i id='698' loc='worn,player' name="a,glowbark,bow" weight='3'/>"#,
            r#"<i id='800' loc='righthand,player' name="a,steel,broadsword" weight='8'/>"#,
            r#"<i id='900' loc='room' name="a,wooden,crate" weight='-1' in_max='500'/>"#,
            r"</inventoryManager>",
        ));
        let snapshot = &state.inventory_snapshot;
        let groups: Vec<(Group, &str)> = roots(snapshot)
            .into_iter()
            .map(|(group, item)| (group, item.id.as_str()))
            .collect();
        assert!(groups.contains(&(Group::WornContainers, "706")));
        assert!(groups.contains(&(Group::Worn, "698")));
        assert!(groups.contains(&(Group::Hands, "800")));
        assert!(groups.contains(&(Group::RoomContainers, "900")));
        let cloak = snapshot.get("706").expect("the cloak");
        let acts = Act::offered(cloak, (true, false));
        assert_eq!(acts.last(), Some(&Act::Close));
        assert_eq!(
            Act::ToRight.sent("706"),
            Sent::Quietly("_drag #706 RIGHT".to_owned())
        );
        assert_eq!(
            Act::Inspect.sent("706"),
            Sent::Hydra("inventory 706".to_owned())
        );
        assert_eq!(Act::named("wear"), Some(Act::Wear));
        assert_eq!(pounds(cloak), "4 lb");
    }

    /// How long ago the tree was taken is said by the game's clock, and not
    /// at all before either time is known.
    #[test]
    fn how_long_ago_the_tree_was_taken() {
        let mut state = GameState::default();
        assert_eq!(taken(&state.inventory_snapshot, Some(100)), None);
        let mut parser = Parser::new();
        for line in [
            "<prompt time=\"1000\">&gt;</prompt>",
            concat!(
                r"<inventoryManager id='hy1' room='7'>",
                r#"<i id='1' loc='worn,player' name="a,plain,cloak" weight='2'/>"#,
                r"</inventoryManager>",
            ),
        ] {
            for frame in parser.parse_line(line) {
                state.apply(&frame);
            }
        }
        let snapshot = &state.inventory_snapshot;
        assert!(
            snapshot.taken().is_some(),
            "{:?} {snapshot:?}",
            state.game_time()
        );
        let at = snapshot.taken().unwrap_or_default();
        assert_eq!(
            taken(snapshot, Some(at + 5)).as_deref(),
            Some("taken just now")
        );
        assert_eq!(
            taken(snapshot, Some(at + 240)).as_deref(),
            Some("taken 4 min ago")
        );
        assert_eq!(
            taken(snapshot, Some(at + 7200)).as_deref(),
            Some("taken 2 h ago")
        );
    }
}
