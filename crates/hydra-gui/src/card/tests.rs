//! The hub's cards: Hydra's own drawn from its design, its buttons asking
//! the hub, a widget added below, and the design kept.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use hydra_ui::HubRequest;

use super::*;

/// `seat`'s card from `design`, and what it asked.
fn harness<'a>(seat: Arc<Seat>, design: Custom) -> Harness<'a, Vec<HubAction>> {
    let mut harness = Harness::builder().with_size((500.0, 300.0)).build_ui_state(
        move |ui, asked: &mut Vec<HubAction>| {
            if let Some(action) = card(ui, &seat, &design, false) {
                asked.push(action);
            }
        },
        Vec::new(),
    );
    harness.run();
    harness
}

/// Hydra's own card: the name, the four vitals, where it is, its buttons;
/// Quit asks the hub to take it off.
#[test]
fn hydras_card_shows_the_character_and_its_buttons() {
    let (seat, _lines) = Seat::idle(1, "Ashryn");
    let mut harness = harness(seat, hydras());
    for shown in ["Ashryn", "Room unknown", "Window", "Log", "Quit"] {
        assert!(harness.query_by_label(shown).is_some(), "{shown}");
    }
    harness.get_by_label("Quit").click();
    harness.run();
    assert_eq!(harness.state(), &[HubAction::Ask(HubRequest::Remove(1))]);
}

/// The name and the connection each have a part of their own beside the
/// part that shows both: each shows its own, and the connection follows
/// the session's.
#[test]
fn the_name_and_the_connection_each_stand_alone() {
    let alone = |widget| {
        Custom::rows(
            "Card",
            vec![vec![Placed { id: 1, widget }]],
            Vec2::new(200.0, 20.0),
        )
    };
    let (seat, _lines) = Seat::idle(1, "Ashryn");
    let harness_of = |part| harness(Arc::clone(&seat), alone(Widget::Card(part)));
    let named = harness_of(CardPart::Character);
    assert!(named.query_by_label("Ashryn").is_some());
    assert!(
        named.query_by_label("Connected").is_none(),
        "the name alone"
    );
    drop(named);
    let connected = harness_of(CardPart::Connection);
    assert!(connected.query_by_label("Connected").is_some());
    assert!(
        connected.query_by_label("Ashryn").is_none(),
        "the connection alone"
    );
    drop(connected);
    seat.end();
    let closed = harness_of(CardPart::Connection);
    assert!(
        closed.query_by_label("Closed").is_some(),
        "as the session is now"
    );
}

/// Once it has closed, its buttons reconnect or remove it.
#[test]
fn a_closed_characters_card_reconnects_it() {
    let (seat, _lines) = Seat::idle(1, "Ashryn");
    seat.end();
    let mut harness = harness(seat, hydras());
    assert!(harness.query_by_label("Window").is_none());
    harness.get_by_label("Reconnect").click();
    harness.run();
    assert_eq!(harness.state(), &[HubAction::Ask(HubRequest::Reconnect(1))]);
}

/// A widget added goes below everything on the card, which grows to hold
/// it; the design is kept, and read back.
#[test]
fn a_widget_added_goes_below_and_the_design_is_kept() {
    let data = std::env::temp_dir().join(format!("hydra-cards-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let mut cards = Cards::load(&data);
    assert_eq!(cards.design, hydras(), "Hydra's own with no file");
    let before = cards.design.inside();
    cards.add(Widget::Level);
    let level = cards
        .design
        .cells
        .iter()
        .find(|cell| {
            cell.shown()
                .is_some_and(|placed| placed.widget == Widget::Level)
        })
        .expect("added");
    assert!(
        (level.rect().min.y - before.y).abs() < 0.5,
        "below the rest"
    );
    assert!(cards.design.inside().y > before.y, "grown to hold it");
    let ids: Vec<u32> = cards
        .design
        .cells
        .iter()
        .flat_map(|cell| &cell.tabs)
        .map(|placed| placed.id)
        .collect();
    let mut unique = ids.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(ids.len(), unique.len(), "a new id");
    cards.save();
    assert_eq!(Cards::load(&data).design, cards.design);
    let _ = std::fs::remove_dir_all(&data);
}

/// A size the file gives that no card may have is held to what one may:
/// a card the hub could not tile is never laid out; one that is not a
/// size is Hydra's own card's.
#[test]
fn a_cards_size_from_its_file_is_held() {
    let data = std::env::temp_dir().join(format!("hydra-cards-held-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("its folder");
    let mut card = hydras();
    card.keep(Vec2::new(-500.0, 84.0));
    let kept = Kept {
        version: VERSION,
        card,
    };
    let text = serde_json::to_string(&kept).expect("written");
    std::fs::write(data.join(FILE), text).expect("kept");
    assert_eq!(
        Cards::load(&data).design.inside(),
        Vec2::new(SMALLEST.x, 84.0)
    );
    assert_eq!(held(Vec2::new(f32::INFINITY, 84.0)), hydras().inside());
    let _ = std::fs::remove_dir_all(&data);
}

/// A cards file that does not read is kept beside as `.unread` when the
/// next save lands, never written over by Hydra's own card.
#[test]
fn a_cards_file_that_does_not_read_is_kept_aside() {
    let data = std::env::temp_dir().join(format!("hydra-cards-unread-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("its folder");
    std::fs::write(data.join(FILE), "not json").expect("broken");
    let mut cards = Cards::load(&data);
    assert_eq!(cards.design, hydras(), "read as Hydra's own");
    cards.save();
    crate::store::flush();
    let aside = hydra_board::kept::unread(&data.join(FILE));
    assert_eq!(
        std::fs::read_to_string(&aside).ok().as_deref(),
        Some("not json")
    );
    let _ = std::fs::remove_dir_all(&data);
}
