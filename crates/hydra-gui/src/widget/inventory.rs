//! The Inventory panel: the whole inventory, as the game's inventory
//! manager gives it (`.inventory`), every item worn and in every container
//! whether its window is open or not.
//!
//! **Four tabs.** *Containers*: what is in the hands, the containers worn,
//! what is at the feet and what is reserved -- the trees one digs through.
//! *Worn*: what is worn that holds nothing, a ring, a cloak. *Room*: the
//! room's containers and what is on the ground, hidden once the character
//! has left the room the picture was taken in. *Item*: an item's detail --
//! look, inspect, analyze, recall -- each under its command.
//!
//! **A row** is a link to the item, as in the story, coloured as a
//! container (`container`) or one shut or locked (`shut`); then, lined up
//! down the right, a container's count and its pounds inside against its
//! capacity -- amber past seven tenths, red past nine -- or an item's
//! pounds; and a menu: inspect, look, to a hand, drop, wear, and for a
//! container, open or close and *Focus*, which shows that container alone,
//! everything within it by name, each saying what it is in. Containers
//! start closed. Refresh asks for the whole tree again: it is a picture
//! taken when asked, and a later get or put does not change it.

use egui::{Align, Layout, RichText};
use hydra_model::GameState;
use hydra_model::state::inventory_snapshot::InventorySnapshot;
use hydra_protocol::InventoryItem;
use hydra_ui::inventory::{
    Act, FILLING, Group, NEARLY_FULL, Sent, Tab, container, filled, gather, left_room, locked,
    pounds, roots, shut, sort_name, summary, weight_within,
};

use super::Clicked;
use super::described::{rgb_of, say};
use crate::theme::{self, T};

/// The width of the count column, and of the pounds column.
const COUNT: f32 = 44.0;
const POUNDS: f32 = 84.0;

/// What the panel remembers between frames: its tab, the container it is
/// focused on, the item it shows.
#[derive(Clone, Debug)]
struct Kept {
    tab: Tab,
    focus: Option<String>,
    item: Option<String>,
}

impl Default for Kept {
    fn default() -> Self {
        Self {
            tab: Tab::Containers,
            focus: None,
            item: None,
        }
    }
}

/// The panel: its Refresh and what it says of the tree, its tabs, and the
/// tab chosen. `own` is the window's own character's: another's only
/// shows.
pub(super) fn inventory(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    own: bool,
) -> Option<Clicked> {
    let mut clicked = None;
    let Some(state) = state else {
        ui.weak("Inventory unknown");
        return None;
    };
    let snapshot = &state.inventory_snapshot;
    ui.horizontal(|ui| {
        if own
            && ui
                .button("Refresh")
                .on_hover_text("Ask the game for the whole inventory again")
                .clicked()
        {
            clicked = Some(Clicked::Command("inventory".to_owned()));
        }
        ui.weak(summary(snapshot));
        if let Some(taken) = hydra_ui::inventory::taken(snapshot, state.game_time_now()) {
            ui.weak(taken);
        }
    });
    if !snapshot.is_known() {
        return clicked;
    }
    let id = ui.make_persistent_id("inventory-panel");
    let mut kept: Kept = ui.data(|data| data.get_temp(id)).unwrap_or_default();
    ui.horizontal(|ui| {
        for (tab, name) in [
            (Tab::Containers, "Containers"),
            (Tab::Worn, "Worn"),
            (Tab::Room, "Room"),
            (Tab::Item, "Item"),
        ] {
            if ui.selectable_label(kept.tab == tab, name).clicked() {
                kept.tab = tab;
            }
        }
    });
    ui.separator();
    let left = left_room(state);
    let mut rows = Rows {
        snapshot,
        own,
        clicked: None,
        kept: &mut kept,
    };
    egui::ScrollArea::vertical()
        .id_salt(id.with("scroll"))
        .auto_shrink([false, false])
        .show(ui, |ui| match rows.kept.tab {
            Tab::Item => item_tab(ui, snapshot, rows.kept.item.as_deref()),
            Tab::Containers if rows.kept.focus.is_some() => rows.focused(ui),
            tab => rows.groups(ui, tab, left),
        });
    let clicked = clicked.or(rows.clicked);
    ui.data_mut(|data| data.insert_temp(id, kept));
    clicked
}

/// What draws the rows: the tree, whose they are, what was asked.
struct Rows<'a> {
    snapshot: &'a InventorySnapshot,
    own: bool,
    clicked: Option<Clicked>,
    kept: &'a mut Kept,
}

impl Rows<'_> {
    /// The tab's groups, each under its heading when the tab has more than
    /// one; the room's not, once the character has `left` it.
    fn groups(&mut self, ui: &mut egui::Ui, tab: Tab, left: bool) {
        let snapshot = self.snapshot;
        let groups: Vec<Group> = Group::ALL
            .into_iter()
            .filter(|group| group.tab() == tab)
            .collect();
        let roots = roots(snapshot);
        let mut anything = false;
        for group in &groups {
            let items: Vec<&InventoryItem> = roots
                .iter()
                .filter(|(of, _)| of == group)
                .map(|(_, item)| *item)
                .collect();
            if items.is_empty() {
                continue;
            }
            if left && tab == Tab::Room {
                continue;
            }
            anything = true;
            if groups.len() > 1 {
                ui.add_space(4.0);
                heading(ui, group.heading());
            }
            for item in items {
                self.node(ui, item);
            }
        }
        if left && tab == Tab::Room {
            ui.weak("Room items are from another room: Refresh here to load them.");
        } else if !anything {
            ui.weak("Nothing here.");
        }
    }

    /// One item: its row; a container, a branch that opens to what it
    /// holds, closed to start.
    fn node(&mut self, ui: &mut egui::Ui, item: &InventoryItem) {
        let snapshot = self.snapshot;
        let holds: Vec<&InventoryItem> = snapshot.contents_of(&item.id).collect();
        let id = ui.make_persistent_id(("inventory", &item.id));
        if container(snapshot, item) {
            egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false)
                .show_header(ui, |ui| self.row(ui, item, None))
                .body(|ui| {
                    for inside in holds {
                        self.node(ui, inside);
                    }
                });
        } else {
            self.row(ui, item, None);
        }
    }

    /// The focused container alone: everything within it by name, each
    /// saying what it is in when that is not the container itself.
    fn focused(&mut self, ui: &mut egui::Ui) {
        let snapshot = self.snapshot;
        let Some(focus) = self.kept.focus.clone() else {
            return;
        };
        let Some(bag) = snapshot.get(&focus) else {
            self.kept.focus = None;
            return;
        };
        if ui.button("\u{25c0} All containers").clicked() {
            self.kept.focus = None;
        }
        let mut within = Vec::new();
        gather(snapshot, &focus, &mut within);
        within.sort_by_key(|item| sort_name(item));
        let pounds = weight_within(snapshot, &focus);
        heading(
            ui,
            &format!(
                "{} \u{2014} {} items \u{b7} {pounds} lb",
                bag.name,
                within.len()
            ),
        );
        for item in within {
            let holder = (item.parent != focus)
                .then(|| {
                    snapshot
                        .get(&item.parent)
                        .map(|holder| holder.name.as_str())
                })
                .flatten();
            self.row(ui, item, holder);
        }
    }

    /// An item's row: its link, what it is in when `holder` says, its
    /// columns, and its menu.
    fn row(&mut self, ui: &mut egui::Ui, item: &InventoryItem, holder: Option<&str>) {
        let snapshot = self.snapshot;
        let holds: Vec<&InventoryItem> = snapshot.contents_of(&item.id).collect();
        let is_container = container(snapshot, item);
        let shut = shut(snapshot, item);
        ui.horizontal(|ui| {
            let token = match (is_container, shut) {
                (true, true) => T::Shut,
                (true, false) => T::Container,
                _ => T::Object,
            };
            let colour = theme::color(ui.ctx(), token);
            let link =
                hydra_ui::room::object_run(&item.name, (&item.id, &item.noun), rgb_of(colour));
            if let Some(now) = say(ui, &[link], self.own) {
                self.clicked = Some(now);
            }
            if let Some(holder) = holder {
                ui.weak(format!("\u{b7} in {holder}"));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.own {
                    self.menu(ui, item, (is_container, shut));
                }
                if is_container {
                    let (count, pounds, share) = filled(snapshot, item, &holds);
                    let count = if locked(item) {
                        "locked".to_owned()
                    } else {
                        count
                    };
                    let weak = ui.visuals().weak_text_color();
                    let colour = match share {
                        Some(share) if share >= NEARLY_FULL => theme::color(ui.ctx(), T::Wrong),
                        Some(share) if share >= FILLING => theme::color(ui.ctx(), T::Warning),
                        _ => weak,
                    };
                    column(ui, &pounds, POUNDS, colour);
                    column(ui, &count, COUNT, weak);
                } else {
                    column(ui, &pounds(item), POUNDS, ui.visuals().weak_text_color());
                    column(ui, "", COUNT, ui.visuals().weak_text_color());
                }
            });
        });
    }

    /// An item's menu: what can be done with it.
    fn menu(
        &mut self,
        ui: &mut egui::Ui,
        item: &InventoryItem,
        (is_container, shut): (bool, bool),
    ) {
        let mut chosen = None;
        ui.menu_button("\u{22ef}", |ui| {
            ui.label(RichText::new(&item.name).strong());
            ui.separator();
            for act in Act::offered(item, (is_container, shut)) {
                // A break before letting go, and before the container's own.
                if matches!(act, Act::Drop | Act::Open | Act::Close) {
                    ui.separator();
                }
                if matches!(act, Act::Open | Act::Close) && ui.button("Focus").clicked() {
                    self.kept.focus = Some(item.id.clone());
                    self.kept.tab = Tab::Containers;
                    ui.close();
                }
                if ui.button(act.label()).clicked() {
                    if act == Act::Inspect {
                        self.kept.item = Some(item.id.clone());
                        self.kept.tab = Tab::Item;
                    }
                    chosen = Some(match act.sent(&item.id) {
                        Sent::Game(line) => Clicked::Send(line),
                        Sent::Quietly(line) => Clicked::Quietly(line),
                        Sent::Hydra(line) => Clicked::Command(line),
                    });
                }
            }
            if chosen.is_some() {
                ui.close();
            }
        })
        .response
        .on_hover_text("What to do with it");
        if chosen.is_some() {
            self.clicked = chosen;
        }
    }
}

/// A heading over a group, or over the focused container.
fn heading(ui: &mut egui::Ui, words: &str) {
    ui.label(RichText::new(words).strong().small());
    ui.separator();
}

/// One column of a row, right-aligned in `width`.
fn column(ui: &mut egui::Ui, words: &str, width: f32, colour: egui::Color32) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, ui.spacing().interact_size.y),
        Layout::right_to_left(Align::Center),
        |ui| {
            ui.label(RichText::new(words).color(colour));
        },
    );
}

/// The Item tab: the item asked for, its name, and each section of its
/// detail under its command.
fn item_tab(ui: &mut egui::Ui, snapshot: &InventorySnapshot, item: Option<&str>) {
    let Some(id) = item else {
        ui.weak("Inspect an item from its menu to see it here.");
        return;
    };
    let name = snapshot.get(id).map_or(id, |item| item.name.as_str());
    heading(ui, name);
    let Some(sections) = snapshot.details(id) else {
        ui.weak("Asked for: its detail comes when the game answers.");
        return;
    };
    let mut said = false;
    for section in sections {
        if section.text.trim().is_empty() {
            continue;
        }
        said = true;
        ui.label(RichText::new(section.command.to_uppercase()).small().weak());
        ui.label(section.text.trim());
        ui.add_space(6.0);
    }
    if !said {
        ui.weak("Nothing further to see.");
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;
    use hydra_protocol::Parser;

    use super::*;

    /// A state with the inventory `markup` folded in.
    fn holding(markup: &str) -> GameState {
        let mut state = GameState::default();
        for frame in Parser::new().parse_line(markup) {
            state.apply(&frame);
        }
        state
    }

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

    /// The panel drawn from `state`, clicking each of `then` in turn: what
    /// it asked last.
    fn clicked_on(
        state: GameState,
        then: &[&str],
    ) -> (Option<Clicked>, Harness<'static, Option<Clicked>>) {
        let mut harness = Harness::builder().with_size((500.0, 400.0)).build_ui_state(
            move |ui, clicked: &mut Option<Clicked>| {
                if let Some(now) = inventory(ui, Some(&state), true) {
                    *clicked = Some(now);
                }
            },
            None,
        );
        harness.run();
        for label in then {
            harness.get_all_by_label(label).next().expect(label).click();
            harness.run();
        }
        (harness.state().clone(), harness)
    }

    /// Never asked for, it says so, and Refresh asks.
    #[test]
    fn unloaded_it_says_so_and_refresh_asks() {
        assert_eq!(
            summary(&GameState::default().inventory_snapshot),
            "Not loaded: Refresh asks the game."
        );
        let (clicked, _) = clicked_on(GameState::default(), &["Refresh"]);
        assert_eq!(clicked, Some(Clicked::Command("inventory".to_owned())));
    }

    /// A container's count and its pounds against its capacity, how full
    /// it is of the fuller.
    #[test]
    fn a_container_says_how_full_it_is() {
        let state = holding(TREE);
        let snapshot = &state.inventory_snapshot;
        assert_eq!(summary(snapshot), "7 items, 33 lb");
        let cloak = snapshot.get("706").expect("the cloak");
        let holds: Vec<&InventoryItem> = snapshot.contents_of("706").collect();
        let (count, pounds, share) = filled(snapshot, cloak, &holds);
        assert_eq!((count.as_str(), pounds.as_str()), ("[2]", "18 / 20 lb"));
        assert!(share.is_some_and(|share| share >= NEARLY_FULL), "{share:?}");
    }

    /// The Containers tab: the hands, then the containers worn, each under
    /// its heading, a container closed; what is worn and holds nothing on
    /// the Worn tab, and the room's on the Room tab.
    #[test]
    fn the_tabs_hold_what_is_where() {
        let (_, harness) = clicked_on(holding(TREE), &[]);
        for label in [
            "Hands",
            "a steel broadsword",
            "Worn containers",
            "a nacreous plumille cloak",
            "[2]",
            "18 / 20 lb",
        ] {
            assert!(harness.query_by_label(label).is_some(), "{label}");
        }
        assert!(
            harness
                .query_by_label("a sapphire-set platinum crown")
                .is_none(),
            "closed"
        );
        assert!(
            harness
                .query_by_label("a scorched glowbark long bow")
                .is_none(),
            "worn, not here"
        );
        let (_, harness) = clicked_on(holding(TREE), &["Worn"]);
        assert!(
            harness
                .query_by_label("a scorched glowbark long bow")
                .is_some()
        );
        let (_, harness) = clicked_on(holding(TREE), &["Room"]);
        assert!(harness.query_by_label("a wooden crate").is_some());
    }

    /// An item is a link to it, as in the story.
    #[test]
    fn an_item_is_a_link() {
        let (clicked, _) = clicked_on(holding(TREE), &["Worn", "a scorched glowbark long bow"]);
        assert_eq!(
            clicked,
            Some(Clicked::Link(
                hydra_ui::RunLink::Object {
                    exist: "698".to_owned(),
                    noun: "bow".to_owned(),
                    coord: None,
                },
                match clicked {
                    Some(Clicked::Link(_, at)) => at,
                    _ => egui::Pos2::ZERO,
                }
            ))
        );
    }

    /// The menu's Inspect asks for the item's detail and shows the Item
    /// tab; its Focus shows the container alone, everything within it by
    /// name, what is deeper saying what it is in.
    #[test]
    fn inspect_and_focus_from_the_menu() {
        let (clicked, harness) = clicked_on(holding(TREE), &["\u{22ef}", "Inspect"]);
        assert_eq!(clicked, Some(Clicked::Command("inventory 800".to_owned())));
        assert!(harness.query_by_label("a steel broadsword").is_some());
        assert!(
            harness
                .query_by_label("Asked for: its detail comes when the game answers.")
                .is_some()
        );
        // The cloak's menu is the second: the sword's, in the hands, first.
        let state = holding(TREE);
        let mut harness = Harness::builder().with_size((500.0, 400.0)).build_ui_state(
            move |ui, (): &mut ()| {
                let _ = inventory(ui, Some(&state), true);
            },
            (),
        );
        harness.run();
        harness
            .get_all_by_label("\u{22ef}")
            .nth(1)
            .expect("the cloak's")
            .click();
        harness.run();
        harness.get_by_label("Focus").click();
        harness.run();
        for label in [
            "\u{25c0} All containers",
            "a sapphire-set platinum crown",
            "a leather pouch",
            "a gold ring",
            "\u{b7} in a leather pouch",
        ] {
            assert!(harness.query_by_label(label).is_some(), "{label}");
        }
        assert!(
            harness.query_by_label_contains("2 items").is_none(),
            "three within it, all the way down"
        );
        assert!(
            harness
                .query_by_label_contains("3 items \u{b7} 18 lb")
                .is_some()
        );
    }

    /// Once the character has left the room the picture was taken in, the
    /// room's items are not shown as if they were here.
    #[test]
    fn room_items_from_another_room_are_not_shown() {
        let mut state = holding(TREE);
        state.room.id = Some("8".to_owned());
        let (_, harness) = clicked_on(state, &["Room"]);
        assert!(harness.query_by_label("a wooden crate").is_none());
        assert!(
            harness
                .query_by_label("Room items are from another room: Refresh here to load them.")
                .is_some()
        );
    }

    /// The Containers tab as drawn: the hands, the worn containers, each
    /// row's columns lined up down the right, the cloak nearly full.
    #[test]
    fn the_panel_as_drawn() {
        let state = holding(TREE);
        let mut harness = Harness::builder()
            .with_size((460.0, 220.0))
            .build_ui(move |ui| {
                ui.ctx().set_fonts(crate::fonts::hydras());
                let _ = inventory(ui, Some(&state), true);
            });
        harness.run();
        harness.run();
        crate::fixture::picture(&mut harness, "inventory");
    }
}
