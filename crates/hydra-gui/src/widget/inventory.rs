//! The Inventory panel: the whole inventory, as the game's inventory
//! manager gives it (`.inventory`), every item worn and in every container
//! whether its window is open or not.
//!
//! What the character wears, then what lies in the room, each container a
//! branch that opens to what it holds: how many things, how many pounds
//! inside, and its capacity, in the warning colour once it is nine tenths
//! full. Each item is a link to it, as in the story; its detail -- look,
//! inspect, analyze, recall -- is asked for with the button beside it and
//! shown under it. Refresh asks for the whole tree again: it is a picture
//! taken when asked, and a later get or put does not change it.

use egui::RichText;
use hydra_model::GameState;
use hydra_model::state::inventory_snapshot::InventorySnapshot;
use hydra_protocol::InventoryItem;

use super::Clicked;
use super::described::{object_run, say};
use crate::theme::{self, T};

/// How full a container is, of its weight or its count, for the warning.
const NEARLY_FULL: f32 = 0.9;

/// The panel: its Refresh and what it says of the tree, then the tree.
/// `own` is the window's own character's: another's only shows.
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
    });
    if !snapshot.is_known() {
        return clicked;
    }
    let mut node_clicked = None;
    section(ui, "Worn", snapshot, "player", own, &mut node_clicked);
    section(ui, "In the room", snapshot, "room", own, &mut node_clicked);
    clicked.or(node_clicked)
}

/// What the panel says of the tree: how many items and pounds, or why it
/// is not whole, or that it was never asked for.
fn summary(snapshot: &InventorySnapshot) -> String {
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

/// The items whose parent is `parent`, under a heading, when there are any.
fn section(
    ui: &mut egui::Ui,
    heading: &str,
    snapshot: &InventorySnapshot,
    parent: &str,
    own: bool,
    clicked: &mut Option<Clicked>,
) {
    let items: Vec<&InventoryItem> = snapshot.contents_of(parent).collect();
    if items.is_empty() {
        return;
    }
    ui.label(RichText::new(heading).small().weak());
    for item in items {
        node(ui, snapshot, item, own, clicked);
    }
}

/// One item: a link to it and its weight; a container, a branch that opens
/// to what it holds, with its count, its pounds inside and its capacity.
fn node(
    ui: &mut egui::Ui,
    snapshot: &InventorySnapshot,
    item: &InventoryItem,
    own: bool,
    clicked: &mut Option<Clicked>,
) {
    let holds: Vec<&InventoryItem> = snapshot.contents_of(&item.id).collect();
    let container = item.in_capacity().is_some() || !holds.is_empty();
    let line = |ui: &mut egui::Ui, clicked: &mut Option<Clicked>| {
        ui.horizontal(|ui| {
            let object = theme::color(ui.ctx(), T::Object);
            let link = object_run(&item.name, (&item.id, &item.noun), object);
            if let Some(now) = say(ui, &[link], own) {
                *clicked = Some(now);
            }
            if container {
                let (words, full) = filled(snapshot, item, &holds);
                let color = if full {
                    theme::color(ui.ctx(), T::Warning)
                } else {
                    ui.visuals().weak_text_color()
                };
                ui.label(RichText::new(words).color(color));
            } else if let Some(weight) = item.weight.filter(|weight| *weight > 0) {
                ui.weak(format!("{weight} lb"));
            }
            if own
                && ui
                    .small_button("?")
                    .on_hover_text("Its detail: look, inspect, analyze, recall")
                    .clicked()
            {
                *clicked = Some(Clicked::Command(format!("inventory {}", item.id)));
            }
        });
    };
    let id = ui.make_persistent_id(("inventory", &item.id));
    if container {
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false)
            .show_header(ui, |ui| line(ui, clicked))
            .body(|ui| {
                detail(ui, snapshot, &item.id);
                for inside in holds {
                    node(ui, snapshot, inside, own, clicked);
                }
            });
    } else {
        line(ui, clicked);
        ui.indent(id, |ui| detail(ui, snapshot, &item.id));
    }
}

/// A container's count, its pounds inside and its capacity, as the panel
/// says them -- `[3] 12 / 50 lb` -- and whether it is nearly full.
fn filled(
    snapshot: &InventorySnapshot,
    item: &InventoryItem,
    holds: &[&InventoryItem],
) -> (String, bool) {
    let inside = item
        .in_encum
        .unwrap_or_else(|| u32::try_from(weight_within(snapshot, &item.id)).unwrap_or_default());
    let count = u32::try_from(holds.len()).unwrap_or(u32::MAX);
    let Some(capacity) = item.in_capacity() else {
        return (format!("[{count}] {inside} lb"), false);
    };
    #[expect(
        clippy::cast_precision_loss,
        reason = "pounds and counts are small whole numbers"
    )]
    let share = |of: u32, most: u32| (most > 0).then(|| of as f32 / most as f32);
    let full = share(inside, capacity.pounds).is_some_and(|share| share >= NEARLY_FULL)
        || capacity
            .max_items
            .and_then(|most| share(count, most))
            .is_some_and(|share| share >= NEARLY_FULL);
    let most = capacity
        .max_items
        .map_or_else(String::new, |most| format!(" of {most}"));
    (
        format!("[{count}{most}] {inside} / {} lb", capacity.pounds),
        full,
    )
}

/// The pounds of everything within the container `id`, all the way down.
fn weight_within(snapshot: &InventorySnapshot, id: &str) -> i32 {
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

/// The item's detail, when it has been asked for: each section the game
/// gave, under its command.
fn detail(ui: &mut egui::Ui, snapshot: &InventorySnapshot, id: &str) {
    let Some(sections) = snapshot.details(id) else {
        return;
    };
    for section in sections {
        if section.text.trim().is_empty() {
            continue;
        }
        ui.label(RichText::new(&section.command).small().weak());
        ui.label(section.text.trim());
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
        r#"<i id='759' loc='in,706' name="a,gold,ring" weight='6'/>"#,
        r#"<i id='698' loc='worn,player' name="a scorched,glowbark long,bow" weight='3'/>"#,
        r"</inventoryManager>",
    );

    /// What a click on `label` asks, the panel drawn from `state`.
    fn clicked_on(state: GameState, label: &str) -> Option<Clicked> {
        let mut harness = Harness::builder().with_size((400.0, 300.0)).build_ui_state(
            move |ui, clicked: &mut Option<Clicked>| {
                if let Some(now) = inventory(ui, Some(&state), true) {
                    *clicked = Some(now);
                }
            },
            None,
        );
        harness.run();
        harness.get_by_label(label).click();
        harness.run();
        harness.state().clone()
    }

    /// Never asked for, it says so, and Refresh asks.
    #[test]
    fn unloaded_it_says_so_and_refresh_asks() {
        assert_eq!(
            summary(&GameState::default().inventory_snapshot),
            "Not loaded: Refresh asks the game."
        );
        assert_eq!(
            clicked_on(GameState::default(), "Refresh"),
            Some(Clicked::Command("inventory".to_owned()))
        );
    }

    /// The tree: how many items and pounds; a container's count, pounds
    /// inside and capacity, nearly full at nine tenths.
    #[test]
    fn a_container_says_how_full_it_is() {
        let state = holding(TREE);
        let snapshot = &state.inventory_snapshot;
        assert_eq!(summary(snapshot), "4 items, 25 lb");
        let cloak = snapshot.get("706").expect("the cloak");
        let holds: Vec<&InventoryItem> = snapshot.contents_of("706").collect();
        let (words, full) = filled(snapshot, cloak, &holds);
        assert_eq!(words, "[2] 18 / 20 lb");
        assert!(full, "18 of 20 is nine tenths");
        let harness = Harness::builder()
            .with_size((400.0, 300.0))
            .build_ui(move |ui| {
                let _ = inventory(ui, Some(&state), true);
            });
        for label in [
            "Worn",
            "a nacreous plumille cloak",
            "[2] 18 / 20 lb",
            "3 lb",
        ] {
            assert!(harness.query_by_label_contains(label).is_some(), "{label}");
        }
    }

    /// An item is a link to it, and its button asks for its detail.
    #[test]
    fn an_item_is_a_link_and_its_detail_is_asked_for() {
        let Some(Clicked::Link(link, _)) =
            clicked_on(holding(TREE), "a scorched glowbark long bow")
        else {
            panic!("a link");
        };
        assert_eq!(
            link,
            hydra_ui::RunLink::Object {
                exist: "698".to_owned(),
                noun: "bow".to_owned(),
                coord: None,
            }
        );
        // The bow is first, by its id: its button asks for its detail.
        let state = holding(TREE);
        let mut harness = Harness::builder().with_size((400.0, 300.0)).build_ui_state(
            move |ui, clicked: &mut Option<Clicked>| {
                if let Some(now) = inventory(ui, Some(&state), true) {
                    *clicked = Some(now);
                }
            },
            None,
        );
        harness.run();
        harness
            .get_all_by_label("?")
            .next()
            .expect("a detail button")
            .click();
        harness.run();
        assert_eq!(
            harness.state().clone(),
            Some(Clicked::Command("inventory 698".to_owned()))
        );
    }
}
