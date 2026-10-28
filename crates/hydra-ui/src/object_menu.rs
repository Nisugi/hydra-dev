//! An object's menu as a frontend shows it: the game's `<menu>` of bare
//! coordinates, each labelled and given the command it sends by the model's
//! dictionary ([`hydra_model::MenuCommands`]), grouped by category in the
//! game's order. The model resolves once for every frontend
//! (`crates/hydra-model/src/state/menu.rs`, *Why this lives in the model*);
//! this is what a frontend draws of it: a link is clickable, and its menu
//! pops up.

use hydra_model::{GameState, Menu, MenuCommands, category_path};

/// One entry of an object's menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuEntry {
    /// What it says: `attack`, `ask about amplify`; for a coordinate the
    /// dictionary does not know, the coordinate, so the entry is seen.
    pub label: String,
    /// What choosing it sends; `None` when it cannot be sent: an unknown
    /// coordinate, or one still wanting a second word (`%`).
    pub command: Option<String>,
}

/// A category of an object's menu, and its entries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuGroup {
    /// Its path below the top: empty for a top-level category, whose
    /// entries a menu shows in place; `["focused multistrike"]` for one a
    /// level down (`hydra_model::category_path`).
    pub under: Vec<String>,
    /// Its entries, in the game's order.
    pub entries: Vec<MenuEntry>,
}

/// One line of an object's menu as the game nests it: an entry, or a
/// category below the top, which opens a menu of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuItem {
    /// An entry.
    Entry(MenuEntry),
    /// A category: its name, and what it holds.
    Sub {
        /// Its name: `roleplay`, `swear`.
        label: String,
        /// Its entries and the categories below it.
        items: Vec<MenuItem>,
    },
}

impl MenuItem {
    /// What it says.
    #[must_use]
    pub fn label(&self) -> &str {
        match self {
            Self::Entry(entry) => &entry.label,
            Self::Sub { label, .. } => label,
        }
    }

    /// The entries it sends from, itself or within, in order: depth first,
    /// as a menu read down each opened category in turn lists them.
    #[must_use]
    pub fn sendable(items: &[Self]) -> Vec<&MenuEntry> {
        let mut found = Vec::new();
        for item in items {
            match item {
                Self::Entry(entry) if entry.command.is_some() => found.push(entry),
                Self::Entry(_) => {}
                Self::Sub { items, .. } => found.extend(Self::sendable(items)),
            }
        }
        found
    }

    /// The places of the categories that lead to the `nth` entry of
    /// [`Self::sendable`], each its place in the one before: empty for one
    /// at the top, none past the last.
    #[must_use]
    pub fn path_to(items: &[Self], nth: usize) -> Option<Vec<usize>> {
        let mut seen = 0;
        path_within(items, nth, &mut seen)
    }
}

/// [`MenuItem::path_to`], `seen` the entries to send from passed so far.
fn path_within(items: &[MenuItem], nth: usize, seen: &mut usize) -> Option<Vec<usize>> {
    for (at, item) in items.iter().enumerate() {
        match item {
            MenuItem::Entry(entry) if entry.command.is_some() => {
                if *seen == nth {
                    return Some(Vec::new());
                }
                *seen += 1;
            }
            MenuItem::Entry(_) => {}
            MenuItem::Sub { items, .. } => {
                if let Some(mut path) = path_within(items, nth, seen) {
                    path.insert(0, at);
                    return Some(path);
                }
            }
        }
    }
    None
}

/// `groups` nested as the game names them: a top-level category's entries
/// in place, one a level down a category of its own, `roleplay`, and one
/// below it within it, `swear` in `roleplay`. Among entries in the order of
/// the alphabet, as a category's verbs are, a category goes in its place
/// by name; among others, after them.
#[must_use]
pub fn menu_tree(groups: &[MenuGroup]) -> Vec<MenuItem> {
    let mut top = Vec::new();
    for group in groups {
        let items = within(&mut top, &group.under);
        items.extend(group.entries.iter().cloned().map(MenuItem::Entry));
    }
    settle(&mut top);
    top
}

/// The items of the category at `path` within `items`, each step made
/// when there is none yet.
fn within<'a>(items: &'a mut Vec<MenuItem>, path: &[String]) -> &'a mut Vec<MenuItem> {
    let Some((first, rest)) = path.split_first() else {
        return items;
    };
    let at = items
        .iter()
        .position(|item| matches!(item, MenuItem::Sub { label, .. } if label == first))
        .unwrap_or_else(|| {
            items.push(MenuItem::Sub {
                label: first.clone(),
                items: Vec::new(),
            });
            items.len() - 1
        });
    match &mut items[at] {
        MenuItem::Sub { items, .. } => within(items, rest),
        MenuItem::Entry(_) => unreachable!("found as a category"),
    }
}

/// Each category put in its place among `items`, and its own settled: by
/// name among entries in the order of the alphabet, else after them.
fn settle(items: &mut Vec<MenuItem>) {
    let (mut subs, mut entries): (Vec<MenuItem>, Vec<MenuItem>) = std::mem::take(items)
        .into_iter()
        .partition(|item| matches!(item, MenuItem::Sub { .. }));
    for sub in &mut subs {
        if let MenuItem::Sub { items, .. } = sub {
            settle(items);
        }
    }
    let key = |item: &MenuItem| item.label().to_lowercase();
    let sorted = entries.len() > 1
        && entries
            .windows(2)
            .all(|pair| key(&pair[0]) <= key(&pair[1]));
    for sub in subs {
        let at = if sorted {
            entries
                .iter()
                .position(|entry| key(entry) > key(&sub))
                .unwrap_or(entries.len())
        } else {
            entries.len()
        };
        entries.insert(at, sub);
    }
    *items = entries;
}

/// `menu` for the object clicked, its id and noun, as `state` has taught the
/// dictionary. The dictionary's `_dialog` entries are left out: each opens a
/// dialog of the Wrayth client's own, which no frontend here has.
#[must_use]
pub fn object_menu(
    menu: &Menu,
    clicked: (&str, &str),
    state: Option<&GameState>,
) -> Vec<MenuGroup> {
    let learned = state.map(|state| &state.learned_commands);
    MenuCommands::get()
        .resolve_grouped(menu, clicked, None, learned)
        .into_iter()
        .map(|(category, items)| MenuGroup {
            under: category.as_deref().map_or_else(Vec::new, |category| {
                category_path(category)
                    .into_iter()
                    .skip(1)
                    .map(str::to_owned)
                    .collect()
            }),
            entries: items
                .into_iter()
                .filter(|item| {
                    !item
                        .command
                        .as_deref()
                        .is_some_and(|command| command.starts_with("_dialog"))
                })
                .map(|item| {
                    let wanting = item.needs_secondary;
                    MenuEntry {
                        label: item.label.unwrap_or_else(|| format!("({})", item.coord)),
                        command: item.command.filter(|_| !wanting),
                    }
                })
                .collect(),
        })
        .filter(|group| !group.entries.is_empty())
        .collect()
}

/// The command an object link's own `coord=` names, for the object `clicked`,
/// its id and noun, as `state` has taught the dictionary: a click sends it
/// rather than asking for a menu. `None` for a coordinate the dictionary lacks, a dialog, or one
/// wanting a second word.
///
/// Resolved as a menu's entry is, the server's row first: read from the
/// shipped table alone, a coordinate the game had changed would send its
/// old command from a link and its new one from the menu.
#[must_use]
pub fn link_command(
    coord: &str,
    clicked: (&str, &str),
    state: Option<&GameState>,
) -> Option<String> {
    let item = hydra_model::MenuItem {
        coord: Some(coord.to_owned()),
        ..hydra_model::MenuItem::default()
    };
    let learned = state.map(|state| &state.learned_commands);
    let resolved = MenuCommands::get().resolve_item(&item, clicked, None, learned);
    let wanting = resolved.needs_secondary;
    resolved
        .command
        .filter(|command| !wanting && !command.starts_with("_dialog"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A group's entries as a test compares them: each label and command.
    type Entries = Vec<(String, Option<String>)>;

    /// A direct link and the menu agree on what a coordinate sends, the
    /// server's row first: one the game changed, and one only it knows.
    #[test]
    fn a_link_and_the_menu_send_what_the_game_taught() {
        let mut state = GameState::default();
        let row = |coord: &str, command: &str| hydra_model::MenuCommand {
            coord: coord.to_owned(),
            label: command.replace('#', "@"),
            command: command.to_owned(),
            category: "1".to_owned(),
        };
        state
            .learned_commands
            .absorb(&[row("2524,1543", "inspect #"), row("2524,9999", "pet #")]);
        let clicked = ("123", "kobold");
        for (coord, sent) in [("2524,1543", "inspect #123"), ("2524,9999", "pet #123")] {
            let menu = object_menu(&menu(&[(coord, None)]), clicked, Some(&state));
            assert_eq!(menu[0].entries[0].command.as_deref(), Some(sent));
            assert_eq!(
                link_command(coord, clicked, Some(&state)).as_deref(),
                Some(sent)
            );
        }
        assert_eq!(
            link_command("2524,1543", clicked, None).as_deref(),
            Some("attack #123"),
            "the shipped table, untaught"
        );
        assert_eq!(link_command("2524,1553", clicked, None), None, "a dialog");
        assert_eq!(
            link_command("2524,2184", clicked, None),
            None,
            "wanting a word"
        );
    }

    /// A menu of the coordinates given, as the game sends one, `id` 1.
    fn menu(items: &[(&str, Option<&str>)]) -> Menu {
        let mut menu = Menu {
            id: "1".to_owned(),
            ..Menu::default()
        };
        for (coord, noun) in items {
            menu.items.push(hydra_model::MenuItem::default());
            if let Some(item) = menu.items.last_mut() {
                item.coord = Some((*coord).to_owned());
                item.noun = noun.map(str::to_owned);
            }
        }
        menu
    }

    /// Each entry labelled and given its command for the object clicked,
    /// grouped under its category's path; a dialog left out; one still
    /// wanting its second word, and an unknown coordinate, shown unsendable.
    #[test]
    fn an_objects_menu_is_labelled_and_grouped() {
        let groups = object_menu(
            &menu(&[
                ("2524,1543", None),
                ("2524,1906", Some("amplify")),
                ("2524,1553", None),
                ("2524,2184", None),
                ("9999,9999", None),
            ]),
            ("123", "kobold"),
            None,
        );
        let said: Vec<(Vec<String>, Entries)> = groups
            .into_iter()
            .map(|group| {
                let entries = group
                    .entries
                    .into_iter()
                    .map(|entry| (entry.label, entry.command))
                    .collect();
                (group.under, entries)
            })
            .collect();
        let entry =
            |label: &str, command: Option<&str>| (label.to_owned(), command.map(str::to_owned));
        assert_eq!(
            said,
            [
                (vec![], vec![entry("attack", Some("attack #123"))]),
                (
                    vec!["questions".to_owned()],
                    vec![entry("ask about amplify", Some("ask #123 about amplify"))]
                ),
                (vec![], vec![entry("transfer %", None)]),
                (vec![], vec![entry("(9999,9999)", None)]),
            ]
        );
    }

    /// The groups nest as the game names them: a category a level down
    /// opens its own menu, one below it within it; among verbs in the
    /// order of the alphabet a category takes its place by name, among
    /// others it comes after them.
    #[test]
    fn a_menu_nests_its_categories() {
        let entry = |label: &str| MenuEntry {
            label: label.to_owned(),
            command: Some(label.to_owned()),
        };
        let group = |under: &[&str], labels: &[&str]| MenuGroup {
            under: under.iter().map(|word| (*word).to_owned()).collect(),
            entries: labels.iter().map(|label| entry(label)).collect(),
        };
        let groups = [
            group(&[], &["look at", "go"]),
            group(&["roleplay"], &["chuckle", "stare", "touch", "wink"]),
            group(&["roleplay", "swear"], &["swear", "swear at"]),
        ];
        let tree = menu_tree(&groups);
        let labels = |items: &[MenuItem]| {
            items
                .iter()
                .map(|item| item.label().to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(labels(&tree), ["look at", "go", "roleplay"]);
        let MenuItem::Sub {
            items: roleplay, ..
        } = &tree[2]
        else {
            panic!("a category");
        };
        assert_eq!(
            labels(roleplay),
            ["chuckle", "stare", "swear", "touch", "wink"]
        );
        let MenuItem::Sub { items: swear, .. } = &roleplay[2] else {
            panic!("a category within");
        };
        assert_eq!(labels(swear), ["swear", "swear at"]);
        let sendable: Vec<&str> = MenuItem::sendable(&tree)
            .iter()
            .map(|entry| entry.label.as_str())
            .collect();
        assert_eq!(
            sendable[..5],
            ["look at", "go", "chuckle", "stare", "swear"]
        );
        assert_eq!(MenuItem::path_to(&tree, 1), Some(vec![]));
        assert_eq!(MenuItem::path_to(&tree, 4), Some(vec![2, 2]));
        assert_eq!(MenuItem::path_to(&tree, 99), None);
    }
}
