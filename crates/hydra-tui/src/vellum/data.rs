//! What the lists, panels and dialogs draw from, as a character's state
//! fills it.

use serde::{Deserialize, Serialize};

use hydra_ui::dialog_layout::{Control, default_size};

use super::support::whole;
pub use super::support::{HighlightPattern, LinkData, SpanType, TextSegment};
pub use crate::layout::vellum_schema::BorderSides;

/// One watched-but-inactive spell, ready for display.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingSpell {
    /// Its spell number, when it is a spell.
    pub number: Option<u16>,
    /// Its name, as shown.
    pub name: String,
}

/// The objectives the game lists in `<objectives>`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ObjectivesContent {
    /// Every objective, in the game's order.
    pub objectives: Vec<Objective>,
    /// Counted up at each change, so the panel rebuilds only on one.
    pub generation: u64,
}

/// One entry from the `<objectives>` quest panel feed
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Objective {
    /// The game's id for it.
    pub id: String,
    /// Its kind, as the game names it: `QUEST`.
    pub kind: String,
    /// Its state, as the game names it: `available`, and so on.
    pub state: String,
    /// Its name.
    pub name: String,
    /// What it asks; its steps each on a line of their own.
    pub description: String,
    /// Where it is done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    /// How often it comes round: `weekly`, `monthly`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cadence: Option<String>,
    /// What it rewards.
    pub rewards: Vec<ObjectiveReward>,
    /// What can be done about it.
    pub actions: Vec<ObjectiveAction>,
}

/// An action the player can take on an objective
/// (`<action type='accept' cmd='QUEST ACCEPT s24352'/>`)
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ObjectiveAction {
    /// What it does, as the game names it: `accept`, and so on.
    pub action_type: String,
    /// The command it types, as the game gives it.
    pub cmd: String,
}

/// One reward line on a quest objective (`<reward type='experience' amount='5000'/>`)
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ObjectiveReward {
    /// What is rewarded, as the game names it: `experience`, `fame`, and so on.
    pub reward_type: String,
    /// How much.
    pub amount: u64,
}

/// A container the game has shown: its window, the id commands use for it,
/// and what is in it.
///
/// `flags`, `capacity_in` and `capacity_on` come only from the whole
/// inventory (`<inventoryManager>`); a container's own window says none of
/// them, so they stay at their defaults.
#[derive(Clone, Debug, Default)]
pub struct Container {
    /// The game's id for the container's window.
    pub id: String,
    /// Its title.
    pub title: String,
    /// Its title in lower case, for finding it by title.
    pub title_lower: String,
    /// The `target` attribute (`#<exist-id>`) from the `<container>` tag —
    /// the id game commands use. Differs from `id` for `stow`. `None`
    /// until a `<container>` tag is seen.
    pub target: Option<String>,
    /// What it holds, in the game's order.
    pub items: Vec<GameItem>,
    /// Whether it is closed or locked, when the whole inventory says.
    pub flags: ContainerFlags,
    /// What it holds inside (`in_max`), when the whole inventory says.
    pub capacity_in: Option<u32>,
    /// Its surface capacity, packed as `capacity_in` is.
    pub capacity_on: Option<u32>,
    /// Bumped on every contents change (widgets diff on this).
    pub generation: u64,
}

impl Container {
    /// The id to use in game commands (`put X in #<here>`): the `target`
    /// object id when known, else `#<id>` for normal numeric containers.
    /// Strips a leading `#` since callers add their own. A `_direct_` target
    /// (the parser's marker for a container reached by a "direct" command, not
    /// a real object id) is not a usable game id, so fall back to the stream
    /// id — a stow into `#_direct_` just errors ("I could not find what you
    /// were referring to").
    #[must_use]
    pub fn command_target(&self) -> String {
        match &self.target {
            Some(t) if t.trim_start_matches('#') != "_direct_" && !t.trim().is_empty() => {
                t.trim_start_matches('#').to_string()
            }
            _ => self.id.clone(),
        }
    }
}

/// One object the game has shown: its id, noun and name. `id` is the id
/// used in `#<id>` game commands; `name` is without its article.
///
/// `weight` comes only from the whole inventory (`<inventoryManager>`); a
/// container's own window does not say it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameItem {
    /// The item's id.
    pub id: String,
    /// Its noun.
    pub noun: String,
    /// Its name, in full.
    pub name: String,
    /// Its weight, when the whole inventory says.
    pub weight: Option<u32>,
}

impl GameItem {
    /// An item by its id, noun and name, its weight unknown.
    pub fn new(id: impl Into<String>, noun: impl Into<String>, name: impl Into<String>) -> Self {
        GameItem {
            id: id.into(),
            noun: noun.into(),
            name: name.into(),
            weight: None,
        }
    }
}

/// One item from an `<inventoryManager>` snapshot, read from its `<i .../>`
/// attributes: a field that does not read takes its default, rather than
/// the item being lost.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ManagedInventoryItem {
    /// Exist id
    pub id: String,
    /// worn/righthand/lefthand/atfeet/reserved (parent = player),
    /// in/on/behind/underneath (parent = a container's exist id), or "room"
    pub relation: String,
    /// "player", "room", or the parent container's exist id
    pub parent: String,
    /// Full display name (article + adjective + noun)
    pub name: String,
    /// The article its name begins with.
    pub article: String,
    /// The words before its noun.
    pub adjective: String,
    /// Its noun.
    pub noun: String,
    /// Long description when it differs from `name` (`$_..$_` markers stripped)
    pub long: Option<String>,
    /// Item weight in pounds; -1 = unknown (the wire's sentinel, e.g. on
    /// room furniture)
    pub weight: i32,
    /// Encumbrance override; -1 (or weight -1 when absent) = the item
    /// cannot be picked up (fixed furniture, room fixtures).
    pub encum: Option<i32>,
    /// Packed container capacity (contents): `v/10` = weight capacity in
    /// pounds, `v % 10` = max item count (0 = unlimited count). Nonzero =
    /// the item is a container. Decode with [`Self::in_capacity`].
    pub in_max: Option<u32>,
    /// Packed surface capacity (on top), same encoding as `in_max`.
    pub on_max: Option<u32>,
    /// Current contained encumbrance (pounds), when the server reports it
    pub in_encum: Option<u32>,
    /// Noun phrase to use in commands instead of `#id` paths (lockers and
    /// similar containers the game addresses by selector)
    pub in_selector: Option<String>,
    /// `locker="1"`: this container is a locker
    pub locker: bool,
    /// `familyvault="1"`: this container is a family vault
    pub familyvault: bool,
    /// Raw flags from the comma-separated `flags` attribute (e.g. "closed",
    /// "locked")
    pub flags: Vec<String>,
}

impl ManagedInventoryItem {
    /// Map one `<i .../>`'s raw attributes; None only when the id or loc is
    /// missing/unusable (an item we could never anchor in the tree).
    #[must_use]
    pub fn from_attrs(attrs: &[(String, String)]) -> Option<Self> {
        let get = |name: &str| {
            attrs
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.as_str())
        };
        let id = get("id")?.to_string();
        let loc = get("loc")?;
        let (relation, parent) = if loc == "room" {
            ("room".to_string(), "room".to_string())
        } else {
            let (rel, parent) = loc.split_once(',')?;
            (rel.trim().to_string(), parent.trim().to_string())
        };
        // name is "article,adjective,noun"; either of the first two may be
        // empty. Anything that doesn't split into three keeps the whole
        // string as the noun rather than losing the item.
        let raw_name = get("name").unwrap_or_default();
        let (article, adjective, noun) = match raw_name.splitn(3, ',').collect::<Vec<_>>()[..] {
            [a, adj, n] => (
                a.trim().to_string(),
                adj.trim().to_string(),
                n.trim().to_string(),
            ),
            _ => (String::new(), String::new(), raw_name.trim().to_string()),
        };
        let name = [article.as_str(), adjective.as_str(), noun.as_str()]
            .iter()
            .filter(|s| !s.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join(" ");
        let long = get("long")
            .map(|l| l.replace("$_", "").trim().to_string())
            .filter(|l| !l.is_empty());
        Some(Self {
            id,
            relation,
            parent,
            name,
            article,
            adjective,
            noun,
            long,
            weight: get("weight")
                .and_then(|w| w.trim().parse().ok())
                .unwrap_or(0),
            encum: get("encum").and_then(|v| v.trim().parse().ok()),
            in_max: get("in_max").and_then(|v| v.trim().parse().ok()),
            on_max: get("on_max").and_then(|v| v.trim().parse().ok()),
            in_encum: get("in_encum").and_then(|v| v.trim().parse().ok()),
            in_selector: get("in_selector")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            locker: get("locker") == Some("1"),
            familyvault: get("familyvault") == Some("1"),
            flags: get("flags")
                .map(|f| {
                    f.split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default(),
        })
    }

    /// Decode a packed capacity value (`floor(v/10)` pounds, `v % 10` max
    /// item count with 0 = unlimited).
    fn decode_capacity(packed: u32) -> ContainerCapacity {
        ContainerCapacity {
            pounds: packed / 10,
            max_items: match packed % 10 {
                0 => None,
                n => Some(n),
            },
        }
    }

    /// Contents capacity when the item is a container (nonzero `in_max`).
    pub fn in_capacity(&self) -> Option<ContainerCapacity> {
        self.in_max.filter(|v| *v > 0).map(Self::decode_capacity)
    }

    /// Surface capacity when things can rest on the item (nonzero `on_max`).
    pub fn on_capacity(&self) -> Option<ContainerCapacity> {
        self.on_max.filter(|v| *v > 0).map(Self::decode_capacity)
    }

    /// True when the item is a container in either orientation.
    #[must_use]
    pub fn is_container(&self) -> bool {
        self.in_capacity().is_some() || self.on_capacity().is_some()
    }

    /// False for fixed items: `encum == -1`, or `weight == -1` with no
    /// encum override.
    #[must_use]
    pub fn can_pick_up(&self) -> bool {
        match self.encum {
            Some(e) => e != -1,
            None => self.weight != -1,
        }
    }

    /// The wire flags the item as closed (containers only carry this when
    /// the server knows).
    #[must_use]
    pub fn is_closed(&self) -> bool {
        self.flags.iter().any(|f| f == "closed")
    }

    /// The wire flags the item as locked.
    #[must_use]
    pub fn is_locked(&self) -> bool {
        self.flags.iter().any(|f| f == "locked")
    }
}

/// Latest `<inventoryManager>` snapshot (the structured inventory tree the
/// extended feed serves in response to `_inventory manager <token>`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ManagedInventoryState {
    /// Correlation token from the request
    pub token: String,
    /// Room uid the snapshot was taken in
    pub room: String,
    /// Every item, in the game's order.
    pub items: Vec<ManagedInventoryItem>,
    /// False when the response carried continuation cursors (paginated
    /// inventory); continuation-following isn't implemented yet, so an
    /// incomplete snapshot stays incomplete.
    pub complete: bool,
    /// Bumped on every snapshot for change detection
    pub generation: u64,
}

impl ManagedInventoryState {
    /// Every item's weight with what is in it, keyed by exist id. A
    /// 0-weight item counts as 0.1 lb, and `in` contents are skipped when the container reports
    /// `in_encum == 0` (deep/weightless containers don't pass their
    /// contents' weight to the carrier). Cycle-safe.
    #[must_use]
    pub fn weight_breakdowns(&self) -> std::collections::HashMap<String, WeightBreakdown> {
        fn resolve<'a>(
            item: &'a ManagedInventoryItem,
            children: &std::collections::HashMap<&'a str, Vec<&'a ManagedInventoryItem>>,
            memo: &mut std::collections::HashMap<String, WeightBreakdown>,
            visiting: &mut std::collections::HashSet<String>,
        ) -> WeightBreakdown {
            if let Some(done) = memo.get(&item.id) {
                return *done;
            }
            if !visiting.insert(item.id.clone()) {
                // Parent cycle: report unknown rather than recurse forever.
                return WeightBreakdown::default();
            }
            let own = match item.weight {
                w if w < 0 => None,
                0 => Some(0.1),
                w => Some(whole(w)),
            };
            let mut contents = Some(0.0f32);
            for kid in children.get(item.id.as_str()).into_iter().flatten() {
                // Weightless/deep containers: `in` contents don't weigh on
                // the carrier when the container reports in_encum == 0.
                if kid.relation == "in" && item.in_encum == Some(0) {
                    continue;
                }
                if let (Some(sum), Some(t)) =
                    (contents, resolve(kid, children, memo, visiting).total)
                {
                    contents = Some(((sum + t) * 10.0).round() / 10.0);
                } else {
                    contents = None;
                    break;
                }
            }
            visiting.remove(&item.id);
            let total = match (own, contents) {
                (o, Some(c)) => Some(((o.unwrap_or(0.0) + c) * 10.0).round() / 10.0),
                _ => None,
            };
            let out = WeightBreakdown {
                own,
                contents,
                total,
            };
            memo.insert(item.id.clone(), out);
            out
        }

        let mut children: std::collections::HashMap<&str, Vec<&ManagedInventoryItem>> =
            std::collections::HashMap::new();
        for item in &self.items {
            if item.parent != "player" && item.parent != "room" {
                children.entry(item.parent.as_str()).or_default().push(item);
            }
        }
        let by_id: std::collections::HashMap<&str, &ManagedInventoryItem> =
            self.items.iter().map(|i| (i.id.as_str(), i)).collect();

        let mut memo = std::collections::HashMap::new();
        let mut visiting = std::collections::HashSet::new();
        for item in &self.items {
            resolve(item, &children, &mut memo, &mut visiting);
        }
        let _ = by_id;
        memo
    }

    /// The `via` selector for addressing an item: the nearest strict
    /// ancestor with an `in_selector` (lockers speak noun phrases, not
    /// `#id` paths). None for normally-addressed items.
    #[must_use]
    pub fn via_selector_for(&self, exist: &str) -> Option<String> {
        let by_id: std::collections::HashMap<&str, &ManagedInventoryItem> =
            self.items.iter().map(|i| (i.id.as_str(), i)).collect();
        let mut parent = by_id.get(exist)?.parent.as_str();
        let mut seen = std::collections::HashSet::new();
        while let Some(p) = by_id.get(parent) {
            if !seen.insert(p.id.as_str()) {
                return None; // cycle
            }
            if let Some(sel) = p.in_selector.as_deref() {
                return Some(sel.to_string());
            }
            parent = p.parent.as_str();
        }
        None
    }

    /// Descendant item counts per container (everything nested below, not
    /// just direct children), keyed by exist id. Non-containers are absent.
    #[must_use]
    pub fn descendant_counts(&self) -> std::collections::HashMap<String, usize> {
        let by_id: std::collections::HashMap<&str, &ManagedInventoryItem> =
            self.items.iter().map(|i| (i.id.as_str(), i)).collect();
        let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for item in &self.items {
            let mut seen = std::collections::HashSet::new();
            let mut parent = item.parent.as_str();
            while parent != "player" && parent != "room" && seen.insert(parent) {
                *counts.entry(parent.to_string()).or_insert(0) += 1;
                match by_id.get(parent) {
                    Some(p) => parent = p.parent.as_str(),
                    None => break,
                }
            }
        }
        counts
    }

    /// Human-readable location of an item: the container chain walked up
    /// to its root ("worn", a hand, at feet, or the room floor), innermost
    /// last, closed containers flagged. E.g.
    /// "in your quilled iron boar hide bandolier > coal black purse (closed)".
    #[must_use]
    pub fn location_of(&self, item: &ManagedInventoryItem) -> String {
        // Article-free form ("leather bandolier", not "a leather bandolier")
        // so the possessive path reads naturally after "your".
        let display = |i: &ManagedInventoryItem| -> String {
            let mut name = [i.adjective.as_str(), i.noun.as_str()]
                .iter()
                .filter(|s| !s.is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join(" ");
            if name.is_empty() {
                name.clone_from(&i.name);
            }
            if i.is_closed() {
                name.push_str(" (closed)");
            }
            name
        };
        // Root relations need no walking.
        let root_label = |relation: &str| -> Option<&'static str> {
            match relation {
                "worn" => Some("worn"),
                "righthand" => Some("in your right hand"),
                "lefthand" => Some("in your left hand"),
                "atfeet" => Some("at your feet"),
                "reserved" => Some("reserved"),
                "room" => Some("on the floor"),
                _ => None,
            }
        };
        if item.parent == "player" || item.parent == "room" {
            return root_label(&item.relation).unwrap_or("carried").to_string();
        }
        // Walk the container chain outward, then print outermost-first.
        let by_id: std::collections::HashMap<&str, &ManagedInventoryItem> =
            self.items.iter().map(|i| (i.id.as_str(), i)).collect();
        let mut chain: Vec<&ManagedInventoryItem> = Vec::new();
        let mut cursor = item;
        let mut root = "carried";
        // Bounded by item count to survive a (malformed) parent cycle.
        for _ in 0..=self.items.len() {
            let Some(parent) = by_id.get(cursor.parent.as_str()) else {
                break;
            };
            chain.push(parent);
            if parent.parent == "player" || parent.parent == "room" {
                root = match root_label(&parent.relation) {
                    Some("worn") | None => "your",
                    Some("on the floor") => "the floor's",
                    Some(other) => {
                        // Hand/feet-held containers read naturally enough
                        // with the plain chain; keep "your".
                        let _ = other;
                        "your"
                    }
                };
                break;
            }
            cursor = parent;
        }
        if chain.is_empty() {
            return "carried".to_string();
        }
        chain.reverse();
        let path: Vec<String> = chain.iter().map(|c| display(c)).collect();
        format!("in {} {}", root, path.join(" > "))
    }
}

/// One item's weight: its own plus everything inside it. None when it is
/// unknown, a -1 weight somewhere below.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WeightBreakdown {
    /// The item's own weight; None when the wire said -1 (unknown/fixed)
    pub own: Option<f32>,
    /// Sum of contents' totals; None when any is unknown
    pub contents: Option<f32>,
    /// own + contents; None when contents are unknown
    pub total: Option<f32>,
}

/// Betrayer panel state (from `<dialogData id='BetrayerPanel'>`)
/// Displays blood points as progress bar + list of contributing items
#[derive(Clone, Debug, Default)]
pub struct BetrayerState {
    /// Blood points value (0-100)
    pub value: u32,
    /// Display text (e.g., "Blood Points: 100")
    pub text: String,
    /// List of items contributing to blood pool
    pub items: Vec<String>,
    /// Generation counter for change detection
    pub generation: u64,
}

impl BetrayerState {
    /// Update blood points from lblBPs label value
    /// Parses "Blood Points: XXX" → value=XXX
    pub fn update_blood_points(&mut self, value_text: &str) -> bool {
        let value = value_text
            .strip_prefix("Blood Points: ")
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0);

        if self.value != value || self.text != value_text {
            self.value = value;
            self.text = value_text.to_string();
            self.generation += 1;
            return true;
        }
        false
    }

    /// Update items list from lblitemX labels
    pub fn update_items(&mut self, items: Vec<String>) -> bool {
        if self.items != items {
            self.items = items;
            self.generation += 1;
            return true;
        }
        false
    }

    /// Clear all values (on disconnect/login or clear='t')
    pub fn clear(&mut self) {
        self.value = 0;
        self.text.clear();
        self.items.clear();
        self.generation += 1;
    }
}

/// Dialog popup state
#[derive(Clone, Debug)]
pub struct DialogState {
    /// The dialog's id.
    pub id: String,
    /// Its title.
    pub title: Option<String>,
    /// Its buttons, in order.
    pub buttons: Vec<DialogButton>,
    /// The button picked.
    pub selected: usize,
    /// Its fields, in order.
    pub fields: Vec<DialogField>,
    /// The labels its fields carry.
    pub labels: Vec<DialogLabel>,
    /// The field typed into.
    pub focused_field: Option<usize>,
    /// Progress bars to display in the dialog
    pub progress_bars: Vec<DialogProgressBar>,
    /// Standalone display labels (not paired with input fields)
    pub display_labels: Vec<DialogLabel>,
    /// Option pickers (`<dropDownBox>`), e.g. combat stance/aim/spell.
    pub dropdowns: Vec<DialogDropDown>,
    /// Text-command links (`<link>`), e.g. combat's skin/search footer.
    pub links: Vec<DialogLink>,
    /// Icon buttons (`<image>`), e.g. combat's weapon-ready row.
    pub images: Vec<DialogImage>,
    /// Backdrop art (`<skin>`), e.g. `UberBar`'s injury paperdoll + bar skins.
    pub skins: Vec<DialogSkin>,
    /// Integer spinners (`<upDownEditBox>`), e.g. quickstrike offset.
    pub spinboxes: Vec<DialogSpinBox>,
    /// Content size the game DECLARED (`openDialog width/height`, px;
    /// 0 = unset), captured from `WindowHints`. The anchor grid's vertical
    /// compass (`align` e/w/c center-referenced, s bottom-referenced)
    /// resolves against the declared height; without it those aligns
    /// are taken from the top.
    pub declared_size: Option<(f32, f32)>,
    /// Manual position override (None = auto-center)
    pub position: Option<(u16, u16)>,
    /// Manual size override (None = auto-size based on content)
    pub size: Option<(u16, u16)>,
    /// Whether to persist position/size across sessions (save='t' in XML)
    pub save_position: bool,
}

impl DialogState {
    /// An empty dialog with the given id/title, ready to accumulate
    /// controls from dialogData. `save_position` and geometry default off.
    #[must_use]
    pub fn empty(id: String, title: Option<String>) -> Self {
        DialogState {
            id,
            title,
            buttons: Vec::new(),
            selected: 0,
            fields: Vec::new(),
            labels: Vec::new(),
            focused_field: None,
            progress_bars: Vec::new(),
            display_labels: Vec::new(),
            dropdowns: Vec::new(),
            links: Vec::new(),
            images: Vec::new(),
            skins: Vec::new(),
            spinboxes: Vec::new(),
            declared_size: None,
            position: None,
            size: None,
            save_position: false,
        }
    }

    /// Substitute `%id%` placeholders in a control command with the
    /// current field values and dropdown selections (the game's commands
    /// reference sibling controls: `cmd='prep %dDBSpell0%'`).
    #[must_use]
    pub fn command_with_placeholders(&self, command: &str) -> String {
        let mut resolved = command.to_string();
        for field in &self.fields {
            let token = format!("%{}%", field.id);
            resolved = resolved.replace(&token, &field.value);
        }
        for dropdown in &self.dropdowns {
            let token = format!("%{}%", dropdown.id);
            resolved = resolved.replace(&token, &dropdown.value);
        }
        for spinbox in &self.spinboxes {
            let token = format!("%{}%", spinbox.id);
            resolved = resolved.replace(&token, &spinbox.value.to_string());
        }
        resolved
    }

    /// A picker moved to its next choice, round to the first after the last:
    /// the command it sends, its placeholders filled, when it sends one.
    /// A click on a picker does this.
    pub fn cycle_dropdown(&mut self, index: usize) -> Option<String> {
        let dropdown = self.dropdowns.get_mut(index)?;
        if dropdown.options.is_empty() {
            return None;
        }
        let current = dropdown
            .options
            .iter()
            .position(|(_, value)| *value == dropdown.value)
            .unwrap_or(usize::MAX);
        let next = if current == usize::MAX {
            0
        } else {
            (current + 1) % dropdown.options.len()
        };
        dropdown.value = dropdown.options[next].1.clone();
        let command = dropdown.command.clone();
        if command.trim().is_empty() {
            return None;
        }
        Some(format!("{}\n", self.command_with_placeholders(&command)))
    }

    /// Activate a button by index, applying close/radio-group/autosend
    /// semantics. Returns (command to send, whether to close the dialog).
    pub fn activate_button(&mut self, index: usize) -> (Option<String>, bool) {
        let mut command_to_send: Option<String> = None;
        let mut close_dialog = false;

        if let Some(button) = self.buttons.get(index) {
            let button_id = button.id.clone();
            let button_cmd = button.command.clone();
            let button_autosend = button.autosend;
            let button_is_radio = button.is_radio;
            let button_is_close = button.is_close;
            let button_group = button.group.clone();

            if button_is_close {
                if !button_cmd.trim().is_empty() {
                    let resolved = self.command_with_placeholders(&button_cmd);
                    command_to_send = Some(format!("{resolved}\n"));
                }
                close_dialog = true;
            } else if button_is_radio {
                for other in &mut self.buttons {
                    if other.is_radio && other.group == button_group {
                        other.selected = other.id == button_id;
                    }
                }
                if button_autosend {
                    let resolved = self.command_with_placeholders(&button_cmd);
                    command_to_send = Some(format!("{resolved}\n"));
                }
            } else {
                let resolved = self.command_with_placeholders(&button_cmd);
                command_to_send = Some(format!("{resolved}\n"));
            }
        }

        (command_to_send, close_dialog)
    }
}

impl DialogState {
    /// Resolve buttons/dropdowns/progress bars to pixel rects using the
    /// game's layout language: absolute `top`/`left` interpreted through
    /// compass `align` (nw = from left, n = from horizontal center,
    /// ne = from right), then `anchor_top`/`anchor_left`/`anchor_right`
    /// constraints re-positioning controls against resolved siblings
    /// (offsets add to the anchored edge; `anchor_left` + `anchor_right`
    /// together stretch the control between them). Returns None when no
    /// control carries position data — callers fall back to flow layout.
    /// Anchor references to controls we don't capture (images) are
    /// skipped, leaving that axis at its absolute placement.
    #[must_use]
    pub fn positioned_controls(&self) -> Option<(Vec<PositionedControl>, (f32, f32))> {
        let height = self.declared_size.map(|(_, height)| height);
        let (placed, extent) = hydra_ui::dialog_layout::place(self.placing(), height)?;
        let controls = placed
            .into_iter()
            .map(|(kind, rect)| PositionedControl { kind, rect })
            .collect();
        Some((controls, extent))
    }

    /// Every control that takes a place, each at its size before it is
    /// placed: the skins first, so they are drawn behind what hangs on them.
    fn placing(&self) -> Vec<Control<PositionedControlKind>> {
        let control = |id: &str, hints: &Option<DialogControlLayout>, kind, tag: &str| {
            let (width, height) = default_size(tag);
            Control {
                id: id.to_owned(),
                hints: hints.clone(),
                kind,
                place: (0.0, 0.0, width, height),
            }
        };
        let mut entries = Vec::new();
        // The skins first, so they are drawn behind what hangs on them.
        for (i, skin) in self.skins.iter().enumerate() {
            entries.push(control(
                &skin.id,
                &skin.layout,
                PositionedControlKind::Skin(i),
                "skin",
            ));
        }
        for (i, button) in self.buttons.iter().enumerate() {
            let kind = PositionedControlKind::Button(i);
            entries.push(control(&button.id, &button.layout, kind, "cmdButton"));
        }
        for (i, dropdown) in self.dropdowns.iter().enumerate() {
            let kind = PositionedControlKind::DropDown(i);
            entries.push(control(&dropdown.id, &dropdown.layout, kind, "dropDownBox"));
        }
        for (i, bar) in self.progress_bars.iter().enumerate() {
            // A bar with no hints is stacked below the bars before it.
            let mut placed = control(
                &bar.id,
                &bar.layout,
                PositionedControlKind::ProgressBar(i),
                "progressBar",
            );
            placed.place.1 = whole(i32::try_from(i).unwrap_or(i32::MAX)) * 20.0;
            entries.push(placed);
        }
        for (i, label) in self.display_labels.iter().enumerate() {
            entries.push(control(
                &label.id,
                &label.layout,
                PositionedControlKind::Label(i),
                "label",
            ));
        }
        // A link or a spinner with no hints stays in the row below, not
        // piled at the corner.
        for (i, link) in self.links.iter().enumerate() {
            if link.layout.is_some() {
                entries.push(control(
                    &link.id,
                    &link.layout,
                    PositionedControlKind::Link(i),
                    "link",
                ));
            }
        }
        for (i, spinbox) in self.spinboxes.iter().enumerate() {
            if spinbox.layout.is_some() {
                let kind = PositionedControlKind::SpinBox(i);
                entries.push(control(&spinbox.id, &spinbox.layout, kind, "upDownEditBox"));
            }
        }
        // A picture is only a point others hang from: UberBar's bars hang
        // below its `ubbars`.
        for (i, image) in self.images.iter().enumerate() {
            entries.push(control(
                &image.id,
                &image.layout,
                PositionedControlKind::Image(i),
                "image",
            ));
        }
        entries
    }
}

/// Dialog button definition
#[derive(Clone, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is one of the game's own attributes on the button"
)]
pub struct DialogButton {
    /// The button's id.
    pub id: String,
    /// The words on it.
    pub label: String,
    /// What it sends; a close button's is empty.
    pub command: String,
    /// Whether pressing it closes the dialog.
    pub is_close: bool,
    /// Whether it is one of a group of which one is picked.
    pub is_radio: bool,
    /// Whether it is the one picked.
    pub selected: bool,
    /// Whether picking it sends its command at once.
    pub autosend: bool,
    /// The group it is one of.
    pub group: Option<String>,
    /// Layout hints from the tag (None when the tag carried none).
    pub layout: Option<DialogControlLayout>,
}

/// A field to type into.
#[derive(Clone, Debug)]
pub struct DialogField {
    /// The field's id.
    pub id: String,
    /// What is typed in it.
    pub value: String,
    /// Caret position as a CHARACTER index into `value` (not a byte offset).
    /// `value` is UTF-8, so every edit converts to a byte offset before
    /// touching the String; indexing it by `cursor` directly would panic on
    /// any multibyte character.
    pub cursor: usize,
    /// The button Enter presses in it.
    pub enter_button: Option<String>,
    /// Whether it is typed into.
    pub focused: bool,
}

impl DialogField {
    /// Number of characters in the value (the upper bound for `cursor`).
    fn char_count(&self) -> usize {
        self.value.chars().count()
    }

    /// Byte offset of character index `cursor` (or the end of the string).
    fn cursor_byte(&self) -> usize {
        self.value
            .char_indices()
            .nth(self.cursor)
            .map_or(self.value.len(), |(idx, _)| idx)
    }

    /// Clamp the caret into `0..=char_count`. Called when (re)focusing a field
    /// whose value may have been set programmatically.
    pub fn clamp_cursor(&mut self) {
        let max = self.char_count();
        if self.cursor > max {
            self.cursor = max;
        }
    }

    /// Insert a character at the caret and advance it.
    pub fn insert_char(&mut self, ch: char) {
        let at = self.cursor_byte();
        self.value.insert(at, ch);
        self.cursor += 1;
    }

    /// Delete the character before the caret (Backspace). No-op at the start.
    pub fn backspace(&mut self) {
        if self.cursor == 0 {
            return;
        }
        self.cursor -= 1;
        let at = self.cursor_byte();
        self.value.remove(at);
    }

    /// Delete the character at the caret (Delete). No-op at the end.
    pub fn delete_forward(&mut self) {
        if self.cursor >= self.char_count() {
            return;
        }
        let at = self.cursor_byte();
        self.value.remove(at);
    }

    /// Move the caret one character left. Returns whether it moved.
    pub fn move_left(&mut self) -> bool {
        if self.cursor > 0 {
            self.cursor -= 1;
            true
        } else {
            false
        }
    }

    /// Move the caret one character right. Returns whether it moved.
    pub fn move_right(&mut self) -> bool {
        if self.cursor < self.char_count() {
            self.cursor += 1;
            true
        } else {
            false
        }
    }

    /// Move the caret to the start.
    pub fn move_home(&mut self) {
        self.cursor = 0;
    }

    /// Move the caret to the end.
    pub fn move_end(&mut self) {
        self.cursor = self.char_count();
    }
}

/// A label's words.
#[derive(Clone, Debug)]
pub struct DialogLabel {
    /// The label's id.
    pub id: String,
    /// Its words.
    pub value: String,
    /// Anchor-grid layout hints (None when the tag carried none). Resident
    /// dynamic dialogs like `UberBar` position their label rows this way.
    pub layout: Option<DialogControlLayout>,
    /// Wrayth's `justify`, a bitfield: the low two bits are the alignment
    /// (0 left, 1 centre, 2 right) and bit 4 a flag the game sets on some
    /// labels, so 4, 5 and 6 are flagged left, centre and right. Right is
    /// the commonest, the effects' time columns. Read by
    /// [`DialogLabel::align`].
    pub justify: Option<u8>,
}

impl DialogLabel {
    /// Decode `justify` to a text alignment: low two bits carry it, the
    /// bit-4 flag is ignored. None (attribute absent) = left.
    #[must_use]
    pub fn align(&self) -> LabelAlign {
        match self.justify.map(|j| j & 3) {
            Some(1) => LabelAlign::Center,
            Some(2) => LabelAlign::Right,
            // 0 = explicit left; 3 is not a valid alignment (treat as left).
            _ => LabelAlign::Left,
        }
    }
}

/// Progress bar displayed in a dialog
#[derive(Clone, Debug)]
pub struct DialogProgressBar {
    /// The bar's id.
    pub id: String,
    /// How full it is, a percent.
    pub value: u32,
    /// The words on it: `defensive (100%)`.
    pub text: String,
    /// Anchor-grid layout hints (None when the tag carried none). Resident
    /// dynamic dialogs position their bars via `anchor_top/anchor_left` chains.
    pub layout: Option<DialogControlLayout>,
}

/// A `<dropDownBox>` inside dialogData: a labelled option picker whose
/// current value other controls' commands can reference via `%id%`
/// (e.g. `cmd='aim %dDBAim%'` on the dropdown itself, or a sibling
/// button's `cmd='prep %dDBSpell0%'`).
#[derive(Clone, Debug)]
pub struct DialogDropDown {
    /// The picker's id.
    pub id: String,
    /// Currently selected VALUE (matches an options entry's value).
    pub value: String,
    /// (display text, submit value) pairs from `content_text/content_value`.
    pub options: Vec<(String, String)>,
    /// Command template sent when the selection changes ("" = passive;
    /// other controls read the value via %id%).
    pub command: String,
    /// What is shown pointing at it.
    pub tooltip: Option<String>,
    /// Its place, as the game hints it.
    pub layout: Option<DialogControlLayout>,
}

/// A `<link>` inside dialogData: a text command (combat's skin/search/
/// grip/multistrike footer). Like a button but rendered as a link.
#[derive(Clone, Debug)]
pub struct DialogLink {
    /// The link's id.
    pub id: String,
    /// The words on it.
    pub label: String,
    /// What it sends.
    pub command: String,
    /// Its place, as the game hints it.
    pub layout: Option<DialogControlLayout>,
}

/// An `<image>` inside dialogData: a clickable icon by skin asset name
/// (combat's SwordBtn/ShieldBtn weapon-ready row). `name` keys into the
/// shared icon store; renderers fall back to the tooltip/label as text.
#[derive(Clone, Debug)]
pub struct DialogImage {
    /// The picture's id.
    pub id: String,
    /// Skin asset name (e.g. "`SwordBtn`"); resolved against the icon store.
    pub name: String,
    /// What it sends.
    pub command: String,
    /// What is shown pointing at it.
    pub tooltip: Option<String>,
    /// Its place, as the game hints it.
    pub layout: Option<DialogControlLayout>,
}

/// A `<skin>` inside dialogData: a named art asset drawn as a backdrop —
/// `UberBar`'s `InjuriesPanel` paperdoll and its `healthBar`/`manaBar` bar
/// skins. `name` keys into the icon store (case-insensitive); `controls`
/// lists the ids this skin visually backs (informational for now). When the
/// asset isn't in the pool the renderer simply draws nothing (the numeric
/// progressBar / text still shows through).
#[derive(Clone, Debug)]
pub struct DialogSkin {
    /// The backdrop's id.
    pub id: String,
    /// Skin asset name (e.g. "`InjuriesPanel`", "healthBar").
    pub name: String,
    /// Comma-separated control ids this skin backs (may be empty).
    pub controls: Vec<String>,
    /// Its place, as the game hints it.
    pub layout: Option<DialogControlLayout>,
}

/// An `<upDownEditBox>` inside dialogData: a bounded integer spinner
/// (combat's quickstrike offset). Its value feeds `%id%` substitution.
#[derive(Clone, Debug)]
pub struct DialogSpinBox {
    /// The spinner's id.
    pub id: String,
    /// Its number.
    pub value: i32,
    /// The least it goes to.
    pub min: i32,
    /// The most it goes to.
    pub max: i32,
    /// Its place, as the game hints it.
    pub layout: Option<DialogControlLayout>,
}

/// Type of dialog drag operation
#[derive(Clone, Debug, PartialEq)]
pub enum DialogDragOperation {
    /// Moved by its title.
    Move,
    /// Resized by its right edge.
    ResizeRight,
    /// Resized by its bottom edge.
    ResizeBottom,
    /// Resized by its bottom right corner.
    ResizeBottomRight,
    /// Resized by its left edge.
    ResizeLeft,
    /// Resized by its top edge.
    ResizeTop,
    /// Resized by its top left corner.
    ResizeTopLeft,
    /// Resized by its top right corner.
    ResizeTopRight,
    /// Resized by its bottom left corner.
    ResizeBottomLeft,
}

/// Which dialog control a resolved rect belongs to (index into the
/// corresponding `DialogState` vec).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PositionedControlKind {
    /// A button, by its place in `buttons`.
    Button(usize),
    /// A picker, by its place in `dropdowns`.
    DropDown(usize),
    /// A bar, by its place in `progress_bars`.
    ProgressBar(usize),
    /// Index into `display_labels` — a positioned text row (`UberBar`'s grid).
    Label(usize),
    /// Index into `skins` — a positioned backdrop art asset.
    Skin(usize),
    /// Index into `images` — an ANCHOR-ONLY point (never drawn as a control;
    /// e.g. `UberBar`'s invisible `ubbars` background that vitals anchor to).
    Image(usize),
    /// Index into `links` — ONLY links that carry layout data enter the
    /// grid (bank's Deposit All / Check Notes at explicit positions);
    /// layout-less links keep the renderers' footer row.
    Link(usize),
    /// Index into `spinboxes` — likewise layout-carrying only (bank's
    /// deposit/withdraw amounts).
    SpinBox(usize),
}

/// A dialog control resolved to a pixel-space rect by the anchor grid.
#[derive(Clone, Debug)]
pub struct PositionedControl {
    /// Which control it is.
    pub kind: PositionedControlKind,
    /// (x, y, width, height) in dialog-content pixels, origin top-left.
    pub rect: (f32, f32, f32, f32),
}

/// Where a control's tag says it goes, as the shared dialog layout reads
/// it.
pub use hydra_ui::dialog_layout::Hints as DialogControlLayout;

/// Whether a container is closed or locked: all false unless the whole
/// inventory says otherwise, from `flags='closed,locked'`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ContainerFlags {
    /// Whether it is closed.
    pub closed: bool,
    /// Whether it is locked.
    pub locked: bool,
}

/// Decoded packed capacity from `in_max`/`on_max`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContainerCapacity {
    /// Weight capacity in pounds
    pub pounds: u32,
    /// Maximum item count; None = unlimited
    pub max_items: Option<u32>,
}

/// Horizontal text alignment decoded from Wrayth's `justify` attribute.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelAlign {
    /// To the left.
    Left,
    /// In the middle.
    Center,
    /// To the right.
    Right,
}
