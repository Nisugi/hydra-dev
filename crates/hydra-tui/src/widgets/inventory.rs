//! The Inventory panel: the whole inventory, as the game's inventory
//! manager gives it (`.inventory`), every item worn and in every container
//! whether its window is open or not.
//!
//! **Four tabs.** *Containers*: what is in the hands, the containers worn,
//! what is at the feet and what is reserved. *Worn*: what is worn that
//! holds nothing. *Room*: the room's containers and what is on the ground,
//! hidden once the character has left the room the picture was taken in.
//! *Item*: an item's detail, each section under its command.
//!
//! **A row** is a link to the item, as in the story, coloured as a
//! container or one shut; a container's `▸` opens it, closed to start;
//! down the right, a container's count and its pounds against its
//! capacity -- amber past seven tenths, red past nine -- or an item's
//! pounds; and `⋯`, which lists what can be done with it under it: inspect,
//! look, to a hand, drop, wear, and for a container open or close and
//! *Focus*, which shows that container alone, everything within it by name.
//! Refresh asks for the whole tree again: it is a picture taken when asked.

use hydra_model::state::inventory_snapshot::InventorySnapshot;
use hydra_protocol::InventoryItem;
use hydra_ui::RunLink;
use hydra_ui::inventory::{
    Act, FILLING, Group, NEARLY_FULL, Sent, Tab, container, filled, gather, left_room, locked,
    pounds, roots, shut, sort_name, summary, weight_within,
};
use hydra_ui::theme::Token;
use ratatui::style::Modifier;
use unicode_width::UnicodeWidthStr;

use super::{Pressed, Row, Seen, State, button, link, note, word};
use crate::theme::Colors;

/// The panel's own presses.
pub(super) const VERBS: [&str; 5] = ["pick", "focus", "unfocus", "inspect", "act"];

/// The tabs, in their order, each its page and its name.
const TABS: [(Tab, &str); 4] = [
    (Tab::Containers, "Containers"),
    (Tab::Worn, "Worn"),
    (Tab::Room, "Room"),
    (Tab::Item, "Item"),
];

/// The width of the columns down the right: the count, and the pounds.
const COUNT: usize = 9;
const POUNDS: usize = 13;

/// The panel's press `verb` on `rest`, done to `state`: what it asks.
pub(super) fn press(verb: &str, rest: &str, state: &mut State) -> Pressed {
    match verb {
        "pick" => {
            state.picked = if state.picked.as_deref() == Some(rest) {
                None
            } else {
                Some(rest.to_owned())
            };
        }
        "focus" => {
            state.focus = Some(rest.to_owned());
            state.page = 0;
            state.picked = None;
            state.scroll = 0;
        }
        "unfocus" => state.focus = None,
        "act" => {
            let (name, id) = rest.split_once(':').unwrap_or((rest, ""));
            let Some(act) = Act::named(name) else {
                return Pressed::Done;
            };
            state.picked = None;
            if act == Act::Inspect {
                state.item = Some(id.to_owned());
                state.page = 3;
                state.scroll = 0;
            }
            return match act.sent(id) {
                Sent::Game(line) => Pressed::Typed(line),
                Sent::Quietly(line) => Pressed::Quietly(line),
                Sent::Hydra(line) => Pressed::Hydra(line),
            };
        }
        _ => {}
    }
    Pressed::Done
}

/// The panel's rows: Refresh and what it says of the tree, its tabs, and
/// the tab chosen, `width` wide.
pub(super) fn inventory(seen: &Seen<'_>, state: &State, width: u16) -> Vec<Row> {
    let colors = seen.colors;
    let Some(game) = seen.state() else {
        return vec![note("Inventory unknown", colors)];
    };
    let snapshot = &game.inventory_snapshot;
    let mut head: Row = seen
        .who
        .map(|who| word(format!("{who} "), colors.muted()))
        .into_iter()
        .collect();
    if seen.own {
        head.push(button(
            "[Refresh]",
            colors.text(Token::Accent),
            "hydra:inventory",
        ));
        head.push(word(" ", colors.canvas()));
    }
    head.push(word(summary(snapshot), colors.muted()));
    if let Some(taken) = hydra_ui::inventory::taken(snapshot, game.game_time_now()) {
        head.push(word(format!(", {taken}"), colors.muted()));
    }
    let mut rows = vec![head];
    if !snapshot.is_known() {
        return rows;
    }
    let page = state.page.min(TABS.len() - 1);
    rows.push(
        TABS.iter()
            .enumerate()
            .map(|(at, (_, name))| {
                if at == page {
                    word(format!(" {name} "), colors.chosen())
                } else {
                    button(format!(" {name} "), colors.muted(), format!("page:{at}"))
                }
            })
            .collect(),
    );
    let lister = Lister {
        snapshot,
        seen,
        state,
        width: usize::from(width),
    };
    match TABS[page].0 {
        Tab::Item => rows.extend(item_tab(snapshot, state.item.as_deref(), colors)),
        Tab::Containers if state.focus.is_some() => rows.extend(lister.focused()),
        tab => rows.extend(lister.groups(tab, left_room(game))),
    }
    rows
}

/// What draws the rows: the tree, whose they are, what the panel keeps,
/// and how wide it is.
struct Lister<'a> {
    snapshot: &'a InventorySnapshot,
    seen: &'a Seen<'a>,
    state: &'a State,
    width: usize,
}

impl Lister<'_> {
    /// The tab's groups, each under its heading when the tab has more than
    /// one; the room's not, once the character has `left` it.
    fn groups(&self, tab: Tab, left: bool) -> Vec<Row> {
        let colors = self.seen.colors;
        let groups: Vec<Group> = Group::ALL
            .into_iter()
            .filter(|group| group.tab() == tab)
            .collect();
        let roots = roots(self.snapshot);
        let mut rows = Vec::new();
        if left && tab == Tab::Room {
            rows.push(note(
                "Room items are from another room: Refresh here to load them.",
                colors,
            ));
            return rows;
        }
        for group in &groups {
            let items: Vec<&InventoryItem> = roots
                .iter()
                .filter(|(of, _)| of == group)
                .map(|(_, item)| *item)
                .collect();
            if items.is_empty() {
                continue;
            }
            if groups.len() > 1 {
                rows.push(heading(group.heading(), colors));
            }
            for item in items {
                self.node(item, 0, &mut rows);
            }
        }
        if rows.is_empty() {
            rows.push(note("Nothing here.", colors));
        }
        rows
    }

    /// One item at `depth`, and what it holds when it is a container opened.
    fn node(&self, item: &InventoryItem, depth: usize, rows: &mut Vec<Row>) {
        let opens = container(self.snapshot, item);
        let open = opens && self.state.open.contains(&item.id);
        self.row(item, (depth, opens.then_some(open)), None, rows);
        if open {
            for inside in self.snapshot.contents_of(&item.id) {
                self.node(inside, depth + 1, rows);
            }
        }
    }

    /// The focused container alone: everything within it by name, each
    /// saying what it is in when that is not the container itself.
    fn focused(&self) -> Vec<Row> {
        let colors = self.seen.colors;
        let mut rows = vec![vec![button(
            "◀ All containers",
            colors.text(Token::Accent),
            "unfocus",
        )]];
        let Some(focus) = self.state.focus.as_deref() else {
            return rows;
        };
        let Some(bag) = self.snapshot.get(focus) else {
            rows.push(note("It is no longer in the inventory.", colors));
            return rows;
        };
        let mut within = Vec::new();
        gather(self.snapshot, focus, &mut within);
        within.sort_by_key(|item| sort_name(item));
        let pounds = weight_within(self.snapshot, focus);
        rows.push(heading(
            &format!("{} — {} items · {pounds} lb", bag.name, within.len()),
            colors,
        ));
        for item in within {
            let holder = (item.parent != focus)
                .then(|| {
                    self.snapshot
                        .get(&item.parent)
                        .map(|holder| holder.name.as_str())
                })
                .flatten();
            self.row(item, (0, None), holder, &mut rows);
        }
        rows
    }

    /// An item's row: `▸` when it opens, its link, what it is in when
    /// `holder` says, its columns, and `⋯`; under it, its acts when picked.
    fn row(
        &self,
        item: &InventoryItem,
        (depth, opens): (usize, Option<bool>),
        holder: Option<&str>,
        rows: &mut Vec<Row>,
    ) {
        let (seen, snapshot) = (self.seen, self.snapshot);
        let colors = seen.colors;
        let is_container = container(snapshot, item);
        let is_shut = shut(snapshot, item);
        let token = match (is_container, is_shut) {
            (true, true) => Token::Shut,
            (true, false) => Token::Container,
            _ => Token::Object,
        };
        let indent = "  ".repeat(depth);
        let mut row = vec![word(indent.clone(), colors.canvas())];
        match opens {
            Some(open) => row.push(button(
                if open { "▾ " } else { "▸ " },
                colors.text(Token::Accent),
                format!("toggle:{}", item.id),
            )),
            None => row.push(word("  ", colors.canvas())),
        }
        let (count, weight, share) = if is_container {
            let holds: Vec<&InventoryItem> = snapshot.contents_of(&item.id).collect();
            let (count, weight, share) = filled(snapshot, item, &holds);
            let count = if locked(item) {
                "locked".to_owned()
            } else {
                count
            };
            (count, weight, share)
        } else {
            (String::new(), pounds(item), None)
        };
        let columns = COUNT + POUNDS + if seen.own { 2 } else { 0 };
        let room = self
            .width
            .saturating_sub(indent.width() + 2 + columns)
            .max(8);
        let mut name: String = item.name.chars().take(room).collect();
        if let Some(holder) = holder {
            name = format!("{name} · in {holder}");
            name = name.chars().take(room).collect();
        }
        let used = name.width();
        row.push(link(
            name,
            colors.text(token),
            Some(RunLink::Object {
                exist: item.id.clone(),
                noun: item.noun.clone(),
                coord: None,
            }),
        ));
        row.push(word(" ".repeat(room.saturating_sub(used)), colors.canvas()));
        let full = match share {
            Some(share) if share >= NEARLY_FULL => colors.text(Token::Wrong),
            Some(share) if share >= FILLING => colors.text(Token::Warning),
            _ => colors.muted(),
        };
        row.push(word(format!("{count:>COUNT$}"), colors.muted()));
        row.push(word(format!("{weight:>POUNDS$}"), full));
        if seen.own {
            row.push(button(
                " ⋯",
                colors.text(Token::Accent),
                format!("pick:{}", item.id),
            ));
        }
        rows.push(row);
        if seen.own && self.state.picked.as_deref() == Some(item.id.as_str()) {
            rows.push(acts(item, (is_container, is_shut), (&indent, colors)));
        }
    }
}

/// What can be done with `item`, a button each, under its row.
fn acts(
    item: &InventoryItem,
    (is_container, is_shut): (bool, bool),
    (indent, colors): (&str, &Colors),
) -> Row {
    let mut row = vec![word(format!("{indent}    "), colors.canvas())];
    for act in Act::offered(item, (is_container, is_shut)) {
        if matches!(act, Act::Open | Act::Close) {
            row.push(button(
                "[Focus]",
                colors.text(Token::Accent),
                format!("focus:{}", item.id),
            ));
            row.push(word(" ", colors.canvas()));
        }
        row.push(button(
            format!("[{}]", act.label()),
            colors.text(Token::Accent),
            format!("act:{}:{}", act.name(), item.id),
        ));
        row.push(word(" ", colors.canvas()));
    }
    row
}

/// A heading over a group, or over the focused container.
fn heading(words: &str, colors: &Colors) -> Row {
    vec![word(
        words.to_owned(),
        colors.muted().add_modifier(Modifier::BOLD),
    )]
}

/// The Item tab: the item asked for, its name, and each section of its
/// detail under its command.
fn item_tab(snapshot: &InventorySnapshot, item: Option<&str>, colors: &Colors) -> Vec<Row> {
    let Some(id) = item else {
        return vec![note("Inspect an item from its ⋯ to see it here.", colors)];
    };
    let name = snapshot.get(id).map_or(id, |item| item.name.as_str());
    let mut rows = vec![heading(name, colors)];
    let Some(sections) = snapshot.details(id) else {
        rows.push(note(
            "Asked for: its detail comes when the game answers.",
            colors,
        ));
        return rows;
    };
    let mut said = false;
    for section in sections {
        if section.text.trim().is_empty() {
            continue;
        }
        said = true;
        rows.push(note(section.command.to_uppercase(), colors));
        rows.push(vec![word(section.text.trim().to_owned(), colors.canvas())]);
    }
    if !said {
        rows.push(note("Nothing further to see.", colors));
    }
    rows
}

#[cfg(test)]
mod tests {
    use hydra_model::GameState;
    use hydra_ui::Story;
    use hydra_ui::widget::Widget;

    use super::*;
    use crate::hits::Target;
    use crate::widgets::tests::{seen_of, text_of};
    use crate::widgets::{PRESS, Scroll, States, draw};

    const TREE: &str = concat!(
        r"<inventoryManager id='hy1' room='7'>",
        r#"<i id='706' loc='worn,player' name="a nacreous,plumille,cloak" weight='4' in_max='200'/>"#,
        r#"<i id='758' loc='in,706' name="a sapphire-set,platinum,crown" weight='12'/>"#,
        r#"<i id='760' loc='in,706' name="a,leather,pouch" weight='1'/>"#,
        r#"<i id='759' loc='in,760' name="a,gold,ring" weight='5'/>"#,
        r#"<i id='698' loc='worn,player' name="a scorched,glowbark long,bow" weight='3'/>"#,
        r#"<i id='800' loc='righthand,player' name="a,steel,broadsword" weight='8'/>"#,
        r#"<i id='900' loc='room' name="a,wooden,crate" weight='-1' in_max='500'/>"#,
        r"</inventoryManager>",
    );

    /// The panel drawn with what `states` keeps: its text and clicks.
    fn panel(states: &mut States) -> (Vec<String>, crate::hits::Hits) {
        let mut state = GameState::default();
        for frame in hydra_protocol::Parser::new().parse_line(TREE) {
            state.apply(&frame);
        }
        let snapshot = hydra_session::Snapshot {
            state,
            ..hydra_ui::fixture::snapshot()
        };
        let story = Story::default();
        let colors = Colors::default();
        let seen = seen_of(&story, Some(&snapshot), &colors);
        let area = ratatui::layout::Rect::new(0, 0, 60, 12);
        let mut buf = ratatui::buffer::Buffer::empty(area);
        let mut hits = crate::hits::Hits::default();
        draw(
            &Widget::Inventory,
            &mut buf,
            area,
            (&seen, &mut hits),
            (Scroll::default(), states.of((0, 0))),
        );
        (text_of(&buf), hits)
    }

    /// The Containers tab: the hands and the worn containers under their
    /// headings, the cloak shut, its count and pounds down the right; opened,
    /// what it holds; Refresh asks for the tree.
    #[test]
    fn the_containers_tab_opens_its_tree() {
        let mut states = States::default();
        let (text, hits) = panel(&mut states);
        assert!(text[0].starts_with("[Refresh] 7 items, 33 lb"), "{text:?}");
        assert!(text[1].starts_with(" Containers  Worn"), "{text:?}");
        assert_eq!(text[2], "Hands");
        assert!(text[3].contains("a steel broadsword"), "{text:?}");
        assert_eq!(text[4], "Worn containers");
        assert!(text[5].contains("a nacreous plumille cloak"), "{text:?}");
        assert!(
            text[5].contains("[2]") && text[5].contains("18 / 20 lb"),
            "{text:?}"
        );
        assert!(!text.iter().any(|row| row.contains("crown")), "shut");
        assert_eq!(
            hits.at(0, 0),
            Some(&Target::Button(format!("{PRESS}hydra:inventory")))
        );
        states.state((0, 0)).open.insert("706".to_owned());
        let (text, _) = panel(&mut states);
        assert!(
            text.iter()
                .any(|row| row.contains("a sapphire-set platinum crown"))
        );
    }

    /// `⋯` lists the acts under the item; Inspect asks for its detail and
    /// shows the Item tab.
    #[test]
    fn an_items_acts_and_its_detail() {
        let mut states = States::default();
        let mut state = State::default();
        press("pick", "800", &mut state);
        assert_eq!(state.picked.as_deref(), Some("800"));
        states.state((0, 0)).picked = Some("800".to_owned());
        let (text, _) = panel(&mut states);
        assert!(
            text[4].contains("[Inspect]") && text[4].contains("[Drop]"),
            "{text:?}"
        );
        assert!(matches!(
            press("act", "inspect:800", &mut state),
            Pressed::Hydra(line) if line == "inventory 800"
        ));
        assert_eq!((state.page, state.item.as_deref()), (3, Some("800")));
        assert!(matches!(
            press("act", "right:800", &mut state),
            Pressed::Quietly(line) if line == "_drag #800 RIGHT"
        ));
    }
}
